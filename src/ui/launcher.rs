//! The launcher screen: three choices when starting from the canonical home.
//! Data-only renderer.

use eframe::egui;
use zona_installer::app::{Event, Phase, ViewModel};

#[cfg(test)]
const INSTALLER_KEY: &str = "__launcher_installer__";
#[cfg(test)]
const MO2_KEY: &str = "__launcher_mo2__";
#[cfg(test)]
const ZONA_KEY: &str = "__launcher_zona__";
#[cfg(test)]
const SETTINGS_KEY: &str = "__launcher_settings__";
#[cfg(test)]
const UPDATE_KEY: &str = "__launcher_update__";
#[cfg(test)]
const LATER_KEY: &str = "__launcher_update_later__";

/// Renders the launcher screen, or nothing for a phase it does not own.
pub fn draw(ui: &mut egui::Ui, view: &ViewModel, events: &mut Vec<Event>) {
    #[cfg(test)]
    clear_recorded();

    let game_present = match &view.phase {
        Phase::Launcher { game_present } => *game_present,
        _ => return,
    };

    // Center a constrained column so the launcher reads as a small, focused
    // dialog rather than a bare list of buttons.
    ui.vertical_centered(|ui| {
        ui.add_space(24.0);

        ui.label(
            egui::RichText::new("S.T.A.L.K.E.R. Zona")
                .size(32.0)
                .color(egui::Color32::WHITE),
        );
        ui.label(egui::RichText::new("Choose what to launch").size(15.0).weak());
        ui.add_space(24.0);

        let width = 260.0;
        let button = |text: &str| egui::Button::new(text).min_size(egui::vec2(width, 44.0));

        let installer = ui.add_enabled(true, button("Launch installer"));
        #[cfg(test)]
        record_rect(INSTALLER_KEY, installer.rect, installer.enabled());
        if installer.clicked() {
            events.push(Event::LaunchInstaller);
        }

        ui.add_space(8.0);

        let mo2 = ui.add_enabled(game_present, button("Launch Mod Organizer"));
        #[cfg(test)]
        record_rect(MO2_KEY, mo2.rect, mo2.enabled());
        if mo2.clicked() {
            events.push(Event::LaunchMo2);
        }

        ui.add_space(8.0);

        let zona = ui.add_enabled(game_present, button("Launch Zona"));
        #[cfg(test)]
        record_rect(ZONA_KEY, zona.rect, zona.enabled());
        if zona.clicked() {
            events.push(Event::LaunchZona);
        }

        if !game_present {
            ui.add_space(12.0);
            ui.label(
                egui::RichText::new("The game is not installed yet. Run the installer first.")
                    .size(12.0)
                    .weak(),
            );
        }
    });

    draw_settings_gear(ui, events);

    if view.zona_update_available && !view.zona_update_dismissed {
        draw_update_popup(ui.ctx(), view, events);
    }
}

/// The startup popup announcing a newer Zona, with Update and Maybe later.
fn draw_update_popup(ctx: &egui::Context, view: &ViewModel, events: &mut Vec<Event>) {
    let frame = egui::Frame::popup(&ctx.style())
        .inner_margin(egui::Margin::symmetric(24, 20))
        .corner_radius(egui::CornerRadius::same(10));

    let modal = egui::Modal::new(egui::Id::new("zona_update_popup"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(360.0);
            // The theme's `strong_text_color` is black (the active button's
            // text color), so the heading sets white explicitly.
            ui.label(
                egui::RichText::new("Zona update available")
                    .size(18.0)
                    .color(egui::Color32::WHITE),
            );
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(zona_update_message(view))
                    .size(13.0)
                    .weak(),
            );
            ui.add_space(20.0);

            let button_size = egui::vec2(104.0, 30.0);

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let later = ui.add(
                    egui::Button::new(egui::RichText::new("Maybe later").size(13.0))
                        .min_size(button_size)
                        .corner_radius(4),
                );
                #[cfg(test)]
                record_rect(LATER_KEY, later.rect, later.enabled());
                if later.clicked() {
                    events.push(Event::DismissZonaUpdate);
                }

                ui.add_space(8.0);

                let update = ui.add(
                    egui::Button::new(
                        egui::RichText::new("Update")
                            .size(13.0)
                            .color(egui::Color32::BLACK),
                    )
                    .fill(crate::theme::ACCENT)
                    .stroke(egui::Stroke::NONE)
                    .min_size(button_size)
                    .corner_radius(4),
                );
                #[cfg(test)]
                record_rect(UPDATE_KEY, update.rect, update.enabled());
                if update.clicked() {
                    events.push(Event::StartZonaUpdate);
                }
            });
        });

    if modal.should_close() {
        events.push(Event::DismissZonaUpdate);
    }
}

/// The text shown on the launcher when a newer Zona is installed than
/// `latest_zona_version` knows about.
fn zona_update_message(view: &ViewModel) -> String {
    match (
        view.installed_zona_version.as_deref(),
        view.latest_zona_version.as_deref(),
    ) {
        (Some(installed), Some(latest)) => format!(
            "Zona v{latest} is available (you have v{installed})."
        ),
        (None, Some(latest)) => format!("Zona v{latest} is available."),
        _ => String::new(),
    }
}

fn draw_settings_gear(ui: &mut egui::Ui, events: &mut Vec<Event>) {
    let response = egui::Area::new(egui::Id::new("launcher_settings_gear"))
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-16.0, 16.0))
        .default_size(egui::vec2(36.0, 36.0))
        .order(egui::Order::Middle)
        .show(ui.ctx(), |ui| {
            let size = egui::vec2(36.0, 36.0);
            let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
            if ui.is_rect_visible(rect) {
                let visuals = ui.style().interact(&response);
                let rounding = egui::CornerRadius::same(6);
                if response.hovered() {
                    ui.painter()
                        .rect_filled(rect, rounding, visuals.weak_bg_fill);
                }
                let icon_rect = rect.shrink2(egui::vec2(8.0, 8.0));
                egui::Image::new(&gear_texture(ui.ctx())).paint_at(ui, icon_rect);
            }
            #[cfg(test)]
            record_rect(SETTINGS_KEY, rect, true);
            response
        })
        .inner;

    if response.clicked() {
        events.push(Event::OpenSettings);
    }
    response.on_hover_text("Settings");
}

/// Decodes the embedded gear icon into a texture, once per process.
///
/// `egui` ships no image decoders in this build (`eframe` is configured with
/// `default-features = false`), so `egui::include_image!` has no loader to fall
/// back on and paints a warning triangle instead. We decode the PNG ourselves
/// with `eframe`'s public helper and upload the pixels as a texture instead.
fn gear_texture(ctx: &egui::Context) -> egui::TextureHandle {
    use std::sync::OnceLock;
    static GEAR: OnceLock<egui::TextureHandle> = OnceLock::new();
    GEAR
        .get_or_init(|| {
            let icon =
                eframe::icon_data::from_png_bytes(include_bytes!("../../assets/gear.png"))
                    .expect("the embedded gear icon must be a valid PNG");
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [icon.width as usize, icon.height as usize],
                &icon.rgba,
            );
            ctx.load_texture("zona-gear-icon", image, egui::TextureOptions::LINEAR)
        })
        .clone()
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
    use zona_installer::app::InstallProgress;

    fn view(game_present: bool) -> ViewModel {
        ViewModel {
            phase: Phase::Launcher { game_present },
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
            settings_open: false,
            steam_status: None,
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

    fn draw_frame(ctx: &egui::Context, view: &ViewModel, events: Vec<egui::Event>) -> Vec<Event> {
        let mut out = Vec::new();
        let _ = ctx.run(input(events), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                draw(ui, view, &mut out);
            });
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

    #[test]
    fn launcher_renders_three_buttons_and_greys_the_game_options_when_absent() {
        let ctx = egui::Context::default();
        draw_frame(&ctx, &view(false), Vec::new());

        let ids: Vec<(String, bool)> = recorded()
            .into_iter()
            .map(|(id, _, enabled)| (id, enabled))
            .collect();
        assert_eq!(
            ids,
            vec![
                (INSTALLER_KEY.to_string(), true),
                (MO2_KEY.to_string(), false),
                (ZONA_KEY.to_string(), false),
                (SETTINGS_KEY.to_string(), true),
            ],
            "installer enabled, MO2/Zona disabled, gear always enabled when the game is absent"
        );
    }

    #[test]
    fn launcher_enables_all_buttons_when_the_game_is_present() {
        let ctx = egui::Context::default();
        draw_frame(&ctx, &view(true), Vec::new());

        let ids: Vec<(String, bool)> = recorded()
            .into_iter()
            .map(|(id, _, enabled)| (id, enabled))
            .collect();
        assert_eq!(
            ids,
            vec![
                (INSTALLER_KEY.to_string(), true),
                (MO2_KEY.to_string(), true),
                (ZONA_KEY.to_string(), true),
                (SETTINGS_KEY.to_string(), true),
            ],
            "all launch options and the gear enabled when the game is installed"
        );
    }

    #[test]
    fn launcher_buttons_forward_the_right_events() {
        let ctx = egui::Context::default();
        let view = view(true);

        assert_eq!(
            click(&ctx, &view, INSTALLER_KEY),
            vec![Event::LaunchInstaller]
        );
        assert_eq!(click(&ctx, &view, MO2_KEY), vec![Event::LaunchMo2]);
        assert_eq!(click(&ctx, &view, ZONA_KEY), vec![Event::LaunchZona]);
        assert_eq!(click(&ctx, &view, SETTINGS_KEY), vec![Event::OpenSettings]);
    }

    fn update_view(installed: &str, latest: &str) -> ViewModel {
        ViewModel {
            installed_zona_version: Some(installed.to_string()),
            latest_zona_version: Some(latest.to_string()),
            zona_update_available: true,
            ..view(true)
        }
    }

    #[test]
    fn launcher_shows_the_update_popup_only_when_available() {
        let ctx = egui::Context::default();
        draw_frame(&ctx, &view(true), Vec::new());
        assert!(
            !recorded().iter().any(|(id, _, _)| id == UPDATE_KEY),
            "no update button without an available update"
        );

        let update = update_view("1.38", "1.38.5");
        draw_frame(&ctx, &update, Vec::new());
        let ids: Vec<String> = recorded().into_iter().map(|(id, _, _)| id).collect();
        assert!(
            ids.contains(&UPDATE_KEY.to_string()),
            "the update button must be shown: {ids:?}"
        );
        assert!(
            ids.contains(&LATER_KEY.to_string()),
            "the maybe-later button must be shown: {ids:?}"
        );

        assert_eq!(
            click(&ctx, &update, UPDATE_KEY),
            vec![Event::StartZonaUpdate]
        );
        assert_eq!(
            click(&ctx, &update, LATER_KEY),
            vec![Event::DismissZonaUpdate]
        );

        let dismissed = ViewModel {
            zona_update_dismissed: true,
            ..update
        };
        draw_frame(&ctx, &dismissed, Vec::new());
        let ids: Vec<String> = recorded().into_iter().map(|(id, _, _)| id).collect();
        assert!(
            !ids.contains(&UPDATE_KEY.to_string()) && !ids.contains(&LATER_KEY.to_string()),
            "the popup must stay hidden once dismissed: {ids:?}"
        );
    }

    #[test]
    fn a_foreign_phase_renders_nothing() {
        let ctx = egui::Context::default();
        let view = ViewModel {
            phase: Phase::Choices,
            ..view(false)
        };
        let events = draw_frame(&ctx, &view, Vec::new());
        assert!(recorded().is_empty(), "no widget for a foreign phase");
        assert!(events.is_empty(), "a foreign phase emits nothing");
    }
}
