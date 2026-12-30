mod triangle;

use xr_runtime::AndroidApp;

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_tag("XRM0")
            .with_max_level(log::LevelFilter::Info),
    );
    std::panic::set_hook(Box::new(|panic| log::error!("{panic}")));
    if let Err(err) = xr_runtime::run::<triangle::Triangle>(app, "XR M0") {
        log::error!("{err:#}");
    }
}
