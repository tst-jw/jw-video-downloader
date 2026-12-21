//! La fenêtre principale : menu, arbre des catégories, liste en colonnes.
use crate::i18n::{ic, t, tf};
use crate::{actions, convert, api, extras, picks_of, plan, present, set_checked, theme, treestate::State, App, Node, Row, DARK_RED, GREEN};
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

enum Act { Open(String), Media(String), Checked, CollapseAll }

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

fn draw(ui: &mut egui::Ui, n: &mut Node, acts: &mut Vec<Act>, selected: &str, states: &HashMap<String, State>) {
    let mut name = RichText::new(n.name.as_str());
    if let Some(s) = states.get(&n.key) {
        name = name.color(tone(ui, match s { State::None => DARK_RED, State::Partial => DARK_ORANGE, State::All => GREEN }));
    }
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
            ui.checkbox(&mut n.checked, "");
            if was != n.checked { let v = n.checked; set_checked(n, v); acts.push(Act::Checked); }
            let response = ui.add(egui::Label::new(name).selectable(false).sense(egui::Sense::click()))
                .on_hover_cursor(egui::CursorIcon::PointingHand);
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
            if ui.checkbox(&mut n.checked, "").changed() { acts.push(Act::Checked); }
            let response = ui.selectable_label(selected == n.key, name);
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
    fn show_selection(&mut self) {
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
            ui.spacing_mut().interact_size.y = 36.0;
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
            ui.label(RichText::new(t("Vidéos à part")).size(15.0).strong().color(ui.visuals().hyperlink_color));
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (name, files) in groups {
                    let chosen = self.aside_view == Some(name);
                    if ui.selectable_label(chosen, format!("{} ({})", t(name), files.len())).clicked() {
                        self.aside_view = if chosen { None } else { Some(name) };
                    }
                }
            });
        });
    }

    fn aside_table(&mut self, ui: &mut egui::Ui, name: &'static str) {
        let mut files = self.aside_groups().into_iter().find(|g| g.0 == name).map(|g| g.1).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} ({})", t(name), files.len())).size(16.0).strong());
            if ui.button(ic("⏴", "Retour à la liste des vidéos")).clicked() { self.aside_view = None; }
        });
        ui.separator();
        let root = std::path::PathBuf::from(self.s.dossier.trim());
        let title_of = |p: &std::path::Path| {
            let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            stem.rsplit_once(" (").map_or(stem.clone(), |x| x.0.to_string())
        };
        let folder_of = |p: &std::path::Path| p.parent().and_then(|d| d.strip_prefix(&root).ok()).map_or(String::new(), |d| d.display().to_string());
        let size_of = |p: &std::path::Path| p.metadata().map_or(0, |m| m.len());
        if let Some((column, asc)) = self.aside_sort {
            match column {
                0 => files.sort_by_cached_key(|p| api::natural_key(&title_of(p))),
                1 => files.sort_by_cached_key(|p| api::natural_key(&folder_of(p))),
                2 => files.sort_by_cached_key(|p| size_of(p)),
                _ => files.sort_by_cached_key(|p| api::natural_key(&p.file_name().unwrap_or_default().to_string_lossy())),
            }
            if !asc { files.reverse(); }
        }
        let sort = &mut self.aside_sort;
        egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            let mut table = TableBuilder::new(ui).max_scroll_height(f32::INFINITY).striped(true).resizable(true).sense(egui::Sense::click())
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center));
            for width in [360.0, 320.0, 90.0, 360.0] { table = table.column(Column::initial(width).at_least(60.0).clip(true)); }
            table.header(24.0, |mut header| {
                for (i, column) in ["Titre", "Dossier", "Taille", "Nom de fichier"].into_iter().enumerate() {
                    let sorted = sort.and_then(|(c, asc)| (c == i).then_some(asc));
                    let cell = header.col(|ui| {
                        ui.add(egui::Label::new(RichText::new(t(column)).strong()).selectable(false));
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
                    line.col(|ui| { if let Ok(md) = p.metadata() { ui.label(format!("{:.1} Mo", md.len() as f64 / 1048576.0)); } });
                    line.col(|ui| { ui.label(file); });
                    line.response().context_menu(|ui| actions::file_menu(ui, p));
                });
            });
        });
    }

    fn table(&mut self, ui: &mut egui::Ui) {
        let filter = self.ui.filter.clone();
        let visible: Vec<usize> = (0..self.rows.len()).filter(|&i| extras::matches(&self.rows[i].m.title, &filter)).collect();
        let mut clicked = None;
        let (sort, rows, s) = (self.sort, &mut self.rows, &self.s);
        egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
            // Sinon le texte sélectionnable capte le clic droit.
            ui.style_mut().interaction.selectable_labels = false;
            let mut table = TableBuilder::new(ui).max_scroll_height(f32::INFINITY).striped(true).resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .sense(egui::Sense::click())
                .column(Column::exact(24.0));
            for width in [320.0, 110.0, 70.0, 90.0, 80.0, 100.0, 120.0, 110.0, 200.0, 360.0] {
                table = table.column(Column::initial(width).at_least(50.0).clip(true));
            }
            table.header(24.0, |mut header| {
                header.col(|_| {});
                for (i, name) in COLUMNS.iter().enumerate() {
                    let sorted = match sort { Some((c, a)) if c as usize == i => Some(a), _ => None };
                    // Tout l'en-tête de la colonne trie.
                    let cell = header.col(|ui| {
                        ui.add(egui::Label::new(RichText::new(t(*name)).strong()).selectable(false));
                        arrows(ui, sorted);
                    }).1;
                    if cell.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { clicked = Some(i); }
                }
            })
            .body(|body| {
                body.rows(20.0, visible.len(), |mut line| {
                    let r: &mut Row = &mut rows[visible[line.index()]];
                    line.col(|ui| { ui.checkbox(&mut r.checked, ""); });
                    line.col(|ui| {
                        // Vidéo présente : titre souligné, un clic l'ouvre.
                        let response = match &r.found {
                            Some(p) => {
                                let link = egui::Label::new(RichText::new(&r.m.title).color(LINK_BLUE).underline()).sense(egui::Sense::click());
                                let response = ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand);
                                if response.clicked() { extras::open(p); }
                                response
                            }
                            None => ui.add(egui::Label::new(&r.m.title).sense(egui::Sense::click())),
                        };
                        response.context_menu(|ui| actions::video_menu(ui, &s.langue, &r.m, r.found.as_deref()));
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
                        if r.found.is_some() { ui.label(RichText::new(t("Présente")).color(tone(ui, GREEN))); }
                        else { ui.label(RichText::new(t("À télécharger")).color(tone(ui, DARK_RED))); }
                    });
                    line.col(|ui| {
                        let file = if r.subs == "Téléchargés" { r.found.as_deref().and_then(convert::subtitle_of) } else { None };
                        let text = RichText::new(t(r.subs)).color(tone(ui, subs_color(r.subs)));
                        match file {
                            Some(f) => {
                                let link = egui::Label::new(text.color(LINK_BLUE).underline()).sense(egui::Sense::click());
                                if ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t("Ouvrir les sous-titres")).clicked() { convert::edit(s, &f); }
                            }
                            None => { ui.label(text); }
                        }
                    });
                    line.col(|ui| { ui.label(r.path.join(", ")); });
                    line.col(|ui| { ui.label(file_name(r, s)); });
                    line.response().context_menu(|ui| actions::video_menu(ui, &s.langue, &r.m, r.found.as_deref()));
                });
            });
        });
        if let Some(c) = clicked { self.sort_rows(c); }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        let focused = ctx.input(|i| i.focused);
        if focused && !self.focused { self.reread(); }
        self.focused = focused;
        let mut acts = Vec::new();
        let mut lang_changed = false;

        egui::TopBottomPanel::top("menu").frame(theme::bar(ctx)).show(ctx, |ui| {
            egui::menu::bar(ui, |ui| self.menu(ui));
        });
        egui::TopBottomPanel::top("tools").frame(theme::bar(ctx)).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                theme::logo(ui);
                ui.add_space(6.0);
                self.language_picker(ui, &mut lang_changed);
                self.action_buttons(ui);
            });
        });
        egui::TopBottomPanel::bottom("bottom").frame(theme::bar(ctx)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if self.busy.is_some() && !self.progress.1.is_empty() {
                    ui.add(egui::ProgressBar::new(self.progress.0).desired_width(300.0).fill(theme::SKY).text(self.progress.1.clone()));
                }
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
        egui::SidePanel::left("tree").frame(theme::side(ctx)).default_width(420.0).min_width(250.0).resizable(true).show(ctx, |ui| {
            ui.label(RichText::new(t("Vidéos de jw.org par catégorie")).size(15.0).strong().color(ui.visuals().hyperlink_color));
            ui.horizontal(|ui| {
                let mut all = None;
                if ui.button(ic("☑", "Tout cocher")).clicked() { all = Some(true); }
                if ui.button(ic("☐", "Tout décocher")).clicked() { all = Some(false); }
                if let Some(v) = all {
                    // Toutes les vidéos de toutes les catégories (même celles pas encore ouvertes).
                    if v {
                        for n in &mut self.roots { set_checked(n, true); }
                        self.excluded.clear();
                        // Une liste libre (recherche, liens…) : ses vidéos sont cochées une à une.
                        if self.rows_key.is_empty() { for r in &self.rows { self.chosen.insert(r.m.key.clone(), (r.m.clone(), r.path.clone())); } }
                        self.status.clear();
                    } else { self.clear_selection(); self.status.clear(); }
                    acts.push(Act::Checked);
                }
            });
            ui.separator();
            // Tout en bas du panneau : « Tout déplier » puis « Tout replier » (le plus à droite).
            egui::TopBottomPanel::bottom("tree_buttons").frame(egui::Frame::none()).show_separator_line(false).show_inside(ui, |ui| {
                ui.add_space(4.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(ic("▴", "Tout replier")).on_hover_text(t("Referme toutes les catégories")).clicked() { acts.push(Act::CollapseAll); }
                    if ui.button(ic("▾", "Tout déplier")).on_hover_text(t("Ouvre toutes les catégories et sous-catégories")).clicked() { set_expand(&mut self.roots, true); }
                });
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
            ui.horizontal_wrapped(|ui| {
                let f = self.ui.filter.clone();
                if ui.button(ic("☑", "Cocher la liste")).on_hover_text(t("Coche toutes les vidéos affichées dans la liste")).clicked() { for r in self.rows.iter_mut().filter(|r| extras::matches(&r.m.title, &f)) { r.checked = true; } }
                if ui.button(ic("☐", "Décocher la liste")).on_hover_text(t("Décoche toutes les vidéos affichées dans la liste")).clicked() { for r in self.rows.iter_mut().filter(|r| extras::matches(&r.m.title, &f)) { r.checked = false; } }
                if ui.button(ic("⬇", "Cocher les non téléchargées")).on_hover_text(t("Coche seulement les vidéos de la liste qui ne sont pas encore dans votre dossier")).clicked() { for r in self.rows.iter_mut().filter(|r| extras::matches(&r.m.title, &f)) { r.checked = r.found.is_none() && r.size > 0; } }
                if ui.button(ic("👁", "Voir la sélection")).on_hover_text(t("Affiche dans la liste toutes les vidéos cochées, de toutes les catégories")).clicked() { self.show_selection(); }
                if ui.button(ic("🗑", "Supprimer les fichiers cochés…")).clicked() { ui.ctx().data_mut(|d| d.insert_temp(actions::many_id(), true)); }
                if ui.button(ic("🔄", "Relire le dossier")).clicked() {
                    self.index = present::scan(&self.s.dossier);
                    self.refresh();
                }
            });
            ui.separator();
            self.filter_bar(ui);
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
                Act::CollapseAll => { set_expand(&mut self.roots, false); collapse_all(ctx, &self.roots); }
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) { let _ = self.s.save(); }
        if let Some(c) = &self.busy { if c.load(Ordering::Relaxed) { ctx.request_repaint(); } }
        if lang_changed { self.reset_language(); }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { let _ = self.s.save(); }
}
