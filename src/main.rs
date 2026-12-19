#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod analyse;
mod api;
mod download;
mod md5;
mod names;
mod plan;
mod present;
mod settings;
mod subs;
use api::{Language, Media};
use eframe::egui::{self, Color32, RichText};
use settings::Settings;
use std::{collections::{BTreeMap, HashMap, HashSet}, path::Path, sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc, Mutex}, thread};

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
    Download(download::Event),
    Status(String),
    Analysis(Result<analyse::Report, String>),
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
    index: present::Index,
    rows_key: String,
    chosen: BTreeMap<String, (Media, Vec<String>)>, // cochées une à une, toutes catégories
    excluded: HashSet<String>, // décochées dans une catégorie cochée
    report: Option<analyse::Report>,
    busy: Option<Arc<AtomicBool>>, // téléchargement en cours (drapeau d'arrêt)
    progress: (f32, String),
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

/// Noms des catégories menant à `key`.
fn names_of(nodes: &[Node], key: &str) -> Vec<String> {
    for n in nodes {
        if n.key == key { return vec![n.name.clone()]; }
        if let Some(c) = &n.children {
            let mut p = names_of(c, key);
            if !p.is_empty() { p.insert(0, n.name.clone()); return p; }
        }
    }
    vec![]
}

/// Branches cochées : un nœud déjà lu est parcouru, sinon pris en entier.
fn picks_of(nodes: &[Node], path: &[String], out: &mut Vec<plan::Pick>) {
    for n in nodes {
        let mut p = path.to_vec();
        p.push(n.name.clone());
        match &n.children {
            Some(c) => picks_of(c, &p, out),
            None => if n.checked { out.push(plan::Pick { key: n.key.clone(), path: p, container: n.container }); },
        }
    }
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
            index: HashMap::new(), rows_key: String::new(), chosen: BTreeMap::new(), excluded: HashSet::new(), report: None, busy: None, progress: (0.0, String::new()), tx, rx, ctx,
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
        self.rows = media.into_iter().map(|m| Row { m, checked: false, present: false, size: 0 }).collect();
        self.rows_key = self.current.clone();
        self.refresh();
        self.sort = None;
        self.status = format!("{} vidéo(s).", self.rows.len());
    }

    /// Recalcule « Présente / À télécharger » sans toucher aux cases cochées.
    fn refresh(&mut self) {
        for r in &mut self.rows {
            let f = r.m.pick(&self.s.qualite, self.s.sous_titres);
            r.present = f.map_or(false, |f| present::find(&self.index, &f.url, f.filesize).is_some());
            r.size = f.map_or(0, |f| f.filesize);
        }
    }

    /// Cases de la liste d'après la sélection et l'arbre.
    fn sync_rows(&mut self) {
        let whole = find(&mut self.roots, &self.rows_key).map_or(false, |n| n.checked);
        for r in &mut self.rows {
            r.checked = self.chosen.contains_key(&r.m.key) || (whole && !self.excluded.contains(&r.m.key));
        }
    }

    /// Reporte les cases de la liste dans la sélection.
    fn keep_rows(&mut self) {
        let whole = find(&mut self.roots, &self.rows_key).map_or(false, |n| n.checked);
        let path = plan::two(&names_of(&self.roots, &self.rows_key));
        for r in &self.rows {
            if r.checked {
                self.excluded.remove(&r.m.key);
                if !whole { self.chosen.entry(r.m.key.clone()).or_insert_with(|| (r.m.clone(), path.clone())); }
            } else {
                self.chosen.remove(&r.m.key);
                if whole { self.excluded.insert(r.m.key.clone()); }
            }
        }
    }

    fn start_download(&mut self) {
        let root = Path::new(self.s.dossier.trim()).to_path_buf();
        if let Err(e) = std::fs::create_dir_all(&root) { self.status = format!("Dossier inaccessible : {e}"); return; }
        let mut picks = Vec::new();
        picks_of(&self.roots, &[], &mut picks);
        if picks.is_empty() && self.chosen.is_empty() { self.status = "Aucune vidéo ni catégorie cochée.".into(); return; }
        let o = download::Options {
            root, lang: self.s.langue.clone(), sub_format: self.s.format_sous_titres.clone(),
            limit: if self.s.limite_vitesse { self.s.vitesse_max as u64 * 1048576 } else { 0 },
            parallel: self.s.simultanes as usize,
        };
        let (s, chosen, excluded) = (self.s.clone(), self.chosen.values().cloned().collect::<Vec<_>>(), self.excluded.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        self.busy = Some(cancel.clone());
        self.progress = (0.0, String::new());
        self.status = "Préparation…".into();
        let (tx, c) = (self.tx.clone(), self.ctx.clone());
        thread::spawn(move || {
            let send = |m: Msg| { let _ = tx.send(m); c.request_repaint(); };
            let end = |m: String| send(Msg::Download(download::Event::Finished(m)));
            match plan::collect(&s, picks, chosen, &excluded, &cancel, &|t| send(Msg::Status(t))) {
                Err(e) => end(format!("Téléchargement non lancé : {e}")),
                Ok(videos) => {
                    let jobs = plan::jobs(&s, videos);
                    if jobs.is_empty() { return end("Rien à télécharger : les vidéos cochées sont déjà présentes.".into()); }
                    // Sender n'est partagé entre les fils qu'à travers un Mutex.
                    let shared = Mutex::new(tx.clone());
                    download::run(jobs, o, &cancel, &|e| {
                        if let Ok(t) = shared.lock() { let _ = t.send(Msg::Download(e)); }
                        c.request_repaint();
                    });
                }
            }
        });
    }

    fn start_analysis(&mut self) {
        let s = self.s.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.busy = Some(cancel.clone());
        self.progress = (0.0, String::new());
        self.report = None;
        let (tx, c) = (self.tx.clone(), self.ctx.clone());
        thread::spawn(move || {
            let send = |m: Msg| { let _ = tx.send(m); c.request_repaint(); };
            let r = analyse::analyse(&s, &cancel, &|t| send(Msg::Status(t)));
            send(Msg::Analysis(r));
        });
    }

    fn show_report(&mut self, ctx: &egui::Context) {
        let Some(report) = self.report.as_mut() else { return };
        let (mut apply, mut close) = (false, false);
        let busy = self.busy.is_some();
        egui::Window::new("Analyse du dossier : propositions").default_size([950.0, 500.0]).collapsible(false).show(ctx, |ui| {
            ui.label(&report.summary);
            ui.label("Seules les lignes cochées seront appliquées. Survolez une ligne pour l'explication. Rien n'est supprimé.");
            ui.horizontal(|ui| {
                apply = ui.add_enabled(!busy, egui::Button::new("Appliquer les lignes cochées")).clicked();
                close = ui.button("Fermer").clicked();
            });
            ui.separator();
            egui::ScrollArea::both().show(ui, |ui| {
                egui::Grid::new("report").striped(true).num_columns(4).spacing([14.0, 4.0]).show(ui, |ui| {
                    let root = &report.root;
                    let short = |p: &Path| p.strip_prefix(root).unwrap_or(p).display().to_string();
                    for r in &mut report.rows {
                        ui.add_enabled(r.actionable, egui::Checkbox::new(&mut r.checked, ""));
                        ui.label(r.kind).on_hover_text(&r.why);
                        ui.label(short(&r.src)).on_hover_text(&r.why);
                        ui.label(if r.dest.as_os_str().is_empty() { String::new() } else { format!("→ {}", short(&r.dest)) }).on_hover_text(&r.why);
                        ui.end_row();
                    }
                });
            });
        });
        if apply {
            self.status = analyse::apply(report, &self.s.langue);
            self.index = present::scan(&self.s.dossier);
            self.refresh();
        }
        if apply || close { self.report = None; }
    }

    fn reset_language(&mut self) {
        self.roots.clear(); self.rows.clear(); self.media_cache.clear(); self.current.clear(); self.chosen.clear(); self.excluded.clear();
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
                Msg::Status(t) => self.status = t,
                Msg::Analysis(r) => {
                    self.busy = None;
                    match r {
                        Ok(r) => { self.status = r.summary.clone(); self.report = Some(r); }
                        Err(e) => self.status = format!("Analyse arrêtée : {e}"),
                    }
                }
                Msg::Download(download::Event::Progress(i, n, title, got, total)) => {
                    let part = if total > 0 { got as f32 / total as f32 } else { 0.0 };
                    let mo = |b: u64| b as f64 / 1048576.0;
                    self.progress = (part, format!("{:.0} / {:.0} Mo", mo(got), mo(total)));
                    self.status = format!("[{i}/{n}] {title}");
                }
                Msg::Download(download::Event::Finished(msg)) => {
                    self.busy = None;
                    self.index = present::scan(&self.s.dossier);
                    self.refresh();
                    self.status = msg;
                }
            }
        }
    }
}

enum Act { Open(String), Media(String), Checked }

fn draw(ui: &mut egui::Ui, n: &mut Node, acts: &mut Vec<Act>, selected: &str) {
    if n.container {
        let id = ui.make_persistent_id(&n.key);
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
            .show_header(ui, |ui| {
                let was = n.checked;
                ui.checkbox(&mut n.checked, "");
                if was != n.checked { let v = n.checked; set_checked(n, v); acts.push(Act::Checked); }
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
            if ui.checkbox(&mut n.checked, "").changed() { acts.push(Act::Checked); }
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
            let mut changed = false;
            ui.add_enabled_ui(self.busy.is_none(), |ui| {
                ui.horizontal(|ui| {
                    ui.label("Qualité :");
                    egui::ComboBox::from_id_salt("quality").selected_text(self.s.qualite.clone()).show_ui(ui, |ui| {
                        for q in ["240p", "360p", "480p", "720p"] {
                            changed |= ui.selectable_value(&mut self.s.qualite, q.to_string(), q).changed();
                        }
                    });
                    ui.checkbox(&mut self.s.sous_titres_fichier, "Sous-titres en fichier séparé");
                    for f in ["srt", "vtt"] {
                        ui.radio_value(&mut self.s.format_sous_titres, f.to_string(), format!(".{f}"));
                    }
                    ui.separator();
                    ui.checkbox(&mut self.s.limite_vitesse, "Limiter la vitesse à");
                    ui.add(egui::DragValue::new(&mut self.s.vitesse_max).range(1..=1000).suffix(" Mo/s"));
                    ui.separator();
                    ui.label("En parallèle :");
                    ui.add(egui::DragValue::new(&mut self.s.simultanes).range(1..=3));
                });
            });
            if changed { self.refresh(); }
        });
        egui::TopBottomPanel::bottom("bottom").show(ctx, |ui| {
            ui.horizontal(|ui| {
                match &self.busy {
                    Some(c) => if ui.button("Arrêter").clicked() { c.store(true, Ordering::Relaxed); },
                    None => {
                        if ui.button("Télécharger la sélection").clicked() { self.start_download(); }
                        if ui.button("Analyser le dossier racine").clicked() { self.start_analysis(); }
                    }
                }
                if ui.button("Journal").clicked() {
                    let p = download::log_path(Path::new(self.s.dossier.trim()));
                    if p.exists() { let _ = std::process::Command::new("explorer").arg(p).spawn(); }
                    else { self.status = "Le journal est vide pour l'instant.".into(); }
                }
                if self.busy.is_some() && !self.progress.1.is_empty() {
                    ui.add(egui::ProgressBar::new(self.progress.0).text(self.progress.1.clone()));
                }
            });
            let mut picks = Vec::new();
            picks_of(&self.roots, &[], &mut picks);
            let (sel, cats) = (self.chosen.len(), picks.len());
            ui.label(format!("{}   |   Cochées : {sel} vidéo(s), {cats} catégorie(s)   |   Dossier : {}", self.status, self.s.dossier));
        });
        egui::SidePanel::left("tree").default_width(520.0).min_width(250.0).resizable(true).show(ctx, |ui| {
            egui::ScrollArea::both().show(ui, |ui| {
                let cur = self.current.clone();
                for n in self.roots.iter_mut() { draw(ui, n, &mut acts, &cur); }
            });
        });
        self.sync_rows();
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Tout cocher").clicked() { for r in &mut self.rows { r.checked = true; } }
                if ui.button("Tout décocher").clicked() { for r in &mut self.rows { r.checked = false; } }
                if ui.button("Cocher à télécharger").clicked() { for r in &mut self.rows { r.checked = !r.present && r.size > 0; } }
                if ui.button("Vider la sélection").clicked() {
                    self.chosen.clear(); self.excluded.clear();
                    for n in &mut self.roots { set_checked(n, false); }
                    for r in &mut self.rows { r.checked = false; }
                }
                if ui.button("Relire le dossier").clicked() {
                    self.index = present::scan(&self.s.dossier);
                    self.refresh();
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

        self.keep_rows();
        self.show_report(ctx);
        for a in acts {
            match a { Act::Open(k) => self.load_children(&k), Act::Media(k) => self.load_media(&k), Act::Checked => self.excluded.clear() }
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
