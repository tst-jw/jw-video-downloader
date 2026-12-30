//! La fenêtre principale : menu, arbre des catégories, liste en colonnes.
use crate::i18n::{t, tf};
use crate::icons::{Icon, Kind};
use crate::theme::Tone;
use crate::{actions, convert, api, extras, picks_of, plan, publications, set_checked, theme, treestate::State, App, Node, Row};
use eframe::egui::{self, Color32, RichText};
use egui_extras::{Column, TableBuilder};
use std::{collections::HashMap, sync::atomic::Ordering};

/// La présence et les sous-titres juste après le titre : visibles sans défiler.
const COLUMNS: [&str; 13] = ["Titre", "Lien", "Vidéo", "Audio", "Sous-titres", "Durée", "Taille", "Qualité", "Publiée le", "Mise à jour le", "Abréviation", "Catégorie", "Nom de fichier"];
/// Colonnes de chiffres, alignées à droite.
const NUMBERS: std::ops::RangeInclusive<usize> = 5..=7;
/// Colonnes qui n'ont pas de sens dans une liste d'audios.
const VIDEO_ONLY: [usize; 3] = [3, 4, 7];

/// Nom d'origine jw.org sans la langue ni la qualité : « pkon_F_035_r720P » -> « pkon_035 ».
fn short(m: &api::Media, lang: &str) -> String {
    let code = m.files.iter().find(|f| !f.url.is_empty())
        .map_or("", |f| f.url.rsplit('/').next().unwrap_or("").split('.').next().unwrap_or(""));
    let code = code.rsplit_once("_r").map_or(code, |x| x.0);
    code.split('_').filter(|p| !p.eq_ignore_ascii_case(lang) && *p != "cnt").collect::<Vec<_>>().join("_")
}

fn file_name(r: &Row, s: &crate::settings::Settings) -> String {
    match r.file() {
        Some(p) => p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()),
        None => r.m.pick(&s.qualite, s.sous_titres).map_or(String::new(), |f| crate::names::target_name(&r.m, f, &s.regles)),
    }
}

/// Hauteur de l'image (720, 480…) : celle du fichier présent, sinon celle qui sera téléchargée.
fn quality_of(r: &Row, s: &crate::settings::Settings) -> u32 {
    if r.m.is_audio() { return 0; }
    if let Some(p) = r.file() {
        let name = p.file_stem().map_or(String::new(), |n| n.to_string_lossy().to_lowercase());
        if let Some(i) = name.rfind("_r") {
            let digits: String = name[i + 2..].chars().take_while(char::is_ascii_digit).collect();
            if let Ok(h) = digits.parse() { return h; }
        }
    }
    r.m.pick(&s.qualite, s.sous_titres).map_or(0, |f| api::height(&f.label))
}

/// Les deux flèches de tri ; celle du sens actif est en couleur.
pub(crate) fn arrows(ui: &mut egui::Ui, sorted: Option<bool>) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(11.0, 16.0), egui::Sense::hover());
    let (x, y) = (rect.center().x, rect.center().y);
    let color = |on: bool| if on { ui.visuals().hyperlink_color } else { Color32::from_gray(160) };
    let tri = |a: f32, tip: f32, c: Color32| egui::Shape::convex_polygon(
        vec![egui::pos2(x - 4.5, a), egui::pos2(x, tip), egui::pos2(x + 4.5, a)], c, egui::Stroke::NONE);
    ui.painter().add(tri(y - 1.5, y - 7.0, color(sorted == Some(true))));
    ui.painter().add(tri(y + 1.5, y + 7.0, color(sorted == Some(false))));
}

/// Cellule de tableau, avec son trait dessous ; `right` : alignée à droite.
fn cell(ui: &mut egui::Ui, right: bool, add: impl FnOnce(&mut egui::Ui)) {
    if right { ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add); } else { add(ui); }
}

/// En-tête de colonne qui trie la liste ; rend `true` au clic.
fn header_cell(header: &mut egui_extras::TableRow<'_, '_>, name: &'static str, help: &'static str, right: bool, sorted: Option<bool>) -> bool {
    let r = header.col(|ui| {
        theme::header_cell(ui);
        let title = egui::Label::new(theme::bold(ui, t(name))).selectable(false);
        if right { ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { arrows(ui, sorted); ui.add(title); }); }
        else { ui.add(title); arrows(ui, sorted); }
    }).1;
    let tip = if help.is_empty() { t("Cliquer pour trier").to_string() } else { format!("{}\n{}", t(help), t("Cliquer pour trier")) };
    r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked()
}

/// Ce que l'on sait d'une vidéo de « Vidéos à part » : propriétés de la vidéo et dates du fichier.
#[derive(Clone, Default)]
pub(crate) struct FileInfo { pub props: crate::meta::Props, pub size: u64, pub modified: Option<std::time::SystemTime>, pub created: Option<std::time::SystemTime> }

impl FileInfo {
    fn read(p: &std::path::Path) -> Self {
        let md = p.metadata().ok();
        let mut props = crate::meta::props(p);
        if props.height == 0 {
            // Pas de hauteur dans le fichier : celle du nom d'origine (« _r720P »).
            let name = p.file_stem().map_or(String::new(), |n| n.to_string_lossy().to_lowercase());
            if let Some(i) = name.rfind("_r") { props.height = name[i + 2..].chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0); }
        }
        Self { props, size: md.as_ref().map_or(0, |m| m.len()), modified: md.as_ref().and_then(|m| m.modified().ok()), created: md.as_ref().and_then(|m| m.created().ok()) }
    }
}

/// « 1:23:45 » ou « 4:05 ».
fn clock(secs: f64) -> String {
    let s = secs.round() as u64;
    if s == 0 { String::new() } else if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// La colonne « Son » d'une vidéo : 0 rien, 1 « Téléchargé » (MP3 de jw.org), 2 « Généré ».
fn sound_state(r: &Row) -> u8 {
    r.sound.as_deref().map_or(0, |p| if crate::sound::generated(p) { 2 } else { 1 })
}

enum Act { Open(String), Media(String), Checked, Toggle(String) }

/// « Tout déplier ».
pub(crate) fn expand_all(nodes: &mut [Node]) { set_expand(nodes, true); }

/// « Tout replier ».
pub(crate) fn collapse(ctx: &egui::Context, nodes: &mut [Node]) { set_expand(nodes, false); collapse_all(ctx, nodes); }

/// Remet à `v` le drapeau « tout déplier » de tous les nœuds.
fn set_expand(nodes: &mut [Node], v: bool) {
    for n in nodes {
        // « Tout déplier » laisse fermées les publications, lues seulement à la demande.
        n.expand = v && n.container && !publications::is_publication(&n.key);
        if let Some(c) = n.children.as_mut() { set_expand(c, v); }
    }
}

/// Referme toutes les catégories déjà lues.
fn collapse_all(ctx: &egui::Context, nodes: &[Node]) {
    for n in nodes {
        if n.container {
            let id = egui::Id::new("tree").with(&n.key);
            let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ctx, id, false);
            state.set_open(false);
            state.store(ctx);
        }
        if let Some(c) = &n.children { collapse_all(ctx, c); }
    }
}

/// Bulle d'aide d'une catégorie : sa couleur expliquée, avec les chiffres.
fn color_help(state: Option<&(State, usize, usize)>, audio: bool) -> String {
    match state {
        None => t("Couleur pas encore calculée (lecture de jw.org en cours).").into(),
        Some((State::None, _, total)) if audio => tf("Rouge : aucun des {0} audios n'est téléchargé.", &[total]),
        Some((State::Partial, here, total)) if audio => tf("Orange : {0} audio(s) sur {1} téléchargé(s), {2} à télécharger.", &[here, total, &(total - here)]),
        Some((State::All, _, total)) if audio => tf("Vert : les {0} audios sont tous téléchargés.", &[total]),
        Some((State::None, _, total)) => tf("Rouge : aucune des {0} vidéos n'est téléchargée.", &[total]),
        Some((State::Partial, here, total)) => tf("Orange : {0} vidéo(s) sur {1} téléchargée(s), {2} à télécharger.", &[here, total, &(total - here)]),
        Some((State::All, _, total)) => tf("Vert : les {0} vidéos sont toutes téléchargées.", &[total]),
    }
}

/// Petite barre d'avancement et « 13 / 20 », à droite d'une catégorie.
fn gauge(ui: &egui::Ui, rect: egui::Rect, state: State, here: usize, total: usize, strong: bool) {
    let y = rect.center().y;
    theme::row_text(ui, &format!("{here} / {total}"), rect.right() - 74.0, 66.0, y, strong, true);
    let bar = egui::Rect::from_min_size(egui::pos2(rect.right() - 134.0, y - 3.0), egui::vec2(52.0, 6.0));
    let red = theme::tone(ui, Tone::Red);
    let (back, front) = match state {
        State::None => (red.lerp_to_gamma(ui.visuals().panel_fill, 0.45), red),
        State::Partial => (theme::pale(ui, Tone::Orange), Color32::from_rgb(229, 138, 19)),
        State::All => (theme::tone(ui, Tone::Green), theme::tone(ui, Tone::Green)),
    };
    ui.painter().rect_filled(bar, 3.0, back);
    if state == State::Partial {
        let part = (52.0 * here as f32 / total.max(1) as f32).max(3.0);
        ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(part, 6.0)), 3.0, front);
    }
}

/// Une ligne de l'arbre : flèche, case, nom, avancement. Rend la ligne et « case changée ».
fn tree_row(ui: &mut egui::Ui, depth: usize, open: Option<f32>, checked: &mut bool, name: &str, tip: &'static str,
            state: Option<&(State, usize, usize)>, on: bool) -> (egui::Response, bool) {
    let (rect, response) = theme::full_row(ui, on);
    let y = rect.center().y;
    let x = |d: usize| rect.left() + 14.0 + d as f32 * 22.0;
    if !ui.is_rect_visible(rect) { return (response, false); }
    // Traits verticaux : à quelle catégorie appartient la ligne.
    for d in 0..depth { ui.painter().vline(x(d), rect.y_range(), ui.visuals().widgets.noninteractive.bg_stroke); }
    if let Some(turn) = open {
        let rot = egui::emath::Rot2::from_angle(turn * std::f32::consts::FRAC_PI_2);
        let c = egui::pos2(x(depth), y);
        let points = [egui::vec2(-2.5, -4.5), egui::vec2(3.5, 0.0), egui::vec2(-2.5, 4.5)].map(|v| c + rot * v).to_vec();
        ui.painter().add(egui::Shape::convex_polygon(points, theme::tone(ui, Tone::Muted), egui::Stroke::NONE));
    }
    let size = ui.spacing().icon_width;
    let left = x(depth) + 10.0;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(egui::pos2(left, rect.top()), egui::vec2(size, rect.height())))
        .layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.spacing_mut().interact_size.y = size;
    let changed = theme::checkbox(&mut child, checked, "").on_hover_text(t(tip)).changed();
    let left = left + size + 8.0;
    theme::row_text(ui, name, left, (rect.right() - 142.0 - left).max(20.0), y, on, false);
    if let Some(&(s, here, total)) = state { gauge(ui, rect, s, here, total, on); }
    (response, changed)
}

fn draw(ui: &mut egui::Ui, n: &mut Node, depth: usize, acts: &mut Vec<Act>, selected: &str, states: &HashMap<String, (State, usize, usize)>, audio: bool) {
    let state = states.get(&n.key);
    let audio = audio || n.key == api::AUDIO_ROOT;
    let help = if state.is_none() && publications::is_publication(&n.key) {
        t("Publication lue : sa liste n'est demandée à jw.org qu'à l'ouverture.").to_string()
    } else { color_help(state, audio) };
    // Les niveaux propres à l'application sont nommés dans la langue de l'interface.
    let name = match n.key.as_str() { api::VIDEO_ROOT => t("Vidéo").to_string(), api::AUDIO_ROOT => t("Audio").to_string(), _ => n.name.clone() };
    if n.container {
        let id = egui::Id::new("tree").with(&n.key);
        let mut fold = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, n.key == api::VIDEO_ROOT);
        // « Tout déplier » : ouvre ce qui est dessous, au fur et à mesure de sa lecture.
        if n.expand {
            fold.set_open(true);
            if let Some(c) = n.children.as_mut() {
                for x in c { x.expand = x.container; }
                n.expand = false;
            }
        }
        let (row, changed) = tree_row(ui, depth, Some(fold.openness(ui.ctx())), &mut n.checked, &name, "Cocher toute la catégorie", state, false);
        if changed { let v = n.checked; set_checked(n, v); acts.push(Act::Checked); }
        // Simple clic : ouvre ou referme (pas de double-clic sur une catégorie).
        if row.on_hover_text(format!("{name}\n{help}\n{}", t("Clic : ouvrir ou refermer."))).clicked() { fold.toggle(ui); }
        fold.show_body_unindented(ui, |ui| {
            if n.children.is_none() && !n.loading { acts.push(Act::Open(n.key.clone())); }
            match n.children.as_mut() {
                None => { ui.label(t("(chargement…)")); }
                Some(c) => for x in c { draw(ui, x, depth + 1, acts, selected, states, audio); },
            }
        });
        fold.store(ui.ctx());
    } else {
        n.expand = false;
        let (row, changed) = tree_row(ui, depth, None, &mut n.checked, &name, "Cocher toute la sous-catégorie", state, selected == n.key);
        if changed { acts.push(Act::Checked); }
        let row = row.on_hover_text(format!("{}\n{help}\n{}", n.name, t(if audio { "Clic : afficher ses audios. Double-clic : tout cocher dans cette sous-catégorie, ou tout décocher." } else { "Clic : afficher ses vidéos. Double-clic : tout cocher dans cette sous-catégorie, ou tout décocher." })));
        if row.clicked() { acts.push(Act::Media(n.key.clone())); }
        if row.double_clicked() { acts.push(Act::Toggle(n.key.clone())); }
    }
}

impl App {
    /// Vidéos cochées : celles des catégories cochées (même pas encore ouvertes) et celles cochées une à une.
    /// Rend leur nombre, la taille de celles qui restent à télécharger, et le nombre de branches cochées.
    fn count_checked(&self) -> (usize, u64, usize) {
        let mut picks = Vec::new();
        picks_of(&self.roots, &[], &mut picks);
        let mut set: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for p in &picks { if let Some(k) = self.tree.keys(&p.key) { set.extend(k.iter().map(String::as_str)); } }
        for k in &self.excluded { set.remove(k.as_str()); }
        set.extend(self.chosen.keys().map(String::as_str));
        let bytes = set.iter().map(|k| match self.sizes.get(*k) {
            Some(&(size, here)) => if here { 0 } else { size },
            // Hors des catégories (lien collé) : lue dans la vidéo elle-même.
            None => self.chosen.get(*k).and_then(|v| Some((&v.0, v.0.pick(&self.s.qualite, self.s.sous_titres)?)))
                .map_or(0, |(m, f)| {
                    let (video, sound) = crate::present::locate(&self.index, m, f);
                    if crate::plan::complete(&self.s, m.is_audio(), video.is_some(), sound.is_some()) { 0 } else { f.filesize }
                }),
        }).sum();
        // Sous-titres seuls : la taille des vidéos ne compte pas.
        (set.len(), if self.s.subs_only() { 0 } else { bytes }, picks.len())
    }

    /// Toutes les vidéos cochées, toutes catégories confondues, dans la liste (décochables une à une).
    /// Les cases des catégories sont remplacées par les vidéos elles-mêmes.
    pub(crate) fn show_selection(&mut self) {
        let mut picks = Vec::new();
        picks_of(&self.roots, &[], &mut picks);
        if let Some(p) = picks.iter().find(|p| self.tree.keys(&p.key).is_none()) {
            self.status = t(if publications::is_publication(&p.key) {
                "Des publications cochées n'ont pas encore été lues : cliquez dessus une fois, ou téléchargez directement."
            } else { "Les catégories sont encore en lecture : réessayez dans un instant." }).into();
            return;
        }
        let mut list: extras::Videos = self.chosen.values().cloned().collect();
        let mut seen: std::collections::HashSet<String> = list.iter().map(|v| v.0.key.clone()).collect();
        for p in &picks {
            for k in self.tree.keys(&p.key).into_iter().flatten() {
                if self.excluded.contains(k) || !seen.insert(k.clone()) { continue; }
                if let Some((m, owner)) = self.tree.video(k) { list.push((m.clone(), plan::two(&crate::names_of(&self.roots, owner)))); }
            }
        }
        if list.is_empty() { self.status = t("Aucun fichier coché.").into(); return; }
        for n in &mut self.roots { set_checked(n, false); }
        self.excluded.clear();
        self.chosen = list.iter().map(|v| (v.0.key.clone(), v.clone())).collect();
        self.ui.filter.clear();
        let msg = tf("{0} fichier(s) coché(s), toutes catégories.", &[&list.len()]);
        self.show_list(list, msg, false);
    }

    /// « Vider la liste » : la liste de droite et le filtre ; les coches et les fichiers ne changent pas.
    pub(crate) fn clear_list(&mut self) {
        self.rows.clear();
        self.current.clear();
        self.rows_key.clear();
        self.ui.filter.clear();
        self.anchor = None;
        self.sort = None;
        self.status.clear();
    }

    fn sort_rows(&mut self, column: usize) {
        let asc = match self.sort { Some((c, a)) if c as usize == column => !a, _ => true };
        self.sort = Some((column as u8, asc));
        let s = &self.s;
        match column {
            0 => self.rows.sort_by_cached_key(|r| api::natural_key(&r.m.title)),
            2 => self.rows.sort_by_key(|r| (r.size == 0, r.file().is_none(), !r.complete(s))),
            3 => self.rows.sort_by_key(|r| sound_state(r)),
            4 => self.rows.sort_by_key(|r| r.subs),
            5 => self.rows.sort_by(|x, y| x.m.duration.total_cmp(&y.m.duration)),
            6 => self.rows.sort_by_key(|r| r.size),
            7 => self.rows.sort_by_key(|r| quality_of(r, s)),
            8 => self.rows.sort_by(|x, y| x.m.published.cmp(&y.m.published)),
            9 => self.rows.sort_by_cached_key(|r| r.m.updated().unwrap_or_default()),
            10 => self.rows.sort_by_cached_key(|r| api::natural_key(&short(&r.m, &s.langue))),
            11 => self.rows.sort_by_cached_key(|r| api::natural_key(&r.path.join(", "))),
            _ => self.rows.sort_by_cached_key(|r| api::natural_key(&file_name(r, s))),
        }
        if !asc { self.rows.reverse(); }
    }

    /// « 12 vidéos, 3 audios ».
    fn kinds(files: &[std::path::PathBuf]) -> String {
        let audios = files.iter().filter(|p| crate::sound::is_sound(p)).count();
        let videos = files.len() - audios;
        let mut parts = Vec::new();
        if videos == 1 { parts.push(t("1 vidéo").to_string()); }
        if videos > 1 { parts.push(tf("{0} vidéos", &[&videos])); }
        if audios == 1 { parts.push(t("1 audio").to_string()); }
        if audios > 1 { parts.push(tf("{0} audios", &[&audios])); }
        parts.join(", ")
    }

    /// Dossiers « _ » et vidéos signalées : (nom en français, fichiers).
    fn aside_groups(&self) -> Vec<(&'static str, Vec<std::path::PathBuf>)> {
        let mut groups = self.aside.clone();
        for (kind, name) in [("Mise à jour", "Mises à jour sur jw.org"), ("Retirée de jw.org", "Retirées, pas encore rangées"),
                             ("Abîmée", "Abîmées"), ("Incomplète", "Incomplètes")] {
            let files: Vec<_> = self.flagged.iter().filter(|x| x.0 == kind).map(|x| x.1.clone()).collect();
            if !files.is_empty() { groups.push((name, files)); }
        }
        // Les sons non reconnus restent à leur place : ils sont seulement montrés avec les « Non reconnues ».
        let left: Vec<_> = self.flagged.iter().filter(|x| x.0 == "Non reconnue").map(|x| x.1.clone()).collect();
        if !left.is_empty() {
            match groups.iter_mut().find(|g| g.0 == "Non reconnues") {
                Some(g) => g.1.extend(left.into_iter().filter(|p| !g.1.contains(p)).collect::<Vec<_>>()),
                None => groups.push(("Non reconnues", left)),
            }
        }
        groups
    }

    /// Entrées « À part » en bas du panneau de gauche ; la liste s'affiche dans la fenêtre.
    /// Bouton « Langue » : sur la ligne des boutons principaux, à gauche de « Télécharger les fichiers cochés ».
    fn language_picker(&mut self, ui: &mut egui::Ui, lang_changed: &mut bool) {
        let cur = self.langs.iter().find(|l| l.code == self.s.langue).map(|l| l.label()).unwrap_or(self.s.langue.clone());
        let idle = self.busy.is_none();
        ui.add_enabled_ui(idle, |ui| {
            ui.spacing_mut().interact_size.y = 32.0;
            let combo = egui::ComboBox::from_id_salt("lang").selected_text(format!("       {} {}", t("Langue :"), cur)).width(240.0).show_ui(ui, |ui| {
                ui.spacing_mut().interact_size.y = 20.0;
                for l in &self.langs {
                    if ui.selectable_label(l.code == self.s.langue, l.label()).clicked() && l.code != self.s.langue {
                        self.s.langue = l.code.clone(); *lang_changed = true;
                    }
                }
            });
            let rect = combo.response.rect;
            crate::icons::disc(ui.painter(), egui::pos2(rect.left() + 20.0, rect.center().y), 11.0, Icon::Globe, Kind::Normal, true);
            combo.response.on_hover_text(t("Langue des vidéos et des audios"));
        });
    }

    fn aside_section(&mut self, ui: &mut egui::Ui) {
        let groups = self.aside_groups();
        if groups.is_empty() { return; }
        let max = (ui.available_height() - 80.0).max(120.0);
        // Le bord du haut se fait glisser pour agrandir ou réduire la partie.
        egui::TopBottomPanel::bottom("aside").frame(egui::Frame::none().inner_margin(egui::Margin::symmetric(8.0, 2.0))).resizable(true).default_height(150.0).height_range(60.0..=max).show_inside(ui, |ui| {
            ui.add_space(4.0);
            theme::band(ui, t("Fichiers à part"));
            ui.add_space(2.0);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (name, files) in groups {
                    let chosen = self.aside_view == Some(name);
                    let (rect, row) = theme::full_row(ui, chosen);
                    theme::row_text(ui, t(name), rect.left() + 8.0, rect.width() - 160.0, rect.center().y, chosen, false);
                    theme::row_text(ui, &Self::kinds(&files), rect.right() - 144.0, 140.0, rect.center().y, chosen, true);
                    if row.on_hover_text(t("Afficher ces fichiers dans la liste de droite")).clicked() {
                        self.aside_view = if chosen { None } else { Some(name) };
                    }
                }
            });
        });
    }

    fn aside_table(&mut self, ui: &mut egui::Ui, name: &'static str) {
        let mut files = self.aside_groups().into_iter().find(|g| g.0 == name).map(|g| g.1).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.set_min_height(36.0);
            ui.label(theme::bold(ui, format!("{} ({})", t(name), Self::kinds(&files))).size(16.0));
            if theme::button(ui, true, Icon::Back, t("Retour à la liste"), Kind::Normal).clicked() { self.aside_view = None; }
        });
        ui.separator();
        let root = std::path::PathBuf::from(self.s.dossier.trim());
        let title_of = |p: &std::path::Path| {
            let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            stem.rsplit_once(" (").map_or(stem.clone(), |x| x.0.to_string())
        };
        let folder_of = |p: &std::path::Path| p.parent().and_then(|d| d.strip_prefix(&root).ok()).map_or(String::new(), |d| d.display().to_string());
        let cache = &mut self.props;
        let known = |cache: &mut HashMap<std::path::PathBuf, FileInfo>, p: &std::path::Path| -> FileInfo {
            cache.entry(p.to_path_buf()).or_insert_with(|| FileInfo::read(p)).clone()
        };
        if let Some((column, asc)) = self.aside_sort {
            match column {
                0 => files.sort_by_cached_key(|p| api::natural_key(&title_of(p))),
                1 => files.sort_by_key(|p| crate::sound::is_sound(p)),
                2 => files.sort_by_cached_key(|p| api::natural_key(&folder_of(p))),
                3 => files.sort_by(|a, b| known(cache, a).props.duration.total_cmp(&known(cache, b).props.duration)),
                4 => files.sort_by_key(|p| known(cache, p).props.height),
                5 => files.sort_by_key(|p| known(cache, p).size),
                6 => files.sort_by_key(|p| known(cache, p).modified),
                7 => files.sort_by_key(|p| known(cache, p).created),
                8 => files.sort_by_cached_key(|p| api::natural_key(&known(cache, p).props.album)),
                _ => files.sort_by_cached_key(|p| api::natural_key(&p.file_name().unwrap_or_default().to_string_lossy())),
            }
            if !asc { files.reverse(); }
        }
        let sort = &mut self.aside_sort;
        egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            theme::table(ui);
            let mut table = TableBuilder::new(ui).max_scroll_height(f32::INFINITY).striped(true).resizable(true).sense(egui::Sense::click())
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center));
            for width in [320.0, 80.0, 250.0, 70.0, 80.0, 90.0, 110.0, 110.0, 180.0, 360.0] { table = table.column(Column::initial(width).at_least(60.0).clip(true)); }
            table.header(30.0, |mut header| {
                for (i, column) in ["Titre", "Type", "Dossier", "Durée", "Qualité", "Taille", "Modifiée le", "Créée le", "Album", "Nom de fichier"].into_iter().enumerate() {
                    let sorted = sort.and_then(|(c, asc)| (c == i).then_some(asc));
                    if header_cell(&mut header, column, "", (3..=5).contains(&i), sorted) { *sort = Some((i, sorted != Some(true))); }
                }
            })
            .body(|body| {
                body.rows(24.0, files.len(), |mut line| {
                    let p = &files[line.index()];
                    let file = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    let title = title_of(p);
                    line.col(|ui| {
                        let response = theme::link(ui, &title);
                        if response.clicked() { extras::open(p); }
                        response.context_menu(|ui| actions::file_menu(ui, p));
                    });
                    line.col(|ui| cell(ui, false, |ui| { ui.label(t(if crate::sound::is_sound(p) { "Audio" } else { "Vidéo" })); }));
                    line.col(|ui| cell(ui, false, |ui| { ui.label(folder_of(p)); }));
                    let info = known(cache, p);
                    line.col(|ui| cell(ui, true, |ui| { ui.label(clock(info.props.duration)); }));
                    line.col(|ui| cell(ui, true, |ui| { if info.props.height > 0 { ui.label(format!("{}p", info.props.height)); } }));
                    line.col(|ui| cell(ui, true, |ui| { if info.size > 0 { ui.label(format!("{:.1} Mo", info.size as f64 / 1048576.0)); } }));
                    line.col(|ui| cell(ui, false, |ui| { ui.label(extras::dmy(info.modified)); }));
                    line.col(|ui| cell(ui, false, |ui| { ui.label(extras::dmy(info.created)); }));
                    line.col(|ui| cell(ui, false, |ui| { ui.label(&info.props.album); }));
                    line.col(|ui| cell(ui, false, |ui| { ui.label(file); }));
                    line.response().context_menu(|ui| actions::file_menu(ui, p));
                });
            });
        });
    }

    /// Liste vide : quoi faire, et ce que veulent dire les couleurs de l'arbre.
    fn empty_list(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() / 2.0 - 120.0).max(10.0));
            ui.label(theme::bold(ui, t("Choisissez une sous-catégorie à gauche")).size(18.0));
            ui.label(RichText::new(t("ou tapez un titre dans « Filtrer » et cherchez-le partout")).color(theme::tone(ui, Tone::Muted)));
            ui.add_space(8.0);
            if theme::button(ui, self.busy.is_none(), Icon::SearchAll, t("Chercher partout"), Kind::Normal).clicked() {
                self.ui.cmds.push(if self.ui.filter.trim().is_empty() { crate::commands::Cmd::FocusFilter } else { crate::commands::Cmd::SearchAll });
            }
            ui.add_space(14.0);
            // Un bloc centré, aligné à gauche à l'intérieur.
            ui.allocate_ui_with_layout(egui::vec2(230.0, 80.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                for (color, text) in [(theme::tone(ui, Tone::Green), "Tout est téléchargé"), (Color32::from_rgb(229, 138, 19), "Une partie est téléchargée"), (theme::tone(ui, Tone::Red), "Rien n'est encore téléchargé")] {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 6.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, 3.0, color);
                        ui.label(t(text));
                    });
                }
            });
        });
    }

    fn table(&mut self, ui: &mut egui::Ui) {
        let filter = self.ui.filter.clone();
        let visible: Vec<usize> = (0..self.rows.len()).filter(|&i| extras::matches(&self.rows[i].m.title, &filter)).collect();
        let sel = self.sel_info();
        let ticked_rows = self.ticked();
        let many = (ticked_rows.len() > 1).then(|| self.sel_of(ticked_rows));
        let mut many_cmds = Vec::new();
        let idle = self.busy.is_none();
        let mut clicked = None;
        let mut cmds = Vec::new();
        // (ligne visible, Ctrl, Maj, clic droit, double-clic)
        let mut hit: Option<(usize, bool, bool, bool, bool)> = None;
        // Case cochée d'un simple clic : point de départ d'un Maj+clic.
        let mut self_anchor = None;
        let all = !visible.is_empty() && visible.iter().all(|&i| self.rows[i].checked);
        let mut all_new = all;
        // Une liste d'audios seuls : sans « Son », « Sous-titres » ni « Qualité ».
        let audio = !self.rows.is_empty() && self.rows.iter().all(|r| r.m.is_audio());
        let hidden = move |i: usize| audio && VIDEO_ONLY.contains(&i);
        // La colonne de présence porte le nom de ce que la liste contient.
        let presence = if audio { "Audio" } else if self.rows.iter().any(|r| r.m.is_audio()) { "Fichier" } else { "Vidéo" };
        let (sort, rows, s) = (self.sort, &mut self.rows, &self.s);
        egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
            // Sinon le texte sélectionnable capte le clic droit.
            ui.style_mut().interaction.selectable_labels = false;
            theme::table(ui);
            // Le titre prend la place qui reste : « État » et « Sous-titres » se voient sans défiler.
            let title = (ui.available_width() - 648.0).clamp(200.0, 420.0);
            let mut table = TableBuilder::new(ui).max_scroll_height(f32::INFINITY).striped(true).resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .sense(egui::Sense::click())
                .column(Column::exact(26.0));
            for (i, width) in [title, 46.0, 118.0, 104.0, 108.0, 70.0, 84.0, 82.0, 100.0, 116.0, 110.0, 200.0, 360.0].into_iter().enumerate() {
                if !hidden(i) { table = table.column(Column::initial(width).at_least(if i == 1 { 40.0 } else { 50.0 }).clip(true)); }
            }
            table.header(30.0, |mut header| {
                // Case de l'en-tête : coche ou décoche toutes les vidéos affichées.
                header.col(|ui| {
                    theme::header_cell(ui);
                    theme::checkbox(ui, &mut all_new, "").on_hover_text(t("Cocher ou décocher tous les fichiers affichés"));
                });
                for (i, name) in COLUMNS.iter().enumerate().filter(|x| !hidden(x.0)) {
                    let sorted = match sort { Some((c, a)) if c as usize == i => Some(a), _ => None };
                    // « Lien » ne se trie pas.
                    if i == 1 { header.col(|ui| { theme::header_cell(ui); ui.label(theme::bold(ui, t(name))); }); continue; }
                    // Tout l'en-tête de la colonne trie.
                    let help = if i == 3 { "L'audio tiré d'une vidéo reste à côté d'elle, dans le dossier « Vidéo »." } else { "" };
                    if header_cell(&mut header, if i == 2 { presence } else { name }, help, NUMBERS.contains(&i), sorted) { clicked = Some(i); }
                }
            })
            .body(|body| {
                body.rows(24.0, visible.len(), |mut line| {
                    let index = line.index();
                    let r: &mut Row = &mut rows[visible[index]];
                    line.set_selected(r.selected);
                    let ticked = many.as_ref().filter(|_| r.checked);
                    line.col(|ui| {
                        let response = theme::checkbox(ui, &mut r.checked, "").on_hover_text(t("Cochée : sera téléchargée avec « Télécharger les fichiers cochés »"));
                        // Maj+clic sur la case coche aussi toute la suite.
                        if response.clicked() && ui.input(|i| i.modifiers.shift) { hit = Some((index, false, true, false, false)); }
                        else if response.clicked() { self_anchor = Some(visible[index]); }
                    });
                    line.col(|ui| cell(ui, false, |ui| {
                        // Vidéo présente : titre en bleu nuit, un clic l'ouvre. Un audio seul ne l'ouvre pas.
                        if let Some(p) = r.file() {
                            let tip = if !r.m.is_audio() { "Ouvrir la vidéo" } else { "Écouter" };
                            let response = theme::link(ui, &r.m.title).on_hover_text(t(tip));
                            if response.clicked() {
                                // Ctrl ou Maj : on coche, sans ouvrir.
                                let m = ui.input(|i| i.modifiers);
                                if m.command || m.shift { hit = Some((index, m.command, m.shift, false, false)); } else { extras::open(p); }
                            }
                            if response.secondary_clicked() { hit = Some((index, false, false, true, false)); }
                            response.context_menu(|ui| crate::commands::row_menu(ui, &sel, ticked, idle, &mut cmds, &mut many_cmds));
                        } else {
                            ui.label(&r.m.title);
                        }
                    }));
                    line.col(|ui| cell(ui, false, |ui| {
                        let Some(url) = actions::link(&s.langue, &r.m) else { return };
                        if theme::globe(ui).on_hover_text(&url).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(url)); }
                    }));
                    line.col(|ui| cell(ui, false, |ui| {
                        if r.size == 0 { return; }
                        let here = t(if r.m.is_audio() { "Présent" } else { "Présente" });
                        if let Some(p) = r.file() {
                            let tip = if r.m.is_audio() { t("Déjà dans votre dossier. Cliquer pour l'écouter.") } else { t("Déjà dans votre dossier. Cliquer pour ouvrir la vidéo.") };
                            if theme::pill(ui, here, Tone::Green, true).on_hover_text(tip).clicked() { extras::open(p); }
                        }
                        // L'audio est là et le réglage ne demande que lui.
                        else if r.complete(s) { theme::pill(ui, t("Absente"), Tone::Muted, false).on_hover_text(t("Seul l'audio est gardé, comme le demande le réglage « Audio seul ».")); }
                        else { theme::pill(ui, t("À télécharger"), Tone::Red, false).on_hover_text(t("Pas encore dans votre dossier")); }
                    }));
                    if !audio { line.col(|ui| cell(ui, false, |ui| {
                        // Un clic ouvre le fichier son, pas la vidéo.
                        let (label, tone, tip) = match sound_state(r) {
                            1 => (t("Téléchargé"), Tone::Green, t("Le MP3 publié par jw.org, pris tel quel. Cliquer pour l'écouter.")),
                            2 => (t("Généré"), Tone::Violet, t("Tiré de la vidéo par l'application. Cliquer pour l'écouter.")),
                            _ => return,
                        };
                        if theme::pill(ui, label, tone, true).on_hover_text(tip).clicked() {
                            if let Some(p) = &r.sound { extras::open(p); }
                        }
                    })); }
                    if !audio { line.col(|ui| cell(ui, false, |ui| {
                        if r.m.is_audio() { return; }
                        let file = r.sub.clone();
                        match file {
                            Some(f) => {
                                // « Générés » (Whisper) garde son violet ; « Téléchargés » est vert, comme « Présente » (le bleu se perdait sur une ligne survolée ou sélectionnée).
                                let generated = r.subs == "Générés";
                                let tip = if generated { t("Sous-titres générés automatiquement par Whisper, sur ce PC. Cliquer pour les ouvrir.") } else { t("Ouvrir les sous-titres") };
                                if theme::pill(ui, t(r.subs), if generated { Tone::Violet } else { Tone::Green }, true).on_hover_text(tip).clicked() { convert::edit(s, &f); }
                            }
                            None if r.subs == "Disponibles" => { theme::pill(ui, t(r.subs), Tone::Muted, false).on_hover_text(t("jw.org propose des sous-titres, pas encore téléchargés. Clic droit › Télécharger les sous-titres.")); }
                            None => { ui.label(RichText::new(t(r.subs)).color(theme::tone(ui, Tone::Muted)))
                                .on_hover_text(t("Pas de sous-titres sur jw.org pour cette vidéo. Une fois téléchargée : clic droit › Générer les sous-titres (Whisper).")); }
                        }
                    })); }
                    line.col(|ui| cell(ui, true, |ui| { let d = r.m.duration as u64; ui.label(format!("{}:{:02}", d / 60, d % 60)); }));
                    line.col(|ui| cell(ui, true, |ui| { if r.size > 0 { ui.label(format!("{:.1} Mo", r.size as f64 / 1048576.0)); } }));
                    if !audio { line.col(|ui| cell(ui, true, |ui| { let q = quality_of(r, s); if q > 0 { ui.label(format!("{q}p")); } })); }
                    line.col(|ui| cell(ui, false, |ui| {
                        let p = &r.m.published;
                        if let (Some(y), Some(m), Some(d)) = (p.get(0..4), p.get(5..7), p.get(8..10)) { ui.label(format!("{d}/{m}/{y}")); }
                    }));
                    line.col(|ui| cell(ui, false, |ui| {
                        // Seulement si jw.org a remplacé le fichier après la publication.
                        if let Some(d) = r.m.updated() { ui.label(api::fr_date(&d)).on_hover_text(t("Date à laquelle jw.org a remplacé ce fichier")); }
                    }));
                    line.col(|ui| cell(ui, false, |ui| { ui.label(short(&r.m, &s.langue)); }));
                    line.col(|ui| cell(ui, false, |ui| { ui.label(r.path.join(", ")); }));
                    line.col(|ui| cell(ui, false, |ui| { ui.label(file_name(r, s)); }));
                    let response = line.response();
                    if response.clicked() || response.secondary_clicked() || response.double_clicked() {
                        let m = response.ctx.input(|i| i.modifiers);
                        hit = Some((index, m.command, m.shift, response.secondary_clicked(), response.double_clicked()));
                    }
                    response.context_menu(|ui| crate::commands::row_menu(ui, &sel, ticked, idle, &mut cmds, &mut many_cmds));
                });
            });
        });
        if all_new != all { for &i in &visible { self.rows[i].checked = all_new; } }
        if let Some((index, ctrl, shift, right, double)) = hit {
            let row = visible[index];
            // La ligne cliquée devient la ligne courante ; Ctrl coche ou décoche, Maj coche toute la suite.
            let from = self.anchor.and_then(|a| visible.iter().position(|&v| v == a)).unwrap_or(index);
            for r in &mut self.rows { r.selected = false; }
            self.rows[row].selected = true;
            if right {
                ui.data_mut(|d| d.remove::<bool>(crate::commands::menu_scope()));
                self.anchor = Some(row);
            } else if ctrl {
                self.rows[row].checked = !self.rows[row].checked;
                self.anchor = Some(row);
            } else if shift {
                for &v in &visible[from.min(index)..=from.max(index)] { self.rows[v].checked = true; }
            } else {
                self.anchor = Some(row);
                if double { if let Some(p) = self.rows[row].file() { extras::open(p); } }
            }
        } else if self_anchor.is_some() {
            self.anchor = self_anchor;
        }
        self.ui.many_cmds.extend(many_cmds);
        self.ui.cmds.extend(cmds);
        if let Some(c) = clicked { self.sort_rows(c); }
    }

    /// Barre des boutons principaux, en haut : langue, puis les actions avec leurs icônes rondes.
    fn main_bar(&mut self, ui: &mut egui::Ui, lang_changed: &mut bool) {
        use crate::commands::Cmd;
        use theme::{icon_button, Icon};
        let mut out = Vec::new();
        ui.horizontal(|ui| {
            self.language_picker(ui, lang_changed);
            if self.busy.is_some() {
                if icon_button(ui, Icon::Stop, t("Arrêter"), true).on_hover_text(t("Interrompre le travail en cours")).clicked() { out.push(Cmd::Stop); }
                if !self.progress.1.is_empty() {
                    ui.add(egui::ProgressBar::new(self.progress.0).desired_width(260.0).fill(theme::SKY).text(self.progress.1.clone()));
                }
            } else {
                if theme::count_button(ui, Icon::Download, t("Télécharger les fichiers cochés"), self.checked.0)
                    .on_hover_text(format!("{}  ({})", t("Télécharger tout ce qui est coché, de toutes les catégories"), crate::keys::text(&crate::keys::DOWNLOAD))).clicked() { out.push(Cmd::Download); }
                theme::status_gap(ui);
                if icon_button(ui, Icon::Search, t("Analyser le dossier racine"), false)
                    .on_hover_text(t("Reconnaître les fichiers du dossier racine et proposer de les renommer, déplacer ou ranger")).clicked() { out.push(Cmd::Analyse); }
                if icon_button(ui, Icon::Check, t("Contrôler mes fichiers"), false)
                    .on_hover_text(t("Vérifier vos fichiers : abîmés, mis à jour ou retirés de jw.org")).clicked() { out.push(Cmd::Verify); }
                if icon_button(ui, Icon::Star, t("Nouveautés"), false)
                    .on_hover_text(t("Vidéos et audios publiés récemment sur jw.org")).clicked() { out.push(Cmd::News); }
            }
            if icon_button(ui, Icon::Log, t("Activités"), false)
                .on_hover_text(format!("{}  ({})", t("Afficher ou masquer la fenêtre des activités en cours"), crate::keys::text(&crate::keys::ACTIVITY))).clicked() { out.push(Cmd::Activity); }
        });
        self.ui.cmds.extend(out);
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        let focused = ctx.input(|i| i.focused);
        if focused && !self.focused { self.reread(); }
        self.focused = focused;
        // Dossier racine à choisir : seule cette question est affichée.
        if self.ui.root.is_some() {
            egui::CentralPanel::default().frame(egui::Frame::none().fill(theme::ground(ctx))).show(ctx, |_| {});
            self.root_window(ctx);
            // « En savoir plus » de la première étape.
            crate::guide::window(ctx, &mut self.ui.manual, &mut self.ui.guide_page);
            return;
        }
        self.shortcuts(ctx);
        self.checked = self.count_checked();
        // Le fond, visible autour des cartes.
        ctx.layer_painter(egui::LayerId::background()).rect_filled(ctx.screen_rect(), 0.0, theme::ground(ctx));
        let mut acts = Vec::new();
        let mut lang_changed = false;

        // En haut : seulement les menus.
        egui::TopBottomPanel::top("menu").show_separator_line(false).frame(theme::bar(ctx, 8.0, 4.0)).show(ctx, |ui| {
            egui::menu::bar(ui, |ui| self.menu(ui));
        });
        // Sous les menus : les boutons principaux.
        egui::TopBottomPanel::top("main_bar").show_separator_line(false).frame(theme::bar(ctx, 4.0, 9.0)).show(ctx, |ui| self.main_bar(ui, &mut lang_changed));
        // Tout en bas : la barre d'état.
        egui::TopBottomPanel::bottom("status").show_separator_line(false).frame(theme::status(ctx)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if !self.status.is_empty() {
                    // Message trop long : coupé (en entier dans la bulle), le reste de la barre se voit toujours.
                    let room = (ui.available_width() - 560.0).max(200.0);
                    ui.scope(|ui| { ui.set_max_width(room); ui.add(egui::Label::new(&self.status).truncate()); });
                    theme::status_gap(ui);
                }
                let (count, bytes, _) = self.checked;
                ui.label(if bytes > 0 { tf("{0} cochée(s), {1} à télécharger", &[&count, &extras::size_text(bytes)]) } else { tf("{0} cochée(s)", &[&count]) });
                theme::status_gap(ui);
                // Un clic sur « Dossier racine : » ouvre les Paramètres, sans aspect de lien.
                let label = ui.add(egui::Label::new(t("Dossier racine :")).selectable(false).sense(egui::Sense::click()))
                    .on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t("Changer le dossier racine dans les Paramètres"));
                if label.clicked() && self.busy.is_none() { self.open_settings(crate::settings_window::FOLDERS); }
                if ui.link(&self.s.dossier).on_hover_text(t("Ouvrir le dossier racine")).clicked() { extras::open(std::path::Path::new(self.s.dossier.trim())); }
            });
        });
        egui::SidePanel::left("tree").show_separator_line(false).frame(theme::side(ctx)).default_width(455.0).min_width(450.0).resizable(true).show(ctx, |ui| {
            theme::band(ui, t("jw.org par catégorie"));
            ui.add_space(4.0);
            // Au-dessus de l'arbre, à gauche : les quatre boutons de l'arbre.
            {
                use crate::commands::Cmd;
                let mut out = Vec::new();
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                ui.horizontal_wrapped(|ui| {
                    for (c, help) in [(Cmd::CheckAll, "Tout cocher, dans toutes les catégories"), (Cmd::UncheckAll, "Tout décocher, dans toutes les catégories"),
                                      (Cmd::ExpandAll, "Ouvrir toutes les catégories et sous-catégories"), (Cmd::CollapseAll, "Refermer toutes les catégories")] {
                        let r = theme::small_button(ui, true, c.icon(), &c.label()).on_hover_text(t(help));
                        if r.clicked() { out.push(c); }
                    }
                });
                if out.iter().any(|c| matches!(c, Cmd::CheckAll | Cmd::UncheckAll)) { acts.push(Act::Checked); }
                self.ui.cmds.extend(out);
                ui.add_space(4.0);
            }
            self.aside_section(ui);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let cur = self.current.clone();
                for n in self.roots.iter_mut() { draw(ui, n, 0, &mut acts, &cur, &self.colors, false); }
            });
        });
        // La case de l'arbre qui vient de changer doit valoir avant de relire la liste.
        for a in &acts { if let Act::Toggle(key) = a { self.toggle_whole(key); } }
        if acts.iter().any(|a| matches!(a, Act::Checked | Act::Toggle(_))) { self.excluded.clear(); }
        self.sync_rows();
        egui::CentralPanel::default().frame(theme::center(ctx)).show(ctx, |ui| {
            if let Some(name) = self.aside_view { self.aside_table(ui, name); return; }
            self.filter_bar(ui);
            ui.add_space(2.0);
            if self.rows.is_empty() && self.current.is_empty() {
                self.empty_list(ui);
            } else {
                self.table(ui);
            }
        });

        self.keep_rows();
        // Fenêtre ouverte : l'appli est assombrie derrière et attend (sauf le Guide et l'Activité, à lire en travaillant).
        if self.asking(ctx) { extras::dim(ctx); }
        self.windows(ctx);
        for a in acts {
            match a {
                Act::Open(k) => self.load_children(&k),
                Act::Media(k) => { self.aside_view = None; self.load_media(&k); }
                Act::Checked | Act::Toggle(_) => {}
            }
        }
        self.run_cmds(ctx);
        if ctx.input(|i| i.viewport().close_requested()) { let _ = self.s.save(); }
        if let Some(c) = &self.busy { if c.load(Ordering::Relaxed) { ctx.request_repaint(); } }
        if lang_changed { self.reset_language(); }
    }
    fn clear_color(&self, v: &egui::Visuals) -> [f32; 4] { v.panel_fill.to_normalized_gamma_f32() }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { let _ = self.s.save(); }
}
