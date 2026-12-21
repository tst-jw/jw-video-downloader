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
            bar_width: 9.0, handle_min_length: 28.0, bar_inner_margin: 2.0, foreground_color: true,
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
            s.rounding = Rounding::same(4.0);
            s.fg_stroke = Stroke::new(1.0_f32, text);
        }
        w.noninteractive.bg_stroke = Stroke::new(1.0_f32, line);
        w.inactive.weak_bg_fill = surface;
        w.inactive.bg_fill = back;
        // Bord un peu plus marqué : cases et boutons ressortent.
        w.inactive.bg_stroke = Stroke::new(1.0_f32, pick(Color32::from_rgb(178, 188, 200), Color32::from_rgb(80, 94, 114)));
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
pub enum Icon { Download, Search, Check, Star, Stop, Log }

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
        Icon::Log => for y in [-4.0, 0.0, 4.0] { path(vec![at(-5.0, y), at(5.0, y)]); },
        Icon::Stop => { painter.rect_filled(egui::Rect::from_center_size(c, egui::vec2(9.0, 9.0)), 1.0, SKY); }
    }
    response
}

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

/// Police de Windows (Segoe UI), avec sa variante grasse : de vrais textes en gras.
/// Sans elle (autre système), les polices d'egui restent et le gras est simulé par la couleur.
pub fn fonts(ctx: &egui::Context) {
    let dir = std::path::Path::new(&std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    let (Ok(regular), Ok(bold)) = (std::fs::read(dir.join("segoeui.ttf")), std::fs::read(dir.join("segoeuib.ttf"))) else { return };
    let mut f = egui::FontDefinitions::default();
    f.font_data.insert("segoe".into(), egui::FontData::from_owned(regular));
    f.font_data.insert("segoe_bold".into(), egui::FontData::from_owned(bold));
    let fallbacks = f.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
    f.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "segoe".into());
    let mut b = vec!["segoe_bold".to_string()];
    b.extend(fallbacks);
    f.families.insert(egui::FontFamily::Name("bold".into()), b);
    ctx.set_fonts(f);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("has_bold"), true));
}

/// Famille grasse (si la police a été chargée).
pub fn bold_family(ctx: &egui::Context) -> egui::FontFamily {
    if ctx.data(|d| d.get_temp::<bool>(egui::Id::new("has_bold"))).unwrap_or(false) { egui::FontFamily::Name("bold".into()) } else { egui::FontFamily::Proportional }
}

/// Texte en gras.
pub fn bold(ui: &egui::Ui, text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text.into()).family(bold_family(ui.ctx())).strong()
}

/// Fond des en-têtes de colonnes (et des bandeaux de titre).
pub fn header_fill(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode { Color32::from_rgb(44, 54, 70) } else { Color32::from_rgb(222, 230, 240) }
}

/// Colore le fond d'une cellule d'en-tête.
pub fn header_cell(ui: &egui::Ui) {
    let r = ui.max_rect().expand2(egui::vec2(4.0, 2.0));
    ui.painter().rect_filled(r, 0.0, header_fill(ui));
}

/// Titre de section en gras, sur un bandeau de la couleur des en-têtes de colonnes.
pub fn band(ui: &mut egui::Ui, title: &str) {
    let fill = header_fill(ui);
    egui::Frame::none().fill(fill).rounding(Rounding::same(6.0)).inner_margin(egui::Margin::symmetric(8.0, 5.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(bold(ui, title).size(15.0));
    });
}

/// Bouton principal (bleu), à la hauteur des boutons des barres.
pub fn primary(ui: &mut egui::Ui, enabled: bool, text: impl Into<String>) -> egui::Response {
    let label = egui::RichText::new(text.into()).size(14.5).color(Color32::WHITE).family(bold_family(ui.ctx()));
    raised(ui, enabled, egui::Button::new(label).fill(NAVY).min_size(egui::vec2(0.0, 32.0)))
}

/// Ajoute un bouton avec une ombre légère dessous, pour qu'il ressorte.
pub fn raised(ui: &mut egui::Ui, enabled: bool, button: egui::Button) -> egui::Response {
    let slot = ui.painter().add(egui::Shape::Noop);
    let r = ui.add_enabled(enabled, button);
    if enabled {
        let shadow = if ui.visuals().dark_mode { Color32::from_black_alpha(110) } else { Color32::from_black_alpha(40) };
        ui.painter().set(slot, egui::Shape::rect_filled(r.rect.translate(egui::vec2(0.0, 2.0)), 8.0, shadow));
    }
    r
}

/// Barre d'état, discrète.
pub fn status(ctx: &egui::Context) -> egui::Frame { frame(ctx, true, 12.0, 4.0) }

/// Une ligne de boutons alignés à droite, de hauteur fixe (le premier ajouté est le plus à droite).
pub fn right_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let size = egui::vec2(ui.available_width(), 36.0);
    ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), add).inner
}
