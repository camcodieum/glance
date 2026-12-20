#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod explorer;
mod preview;
mod settings;
mod theme;
mod win;

use eframe::egui;

fn main() -> eframe::Result<()> {
    if !win::claim_single_instance() {
        return Ok(()); // already running: Alt+Shift+G or the tray icon shows it
    }
    let store = settings::Store::load();

    let mut vp = egui::ViewportBuilder::default()
        .with_title("Glance")
        .with_app_id("Glance")
        .with_inner_size(store.settings.window_size())
        .with_min_inner_size([260.0, 42.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_taskbar(false)
        .with_resizable(true);
    if store.settings.always_on_top {
        vp = vp.with_always_on_top();
    }
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-32.png")) {
        vp = vp.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport: vp,
        persist_window: true,
        ..Default::default()
    };
    eframe::run_native(
        "Glance",
        options,
        Box::new(move |cc| Ok(Box::new(app::GlanceApp::new(cc, store)))),
    )
}
