use openxr as xr;

pub fn supported(available: &xr::ExtensionSet) -> bool {
    let extensions: Vec<_> = available
        .names()
        .into_iter()
        .filter_map(|name| std::str::from_utf8(name).ok())
        .map(|name| name.trim_end_matches('\0'))
        .filter(|name| name.contains("color") || name.contains("hdr"))
        .collect();
    log::info!("XR color extensions={extensions:?}");
    available.fb_color_space
}

pub fn report(session: &xr::Session<xr::Vulkan>, formats: &[u32]) {
    let formats: Vec<_> = formats
        .iter()
        .map(|&f| ash::vk::Format::from_raw(f as i32))
        .collect();
    let spaces = session
        .instance()
        .exts()
        .fb_color_space
        .as_ref()
        .map(|_| session.enumerate_color_spaces());
    // XR_FB_color_space names gamuts. Neither it nor a high-precision
    // swapchain specifies a PQ/HLG presentation transfer function.
    log::info!("XR color formats={formats:?} spaces={spaces:?}");
    log::info!("XR output=R8G8B8A8_SRGB gamut=runtime-default native_hdr=false");
}
