use eframe::egui;
use zona_installer::app::{Event, ViewModel};

/// Width of the sliding settings sheet.
const PANEL_WIDTH: f32 = 320.0;

/// How long the slide animation takes, in seconds.
const ANIMATION_TIME: f32 = 0.22;

/// Renders the settings as a right-hand sheet that slides over the launcher.
///
/// The sheet is an overlay, not an `egui::SidePanel`: the launcher stays put
/// underneath it while the sheet glides in and dims the rest of the screen.
pub fn draw(ctx: &egui::Context, view: &ViewModel, events: &mut Vec<Event>) {
    let open = view.settings_open;
    let t = ctx.animate_bool_with_time(
        egui::Id::new("settings_sheet_animation"),
        open,
        ANIMATION_TIME,
    );
    if t <= 0.0 {
        return;
    }

    let screen = ctx.screen_rect();
    let panel_rect = egui::Rect::from_min_size(
        egui::pos2(screen.max.x - PANEL_WIDTH * t, screen.min.y),
        egui::vec2(PANEL_WIDTH, screen.height()),
    );

    // A click-anywhere-to-close scrim behind the sheet. It only intercepts
    // clicks while the sheet is actually open, so closing clicks aren't re-queued.
    if open {
        let backdrop = egui::Area::new(egui::Id::new("settings_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .default_size(screen.size())
            .show(ctx, |ui| {
                let response = ui.allocate_rect(screen, egui::Sense::click());
                ui.painter().rect_filled(
                    screen,
                    egui::CornerRadius::ZERO,
                    egui::Color32::from_black_alpha((0.35 * t * 255.0) as u8),
                );
                response
            })
            .inner;
        if backdrop.clicked() {
            events.push(Event::CloseSettings);
        }
    }

    egui::Area::new(egui::Id::new("settings_sheet"))
        .order(egui::Order::Foreground)
        .fixed_pos(panel_rect.min)
        .default_size(panel_rect.size())
        .constrain(false)
        .show(ctx, |ui| {
            let style = ui.style().clone();
            let frame = egui::Frame::new()
                .fill(style.visuals.panel_fill)
                .stroke(egui::Stroke::new(
                    1.0_f32,
                    style.visuals.widgets.noninteractive.bg_stroke.color,
                ))
                .inner_margin(egui::Margin::symmetric(16, 12))
                .shadow(egui::epaint::Shadow {
                    offset: [-8, 0],
                    blur: 24,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(90),
                });

            frame.show(ui, |ui| {
                ui.set_min_size(ui.available_size());

                ui.horizontal(|ui| {
                    ui.heading("Settings");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            events.push(Event::CloseSettings);
                        }
                    });
                });

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(12.0);

                ui.label(egui::RichText::new("Shortcuts").size(13.0).weak());
                ui.add_space(6.0);

                let shortcut =
                    egui::Button::new("Create desktop shortcut").min_size(egui::vec2(0.0, 34.0));
                if ui
                    .add_sized([ui.available_width(), 34.0], shortcut)
                    .clicked()
                {
                    events.push(Event::CreateShortcut);
                }

                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new("The shortcut appears on your desktop.")
                        .size(12.0)
                        .weak(),
                );
            });
        });
}
