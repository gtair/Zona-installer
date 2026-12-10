//! Zona's visual theme: the default egui dark greys plus the single loud brand
//! accent (pure yellow), applied globally. Also paints the backdrop watermark.

use std::sync::OnceLock;

use eframe::egui;
use egui::{Color32, Stroke, TextureHandle, TextureOptions, Visuals};

/// Pure yellow (`#ffff00`), the only loud color in the Zona palette.
pub const ACCENT: Color32 = Color32::from_rgb(0xff, 0xff, 0x00);
/// The dimmer yellow (`#b8b800`), used for quieter hover feedback.
const ACCENT_DIM: Color32 = Color32::from_rgb(0xb8, 0xb8, 0x00);

/// How opaque the centered watermark is, in `0..=255`.
const WATERMARK_ALPHA: u8 = 180;

/// Applies the Zona theme. The dark greys of [`Visuals::dark`] are kept; only
/// the blue accents are swapped for the brand yellow.
pub fn apply(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();

    // Dim labels sit over the watermark, so keep them bright enough to read.
    visuals.weak_text_alpha = 0.75;

    // Progress bars, radio/checkbox selection and text selection all read these.
    // Yellow fill + black mark mirrors the site's `::selection`.
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::BLACK);

    visuals.hyperlink_color = ACCENT;

    // Interactive widgets keep their dark resting look, gaining a yellow outline
    // on hover and a solid yellow press.
    visuals.widgets.hovered.bg_stroke.color = ACCENT_DIM;
    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.fg_stroke.color = Color32::BLACK;

    ctx.set_visuals(visuals);
}

/// Paints the full-window backdrop: the dark base, and, only when `show_icon`
/// is set, the centered icon. Call once per frame, before the panels.
pub fn paint_backdrop(ctx: &egui::Context, show_icon: bool) {
    let screen = ctx.screen_rect();
    let base = ctx.style().visuals.panel_fill;
    let painter = ctx.layer_painter(egui::LayerId::background());

    // Dark base, matching the theme's panel fill.
    painter.rect_filled(screen, egui::CornerRadius::ZERO, base);

    if !show_icon {
        return;
    }

    // The centered icon.
    let texture = watermark_texture(ctx);
    let native_size = texture.size();
    let native = egui::vec2(native_size[0] as f32, native_size[1] as f32);
    let bound = screen.width().min(screen.height()) * 0.825;
    let scale = (bound / native.x).min(bound / native.y);
    let icon_rect = egui::Rect::from_center_size(screen.center(), native * scale);
    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    painter.image(
        texture.id(),
        icon_rect,
        uv,
        Color32::from_white_alpha(WATERMARK_ALPHA),
    );
}

/// Decodes the embedded background icon into a texture, once per process.
fn watermark_texture(ctx: &egui::Context) -> TextureHandle {
    static WATERMARK: OnceLock<TextureHandle> = OnceLock::new();
    WATERMARK
        .get_or_init(|| {
            let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/bg_icon.png"))
                .expect("the embedded background icon must be a valid PNG");
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [icon.width as usize, icon.height as usize],
                &icon.rgba,
            );
            ctx.load_texture("zona-bg-icon", image, TextureOptions::LINEAR)
        })
        .clone()
}
