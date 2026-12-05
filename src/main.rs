mod cli;
mod config;
mod dashboard;
mod gui;
mod monitors;

use eframe::egui;
use gui::app::MonitorApp;

fn main() -> eframe::Result {
    if std::env::args().any(|arg| arg == "--cli") {
        cli::run();
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 700.0])
            .with_min_inner_size([700.0, 500.0]),

        renderer: eframe::Renderer::Glow,

        ..Default::default()
    };

    eframe::run_native(
        "System Monitor",
        options,
        Box::new(|cc| Ok(Box::new(MonitorApp::new(cc)))),
    )
}
