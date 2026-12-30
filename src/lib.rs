mod gpu;
#[cfg(feature = "xr-operator")]
mod operator;
mod triangle;

use android_activity::{AndroidApp, MainEvent, PollEvent};
use anyhow::{Result, ensure};
use log::info;
use openxr as xr;
use std::time::{Duration, Instant};
use triangle::position;

const STEREO: xr::ViewConfigurationType = xr::ViewConfigurationType::PRIMARY_STEREO;
const BLACK: xr::EnvironmentBlendMode = xr::EnvironmentBlendMode::OPAQUE;

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_tag("XRM0")
            .with_max_level(log::LevelFilter::Info),
    );
    std::panic::set_hook(Box::new(|panic| log::error!("{panic}")));
    if let Err(err) = run(app) {
        log::error!("{err:#}");
    }
}

fn run(app: AndroidApp) -> Result<()> {
    info!("Starting XR M0");
    // NativeActivity keeps both handles alive for the duration of android_main.
    let platform = unsafe { xr::AndroidPlatformInfo::new(app.vm_as_ptr(), app.activity_as_ptr()) };
    let entry = unsafe { xr::Entry::load(&platform)? };
    let mut extensions = xr::ExtensionSet::default();
    extensions.khr_android_create_instance = true;
    extensions.khr_vulkan_enable2 = true;
    let instance = entry.create_instance(
        &xr::ApplicationInfo {
            application_name: "XR M0",
            ..Default::default()
        },
        &extensions,
        &[],
        &platform,
    )?;
    let system = instance.system(xr::FormFactor::HEAD_MOUNTED_DISPLAY)?;
    let (dev, queue, binding) = gpu::connect(&instance, system)?;
    // The session and all child handles drop before the Vulkan device.
    let (session, mut waiter, mut stream) =
        unsafe { instance.create_session::<xr::Vulkan>(system, &binding)? };
    info!("Session created");
    #[cfg(feature = "xr-operator")]
    let mut trigger = operator::Trigger::new(&instance, &session)?;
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
    let targets: Vec<_> = chain
        .enumerate_images()?
        .into_iter()
        .map(|image| unsafe { gpu::import(&dev, image, size, color) })
        .collect();
    let mut triangle = triangle::Triangle::new(&dev, color);
    info!("Stereo swapchain {width}x{height}x2");
    let mut running = false;
    let mut events = xr::EventDataBuffer::new();
    let mut count = 0u64;
    let mut start = Instant::now();
    let mut last = start;
    let result = (|| -> Result<()> {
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
            #[cfg(feature = "xr-operator")]
            if trigger.pressed(&session)? {
                triangle.green = !triangle.green;
                info!("Right trigger pressed, green={}", triangle.green);
            }
            let index = chain.acquire_image()? as usize;
            chain.wait_image(xr::Duration::INFINITE)?;
            triangle.draw(&dev, &queue, &targets[index], &views);
            // Both passes are submitted on the graphics binding's queue before release.
            chain.release_image()?;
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
                    "Stereo frames={count} elapsed={:.2}s {flags:?} IPD={:.1}mm left={:?}",
                    start.elapsed().as_secs_f32(),
                    position(&views[0]).distance(position(&views[1])) * 1000.,
                    views[0].pose
                );
            }
        }
    })();
    drop(targets);
    dev.poll(wgpu::PollType::wait_indefinitely())?;
    result
}
