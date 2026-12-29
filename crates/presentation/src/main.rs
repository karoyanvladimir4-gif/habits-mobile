//! Desktop preview of the phone UI: `habits-mobile-preview [WIDTH HEIGHT]`.
//!
//! Opens the identical Slint UI in a phone-sized window (390×844 by default)
//! and stores its data in `%APPDATA%\HabitsMobile` (override with
//! `HABITS_DATA_DIR`). It is a development convenience; the Android app is
//! built from the library target of this crate.

fn main() {
    let mut args = std::env::args().skip(1);
    let width = args
        .next()
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(390.0);
    let height = args
        .next()
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(844.0);

    if let Err(error) = habits_mobile::run_preview(width, height) {
        eprintln!("Не удалось запустить предпросмотр: {error}");
        std::process::exit(1);
    }
}
