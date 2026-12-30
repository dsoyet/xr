use log::{info, warn};
use openxr::sys::{CompositionLayerPassthroughFB, Handle as _};
use openxr::{self as xr, PassthroughFlagsFB as Flags, PassthroughStateChangedFlagsFB as State};

pub(crate) struct Background {
    supported: bool,
    requested: bool,
    active: Option<Active>,
}

// Drop the layer before its parent feature, both before the session.
struct Active {
    composition: CompositionLayerPassthroughFB,
    layer: xr::PassthroughLayerFB,
    feature: xr::Passthrough,
}

impl Active {
    fn start(session: &xr::Session<xr::Vulkan>) -> xr::Result<Self> {
        // openxr 0.23's Passthrough::start calls xrPassthroughPauseFB.
        // Start at creation and release both handles whenever we leave MR.
        let feature = session.create_passthrough(Flags::IS_RUNNING_AT_CREATION)?;
        let layer = session.create_passthrough_layer(
            &feature,
            Flags::EMPTY,
            xr::PassthroughLayerPurposeFB::RECONSTRUCTION,
        )?;
        layer.resume()?;
        info!("Passthrough started, reconstruction layer resumed");
        let composition = CompositionLayerPassthroughFB {
            ty: CompositionLayerPassthroughFB::TYPE,
            next: std::ptr::null(),
            flags: xr::CompositionLayerFlags::EMPTY,
            space: xr::sys::Space::NULL,
            layer_handle: layer.as_raw(),
        };
        Ok(Self {
            composition,
            layer,
            feature,
        })
    }
}

impl Drop for Active {
    fn drop(&mut self) {
        match self.layer.pause().and(self.feature.pause()) {
            Ok(()) => info!("Passthrough paused"),
            Err(e) => warn!("Passthrough pause failed: {e}"),
        }
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Background {
    pub fn new(instance: &xr::Instance, system: xr::SystemId) -> Self {
        let extension = instance.exts().fb_passthrough.is_some();
        // The safe system_properties helper does not accept an output chain.
        let supported = extension
            && unsafe {
                let mut fb = xr::sys::SystemPassthroughPropertiesFB {
                    ty: xr::sys::SystemPassthroughPropertiesFB::TYPE,
                    next: std::ptr::null(),
                    supports_passthrough: false.into(),
                };
                let mut props = xr::sys::SystemProperties::out((&raw mut fb).cast());
                (instance.fp().get_system_properties)(instance.as_raw(), system, props.as_mut_ptr())
                    == xr::sys::Result::SUCCESS
                    && bool::from(fb.supports_passthrough)
            };
        info!("Passthrough extension={extension} supported={supported}");
        Self {
            supported,
            requested: false,
            active: None,
        }
    }

    pub fn state_changed(&mut self, flags: State) {
        info!("Passthrough state {flags:?}");
        if flags.contains(State::NON_RECOVERABLE_ERROR) {
            self.supported = false;
            self.stop();
        } else if flags.contains(State::RECOVERABLE_ERROR) {
            self.stop();
            self.requested = true; // Wait for restoration before recreating.
        } else if flags.contains(State::RESTORED_ERROR) || flags.contains(State::REINIT_REQUIRED) {
            self.stop();
        }
    }

    pub fn stop(&mut self) {
        self.requested = false;
        if let Some(active) = self.active.take() {
            drop(active);
            info!("Passthrough released");
        }
    }

    pub fn layer(
        &mut self,
        session: &xr::Session<xr::Vulkan>,
        requested: bool,
    ) -> Option<&xr::CompositionLayerBase<'_, xr::Vulkan>> {
        if requested && self.supported {
            if !self.requested {
                self.requested = true;
                match Active::start(session) {
                    Ok(active) => self.active = Some(active),
                    Err(e) => warn!("Passthrough unavailable: {e}, using VR"),
                }
            }
        } else {
            self.stop();
        }
        // The FB builder is private in openxr 0.23. Each composition layer
        // begins with an XrCompositionLayerBaseHeader (repr transparent in
        // openxr), and the borrow keeps both handles alive through xrEndFrame.
        let active = self.active.as_ref()?;
        Some(unsafe { &*(&raw const active.composition).cast() })
    }
}
