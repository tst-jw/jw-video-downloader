//! La fenêtre principale : menu, arbre des catégories, liste en colonnes.
use crate::i18n::{ic, t, tf};
use crate::{actions, convert, api, extras, picks_of, plan, set_checked, theme, treestate::State, App, Node, Row, DARK_RED, GREEN};
use eframe::egui::{self, Color32, RichText};
use egui_extras::{Column, TableBuilder};
use std::{collections::HashMap, sync::atomic::Ordering};

const DARK_ORANGE: Color32 = Color32::from_rgb(200, 100, 0);
const LINK_BLUE: Color32 = Color32::from_rgb(0, 110, 255);
const COLUMNS: [&str; 10] = ["Titre", "Abréviation", "Durée", "Taille", "Qualité", "Publiée le", "État", "Sous-titres", "Catégorie", "Nom de fichier"];

/// Nom d'origine jw.org sans la langue ni la qualité : « pkon_F_035_r720P » -> « pkon_035 ».
fn short(m: &api::Media, lang: &str) -> String {
    let code = m.files.iter().find(|f| !f.url.is_empty())
        .map_or("", |f| f.url.rsplit('/').next().unwrap_or("").split('.').next().unwrap_or(""));
    let code = code.rsplit_once("_r").map_or(code, |x| x.0);
    code.split('_').filter(|p| !p.eq_ignore_ascii_case(lang) && *p != "cnt").collect::<Vec<_>>().join("_")
}

fn file_name(r: &Row, s: &crate::settings::Settings) -> String {
    match &r.found {
        Some(p) => p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()),
        None => r.m.pick(&s.qualite, s.sous_titres).map_or(String::new(), |f| crate::names::target_name(&r.m, f, &s.regles)),
    }
}

/// Hauteur de l'image (720, 480…) : celle du fichier présent, sinon celle qui sera téléchargée.
fn quality_of(r: &Row, s: &crate::settings::Settings) -> u32 {
    if let Some(p) = &r.found {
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

/// Couleur lisible aussi sur fond sombre.
fn tone(ui: &egui::Ui, c: Color32) -> Color32 {
    if ui.visuals().dark_mode { c.lerp_to_gamma(Color32::WHITE, 0.35) } else { c }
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

enum Act { Open(String), Media(String), Checked }

/// « Tout déplier ».
pub(crate) fn expand_all(nodes: &mut [Node]) { set_expand(nodes, true); }

/// « Tout replier ».
pub(crate) fn collapse(ctx: &egui::Context, nodes: &mut [Node]) { set_expand(nodes, false); collapse_all(ctx, nodes); }

/// Remet à `v` le drapeau « tout déplier » de tous les nœuds.
fn set_expand(nodes: &mut [Node], v: bool) {
    for n in nodes {
        n.expand = v && n.container;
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
fn color_help(state: Option<&(State, usize, usize)>) -> String {
    match state {
        None => t("Couleur pas encore calculée (lecture de jw.org en cours).").into(),
        Some((State::None, _, total)) => tf("Rouge : aucune des {0} vidéos n'est téléchargée.", &[total]),
        Some((State::Partial, here, total)) => tf("Orange : {0} vidéo(s) sur {1} téléchargée(s), {2} à télécharger.", &[here, total, &(total - here)]),
        Some((State::All, _, total)) => tf("Vert : les {0} vidéos sont toutes téléchargées.", &[total]),
    }
}

fn draw(ui: &mut egui::Ui, n: &mut Node, acts: &mut Vec<Act>, selected: &str, states: &HashMap<String, (State, usize, usize)>) {
    let mut name = RichText::new(n.name.as_str());
    let state = states.get(&n.key);
    if let Some((s, ..)) = state {
        name = name.color(tone(ui, match s { State::None => DARK_RED, State::Partial => DARK_ORANGE, State::All => GREEN }));
    }
    let help = color_help(state);
    if n.container {
        let id = egui::Id::new("tree").with(&n.key);
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
        // « Tout déplier » : ouvre ce qui est dessous, au fur et à mesure de sa lecture.
        if n.expand {
            state.set_open(true);
            if let Some(c) = n.children.as_mut() {
                for x in c { x.expand = x.container; }
                n.expand = false;
            }
        }
        let (mut single, mut double) = (false, false);
        state.show_header(ui, |ui| {
            let was = n.checked;
            ui.checkbox(&mut n.checked, "").on_hover_text(t("Cocher toute la catégorie"));
            if was != n.checked { let v = n.checked; set_checked(n, v); acts.push(Act::Checked); }
            let response = ui.add(egui::Label::new(name).selectable(false).sense(egui::Sense::click()))
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!("{help}\n{}", t("Clic : ouvrir ou refermer. Double-clic : cocher toutes ses vidéos.")));
            double = response.double_clicked();
            single = response.clicked() && !double;
        })
        .body(|ui| {
            if n.children.is_none() && !n.loading { acts.push(Act::Open(n.key.clone())); }
            match n.children.as_mut() {
                None => { ui.label(t("(chargement…)")); }
                Some(c) => for x in c { draw(ui, x, acts, selected, states); },
            }
        });
        // Simple clic : ouvre ou referme. Double-clic : ouvre et sélectionne toutes ses vidéos.
        if single || double {
            let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
            if double { state.set_open(true); } else { state.toggle(ui); }
            state.store(ui.ctx());
        }
        if double { set_checked(n, true); acts.push(Act::Checked); }
    } else {
        n.expand = false;
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            if ui.checkbox(&mut n.checked, "").on_hover_text(t("Cocher toute la sous-catégorie")).changed() { acts.push(Act::Checked); }
            let response = ui.selectable_label(selected == n.key, name)
                .on_hover_text(format!("{help}\n{}", t("Clic : afficher ses vidéos. Double-clic : les cocher toutes.")));
            if response.clicked() { acts.push(Act::Media(n.key.clone())); }
            if response.double_clicked() { n.checked = true; acts.push(Act::Checked); }
        });
    }
}

fn subs_color(s: &str) -> Color32 {
    match s { "Téléchargés" => GREEN, "Disponibles" => DARK_RED, _ => Color32::GRAY }
}

impl App {
    /// Nombre de vidéos cochées : celles des catégories cochées (même pas encore ouvertes) et celles cochées une à une.
    fn checked_videos(&self, picks: &[plan::Pick]) -> usize {
        let mut set: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for p in picks { if let Some(k) = self.tree.keys(&p.key) { set.extend(k.iter().map(String::as_str)); } }
        for k in &self.excluded { set.remove(k.as_str()); }
        set.extend(self.chosen.keys().map(String::as_str));
        set.len()
    }

    /// Toutes les vidéos cochées, toutes catégories confondues, dans la liste (décochables une à une).
    /// Les cases des catégories sont remplacées par les vidéos elles-mêmes.
    pub(crate) fn show_selection(&mut self) {
        let mut picks = Vec::new();
        picks_of(&self.roots, &[], &mut picks);
        if picks.iter().any(|p| self.tree.keys(&p.key).is_none()) {
            self.status = t("Les catégories sont encore en lecture : réessayez dans un instant.").into();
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
        if list.is_empty() { self.status = t("Aucune vidéo cochée.").into(); return; }
        for n in &mut self.roots { set_checked(n, false); }
        self.excluded.clear();
        self.chosen = list.iter().map(|v| (v.0.key.clone(), v.clone())).collect();
        let msg = tf("Sélection : {0} vidéo(s) cochée(s), toutes catégories.", &[&list.len()]);
        self.show_list(list, msg, false);
    }

    fn sort_rows(&mut self, column: usize) {
        let asc = match self.sort { Some((c, a)) if c as usize == column => !a, _ => true };
        self.sort = Some((column as u8, asc));
        let s = &self.s;
        match column {
            0 => self.rows.sort_by_cached_key(|r| api::natural_key(&r.m.title)),
            1 => self.rows.sort_by_cached_key(|r| api::natural_key(&short(&r.m, &s.langue))),
            2 => self.rows.sort_by(|x, y| x.m.duration.total_cmp(&y.m.duration)),
            3 => self.rows.sort_by_key(|r| r.size),
            4 => self.rows.sort_by_key(|r| quality_of(r, s)),
            5 => self.rows.sort_by(|x, y| x.m.published.cmp(&y.m.published)),
            6 => self.rows.sort_by_key(|r| (r.size == 0, r.found.is_none())),
            7 => self.rows.sort_by_key(|r| r.subs),
            8 => self.rows.sort_by_cached_key(|r| api::natural_key(&r.path.join(", "))),
            _ => self.rows.sort_by_cached_key(|r| api::natural_key(&file_name(r, s))),
        }
        if !asc { self.rows.reverse(); }
    }

    /// Dossiers « _ » et vidéos signalées : (nom en français, fichiers).
    fn aside_groups(&self) -> Vec<(&'static str, Vec<std::path::PathBuf>)> {
        let mut groups = self.aside.clone();
        for (kind, name) in [("Mise à jour", "Mises à jour sur jw.org"), ("Retirée de jw.org", "Retirées, pas encore rangées"),
                             ("Abîmée", "Abîmées"), ("Incomplète", "Incomplètes")] {
            let files: Vec<_> = self.flagged.iter().filter(|x| x.0 == kind).map(|x| x.1.clone()).collect();
            if !files.is_empty() { groups.push((name, files)); }
        }
        groups
    }

    /// Entrées « À part » en bas du panneau de gauche ; la liste s'affiche dans la fenêtre.
    /// Bouton « Langue » : sur la ligne des boutons principaux, à gauche de « Télécharger la sélection ».
    fn language_picker(&mut self, ui: &mut egui::Ui, lang_changed: &mut bool) {
        let cur = self.langs.iter().find(|l| l.code == self.s.langue).map(|l| l.label()).unwrap_or(self.s.langue.clone());
        let idle = self.busy.is_none();
        ui.add_enabled_ui(idle, |ui| {
            ui.spacing_mut().interact_size.y = 32.0;
            egui::ComboBox::from_id_salt("lang").selected_text(format!("{} {}", t("Langue :"), cur)).width(230.0).show_ui(ui, |ui| {
                ui.spacing_mut().interact_size.y = 20.0;
                for l in &self.langs {
                    if ui.selectable_label(l.code == self.s.langue, l.label()).clicked() && l.code != self.s.langue {
                        self.s.langue = l.code.clone(); *lang_changed = true;
                    }
                }
            }).response.on_hover_text(t("Langue des vidéos"));
        });
    }

    fn aside_section(&mut self, ui: &mut egui::Ui) {
        let groups = self.aside_groups();
        if groups.is_empty() { return; }
        let max = (ui.available_height() - 80.0).max(120.0);
        // Le bord du haut se fait glisser pour agrandir ou réduire la partie.
        egui::TopBottomPanel::bottom("aside").resizable(true).default_height(150.0).height_range(60.0..=max).show_inside(ui, |ui| {
            ui.add_space(4.0);
            theme::band(ui, t("Vidéos à part"));
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (name, files) in groups {
                    let chosen = self.aside_view == Some(name);
                    if ui.selectable_label(chosen, format!("{} ({})", t(name), files.len())).on_hover_text(t("Afficher ces fichiers dans la liste de droite")).clicked() {
                        self.aside_view = if chosen { None } else { Some(name) };
                    }
                }
            });
        });
    }

    fn aside_table(&mut self, ui: &mut egui::Ui, name: &'static str) {
        let mut files = self.aside_groups().into_iter().find(|g| g.0 == name).map(|g| g.1).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(theme::bold(ui, format!("{} ({})", t(name), files.len())).size(16.0));
            if ui.button(ic("⏴", "Retour à la liste des vidéos")).clicked() { self.aside_view = None; }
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
                1 => files.sort_by_cached_key(|p| api::natural_key(&folder_of(p))),
                2 => files.sort_by(|a, b| known(cache, a).props.duration.total_cmp(&known(cache, b).props.duration)),
                3 => files.sort_by_key(|p| known(cache, p).props.height),
                4 => files.sort_by_key(|p| known(cache, p).size),
                5 => files.sort_by_key(|p| known(cache, p).modified),
                6 => files.sort_by_key(|p| known(cache, p).created),
                7 => files.sort_by_cached_key(|p| api::natural_key(&known(cache, p).props.album)),
                _ => files.sort_by_cached_key(|p| api::natural_key(&p.file_name().unwrap_or_default().to_string_lossy())),
            }
            if !asc { files.reverse(); }
        }
        let sort = &mut self.aside_sort;
        egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            let mut table = TableBuilder::new(ui).max_scroll_height(f32::INFINITY).striped(true).resizable(true).sense(egui::Sense::click())
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center));
            for width in [320.0, 240.0, 70.0, 80.0, 90.0, 110.0, 110.0, 180.0, 360.0] { table = table.column(Column::initial(width).at_least(60.0).clip(true)); }
            table.header(24.0, |mut header| {
                for (i, column) in ["Titre", "Dossier", "Durée", "Qualité", "Taille", "Modifiée le", "Créée le", "Album", "Nom de fichier"].into_iter().enumerate() {
                    let sorted = sort.and_then(|(c, asc)| (c == i).then_some(asc));
                    let cell = header.col(|ui| {
                        theme::header_cell(ui);
                        ui.add(egui::Label::new(theme::bold(ui, t(column))).selectable(false));
                        arrows(ui, sorted);
                    }).1;
                    if cell.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { *sort = Some((i, sorted != Some(true))); }
                }
            })
            .body(|body| {
                body.rows(20.0, files.len(), |mut line| {
                    let p = &files[line.index()];
                    let file = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    let title = title_of(p);
                    line.col(|ui| {
                        let link = egui::Label::new(RichText::new(title).color(LINK_BLUE).underline()).sense(egui::Sense::click());
                        let response = ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if response.clicked() { extras::open(p); }
                        response.context_menu(|ui| actions::file_menu(ui, p));
                    });
                    line.col(|ui| { ui.label(folder_of(p)); });
                    let info = known(cache, p);
                    line.col(|ui| { ui.label(clock(info.props.duration)); });
                    line.col(|ui| { if info.props.height > 0 { ui.label(format!("{}p", info.props.height)); } });
                    line.col(|ui| { if info.size > 0 { ui.label(format!("{:.1} Mo", info.size as f64 / 1048576.0)); } });
                    line.col(|ui| { ui.label(extras::dmy(info.modified)); });
                    line.col(|ui| { ui.label(extras::dmy(info.created)); });
                    line.col(|ui| { ui.label(&info.props.album); });
                    line.col(|ui| { ui.label(file); });
                    line.response().context_menu(|ui| actions::file_menu(ui, p));
                });
            });
        });
    }

    fn table(&mut self, ui: &mut egui::Ui) {
        let filter = self.ui.filter.clone();
        let visible: Vec<usize> = (0..self.rows.len()).filter(|&i| extras::matches(&self.rows[i].m.title, &filter)).collect();
        let sel = self.sel_info();
        let idle = self.busy.is_none();
        let mut clicked = None;
        let mut cmds = Vec::new();
        // (ligne visible, Ctrl, Maj, clic droit, double-clic)
        let mut hit: Option<(usize, bool, bool, bool, bool)> = None;
        let all = !visible.is_empty() && visible.iter().all(|&i| self.rows[i].checked);
        let mut all_new = all;
        let (sort, rows, s) = (self.sort, &mut self.rows, &self.s);
        egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
            // Sinon le texte sélectionnable capte le clic droit.
            ui.style_mut().interaction.selectable_labels = false;
            let mut table = TableBuilder::new(ui).max_scroll_height(f32::INFINITY).striped(true).resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .sense(egui::Sense::click())
                .column(Column::exact(26.0));
            for width in [320.0, 110.0, 70.0, 90.0, 80.0, 100.0, 120.0, 110.0, 200.0, 360.0] {
                table = table.column(Column::initial(width).at_least(50.0).clip(true));
            }
            table.header(26.0, |mut header| {
                // Case de l'en-tête : coche ou décoche toutes les vidéos affichées.
                header.col(|ui| {
                    theme::header_cell(ui);
                    ui.checkbox(&mut all_new, "").on_hover_text(t("Cocher ou décocher toutes les vidéos affichées"));
                });
                for (i, name) in COLUMNS.iter().enumerate() {
                    let sorted = match sort { Some((c, a)) if c as usize == i => Some(a), _ => None };
                    // Tout l'en-tête de la colonne trie.
                    let cell = header.col(|ui| {
                        theme::header_cell(ui);
                        ui.add(egui::Label::new(theme::bold(ui, t(name))).selectable(false));
                        arrows(ui, sorted);
                    }).1;
                    if cell.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t("Cliquer pour trier")).clicked() { clicked = Some(i); }
                }
            })
            .body(|body| {
                body.rows(22.0, visible.len(), |mut line| {
                    let index = line.index();
                    let r: &mut Row = &mut rows[visible[index]];
                    line.set_selected(r.selected);
                    line.col(|ui| { ui.checkbox(&mut r.checked, "").on_hover_text(t("Cochée : sera téléchargée avec « Télécharger la sélection »")); });
                    line.col(|ui| {
                        // Vidéo présente : titre souligné, un clic l'ouvre.
                        if let Some(p) = &r.found {
                            let link = egui::Label::new(RichText::new(&r.m.title).color(LINK_BLUE).underline()).sense(egui::Sense::click());
                            let response = ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t("Ouvrir la vidéo"));
                            if response.clicked() { extras::open(p); }
                            if response.secondary_clicked() { hit = Some((index, false, false, true, false)); }
                            response.context_menu(|ui| crate::commands::row_menu(ui, &sel, idle, &mut cmds));
                        } else {
                            ui.label(&r.m.title);
                        }
                    });
                    line.col(|ui| { ui.label(short(&r.m, &s.langue)); });
                    line.col(|ui| { let d = r.m.duration as u64; ui.label(format!("{}:{:02}", d / 60, d % 60)); });
                    line.col(|ui| { if r.size > 0 { ui.label(format!("{:.1} Mo", r.size as f64 / 1048576.0)); } });
                    line.col(|ui| { let q = quality_of(r, s); if q > 0 { ui.label(format!("{q}p")); } });
                    line.col(|ui| {
                        let p = &r.m.published;
                        if let (Some(y), Some(m), Some(d)) = (p.get(0..4), p.get(5..7), p.get(8..10)) { ui.label(format!("{d}/{m}/{y}")); }
                    });
                    line.col(|ui| {
                        if r.size == 0 { return; }
                        if r.found.is_some() { ui.label(RichText::new(t("Présente")).color(tone(ui, GREEN))).on_hover_text(t("Déjà dans votre dossier")); }
                        else { ui.label(RichText::new(t("À télécharger")).color(tone(ui, DARK_RED))).on_hover_text(t("Pas encore dans votre dossier")); }
                    });
                    line.col(|ui| {
                        let file = if r.subs == "Téléchargés" { r.found.as_deref().and_then(convert::subtitle_of) } else { None };
                        let text = RichText::new(t(r.subs)).color(tone(ui, subs_color(r.subs)));
                        match file {
                            Some(f) => {
                                let link = egui::Label::new(text.color(LINK_BLUE).underline()).sense(egui::Sense::click());
                                if ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t("Ouvrir les sous-titres")).clicked() { convert::edit(s, &f); }
                            }
                            None => { ui.label(text).on_hover_text(match r.subs {
                                "Disponibles" => t("jw.org propose des sous-titres, pas encore téléchargés"),
                                _ => t("Pas de sous-titres sur jw.org pour cette vidéo"),
                            }); }
                        }
                    });
                    line.col(|ui| { ui.label(r.path.join(", ")); });
                    line.col(|ui| { ui.label(file_name(r, s)); });
                    let response = line.response();
                    if response.clicked() || response.secondary_clicked() || response.double_clicked() {
                        let m = response.ctx.input(|i| i.modifiers);
                        hit = Some((index, m.command, m.shift, response.secondary_clicked(), response.double_clicked()));
                    }
                    response.context_menu(|ui| crate::commands::row_menu(ui, &sel, idle, &mut cmds));
                });
            });
        });
        if all_new != all { for &i in &visible { self.rows[i].checked = all_new; } }
        if let Some((index, ctrl, shift, right, double)) = hit {
            let row = visible[index];
            if right {
                // Clic droit hors de la sélection : la ligne est sélectionnée seule.
                if !self.rows[row].selected { for r in &mut self.rows { r.selected = false; } self.rows[row].selected = true; self.anchor = Some(row); }
            } else if ctrl {
                self.rows[row].selected = !self.rows[row].selected;
                self.anchor = Some(row);
            } else if shift {
                let from = self.anchor.and_then(|a| visible.iter().position(|&v| v == a)).unwrap_or(index);
                let (a, b) = (from.min(index), from.max(index));
                for r in &mut self.rows { r.selected = false; }
                for &v in &visible[a..=b] { self.rows[v].selected = true; }
            } else {
                for r in &mut self.rows { r.selected = false; }
                self.rows[row].selected = true;
                self.anchor = Some(row);
                if double { if let Some(p) = &self.rows[row].found { extras::open(p); } }
            }
        }
        self.ui.cmds.extend(cmds);
        if let Some(c) = clicked { self.sort_rows(c); }
    }

    /// Barre sous la liste : actions sur les lignes sélectionnées, puis sur toute la liste. Boutons à droite.
    fn list_bar(&mut self, ui: &mut egui::Ui) {
        use crate::commands::{button, icon, Cmd};
        let sel = self.sel_info();
        let idle = self.busy.is_none();
        let mut out = Vec::new();
        // Fenêtre étroite : les boutons secondaires n'ont plus que leur icône (nom en bulle).
        let wide = ui.available_width() > 1000.0;
        let add = |ui: &mut egui::Ui, c: Cmd, enabled: bool, help: &'static str, out: &mut Vec<Cmd>, full: bool| {
            if full { button(ui, c, &sel, enabled, help, out); } else { icon(ui, c, &sel, help, out); }
        };
        ui.add_space(4.0);
        theme::right_row(ui, |ui| {
            // Le premier ajouté est le plus à droite.
            add(ui, Cmd::DeleteSel, idle, "Mettre à la corbeille ou supprimer les fichiers des vidéos sélectionnées", &mut out, true);
            add(ui, Cmd::DownloadSel, idle, "Télécharger tout de suite les vidéos sélectionnées", &mut out, true);
            add(ui, Cmd::UncheckSel, true, "Décocher les vidéos sélectionnées", &mut out, wide);
            add(ui, Cmd::CheckSel, true, "Cocher les vidéos sélectionnées (Espace coche ou décoche)", &mut out, wide);
            add(ui, Cmd::CopyLinks, true, "Copier les liens jw.org des vidéos sélectionnées", &mut out, wide);
            ui.add_space(8.0);
            // Actions à une seule vidéo : icônes, avec leur nom en bulle.
            for (c, help) in [(Cmd::ShowInFolder, "Afficher le fichier dans l'Explorateur"), (Cmd::OpenLibrary, "Ouvrir dans JW Library"),
                              (Cmd::OpenJw, "Ouvrir la page de la vidéo sur jw.org"), (Cmd::OpenVideo, "Ouvrir la vidéo")] {
                icon(ui, c, &sel, help, &mut out);
            }
        });
        ui.add_space(4.0);
        theme::right_row(ui, |ui| {
            add(ui, Cmd::Reread, true, "Relire le dossier racine (fichiers ajoutés, déplacés ou supprimés hors de l'application)", &mut out, wide);
            add(ui, Cmd::ShowSelection, true, "Afficher dans la liste toutes les vidéos cochées, de toutes les catégories", &mut out, wide);
            add(ui, Cmd::CheckMissing, true, "Cocher seulement les vidéos de la liste qui ne sont pas encore dans votre dossier", &mut out, true);
            add(ui, Cmd::UncheckList, true, "Décocher toutes les vidéos affichées dans la liste", &mut out, true);
            add(ui, Cmd::CheckList, true, "Cocher toutes les vidéos affichées dans la liste", &mut out, true);
        });
        ui.add_space(2.0);
        self.ui.cmds.extend(out);
    }

    /// Barre du bas de l'application : langue et actions principales, boutons à droite.
    fn main_bar(&mut self, ui: &mut egui::Ui, lang_changed: &mut bool) {
        use crate::commands::{button, Cmd};
        let sel = self.sel_info();
        let mut out = Vec::new();
        theme::right_row(ui, |ui| {
            if self.busy.is_some() {
                let r = theme::primary(ui, true, format!("⏹  {}", t("Arrêter")));
                if r.on_hover_text(format!("{}  ({})", t("Interrompre le travail en cours"), crate::keys::text(&crate::keys::STOP))).clicked() { out.push(Cmd::Stop); }
                if !self.progress.1.is_empty() {
                    ui.add(egui::ProgressBar::new(self.progress.0).desired_width(260.0).fill(theme::SKY).text(self.progress.1.clone()));
                }
            } else {
                let r = theme::primary(ui, true, format!("⬇  {}", t("Télécharger la sélection")));
                if r.on_hover_text(format!("{}  ({})", t("Télécharger toutes les vidéos cochées, de toutes les catégories"), crate::keys::text(&crate::keys::DOWNLOAD))).clicked() { out.push(Cmd::Download); }
            }
            let idle = self.busy.is_none();
            button(ui, Cmd::Analyse, &sel, idle, "Reconnaître les vidéos du dossier racine et proposer de les renommer, déplacer ou ranger", &mut out);
            button(ui, Cmd::Verify, &sel, idle, "Vérifier vos fichiers : abîmés, mis à jour ou retirés de jw.org", &mut out);
            button(ui, Cmd::News, &sel, idle, "Vidéos publiées récemment sur jw.org", &mut out);
            ui.add_space(8.0);
            self.language_picker(ui, lang_changed);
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
        self.shortcuts(ctx);
        let mut acts = Vec::new();
        let mut lang_changed = false;

        // En haut : seulement les menus.
        egui::TopBottomPanel::top("menu").frame(theme::bar(ctx)).show(ctx, |ui| {
            egui::menu::bar(ui, |ui| self.menu(ui));
        });
        // Tout en bas : la barre d'état.
        egui::TopBottomPanel::bottom("status").frame(theme::status(ctx)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let mut picks = Vec::new();
                picks_of(&self.roots, &[], &mut picks);
                let (sel, cats) = (self.checked_videos(&picks), picks.len());
                let text = if self.status.is_empty() { tf("Cochées : {0} vidéo(s), {1} catégorie(s)   |   ", &[&sel, &cats]) }
                    else { tf("{0}   |   Cochées : {1} vidéo(s), {2} catégorie(s)   |   ", &[&self.status, &sel, &cats]) };
                ui.label(text);
                // Un clic sur « Dossier racine : » ouvre les Paramètres, sans aspect de lien.
                let label = ui.add(egui::Label::new(t("Dossier racine :")).selectable(false).sense(egui::Sense::click()))
                    .on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t("Changer le dossier racine dans les Paramètres"));
                if label.clicked() && self.busy.is_none() { self.open_settings(0); }
                if ui.link(&self.s.dossier).on_hover_text(t("Ouvrir le dossier racine")).clicked() { extras::open(std::path::Path::new(self.s.dossier.trim())); }
            });
        });
        // Au-dessus : les boutons principaux, à droite.
        egui::TopBottomPanel::bottom("main_bar").frame(theme::bar(ctx)).show(ctx, |ui| self.main_bar(ui, &mut lang_changed));
        egui::SidePanel::left("tree").frame(theme::side(ctx)).default_width(420.0).min_width(280.0).resizable(true).show(ctx, |ui| {
            theme::band(ui, t("Vidéos de jw.org par catégorie"));
            ui.add_space(4.0);
            // En bas du panneau, à droite : Tout cocher, Tout décocher, Tout déplier, Tout replier.
            egui::TopBottomPanel::bottom("tree_buttons").frame(egui::Frame::none()).show_separator_line(true).show_inside(ui, |ui| {
                use crate::commands::{button, Cmd};
                let sel = self.sel_info();
                let mut out = Vec::new();
                ui.add_space(6.0);
                theme::right_row(ui, |ui| {
                    button(ui, Cmd::UncheckAll, &sel, true, "Décocher toutes les vidéos, de toutes les catégories", &mut out);
                    button(ui, Cmd::CheckAll, &sel, true, "Cocher toutes les vidéos de toutes les catégories", &mut out);
                });
                ui.add_space(4.0);
                theme::right_row(ui, |ui| {
                    button(ui, Cmd::CollapseAll, &sel, true, "Refermer toutes les catégories", &mut out);
                    button(ui, Cmd::ExpandAll, &sel, true, "Ouvrir toutes les catégories et sous-catégories", &mut out);
                });
                ui.add_space(2.0);
                if out.iter().any(|c| matches!(c, Cmd::CheckAll | Cmd::UncheckAll)) { acts.push(Act::Checked); }
                self.ui.cmds.extend(out);
            });
            self.aside_section(ui);
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                let cur = self.current.clone();
                for n in self.roots.iter_mut() { draw(ui, n, &mut acts, &cur, &self.colors); }
            });
        });
        // La case de l'arbre qui vient de changer doit valoir avant de relire la liste.
        if acts.iter().any(|a| matches!(a, Act::Checked)) { self.excluded.clear(); }
        self.sync_rows();
        egui::CentralPanel::default().frame(theme::center(ctx)).show(ctx, |ui| {
            if let Some(name) = self.aside_view { self.aside_table(ui, name); return; }
            self.filter_bar(ui);
            ui.add_space(2.0);
            egui::TopBottomPanel::bottom("list_bar").frame(egui::Frame::none()).show_separator_line(true).show_inside(ui, |ui| self.list_bar(ui));
            if self.rows.is_empty() && self.current.is_empty() {
                ui.centered_and_justified(|ui| { ui.label(egui::RichText::new(t("Sélectionnez une sous-catégorie à gauche")).size(16.0).weak()); });
            } else {
                self.table(ui);
            }
        });

        self.keep_rows();
        self.windows(ctx);
        for a in acts {
            match a {
                Act::Open(k) => self.load_children(&k),
                Act::Media(k) => { self.aside_view = None; self.load_media(&k); }
                Act::Checked => {}
            }
        }
        self.run_cmds(ctx);
        if ctx.input(|i| i.viewport().close_requested()) { let _ = self.s.save(); }
        if let Some(c) = &self.busy { if c.load(Ordering::Relaxed) { ctx.request_repaint(); } }
        if lang_changed { self.reset_language(); }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { let _ = self.s.save(); }
}
