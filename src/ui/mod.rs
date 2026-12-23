//! The settings window. It runs as a program of its own, so none of it stays in memory while playing.
mod app;
mod customize;
mod editor;
mod scene;
mod theme;
mod widgets;

pub use app::App;

use eframe::egui;

pub fn run() -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(crate::NAME)
            .with_inner_size([1180.0, 800.0])
            .with_min_inner_size([940.0, 640.0])
            .with_icon(egui::IconData { rgba: crate::logo::rgba(64), width: 64, height: 64 }),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(crate::NAME, options, Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx, crate::config::file()))))).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
