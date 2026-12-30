//! Les fenêtres : un panneau bleu nuit à gauche (icône, titre, l'essentiel), des cartes blanches à droite,
//! les boutons en bas à droite. Toutes les fenêtres passent par `window`.
use crate::theme::{self, bold, Tone, NAVY, SKY};
use crate::icons::{self, Icon, Kind};
use eframe::egui::{self, Align, Color32, FontId, Layout, Rect, Response, Rounding, Sense, Stroke, Ui};

const LIGHT: Color32 = Color32::from_rgb(238, 244, 251); // texte sur le panneau
const SOFT: Color32 = Color32::from_rgb(188, 208, 230); // texte secondaire sur le panneau
const INK: Color32 = Color32::from_rgb(16, 37, 63); // texte sur le bleu clair
const ROUND: f32 = 12.0;

/// Ce qui définit une fenêtre.
pub(crate) struct Look<'a> {
    pub id: &'a str,
    pub icon: Icon,
    /// Titre, dans le panneau.
    pub title: &'a str,
    /// Titre de la partie droite (vide : aucun).
    pub head: &'a str,
    /// Taille voulue ; réduite si l'application est plus petite.
    pub size: [f32; 2],
    /// La partie droite défile ; sinon elle gère elle-même sa hauteur (tableaux).
    pub scroll: bool,
}

/// Largeur du panneau : plus étroit dans les petites fenêtres.
fn side_width(width: f32) -> f32 { if width <= 700.0 { 168.0 } else { 216.0 } }

/// La fenêtre qu'Échap vient de désigner.
pub(crate) fn escape_id() -> egui::Id { egui::Id::new("escape_window") }

/// Échap sur cette fenêtre : même effet que sa croix (donc que « Fermer » ou « Annuler »).
fn escaped(ctx: &egui::Context, id: &str, open: &mut bool) {
    if ctx.data(|d| d.get_temp::<egui::Id>(escape_id())) == Some(egui::Id::new(id)) {
        *open = false;
        ctx.data_mut(|d| d.remove::<egui::Id>(escape_id()));
    }
}

pub(crate) fn window(ctx: &egui::Context, look: Look, open: &mut bool,
                     side: impl FnOnce(&mut Ui), body: impl FnOnce(&mut Ui), buttons: impl FnOnce(&mut Ui)) {
    escaped(ctx, look.id, open);
    if !*open { return; }
    let id = egui::Id::new(look.id);
    let screen = ctx.screen_rect().size();
    let size = egui::vec2(look.size[0].min(screen.x - 40.0).max(300.0), look.size[1].min(screen.y - 40.0).max(150.0));
    let v = ctx.style().visuals.clone();
    let frame = egui::Frame::none().fill(theme::ground(ctx)).rounding(ROUND).stroke(v.window_stroke).shadow(v.window_shadow);
    egui::Window::new(look.title).id(id).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .title_bar(false).frame(frame).resizable(false).fixed_size(size).show(ctx, |ui| {
        ui.set_min_size(size);
        ui.set_max_size(size);
        let narrow = side_width(size.x) < 200.0;
        let left = Rounding { nw: ROUND, sw: ROUND, ne: 0.0, se: 0.0 };
        let margin = if narrow { egui::Margin { left: 14.0, right: 10.0, top: 18.0, bottom: 12.0 } } else { egui::Margin { left: 16.0, right: 12.0, top: 20.0, bottom: 14.0 } };
        egui::SidePanel::left(id.with("side")).exact_width(side_width(size.x)).resizable(false).show_separator_line(false)
            .frame(egui::Frame::none().fill(navy(v.dark_mode)).rounding(left).inner_margin(margin)).show_inside(ui, |ui| {
            on_navy(ui);
            // Sans titre : le panneau montre le logo (À propos, Bienvenue).
            if !look.title.is_empty() {
                let (r, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), Sense::hover());
                disc(ui, r.center(), 22.0, look.icon);
                ui.add_space(2.0);
                ui.label(bold(ui, look.title).size(if narrow { 17.0 } else { 19.0 }).color(Color32::WHITE));
                ui.add_space(2.0);
            }
            egui::ScrollArea::vertical().id_salt("side").auto_shrink([false, false]).show(ui, side);
        });
        egui::TopBottomPanel::top(id.with("title")).show_separator_line(false)
            .frame(egui::Frame::none().inner_margin(egui::Margin { left: 16.0, right: 12.0, top: if look.head.is_empty() { 6.0 } else { 10.0 }, bottom: 0.0 })).show_inside(ui, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if cross(ui) { *open = false; }
                if !look.head.is_empty() {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| { ui.add(egui::Label::new(bold(ui, look.head).size(16.0)).truncate().selectable(false)); });
                }
            });
        });
        let bottom = Rounding { se: ROUND, ..Rounding::ZERO };
        egui::TopBottomPanel::bottom(id.with("buttons")).show_separator_line(true)
            .frame(egui::Frame::none().fill(v.window_fill).rounding(bottom).inner_margin(egui::Margin { left: 16.0, right: 14.0, top: 8.0, bottom: 8.0 })).show_inside(ui, |ui| theme::right_row(ui, buttons));
        egui::CentralPanel::default().frame(egui::Frame::none().inner_margin(egui::Margin { left: 12.0, right: 12.0, top: 6.0, bottom: 8.0 })).show_inside(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            if look.scroll { egui::ScrollArea::vertical().id_salt("body").auto_shrink([false, false]).show(ui, body); } else { body(ui); }
        });
    });
}

/// La croix qui ferme la fenêtre.
fn cross(ui: &mut Ui) -> bool {
    let (r, cross) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), Sense::click());
    if cross.hovered() { ui.painter().rect_filled(r, 6.0, ui.visuals().selection.bg_fill); }
    let stroke = Stroke::new(1.5_f32, ui.visuals().text_color());
    for d in [egui::vec2(5.0, 5.0), egui::vec2(5.0, -5.0)] { ui.painter().line_segment([r.center() - d, r.center() + d], stroke); }
    cross.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

// ---- Dans le panneau bleu ----

fn navy(dark: bool) -> Color32 { if dark { Color32::from_rgb(16, 33, 58) } else { NAVY } }

/// Couleurs du texte, des liens et de la barre de défilement sur le bleu nuit.
fn on_navy(ui: &mut Ui) {
    let v = ui.visuals_mut();
    v.override_text_color = Some(LIGHT);
    v.hyperlink_color = SKY;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.noninteractive] { w.fg_stroke.color = LIGHT; }
}

fn disc(ui: &Ui, c: egui::Pos2, r: f32, icon: Icon) {
    ui.painter().circle_filled(c, r, Color32::from_rgb(52, 92, 142));
    icons::draw(ui.painter(), c, r / 12.0, icon, SKY);
}

/// Texte secondaire.
pub(crate) fn note(ui: &mut Ui, text: impl Into<String>) { ui.add(egui::Label::new(egui::RichText::new(text.into()).size(13.0).color(SOFT)).wrap()); }

/// Texte important.
pub(crate) fn strong(ui: &mut Ui, text: impl Into<String>) { ui.add(egui::Label::new(bold(ui, text).color(LIGHT)).wrap()); }

/// Un grand chiffre et ce qu'il compte.
pub(crate) fn figure(ui: &mut Ui, value: impl Into<String>, label: impl Into<String>) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(bold(ui, value).size(27.0).color(Color32::WHITE));
        note(ui, label);
    });
}

/// Étape numérotée d'un mode d'emploi.
pub(crate) fn step(ui: &mut Ui, n: usize, text: &str) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.label(bold(ui, format!("{n}.")).size(13.0).color(Color32::WHITE));
        note(ui, text);
    });
}

pub(crate) fn rule(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0_f32, Color32::from_white_alpha(43)));
}

/// Entrée du panneau (onglet, filtre, section) : bleu clair si elle est choisie. `right` : un nombre, à droite.
pub(crate) fn entry(ui: &mut Ui, icon: Option<Icon>, text: &str, right: &str, on: bool) -> Response {
    let color = if on { INK } else { LIGHT };
    let family = if on { theme::bold_family(ui.ctx()) } else { egui::FontFamily::Proportional };
    let width = ui.available_width();
    let count = ui.painter().layout_no_wrap(right.to_string(), FontId::new(13.0, family.clone()), color);
    let lead = if icon.is_some() { 32.0 } else { 9.0 };
    let label = ui.painter().layout(text.to_string(), FontId::new(14.0, family), color, width - lead - count.size().x - 14.0);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, (label.size().y + 8.0).max(27.0)), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, text));
    let fill = if on { SKY } else if r.hovered() || r.has_focus() { Color32::from_white_alpha(24) } else { Color32::TRANSPARENT };
    ui.painter().rect_filled(rect, 7.0, fill);
    if let Some(icon) = icon { disc(ui, egui::pos2(rect.left() + 17.0, rect.center().y), 9.0, icon); }
    let up = theme::lift(ui.ctx()) / 2.0;
    ui.painter().galley(egui::pos2(rect.left() + lead, rect.center().y - label.size().y / 2.0 - up), label, color);
    ui.painter().galley(egui::pos2(rect.right() - 9.0 - count.size().x, rect.center().y - count.size().y / 2.0 - up), count, color);
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Titre d'un groupe d'entrées.
pub(crate) fn group(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(bold(ui, text).size(12.5).color(SOFT));
}

/// Le logo et le nom, au milieu du panneau (À propos).
pub(crate) fn brand(ui: &mut Ui, name: &str, under: &str) {
    ui.add_space((ui.available_height() / 2.0 - 100.0).max(0.0));
    ui.vertical_centered(|ui| {
        theme::logo_size(ui, 92.0);
        ui.label(bold(ui, name).size(18.0).color(Color32::WHITE));
        note(ui, under);
    });
}

/// Le logo et le nom en haut du panneau, avant les étapes du premier lancement.
pub(crate) fn welcome(ui: &mut Ui, name: &str, under: &str) {
    theme::logo_size(ui, 64.0);
    ui.label(bold(ui, name).size(19.0).color(Color32::WHITE));
    note(ui, under);
}

// ---- À droite ----

fn card_frame(ui: &Ui) -> egui::Frame {
    let dark = ui.visuals().dark_mode;
    egui::Frame::none().fill(ui.visuals().panel_fill).rounding(10.0).inner_margin(egui::Margin::symmetric(14.0, 10.0))
        .outer_margin(egui::Margin { left: 1.0, right: 1.0, top: 1.0, bottom: 2.0 })
        .shadow(egui::Shadow { offset: egui::vec2(0.0, 1.0), blur: 4.0, spread: 0.0, color: if dark { Color32::from_black_alpha(70) } else { Color32::from_rgba_unmultiplied(31, 58, 95, 34) } })
}

/// Vignette à choisir : aperçu d'une page (ou dossier), nom et précision.
pub(crate) fn thumbnail(ui: &mut Ui, key: &str, png: Option<&'static [u8]>, name: &str, under: &str, on: bool) -> bool {
    let width = ui.available_width();
    let height = 150.0;
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, height + 44.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, name));
    let v = ui.visuals();
    let (fill, border) = if on { (v.selection.bg_fill, Stroke::new(2.0_f32, v.selection.stroke.color)) }
        else { (if r.hovered() || r.has_focus() { v.widgets.hovered.bg_fill } else { v.panel_fill }, v.widgets.noninteractive.bg_stroke) };
    let (ink, soft) = (v.text_color(), v.weak_text_color());
    ui.painter().rect(rect.shrink(1.0), 8.0, fill, border);
    let area = Rect::from_min_size(rect.min + egui::vec2(6.0, 6.0), egui::vec2(width - 12.0, height - 6.0));
    let id = egui::Id::new(("thumbnail", key));
    let texture = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id)).or_else(|| {
        let i = image::load_from_memory(png?).ok()?.into_rgba8();
        let size = [i.width() as usize, i.height() as usize];
        let t = ui.ctx().load_texture(key, egui::ColorImage::from_rgba_unmultiplied(size, &i), egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        Some(t)
    });
    match texture {
        Some(texture) => {
            let size = texture.size_vec2();
            let size = size * (area.width() / size.x).min(area.height() / size.y);
            let page = Rect::from_center_size(area.center(), size);
            egui::Image::new(&texture).paint_at(ui, page);
            ui.painter().rect_stroke(page, 0.0, Stroke::new(1.0_f32, Color32::from_gray(200)));
        }
        None => disc(ui, area.center(), 22.0, Icon::Folder),
    }
    let title = bold(ui, name).color(ink);
    let title = egui::WidgetText::from(title).into_galley(ui, Some(egui::TextWrapMode::Truncate), width - 8.0, egui::TextStyle::Body);
    ui.painter().galley(egui::pos2(rect.center().x - title.size().x / 2.0, rect.top() + height + 4.0), title, ink);
    let note = egui::WidgetText::from(egui::RichText::new(under).size(11.5).color(soft))
        .into_galley(ui, Some(egui::TextWrapMode::Truncate), width - 8.0, egui::TextStyle::Body);
    ui.painter().galley(egui::pos2(rect.center().x - note.size().x / 2.0, rect.top() + height + 23.0), note, soft);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(crate::i18n::t("Utiliser ce modèle")).clicked()
}

/// Carte blanche, sur toute la largeur. Titre vide : aucun.
pub(crate) fn card<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R { card_with(ui, title, "", add) }

/// Carte avec un texte discret à droite du titre.
pub(crate) fn card_with<R>(ui: &mut Ui, title: &str, right: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_frame(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        if !title.is_empty() {
            ui.horizontal(|ui| {
                ui.label(bold(ui, title).size(14.5));
                if !right.is_empty() { ui.with_layout(Layout::right_to_left(Align::Center), |ui| { ui.add(egui::Label::new(muted(ui, right)).truncate()); }); }
            });
        }
        add(ui)
    }).inner
}

fn muted(ui: &Ui, text: impl Into<String>) -> egui::RichText { egui::RichText::new(text.into()).size(13.0).color(theme::tone(ui, Tone::Muted)) }

/// Explication, en gris.
pub(crate) fn hint(ui: &mut Ui, text: impl Into<String>) { ui.add(egui::Label::new(muted(ui, text)).wrap()); }

/// Chiffres en évidence, côte à côte.
pub(crate) fn tiles(ui: &mut Ui, list: &[(String, &str)]) {
    ui.columns(list.len(), |cols| {
        for (ui, (value, label)) in cols.iter_mut().zip(list) {
            card(ui, "", |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let color = theme::tone(ui, Tone::Link);
                ui.add(egui::Label::new(bold(ui, value).size(20.0).color(color)).truncate());
                // Aligné à gauche : une colonne étire sinon les mots d'un texte sur deux lignes.
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| hint(ui, *label));
            });
        }
    });
}

/// Ligne d'une liste dans une carte, grise une fois sur deux.
pub(crate) fn stripe<R>(ui: &mut Ui, i: usize, add: impl FnOnce(&mut Ui) -> R) -> R {
    let fill = if i % 2 == 1 { ui.visuals().faint_bg_color } else { Color32::TRANSPARENT };
    egui::Frame::none().fill(fill).rounding(4.0).inner_margin(egui::Margin::symmetric(8.0, 4.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(add).inner
    }).inner
}

/// Colonne de largeur fixe dans une ligne ; le contenu trop long est coupé.
pub(crate) fn cell<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(egui::vec2(width, 20.0), Layout::left_to_right(Align::Center), |ui| { ui.set_min_width(width); ui.set_max_width(width); add(ui) }).inner
}

/// Un choix parmi deux, dans un cadre : icône, nom, explication.
pub(crate) fn option(ui: &mut Ui, icon: Icon, title: &str, help: &str, on: bool) -> bool {
    let width = ui.available_width() - 2.0;
    let color = ui.visuals().text_color();
    let name = ui.painter().layout(title.to_string(), FontId::new(14.0, theme::bold_family(ui.ctx())), color, width - 56.0);
    let text = (!help.is_empty()).then(|| ui.painter().layout(help.to_string(), FontId::proportional(13.0), theme::tone(ui, Tone::Muted), width - 56.0));
    let height = name.size().y + text.as_ref().map_or(0.0, |g| g.size().y + 2.0);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, height + 22.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, title));
    let strong = ui.visuals().hyperlink_color;
    let (fill, stroke) = if on { (theme::pale(ui, Tone::Link), Stroke::new(2.0_f32, strong)) }
        else if r.hovered() || r.has_focus() { (ui.visuals().selection.bg_fill, Stroke::new(1.0_f32, SKY)) }
        else { (ui.visuals().panel_fill, ui.visuals().widgets.inactive.bg_stroke) };
    ui.painter().rect(rect.shrink(1.0), 8.0, fill, stroke);
    icons::disc(ui.painter(), egui::pos2(rect.left() + 25.0, rect.top() + 11.0 + name.size().y / 2.0), 12.0, icon, Kind::Normal, true);
    let at = egui::pos2(rect.left() + 46.0, rect.top() + 11.0);
    let below = name.size().y + 2.0;
    ui.painter().galley(at, name, color);
    if let Some(g) = text { ui.painter().galley(at + egui::vec2(0.0, below), g, color); }
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Un choix parmi quelques mots, en boutons accolés.
pub(crate) fn segments<T: PartialEq + Clone>(ui: &mut Ui, value: &mut T, list: &[(T, &str)]) -> bool {
    let (font, strong) = (FontId::proportional(14.0), FontId::new(14.0, theme::bold_family(ui.ctx())));
    let names: Vec<_> = list.iter().map(|(v, name)| ui.painter().layout_no_wrap(name.to_string(), if v == value { strong.clone() } else { font.clone() }, Color32::PLACEHOLDER)).collect();
    // Textes longs (autres langues) : des marges plus petites plutôt qu'un débordement.
    let text: f32 = names.iter().map(|g| g.size().x).sum();
    let pad = ((ui.available_width() - text) / names.len() as f32).clamp(8.0, 24.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(text + pad * names.len() as f32, 29.0), Sense::hover());
    let line = ui.visuals().widgets.inactive.bg_stroke;
    let base = ui.id().with(("segments", rect.left() as i32, list[0].1));
    let (mut x, mut changed, last) = (rect.left(), false, list.len() - 1);
    for (i, ((v, name), g)) in list.iter().zip(names).enumerate() {
        let r = Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(g.size().x + pad, rect.height()));
        let on = v == value;
        let hit = ui.interact(r, base.with(i), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        hit.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, *name));
        let round = |side: bool| if side { 7.0 } else { 0.0 };
        let corners = Rounding { nw: round(i == 0), sw: round(i == 0), ne: round(i == last), se: round(i == last) };
        let fill = if on { theme::main_fill(ui) } else if hit.hovered() || hit.has_focus() { ui.visuals().selection.bg_fill } else { ui.visuals().panel_fill };
        ui.painter().rect_filled(r, corners, fill.gamma_multiply(if ui.is_enabled() { 1.0 } else { 0.5 }));
        if i > 0 { ui.painter().vline(r.left(), r.y_range(), line); }
        let color = if on { Color32::WHITE } else { ui.visuals().text_color() };
        ui.painter().galley(r.center() - g.size() / 2.0 - egui::vec2(0.0, theme::lift(ui.ctx()) / 2.0), g, color.gamma_multiply(if ui.is_enabled() { 1.0 } else { 0.5 }));
        if hit.clicked() && !on { *value = v.clone(); changed = true; }
        x = r.right();
        if changed { break; }
    }
    ui.painter().rect_stroke(rect, 7.0, line);
    changed
}

// ---- Réglages ----

/// Un réglage sur une ligne : le nom et l'explication à gauche, la commande à droite (`width` : sa place).
/// Un trait la sépare de ce qui précède dans la carte.
pub(crate) fn setting<R>(ui: &mut Ui, label: &str, help: &str, width: f32, control: impl FnOnce(&mut Ui) -> R) -> (R, Rect) {
    separate(ui);
    let color = ui.visuals().text_color();
    let full = ui.available_width();
    let room = (full - width - 12.0).max(80.0);
    let name = ui.painter().layout(label.to_string(), FontId::new(14.0, theme::bold_family(ui.ctx())), color, room);
    let text = (!help.is_empty()).then(|| ui.painter().layout(help.to_string(), FontId::proportional(13.0), theme::tone(ui, Tone::Muted), room));
    let height = name.size().y + text.as_ref().map_or(0.0, |g| g.size().y + 1.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(full, height.max(28.0) + 4.0), Sense::hover());
    let fade = if ui.is_enabled() { 1.0 } else { 0.5 };
    let top = rect.center().y - height / 2.0;
    let below = name.size().y + 1.0;
    ui.painter().galley_with_override_text_color(egui::pos2(rect.left(), top), name, color.gamma_multiply(fade));
    if let Some(g) = text { ui.painter().galley_with_override_text_color(egui::pos2(rect.left(), top + below), g, theme::tone(ui, Tone::Muted).gamma_multiply(fade)); }
    let right = Rect::from_min_max(egui::pos2(rect.right() - width, rect.top()), rect.max);
    let inner = ui.allocate_new_ui(egui::UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)), control).inner;
    (inner, rect)
}

/// Réglage à activer ou désactiver : un interrupteur ; toute la ligne se clique.
pub(crate) fn toggle(ui: &mut Ui, on: &mut bool, label: &str, help: &str) -> bool { toggle_with(ui, on, label, help, 0.0, |_| {}) }

/// Interrupteur avec un autre réglage à sa gauche, large de `extra`.
pub(crate) fn toggle_with(ui: &mut Ui, on: &mut bool, label: &str, help: &str, extra: f32, add: impl FnOnce(&mut Ui)) -> bool {
    let before = *on;
    let ((), rect) = setting(ui, label, help, 38.0 + if extra > 0.0 { extra + 8.0 } else { 0.0 }, |ui| {
        switch(ui, on, label);
        if extra > 0.0 { add(ui); }
    });
    // Le nom du réglage aussi.
    let name = Rect::from_min_max(rect.min, egui::pos2(rect.right() - 38.0 - extra - 8.0, rect.bottom()));
    let hit = ui.interact(name, ui.id().with(("toggle", label)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    if hit.clicked() { *on = !*on; }
    *on != before
}

/// L'interrupteur : bleu nuit et point à droite quand il est activé.
pub(crate) fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let (rect, mut r) = ui.allocate_exact_size(egui::vec2(38.0, 21.0), Sense::click());
    if r.clicked() { *on = !*on; r.mark_changed(); }
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, label));
    let how = ui.ctx().animate_bool(r.id, *on);
    let fade = |c: Color32| if ui.is_enabled() { c } else { c.gamma_multiply(0.5) };
    let track = rect.shrink(0.75);
    let line = if r.hovered() || r.has_focus() { Stroke::new(1.5_f32, SKY) } else if *on { Stroke::new(1.5_f32, theme::main_fill(ui)) } else { Stroke::new(1.5_f32, ui.visuals().widgets.inactive.bg_stroke.color) };
    ui.painter().rect(track, track.height() / 2.0, fade(if *on { theme::main_fill(ui) } else { ui.visuals().extreme_bg_color }), Stroke::new(line.width, fade(line.color)));
    let x = egui::lerp(track.left() + 10.0..=track.right() - 10.0, how);
    ui.painter().circle_filled(egui::pos2(x, track.center().y), 6.0, fade(if *on { Color32::WHITE } else { theme::tone(ui, Tone::Muted) }));
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Réglage sur toute la largeur : le nom, l'explication, puis la commande dessous.
pub(crate) fn wide<R>(ui: &mut Ui, label: &str, help: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    separate(ui);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(bold(ui, label));
        if !help.is_empty() { hint(ui, help); }
        control(ui)
    }).inner
}

/// Trait fin entre deux réglages (rien en haut d'une carte).
fn separate(ui: &mut Ui) {
    if ui.min_rect().height() < 1.0 { return; }
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 3.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0_f32, theme::line(ui)));
}

/// Le fond d'une carte dont le contenu est placé à la main (longues listes).
pub(crate) fn card_back(ui: &Ui, rect: Rect) {
    let f = card_frame(ui);
    ui.painter().add(f.shadow.as_shape(rect, f.rounding));
    ui.painter().rect_filled(rect, f.rounding, f.fill);
}
