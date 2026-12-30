//! Habillage « Cartes » : fond bleuté, panneaux blancs aux coins ronds, couleurs du logo (bleu nuit et bleu clair).
use eframe::egui::{self, Color32, Rounding, Stroke};

pub const NAVY: Color32 = Color32::from_rgb(31, 58, 95);
pub const SKY: Color32 = Color32::from_rgb(127, 209, 255);
const TINT: Color32 = Color32::from_rgb(226, 241, 252); // bleu très pâle : survol, sélection
const BACK: Color32 = Color32::from_rgb(243, 245, 248);
const LINE: Color32 = Color32::from_rgb(221, 227, 234);
const TEXT: Color32 = Color32::from_rgb(40, 48, 60);
/// Fond du bouton principal dans le thème sombre (le bleu nuit s'y perdrait).
const NAVY_NIGHT: Color32 = Color32::from_rgb(44, 86, 136);

/// Couleurs qui ont un sens, lisibles dans les deux thèmes (contraste d'au moins 4,5).
#[derive(Clone, Copy, PartialEq)]
pub enum Tone { Red, Orange, Green, Violet, Link, Muted }

const fn rgb(c: u32) -> Color32 { Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8) }

/// Couleur du texte.
pub fn tone(ui: &egui::Ui, t: Tone) -> Color32 { tone_of(ui.visuals().dark_mode, t) }
fn tone_of(dark: bool, t: Tone) -> Color32 {
    let (light, night) = match t {
        Tone::Red => (0xb3261e, 0xff8f87), Tone::Orange => (0xb45309, 0xf5b04c), Tone::Green => (0x1a7f37, 0x6fd08c),
        Tone::Violet => (0x6d28d9, 0xc4a7ff), Tone::Link => (0x1f3a5f, 0x8fc9ff), Tone::Muted => (0x5b6675, 0xa2aebd),
    };
    rgb(if dark { night } else { light })
}

/// Fond pâle de la même couleur (étiquettes, encadrés, barres).
pub fn pale(ui: &egui::Ui, t: Tone) -> Color32 {
    let (light, night) = match t {
        Tone::Red => (0xfce8e6, 0x482523), Tone::Orange => (0xfdeeda, 0x42321a), Tone::Green => (0xe3f4e7, 0x1d3a28),
        Tone::Violet => (0xefe6fd, 0x36284f), Tone::Link => (0xdcedfb, 0x29476b), Tone::Muted => (0xeef1f5, 0x2a3444),
    };
    rgb(if ui.visuals().dark_mode { night } else { light })
}

/// Fond de la fenêtre, derrière les cartes.
pub fn ground(ctx: &egui::Context) -> Color32 {
    if ctx.style().visuals.dark_mode { rgb(0x11161e) } else { rgb(0xe8eef5) }
}

/// Texte d'avertissement : rouge et gras.
pub fn warning(ui: &egui::Ui, text: impl Into<String>) -> egui::RichText { bold(ui, text).color(tone(ui, Tone::Red)) }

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
        // Barres de défilement fines et grises, toujours visibles ; plus larges sous la souris.
        style.spacing.scroll = egui::style::ScrollStyle {
            floating: true, bar_width: 9.0, floating_width: 6.0, floating_allocated_width: 10.0,
            handle_min_length: 28.0, foreground_color: true,
            dormant_background_opacity: 0.0, active_background_opacity: 0.0, interact_background_opacity: 1.0,
            dormant_handle_opacity: 0.35, active_handle_opacity: 0.4, interact_handle_opacity: 0.65,
            ..egui::style::ScrollStyle::solid()
        };
        let v = &mut style.visuals;
        v.panel_fill = surface;
        v.window_fill = surface;
        v.extreme_bg_color = back;
        v.faint_bg_color = pick(rgb(0xf0f1f4), rgb(0x272f3a)); // une ligne sur deux dans les tableaux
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

/// Barres du haut : une seule surface, sans trait entre les menus et les boutons.
pub fn bar(ctx: &egui::Context, top: f32, bottom: f32) -> egui::Frame {
    egui::Frame::none().fill(ctx.style().visuals.panel_fill).inner_margin(egui::Margin { left: 12.0, right: 12.0, top, bottom })
}

/// Une carte : coins ronds et ombre légère sur le fond bleuté.
fn card(ctx: &egui::Context, left: f32, right: f32, inner: f32) -> egui::Frame {
    let dark = ctx.style().visuals.dark_mode;
    egui::Frame::none().fill(ctx.style().visuals.panel_fill).rounding(12.0)
        .inner_margin(egui::Margin::symmetric(inner, 10.0)).outer_margin(egui::Margin { left, right, top: 10.0, bottom: 4.0 })
        .shadow(egui::Shadow { offset: egui::vec2(0.0, 1.0), blur: 5.0, spread: 0.0, color: if dark { Color32::from_black_alpha(70) } else { Color32::from_rgba_unmultiplied(31, 58, 95, 34) } })
}
/// Partie gauche : en gris très clair, pour la distinguer de la liste.
pub fn side(ctx: &egui::Context) -> egui::Frame {
    card(ctx, 10.0, 5.0, 10.0).fill(rgb(if ctx.style().visuals.dark_mode { 0x272f3a } else { 0xf4f5f7 }))
}
pub fn center(ctx: &egui::Context) -> egui::Frame { card(ctx, 5.0, 10.0, 12.0) }

pub use crate::icons::{Icon, Kind};

/// Bouton avec son icône dans une pastille ronde (taille des boutons principaux).
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, text: &str, main: bool) -> egui::Response {
    if main { return button(ui, true, icon, text, Kind::Main); }
    flat(ui, |ui| with_icon(ui, true, icon, text, Kind::Normal, &BIG))
}

/// Dessine un bouton sans fond ni bord tant que la souris n'est pas dessus.
fn flat<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let old = ui.visuals().widgets.inactive;
    let w = &mut ui.visuals_mut().widgets.inactive;
    w.weak_bg_fill = Color32::TRANSPARENT;
    w.bg_stroke = Stroke::NONE;
    let r = add(ui);
    ui.visuals_mut().widgets.inactive = old;
    r
}

/// Bouton principal avec un nombre dans une bulle (vidéos cochées).
pub fn count_button(ui: &mut egui::Ui, icon: Icon, text: &str, count: usize) -> egui::Response {
    if count == 0 { return button(ui, true, icon, text, Kind::Main); }
    let number = ui.painter().layout_no_wrap(count.to_string(), egui::FontId::new(12.5, bold_family(ui.ctx())), NAVY);
    let bubble = egui::vec2((number.size().x + 14.0).max(22.0), 18.0);
    let r = with_icon(ui, true, icon, text, Kind::Main, &Shape { right: BIG.right + bubble.x + 8.0, ..BIG });
    let rect = egui::Rect::from_min_size(egui::pos2(r.rect.right() - BIG.right - bubble.x, r.rect.center().y - 9.0), bubble);
    ui.painter().rect_filled(rect, 9.0, SKY);
    ui.painter().galley(rect.center() - number.size() / 2.0 - egui::vec2(0.0, lift(ui.ctx()) / 2.0), number, NAVY);
    r
}

/// Bouton avec son icône : fenêtres, barres, onglets. `Main` = fond bleu foncé, `Danger` = pastille rouge.
pub fn button(ui: &mut egui::Ui, enabled: bool, icon: Icon, text: &str, kind: Kind) -> egui::Response {
    with_icon(ui, enabled, icon, text, kind, &BIG)
}

/// Bouton compact avec sa pastille (barre de l'arbre et au-dessus de la liste).
pub fn small_button(ui: &mut egui::Ui, enabled: bool, icon: Icon, text: &str) -> egui::Response {
    with_icon(ui, enabled, icon, text, Kind::Normal, &Shape { font: 12.5, radius: 8.0, left: 4.0, gap: 4.0, right: 5.0, height: 28.0, min_width: 0.0, strong: false })
}

/// Mesures d'un bouton à icône.
struct Shape { font: f32, radius: f32, left: f32, gap: f32, right: f32, height: f32, min_width: f32, strong: bool }
const BIG: Shape = Shape { font: 15.0, radius: 12.0, left: 8.0, gap: 6.0, right: 11.0, height: 34.0, min_width: 90.0, strong: false };

/// Fond de ce qui est choisi ou principal.
pub(crate) fn main_fill(ui: &egui::Ui) -> Color32 { if ui.visuals().dark_mode { NAVY_NIGHT } else { NAVY } }

/// La pastille puis le texte, centrés ensemble ; le texte est aligné sur le milieu de la pastille.
fn with_icon(ui: &mut egui::Ui, enabled: bool, icon: Icon, text: &str, kind: Kind, m: &Shape) -> egui::Response {
    let main = kind == Kind::Main;
    let galley = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::new(m.font, if m.strong { bold_family(ui.ctx()) } else { egui::FontFamily::Proportional }), Color32::PLACEHOLDER);
    let content = m.left + 2.0 * m.radius + m.gap + galley.size().x + m.right;
    let mut b = egui::Button::new("").min_size(egui::vec2(content.max(m.min_width), m.height));
    if main { b = b.fill(main_fill(ui)); }
    let r = ui.add_enabled(enabled, b.rounding(8.0));
    // Dans une partie déjà grisée, egui pâlit tout : ne pas pâlir deux fois.
    let dim = ui.is_enabled() && !r.enabled();
    let x = r.rect.left() + (r.rect.width() - content) / 2.0 + m.left;
    let c = egui::pos2(x + m.radius, r.rect.center().y);
    crate::icons::disc(ui.painter(), c, m.radius, icon, kind, !dim);
    let color = if main { Color32::WHITE } else { ui.style().interact(&r).text_color() };
    let color = if dim { color.gamma_multiply(0.5) } else { color };
    let pos = egui::pos2(x + 2.0 * m.radius + m.gap, r.rect.center().y - galley.size().y / 2.0 - lift(ui.ctx()));
    ui.painter().galley(pos, galley, color);
    r
}

/// Segoe UI place ses lettres un peu bas dans la ligne : de quoi les remettre à hauteur des pastilles.
pub(crate) fn lift(ctx: &egui::Context) -> f32 {
    if ctx.data(|d| d.get_temp::<bool>(egui::Id::new("has_bold"))).unwrap_or(false) { 1.5 } else { 0.0 }
}

/// Entrée de menu avec une petite pastille (le menu reste compact).
pub fn menu_item(ui: &mut egui::Ui, icon: Icon, text: &str, shortcut: Option<String>, enabled: bool, kind: Kind) -> egui::Response {
    let mut b = egui::Button::new(format!("{}{text}", crate::icons::LEAD_MENU));
    if let Some(k) = shortcut { b = b.shortcut_text(k); }
    let r = ui.add_enabled(enabled, b);
    let c = egui::pos2(r.rect.left() + ui.spacing().button_padding.x + 9.0, r.rect.center().y + lift(ui.ctx()));
    crate::icons::disc(ui.painter(), c, 8.5, icon, kind, enabled);
    r
}

/// Sous-menu avec sa petite pastille.
pub fn sub_menu(ui: &mut egui::Ui, icon: Icon, text: &str, add: impl FnOnce(&mut egui::Ui)) {
    let r = ui.menu_button(format!("{}{text}", crate::icons::LEAD_MENU), add);
    let c = egui::pos2(r.response.rect.left() + ui.spacing().button_padding.x + 9.0, r.response.rect.center().y + lift(ui.ctx()));
    crate::icons::disc(ui.painter(), c, 8.5, icon, Kind::Normal, true);
}

/// Choix dans un menu (thème, langue) : entrée en surbrillance si elle est choisie.
pub fn choice(ui: &mut egui::Ui, icon: Option<Icon>, text: &str, on: bool) -> egui::Response {
    let lead = if icon.is_some() { crate::icons::LEAD_MENU } else { "" };
    let r = ui.add(egui::Button::new(format!("{lead}{text}")).selected(on));
    if let Some(icon) = icon {
        let c = egui::pos2(r.rect.left() + ui.spacing().button_padding.x + 9.0, r.rect.center().y + lift(ui.ctx()));
        crate::icons::disc(ui.painter(), c, 8.5, icon, Kind::Normal, true);
    }
    r
}

/// Choix d'une langue : son code dans une pastille ronde, puis son nom.
pub fn choice_code(ui: &mut egui::Ui, code: &str, name: &str, on: bool) -> egui::Response {
    let r = ui.add(egui::Button::new(format!("{}{name}", crate::icons::LEAD_MENU)).selected(on));
    let c = egui::pos2(r.rect.left() + ui.spacing().button_padding.x + 9.0, r.rect.center().y + lift(ui.ctx()));
    ui.painter().circle_filled(c, 8.5, NAVY);
    ui.painter().text(c, egui::Align2::CENTER_CENTER, code, egui::FontId::proportional(9.5), SKY);
    r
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
/// Sans elle, les polices d'egui restent et le gras est simulé par la couleur.
/// Sous Linux et macOS : Selawik, la police libre de Microsoft aux mêmes dimensions, incluse dans le programme.
pub fn fonts(ctx: &egui::Context) {
    #[cfg(not(windows))]
    let (regular, bold) = (include_bytes!("../assets/polices/selawk.ttf").to_vec(), include_bytes!("../assets/polices/selawkb.ttf").to_vec());
    #[cfg(windows)]
    let dir = std::path::Path::new(&std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    #[cfg(windows)]
    let (Ok(regular), Ok(bold)) = (std::fs::read(dir.join("segoeui.ttf")), std::fs::read(dir.join("segoeuib.ttf"))) else { return };
    let mut f = egui::FontDefinitions::default();
    f.font_data.insert("segoe".into(), egui::FontData::from_owned(regular));
    f.font_data.insert("segoe_bold".into(), egui::FontData::from_owned(bold));
    // Selawik n'a ni flèches ni espaces fines : la police à chasse fixe d'egui les fournit.
    #[cfg(not(windows))]
    f.families.entry(egui::FontFamily::Proportional).or_default().push("Hack".into());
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

/// En-tête de colonne : un trait dessous, le titre en gras suffit.
pub fn header_cell(ui: &egui::Ui) {
    let r = ui.max_rect().expand2(egui::vec2(5.0, 2.0));
    ui.painter().hline(r.x_range(), r.bottom() - 1.0, Stroke::new(2.0_f32, line(ui)));
}

pub(crate) fn line(ui: &egui::Ui) -> Color32 { if ui.visuals().dark_mode { rgb(0x323c4b) } else { LINE } }

/// Tableaux : pas de traits verticaux (le bord d'une colonne réapparaît sous la souris, pour la redimensionner).
pub fn table(ui: &mut egui::Ui) { ui.visuals_mut().widgets.noninteractive.bg_stroke = Stroke::NONE; }

/// Titre d'une carte, en gras.
pub fn band(ui: &mut egui::Ui, title: &str) {
    ui.horizontal(|ui| { ui.add_space(4.0); ui.label(bold(ui, title).size(16.0)); });
}

/// Case à cocher : bleue quand elle est cochée.
pub fn checkbox(ui: &mut egui::Ui, on: &mut bool, text: impl Into<egui::WidgetText>) -> egui::Response {
    let r = ui.checkbox(on, text);
    if *on {
        let (_, big) = ui.spacing().icon_rectangles(r.rect);
        let dark = ui.visuals().dark_mode;
        let (fill, mark) = if dark { (SKY, rgb(0x10253f)) } else { (NAVY, Color32::WHITE) };
        ui.painter().rect_filled(big.expand(0.5), 4.0, fill);
        let c = big.center();
        ui.painter().add(egui::Shape::line(vec![c + egui::vec2(-3.5, 0.0), c + egui::vec2(-1.0, 3.0), c + egui::vec2(4.0, -3.0)], Stroke::new(2.0_f32, mark)));
    }
    r
}

/// Étiquette arrondie (état, sous-titres). `link` : texte souligné, cliquable.
/// Le globe de la colonne « Lien ».
pub fn globe(ui: &mut egui::Ui) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(26.0, 20.0), egui::Sense::click());
    crate::icons::disc(ui.painter(), rect.center(), if r.hovered() { 10.0 } else { 9.0 }, Icon::Globe, Kind::Normal, true);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Link, true, "jw.org"));
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn pill(ui: &mut egui::Ui, text: &str, t: Tone, link: bool) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::new(12.5, bold_family(ui.ctx())), Color32::PLACEHOLDER);
    let size = egui::vec2(galley.size().x + 18.0, 20.0);
    let (rect, r) = ui.allocate_exact_size(size, if link { egui::Sense::click() } else { egui::Sense::hover() });
    let color = tone(ui, t);
    if t == Tone::Muted { ui.painter().rect_stroke(rect.shrink(0.5), 10.0, ui.visuals().widgets.inactive.bg_stroke); }
    else { ui.painter().rect_filled(rect, 10.0, pale(ui, t)); }
    let pos = rect.center() - galley.size() / 2.0 - egui::vec2(0.0, lift(ui.ctx()) / 2.0);
    if link { ui.painter().hline(egui::Rangef::new(pos.x, pos.x + galley.size().x), pos.y + galley.size().y - 1.0, Stroke::new(1.0_f32, color)); }
    ui.painter().galley(pos, galley, color);
    if link { r.on_hover_cursor(egui::CursorIcon::PointingHand) } else { r }
}

/// Titre d'une vidéo présente : bleu nuit et gras, souligné sous la souris.
pub fn link(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let color = tone(ui, Tone::Link);
    let r = ui.add(egui::Label::new(bold(ui, text).color(color)).selectable(false).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
    if r.hovered() { ui.painter().hline(r.rect.x_range(), r.rect.bottom() - 1.0, Stroke::new(1.0_f32, color)); }
    r
}

/// Ligne sur toute la largeur (arbre, vidéos à part) : fond bleu pâle si elle est choisie ou survolée.
pub fn full_row(ui: &mut egui::Ui, on: bool) -> (egui::Rect, egui::Response) {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 27.0), egui::Sense::click());
    let fill = if on { ui.visuals().selection.bg_fill } else if r.hovered() { ui.visuals().selection.bg_fill.gamma_multiply(0.45) } else { Color32::TRANSPARENT };
    ui.painter().rect_filled(rect, 6.0, fill);
    (rect, r.on_hover_cursor(egui::CursorIcon::PointingHand))
}

/// Texte d'une ligne pleine largeur, coupé par « … » s'il est trop long ; `right` : aligné à droite, en gris.
pub fn row_text(ui: &egui::Ui, text: &str, left: f32, max: f32, y: f32, strong: bool, right: bool) {
    let family = if strong { bold_family(ui.ctx()) } else { egui::FontFamily::Proportional };
    let color = if right && !strong { tone(ui, Tone::Muted) } else { ui.visuals().text_color() };
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), egui::FontId::new(if right { 12.5 } else { 14.0 }, family), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max);
    let galley = ui.painter().layout_job(job);
    let x = if right { left + max - galley.size().x } else { left };
    ui.painter().galley(egui::pos2(x, y - galley.size().y / 2.0), galley, color);
}

/// Encadré avec son icône : une des deux façons de supprimer.
pub fn choice_box(ui: &mut egui::Ui, icon: Icon, kind: Kind, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    let danger = kind == Kind::Danger;
    let stroke = if danger { Stroke::new(1.0_f32, tone(ui, Tone::Red)) } else { ui.visuals().widgets.inactive.bg_stroke };
    let fill = if danger { pale(ui, Tone::Red) } else { ui.visuals().panel_fill };
    egui::Frame::none().fill(fill).stroke(stroke).rounding(8.0).inner_margin(egui::Margin::symmetric(12.0, 9.0)).outer_margin(1.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::hover());
            crate::icons::disc(ui.painter(), r.center(), 12.0, icon, kind, true);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.add_space(2.0);
                ui.label(bold(ui, title));
                add(ui);
            });
        });
    });
}

/// Cadre rouge d'un avertissement.
pub fn danger_box(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none().fill(pale(ui, Tone::Red)).stroke(Stroke::new(1.0_f32, tone(ui, Tone::Red))).rounding(8.0).inner_margin(egui::Margin::symmetric(12.0, 9.0)).outer_margin(1.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

/// Cadre orange d'un conseil important, avec son icône et son titre.
pub fn warn_box(ui: &mut egui::Ui, icon: Icon, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    let color = tone(ui, Tone::Orange);
    egui::Frame::none().fill(pale(ui, Tone::Orange)).stroke(Stroke::new(1.0_f32, color)).rounding(10.0).inner_margin(egui::Margin::symmetric(14.0, 10.0)).outer_margin(1.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
            crate::icons::disc(ui.painter(), r.center(), 9.0, icon, Kind::Normal, true);
            ui.label(bold(ui, title).size(14.5).color(color));
        });
        add(ui);
    });
}

/// Bouton principal (fond bleu foncé), avec son icône.
pub fn primary(ui: &mut egui::Ui, enabled: bool, icon: Icon, text: impl Into<String>) -> egui::Response {
    button(ui, enabled, icon, &text.into(), Kind::Main)
}

/// Barre d'état, discrète.
pub fn status(ctx: &egui::Context) -> egui::Frame { egui::Frame::none().fill(ground(ctx)).inner_margin(egui::Margin { left: 16.0, right: 12.0, top: 3.0, bottom: 5.0 }) }

/// Séparation entre deux blocs de la barre d'état.
pub fn status_gap(ui: &mut egui::Ui) {
    ui.add_space(6.0);
    let (r, _) = ui.allocate_exact_size(egui::vec2(1.0, 16.0), egui::Sense::hover());
    ui.painter().vline(r.center().x, r.y_range(), ui.visuals().widgets.inactive.bg_stroke);
    ui.add_space(6.0);
}

/// Une ligne de boutons alignés à droite, de hauteur fixe (le premier ajouté est le plus à droite).
pub fn right_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let size = egui::vec2(ui.available_width(), 36.0);
    ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), |ui| {
        // Un peu de marge : le bord du bouton le plus à droite n'est pas rogné.
        ui.add_space(2.0);
        add(ui)
    }).inner
}
