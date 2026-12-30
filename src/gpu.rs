use android_activity::AndroidApp;
use anyhow::{Context, Result, ensure};
use ash::vk::{self, Handle};
use openxr as xr;
use std::ffi::CStr;
use wgpu_hal::vulkan;

// Other AHB dependencies (external memory and dedicated allocation) are core in 1.1.
fn android_video(
    instance: &ash::Instance,
    physical: vk::PhysicalDevice,
    exts: &mut Vec<&'static CStr>,
) -> Result<()> {
    let required = [
        ash::android::external_memory_android_hardware_buffer::NAME,
        ash::ext::queue_family_foreign::NAME,
    ];
    let available = unsafe { instance.enumerate_device_extension_properties(physical)? };
    for ext in required {
        ensure!(
            available
                .iter()
                .any(|p| p.extension_name_as_c_str() == Ok(ext)),
            "Missing {ext:?}"
        );
    }
    let mut ycbcr = vk::PhysicalDeviceSamplerYcbcrConversionFeatures::default();
    let mut query = vk::PhysicalDeviceFeatures2::default().push_next(&mut ycbcr);
    unsafe { instance.get_physical_device_features2(physical, &mut query) };
    ensure!(
        ycbcr.sampler_ycbcr_conversion != 0,
        "Missing samplerYcbcrConversion"
    );
    for ext in required {
        if !exts.contains(&ext) {
            exts.push(ext);
        }
    }
    Ok(())
}

pub fn connect(
    xr: &xr::Instance,
    system: xr::SystemId,
    name: &str,
    request_video: bool,
) -> Result<(wgpu::Device, wgpu::Queue, xr::vulkan::SessionCreateInfo)> {
    let requirements = xr.graphics_requirements::<xr::Vulkan>(system)?;
    ensure!(
        requirements.min_api_version_supported <= xr::Version::new(1, 1, 0),
        "Vulkan 1.1 insufficient"
    );
    let version = vk::API_VERSION_1_1;
    let flags = wgpu::InstanceFlags::empty();
    // XR chooses the physical device and augments the extension lists. HAL takes
    // ownership of the resulting instance and logical device, on the same queue.
    unsafe {
        let entry = ash::Entry::load()?;
        let proc_addr = std::mem::transmute::<
            vk::PFN_vkGetInstanceProcAddr,
            xr::sys::platform::VkGetInstanceProcAddr,
        >(entry.static_fn().get_instance_proc_addr);
        let exts = vulkan::Instance::desired_extensions(&entry, version, flags)?;
        let names: Vec<_> = exts.iter().map(|s| s.as_ptr()).collect();
        let name = std::ffi::CString::new(name)?;
        let app = vk::ApplicationInfo::default()
            .application_name(&name)
            .api_version(version);
        let info = vk::InstanceCreateInfo::default()
            .application_info(&app)
            .enabled_extension_names(&names);
        let instance = xr
            .create_vulkan_instance(system, proc_addr, (&raw const info).cast())?
            .map_err(vk::Result::from_raw)?;
        let raw = ash::Instance::load(entry.static_fn(), vk::Instance::from_raw(instance as _));
        let hal = vulkan::Instance::from_raw(
            entry,
            raw,
            version,
            AndroidApp::sdk_version() as u32,
            None,
            exts,
            flags,
            Default::default(),
            false,
            Default::default(),
            None,
            None,
        )?;
        let physical_device = xr.vulkan_graphics_device(system, instance)?;
        let physical = vk::PhysicalDevice::from_raw(physical_device as _);
        let family = hal
            .shared_instance()
            .raw_instance()
            .get_physical_device_queue_family_properties(physical)
            .iter()
            .position(|q| {
                q.queue_flags
                    .contains(vk::QueueFlags::GRAPHICS | vk::QueueFlags::COMPUTE)
            })
            .context("No graphics queue")? as u32;
        let exposed = hal
            .expose_adapter(physical)
            .context("XR GPU unsupported by wgpu")?;
        let adapter = &exposed.adapter;
        let desc = wgpu::DeviceDescriptor::default();
        let features = desc.required_features;
        let mut exts = adapter.required_device_extensions(features);
        let base = exts.len();
        let video = request_video
            && match android_video(hal.shared_instance().raw_instance(), physical, &mut exts) {
                Ok(()) => true,
                Err(err) => {
                    log::warn!("Android video unavailable: {err}");
                    false
                }
            };
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&[1.0])];
        let create = |exts: &[&'static CStr], video: bool| {
            let names: Vec<_> = exts.iter().map(|s| s.as_ptr()).collect();
            let mut supported = adapter.physical_device_features(exts, features);
            let mut info = supported.add_to_device_create(
                vk::DeviceCreateInfo::default()
                    .queue_create_infos(&queues)
                    .enabled_extension_names(&names),
            );
            // wgpu-hal 31.0.1 does not chain this core 1.1 feature.
            let mut conversion = vk::PhysicalDeviceSamplerYcbcrConversionFeatures::default()
                .sampler_ycbcr_conversion(true);
            if video {
                info = info.push_next(&mut conversion);
            }
            xr.create_vulkan_device(system, proc_addr, physical_device, (&raw const info).cast())
        };
        let device = match create(&exts, video)? {
            Ok(device) => {
                if video {
                    log::info!("Android video enabled: AHB, FOREIGN, samplerYcbcrConversion");
                }
                device
            }
            Err(err) if video => {
                log::warn!(
                    "Android video device request rejected: {:?}",
                    vk::Result::from_raw(err)
                );
                exts.truncate(base);
                create(&exts, false)?.map_err(vk::Result::from_raw)?
            }
            Err(err) => return Err(vk::Result::from_raw(err).into()),
        };
        let raw = ash::Device::load(
            hal.shared_instance().raw_instance().fp_v1_0(),
            vk::Device::from_raw(device as _),
        );
        let open = adapter.device_from_raw(
            raw,
            None,
            &exts,
            features,
            &desc.required_limits,
            &desc.memory_hints,
            family,
            0,
        )?;
        let gpu = wgpu::Instance::from_hal::<vulkan::Api>(hal);
        let adapter = gpu.create_adapter_from_hal(exposed);
        log::info!("wgpu {:?}", adapter.get_info());
        let (dev, queue) = adapter.create_device_from_hal(open, &desc)?;
        Ok((
            dev,
            queue,
            xr::vulkan::SessionCreateInfo {
                instance,
                physical_device,
                device,
                queue_family_index: family,
                queue_index: 0,
            },
        ))
    }
}

// The runtime owns these images. Drop all views and drain wgpu before destroying the swapchain.
pub unsafe fn import<const N: usize>(
    dev: &wgpu::Device,
    image: u64,
    size: wgpu::Extent3d,
    format: wgpu::TextureFormat,
) -> [wgpu::TextureView; N] {
    let dimension = wgpu::TextureDimension::D2;
    let texture = unsafe {
        let hal = dev.as_hal::<vulkan::Api>().unwrap();
        let raw = hal.texture_from_raw(
            vk::Image::from_raw(image),
            &wgpu_hal::TextureDescriptor {
                label: None,
                size,
                format,
                dimension,
                mip_level_count: 1,
                sample_count: 1,
                usage: wgpu::TextureUses::COLOR_TARGET,
                memory_flags: wgpu_hal::MemoryFlags::empty(),
                view_formats: vec![],
                texture_binding_view_dimension: None,
            },
            Some(Box::new(|| {})),
            vulkan::TextureMemory::External,
        );
        drop(hal);
        dev.create_texture_from_hal::<vulkan::Api>(
            raw,
            &wgpu::TextureDescriptor {
                label: None,
                size,
                format,
                dimension,
                mip_level_count: 1,
                sample_count: 1,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::TextureUses::UNINITIALIZED,
            false,
        )
    };
    std::array::from_fn(|eye| {
        texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2),
            base_array_layer: eye as u32,
            array_layer_count: Some(1),
            ..Default::default()
        })
    })
}
