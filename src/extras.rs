//! Étapes 5 à 7 : vérification, nouveautés, recherche, liens, exports, paramètres, historique.
use crate::{analyse, api::{self, Media}, catalog::{self, Catalog}, download, export::{self, Filter, Source}, find, names, names_of, picks_of, plan, present, set_checked, theme,
            settings::Settings, verify, App, Msg};
use eframe::egui;
use std::{collections::HashSet, path::{Path, PathBuf}, sync::{atomic::AtomicBool, mpsc, Arc, Mutex}, thread};

pub type Videos = Vec<(Media, Vec<String>)>;

/// État des fenêtres secondaires.
#[derive(Default)]
pub struct Panels {
    pub filter: String,
    confirm: Option<(Vec<download::Job>, String)>,
    pub ask_news: bool,
    news: Option<(Videos, String)>,
    settings: bool,
    page: u8, // 0 : téléchargement, 1 : renommage
    manual: bool,
    submenu: u32,
    about: bool,
    backup: Option<Settings>,
    sample: String,
    notice: Option<(&'static str, String)>,
    links: Option<String>,
    history: bool,
    export: Option<(Source, Filter, bool, bool)>,
    title: Option<(usize, String, String)>,
}

const LAYOUTS: [(&str, &str); 5] = [
    ("racine", "Tout dans le dossier racine"),
    ("virgule", "Un dossier « Catégorie, Sous-catégorie »"),
    ("imbrique", "Un dossier Catégorie, contenant un dossier Sous-catégorie"),
    ("categorie", "Un dossier par catégorie seulement"),
    ("modele", "Modèle personnalisé"),
];

/// Minuscules sans accents, pour chercher.
pub fn plain(t: &str) -> String {
    t.to_lowercase().chars().map(|c| match c {
        'à' | 'â' | 'ä' | 'á' | 'ã' => 'a', 'é' | 'è' | 'ê' | 'ë' => 'e', 'î' | 'ï' | 'í' | 'ì' => 'i',
        'ô' | 'ö' | 'ó' | 'õ' | 'ò' => 'o', 'ù' | 'û' | 'ü' | 'ú' => 'u', 'ç' => 'c', 'ñ' => 'n', '’' => '\'', _ => c,
    }).collect()
}

pub fn matches(title: &str, words: &str) -> bool {
    let t = plain(title);
    plain(words).split_whitespace().all(|w| t.contains(w))
}

/// « %C3%A8 » -> « è ».
fn percent_decode(t: &str) -> String {
    let b = t.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
        match (b[i], b.get(i + 1).and_then(|&c| hex(c)), b.get(i + 2).and_then(|&c| hex(c))) {
            (b'%', Some(h), Some(l)) => { out.push(h * 16 + l); i += 3; }
            (c, ..) => { out.push(c); i += 1; }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// (clés de vidéos, clés de catégories) trouvées dans un texte collé.
/// Clé vidéo d'une page de jw.org (adresse d'article ou « finder?docid= »).
fn page_video(lang: &str, url: &str) -> Option<Media> {
    let page = ureq::get(url).set("User-Agent", "Mozilla/5.0").timeout(std::time::Duration::from_secs(30)).call().ok()?.into_string().ok()?;
    let after = |mark: &str, ok: fn(char) -> bool| -> Option<String> {
        let v: String = page.split_once(mark)?.1.chars().take_while(|c| ok(*c)).collect();
        (!v.is_empty()).then_some(v)
    };
    let body = page.split_once("<body").and_then(|x| x.1.split_once('>')).map_or("", |x| x.0);
    let class = |p: &str| body.split(['"', ' ']).find_map(|w| w.strip_prefix(p)).map(String::from);
    let track = after("track=", |c| c.is_ascii_digit()).unwrap_or_else(|| "1".into());
    let mut keys = Vec::new();
    if let Some(d) = class("docId-") { keys.push(format!("docid-{d}_{track}_VIDEO")); keys.push(format!("docid-{d}_1_VIDEO")); }
    if let Some(p) = class("pub-") { keys.push(format!("pub-{p}_{track}_VIDEO")); }
    keys.iter().find_map(|k| api::media_item(lang, k).ok().flatten())
}

/// Liens de pages jw.org qui ne contiennent aucune clé.
fn page_links(text: &str) -> Vec<String> {
    text.split_whitespace().filter(|l| l.starts_with("http") && l.contains("jw.org/") && parse_links(l) == (Vec::new(), Vec::new()))
        .map(String::from).collect()
}

fn parse_links(text: &str) -> (Vec<String>, Vec<String>) {
    let (mut videos, mut cats) = (Vec::new(), Vec::new());
    let text = percent_decode(text).replace("&amp;", "&");
    for link in text.split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
        let mut after_categories = false;
        let before = videos.len() + cats.len();
        for part in link.split(['/', '?', '&', '#', '=']).filter(|p| !p.is_empty()) {
            if (part.starts_with("pub-") || part.starts_with("docid-")) && part.ends_with("_VIDEO") {
                // « pub-x_F_1_VIDEO » -> « pub-x_1_VIDEO »
                let mut p: Vec<&str> = part.split('_').collect();
                let n = p.len();
                if n >= 4 && !p[n - 3].is_empty() && p[n - 3].len() <= 4 && p[n - 3].chars().all(|c| c.is_ascii_uppercase()) { p.remove(n - 3); }
                let key = p.join("_");
                if !videos.contains(&key) { videos.push(key); }
            } else if after_categories && !cats.iter().any(|c| c == part) {
                cats.push(part.to_string());
            }
            after_categories = part == "categories" || part == "category";
        }
        if videos.len() + cats.len() == before {
            let value = |name: &str| link.split(['?', '&', '#']).find_map(|p| p.strip_prefix(name)).filter(|v| !v.is_empty());
            let track = value("track=").unwrap_or("1");
            let key = value("docid=").map(|d| format!("docid-{d}_{track}_VIDEO"))
                .or_else(|| value("pub=").map(|p| format!("pub-{p}_{track}_VIDEO")));
            if let Some(k) = key { if !videos.contains(&k) { videos.push(k); } }
        }
    }
    (videos, cats)
}

#[cfg(windows)]
fn free_space(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" { fn GetDiskFreeSpaceExW(path: *const u16, free: *mut u64, total: *mut u64, all: *mut u64) -> i32; }
    let path: Vec<u16> = dir.ancestors().find(|p| p.is_dir())?.as_os_str().encode_wide().chain(Some(0)).collect();
    let (mut free, mut total, mut all) = (0, 0, 0);
    (unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, &mut total, &mut all) } != 0).then_some(free)
}
#[cfg(not(windows))]
fn free_space(_: &Path) -> Option<u64> { None }

const SAMPLE: &str = "Jésus : « Que ton Royaume vienne ! » Pourquoi prier ? Ce que dit la Bible";

fn section(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    ui.group(|ui| { ui.set_width(ui.available_width()); ui.strong(title); body(ui); });
    ui.add_space(6.0);
}

fn hint(ui: &mut egui::Ui, text: &str) { ui.label(egui::RichText::new(text).weak()); }

fn browse(dir: &mut String, title: &str) {
    let mut d = rfd::FileDialog::new().set_title(title);
    if Path::new(dir.as_str()).is_dir() { d = d.set_directory(dir.as_str()); }
    if let Some(p) = d.pick_folder() { *dir = p.display().to_string(); }
}

fn gb(b: u64) -> String { format!("{:.2} Go", b as f64 / (1u64 << 30) as f64) }

pub fn open(p: &Path) { let _ = std::process::Command::new("explorer").arg(p).spawn(); }

impl App {
    /// Lance un travail en arrière-plan (un seul à la fois, « Arrêter » l'interrompt).
    pub(crate) fn task(&mut self, work: impl FnOnce(Settings, Arc<AtomicBool>, &dyn Fn(Msg)) + Send + 'static) {
        let s = self.s.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.busy = Some(cancel.clone());
        self.progress = (0.0, String::new());
        let (tx, c): (mpsc::Sender<Msg>, _) = (self.tx.clone(), self.ctx.clone());
        thread::spawn(move || work(s, cancel, &|m| { let _ = tx.send(m); c.request_repaint(); }));
    }

    pub(crate) fn start_download(&mut self) {
        let mut picks = Vec::new();
        picks_of(&self.roots, &[], &mut picks);
        if picks.is_empty() && self.chosen.is_empty() { self.status = "Aucune vidéo ni catégorie cochée.".into(); return; }
        let (chosen, excluded) = (self.chosen.values().cloned().collect::<Vec<_>>(), self.excluded.clone());
        self.status = "Préparation…".into();
        self.task(move |s, cancel, send| {
            match plan::collect(&s, picks, chosen, &excluded, &cancel, &|t| send(Msg::Status(t))) {
                Ok(videos) => send(Msg::Planned(plan::jobs(&s, videos))),
                Err(e) => send(Msg::Failed(format!("Téléchargement non lancé : {e}"))),
            }
        });
    }

    /// Demande confirmation, avec la taille et la place libre.
    pub(crate) fn planned(&mut self, jobs: Vec<download::Job>) {
        if jobs.is_empty() { self.status = "Rien à télécharger : les vidéos cochées sont déjà présentes.".into(); return; }
        let size: u64 = jobs.iter().filter(|j| !j.subs_only).map(|j| j.size).sum();
        let mut text = format!("{} fichier(s) à télécharger, {} au total.", jobs.len(), gb(size));
        if let Some(free) = free_space(Path::new(self.s.dossier.trim())) {
            text.push_str(&format!("\nEspace libre sur le disque : {}.", gb(free)));
            if size > free { text.push_str("\nATTENTION : espace disque insuffisant."); }
        }
        self.status = "En attente de confirmation.".into();
        self.ui.confirm = Some((jobs, text));
    }

    fn run_jobs(&mut self, jobs: Vec<download::Job>) {
        let root = PathBuf::from(self.s.dossier.trim());
        if let Err(e) = std::fs::create_dir_all(&root) { self.status = format!("Dossier inaccessible : {e}"); return; }
        let o = download::Options {
            root, lang: self.s.langue.clone(), sub_format: self.s.format_sous_titres.clone(),
            limit: if self.s.limite_vitesse { (self.s.vitesse_max.max(0.1) * 1048576.0) as u64 } else { 0 },
            parallel: self.s.simultanes as usize,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.busy = Some(cancel.clone());
        self.progress = (0.0, String::new());
        let (tx, c) = (Mutex::new(self.tx.clone()), self.ctx.clone());
        thread::spawn(move || download::run(jobs, o, &cancel, &|e| {
            if let Ok(t) = tx.lock() { let _ = t.send(Msg::Download(e)); }
            c.request_repaint();
        }));
    }

    pub(crate) fn start_analysis(&mut self) {
        self.report = None;
        self.task(|s, cancel, send| send(Msg::Analysis(analyse::analyse(&s, &cancel, &|t| send(Msg::Status(t))))));
    }

    fn start_verify(&mut self) {
        self.report = None;
        self.task(|s, cancel, send| {
            let status = |t| send(Msg::Status(t));
            send(Msg::Analysis(Catalog::load(&s, true, &cancel, &status).and_then(|c| verify::check(&s, &c, true, &cancel, &status))));
        });
    }

    pub(crate) fn start_news(&mut self) {
        self.report = None;
        self.task(|s, cancel, send| {
            let status = |t| send(Msg::Status(t));
            api::clear_cache();
            match Catalog::load(&s, s.audiodescription, &cancel, &status) {
                Ok(c) => {
                    let new = catalog::new_keys(&s.langue, &c);
                    let mut list = c.ordered(|m| new.contains(&m.key));
                    list.sort_by(|a, b| b.0.published.cmp(&a.0.published));
                    let updated = verify::check(&s, &c, false, &cancel, &status).ok().filter(|r| !r.rows.is_empty());
                    send(Msg::News(list, updated));
                }
                Err(e) => send(Msg::Failed(format!("Recherche des nouveautés impossible : {e}"))),
            }
        });
    }

    pub(crate) fn news(&mut self, list: Videos, updated: Option<analyse::Report>) {
        let list = if self.s.nouveautes { list } else { Vec::new() };
        let changed = updated.as_ref().map_or(0, |r| r.rows.len());
        self.status = format!("{} nouvelle(s) vidéo(s), {changed} mise(s) à jour.", list.len());
        let mut text = if list.is_empty() {
            "Aucune nouvelle vidéo sur jw.org depuis votre dernière visite.".to_string()
        } else {
            format!("{} nouvelle(s) vidéo(s) sur jw.org depuis votre dernière visite :\n", list.len())
        };
        for (m, _) in list.iter().take(12) { text.push_str(&format!("\n• {}", m.title)); }
        if list.len() > 12 { text.push_str(&format!("\n… et {} autre(s)", list.len() - 12)); }
        text.push_str(&format!("\n\nVidéos de votre dossier mises à jour sur jw.org : {changed}."));
        if let Some(r) = &updated { self.flag(r); }
        self.ui.news = Some((list, text));
        self.report = updated;
    }

    fn start_search(&mut self) {
        let words = self.ui.filter.trim().to_string();
        if words.is_empty() { self.status = "Tapez un ou plusieurs mots dans « Filtrer ».".into(); return; }
        self.ui.filter.clear();
        self.task(move |s, cancel, send| {
            match Catalog::load(&s, s.audiodescription, &cancel, &|t| send(Msg::Status(t))) {
                Ok(c) => {
                    let list = c.ordered(|m| matches(&m.title, &words));
                    let msg = format!("Recherche « {words} » dans tout jw.org : {} vidéo(s).", list.len());
                    send(Msg::Found(list, msg, false));
                }
                Err(e) => send(Msg::Failed(format!("Recherche impossible : {e}"))),
            }
        });
    }

    fn open_links(&mut self, text: &str) {
        if let Some(lang) = text.split("wtlocale=").nth(1).map(|x| x.chars().take_while(char::is_ascii_alphabetic).collect::<String>().to_uppercase()) {
            if !lang.is_empty() && lang != self.s.langue { self.s.langue = lang; self.reset_language(); }
        }
        let (videos, cats) = parse_links(text);
        let pages = page_links(&text.replace("&amp;", "&"));
        if videos.is_empty() && cats.is_empty() && pages.is_empty() {
            self.status = "Aucun lien reconnu.".into();
            self.ui.notice = Some(("Liens jw.org", format!("Aucun lien reconnu dans :\n{}", text.trim())));
            return;
        }
        self.task(move |s, cancel, send| {
            let (mut list, mut bad): (Videos, usize) = (Vec::new(), 0);
            for key in videos {
                match api::media_item(&s.langue, &key) {
                    Ok(Some(m)) => { let path = api::category_path(&s.langue, &m.primary).unwrap_or_default(); list.push((m, path)); }
                    Ok(None) => {
                        // « docid » d'article : la clé de la vidéo se lit sur la page.
                        let id = key.strip_prefix("docid-").and_then(|x| x.split('_').next());
                        match id.and_then(|d| page_video(&s.langue, &format!("https://www.jw.org/finder?wtlocale={}&docid={d}&srcid=share", s.langue))) {
                            Some(m) => { let path = api::category_path(&s.langue, &m.primary).unwrap_or_default(); list.push((m, path)); }
                            None => bad += 1,
                        }
                    }
                    Err(e) => { bad += 1; send(Msg::Status(e)); }
                }
            }
            for url in pages {
                send(Msg::Status("Lecture de la page jw.org…".into()));
                match page_video(&s.langue, &url) {
                    Some(m) => { let path = api::category_path(&s.langue, &m.primary).unwrap_or_default(); list.push((m, path)); }
                    None => bad += 1,
                }
            }
            for key in cats {
                let base = api::category_path(&s.langue, &key).unwrap_or_default();
                let mut leaves = Vec::new();
                if plan::leaves(&s.langue, &key, &base, s.audiodescription, &cancel, &mut leaves).is_err() { bad += 1; continue; }
                if leaves.is_empty() { leaves.push((key, base)); }
                for (leaf, path) in leaves {
                    match api::category_media(&s.langue, &leaf) {
                        Ok(m) => list.extend(m.into_iter().map(|m| (m, path.clone()))),
                        Err(_) => bad += 1,
                    }
                }
            }
            let mut msg = format!("{} vidéo(s) trouvée(s) depuis le(s) lien(s).", list.len());
            if bad > 0 { msg.push_str(&format!(" {bad} lien(s) introuvable(s) dans cette langue.")); }
            if list.is_empty() { send(Msg::Failed(format!("Liens : aucune vidéo trouvée dans la langue {}. {bad} lien(s) introuvable(s).", s.langue))); return; }
            send(Msg::Found(list, msg, true));
        });
    }

    fn start_export(&mut self, source: Source, filter: Filter, retired: bool, unknown: bool) {
        let shown: Videos = self.rows.iter().filter(|r| matches(&r.m.title, &self.ui.filter)).map(|r| (r.m.clone(), r.path.clone())).collect();
        let mut picks = Vec::new();
        picks_of(&self.roots, &[], &mut picks);
        let (chosen, excluded) = (self.chosen.values().cloned().collect::<Vec<_>>(), self.excluded.clone());
        self.task(move |s, cancel, send| {
            let status = |t| send(Msg::Status(t));
            let result = (|| -> Result<(PathBuf, usize), String> {
                let entries = match source {
                    Source::Shown => export::from_media(&s, &shown, filter),
                    Source::Checked => {
                        let videos = plan::collect(&s, picks, chosen, &excluded, &cancel, &status)?;
                        let c = Catalog::load(&s, true, &cancel, &status)?;
                        export::from_media(&s, &export::in_jw_order(&c, videos), filter)
                    }
                    Source::All => export::from_media(&s, &Catalog::load(&s, s.audiodescription, &cancel, &status)?.ordered(|_| true), filter),
                    Source::Folder | Source::Orphans => {
                        let c = Catalog::load(&s, true, &cancel, &status)?;
                        let mut e = export::from_folder(&s, &c, &cancel, &status)?;
                        if source == Source::Orphans {
                            e.retain(|x| (retired && x.status == "Retirée de jw.org") || (unknown && x.status == "Non reconnue"));
                        }
                        e
                    }
                };
                if entries.is_empty() { return Err("aucune vidéo à exporter avec ces choix".into()); }
                let what = match source {
                    Source::Shown => "vidéos affichées", Source::Checked => "vidéos cochées", Source::All => "catalogue complet de jw.org",
                    Source::Folder => "vidéos présentes dans le dossier racine", Source::Orphans => "vidéos retirées ou non reconnues",
                };
                status("Création du fichier…".into());
                Ok((export::write(&entries, &s, what, &download::now())?, entries.len()))
            })();
            match result {
                Ok((path, n)) => {
                    if s.ouvrir_export { open(&path); }
                    send(Msg::Failed(format!("Export terminé : {n} vidéo(s). {}", path.display())));
                }
                Err(e) => send(Msg::Failed(format!("Export impossible : {e}"))),
            }
        });
    }

    /// Liste libre (recherche, liens, nouveautés) ; `check` coche tout.
    pub(crate) fn show_list(&mut self, list: Videos, message: String, check: bool) {
        self.current.clear();
        let mut seen = HashSet::new();
        let list: Videos = list.into_iter().filter(|v| seen.insert(v.0.key.clone())).collect();
        if check { for v in &list { self.chosen.insert(v.0.key.clone(), v.clone()); } }
        self.set_rows(list);
        self.rows_key.clear();
        self.status = message;
    }

    /// Coche ou décoche les vidéos affichées (menu Sélection).
    fn check_shown(&mut self, value: impl Fn(&crate::Row) -> bool) {
        let f = self.ui.filter.clone();
        for r in self.rows.iter_mut().filter(|r| matches(&r.m.title, &f)) { r.checked = value(r); }
        self.keep_rows();
    }

    fn open_settings(&mut self, page: u8) {
        self.ui.settings = true;
        self.ui.page = page;
        self.ui.backup = Some(self.s.clone());
        if self.ui.sample.is_empty() { self.ui.sample = SAMPLE.into(); }
    }

    pub(crate) fn menu(&mut self, ui: &mut egui::Ui) {
        let idle = self.busy.is_none();
        let item = |ui: &mut egui::Ui, on: bool, text: &str| {
            let hit = ui.add_enabled(on, egui::Button::new(text)).clicked();
            if hit { ui.close_menu(); }
            hit
        };
        let roomy = |ui: &mut egui::Ui| {
            ui.set_min_width(280.0);
            ui.spacing_mut().button_padding = egui::vec2(14.0, 8.0);
            ui.spacing_mut().item_spacing.y = 4.0;
        };
        ui.menu_button("Fichier", |ui| {
            roomy(ui);
            if item(ui, idle, "Liens jw.org…") { self.ui.links = Some(String::new()); }
            if item(ui, idle, "Exporter…") { self.ui.export = Some((Source::Shown, Filter::All, true, true)); }
            if item(ui, true, "Journal") {
                let p = download::log_path(Path::new(self.s.dossier.trim()));
                if p.exists() { open(&p); } else { self.status = "Le journal est vide pour l'instant.".into(); }
            }
            if item(ui, true, "Ouvrir le dossier des vidéos") {
                let p = PathBuf::from(self.s.dossier.trim());
                if p.is_dir() { open(&p); } else { self.status = "Le dossier racine n'existe pas encore.".into(); }
            }
            ui.separator();
            if item(ui, true, "Quitter") { ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close); }
        });
        ui.menu_button("Sélection", |ui| {
            roomy(ui);
            if item(ui, true, "Tout cocher") { self.check_shown(|_| true); }
            if item(ui, true, "Tout décocher") { self.check_shown(|_| false); }
            if item(ui, true, "Cocher à télécharger") { self.check_shown(|r| r.found.is_none() && r.size > 0); }
            if item(ui, true, "Vider la sélection") { self.clear_selection(); }
        });
        ui.menu_button("Outils", |ui| {
            roomy(ui);
            if item(ui, idle, "Analyser le dossier racine") { self.start_analysis(); }
            if item(ui, idle, "Vérifier sur jw.org") { self.start_verify(); }
            if item(ui, idle, "Nouveautés") { self.start_news(); }
        });
        ui.menu_button("Paramètres", |ui| {
            roomy(ui);
            // Changer d'identifiant referme le sous-menu quand la souris passe ailleurs.
            let a = ui.add_enabled(idle, egui::Button::new("Téléchargement…"));
            let b = ui.add_enabled(idle, egui::Button::new("Renommage…"));
            if a.clicked() { self.open_settings(0); ui.close_menu(); }
            if b.clicked() { self.open_settings(1); ui.close_menu(); }
            let mut away = a.hovered() || b.hovered();
            ui.separator();
            ui.weak("Apparence");
            for (key, name) in [("systeme", "Comme Windows"), ("clair", "Clair"), ("sombre", "Sombre")] {
                let r = ui.radio(self.s.theme == key, name);
                away |= r.hovered();
                if r.clicked() { self.s.theme = key.into(); theme::choose(ui.ctx(), key); let _ = self.s.save(); }
            }
            ui.separator();
            if away { self.ui.submenu += 1; }
            ui.push_id(self.ui.submenu, |ui| ui.add_enabled_ui(idle, |ui| {
                ui.menu_button("Langue des vidéos", |ui| {
                    roomy(ui);
                    let mut chosen = None;
                    egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                        for l in &self.langs {
                            if ui.selectable_label(l.code == self.s.langue, l.label()).clicked() && l.code != self.s.langue { chosen = Some(l.code.clone()); }
                        }
                    });
                    if let Some(code) = chosen { self.s.langue = code; self.reset_language(); ui.close_menu(); }
                });
            }));
        });
        ui.menu_button("Aide", |ui| {
            roomy(ui);
            if item(ui, true, "Mode d'emploi    F1") { self.ui.manual = true; }
            ui.hyperlink_to("Site jw.org", "https://www.jw.org/");
            if item(ui, true, "Historique des versions") { self.ui.history = true; }
            if item(ui, true, "À propos") { self.ui.about = true; }
        });
    }

    pub(crate) fn clear_selection(&mut self) {
        self.chosen.clear();
        self.excluded.clear();
        for n in &mut self.roots { set_checked(n, false); }
        for r in &mut self.rows { r.checked = false; }
    }

    fn help_windows(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::F1)) { self.ui.manual = true; }
        egui::Window::new("Mode d'emploi").open(&mut self.ui.manual).default_size([640.0, 480.0]).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                for line in include_str!("../MODE-EMPLOI.md").lines().skip(1) {
                    match line.strip_prefix("## ") {
                        Some(title) => { ui.add_space(8.0); ui.strong(title); }
                        None if !line.is_empty() => { ui.label(line.replacen("- ", "• ", 1)); }
                        None => {}
                    }
                }
            });
        });
        egui::Window::new("À propos").open(&mut self.ui.about).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.heading(crate::APP_NAME);
                ui.label(format!("Version {}", crate::VERSION));
                ui.add_space(8.0);
                ui.label("Télécharge les vidéos de jw.org avec les liens officiels de l'API jw.org.");
                ui.add_space(8.0);
                ui.label("Développé par tst (tst-jw)");
                ui.hyperlink_to("Contact : redacted@example.invalid", "mailto:redacted@example.invalid");
                ui.label("Une idée, un problème ? Signalez-le sur la page GitHub du projet.");
                ui.label("Projet personnel, gratuit et non officiel.");
                ui.hyperlink_to("Projet sur GitHub", "https://github.com/tst-jw/jw-video-downloader");
                ui.separator();
                ui.label("Application codée avec l'aide de Claude, l'IA d'Anthropic.");
                ui.hyperlink_to("claude.com", "https://claude.com");
                ui.label("Écrite en langage Rust.");
                ui.hyperlink_to("rust-lang.org", "https://www.rust-lang.org/fr/");
                ui.separator();
                ui.label("© tst");
            });
        });
    }

    pub(crate) fn action_buttons(&mut self, ui: &mut egui::Ui) {
        let size = egui::vec2(0.0, 36.0);
        let big = |text: &str| egui::Button::new(egui::RichText::new(text).size(15.0)).min_size(size);
        let main = |text: &str| egui::Button::new(egui::RichText::new(text).size(15.0).color(egui::Color32::WHITE)).fill(theme::NAVY).min_size(size);
        if let Some(c) = &self.busy {
            if ui.add(main("Arrêter")).clicked() { c.store(true, std::sync::atomic::Ordering::Relaxed); }
            return;
        }
        if ui.add(main("Télécharger la sélection")).clicked() { self.start_download(); }
        if ui.add(big("Analyser le dossier racine")).clicked() { self.start_analysis(); }
        if ui.add(big("Vérifier sur jw.org")).clicked() { self.start_verify(); }
        if ui.add(big("Nouveautés")).clicked() { self.start_news(); }
    }

    pub(crate) fn filter_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Filtrer :");
            let field = ui.add(egui::TextEdit::singleline(&mut self.ui.filter).desired_width(250.0));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.add_enabled(self.busy.is_none(), egui::Button::new("Chercher dans tout jw.org")).clicked() || enter) && self.busy.is_none() { self.start_search(); }
        });
    }

    pub(crate) fn windows(&mut self, ctx: &egui::Context) {
        self.report_window(ctx);
        self.confirm_window(ctx);
        self.news_windows(ctx);
        self.settings_window(ctx);
        self.notice_window(ctx);
        self.help_windows(ctx);
        self.links_window(ctx);
        self.export_window(ctx);
        if self.ui.history {
            egui::Window::new("Historique des versions").open(&mut self.ui.history).default_size([600.0, 400.0]).show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| { ui.label(include_str!("../CHANGELOG.md")); });
            });
        }
    }

    fn report_window(&mut self, ctx: &egui::Context) {
        let Some(report) = self.report.as_mut() else { return };
        let (mut apply, mut close, mut edit) = (false, false, None);
        let busy = self.busy.is_some();
        egui::Window::new(report.title).id(egui::Id::new("report")).default_size([950.0, 500.0]).collapsible(false).show(ctx, |ui| {
            ui.label(&report.summary);
            ui.label("Seules les lignes cochées seront appliquées. Survolez une ligne pour l'explication. Rien n'est supprimé.");
            ui.horizontal(|ui| {
                apply = ui.add_enabled(!busy, egui::Button::new("Appliquer les lignes cochées")).clicked();
                close = ui.button("Fermer").clicked();
            });
            ui.separator();
            egui::ScrollArea::both().show(ui, |ui| {
                egui::Grid::new("report_rows").striped(true).num_columns(5).spacing([14.0, 4.0]).show(ui, |ui| {
                    let root = &report.root;
                    let short = |p: &Path| p.strip_prefix(root).unwrap_or(p).display().to_string();
                    for (i, r) in report.rows.iter_mut().enumerate() {
                        ui.add_enabled(r.actionable, egui::Checkbox::new(&mut r.checked, ""));
                        ui.label(r.kind).on_hover_text(&r.why);
                        ui.label(short(&r.src)).on_hover_text(&r.why);
                        ui.label(if r.dest.as_os_str().is_empty() || r.dest == r.src { String::new() } else { format!("→ {}", short(&r.dest)) }).on_hover_text(&r.why);
                        if r.orphan.is_some() && ui.button("Modifier le titre…").clicked() { edit = Some(i); }
                        ui.end_row();
                    }
                });
            });
        });
        if let Some(i) = edit {
            let stem = report.rows[i].src.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            self.ui.title = Some((i, stem, String::new()));
        }
        if let Some((i, title, sub)) = self.ui.title.as_mut() {
            let (mut ok, mut cancel) = (false, false);
            egui::Window::new("Titre de la vidéo").collapsible(false).show(ctx, |ui| {
                ui.label("Titre :");
                ui.add(egui::TextEdit::singleline(title).desired_width(450.0));
                ui.label("Sous-dossier (facultatif, niveaux séparés par « \\ ») :");
                ui.add(egui::TextEdit::singleline(sub).desired_width(450.0));
                ui.horizontal(|ui| { ok = ui.button("OK").clicked(); cancel = ui.button("Annuler").clicked(); });
            });
            if ok && !title.trim().is_empty() {
                if let Some(r) = report.rows.get_mut(*i) {
                    if let Some((folder, code)) = &r.orphan {
                        let dir: PathBuf = sub.split(['\\', '/']).map(|x| names::safe_name(x, &self.s.regles)).filter(|x| !x.is_empty()).collect();
                        let ext = r.src.extension().unwrap_or_default().to_string_lossy().into_owned();
                        r.dest = analyse::orphan_dest(&report.root, folder, &dir, title, code, &ext, &self.s);
                        r.checked = true;
                    }
                }
            }
            if ok || cancel { self.ui.title = None; }
        }
        let mut jobs = Vec::new();
        if apply {
            let (msg, j) = analyse::apply(report, &self.s.langue);
            self.status = msg;
            jobs = j;
            self.index = present::scan(&self.s.dossier);
            self.refresh();
        }
        if apply || close { self.report = None; self.ui.title = None; }
        if !jobs.is_empty() { self.run_jobs(jobs); }
    }

    fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some((_, text)) = &self.ui.confirm else { return };
        let (mut yes, mut no) = (false, false);
        egui::Window::new("Lancer le téléchargement ?").collapsible(false).show(ctx, |ui| {
            ui.label(text);
            ui.horizontal(|ui| { yes = ui.add_enabled(self.busy.is_none(), egui::Button::new("Télécharger")).clicked(); no = ui.button("Annuler").clicked(); });
        });
        if yes { if let Some((jobs, _)) = self.ui.confirm.take() { self.run_jobs(jobs); } }
        if no { self.ui.confirm = None; self.status = "Téléchargement non lancé.".into(); }
    }

    fn news_windows(&mut self, ctx: &egui::Context) {
        if self.ui.ask_news {
            let (mut yes, mut no, mut never) = (false, false, false);
            egui::Window::new("Nouveautés").collapsible(false).show(ctx, |ui| {
                ui.label("Rechercher les nouvelles vidéos et les vidéos mises à jour sur jw.org ?");
                ui.horizontal(|ui| {
                    yes = ui.button("Oui").clicked();
                    no = ui.button("Non").clicked();
                    never = ui.button("Ne plus demander").clicked();
                });
            });
            if never { self.s.scan_demarrage = "jamais".into(); let _ = self.s.save(); }
            if yes || no || never { self.ui.ask_news = false; }
            if yes && self.busy.is_none() { self.start_news(); }
        }
        let Some((list, text)) = &self.ui.news else { return };
        let (mut show, mut close) = (false, false);
        egui::Window::new("Nouveautés").id(egui::Id::new("news_result")).collapsible(false).show(ctx, |ui| {
            ui.label(text);
            ui.horizontal(|ui| { show = ui.add_enabled(!list.is_empty(), egui::Button::new("Les afficher dans la liste")).clicked(); close = ui.button("Fermer").clicked(); });
        });
        if show {
            if let Some((list, _)) = self.ui.news.take() {
                let msg = format!("Nouveautés depuis votre dernière visite : {} vidéo(s).", list.len());
                self.show_list(list, msg, false);
            }
        }
        if close { self.ui.news = None; }
    }

    fn notice_window(&mut self, ctx: &egui::Context) {
        let Some((title, text)) = &self.ui.notice else { return };
        let mut ok = false;
        egui::Window::new(*title).id(egui::Id::new("notice")).collapsible(false).show(ctx, |ui| {
            ui.label(text);
            ok = ui.button("OK").clicked();
        });
        if ok { self.ui.notice = None; }
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.ui.settings { return; }
        let (mut open_flag, mut save, mut cancel) = (true, false, false);
        let height = ctx.screen_rect().height() - 120.0;
        egui::Window::new(format!("{} - Paramètres", crate::APP_NAME)).id(egui::Id::new("settings"))
            .open(&mut open_flag).collapsible(false).default_width(860.0).show(ctx, |ui| {
            let page = self.ui.page;
            let s = &mut self.s;
            egui::ScrollArea::vertical().max_height(height).show(ui, |ui| {
                if page == 0 { section(ui, "Téléchargement", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Dossier racine :");
                        ui.add(egui::TextEdit::singleline(&mut s.dossier).desired_width(560.0));
                        if ui.button("Parcourir…").clicked() { browse(&mut s.dossier, "Dossier racine où enregistrer toutes les vidéos"); }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Qualité :");
                        egui::ComboBox::from_id_salt("s_quality").selected_text(s.qualite.clone()).show_ui(ui, |ui| {
                            for q in crate::QUALITIES { ui.selectable_value(&mut s.qualite, q.to_string(), q); }
                        });
                        ui.checkbox(&mut s.sous_titres, "Sous-titres incrustés (si jw.org les propose)");
                    });
                    ui.horizontal(|ui| {
                        ui.label("Rangement :");
                        let current = LAYOUTS.iter().find(|l| l.0 == s.rangement).map_or("", |l| l.1);
                        egui::ComboBox::from_id_salt("s_layout").selected_text(current).width(430.0).show_ui(ui, |ui| {
                            for (key, name) in LAYOUTS { ui.selectable_value(&mut s.rangement, key.to_string(), name); }
                        });
                    });
                    if s.rangement == "modele" {
                        ui.horizontal(|ui| {
                            ui.label("Modèle :");
                            ui.add(egui::TextEdit::singleline(&mut s.modele_dossier).desired_width(500.0));
                        });
                        hint(ui, "Balises : {Catégorie} {Sous-catégorie} {Année} {Langue}. « \\ » crée un sous-dossier dans le dossier.");
                    }
                    s.sous_dossier = s.rangement != "racine";
                    let path = ["JW Télédiffusion".to_string(), "Émissions mensuelles".to_string()];
                    let example = s.lang_root().join(names::target_dir(&path, s, "2024-01-01"));
                    ui.colored_label(egui::Color32::from_rgb(31, 58, 95), format!("Exemple : {}", example.display()));
                    hint(ui, "L'outil cherche les vidéos déjà téléchargées dans le dossier racine et tous ses sous-dossiers (sauf « _Doublons », « _Retirées de jw.org », « _Non reconnues », « _Remplacées »). Après un changement de rangement, « Analyser le dossier racine » propose de déplacer les vidéos.");
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut s.sous_titres_fichier, "Télécharger aussi les sous-titres dans un fichier séparé (même nom que la vidéo)");
                        egui::ComboBox::from_id_salt("s_format").selected_text(format!(".{}", s.format_sous_titres)).width(70.0).show_ui(ui, |ui| {
                            for f in ["srt", "vtt"] { ui.selectable_value(&mut s.format_sous_titres, f.to_string(), format!(".{f}")); }
                        });
                    });
                    ui.checkbox(&mut s.audiodescription, "Inclure la catégorie « Audiodescription » (dans la colonne Catégories, « Tout cocher » et les téléchargements)");
                    ui.horizontal(|ui| {
                        ui.label("Téléchargements simultanés :");
                        ui.add(egui::DragValue::new(&mut s.simultanes).range(1..=4));
                        ui.add_space(20.0);
                        ui.checkbox(&mut s.limite_vitesse, "Limiter la vitesse à");
                        ui.add(egui::DragValue::new(&mut s.vitesse_max).range(0.5..=100.0).speed(0.5));
                        ui.label("Mo/s au total");
                    });
                    ui.checkbox(&mut s.nouveautes, "Au démarrage, signaler les nouvelles vidéos de jw.org depuis la dernière visite");
                    ui.horizontal(|ui| {
                        ui.label("Au démarrage, rechercher sur jw.org :");
                        let choices = [("demander", "Toujours demander"), ("toujours", "Toujours"), ("jamais", "Jamais")];
                        let current = choices.iter().find(|c| c.0 == s.scan_demarrage).map_or("", |c| c.1);
                        egui::ComboBox::from_id_salt("s_scan").selected_text(current).show_ui(ui, |ui| {
                            for (k, n) in choices { ui.selectable_value(&mut s.scan_demarrage, k.to_string(), n); }
                        });
                    });
                }); }
                if page == 1 { section(ui, "Renommage des fichiers", |ui| {
                    for (key, name) in [
                        ("SupprExclam", "Supprimer les points d'exclamation « ! »"),
                        ("DeuxPointsVirgule", "Remplacer les deux-points par une virgule : « Jésus : sa vie » → « Jésus, sa vie » (sinon par un tiret)"),
                        ("QuestionVirgule", "Remplacer un point d'interrogation suivi d'un texte par une virgule : « Évolution ou conception ? La peau du requin » → « Évolution ou conception, La peau du requin »"),
                        ("CodeOrigine", "Ajouter le nom d'origine jw.org entre parenthèses, ex. « (jwb-142_F_04_r720P) »"),
                        ("SupprGuillemets", "Supprimer les guillemets « » et “ ”"),
                        ("EspacesNormaux", "Remplacer les espaces insécables (devant « : », « ? », « ! ») par des espaces normaux"),
                    ] {
                        let mut v = s.regles.get(key).copied().unwrap_or(key != "SupprGuillemets");
                        if ui.checkbox(&mut v, name).changed() { s.regles.insert(key.to_string(), v); }
                    }
                    hint(ui, "Toujours appliqué, car Windows refuse ces caractères : « ? » supprimé ; « / » et « \\ » remplacés par « - » ; * < > | \" remplacés par un espace. Les accents, apostrophes et virgules sont gardés.");
                    ui.label("Aperçu (vous pouvez modifier le titre d'exemple) :");
                    ui.add(egui::TextEdit::singleline(&mut self.ui.sample).desired_width(800.0));
                    let code = if s.regles.get("CodeOrigine").copied().unwrap_or(true) { " (jwb-142_F_04_r720P)" } else { "" };
                    ui.strong(format!("{}{code}.mp4", names::safe_name(&self.ui.sample, &s.regles)));
                    ui.colored_label(egui::Color32::from_rgb(120, 60, 0), "Ce qu'implique un changement de règle :\n\
• Les règles s'appliquent aux prochains téléchargements. Les fichiers déjà présents gardent leur nom actuel.\n\
• Tant que le nom d'origine fait partie des noms, ces fichiers restent reconnus : rien n'est retéléchargé.\n\
• Après un changement, cliquez sur « Analyser le dossier racine » : rien n'est modifié sans votre accord.");
                }); }
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Règles par défaut").clicked() { s.regles.clear(); }
                ui.add_space(30.0);
                save = ui.button("Enregistrer").clicked();
                cancel = ui.button("Annuler").clicked();
            });
        });
        if !(save || cancel || !open_flag) { return; }
        self.ui.settings = false;
        let Some(old) = self.ui.backup.take() else { return };
        if !save { self.s = old; return; }
        let _ = self.s.save();
        self.index = present::scan(&self.s.dossier);
        self.refresh();
        if old.audiodescription != self.s.audiodescription { self.reset_language(); } else { self.load_tree(); }
        self.status = if old.regles != self.s.regles || old.rangement != self.s.rangement || old.modele_dossier != self.s.modele_dossier {
            "Règles de nommage ou rangement modifiés. Cliquez sur « Analyser le dossier racine » pour renommer ou déplacer les vidéos déjà présentes.".into()
        } else { "Paramètres enregistrés.".into() };
    }

    fn links_window(&mut self, ctx: &egui::Context) {
        let Some(text) = self.ui.links.as_mut() else { return };
        let (mut show, mut close) = (false, false);
        egui::Window::new("Télécharger un lien jw.org").collapsible(false).show(ctx, |ui| {
            ui.label("Collez un ou plusieurs liens de vidéos ou de catégories (un par ligne).");
            ui.add(egui::TextEdit::multiline(text).desired_width(650.0).desired_rows(10));
            let (v, c) = parse_links(text);
            ui.label(format!("{} lien(s) reconnu(s).", v.len() + c.len() + page_links(text).len()));
            ui.horizontal(|ui| { show = ui.button("Afficher").clicked(); close = ui.button("Fermer").clicked(); });
        });
        if show && self.busy.is_none() { if let Some(t) = self.ui.links.take() { self.open_links(&t); } }
        if close { self.ui.links = None; }
    }

    fn export_window(&mut self, ctx: &egui::Context) {
        let Some((mut source, mut filter, mut retired, mut unknown)) = self.ui.export else { return };
        let (mut go, mut close) = (false, false);
        egui::Window::new("Exporter une liste").collapsible(false).show(ctx, |ui| {
            ui.label("Quelles vidéos ?");
            ui.radio_value(&mut source, Source::Shown, format!("Les vidéos affichées dans la liste ({})", self.rows.len()));
            ui.radio_value(&mut source, Source::Checked, "Les vidéos cochées");
            ui.radio_value(&mut source, Source::All, "Tout le catalogue jw.org");
            ui.radio_value(&mut source, Source::Folder, "Les vidéos présentes dans le dossier racine");
            ui.radio_value(&mut source, Source::Orphans, "Les vidéos retirées de jw.org ou non reconnues");
            if source == Source::Orphans {
                ui.horizontal(|ui| { ui.checkbox(&mut retired, "Retirées"); ui.checkbox(&mut unknown, "Non reconnues"); });
            }
            ui.separator();
            ui.add_enabled_ui(!matches!(source, Source::Folder | Source::Orphans), |ui| {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut filter, Filter::All, "Toutes");
                    ui.radio_value(&mut filter, Filter::Present, "Présentes");
                    ui.radio_value(&mut filter, Filter::Todo, "À télécharger");
                });
            });
            ui.separator();
            ui.checkbox(&mut self.s.export_groupe, "Grouper par catégorie");
            ui.horizontal(|ui| {
                ui.label("Format :");
                ui.radio_value(&mut self.s.export_format, "pdf".to_string(), "PDF");
                ui.radio_value(&mut self.s.export_format, "xlsx".to_string(), "Excel (.xlsx)");
            });
            ui.label("Dossier des exports (par défaut, le dossier racine) :");
            ui.horizontal(|ui| {
                let mut shown = if self.s.export_dossier.trim().is_empty() { self.s.dossier.clone() } else { self.s.export_dossier.clone() };
                if ui.add(egui::TextEdit::singleline(&mut shown).desired_width(420.0)).changed() { self.s.export_dossier = shown.clone(); }
                if ui.button("Parcourir…").clicked() { browse(&mut shown, "Dossier des exports"); self.s.export_dossier = shown; }
                if self.s.export_dossier == self.s.dossier { self.s.export_dossier.clear(); }
            });
            ui.checkbox(&mut self.s.ouvrir_export, "Ouvrir le fichier après l'export");
            ui.collapsing("Contenu du PDF", |ui| {
                ui.checkbox(&mut self.s.pdf_titre, "Titre");
                ui.add(egui::TextEdit::singleline(&mut self.s.pdf_titre_texte).desired_width(350.0));
                ui.checkbox(&mut self.s.pdf_date, "Date");
                ui.checkbox(&mut self.s.pdf_racine, "Dossier racine");
                ui.checkbox(&mut self.s.pdf_resume, "Résumé");
                ui.checkbox(&mut self.s.pdf_sommaire, "Sommaire");
            });
            ui.horizontal(|ui| { go = ui.button("Exporter").clicked(); close = ui.button("Fermer").clicked(); });
        });
        self.ui.export = Some((source, filter, retired, unknown));
        if go && self.busy.is_none() { self.ui.export = None; let _ = self.s.save(); self.start_export(source, filter, retired, unknown); }
        if close { self.ui.export = None; }
    }

    pub(crate) fn path_of_current(&self) -> Vec<String> { plan::two(&names_of(&self.roots, &self.current)) }

    pub(crate) fn whole_checked(&mut self) -> bool { find(&mut self.roots, &self.rows_key).map_or(false, |n| n.checked) }

}

#[cfg(test)]
mod tests {
    #[test]
    fn links() {
        let (v, c) = super::parse_links("https://www.jw.org/finder?wtlocale=F&lank=pub-thv_F_1_VIDEO https://www.jw.org/fr/bibliotheque/videos/#fr/categories/ChildrenSongs");
        assert_eq!(v, ["pub-thv_1_VIDEO"]);
        assert_eq!(c, ["ChildrenSongs"]);
    }
}
