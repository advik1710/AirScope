//! AirScope for Windows: a native live aircraft map, drawn with OpenGL and no web view.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod airports;
mod api;
mod app;
#[cfg(feature = "capture")]
mod capture;
mod fields;
mod location;
mod map;
mod photos;
mod route_search;
mod routes;
mod settings;
mod theme;
mod tiles;
mod updates;

use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW, SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};

fn main() {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("AirScope")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([820.0, 520.0])
            .with_icon(icon),
        multisampling: 4,
        centered: true,
        system_font_fallback: true,
        ..Default::default()
    };
    if let Err(error) = eframe::run_native("AirScope", options, Box::new(|context| Ok(Box::new(app::App::new(context, reduced_motion()))))) {
        show_error(&format!("AirScope could not open its window. Updating your graphics driver may help.\n\nDetails: {error}"));
    }
}

/// Follows "Animation effects" in Windows accessibility settings.
fn reduced_motion() -> bool {
    let mut animations: i32 = 1;
    // SAFETY: this query writes one BOOL to the pointer, which outlives the call.
    let read = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut animations).cast(), 0) };
    read != 0 && animations == 0
}

fn show_error(message: &str) {
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (message, title) = (wide(message), wide("AirScope"));
    // SAFETY: both strings end in a null and outlive the call.
    unsafe { MessageBoxW(std::ptr::null_mut(), message.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
}
