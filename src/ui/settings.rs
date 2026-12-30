use eframe::egui;
use zona_installer::app::{Event, ViewModel};

const PANEL_WIDTH: f32 = 320.0;

/// How long the slide animation takes, in seconds.
const ANIMATION_TIME: f32 = 0.22;

#[cfg(test)]
const CREATE_KEY: &str = "__settings_create_shortcut__";
#[cfg(test)]
const ADD_KEY: &str = "__settings_add_to_steam__";
#[cfg(test)]
const REMOVE_KEY: &str = "__settings_remove_from_steam__";
#[cfg(test)]
const DEBUG_CONSOLE_KEY: &str = "__settings_debug_console__";
#[cfg(test)]
const DEBUG_LOG_KEY: &str = "__settings_debug_log__";
#[cfg(test)]
const FIREWALL_KEY: &str = "__settings_firewall_rules__";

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

                section_header(ui, "Desktop shortcut");
                ui.add_space(6.0);

                let shortcut =
                    egui::Button::new("Create desktop shortcut").min_size(egui::vec2(0.0, 34.0));
                let shortcut = ui.add_sized([ui.available_width(), 34.0], shortcut);
                #[cfg(test)]
                record_rect(CREATE_KEY, shortcut.rect, shortcut.enabled());
                if shortcut.clicked() {
                    events.push(Event::CreateShortcut);
                }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(12.0);

                section_header(ui, "Steam integration");
                ui.add_space(6.0);

                let add = egui::Button::new("Add to Steam").min_size(egui::vec2(0.0, 34.0));
                let add = ui.add_sized([ui.available_width(), 34.0], add);
                #[cfg(test)]
                record_rect(ADD_KEY, add.rect, add.enabled());
                if add.clicked() {
                    events.push(Event::AddToSteam);
                }

                ui.add_space(8.0);

                let remove =
                    egui::Button::new("Remove from Steam").min_size(egui::vec2(0.0, 34.0));
                let remove = ui.add_sized([ui.available_width(), 34.0], remove);
                #[cfg(test)]
                record_rect(REMOVE_KEY, remove.rect, remove.enabled());
                if remove.clicked() {
                    events.push(Event::RemoveFromSteam);
                }

                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("Steam is restarted automatically after adding or removing.")
                        .size(12.0)
                        .weak(),
                );

                if let Some(status) = &view.steam_status {
                    ui.add_space(8.0);
                    let color = if status.ok {
                        egui::Color32::from_rgb(0x6d, 0xc0, 0x7d)
                    } else {
                        egui::Color32::from_rgb(0xe0, 0x6c, 0x6c)
                    };
                    ui.label(
                        egui::RichText::new(&status.message)
                            .size(12.0)
                            .color(color),
                    );
                }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(12.0);

                section_header(ui, "Fixes");
                ui.add_space(6.0);

                let mut firewall = view.firewall_rules;
                let firewall_checkbox = ui.checkbox(
                    &mut firewall,
                    "Add firewall rules for aria2c",
                );
                #[cfg(test)]
                record_rect(FIREWALL_KEY, firewall_checkbox.rect, firewall_checkbox.enabled());
                if firewall_checkbox.changed() {
                    events.push(Event::ToggleFirewallRules { on: firewall });
                }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(12.0);

                section_header(ui, "Debug");
                ui.add_space(6.0);

                let mut console = view.debug_console;
                let console_checkbox = ui.checkbox(&mut console, "Show console window");
                #[cfg(test)]
                record_rect(DEBUG_CONSOLE_KEY, console_checkbox.rect, console_checkbox.enabled());
                if console_checkbox.changed() {
                    events.push(Event::ToggleDebugConsole { on: console });
                }

                ui.add_space(8.0);

                let mut log_debug = view.log_debug;
                let log_checkbox = ui.checkbox(&mut log_debug, "Debug log output");
                #[cfg(test)]
                record_rect(DEBUG_LOG_KEY, log_checkbox.rect, log_checkbox.enabled());
                if log_checkbox.changed() {
                    events.push(Event::ToggleLogDebug { on: log_debug });
                }
            });
        });
}

fn section_header(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).size(13.0).weak());
}

// Test-only record of widgets laid out this frame, so tests can drive real
// pointer events at a widget's centre.
#[cfg(test)]
thread_local! {
    static RECORDED: std::cell::RefCell<Vec<Recorded>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
struct Recorded {
    id: String,
    rect: egui::Rect,
    enabled: bool,
}

#[cfg(test)]
fn clear_recorded() {
    RECORDED.with(|recorded| recorded.borrow_mut().clear());
}

#[cfg(test)]
fn record_rect(id: &str, rect: egui::Rect, enabled: bool) {
    RECORDED.with(|recorded| {
        recorded.borrow_mut().push(Recorded {
            id: id.to_string(),
            rect,
            enabled,
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use zona_installer::app::{InstallProgress, Phase, SteamStatus};

    /// A fixture `ViewModel` with the settings sheet open over the launcher.
    fn view(steam_status: Option<SteamStatus>) -> ViewModel {
        ViewModel {
            phase: Phase::Launcher { game_present: true },
            choices: Vec::new(),
            selected: HashSet::new(),
            can_confirm: false,
            install_can_start: false,
            install: InstallProgress {
                step: 0,
                total: 0,
                weights: Vec::new(),
                label: None,
                percent: None,
                detail: None,
            },
            verify_game: None,
            downloads: Vec::new(),
            download_status: None,
            finish_actions: Vec::new(),
            settings_open: true,
            steam_status,
            debug_console: false,
            log_debug: false,
            firewall_rules: false,
            installed_zona_version: None,
            latest_zona_version: None,
            zona_update_available: false,
            zona_update_dismissed: false,
        }
    }

    fn input(events: Vec<egui::Event>) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 768.0),
            )),
            events,
            ..Default::default()
        }
    }

    /// Runs one real `draw` frame through a headless `egui::Context` and
    /// returns the events it emitted.
    fn draw_frame(ctx: &egui::Context, view: &ViewModel, events: Vec<egui::Event>) -> Vec<Event> {
        clear_recorded();
        let mut out = Vec::new();
        let _ = ctx.run(input(events), |ctx| {
            draw(ctx, view, &mut out);
        });
        out
    }

    fn recorded() -> Vec<(String, egui::Rect, bool)> {
        RECORDED.with(|recorded| {
            recorded
                .borrow()
                .iter()
                .map(|entry| (entry.id.clone(), entry.rect, entry.enabled))
                .collect()
        })
    }

    fn rect_of(id: &str) -> egui::Rect {
        recorded()
            .into_iter()
            .find(|(record_id, _, _)| record_id == id)
            .map(|(_, rect, _)| rect)
            .expect("a recorded widget with that id")
    }

    fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        }
    }

    /// Lays out one frame, finds the widget, then drives a real pointer press
    /// and release at its centre and returns the events `draw` emitted.
    fn click(ctx: &egui::Context, view: &ViewModel, id: &str) -> Vec<Event> {
        draw_frame(ctx, view, Vec::new());
        let pos = rect_of(id).center();
        draw_frame(ctx, view, vec![egui::Event::PointerMoved(pos)]);
        let mut events = draw_frame(
            ctx,
            view,
            vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
        );
        events.extend(draw_frame(
            ctx,
            view,
            vec![egui::Event::PointerMoved(pos), pointer(pos, false)],
        ));
        events
    }

    fn painted_texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        fn walk(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
            match shape {
                egui::epaint::Shape::Text(text) => out.push(text.galley.text().to_owned()),
                egui::epaint::Shape::Vec(shapes) => {
                    for shape in shapes {
                        walk(shape, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for clipped in shapes {
            walk(&clipped.shape, &mut out);
        }
        out
    }

    /// Drives the real `draw` through a headless `egui::Context` and returns
    /// the text runs it painted.
    fn paint(ctx: &egui::Context, view: &ViewModel) -> Vec<String> {
        clear_recorded();
        // Warm up the font atlas so the capture frame lays out every glyph.
        let _ = ctx.run(input(Vec::new()), |ctx| draw(ctx, view, &mut Vec::new()));
        let output = ctx.run(input(Vec::new()), |ctx| draw(ctx, view, &mut Vec::new()));
        painted_texts(&output.shapes)
    }

    #[test]
    fn renders_all_sections_and_the_buttons() {
        let ctx = egui::Context::default();
        let texts = paint(&ctx, &view(None));

        for label in [
            "Desktop shortcut",
            "Create desktop shortcut",
            "Steam integration",
            "Add to Steam",
            "Remove from Steam",
            "Fixes",
            "Add firewall rules for aria2c",
            "Debug",
            "Show console window",
            "Debug log output",
        ] {
            assert!(
                texts.iter().any(|text| text == label),
                "expected {label:?} to be painted: {texts:?}"
            );
        }
    }

    #[test]
    fn buttons_forward_the_right_events() {
        let ctx = egui::Context::default();
        let view = view(None);

        assert_eq!(click(&ctx, &view, CREATE_KEY), vec![Event::CreateShortcut]);
        assert_eq!(click(&ctx, &view, ADD_KEY), vec![Event::AddToSteam]);
        assert_eq!(click(&ctx, &view, REMOVE_KEY), vec![Event::RemoveFromSteam]);
    }

    #[test]
    fn debug_checkboxes_forward_the_right_events() {
        let ctx = egui::Context::default();
        let view = view(None);

        assert_eq!(
            click(&ctx, &view, DEBUG_CONSOLE_KEY),
            vec![Event::ToggleDebugConsole { on: true }]
        );
        assert_eq!(
            click(&ctx, &view, DEBUG_LOG_KEY),
            vec![Event::ToggleLogDebug { on: true }]
        );
        assert_eq!(
            click(&ctx, &view, FIREWALL_KEY),
            vec![Event::ToggleFirewallRules { on: true }]
        );
    }

    #[test]
    fn paints_the_steam_status() {
        let ctx = egui::Context::default();
        let texts = paint(
            &ctx,
            &view(Some(SteamStatus {
                message: "Added to Steam for 2 accounts.".to_string(),
                ok: true,
            })),
        );

        assert!(
            texts
                .iter()
                .any(|text| text == "Added to Steam for 2 accounts."),
            "the status must be painted: {texts:?}"
        );
    }
}
