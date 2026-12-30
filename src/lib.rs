//! Standalone Android OpenXR rendering on the runtime-selected Vulkan device.
mod gpu;
mod input;
mod passthrough;
mod runtime;

pub use android_activity::AndroidApp;
pub use input::Controller;
pub use openxr;
pub use runtime::run;
pub use wgpu;

#[derive(Clone, Copy, Debug)]
pub struct QuadTarget {
    pub extent: [u32; 2],
    /// The runtime composites an sRGB swapchain. A mutable UNORM view
    /// accepts already encoded sRGB, an sRGB view accepts linear values.
    pub format: wgpu::TextureFormat,
}

pub struct Quad {
    /// Transform of the centre in LOCAL space, +Y up, +Z toward the viewer.
    pub pose: openxr::Posef,
    /// Physical width and height in metres.
    pub size: openxr::Extent2Df,
    /// Keep a rendered projection underneath this quad.
    pub over_projection: bool,
}

/// The submission queue is shared with OpenXR. Leave submission to the runtime.
pub struct Gpu<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub format: wgpu::TextureFormat,
    /// Width and height of one eye in pixels.
    pub extent: [u32; 2],
    pub quad: Option<QuadTarget>,
}

pub trait Application: Sized {
    /// Opt into an OpenXR Touch controller action before the session begins.
    const RIGHT_TRIGGER: bool = false;

    /// Opt into the full right Touch sample, including the trigger.
    const RIGHT_CONTROLLER: bool = false;

    /// Opt into Android hardware buffer import when supported by the XR device.
    const ANDROID_VIDEO: bool = false;

    /// Request XR_FB_passthrough if the system supports it. Off by default.
    const PASSTHROUGH: bool = false;

    /// Request a mono sRGB quad. Quad clients call Frame::projection before
    /// using eye targets. Projection-only clients acquire them automatically.
    const QUAD_EXTENT: Option<[u32; 2]> = None;

    fn new(gpu: &Gpu<'_>) -> Self;
    /// Record layers. The runtime submits the commands when this returns.
    fn render(&mut self, frame: Frame<'_>);
}

pub struct Frame<'a> {
    pub gpu: &'a Gpu<'a>,
    pub predicted_display_time: openxr::Time,
    /// Left and right poses in LOCAL space and their respective asymmetric FOVs.
    pub views: [openxr::View; 2],
    /// Analog value in 0..=1, absent when disabled or inactive.
    pub right_trigger: Option<f32>,
    pub controller: Option<Controller>,
    passthrough: &'a mut bool,
    eyes: &'a mut runtime::Chain<2>,
    screen: Option<&'a mut runtime::Chain<1>>,
    quad: &'a mut Option<Quad>,
    encoder: &'a mut Option<wgpu::CommandEncoder>,
}

impl Frame<'_> {
    /// Request a runtime-composited background for this frame. Projection
    /// pixels outside the virtual screen should be transparent black.
    /// Unsupported requests fall back to the usual opaque VR composition.
    pub fn set_passthrough(&mut self, enabled: bool) {
        *self.passthrough = enabled;
    }

    /// Acquire both eye targets for this frame, only when needed.
    pub fn projection(&mut self) -> anyhow::Result<()> {
        self.eyes.acquire()?;
        self.encoder
            .get_or_insert_with(|| self.gpu.device.create_command_encoder(&Default::default()));
        Ok(())
    }

    /// Submit one quad. On unchanged frames reuse the last released image
    /// without acquiring, recording or submitting GPU commands. Never keep
    /// the view or the encoder past the callback.
    pub fn quad(
        &mut self,
        quad: Quad,
        dirty: bool,
        draw: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::TextureView),
    ) -> anyhow::Result<()> {
        anyhow::ensure!(self.quad.is_none(), "Quad already submitted");
        anyhow::ensure!(
            !quad.over_projection || self.eyes.acquired(),
            "Projection not acquired"
        );
        let screen = self
            .screen
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("Quad not enabled"))?;
        if dirty || screen.updates == 0 {
            screen.acquire()?;
            let encoder = self
                .encoder
                .get_or_insert_with(|| self.gpu.device.create_command_encoder(&Default::default()));
            draw(encoder, &screen.views()[0]);
        }
        *self.quad = Some(quad);
        Ok(())
    }

    /// Record native rendering into both acquired views, e.g. an external
    /// Android YCbCr texture that requires a Vulkan immutable sampler.
    ///
    /// # Safety
    /// Use the supplied encoder exclusively for raw Vulkan commands. Never
    /// retain views beyond this callback, finish or submit the encoder, or
    /// destroy runtime-owned resources. Leave both layers in color attachment
    /// layout and retain referenced resources until the submission completes.
    pub unsafe fn with_eye_targets<T>(
        &mut self,
        f: impl FnOnce(&mut wgpu::CommandEncoder, &[wgpu::TextureView; 2]) -> T,
    ) -> T {
        f(
            self.encoder.as_mut().expect("Call projection first"),
            self.eyes.views(),
        )
    }

    /// Clear and draw to eye 0 (left) or 1 (right). Only the pass escapes,
    /// so applications cannot keep a swapchain view after image release.
    pub fn begin_eye(&mut self, eye: usize, clear: wgpu::Color) -> wgpu::RenderPass<'_> {
        self.encoder
            .as_mut()
            .expect("Call projection first")
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.eyes.views()[eye],
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            })
    }
}
