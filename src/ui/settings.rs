use eframe::egui;
use zona_installer::app::{Event, ViewModel};

pub fn draw(ctx: &egui::Context, _view: &ViewModel, events: &mut Vec<Event>) {
    egui::Window::new("Settings")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            if ui.button("Create shortcut").clicked() {
                events.push(Event::CreateShortcut);
            }
            if ui.button("Close").clicked() {
                events.push(Event::CloseSettings);
            }
        });
}
