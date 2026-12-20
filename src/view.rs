//! La fenêtre principale : menu, arbre des catégories, liste en colonnes.
use crate::{api, extras, picks_of, present, set_checked, theme, treestate::State, App, Node, Row, DARK_RED, GREEN};
use eframe::egui::{self, Color32, RichText};
use egui_extras::{Column, TableBuilder};
use std::{collections::HashMap, sync::atomic::Ordering};

const DARK_ORANGE: Color32 = Color32::from_rgb(200, 100, 0);
const COLUMNS: [&str; 7] = ["Titre", "Catégorie", "Durée", "Publiée le", "Taille", "État", "Sous-titres"];

enum Act { Open(String), Media(String), Checked }

fn draw(ui: &mut egui::Ui, n: &mut Node, acts: &mut Vec<Act>, selected: &str, states: &HashMap<String, State>) {
    let mut name = RichText::new(n.name.as_str());
    if let Some(s) = states.get(&n.key) {
        name = name.color(match s { State::None => DARK_RED, State::Partial => DARK_ORANGE, State::All => GREEN });
    }
    if n.container {
        let id = ui.make_persistent_id(&n.key);
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
        // Double-clic : déplier tout ce qui est dessous (lu au fur et à mesure).
        if n.expand {
            state.set_open(true);
            if let Some(c) = n.children.as_mut() {
                for x in c { x.expand = x.container; }
                n.expand = false;
            }
        }
        let was_open = state.is_open();
        let mut double = false;
        state.show_header(ui, |ui| {
            let was = n.checked;
            ui.checkbox(&mut n.checked, "");
            if was != n.checked { let v = n.checked; set_checked(n, v); acts.push(Act::Checked); }
            double = ui.add(egui::Label::new(name).selectable(false).sense(egui::Sense::click())).double_clicked();
        })
        .body(|ui| {
            if n.children.is_none() && !n.loading { acts.push(Act::Open(n.key.clone())); }
            match n.children.as_mut() {
                None => { ui.label("(chargement…)"); }
                Some(c) => for x in c { draw(ui, x, acts, selected, states); },
            }
        });
        if double {
            if was_open {
                let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
                state.set_open(false);
                state.store(ui.ctx());
            } else {
                n.expand = true;
            }
        }
    } else {
        n.expand = false;
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            if ui.checkbox(&mut n.checked, "").changed() { acts.push(Act::Checked); }
            if ui.selectable_label(selected == n.key, name).clicked() { acts.push(Act::Media(n.key.clone())); }
        });
    }
}

fn subs_color(s: &str) -> Color32 {
    match s { "Téléchargés" => GREEN, "Disponibles" => DARK_RED, _ => Color32::GRAY }
}

impl App {
    fn sort_rows(&mut self, column: usize) {
        let asc = match self.sort { Some((c, a)) if c as usize == column => !a, _ => true };
        self.sort = Some((column as u8, asc));
        match column {
            0 => self.rows.sort_by_cached_key(|r| api::natural_key(&r.m.title)),
            1 => self.rows.sort_by_cached_key(|r| api::natural_key(&r.path.join(", "))),
            2 => self.rows.sort_by(|x, y| x.m.duration.total_cmp(&y.m.duration)),
            3 => self.rows.sort_by(|x, y| x.m.published.cmp(&y.m.published)),
            4 => self.rows.sort_by_key(|r| r.size),
            5 => self.rows.sort_by_key(|r| (r.size == 0, r.found.is_none())),
            _ => self.rows.sort_by_key(|r| r.subs),
        }
        if !asc { self.rows.reverse(); }
    }

    fn table(&mut self, ui: &mut egui::Ui) {
        let filter = self.ui.filter.clone();
        let visible: Vec<usize> = (0..self.rows.len()).filter(|&i| extras::matches(&self.rows[i].m.title, &filter)).collect();
        let mut clicked = None;
        let (sort, rows) = (self.sort, &mut self.rows);
        egui::ScrollArea::horizontal().show(ui, |ui| {
            let mut table = TableBuilder::new(ui).striped(true).resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::exact(24.0));
            for width in [320.0, 200.0, 70.0, 90.0, 80.0, 110.0, 100.0] {
                table = table.column(Column::initial(width).at_least(50.0).clip(true));
            }
            table.header(24.0, |mut header| {
                header.col(|_| {});
                for (i, name) in COLUMNS.iter().enumerate() {
                    let arrow = match sort { Some((c, a)) if c as usize == i => if a { " ▲" } else { " ▼" }, _ => "" };
                    header.col(|ui| { if ui.button(RichText::new(format!("{name}{arrow}")).strong()).clicked() { clicked = Some(i); } });
                }
            })
            .body(|body| {
                body.rows(20.0, visible.len(), |mut line| {
                    let r: &mut Row = &mut rows[visible[line.index()]];
                    line.col(|ui| { ui.checkbox(&mut r.checked, ""); });
                    line.col(|ui| match &r.found {
                        // Vidéo présente : un clic sur le titre l'ouvre.
                        Some(p) => { if ui.link(&r.m.title).clicked() { extras::open(p); } }
                        None => { ui.label(&r.m.title); }
                    });
                    line.col(|ui| { ui.label(r.path.join(", ")); });
                    line.col(|ui| { let d = r.m.duration as u64; ui.label(format!("{}:{:02}", d / 60, d % 60)); });
                    line.col(|ui| {
                        let p = &r.m.published;
                        if let (Some(y), Some(m), Some(d)) = (p.get(0..4), p.get(5..7), p.get(8..10)) { ui.label(format!("{d}/{m}/{y}")); }
                    });
                    line.col(|ui| { if r.size > 0 { ui.label(format!("{:.1} Mo", r.size as f64 / 1048576.0)); } });
                    line.col(|ui| {
                        if r.size == 0 { return; }
                        if r.found.is_some() { ui.label(RichText::new("Présente").color(GREEN)); }
                        else { ui.label(RichText::new("À télécharger").color(DARK_RED)); }
                    });
                    line.col(|ui| { ui.label(RichText::new(r.subs).color(subs_color(r.subs))); });
                });
            });
        });
        if let Some(c) = clicked { self.sort_rows(c); }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        let mut acts = Vec::new();
        let mut lang_changed = false;

        egui::TopBottomPanel::top("menu").frame(theme::bar()).show(ctx, |ui| {
            egui::menu::bar(ui, |ui| self.menu(ui));
        });
        egui::TopBottomPanel::top("tools").frame(theme::bar()).show(ctx, |ui| {
            ui.horizontal(|ui| {
                theme::logo(ui);
                ui.add_space(6.0);
                self.action_buttons(ui);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let cur = self.langs.iter().find(|l| l.code == self.s.langue).map(|l| l.label()).unwrap_or(self.s.langue.clone());
                    egui::ComboBox::from_id_salt("lang").selected_text(cur).width(190.0).show_ui(ui, |ui| {
                        for l in &self.langs {
                            if ui.selectable_label(l.code == self.s.langue, l.label()).clicked() && l.code != self.s.langue {
                                self.s.langue = l.code.clone(); lang_changed = true;
                            }
                        }
                    });
                    ui.label("Langue :");
                });
            });
        });
        egui::TopBottomPanel::bottom("bottom").frame(theme::bar()).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if self.busy.is_some() && !self.progress.1.is_empty() {
                    ui.add(egui::ProgressBar::new(self.progress.0).desired_width(300.0).fill(theme::SKY).text(self.progress.1.clone()));
                }
                let mut picks = Vec::new();
                picks_of(&self.roots, &[], &mut picks);
                let (sel, cats) = (self.chosen.len(), picks.len());
                ui.label(format!("{}   |   Cochées : {sel} vidéo(s), {cats} catégorie(s)   |   Dossier : {}", self.status, self.s.dossier));
            });
        });
        egui::SidePanel::left("tree").frame(theme::side()).default_width(420.0).min_width(250.0).resizable(true).show(ctx, |ui| {
            ui.label(RichText::new("Vidéos de jw.org par catégorie").size(15.0).strong().color(theme::NAVY));
            ui.horizontal(|ui| {
                let mut all = None;
                if ui.button("Tout cocher").clicked() { all = Some(true); }
                if ui.button("Tout décocher").clicked() { all = Some(false); }
                if let Some(v) = all {
                    for n in &mut self.roots { set_checked(n, v); }
                    acts.push(Act::Checked);
                }
            });
            ui.separator();
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                let cur = self.current.clone();
                for n in self.roots.iter_mut() { draw(ui, n, &mut acts, &cur, &self.colors); }
            });
        });
        // La case de l'arbre qui vient de changer doit valoir avant de relire la liste.
        if acts.iter().any(|a| matches!(a, Act::Checked)) { self.excluded.clear(); }
        self.sync_rows();
        egui::CentralPanel::default().frame(theme::center()).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let f = self.ui.filter.clone();
                if ui.button("Cocher les vidéos").clicked() { for r in self.rows.iter_mut().filter(|r| extras::matches(&r.m.title, &f)) { r.checked = true; } }
                if ui.button("Décocher les vidéos").clicked() { for r in self.rows.iter_mut().filter(|r| extras::matches(&r.m.title, &f)) { r.checked = false; } }
                if ui.button("Cocher à télécharger").clicked() { for r in self.rows.iter_mut().filter(|r| extras::matches(&r.m.title, &f)) { r.checked = r.found.is_none() && r.size > 0; } }
                if ui.button("Vider la sélection").clicked() { self.clear_selection(); }
                if ui.button("Relire le dossier").clicked() {
                    self.index = present::scan(&self.s.dossier);
                    self.refresh();
                }
            });
            ui.separator();
            self.filter_bar(ui);
            self.table(ui);
        });

        self.keep_rows();
        self.windows(ctx);
        for a in acts {
            match a {
                Act::Open(k) => self.load_children(&k),
                Act::Media(k) => self.load_media(&k),
                Act::Checked => {}
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) { let _ = self.s.save(); }
        if let Some(c) = &self.busy { if c.load(Ordering::Relaxed) { ctx.request_repaint(); } }
        if lang_changed { self.reset_language(); }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { let _ = self.s.save(); }
}
