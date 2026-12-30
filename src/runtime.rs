use crate::{Application, Frame, Gpu, QuadTarget, gpu, input::Input, panels::Panels};
use android_activity::{AndroidApp, MainEvent, PollEvent};
use anyhow::{Result, ensure};
use log::info;
use openxr as xr;
use std::time::{Duration, Instant};

const STEREO: xr::ViewConfigurationType = xr::ViewConfigurationType::PRIMARY_STEREO;
const BLACK: xr::EnvironmentBlendMode = xr::EnvironmentBlendMode::OPAQUE;

struct Drain(wgpu::Device);

impl Drop for Drain {
    fn drop(&mut self) {
        if let Err(err) = self.0.poll(wgpu::PollType::wait_indefinitely()) {
            log::error!("GPU drain failed: {err}");
        }
    }
}

// Field order is significant: detach the views and drain outstanding work
// before destroying the OpenXR images. Both swapchains use the same queue.
pub(crate) struct Chain<const N: usize> {
    targets: Vec<[wgpu::TextureView; N]>,
    _drain: Drain,
    chain: xr::Swapchain<xr::Vulkan>,
    rect: xr::Rect2Di,
    pub format: wgpu::TextureFormat,
    index: Option<usize>,
    pub updates: u64,
}

impl<const N: usize> Chain<N> {
    pub fn new(
        dev: &wgpu::Device,
        session: &xr::Session<xr::Vulkan>,
        [width, height]: [u32; 2],
    ) -> Result<Self> {
        let create = |usage| {
            session.create_swapchain(&xr::SwapchainCreateInfo {
                create_flags: xr::SwapchainCreateFlags::EMPTY,
                usage_flags: xr::SwapchainUsageFlags::COLOR_ATTACHMENT | usage,
                format: ash::vk::Format::R8G8B8A8_SRGB.as_raw() as u32,
                sample_count: 1,
                width,
                height,
                face_count: 1,
                array_size: N as u32,
                mip_count: 1,
            })
        };
        let mut format = wgpu::TextureFormat::Rgba8UnormSrgb;
        // MUTABLE_FORMAT allows a compatible R8G8B8A8_UNORM Vulkan view
        // of an sRGB image. Keep the native sRGB view on other runtimes.
        let chain = if N == 1 {
            match create(xr::SwapchainUsageFlags::MUTABLE_FORMAT) {
                Ok(chain) => {
                    format = format.remove_srgb_suffix();
                    chain
                }
                Err(err) => {
                    log::warn!("Mutable quad unsupported: {err}");
                    create(xr::SwapchainUsageFlags::EMPTY)?
                }
            }
        } else {
            create(xr::SwapchainUsageFlags::EMPTY)?
        };
        let rect = xr::Rect2Di {
            offset: Default::default(),
            extent: xr::Extent2Di {
                width: width as _,
                height: height as _,
            },
        };
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: N as _,
        };
        let targets = chain
            .enumerate_images()?
            .into_iter()
            .map(|image| unsafe { gpu::import(dev, image, size, format) })
            .collect();
        Ok(Self {
            targets,
            _drain: Drain(dev.clone()),
            chain,
            rect,
            format,
            index: None,
            updates: 0,
        })
    }

    pub fn acquired(&self) -> bool {
        self.index.is_some()
    }

    pub fn acquire(&mut self) -> Result<()> {
        if !self.acquired() {
            let index = self.chain.acquire_image()?;
            self.chain.wait_image(xr::Duration::INFINITE)?;
            self.index = Some(index as usize);
        }
        Ok(())
    }

    pub fn views(&self) -> &[wgpu::TextureView; N] {
        &self.targets[self.index.expect("Swapchain not acquired")]
    }

    pub fn release(&mut self) -> Result<()> {
        if self.index.take().is_some() {
            self.chain.release_image()?;
            self.updates += 1;
        }
        Ok(())
    }

    pub fn image(&self, layer: u32) -> xr::SwapchainSubImage<'_, xr::Vulkan> {
        xr::SwapchainSubImage::new()
            .swapchain(&self.chain)
            .image_array_index(layer)
            .image_rect(self.rect)
    }
}

/// Run on the NativeActivity main thread until Android or OpenXR requests exit.
pub fn run<A: Application>(app: AndroidApp, name: &str) -> Result<()> {
    info!("Starting {name}");
    // NativeActivity keeps both handles alive for the duration of android_main.
    let platform = unsafe { xr::AndroidPlatformInfo::new(app.vm_as_ptr(), app.activity_as_ptr()) };
    let entry = unsafe { xr::Entry::load(&platform)? };
    let mut extensions = xr::ExtensionSet::default();
    extensions.khr_android_create_instance = true;
    extensions.khr_vulkan_enable2 = true;
    let available = entry.enumerate_extensions().unwrap_or_default();
    extensions.khr_composition_layer_cylinder =
        A::QUAD_EXTENT.is_some() && available.khr_composition_layer_cylinder;
    extensions.fb_passthrough = A::PASSTHROUGH && available.fb_passthrough;
    extensions.fb_color_space = A::ANDROID_VIDEO && crate::color::supported(&available);
    extensions.ext_hand_tracking = A::HAND_TRACKING && available.ext_hand_tracking;
    extensions.fb_hand_tracking_aim =
        extensions.ext_hand_tracking && available.fb_hand_tracking_aim;
    let app_info = xr::ApplicationInfo {
        application_name: name,
        ..Default::default()
    };
    let instance = loop {
        match entry.create_instance(&app_info, &extensions, &[], &platform) {
            Ok(instance) => break instance,
            Err(e) => {
                let features = [
                    ("XR_FB_color_space", &mut extensions.fb_color_space),
                    (
                        "XR_FB_hand_tracking_aim",
                        &mut extensions.fb_hand_tracking_aim,
                    ),
                    ("XR_EXT_hand_tracking", &mut extensions.ext_hand_tracking),
                    (
                        "XR_KHR_composition_layer_cylinder",
                        &mut extensions.khr_composition_layer_cylinder,
                    ),
                    ("XR_FB_passthrough", &mut extensions.fb_passthrough),
                ];
                let Some((feature, enabled)) = features.into_iter().find(|(_, enabled)| **enabled)
                else {
                    return Err(e.into());
                };
                *enabled = false;
                log::warn!("Instance creation failed: {e}, retrying without {feature}");
            }
        }
    };
    let system = instance.system(xr::FormFactor::HEAD_MOUNTED_DISPLAY)?;
    let (dev, queue, binding) = gpu::connect(&instance, system, name, A::ANDROID_VIDEO)?;
    // The session and all child handles drop before the Vulkan device.
    let (session, mut waiter, mut stream) =
        unsafe { instance.create_session::<xr::Vulkan>(system, &binding)? };
    info!("Session created");
    let mut hands = A::HAND_TRACKING.then(|| crate::hands::Trackers::new(&session, system));
    let mut passthrough = crate::passthrough::Background::new(&instance, system);
    let input = (A::RIGHT_TRIGGER || A::RIGHT_CONTROLLER)
        .then(|| Input::new(&instance, &session, A::RIGHT_CONTROLLER))
        .transpose()?;
    let space =
        session.create_reference_space(xr::ReferenceSpaceType::LOCAL, xr::Posef::IDENTITY)?;
    let eyes = instance.enumerate_view_configuration_views(system, STEREO)?;
    ensure!(eyes.len() == 2, "Expected stereo");
    let width = eyes[0].recommended_image_rect_width;
    let height = eyes[0].recommended_image_rect_height;
    let format = ash::vk::Format::R8G8B8A8_SRGB.as_raw() as u32;
    let formats = session.enumerate_swapchain_formats()?;
    ensure!(formats.contains(&format), "RGBA8 sRGB unavailable");
    if A::ANDROID_VIDEO {
        crate::color::report(&session, &formats);
    }
    let mut eyes = Chain::<2>::new(&dev, &session, [width, height])?;
    let mut panel_limit = 0;
    let screen = if let Some(extent) = A::QUAD_EXTENT {
        let limits = instance.system_properties(system)?.graphics_properties;
        let [w, h] = extent;
        ensure!(
            w > 0
                && h > 0
                && w <= limits.max_swapchain_image_width
                && h <= limits.max_swapchain_image_height
                && w.max(h) <= dev.limits().max_texture_dimension_2d,
            "Unsupported quad extent {extent:?}"
        );
        panel_limit = A::MAX_PANELS.min(
            (limits.max_layer_count as usize)
                .saturating_sub(usize::from(extensions.fb_passthrough)),
        );
        ensure!(panel_limit > 0, "No panel layers available");
        let screen = Chain::<1>::new(&dev, &session, extent)?;
        info!(
            "Quad swapchain {w}x{h} RGBA8 sRGB view={:?} images={} max={}x{} layers={}",
            screen.format,
            screen.targets.len(),
            limits.max_swapchain_image_width,
            limits.max_swapchain_image_height,
            limits.max_layer_count
        );
        Some(screen)
    } else {
        None
    };
    let gpu = Gpu {
        device: &dev,
        queue: &queue,
        format: eyes.format,
        extent: [width, height],
        panel_limit,
        cylinder: extensions.khr_composition_layer_cylinder,
        quad: screen.as_ref().map(|s| QuadTarget {
            extent: A::QUAD_EXTENT.unwrap(),
            format: s.format,
        }),
    };
    let mut panels = Panels {
        slots: (0..panel_limit).map(|_| None).collect(),
        submitted: Vec::with_capacity(panel_limit),
        session: session.clone(),
        encoder: None,
        mesh_at: None,
        projection_front: false,
        foreground: None,
        overlay: None,
    };
    if let Some(screen) = screen {
        panels.slots[0] = Some(screen);
        info!(
            "Panels limit={panel_limit} cylinder={} (XR_KHR_composition_layer_cylinder)",
            gpu.cylinder
        );
    }
    let mut previous = None;
    let mut renderer = A::new(&gpu);
    info!("Stereo swapchain {width}x{height}x2");
    let mut focused = false;
    let mut interrupted = false;
    let mut running = false;
    let mut events = xr::EventDataBuffer::new();
    let mut count = 0u64;
    let mut start = Instant::now();
    let mut last = start;

    loop {
        let mut destroy = false;
        app.poll_events(
            Some(Duration::from_millis(if running { 0 } else { 20 })),
            |event| {
                if matches!(event, PollEvent::Main(MainEvent::Destroy)) {
                    destroy = true;
                }
            },
        );
        if destroy {
            return Ok(());
        }
        while let Some(event) = instance.poll_event(&mut events)? {
            match event {
                xr::Event::SessionStateChanged(e) => {
                    info!("Session {:?}", e.state());
                    focused = e.state() == xr::SessionState::FOCUSED;
                    interrupted |= !focused;
                    match e.state() {
                        xr::SessionState::READY => {
                            session.begin(STEREO)?;
                            running = true;
                        }
                        xr::SessionState::STOPPING => {
                            passthrough.stop();
                            session.end()?;
                            running = false;
                            count = 0;
                        }
                        xr::SessionState::EXITING | xr::SessionState::LOSS_PENDING => {
                            return Ok(());
                        }
                        _ => {}
                    }
                }
                xr::Event::InstanceLossPending(_) => return Ok(()),
                xr::Event::PassthroughStateChangedFB(e) => passthrough.state_changed(e.flags()),
                _ => {}
            }
        }
        if !running {
            continue;
        }
        let frame = waiter.wait()?;
        stream.begin()?;
        let time = frame.predicted_display_time;
        if !frame.should_render {
            interrupted = true;
            stream.end(time, BLACK, &[])?;
            count = 0;
            continue;
        }
        let (flags, views) = session.locate_views(STEREO, time, &space)?;
        if views.len() != 2
            || !flags.contains(
                xr::ViewStateFlags::POSITION_VALID | xr::ViewStateFlags::ORIENTATION_VALID,
            )
        {
            interrupted = true;
            stream.end(time, BLACK, &[])?;
            count = 0;
            continue;
        }
        // Deliver a neutral frame after a gap, even if focus was lost
        // and restored between two render calls.
        let live = !std::mem::take(&mut interrupted) && focused;
        let (right_trigger, controller) = match &input {
            Some(input) if live => input.sample(&session, &space, time)?,
            _ => (None, None),
        };
        let mut encoder = None;
        panels.submitted.clear();
        panels.mesh_at = None;
        panels.projection_front = false;
        panels.foreground = None;
        let mut requested = false;
        let mut frame = Frame {
            passthrough: &mut requested,
            gpu: &gpu,
            predicted_display_time: time,
            views: [views[0], views[1]],
            right_trigger,
            controller,
            hands: match &mut hands {
                Some(hands) if live => hands.sample(&space, time),
                _ => [None; 2],
            },
            eyes: &mut eyes,
            panels: &mut panels,
            encoder: &mut encoder,
        };
        if A::QUAD_EXTENT.is_none() {
            frame.projection()?;
        }
        renderer.render(frame);
        let overlay = panels.overlay.as_ref().is_some_and(Chain::acquired);
        let project = eyes.acquired()
            && (panels.mesh_at.is_some()
                || panels.submitted.iter().all(|(_, q, _)| q.over_projection));
        // The compositor orders its reads after this shared-queue submit.
        // A CPU wait is only needed at teardown.
        let submitted = if encoder.is_some() || panels.encoder.is_some() {
            queue
                .submit(
                    [encoder, panels.encoder.take()]
                        .into_iter()
                        .flatten()
                        .map(wgpu::CommandEncoder::finish),
                )
                .is_some()
        } else {
            true
        };
        eyes.release()?;
        panels.release()?;
        if !submitted {
            stream.end(time, BLACK, &[])?;
            anyhow::bail!("Vulkan submission failed");
        }
        let stereo = stereo_views(&eyes, &views);
        let underlay = passthrough.layer(&session, requested);
        let projection = xr::CompositionLayerProjection::new()
            .layer_flags(
                if underlay.is_some() || panels.mesh_at.is_some() || panels.projection_front {
                    xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA
                } else {
                    xr::CompositionLayerFlags::EMPTY
                },
            )
            .space(&space)
            .views(&stereo);
        let mesh_views = panels
            .overlay
            .as_ref()
            .map(|chain| stereo_views(chain, &views));
        let mesh_layer = mesh_views.as_ref().map(|views| {
            xr::CompositionLayerProjection::new()
                .layer_flags(xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA)
                .space(&space)
                .views(views)
        });
        let native = panels.layers(&space);
        let mut layers: Vec<&xr::CompositionLayerBase<'_, xr::Vulkan>> =
            Vec::with_capacity(2 + native.len());
        if let Some(layer) = underlay {
            layers.push(layer);
        }
        let offset = layers.len();
        for panel in &native {
            layers.push(panel.base());
        }
        if let Some(at) = panels.mesh_at {
            layers.insert(offset + at, mesh_layer.as_ref().unwrap_or(&projection));
        }
        if project && (panels.mesh_at.is_none() || overlay) {
            let at = if panels.projection_front {
                layers.len() - usize::from(panels.foreground.is_some())
            } else {
                offset
            };
            layers.insert(at, &projection);
        }
        let cylinders = panels.submitted.iter().filter(|p| p.2 > 0.).count();
        let quad = native.len() > cylinders;
        let mr = underlay.is_some();
        let mesh = panels.mesh_at.is_some();
        let mode = (
            project,
            quad,
            mr,
            native.len(),
            cylinders,
            mesh,
            panels.projection_front,
        );
        match stream.end(time, BLACK, &layers) {
            Err(
                err @ (xr::sys::Result::ERROR_LAYER_INVALID
                | xr::sys::Result::ERROR_LAYER_LIMIT_EXCEEDED),
            ) if mr => {
                log::warn!("Passthrough composition rejected: {err}, using VR");
                passthrough
                    .state_changed(xr::PassthroughStateChangedFlagsFB::NON_RECOVERABLE_ERROR);
                continue;
            }
            result => result?,
        }
        if previous != Some(mode) || (!native.is_empty() && count % 180 == 0) {
            info!(
                "Submitted CompositionLayerProjection={project} CompositionLayerQuad={quad} quad_updates={} CompositionLayerPassthroughFB={mr} panels={} cylinders={cylinders} mesh={mesh} projection_front={}",
                panels
                    .slots
                    .iter()
                    .flatten()
                    .map(|s| s.updates)
                    .sum::<u64>(),
                native.len(),
                panels.projection_front
            );
            previous = Some(mode);
        }
        let now = Instant::now();
        if count == 0 || now.duration_since(last) > Duration::from_millis(500) {
            start = now;
            count = 0;
        }
        last = now;
        count += 1;
        if count == 1 || count % 180 == 0 {
            info!(
                "Stereo frames={count} elapsed={:.2}s {flags:?} left={:?}",
                start.elapsed().as_secs_f32(),
                views[0].pose
            );
        }
    }
}

fn stereo_views<'a>(
    chain: &'a Chain<2>,
    views: &[xr::View],
) -> [xr::CompositionLayerProjectionView<'a, xr::Vulkan>; 2] {
    [0usize, 1].map(|i| {
        xr::CompositionLayerProjectionView::new()
            .pose(views[i].pose)
            .fov(views[i].fov)
            .sub_image(chain.image(i as _))
    })
}
