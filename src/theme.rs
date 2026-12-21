//! Habillage clair, aux couleurs du logo (bleu nuit et bleu clair).
use eframe::egui::{self, Color32, Rounding, Stroke};

pub const NAVY: Color32 = Color32::from_rgb(31, 58, 95);
pub const SKY: Color32 = Color32::from_rgb(127, 209, 255);
const TINT: Color32 = Color32::from_rgb(226, 241, 252); // bleu très pâle : survol, sélection
const BACK: Color32 = Color32::from_rgb(243, 245, 248);
const LINE: Color32 = Color32::from_rgb(218, 224, 231);
const TEXT: Color32 = Color32::from_rgb(40, 46, 56);

pub fn choose(ctx: &egui::Context, theme: &str) {
    ctx.set_theme(match theme {
        "clair" => egui::ThemePreference::Light,
        "sombre" => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    });
}

pub fn apply(ctx: &egui::Context, theme: &str) {
    choose(ctx, theme);
    for mode in [egui::Theme::Light, egui::Theme::Dark] { ctx.style_mut_of(mode, |style| {
        let dark = mode == egui::Theme::Dark;
        let pick = |light: Color32, night: Color32| if dark { night } else { light };
        let surface = pick(Color32::WHITE, Color32::from_rgb(30, 36, 46));
        let back = pick(BACK, Color32::from_rgb(22, 27, 35));
        let line = pick(LINE, Color32::from_rgb(55, 65, 80));
        let tint = pick(TINT, Color32::from_rgb(40, 62, 92));
        let text = pick(TEXT, Color32::from_rgb(222, 228, 236));
        let strong = pick(NAVY, SKY);
        use egui::{FontFamily::Proportional, FontId, TextStyle};
        style.text_styles.insert(TextStyle::Body, FontId::new(14.0, Proportional));
        style.text_styles.insert(TextStyle::Button, FontId::new(14.0, Proportional));
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        // Barres de défilement larges et foncées, toujours visibles.
        style.spacing.scroll = egui::style::ScrollStyle {
            bar_width: 16.0, handle_min_length: 36.0, bar_inner_margin: 2.0, foreground_color: true,
            dormant_background_opacity: 1.0, active_background_opacity: 1.0, interact_background_opacity: 1.0,
            dormant_handle_opacity: 0.7, active_handle_opacity: 0.85, interact_handle_opacity: 1.0,
            ..egui::style::ScrollStyle::solid()
        };
        let v = &mut style.visuals;
        v.panel_fill = surface;
        v.window_fill = surface;
        v.extreme_bg_color = back;
        v.faint_bg_color = pick(Color32::from_rgb(232, 237, 243), Color32::from_rgb(37, 45, 58));
        v.window_rounding = Rounding::same(12.0);
        v.menu_rounding = Rounding::same(10.0);
        v.window_stroke = Stroke::new(1.0_f32, line);
        v.hyperlink_color = strong;
        v.selection.bg_fill = tint;
        v.selection.stroke = Stroke::new(1.0_f32, strong);
        let w = &mut v.widgets;
        for s in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            s.rounding = Rounding::same(8.0);
            s.fg_stroke = Stroke::new(1.0_f32, text);
        }
        w.noninteractive.bg_stroke = Stroke::new(1.0_f32, line);
        w.inactive.weak_bg_fill = surface;
        w.inactive.bg_fill = back;
        w.inactive.bg_stroke = Stroke::new(1.0_f32, line);
        for s in [&mut w.hovered, &mut w.active, &mut w.open] {
            s.weak_bg_fill = tint;
            s.bg_fill = tint;
            s.bg_stroke = Stroke::new(1.0_f32, SKY);
        }
    }); }
}

fn frame(ctx: &egui::Context, back: bool, x: f32, y: f32) -> egui::Frame {
    let v = ctx.style().visuals.clone();
    egui::Frame::none().fill(if back { v.extreme_bg_color } else { v.panel_fill })
        .inner_margin(egui::Margin::symmetric(x, y)).stroke(v.widgets.noninteractive.bg_stroke)
}
pub fn bar(ctx: &egui::Context) -> egui::Frame { frame(ctx, false, 12.0, 8.0) }
pub fn side(ctx: &egui::Context) -> egui::Frame { frame(ctx, false, 10.0, 10.0) }
pub fn center(ctx: &egui::Context) -> egui::Frame { frame(ctx, true, 14.0, 10.0) }

#[derive(Clone, Copy)]
pub enum Icon { Download, Search, Check, Star, Stop }

/// Bouton avec son icône dans une pastille ronde.
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, text: &str, main: bool) -> egui::Response {
    let mut label = egui::RichText::new(format!("           {text}")).size(15.0);
    if main { label = label.color(Color32::WHITE); }
    let mut button = egui::Button::new(label).min_size(egui::vec2(0.0, 36.0));
    if main { button = button.fill(NAVY); }
    let response = ui.add(button);
    let c = egui::pos2(response.rect.left() + 21.0, response.rect.center().y);
    let at = |x: f32, y: f32| c + egui::vec2(x, y);
    let painter = ui.painter();
    painter.circle_filled(c, 12.0, if main { Color32::from_rgb(52, 92, 142) } else { NAVY });
    let line = Stroke::new(2.0_f32, SKY);
    let path = |points: Vec<egui::Pos2>| { painter.add(egui::Shape::line(points, line)); };
    match icon {
        Icon::Download => { path(vec![at(0.0, -6.0), at(0.0, 3.0)]); path(vec![at(-4.0, -1.0), at(0.0, 3.0), at(4.0, -1.0)]); path(vec![at(-5.0, 6.0), at(5.0, 6.0)]); }
        Icon::Search => { painter.circle_stroke(at(-1.5, -1.5), 4.5, line); path(vec![at(2.0, 2.0), at(6.0, 6.0)]); }
        Icon::Check => path(vec![at(-5.0, 0.0), at(-1.5, 4.0), at(6.0, -4.0)]),
        Icon::Star => path((0..=10).map(|i| {
            let (a, r) = (i as f32 * std::f32::consts::PI / 5.0, if i % 2 == 0 { 7.0_f32 } else { 3.0 });
            at(r * a.sin(), -r * a.cos())
        }).collect()),
        Icon::Stop => { painter.rect_filled(egui::Rect::from_center_size(c, egui::vec2(9.0, 9.0)), 1.0, SKY); }
    }
    response
}

pub fn logo(ui: &mut egui::Ui) { logo_size(ui, 34.0); }

/// Le logo réduit à 64 px (chargé une seule fois), affiché à la taille voulue.
pub fn logo_size(ui: &mut egui::Ui, size: f32) {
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
    ui.add(egui::Image::new(&texture).fit_to_exact_size(egui::vec2(size, size)));
}
