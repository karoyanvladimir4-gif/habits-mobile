//! Habits for Android: Slint views, view-model and composition root.
//!
//! The same crate builds:
//! * `libhabits_mobile.so` (a `cdylib` loaded by Android's `NativeActivity`)
//!   with `android_main` as the entry point;
//! * `habits-mobile-preview`, a desktop binary that opens the identical phone
//!   UI in a 390×844 window for development and UI checks.

slint::include_modules!();

mod android_native;
mod controller;
mod format;
mod i18n;
mod services;

use std::error::Error;

pub use controller::AppController;
#[cfg(target_os = "android")]
pub use services::configure_android_storage;
pub use services::{AppServices, build_services, default_data_dir};

/// Opens the local database, builds services and runs the phone UI.
pub fn run() -> Result<(), Box<dyn Error>> {
    init_tracing();
    let data_dir = default_data_dir();
    install_panic_hook(data_dir.clone());
    let services = build_services(data_dir)?;
    let ui = AppWindow::new()?;
    let controller = AppController::new(ui.as_weak(), services);
    controller.bind_callbacks();
    controller.initialize();
    ui.run()?;
    Ok(())
}

/// Desktop preview: the identical UI in a phone-sized window.
#[cfg(not(target_os = "android"))]
pub fn run_preview(width: f32, height: f32) -> Result<(), Box<dyn Error>> {
    use slint::ComponentHandle as _;

    init_tracing();
    let data_dir = default_data_dir();
    install_panic_hook(data_dir.clone());
    let services = build_services(data_dir)?;
    let ui = AppWindow::new()?;
    ui.window().set_size(slint::LogicalSize::new(width, height));
    let controller = AppController::new(ui.as_weak(), services);
    controller.bind_callbacks();
    controller.initialize();
    ui.run()?;
    Ok(())
}

/// Writes a local crash report next to the database if Rust panics. Nothing is
/// sent anywhere automatically: the user can inspect or share the file by hand.
fn install_panic_hook(data_dir: std::path::PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|value| (*value).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "неизвестная ошибка".to_owned());
        let location = info
            .location()
            .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()))
            .unwrap_or_default();
        let report = format!(
            "Habits {} — локальный отчёт о сбое\nВремя: {}\nГде: {location}\nСообщение: {message}\n\nОтчёт сохранён только на этом устройстве. Его можно передать разработчику вручную.\n",
            env!("CARGO_PKG_VERSION"),
            chrono::Local::now().to_rfc3339(),
        );
        let _ = std::fs::create_dir_all(&data_dir);
        let _ = std::fs::write(data_dir.join(format!("crash-report-{stamp}.txt")), report);
        previous(info);
    }));
}

fn init_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
}

/// Entry point looked up by `android-activity`'s `NativeActivity` glue.
/// The `no_mangle` attribute is the only unsafe-adjacent item in the workspace;
/// it is required so the Android loader can find `android_main` by name.
#[cfg(target_os = "android")]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    // Storage paths and JNI handles must be read before `app` is moved into Slint.
    let (data_dir, exports_dir) = android_storage_paths(&app);
    configure_android_storage(data_dir.clone(), exports_dir);
    android_native::configure(app.vm_as_ptr(), app.activity_as_ptr());

    if let Err(error) = slint::android::init(app) {
        write_startup_error(&data_dir, &format!("Slint init failed: {error}"));
        return;
    }
    if let Err(error) = run() {
        write_startup_error(&data_dir, &format!("Startup failed: {error}"));
    }
}

/// Private storage for the database/backups; the app's external files folder
/// for exports so they are reachable over USB or a file manager.
#[cfg(target_os = "android")]
fn android_storage_paths(
    app: &slint::android::AndroidApp,
) -> (std::path::PathBuf, std::path::PathBuf) {
    let internal = app
        .internal_data_path()
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let data_dir = internal.join("Habits");
    let exports_dir = app
        .external_data_path()
        .map_or_else(|| data_dir.clone(), |path| path.join("Habits"));
    (data_dir, exports_dir)
}

#[cfg(target_os = "android")]
fn write_startup_error(data_dir: &std::path::Path, message: &str) {
    let _ = std::fs::create_dir_all(data_dir);
    let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let _ = std::fs::write(
        data_dir.join("startup-error.log"),
        format!("[{stamp}] {message}\n"),
    );
}
