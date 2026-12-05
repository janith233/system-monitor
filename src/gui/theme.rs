use eframe::egui;

pub fn apply_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();

    visuals.panel_fill = egui::Color32::from_rgb(18, 22, 28);

    visuals.window_fill = egui::Color32::from_rgb(25, 30, 38);

    visuals.selection.bg_fill = egui::Color32::from_rgb(37, 99, 235);

    ctx.set_visuals(visuals);
}
