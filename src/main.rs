#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    use eframe::egui;

    if std::env::args().any(|a| a == "--version") {
        println!("guia-tft {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("guia-tft")
            .with_inner_size([1180.0, 800.0])
            .with_min_inner_size([820.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native("Guía TFT", options, Box::new(|cc| Ok(Box::new(guia_tft::app::App::desktop(&cc.egui_ctx)))))
}

#[cfg(target_arch = "wasm32")]
fn main() {}
