#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod api;
mod present;
mod settings;
use api::{Language, Media};
use eframe::egui::{self, Color32, RichText};
use settings::Settings;
use std::{collections::HashMap, sync::mpsc, thread};

pub const APP_NAME: &str = "JW Video Downloader";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const GREEN: Color32 = Color32::from_rgb(0, 130, 0);
const DARK_RED: Color32 = Color32::from_rgb(139, 0, 0);

struct Node {
    key: String,
    name: String,
    container: bool,
    checked: bool,
    children: Option<Vec<Node>>, // None = pas encore lu
    loading: bool,
}

enum Msg {
    Languages(Result<Vec<Language>, String>),
    Children(String, Result<Vec<api::SubCat>, String>),
    Media(String, Result<Vec<Media>, String>),
}

struct Row { m: Media, checked: bool, present: bool, size: u64 }

struct App {
    s: Settings,
    langs: Vec<Language>,
    roots: Vec<Node>,
    rows: Vec<Row>,
    current: String,
    status: String,
    sort: Option<(u8, bool)>,
    media_cache: HashMap<String, Vec<Media>>,
    index: HashMap<String, Vec<u64>>,
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    ctx: egui::Context,
}

fn find<'a>(nodes: &'a mut [Node], key: &str) -> Option<&'a mut Node> {
    for n in nodes {
        if n.key == key { return Some(n); }
        if let Some(c) = n.children.as_mut() { if let Some(f) = find(c, key) { return Some(f); } }
    }
    None
}

fn set_checked(n: &mut Node, v: bool) {
    n.checked = v;
    if let Some(c) = n.children.as_mut() { for x in c { set_checked(x, v); } }
}

impl App {
    fn new(ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let mut a = App {
            s: Settings::load(), langs: vec![], roots: vec![], rows: vec![], current: String::new(),
            status: "Lecture de jw.org…".into(), sort: None, media_cache: HashMap::new(),
            index: HashMap::new(), tx, rx, ctx,
        };
        a.index = present::scan(&a.s.dossier);
        let (tx, c) = (a.tx.clone(), a.ctx.clone());
        thread::spawn(move || { let _ = tx.send(Msg::Languages(api::languages())); c.request_repaint(); });
        a.load_children("VideoOnDemand");
        a
    }

    fn load_children(&mut self, key: &str) {
        let (tx, c, lang, ad, k) = (self.tx.clone(), self.ctx.clone(), self.s.langue.clone(), self.s.audiodescription, key.to_string());
        if key != "VideoOnDemand" {
            if let Some(n) = find(&mut self.roots, key) { if n.loading { return; } n.loading = true; }
        }
        thread::spawn(move || { let r = api::subcategories(&lang, &k, ad); let _ = tx.send(Msg::Children(k, r)); c.request_repaint(); });
    }

    fn load_media(&mut self, key: &str) {
        self.current = key.to_string();
        if let Some(m) = self.media_cache.get(key).cloned() { self.show(m); return; }
        self.status = "Chargement des vidéos…".into();
        let (tx, c, lang, k) = (self.tx.clone(), self.ctx.clone(), self.s.langue.clone(), key.to_string());
        thread::spawn(move || { let r = api::category_media(&lang, &k); let _ = tx.send(Msg::Media(k, r)); c.request_repaint(); });
    }

    fn show(&mut self, media: Vec<Media>) {
        let q = self.s.qualite.clone();
        self.rows = media.into_iter().map(|m| {
            let (present, size) = match m.pick(&q) {
                Some(f) => (present::is_present(&self.index, &f.url, f.filesize), f.filesize),
                None => (false, 0),
            };
            Row { m, checked: false, present, size }
        }).collect();
        self.sort = None;
        self.status = format!("{} vidéo(s).", self.rows.len());
    }

    fn reset_language(&mut self) {
        self.roots.clear(); self.rows.clear(); self.media_cache.clear(); self.current.clear();
        self.load_children("VideoOnDemand");
    }

    fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Languages(r) => match r {
                    Ok(l) => self.langs = l,
                    Err(e) => self.status = format!("Liste des langues indisponible : {e}"),
                },
                Msg::Children(key, r) => {
                    let list = match r { Ok(l) => l, Err(e) => { self.status = format!("Impossible de joindre jw.org : {e}"); vec![] } };
                    let parent_checked = find(&mut self.roots, &key).map_or(false, |n| n.checked);
                    let nodes: Vec<Node> = list.into_iter().map(|s| Node {
                        key: s.key, name: s.name, container: s.kind == "container",
                        checked: parent_checked, children: None, loading: false,
                    }).collect();
                    if key == "VideoOnDemand" { self.roots = nodes; if self.status.starts_with("Lecture") { self.status.clear(); } }
                    else if let Some(n) = find(&mut self.roots, &key) { n.children = Some(nodes); n.loading = false; }
                }
                Msg::Media(key, r) => match r {
                    Ok(m) => {
                        self.media_cache.insert(key.clone(), m.clone());
                        if key == self.current { self.show(m); }
                    }
                    Err(e) => self.status = format!("Erreur de chargement : {e}"),
                },
            }
        }
    }
}

enum Act { Open(String), Media(String) }

fn draw(ui: &mut egui::Ui, n: &mut Node, acts: &mut Vec<Act>, selected: &str) {
    if n.container {
        let id = ui.make_persistent_id(&n.key);
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
            .show_header(ui, |ui| {
                let was = n.checked;
                ui.checkbox(&mut n.checked, "");
                if was != n.checked { let v = n.checked; set_checked(n, v); }
                ui.label(&n.name);
            })
            .body(|ui| {
                if n.children.is_none() && !n.loading { acts.push(Act::Open(n.key.clone())); }
                match n.children.as_mut() {
                    None => { ui.label("(chargement…)"); }
                    Some(c) => for x in c { draw(ui, x, acts, selected); },
                }
            });
    } else {
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            ui.checkbox(&mut n.checked, "");
            if ui.selectable_label(selected == n.key, &n.name).clicked() { acts.push(Act::Media(n.key.clone())); }
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        let mut acts = Vec::new();
        let mut lang_changed = false;

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(format!("{APP_NAME} {VERSION}"));
                ui.label("Langue :");
                let cur = self.langs.iter().find(|l| l.code == self.s.langue).map(|l| l.label()).unwrap_or(self.s.langue.clone());
                egui::ComboBox::from_id_salt("lang").selected_text(cur).width(260.0).show_ui(ui, |ui| {
                    for l in &self.langs {
                        if ui.selectable_label(l.code == self.s.langue, l.label()).clicked() && l.code != self.s.langue {
                            self.s.langue = l.code.clone(); lang_changed = true;
                        }
                    }
                });
            });
        });
        egui::TopBottomPanel::bottom("bottom").show(ctx, |ui| {
            let sel = self.rows.iter().filter(|r| r.checked).count();
            ui.label(format!("{}   |   Cochées : {sel}   |   Dossier : {}", self.status, self.s.dossier));
        });
        egui::SidePanel::left("tree").default_width(520.0).min_width(250.0).resizable(true).show(ctx, |ui| {
            egui::ScrollArea::both().show(ui, |ui| {
                let cur = self.current.clone();
                for n in self.roots.iter_mut() { draw(ui, n, &mut acts, &cur); }
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Tout cocher").clicked() { for r in &mut self.rows { r.checked = true; } }
                if ui.button("Tout décocher").clicked() { for r in &mut self.rows { r.checked = false; } }
                if ui.button("Cocher à télécharger").clicked() { for r in &mut self.rows { r.checked = !r.present && r.size > 0; } }
                if ui.button("Relire le dossier").clicked() {
                    self.index = present::scan(&self.s.dossier);
                    let m: Vec<Media> = self.rows.iter().map(|r| r.m.clone()).collect();
                    self.show(m);
                }
            });
            ui.separator();
            let mut clicked: Option<u8> = None;
            ui.horizontal(|ui| {
                ui.add_space(30.0);
                for (i, name) in ["Titre", "Durée", "Statut"].iter().enumerate() {
                    let arrow = match self.sort { Some((c, a)) if c as usize == i => if a { " ▲" } else { " ▼" }, _ => "" };
                    if ui.button(format!("{name}{arrow}")).clicked() { clicked = Some(i as u8); }
                }
            });
            if let Some(c) = clicked {
                let asc = match self.sort { Some((o, a)) if o == c => !a, _ => true };
                self.sort = Some((c, asc));
                match c {
                    0 => self.rows.sort_by_key(|r| api::natural_key(&r.m.title)),
                    1 => self.rows.sort_by(|x, y| x.m.duration.total_cmp(&y.m.duration)),
                    _ => self.rows.sort_by_key(|r| (r.size == 0, !r.present)),
                }
                if !asc { self.rows.reverse(); }
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                egui::Grid::new("rows").striped(true).num_columns(4).spacing([16.0, 4.0]).show(ui, |ui| {
                    for r in &mut self.rows {
                        ui.checkbox(&mut r.checked, "");
                        ui.label(&r.m.title);
                        ui.label(format!("{}:{:02}", r.m.duration as u64 / 60, r.m.duration as u64 % 60));
                        if r.size == 0 { ui.label(""); }
                        else if r.present { ui.label(RichText::new("Présente").color(GREEN)); }
                        else { ui.label(RichText::new("À télécharger").color(DARK_RED)); }
                        ui.end_row();
                    }
                });
            });
        });

        for a in acts {
            match a { Act::Open(k) => self.load_children(&k), Act::Media(k) => self.load_media(&k) }
        }
        if lang_changed { self.reset_language(); }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { let _ = self.s.save(); }
}

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 750.0])
            .with_title(format!("{APP_NAME} {VERSION}")),
        ..Default::default()
    };
    eframe::run_native(APP_NAME, opts, Box::new(|cc| Ok(Box::new(App::new(cc.egui_ctx.clone())))))
}
