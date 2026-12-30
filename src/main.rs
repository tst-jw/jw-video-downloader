#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod actions;
mod after;
mod audio;
mod analyse;
mod api;
mod cache;
mod catalog;
mod commands;
mod update;
mod convert;
mod download;
mod export;
mod i18n;
mod icons;
mod extras;
mod guide;
mod journals;
mod keys;
mod m4a;
mod md5;
mod modele;
mod meta;
mod names;
mod panel;
mod plan;
mod present;
mod publications;
mod root;
mod settings;
mod settings_window;
mod shortcut;
mod sound;
mod subs;
mod subgen;
mod theme;
mod treestate;
#[cfg(not(windows))]
mod unix;
mod verify;
mod view;
mod whisper;
mod win;
mod windows;
use crate::i18n::{t, tf};
use api::{Language, Media};
use eframe::egui;
use settings::Settings;
use std::{collections::{BTreeMap, HashMap, HashSet}, path::PathBuf, sync::{atomic::AtomicBool, mpsc, Arc}, thread};

pub const APP_NAME: &str = "JW Video Downloader";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const QUALITIES: [&str; 6] = ["Meilleure dispo", "1080p", "720p", "480p", "360p", "240p"];

struct Node {
    key: String,
    name: String,
    container: bool,
    checked: bool,
    children: Option<Vec<Node>>, // None = pas encore lu
    loading: bool,
    expand: bool, // déplier tout (double-clic)
}

enum Msg {
    Languages(Result<Vec<Language>, String>),
    Children(String, Result<Vec<api::SubCat>, String>),
    Media(String, Result<Vec<Media>, String>),
    Download(download::Event),
    Status(String),
    Tree(String, treestate::TreeData),
    /// Langue, et branches de publications lues en arrière-plan : (clé, enregistrements).
    Branch(String, Vec<(String, Vec<Media>)>),
    Planned(Vec<download::Job>),
    Failed(String),
    /// Fichier exporté : le bilan.
    Exported(String),
    Found(extras::Videos, String, bool),
    News(extras::Videos, Option<analyse::Report>, usize),
    Analysis(Result<analyse::Report, String>),
    /// Sous-titres manquants des vidéos présentes.
    Subs(after::Subs),
    /// (résultat, demandé par l'utilisateur)
    Update(Result<Option<update::Release>, String>, bool),
    Updated(Result<(), String>),
    /// Sous-titres automatiques (Whisper).
    Subgen(subgen::Event),
}

/// `checked` : case cochée (à télécharger) ; `selected` : ligne courante, surlignée (les actions portent sur elle).
/// `found` : le fichier présent (la vidéo, sinon son son) ; `sound` : le fichier son à part d'une vidéo.
struct Row { m: Media, path: Vec<String>, checked: bool, selected: bool, found: Option<PathBuf>, sound: Option<PathBuf>, sub: Option<PathBuf>, subs: &'static str, size: u64 }

impl Row {
    /// La vidéo (ou l'audio de jw.org) elle-même, pas un son seul.
    fn file(&self) -> Option<&std::path::Path> { self.found.as_deref().filter(|p| self.m.is_audio() || !sound::is_sound(p)) }
    /// Ce que le réglage demande est déjà sur le disque.
    fn complete(&self, s: &Settings) -> bool { plan::complete(s, self.m.is_audio(), self.file().is_some(), self.sound.is_some()) }
}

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
    ui: extras::Panels,
    tree: treestate::TreeData,
    aside: Vec<(&'static str, Vec<PathBuf>)>, // dossiers « _ »
    flagged: Vec<(&'static str, PathBuf)>, // signalées par la dernière analyse
    aside_view: Option<&'static str>, // liste « à part » affichée
    aside_sort: Option<(usize, bool)>,
    /// Propriétés lues dans les vidéos de « Vidéos à part » (lues une seule fois).
    props: HashMap<PathBuf, view::FileInfo>,
    focused: bool,
    /// Dernier fichier annoncé dans le journal pendant un téléchargement.
    last_download: String,
    /// Dernière ligne cliquée (Maj+clic coche jusqu'à elle).
    anchor: Option<usize>,
    colors: HashMap<String, (treestate::State, usize, usize)>,
    /// Taille de chaque vidéo du catalogue, et si elle est déjà présente.
    sizes: HashMap<String, (u64, bool)>,
    /// Vidéos cochées, octets à télécharger, branches cochées (recalculés à chaque image).
    checked: (usize, u64, usize),
    busy: Option<Arc<AtomicBool>>, // téléchargement en cours (drapeau d'arrêt)
    progress: (f32, String),
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    ctx: egui::Context,
}

/// « Analyse 5/300… » -> (avancement, 5, 300).
fn fraction(text: &str) -> Option<(f32, u64, u64)> {
    text.split_whitespace().find_map(|w| {
        let (a, b) = w.trim_end_matches(['…', '.']).split_once('/')?;
        let (a, b): (u64, u64) = (a.parse().ok()?, b.parse().ok()?);
        (b > 0).then_some((a as f32 / b as f32, a, b))
    })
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
        // Les niveaux « Vidéo », « Audio » et « Musique » ne font pas partie du chemin.
        let level = api::is_level(&n.key);
        if n.key == key { return if level { vec![] } else { vec![n.name.clone()] }; }
        if let Some(c) = &n.children {
            let mut p = names_of(c, key);
            if !p.is_empty() { if !level { p.insert(0, n.name.clone()); } return p; }
        }
    }
    vec![]
}

/// Branches cochées : un nœud déjà lu est parcouru, sinon pris en entier.
fn picks_of(nodes: &[Node], path: &[String], out: &mut Vec<plan::Pick>) {
    for n in nodes {
        let mut p = path.to_vec();
        if !api::is_level(&n.key) { p.push(n.name.clone()); }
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
        let s = Settings::load();
        i18n::set(&s.langue_interface);
        let mut a = App {
            s, langs: vec![], roots: vec![], rows: vec![], current: String::new(),
            status: t("Lecture de jw.org…").into(), sort: None, media_cache: HashMap::new(),
            index: Default::default(), rows_key: String::new(), chosen: BTreeMap::new(), excluded: HashSet::new(), report: None, ui: extras::Panels::default(), tree: Default::default(), aside: Vec::new(), flagged: Vec::new(), aside_view: None, aside_sort: None, props: HashMap::new(), focused: true, last_download: String::new(), anchor: None, colors: HashMap::new(), sizes: HashMap::new(), checked: (0, 0, 0), busy: None, progress: (0.0, String::new()), tx, rx, ctx,
        };
        a.index = present::scan(&a.s.dossier);
        a.aside = actions::aside(&a.s);
        let (tx, c) = (a.tx.clone(), a.ctx.clone());
        thread::spawn(move || { let _ = tx.send(Msg::Languages(api::languages())); c.request_repaint(); });
        a.plant();
        a.load_tree();
        update::clean();
        if update::renamed() {
            a.ui.notice(icons::Icon::Restart, t("Mise à jour"), t("Nouveau nom du programme"), tf("Le programme s'appelle maintenant « {0} » et gardera ce nom. Si vous aviez un raccourci vers l'ancien fichier, recréez-le.", &[&update::FIXED_NAME]));
        }
        actions::restored(&a.s.dossier);
        a.ui.root = root::Ask::at_start(&a.s);
        if a.ui.root.is_none() { a.startup(); }
        a
    }

    /// Ce qui attend que le dossier racine soit choisi.
    pub(crate) fn startup(&mut self) {
        // Une seule fois après une mise à jour ; le reste du démarrage attend que la fenêtre soit fermée.
        if self.s.version_vue != VERSION {
            let notes = update::whats_new(&self.s.version_vue);
            self.s.version_vue = VERSION.into();
            let _ = self.s.save();
            if !notes.is_empty() { self.ui.whats_new = notes; return; }
        }
        // Des vidéos rangées avant la 4.21.0 : proposer une fois de les déplacer.
        if self.propose_move() { return; }
        if self.s.maj { self.check_update(false); }
        match self.s.scan_demarrage.as_str() { "toujours" => self.start_news(true), "demander" => self.ui.ask_news = true, _ => {} }
    }

    /// Les deux branches de l'arbre, « Vidéo » et « Audio ».
    fn plant(&mut self) {
        self.roots = [api::VIDEO_ROOT, api::AUDIO_ROOT].map(|key| Node {
            key: key.into(), name: String::new(), container: true, checked: false, children: None, loading: false, expand: false,
        }).into();
        self.load_children(api::VIDEO_ROOT);
        self.load_children(api::AUDIO_ROOT);
    }

    fn load_children(&mut self, key: &str) {
        let (tx, c, lang, ad, k) = (self.tx.clone(), self.ctx.clone(), self.s.langue.clone(), self.s.audiodescription, key.to_string());
        if let Some(n) = find(&mut self.roots, key) { if n.loading { return; } n.loading = true; }
        thread::spawn(move || { let r = api::subcategories(&lang, &k, ad); let _ = tx.send(Msg::Children(k, r)); c.request_repaint(); });
    }

    /// La page des livres de jw.org donne parfois un titre dans une autre langue : celui de la publication
    /// (le même que son dossier) le remplace dès qu'elle est lue.
    fn name_book(&mut self, key: &str, list: &[Media]) {
        let Some(name) = publications::book_title(key, list) else { return };
        if let Some(n) = find(&mut self.roots, key) { n.name = name; }
    }

    /// Publications : lit en arrière-plan les branches d'un groupe qui vient d'être déplié.
    fn read_branch(&mut self, group: &str, leaves: Vec<String>) {
        self.tree.groups.insert(group.into(), leaves.clone());
        let (tx, c, lang) = (self.tx.clone(), self.ctx.clone(), self.s.langue.clone());
        thread::spawn(move || publications::read_branch(&lang, &leaves, |lists| { let _ = tx.send(Msg::Branch(lang.clone(), lists)); c.request_repaint(); }));
    }

    /// Lit en arrière-plan ce qu'il faut pour colorer l'arbre.
    fn load_tree(&mut self) {
        let (tx, c, s) = (self.tx.clone(), self.ctx.clone(), self.s.clone());
        thread::spawn(move || { let t = treestate::load(&s); let _ = tx.send(Msg::Tree(s.langue, t)); c.request_repaint(); });
    }

    fn load_media(&mut self, key: &str) {
        self.current = key.to_string();
        if let Some(m) = self.media_cache.get(key).cloned() { self.show(m); return; }
        self.status = t("Chargement de la liste…").into();
        let (tx, c, lang, k) = (self.tx.clone(), self.ctx.clone(), self.s.langue.clone(), key.to_string());
        thread::spawn(move || { let r = api::category_media(&lang, &k); let _ = tx.send(Msg::Media(k, r)); c.request_repaint(); });
    }

    fn show(&mut self, media: Vec<Media>) {
        let path = self.path_of_current();
        self.set_rows(media.into_iter().map(|m| (m, path.clone())).collect());
        self.rows_key = self.current.clone();
        let audio = !self.rows.is_empty() && self.rows.iter().all(|r| r.m.is_audio());
        self.status = tf(if audio { "{0} audio(s) affiché(s)" } else { "{0} vidéo(s) affichée(s)" }, &[&self.rows.len()]);
        if self.rows.is_empty() && publications::is_publication(&self.current) { self.status = t("Pas d'enregistrement audio pour cette publication.").into(); }
    }

    fn set_rows(&mut self, list: extras::Videos) {
        self.rows = list.into_iter().map(|(m, path)| { let path = if m.place.is_empty() { path } else { m.place.clone() }; (m, path) })
            .map(|(m, path)| Row { m, path, checked: false, selected: false, found: None, sound: None, sub: None, subs: "", size: 0 }).collect();
        self.refresh();
        self.sort = None;
        self.anchor = None;
    }

    /// Recalcule « Présente / À télécharger » sans toucher aux cases cochées.
    /// Relit le disque : des fichiers ont pu être déplacés ou supprimés hors de l'application.
    pub(crate) fn reread(&mut self) {
        let back = actions::restored(&self.s.dossier);
        if back > 0 { self.status = tf("{0} fichier(s) restauré(s), rangé(s) dans « _Restaurés après suppression ».", &[&back]); }
        self.index = present::scan(&self.s.dossier);
        self.refresh();
    }

    fn refresh(&mut self) {
        self.aside = actions::aside(&self.s);
        self.flagged.retain(|x| x.1.exists());
        self.sizes = self.tree.sizes(&self.s, &self.index);
        self.colors = self.tree.states(&self.sizes);
        for r in &mut self.rows {
            let f = r.m.pick(&self.s.qualite, self.s.sous_titres);
            let (file, sound) = f.map_or((None, None), |f| present::locate(&self.index, &r.m, f));
            r.found = file.or_else(|| sound.clone());
            r.sound = sound;
            let available = r.m.files.iter().any(|f| f.subtitles.as_ref().map_or(false, |s| !s.url.is_empty()));
            // Sans vidéo, des sous-titres téléchargés seuls comptent aussi.
            r.sub = r.found.as_deref().and_then(convert::subtitle_of).or_else(|| {
                let f = f.filter(|_| r.found.is_none() && !r.m.is_audio())?;
                let name = names::target_name(&r.m, f, &self.s.regles);
                self.index.subtitle(&f.url, std::path::Path::new(&name)).map(PathBuf::from)
            });
            r.subs = if let Some(f) = &r.sub { if whisper::is_generated(f) { "Générés" } else { "Téléchargés" } }
                else if available { "Disponibles" } else { "Aucun" };
            r.size = f.map_or(0, |f| f.filesize);
        }
    }

    /// Cases de la liste d'après la sélection et l'arbre.
    /// Double-clic sur une sous-catégorie : coche toutes ses vidéos, ou les décoche si elles le sont déjà toutes.
    pub(crate) fn toggle_whole(&mut self, key: &str) {
        let mut keys = self.tree.keys(key).cloned().unwrap_or_default();
        if self.rows_key == key { keys.extend(self.rows.iter().map(|r| r.m.key.clone())); }
        let Some(n) = find(&mut self.roots, key) else { return };
        let all = n.checked && !keys.iter().any(|k| self.excluded.contains(k));
        n.checked = !all;
        // Les vidéos cochées une à une dans la sous-catégorie sont décochées aussi.
        if all { for k in &keys { self.chosen.remove(k); } }
    }

    pub(crate) fn sync_rows(&mut self) {
        let whole = self.whole_checked();
        for r in &mut self.rows {
            r.checked = self.chosen.contains_key(&r.m.key) || (whole && !self.excluded.contains(&r.m.key));
        }
    }

    /// Reporte les cases de la liste dans la sélection.
    fn keep_rows(&mut self) {
        let whole = self.whole_checked();
        for r in &self.rows {
            if r.checked {
                self.excluded.remove(&r.m.key);
                if !whole { self.chosen.entry(r.m.key.clone()).or_insert_with(|| (r.m.clone(), r.path.clone())); }
            } else {
                self.chosen.remove(&r.m.key);
                if whole { self.excluded.insert(r.m.key.clone()); }
            }
        }
    }

    fn reset_language(&mut self) {
        if let Some(n) = self.s.noms_langues.get(&self.s.langue) { self.s.nom_langue = n.clone(); }
        self.flagged.clear();
        self.rows.clear(); self.media_cache.clear(); self.current.clear(); self.chosen.clear(); self.excluded.clear();
        self.plant();
        self.tree = Default::default();
        self.colors.clear();
        self.sizes.clear();
        self.load_tree();
    }

    /// Retient les vidéos retirées, mises à jour ou abîmées pour le panneau de gauche.
    fn flag(&mut self, r: &analyse::Report) {
        self.flagged = r.rows.iter().filter(|p| (p.kind == "Non reconnue" && !p.actionable && sound::is_sound(&p.src)) || ["Retirée de jw.org", "Mise à jour", "Abîmée", "Incomplète"].contains(&p.kind))
            .map(|p| (p.kind, p.src.clone())).collect();
    }

    fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Update(r, asked) => match r {
                    Ok(Some(release)) => self.ui.update = Some(release),
                    // Demandée par l'utilisateur : une fenêtre de résultat s'ouvre toujours.
                    Ok(None) => if asked { self.ui.notice(icons::Icon::Check, t("Mise à jour"), t("Tout est à jour"), tf("Vous avez la dernière version ({0}).", &[&VERSION])); },
                    Err(e) => if asked { self.ui.notice(icons::Icon::Info, t("Mise à jour"), t("Recherche impossible"), tf("Recherche de mise à jour impossible : {0}", &[&e])); },
                },
                Msg::Updated(r) => match r {
                    Ok(()) => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    Err(e) => {
                        // Des étapes à suivre : dans une fenêtre, la barre d'état les couperait.
                        #[cfg(target_os = "macos")]
                        if e == t(update::BLOCKED) { self.ui.notice(icons::Icon::Restart, t("Mise à jour"), t("Autorisation nécessaire"), e.clone()); }
                        self.status = tf("Mise à jour impossible : {0}", &[&e]);
                    }
                },
                Msg::Languages(r) => match r {
                    Ok(l) => {
                        self.s.noms_langues = l.iter().map(|x| (x.code.clone(), if x.vernacular.is_empty() { x.name.clone() } else { x.vernacular.clone() })).collect();
                        if let Some(n) = self.s.noms_langues.get(&self.s.langue) { self.s.nom_langue = n.clone(); }
                        self.langs = l;
                    }
                    Err(e) => self.status = tf("Liste des langues indisponible : {0}", &[&e]),
                },
                Msg::Children(key, r) => {
                    let list = match r { Ok(l) => l, Err(e) => { self.status = tf("Impossible de joindre jw.org : {0}", &[&e]); vec![] } };
                    let leaves: Vec<String> = list.iter().filter(|s| publications::is_publication(&s.key) && s.kind != "container")
                        .map(|s| s.key.clone()).collect();
                    // « Bible », « Livres » ou les numéros d'une année (pas toute une revue, trop longue à lire d'avance).
                    if !leaves.is_empty() { self.read_branch(&key, leaves); }
                    let parent_checked = find(&mut self.roots, &key).map_or(false, |n| n.checked);
                    let nodes: Vec<Node> = list.into_iter().map(|s| Node {
                        key: s.key, name: s.name, container: s.kind == "container",
                        checked: parent_checked, children: None, loading: false, expand: false,
                    }).collect();
                    if key == api::VIDEO_ROOT && self.status == t("Lecture de jw.org…") { self.status.clear(); }
                    if let Some(n) = find(&mut self.roots, &key) {
                        // Branche principale illisible : elle sera relue à la prochaine ouverture.
                        n.children = (!nodes.is_empty() || !api::is_level(&key)).then_some(nodes);
                        n.loading = false;
                    }
                }
                Msg::Media(key, r) => match r {
                    Ok(m) => {
                        self.media_cache.insert(key.clone(), m.clone());
                        // Une publication n'est lue qu'à l'ouverture : sa couleur vient alors.
                        let publication = publications::is_publication(&key);
                        if publication { self.tree.add(&key, &m); self.name_book(&key, &m); self.tree.complete_groups(); }
                        if key == self.current { self.show(m); } else if publication { self.refresh(); }
                    }
                    Err(e) => self.status = tf("Erreur de chargement : {0}", &[&e]),
                },
                Msg::Status(t) => {
                    // « Analyse 5/300… » : la barre avance, et le journal garde une seule ligne d'avancement.
                    if self.ui.logging {
                        if let Some(f) = fraction(&t) { self.progress = (f.0, format!("{} / {}", f.1, f.2)); self.note_progress(t.clone()); }
                        else { self.note(t.clone()); }
                    }
                    self.status = t;
                }
                Msg::Branch(lang, lists) => if lang == self.s.langue {
                    for (key, m) in lists {
                        self.tree.add(&key, &m);
                        self.name_book(&key, &m);
                        self.media_cache.insert(key, m);
                    }
                    self.tree.complete_groups();
                    self.refresh();
                },
                Msg::Tree(lang, mut t) => if lang == self.s.langue {
                    t.groups = std::mem::take(&mut self.tree.groups);
                    for (key, m) in &self.media_cache { if publications::is_publication(key) { t.add(key, m); } }
                    t.complete_groups();
                    self.tree = t;
                    self.refresh();
                },
                Msg::Planned(jobs) => { self.busy = None; self.planned(jobs); }
                Msg::Failed(m) => { self.busy = None; self.end_activity(&m, false); self.status = m; }
                Msg::Exported(m) => { self.busy = None; self.end_activity(&m, true); self.status = m; }
                Msg::Found(list, m, check) => { self.busy = None; self.end_activity(&m, true); self.show_list(list, m, check); }
                Msg::News(list, updated, since) => { self.busy = None; self.news(list, updated, since); }
                Msg::Subs(r) => { self.busy = None; self.found_subs(r); }
                Msg::Analysis(r) => {
                    self.busy = None;
                    let show = std::mem::take(&mut self.ui.show_report);
                    match r {
                        Ok(r) => {
                            self.ui.seen = Some(r.seen);
                            self.end_activity(&r.summary, true);
                            self.status = r.summary.replace('\n', "  ");
                            self.flag(&r);
                            // Pas de fenêtre à fermer : le bilan est dans « Activité », d'où l'on ouvre les propositions s'il y en a.
                            if !r.rows.is_empty() { self.note(tf("{0} proposition(s) : bouton « Voir les propositions ».", &[&r.rows.len()])); }
                            let show = show && !r.rows.is_empty();
                            self.report = Some(r);
                            self.ui.report_open = show;
                            self.ui.activity = !show;
                        }
                        Err(e) => { let m = tf("Analyse arrêtée : {0}", &[&e]); self.end_activity(&m, false); self.status = m; }
                    }
                }
                Msg::Download(download::Event::Progress(i, n, title, got, total)) => {
                    let mo = |b: u64| b as f64 / 1048576.0;
                    // Sous-titres seuls : leur taille n'est pas connue, on compte les fichiers.
                    self.progress = if total > 0 { (got as f32 / total as f32, format!("{:.0} / {:.0} Mo", mo(got), mo(total))) } else { (i as f32 / n.max(1) as f32, format!("{i} / {n}")) };
                    let line = format!("[{i}/{n}] {title}");
                    if self.last_download != line { self.last_download = line.clone(); self.note_as(if self.ui.log_kind == "Sous-titres" { "Sous-titres" } else { "Téléchargement" }, line.clone(), tf("Téléchargement {0}", &[&line])); }
                    self.status = line;
                }
                Msg::Subgen(e) => self.on_subgen(e),
                Msg::Download(download::Event::Finished(msg, done, errors)) => {
                    self.busy = None;
                    self.index = present::scan(&self.s.dossier);
                    self.refresh();
                    self.ui.downloaded = Some((done, errors));
                    self.end_activity(&msg, errors == 0);
                    self.status = msg;
                }
            }
        }
    }
}

fn main() -> eframe::Result {
    update::settle_name();
    let viewport = egui::ViewportBuilder::default();
    // Relie la fenêtre à son icône dans la barre des applications (nom du fichier .desktop).
    #[cfg(target_os = "linux")]
    let viewport = viewport.with_app_id("jw-video-downloader");
    let opts = eframe::NativeOptions {
        viewport: viewport
            .with_inner_size([1250.0, 750.0])
            .with_title(format!("{APP_NAME} {VERSION}"))
            .with_icon(egui::IconData { rgba: include_bytes!("../assets/icon.rgba").to_vec(), width: 256, height: 256 }),
        ..Default::default()
    };
    eframe::run_native(APP_NAME, opts, Box::new(|cc| { theme::fonts(&cc.egui_ctx); theme::apply(&cc.egui_ctx, &Settings::load().theme); Ok(Box::new(App::new(cc.egui_ctx.clone()))) }))
}
