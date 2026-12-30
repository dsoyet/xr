use crate::{Application, Frame, Gpu, gpu, input::Input};
use android_activity::{AndroidApp, MainEvent, PollEvent};
use anyhow::{Result, ensure};
use log::info;
use openxr as xr;
use std::time::{Duration, Instant};

const STEREO: xr::ViewConfigurationType = xr::ViewConfigurationType::PRIMARY_STEREO;
const BLACK: xr::EnvironmentBlendMode = xr::EnvironmentBlendMode::OPAQUE;

struct Drain<'a>(&'a wgpu::Device);

impl Drop for Drain<'_> {
    fn drop(&mut self) {
        if let Err(err) = self.0.poll(wgpu::PollType::wait_indefinitely()) {
            log::error!("GPU drain failed: {err}");
        }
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
    let instance = entry.create_instance(
        &xr::ApplicationInfo {
            application_name: name,
            ..Default::default()
        },
        &extensions,
        &[],
        &platform,
    )?;
    let system = instance.system(xr::FormFactor::HEAD_MOUNTED_DISPLAY)?;
    let (dev, queue, binding) = gpu::connect(&instance, system, name, A::ANDROID_VIDEO)?;
    // The session and all child handles drop before the Vulkan device.
    let (session, mut waiter, mut stream) =
        unsafe { instance.create_session::<xr::Vulkan>(system, &binding)? };
    info!("Session created");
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
    ensure!(
        session.enumerate_swapchain_formats()?.contains(&format),
        "RGBA8 sRGB unavailable"
    );
    let mut chain = session.create_swapchain(&xr::SwapchainCreateInfo {
        create_flags: xr::SwapchainCreateFlags::EMPTY,
        usage_flags: xr::SwapchainUsageFlags::COLOR_ATTACHMENT,
        format,
        sample_count: 1,
        width,
        height,
        face_count: 1,
        array_size: 2,
        mip_count: 1,
    })?;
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
        depth_or_array_layers: 2,
    };
    let color = wgpu::TextureFormat::Rgba8UnormSrgb;
    let gpu = Gpu {
        device: &dev,
        queue: &queue,
        format: color,
        extent: [width, height],
    };
    // Locals drop in reverse order: app, views, GPU drain, chain, session, device.
    let _drain = Drain(&dev);
    let targets: Vec<_> = chain
        .enumerate_images()?
        .into_iter()
        .map(|image| unsafe { gpu::import(&dev, image, size, color) })
        .collect();
    let mut renderer = A::new(&gpu);
    info!("Stereo swapchain {width}x{height}x2");
    let mut focused = false;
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
                    match e.state() {
                        xr::SessionState::READY => {
                            session.begin(STEREO)?;
                            running = true;
                        }
                        xr::SessionState::STOPPING => {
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
            stream.end(time, BLACK, &[])?;
            count = 0;
            continue;
        }
        let (right_trigger, controller) = match &input {
            Some(input) if focused => input.sample(&session, &space, time)?,
            _ => (None, None),
        };
        let index = chain.acquire_image()? as usize;
        chain.wait_image(xr::Duration::INFINITE)?;
        let mut encoder = dev.create_command_encoder(&Default::default());
        renderer.render(Frame {
            gpu: &gpu,
            predicted_display_time: time,
            views: [views[0], views[1]],
            right_trigger,
            controller,
            targets: &targets[index],
            encoder: &mut encoder,
        });
        // Use the queue bound to the session. The compositor orders its
        // reads after this submit; a CPU wait is only needed at teardown.
        let submission = queue.submit([encoder.finish()]);
        chain.release_image()?;
        if submission.is_none() {
            stream.end(time, BLACK, &[])?;
            anyhow::bail!("Vulkan submission failed");
        }
        let layers = [0usize, 1].map(|i| {
            xr::CompositionLayerProjectionView::new()
                .pose(views[i].pose)
                .fov(views[i].fov)
                .sub_image(
                    xr::SwapchainSubImage::new()
                        .swapchain(&chain)
                        .image_array_index(i as _)
                        .image_rect(rect),
                )
        });
        stream.end(
            time,
            BLACK,
            &[&xr::CompositionLayerProjection::new()
                .space(&space)
                .views(&layers)],
        )?;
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
