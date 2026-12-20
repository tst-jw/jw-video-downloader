//! Habillage clair, aux couleurs du logo (bleu nuit et bleu clair).
use eframe::egui::{self, Color32, Rounding, Stroke};

pub const NAVY: Color32 = Color32::from_rgb(31, 58, 95);
pub const SKY: Color32 = Color32::from_rgb(127, 209, 255);
const TINT: Color32 = Color32::from_rgb(226, 241, 252); // bleu très pâle : survol, sélection
const BACK: Color32 = Color32::from_rgb(243, 245, 248);
const LINE: Color32 = Color32::from_rgb(218, 224, 231);
const TEXT: Color32 = Color32::from_rgb(40, 46, 56);

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|style| {
        use egui::{FontFamily::Proportional, FontId, TextStyle};
        style.text_styles.insert(TextStyle::Body, FontId::new(14.0, Proportional));
        style.text_styles.insert(TextStyle::Button, FontId::new(14.0, Proportional));
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        let v = &mut style.visuals;
        v.panel_fill = Color32::WHITE;
        v.window_fill = Color32::WHITE;
        v.extreme_bg_color = Color32::WHITE;
        v.faint_bg_color = BACK;
        v.window_rounding = Rounding::same(12.0);
        v.menu_rounding = Rounding::same(10.0);
        v.window_stroke = Stroke::new(1.0, LINE);
        v.hyperlink_color = NAVY;
        v.selection.bg_fill = TINT;
        v.selection.stroke = Stroke::new(1.0, NAVY);
        let w = &mut v.widgets;
        for s in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            s.rounding = Rounding::same(8.0);
            s.fg_stroke = Stroke::new(1.0, TEXT);
        }
        w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        w.inactive.weak_bg_fill = Color32::WHITE;
        w.inactive.bg_fill = Color32::WHITE;
        w.inactive.bg_stroke = Stroke::new(1.0, LINE);
        for s in [&mut w.hovered, &mut w.active, &mut w.open] {
            s.weak_bg_fill = TINT;
            s.bg_fill = TINT;
            s.bg_stroke = Stroke::new(1.0, SKY);
        }
    });
}

fn frame(fill: Color32, x: f32, y: f32) -> egui::Frame {
    egui::Frame::none().fill(fill).inner_margin(egui::Margin::symmetric(x, y)).stroke(Stroke::new(1.0, LINE))
}
pub fn bar() -> egui::Frame { frame(Color32::WHITE, 12.0, 8.0) }
pub fn side() -> egui::Frame { frame(Color32::WHITE, 10.0, 10.0) }
pub fn center() -> egui::Frame { frame(BACK, 14.0, 10.0) }

/// Le logo dans la barre d'outils, réduit à 64 px (chargé une seule fois).
pub fn logo(ui: &mut egui::Ui) {
    let id = egui::Id::new("logo");
    let texture = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let full = include_bytes!("../assets/icon.rgba");
        let mut small = Vec::with_capacity(64 * 64 * 4);
        for y in 0..64 { for x in 0..64 {
            let mut sum = [0u32; 4];
            for dy in 0..4 { for dx in 0..4 {
                let i = ((y * 4 + dy) * 256 + x * 4 + dx) * 4;
                for c in 0..4 { sum[c] += full[i + c] as u32; }
            } }
            small.extend(sum.map(|v| (v / 16) as u8));
        } }
        let t = ui.ctx().load_texture("logo", egui::ColorImage::from_rgba_unmultiplied([64, 64], &small), egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    ui.add(egui::Image::new(&texture).fit_to_exact_size(egui::vec2(34.0, 34.0)));
}
