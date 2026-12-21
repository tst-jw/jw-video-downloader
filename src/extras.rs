//! Étapes 5 à 7 : vérification, nouveautés, recherche, liens, exports, paramètres, historique.
use crate::i18n::{ic, t, tf};
use crate::{analyse, api::{self, Media}, catalog::{self, Catalog}, download, export::{self, Filter, Source}, find, names, names_of, picks_of, plan, present, set_checked, theme, i18n, actions, convert, update,
            settings::Settings, verify, App, Msg};
use eframe::egui;
use egui_extras::{Column, TableBuilder};
use std::{collections::HashSet, path::{Path, PathBuf}, sync::{atomic::AtomicBool, mpsc, Arc, Mutex}, thread};

pub type Videos = Vec<(Media, Vec<String>)>;

/// Fenêtre « Nouvelles vidéos » : les vidéos des 30 derniers jours, filtrées par période.
struct News { list: Videos, days: i64, changed: usize, since_visit: usize }

/// Date (AAAA-MM-JJ, UTC) d'il y a `n` jours.
fn days_ago(n: i64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) / 86400 - n;
    // Jour du calendrier grégorien d'après le nombre de jours depuis 1970.
    let z = now + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// État des fenêtres secondaires.
#[derive(Default)]
pub struct Panels {
    pub filter: String,
    confirm: Option<(Vec<download::Job>, String)>,
    pub ask_news: bool,
    news: Option<News>,
    /// La recherche de nouveautés vient du démarrage de l'application.
    pub(crate) news_startup: bool,
    settings: bool,
    page: u8, // 0 : téléchargement, 1 : renommage, 2 : journal
    manual: bool,
    submenu: u32,
    about: bool,
    /// Suppression groupée : (vidéos, 0 tout / 1 vidéos / 2 sous-titres)
    many: Option<(Vec<PathBuf>, u8)>,
    pub(crate) update: Option<update::Release>,
    /// (amélioration plutôt que bug, message)
    feedback: Option<(bool, String)>,
    backup: Option<Settings>,
    sample: String,
    pub(crate) notice: Option<(&'static str, String)>,
    links: Option<String>,
    history: bool,
    report_sort: Option<(usize, bool)>,
    /// (fichier, Word, sans minutages, message)
    convert: Option<(String, bool, bool, String)>,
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

pub fn open(p: &Path) { crate::win::open(p); }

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
        if picks.is_empty() && self.chosen.is_empty() { self.status = t("Aucune vidéo ni catégorie cochée.").into(); return; }
        let (chosen, excluded) = (self.chosen.values().cloned().collect::<Vec<_>>(), self.excluded.clone());
        self.status = t("Préparation…").into();
        self.task(move |s, cancel, send| {
            match plan::collect(&s, picks, chosen, &excluded, &cancel, &|t| send(Msg::Status(t))) {
                Ok(videos) => send(Msg::Planned(plan::jobs(&s, videos))),
                Err(e) => send(Msg::Failed(tf("Téléchargement non lancé : {0}", &[&e]))),
            }
        });
    }

    /// Demande confirmation, avec la taille et la place libre.
    pub(crate) fn planned(&mut self, jobs: Vec<download::Job>) {
        if jobs.is_empty() { self.status = t("Rien à télécharger : les vidéos cochées sont déjà présentes.").into(); return; }
        let size: u64 = jobs.iter().filter(|j| !j.subs_only).map(|j| j.size).sum();
        let mut text = tf("{0} fichier(s) à télécharger, {1} au total.", &[&jobs.len(), &gb(size)]);
        if let Some(free) = free_space(Path::new(self.s.dossier.trim())) {
            text.push_str(&tf("\nEspace libre sur le disque : {0}.", &[&gb(free)]));
            if size > free { text.push_str(t("\nATTENTION : espace disque insuffisant.")); }
        }
        self.status = t("En attente de confirmation.").into();
        self.ui.confirm = Some((jobs, text));
    }

    fn run_jobs(&mut self, jobs: Vec<download::Job>) {
        let root = PathBuf::from(self.s.dossier.trim());
        if let Err(e) = std::fs::create_dir_all(&root) { self.status = tf("Dossier inaccessible : {0}", &[&e]); return; }
        let o = download::Options {
            root, lang: self.s.langue.clone(), sub_format: self.s.format_sous_titres.clone(),
            limit: if self.s.limite_vitesse { (self.s.vitesse_max.max(0.1) * 1048576.0) as u64 } else { 0 },
            parallel: self.s.simultanes as usize, rules: self.s.regles.clone(),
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
        self.reread();
        self.report = None;
        self.task(|s, cancel, send| {
            let status = |t| send(Msg::Status(t));
            send(Msg::Analysis(Catalog::load(&s, true, &cancel, &status).and_then(|c| verify::check(&s, &c, true, &cancel, &status))));
        });
    }

    pub(crate) fn start_news(&mut self, startup: bool) {
        self.report = None;
        self.ui.news_startup = startup;
        self.task(|s, cancel, send| {
            let status = |t| send(Msg::Status(t));
            api::clear_cache();
            match Catalog::load(&s, s.audiodescription, &cancel, &status) {
                Ok(c) => {
                    let since_visit = catalog::new_keys(&s.langue, &c).len();
                    // Les vidéos publiées ces 30 derniers jours, d'après leur date de publication sur jw.org.
                    let cutoff = days_ago(30);
                    let mut list = c.ordered(|m| m.published.get(..10).map_or(false, |d| d >= cutoff.as_str()));
                    list.sort_by(|a, b| b.0.published.cmp(&a.0.published));
                    let updated = verify::check(&s, &c, false, &cancel, &status).ok().filter(|r| !r.rows.is_empty());
                    send(Msg::News(list, updated, since_visit));
                }
                Err(e) => send(Msg::Failed(tf("Recherche des nouveautés impossible : {0}", &[&e]))),
            }
        });
    }

    pub(crate) fn news(&mut self, list: Videos, updated: Option<analyse::Report>, since_visit: usize) {
        // Au démarrage, la liste n'est annoncée que si le réglage le demande.
        let list = if self.ui.news_startup && !self.s.nouveautes { Vec::new() } else { list };
        let changed = updated.as_ref().map_or(0, |r| r.rows.len());
        self.status = tf("{0} vidéo(s) publiée(s) ces 30 derniers jours, {1} mise(s) à jour.", &[&list.len(), &changed]);
        if let Some(r) = &updated { self.flag(r); }
        self.ui.news = Some(News { list, days: 7, changed, since_visit });
        self.report = updated;
    }

    fn start_search(&mut self) {
        let words = self.ui.filter.trim().to_string();
        if words.is_empty() { self.status = t("Tapez un ou plusieurs mots dans « Filtrer ».").into(); return; }
        self.ui.filter.clear();
        self.task(move |s, cancel, send| {
            match Catalog::load(&s, s.audiodescription, &cancel, &|t| send(Msg::Status(t))) {
                Ok(c) => {
                    let list = c.ordered(|m| matches(&m.title, &words));
                    let msg = tf("Recherche « {0} » dans tout jw.org : {1} vidéo(s).", &[&words, &list.len()]);
                    send(Msg::Found(list, msg, false));
                }
                Err(e) => send(Msg::Failed(tf("Recherche impossible : {0}", &[&e]))),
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
            self.status = t("Aucun lien reconnu.").into();
            self.ui.notice = Some((t("Liens jw.org"), tf("Aucun lien reconnu dans :\n{0}", &[&text.trim()])));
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
                send(Msg::Status(t("Lecture de la page jw.org…").into()));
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
            let mut msg = tf("{0} vidéo(s) trouvée(s) depuis le(s) lien(s).", &[&list.len()]);
            if bad > 0 { msg.push_str(&tf(" {0} lien(s) introuvable(s) dans cette langue.", &[&bad])); }
            if list.is_empty() { send(Msg::Failed(tf("Liens : aucune vidéo trouvée dans la langue {0}. {1} lien(s) introuvable(s).", &[&s.langue, &bad]))); return; }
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
                if entries.is_empty() { return Err(t("aucune vidéo à exporter avec ces choix").into()); }
                let what = match source {
                    Source::Shown => "vidéos affichées", Source::Checked => "vidéos cochées", Source::All => "catalogue complet de jw.org",
                    Source::Folder => "vidéos présentes dans le dossier racine", Source::Orphans => "vidéos retirées ou non reconnues",
                };
                status(t("Création du fichier…").into());
                Ok((export::write(&entries, &s, t(what), &download::now())?, entries.len()))
            })();
            match result {
                Ok((path, n)) => {
                    if s.ouvrir_export { open(&path); }
                    send(Msg::Failed(tf("Export terminé : {0} vidéo(s). {1}", &[&n, &path.display()])));
                }
                Err(e) => send(Msg::Failed(tf("Export impossible : {0}", &[&e]))),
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

    pub(crate) fn open_settings(&mut self, page: u8) {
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
        ui.menu_button(ic("📁", "Fichier"), |ui| {
            roomy(ui);
            if item(ui, idle, &ic("📤", "Exporter une liste…")) { self.ui.export = Some((Source::Shown, Filter::All, true, true)); }
            if item(ui, true, &ic("📂", "Ouvrir le dossier racine")) {
                let p = PathBuf::from(self.s.dossier.trim());
                if p.is_dir() { open(&p); } else { self.status = t("Le dossier racine n'existe pas encore.").into(); }
            }
            ui.separator();
            if item(ui, true, &ic("✖", "Quitter")) { ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close); }
        });
        ui.menu_button(ic("🔧", "Outils"), |ui| {
            roomy(ui);
            if item(ui, idle, &ic("🔍", "Analyser le dossier racine")) { self.start_analysis(); }
            if item(ui, idle, &ic("✔", "Contrôler mes fichiers")) { self.start_verify(); }
            if item(ui, idle, &ic("⭐", "Nouvelles vidéos")) { self.start_news(false); }
            if item(ui, idle, &ic("⬇", "Télécharger un lien jw.org")) { self.ui.links = Some(String::new()); }
            if item(ui, idle, &ic("🔄", "Convertir des sous-titres…")) { self.ui.convert = Some((String::new(), true, true, String::new())); }
        });
        ui.menu_button(ic("⚙", "Paramètres"), |ui| {
            roomy(ui);
            // Changer d'identifiant referme le sous-menu quand la souris passe ailleurs.
            let a = ui.add_enabled(idle, egui::Button::new(ic("⬇", "Téléchargement…")));
            let b = ui.add_enabled(idle, egui::Button::new(ic("✏", "Renommage des fichiers…")));
            let c = ui.add_enabled(idle, egui::Button::new(ic("📋", "Journal…")));
            if c.clicked() { self.open_settings(2); ui.close_menu(); }
            if a.clicked() { self.open_settings(0); ui.close_menu(); }
            if b.clicked() { self.open_settings(1); ui.close_menu(); }
            let mut away = a.hovered() || b.hovered() || c.hovered();
            ui.separator();
            ui.weak(t("Apparence"));
            for (key, name) in [("systeme", t("Comme Windows")), ("clair", t("Clair")), ("sombre", t("Sombre"))] {
                let r = ui.radio(self.s.theme == key, t(name));
                away |= r.hovered();
                if r.clicked() { self.s.theme = key.into(); theme::choose(ui.ctx(), key); let _ = self.s.save(); }
            }
            ui.separator();
            if away { self.ui.submenu += 1; }
            ui.push_id(self.ui.submenu, |ui| {
            ui.menu_button(ic("🌐", "Langue de l'application"), |ui| {
                roomy(ui);
                for (code, name) in std::iter::once(("auto", t("Comme Windows"))).chain(i18n::LANGUAGES) {
                    if ui.radio(self.s.langue_interface == code, name).clicked() {
                        self.s.langue_interface = code.into(); i18n::set(code); let _ = self.s.save(); ui.close_menu();
                    }
                }
            });
            ui.add_enabled_ui(idle, |ui| {
                ui.menu_button(ic("🎬", "Langue des vidéos"), |ui| {
                    roomy(ui);
                    let mut chosen = None;
                    egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                        for l in &self.langs {
                            if ui.selectable_label(l.code == self.s.langue, l.label()).clicked() && l.code != self.s.langue { chosen = Some(l.code.clone()); }
                        }
                    });
                    if let Some(code) = chosen { self.s.langue = code; self.reset_language(); ui.close_menu(); }
                });
            }); });
        });
        ui.menu_button(ic("❓", "Aide"), |ui| {
            roomy(ui);
            if item(ui, true, &ic("📖", "Mode d'emploi    F1")) { self.ui.manual = true; }
            if item(ui, true, &ic("🌐", "Site jw.org")) { ui.ctx().open_url(egui::OpenUrl::new_tab("https://www.jw.org/")); }
            if item(ui, true, &ic("📋", "Afficher le journal")) {
                let p = download::log_path(Path::new(self.s.dossier.trim()));
                if p.exists() { open(&p); } else { self.status = t("Le journal est vide pour l'instant.").into(); }
            }
            if item(ui, true, &ic("🕘", "Historique des versions")) { self.ui.history = true; }
            if item(ui, true, &ic("🐞", "Signaler un bug ou proposer une amélioration…")) { self.ui.feedback = Some((false, String::new())); }
            if item(ui, true, &ic("⬆", "Rechercher une mise à jour")) { self.check_update(true); }
            if item(ui, true, &ic("ℹ", "À propos")) { self.ui.about = true; }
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
        let mut close = false;
        egui::Window::new(t("Mode d'emploi")).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).open(&mut self.ui.manual).collapsible(false).resizable(false).show(ctx, |ui| {
            reader(ui).show(ui, |ui| {
                for line in include_str!("../MODE-EMPLOI.md").lines().skip(1) {
                    match line.strip_prefix("## ") {
                        Some(title) => { ui.add_space(8.0); ui.strong(title); }
                        None if !line.is_empty() => { ui.label(line.replacen("- ", "• ", 1).replace('→', ">")); }
                        None => {}
                    }
                }
            });
            ui.separator();
            bottom_right(ui, |ui| { close = close_button(ui); });
        });
        if close { self.ui.manual = false; }
        let mut close = false;
        egui::Window::new(t("À propos")).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).open(&mut self.ui.about).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.vertical_centered(|ui| {
                ui.add_space(6.0);
                theme::logo_size(ui, 72.0);
                ui.add_space(6.0);
                ui.label(egui::RichText::new(crate::APP_NAME).size(24.0).strong().color(ui.visuals().hyperlink_color));
                ui.label(egui::RichText::new(format!("{} {}", t("Version"), crate::VERSION)).size(15.0).weak());
                ui.add_space(10.0);
                ui.label(t("Télécharge les vidéos de jw.org avec les liens officiels de l'API jw.org."));
                ui.label(t("Projet personnel, gratuit et non officiel."));
                ui.add_space(10.0);
                ui.label(t("Développé par tst (tst-jw)"));
                ui.hyperlink_to(t("Projet sur GitHub"), "https://github.com/tst-jw/jw-video-downloader");
                ui.add_space(10.0);
                ui.label(egui::RichText::new(t("Écrite en Rust, avec l'aide de Claude (Anthropic).")).weak());
            });
            bottom_right(ui, |ui| { close = close_button(ui); });
        });
        if close { self.ui.about = false; }
    }

    pub(crate) fn action_buttons(&mut self, ui: &mut egui::Ui) {
        use theme::{icon_button, Icon};
        if let Some(c) = &self.busy {
            if icon_button(ui, Icon::Stop, t("Arrêter"), true).clicked() { c.store(true, std::sync::atomic::Ordering::Relaxed); }
            return;
        }
        if icon_button(ui, Icon::Download, t("Télécharger la sélection"), true).clicked() { self.start_download(); }
        if icon_button(ui, Icon::Search, t("Analyser le dossier racine"), false).clicked() { self.start_analysis(); }
        if icon_button(ui, Icon::Check, t("Contrôler mes fichiers"), false).clicked() { self.start_verify(); }
        if icon_button(ui, Icon::Star, t("Nouvelles vidéos"), false).clicked() { self.start_news(false); }
    }

    pub(crate) fn filter_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(t("Filtrer :"));
            let field = ui.add(egui::TextEdit::singleline(&mut self.ui.filter).desired_width(250.0));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.add_enabled(self.busy.is_none(), egui::Button::new(ic("🔍", "Chercher dans toutes les vidéos"))).clicked() || enter) && self.busy.is_none() { self.start_search(); }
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
        self.delete_window(ctx);
        self.subtitle_windows(ctx);
        self.feedback_window(ctx);
        self.update_window(ctx);
        self.many_window(ctx);
        if self.ui.history {
            let mut close = false;
            egui::Window::new(t("Historique des versions")).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).open(&mut self.ui.history).collapsible(false).resizable(false).show(ctx, |ui| {
                reader(ui).show(ui, |ui| { ui.label(include_str!("../CHANGELOG.md").replace('→', ">")); });
                ui.separator();
                bottom_right(ui, |ui| { close = close_button(ui); });
            });
            if close { self.ui.history = false; }
        }
    }

    fn report_window(&mut self, ctx: &egui::Context) {
        let Some(report) = self.report.as_mut() else { return };
        let (mut apply, mut close, mut edit) = (false, false, None);
        let busy = self.busy.is_some();
        let mut open = true;
        let sort = &mut self.ui.report_sort;
        let empty = report.rows.is_empty();
        let window = egui::Window::new(t(report.title)).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).open(&mut open).collapsible(false);
        let window = if empty { window.id(egui::Id::new("report_empty")).resizable(false) } else { window.id(egui::Id::new("report")).default_size([1000.0, 520.0]) };
        window.show(ctx, |ui| {
            ui.label(&report.summary);
            if !empty { ui.label(t("Seules les lignes cochées seront appliquées. Survolez une ligne pour l'explication. Rien n'est supprimé.")); }
            if empty { ui.set_min_width(520.0); bottom_right(ui, |ui| { close = close_button(ui); }); return; }
            ui.horizontal(|ui| {
                apply = big(ui, !busy, ic("✔", "Appliquer les lignes cochées"));
                close = close_button(ui);
            });
            ui.separator();
            let root = report.root.clone();
            let short = |p: &Path| p.strip_prefix(&root).unwrap_or(p).display().to_string();
            let dest = |r: &analyse::Proposal| if r.dest.as_os_str().is_empty() || r.dest == r.src { String::new() } else { short(&r.dest) };
            // On trie l'affichage seulement : l'ordre d'application des lignes ne change pas.
            let mut order: Vec<usize> = (0..report.rows.len()).collect();
            if let Some((column, asc)) = *sort {
                order.sort_by_cached_key(|&i| {
                    let r = &report.rows[i];
                    crate::api::natural_key(&match column { 0 => t(r.kind).to_string(), 1 => short(&r.src), _ => dest(r) })
                });
                if !asc { order.reverse(); }
            }
            egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
                let mut table = TableBuilder::new(ui).max_scroll_height(f32::INFINITY).striped(true).resizable(true).cell_layout(egui::Layout::left_to_right(egui::Align::Center));
                for width in [28.0, 170.0, 420.0, 420.0, 130.0] { table = table.column(Column::initial(width).at_least(24.0).clip(true)); }
                table.header(24.0, |mut header| {
                    header.col(|_| {});
                    for (i, name) in ["Proposition", "Nom de fichier", "Destination"].into_iter().enumerate() {
                        let sorted = sort.and_then(|(c, asc)| (c == i).then_some(asc));
                        let cell = header.col(|ui| {
                            ui.add(egui::Label::new(egui::RichText::new(t(name)).strong()).selectable(false));
                            crate::view::arrows(ui, sorted);
                        }).1;
                        if cell.interact(egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            *sort = Some((i, sorted != Some(true)));
                        }
                    }
                    header.col(|_| {});
                })
                .body(|body| {
                    body.rows(22.0, order.len(), |mut line| {
                        let i = order[line.index()];
                        let r = &mut report.rows[i];
                        line.col(|ui| { ui.add_enabled(r.actionable, egui::Checkbox::new(&mut r.checked, "")); });
                        line.col(|ui| { ui.label(t(r.kind)).on_hover_text(&r.why); });
                        line.col(|ui| { ui.label(short(&r.src)).on_hover_text(&r.why); });
                        line.col(|ui| { ui.label(dest(r)).on_hover_text(&r.why); });
                        line.col(|ui| { if r.orphan.is_some() && ui.button(ic("✏", "Modifier le titre…")).clicked() { edit = Some(i); } });
                    });
                });
            });
        });
        close |= !open;
        if let Some(i) = edit {
            let stem = report.rows[i].src.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            self.ui.title = Some((i, stem, String::new()));
        }
        if let Some((i, title, sub)) = self.ui.title.as_mut() {
            let (mut ok, mut cancel) = (false, false);
            let mut open = true;
            egui::Window::new(t("Titre de la vidéo")).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).open(&mut open).collapsible(false).show(ctx, |ui| {
                ui.label(t("Titre :"));
                ui.add(egui::TextEdit::singleline(title).desired_width(450.0));
                ui.label(t("Sous-dossier (facultatif, niveaux séparés par « \\ ») :"));
                ui.add(egui::TextEdit::singleline(sub).desired_width(450.0));
                ui.horizontal(|ui| { ok = big(ui, true, "OK"); cancel = cancel_button(ui); });
            });
            cancel |= !open;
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

    fn delete_window(&mut self, ctx: &egui::Context) {
        let Some(path) = ctx.data(|d| d.get_temp::<PathBuf>(actions::delete_id())) else { return };
        let (mut bin, mut forever, mut no) = (false, false, false);
        let mut open = true;
        let has_subtitles = convert::subtitle_of(&path).is_some();
        let id = egui::Id::new("delete_subtitles");
        let mut subtitles = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(true);
        egui::Window::new(t("Supprimer la vidéo ?")).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.set_min_width(560.0);
            ui.label(path.display().to_string());
            if has_subtitles {
                ui.radio_value(&mut subtitles, true, t("Supprimer la vidéo et ses sous-titres"));
                ui.radio_value(&mut subtitles, false, t("Supprimer uniquement la vidéo"));
            }
            delete_help(ui);
            bottom_right(ui, |ui| {
                no = cancel_button(ui);
                forever = danger(ui, self.busy.is_none(), ic("✖", "Supprimer définitivement"));
                bin = big(ui, self.busy.is_none(), ic("🗑", "Mettre à la corbeille"));
            });
        });
        ctx.data_mut(|d| d.insert_temp(id, subtitles));
        if !(bin || forever || no || !open) { return; }
        ctx.data_mut(|d| { d.remove::<PathBuf>(actions::delete_id()); d.remove::<bool>(id); });
        if !(bin || forever) { return; }
        self.status = if actions::delete(std::slice::from_ref(&path), true, has_subtitles && subtitles, forever, &self.s.dossier) == 0 {
            self.flagged.retain(|x| x.1 != path);
            tf(if forever { "Vidéo supprimée : {0}" } else { "Vidéo mise à la corbeille : {0}" }, &[&path.display()])
        } else { tf("Suppression impossible : {0}", &[&path.display()]) };
        self.index = present::scan(&self.s.dossier);
        self.refresh();
    }

    /// Sans bloquer l'application.
    pub(crate) fn check_update(&mut self, asked: bool) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        thread::spawn(move || { let _ = tx.send(Msg::Update(update::check(), asked)); ctx.request_repaint(); });
    }

    fn update_window(&mut self, ctx: &egui::Context) {
        let Some(release) = self.ui.update.clone() else { return };
        let (mut yes, mut no, mut open_flag) = (false, false, true);
        egui::Window::new(t("Mise à jour")).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).open(&mut open_flag).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(tf("La version {0} est disponible (vous avez la {1}).", &[&release.version, &crate::VERSION]));
            bottom_right(ui, |ui| {
                no = cancel_button(ui);
                yes = big(ui, self.busy.is_none(), ic("⬇", "Installer et redémarrer"));
            });
        });
        if !(yes || no || !open_flag) { return; }
        self.ui.update = None;
        if !yes { return; }
        self.status = t("Téléchargement de la mise à jour…").into();
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        thread::spawn(move || { let _ = tx.send(Msg::Updated(update::install(&release))); ctx.request_repaint(); });
    }

    fn feedback_window(&mut self, ctx: &egui::Context) {
        let Some((idea, text)) = self.ui.feedback.as_mut() else { return };
        let (mut github, mut close, mut open_flag) = (false, false, true);
        egui::Window::new(t("Bug ou amélioration")).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).open(&mut open_flag).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.radio_value(idea, false, t("Signaler un bug"));
                ui.radio_value(idea, true, t("Proposer une amélioration"));
            });
            ui.label(t("Votre message :"));
            ui.add(egui::TextEdit::multiline(text).desired_width(600.0).desired_rows(8));
            ui.label(egui::RichText::new(t("Votre message sera envoyé sur la page GitHub du projet (un compte GitHub est nécessaire).")).weak());
            bottom_right(ui, |ui| {
                let ready = !text.trim().is_empty();
                close = close_button(ui);
                github = big(ui, ready, ic("🌐", "Ouvrir sur GitHub"));
            });
        });
        if github { actions::feedback(*idea, text); }
        if github || close || !open_flag { self.ui.feedback = None; }
    }

    fn many_window(&mut self, ctx: &egui::Context) {
        if ctx.data(|d| d.get_temp::<bool>(actions::many_id())).is_some() {
            ctx.data_mut(|d| d.remove::<bool>(actions::many_id()));
            // Seulement les lignes cochées, affichées et présentes sur le disque.
            let files: Vec<PathBuf> = self.rows.iter().filter(|r| r.checked && matches(&r.m.title, &self.ui.filter))
                .filter_map(|r| r.found.clone()).collect();
            if files.is_empty() { self.status = t("Aucune vidéo cochée n'est présente sur le disque.").into(); }
            else { self.ui.many = Some((files, 0)); }
        }
        let Some((files, mode)) = self.ui.many.as_mut() else { return };
        let (mut bin, mut forever, mut no, mut open_flag) = (false, false, false, true);
        egui::Window::new(t("Supprimer les fichiers cochés")).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).open(&mut open_flag).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.set_min_width(560.0);
            ui.radio_value(mode, 0, t("Vidéos et sous-titres"));
            ui.radio_value(mode, 1, t("Vidéos seules (garder les sous-titres)"));
            ui.radio_value(mode, 2, t("Sous-titres seuls (garder les vidéos)"));
            let mut list = Vec::new();
            for p in files.iter() {
                if *mode != 2 { list.push(p.clone()); }
                if *mode != 1 { list.extend(["srt", "vtt"].iter().map(|x| p.with_extension(x)).filter(|x| x.is_file())); }
            }
            let size: u64 = list.iter().filter_map(|p| p.metadata().ok()).map(|m| m.len()).sum();
            ui.strong(tf("{0} fichier(s), {1} Mo", &[&list.len(), &format!("{:.1}", size as f64 / 1048576.0)]));
            egui::ScrollArea::vertical().max_height(300.0).min_scrolled_height(300.0).show(ui, |ui| {
                for p in &list { ui.label(p.file_name().unwrap_or_default().to_string_lossy()); }
            });
            delete_help(ui);
            bottom_right(ui, |ui| {
                let ready = self.busy.is_none() && !list.is_empty();
                no = cancel_button(ui);
                forever = danger(ui, ready, ic("✖", "Supprimer définitivement"));
                bin = big(ui, ready, ic("🗑", "Mettre à la corbeille"));
            });
        });
        if !(bin || forever || no || !open_flag) { return; }
        let Some((files, mode)) = self.ui.many.take() else { return };
        if !(bin || forever) { return; }
        let left = actions::delete(&files, mode != 2, mode != 1, forever, &self.s.dossier);
        self.status = if left == 0 { t("Fichiers supprimés.").into() } else { tf("{0} fichier(s) n'ont pas pu être supprimés.", &[&left]) };
        self.reread();
    }

    /// Ouverture des sous-titres et outil de conversion.
    fn subtitle_windows(&mut self, ctx: &egui::Context) {
        if let Some(file) = ctx.data(|d| d.get_temp::<PathBuf>(actions::edit_id())) {
            ctx.data_mut(|d| d.remove::<PathBuf>(actions::edit_id()));
            convert::edit(&self.s, &file);
        }
        if let Some(file) = ctx.data(|d| d.get_temp::<PathBuf>(actions::convert_id())) {
            ctx.data_mut(|d| d.remove::<PathBuf>(actions::convert_id()));
            self.ui.convert = Some((file.display().to_string(), true, true, String::new()));
        }
        let folder = self.s.dossier.clone();
        let Some((file, word, clean, message)) = self.ui.convert.as_mut() else { return };
        let (mut go, mut close, mut open_flag) = (false, false, true);
        egui::Window::new(t("Convertir des sous-titres")).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).open(&mut open_flag).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(t("Fichier de sous-titres (.srt ou .vtt) :"));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(file).desired_width(560.0));
                if big(ui, true, ic("📂", "Parcourir…")) {
                    let mut d = rfd::FileDialog::new().add_filter("srt, vtt", &["srt", "vtt"]);
                    let parent = Path::new(file.as_str()).parent().filter(|p| p.is_dir()).map_or(PathBuf::from(&folder), Path::to_path_buf);
                    if parent.is_dir() { d = d.set_directory(parent); }
                    if let Some(p) = d.pick_file() { *file = p.display().to_string(); message.clear(); }
                }
            });
            ui.horizontal(|ui| {
                ui.label(t("Format :"));
                ui.radio_value(word, true, "Word (.docx)");
                ui.radio_value(word, false, "PDF");
            });
            ui.checkbox(clean, t("Retirer les minutages"));
            if !message.is_empty() { ui.label(message.as_str()); }
            ui.horizontal(|ui| {
                go = big(ui, Path::new(file.as_str()).is_file(), ic("🔄", "Convertir"));
                close = close_button(ui);
            });
        });
        if go {
            match convert::convert(Path::new(file.as_str()), *word, !*clean) {
                Ok(dest) => { *message = tf("Document créé : {0}", &[&dest.display()]); open(&dest); }
                Err(e) => *message = tf("Conversion impossible : {0}", &[&e]),
            }
        }
        if close || !open_flag { self.ui.convert = None; }
    }

    fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some((_, text)) = &self.ui.confirm else { return };
        let (mut yes, mut no) = (false, false);
        let mut open = true;
        egui::Window::new(t("Lancer le téléchargement ?")).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).open(&mut open).collapsible(false).show(ctx, |ui| {
            ui.label(text);
            ui.horizontal(|ui| { ui.add_enabled_ui(self.busy.is_none(), |ui| yes = theme::icon_button(ui, theme::Icon::Download, t("Télécharger"), true).clicked()); no = cancel_button(ui); });
        });
        no |= !open;
        if yes { if let Some((jobs, _)) = self.ui.confirm.take() { self.run_jobs(jobs); } }
        if no { self.ui.confirm = None; self.status = t("Téléchargement non lancé.").into(); }
    }

    fn news_windows(&mut self, ctx: &egui::Context) {
        if self.ui.ask_news {
            let (mut yes, mut no, mut never) = (false, false, false);
            let mut open = true;
            egui::Window::new(t("Nouvelles vidéos")).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).open(&mut open).collapsible(false).show(ctx, |ui| {
                ui.set_min_width(440.0);
                ui.label(t("Rechercher les nouvelles vidéos et les vidéos mises à jour sur jw.org ?"));
                ui.horizontal(|ui| {
                    yes = big(ui, true, ic("✔", "Oui"));
                    no = big(ui, true, ic("✖", "Non"));
                    never = big(ui, true, ic("🔕", "Ne plus demander"));
                });
            });
            no |= !open;
            if never { self.s.scan_demarrage = "jamais".into(); let _ = self.s.save(); }
            if yes || no || never { self.ui.ask_news = false; }
            if yes && self.busy.is_none() { self.start_news(true); }
        }
        let Some(news) = self.ui.news.as_mut() else { return };
        let (mut show, mut close) = (false, false);
        let mut open = true;
        let cutoff = days_ago(news.days);
        let shown: Vec<usize> = (0..news.list.len()).filter(|&i| news.list[i].0.published.get(..10).map_or(false, |d| d >= cutoff.as_str())).collect();
        egui::Window::new(t("Nouvelles vidéos")).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).id(egui::Id::new("news_result")).open(&mut open).collapsible(false).default_size([900.0, 520.0]).show(ctx, |ui| {
            ui.label(tf("Vidéos de votre dossier mises à jour sur jw.org : {0}.", &[&news.changed]));
            if news.since_visit > 0 { ui.label(tf("Apparues sur jw.org depuis votre dernière visite : {0}.", &[&news.since_visit])); }
            // Filtres de période, d'après la date de publication sur jw.org.
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(t("Publiées depuis :")).strong());
                for (days, name) in [(1, "Dernier jour"), (7, "7 derniers jours"), (15, "15 derniers jours"), (30, "30 derniers jours")] {
                    ui.selectable_value(&mut news.days, days, t(name));
                }
            });
            ui.label(egui::RichText::new(if shown.is_empty() { t("Aucune vidéo publiée sur cette période.").to_string() } else { tf("{0} vidéo(s) publiée(s) sur cette période.", &[&shown.len()]) }).strong());
            let height = (ui.ctx().screen_rect().height() - 330.0).max(160.0);
            egui::ScrollArea::horizontal().auto_shrink([false, true]).show(ui, |ui| {
                ui.style_mut().interaction.selectable_labels = false;
                let mut table = TableBuilder::new(ui).max_scroll_height(height).min_scrolled_height(height).striped(true).resizable(true)
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center));
                for width in [100.0, 460.0, 300.0] { table = table.column(Column::initial(width).at_least(60.0).clip(true)); }
                table.header(24.0, |mut header| {
                    for name in ["Publiée le", "Titre", "Catégorie"] { header.col(|ui| { ui.add(egui::Label::new(egui::RichText::new(t(name)).strong()).selectable(false)); }); }
                }).body(|body| {
                    body.rows(20.0, shown.len(), |mut line| {
                        let (m, path) = &news.list[shown[line.index()]];
                        let p = &m.published;
                        line.col(|ui| { if let (Some(y), Some(mo), Some(d)) = (p.get(0..4), p.get(5..7), p.get(8..10)) { ui.label(format!("{d}/{mo}/{y}")); } });
                        line.col(|ui| { ui.label(&m.title); });
                        line.col(|ui| { ui.label(path.join(", ")); });
                    });
                });
            });
            ui.separator();
            bottom_right(ui, |ui| { close = close_button(ui); show = big(ui, !shown.is_empty(), ic("👁", "Les afficher dans la liste")); });
        });
        close |= !open;
        if show {
            if let Some(news) = self.ui.news.take() {
                let cutoff = days_ago(news.days);
                let list: Videos = news.list.into_iter().filter(|v| v.0.published.get(..10).map_or(false, |d| d >= cutoff.as_str())).collect();
                let msg = tf("Nouveautés publiées sur jw.org : {0} vidéo(s).", &[&list.len()]);
                self.show_list(list, msg, false);
            }
        }
        if close { self.ui.news = None; }
    }

    fn notice_window(&mut self, ctx: &egui::Context) {
        let Some((title, text)) = &self.ui.notice else { return };
        let mut ok = false;
        let mut open = true;
        egui::Window::new(*title).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).id(egui::Id::new("notice")).open(&mut open).collapsible(false).show(ctx, |ui| {
            ui.set_min_width(380.0);
            ui.label(text);
            bottom_right(ui, |ui| { ok = close_button(ui); });
        });
        if ok || !open { self.ui.notice = None; }
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.ui.settings { return; }
        let (mut open_flag, mut save, mut cancel) = (true, false, false);
        let height = ctx.screen_rect().height() - 120.0;
        egui::Window::new(format!("{} - Paramètres", crate::APP_NAME)).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).id(egui::Id::new("settings"))
            .open(&mut open_flag).collapsible(false).default_width(860.0).show(ctx, |ui| {
            let page = self.ui.page;
            let s = &mut self.s;
            egui::ScrollArea::vertical().max_height(height).show(ui, |ui| {
                if page == 0 { section(ui, t("Téléchargement"), |ui| {
                    ui.horizontal(|ui| {
                        ui.label(t("Dossier racine :"));
                        ui.add(egui::TextEdit::singleline(&mut s.dossier).desired_width(560.0));
                        if ui.button(ic("📂", "Parcourir…")).clicked() { browse(&mut s.dossier, t("Dossier racine où enregistrer toutes les vidéos")); }
                    });
                    ui.horizontal(|ui| {
                        ui.label(t("Qualité :"));
                        egui::ComboBox::from_id_salt("s_quality").selected_text(if s.qualite == "Meilleure dispo" { t("Meilleure dispo").to_string() } else { s.qualite.clone() }).show_ui(ui, |ui| {
                            for q in crate::QUALITIES { ui.selectable_value(&mut s.qualite, q.to_string(), t(q)); }
                        });
                        ui.checkbox(&mut s.sous_titres, t("Sous-titres incrustés (si jw.org les propose)"));
                    });
                    ui.horizontal(|ui| {
                        ui.label(t("Rangement :"));
                        let current = LAYOUTS.iter().find(|l| l.0 == s.rangement).map_or("", |l| t(l.1));
                        egui::ComboBox::from_id_salt("s_layout").selected_text(current).width(430.0).show_ui(ui, |ui| {
                            for (key, name) in LAYOUTS { ui.selectable_value(&mut s.rangement, key.to_string(), t(name)); }
                        });
                    });
                    if s.rangement == "modele" {
                        ui.horizontal(|ui| {
                            ui.label(t("Modèle :"));
                            ui.add(egui::TextEdit::singleline(&mut s.modele_dossier).desired_width(500.0));
                        });
                        hint(ui, t("Balises : {Catégorie} {Sous-catégorie} {Année} {Langue}. « \\ » crée un sous-dossier dans le dossier."));
                    }
                    s.sous_dossier = s.rangement != "racine";
                    let path = ["JW Télédiffusion".to_string(), "Émissions mensuelles".to_string()];
                    let example = s.lang_root().join(names::target_dir(&path, s, "2024-01-01"));
                    ui.colored_label(egui::Color32::from_rgb(31, 58, 95), tf("Exemple : {0}", &[&example.display()]));
                    hint(ui, t("L'outil cherche les vidéos déjà téléchargées dans le dossier racine et tous ses sous-dossiers (sauf « _Doublons », « _Retirées de jw.org », « _Non reconnues », « _Remplacées »). Après un changement de rangement, « Analyser le dossier racine » propose de déplacer les vidéos."));
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut s.sous_titres_fichier, t("Télécharger aussi les sous-titres dans un fichier séparé (même nom que la vidéo)"));
                        egui::ComboBox::from_id_salt("s_format").selected_text(format!(".{}", s.format_sous_titres)).width(70.0).show_ui(ui, |ui| {
                            for f in ["srt", "vtt"] { ui.selectable_value(&mut s.format_sous_titres, f.to_string(), format!(".{f}")); }
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label(t("Éditeur de sous-titres :"));
                        let found = convert::editors();
                        let current = if s.editeur.is_empty() { found.first().map_or(String::new(), |e| e.0.to_string()) }
                            else { found.iter().find(|e| e.1 == Path::new(&s.editeur)).map_or(s.editeur.clone(), |e| e.0.to_string()) };
                        egui::ComboBox::from_id_salt("s_editor").selected_text(current).width(300.0).show_ui(ui, |ui| {
                            for (name, path) in &found { ui.selectable_value(&mut s.editeur, path.display().to_string(), *name); }
                        });
                        if big(ui, true, ic("📂", "Parcourir…")) {
                            if let Some(p) = rfd::FileDialog::new().add_filter("exe", &["exe"]).pick_file() { s.editeur = p.display().to_string(); }
                        }
                    });
                    ui.checkbox(&mut s.audiodescription, t("Inclure la catégorie « Audiodescription » (dans la colonne Catégories, « Tout cocher » et les téléchargements)"));
                    ui.horizontal(|ui| {
                        ui.label(t("Téléchargements simultanés :"));
                        ui.add(egui::DragValue::new(&mut s.simultanes).range(1..=4));
                        ui.add_space(20.0);
                        ui.checkbox(&mut s.limite_vitesse, t("Limiter la vitesse à"));
                        ui.add(egui::DragValue::new(&mut s.vitesse_max).range(0.5..=100.0).speed(0.5));
                        ui.label(t("Mo/s au total"));
                    });
                    ui.checkbox(&mut s.maj, t("Au démarrage, rechercher une nouvelle version de l'application"));
                    ui.checkbox(&mut s.nouveautes, t("Au démarrage, signaler les nouvelles vidéos de jw.org depuis la dernière visite"));
                    ui.horizontal(|ui| {
                        ui.label(t("Au démarrage, rechercher sur jw.org :"));
                        let choices = [("demander", t("Toujours demander")), ("toujours", t("Toujours")), ("jamais", t("Jamais"))];
                        let current = choices.iter().find(|c| c.0 == s.scan_demarrage).map_or("", |c| t(c.1));
                        egui::ComboBox::from_id_salt("s_scan").selected_text(current).show_ui(ui, |ui| {
                            for (k, n) in choices { ui.selectable_value(&mut s.scan_demarrage, k.to_string(), t(n)); }
                        });
                    });
                }); }
                if page == 2 { section(ui, t("Journal"), |ui| {
                    ui.checkbox(&mut s.journal, t("Tenir un journal des opérations"));
                    hint(ui, t("Le journal note chaque téléchargement, sous-titre, déplacement et erreur, avec la date, le titre, le fichier, la taille, la langue et le lien."));
                    ui.add_enabled_ui(s.journal, |ui| {
                        ui.label(t("Format du journal :"));
                        for (key, name) in [("csv", "CSV : tableau à ouvrir dans Excel"), ("txt", "Texte (.txt) : une ligne lisible par opération"), ("html", "Page web (.html) : tableau à ouvrir dans le navigateur")] {
                            ui.radio_value(&mut s.journal_format, key.to_string(), t(name));
                        }
                    });
                    hint(ui, t("Le journal est enregistré dans le dossier racine. Changer de format commence un nouveau fichier ; l'ancien est gardé."));
                }); }
                if page == 1 { section(ui, "Renommage des fichiers", |ui| {
                    for (key, name) in [
                        ("SupprExclam", "Supprimer les points d'exclamation « ! »"),
                        ("DeuxPointsVirgule", "Remplacer les deux-points par une virgule : « Jésus : sa vie » -> « Jésus, sa vie » (sinon par un tiret)"),
                        ("QuestionVirgule", "Remplacer un point d'interrogation suivi d'un texte par une virgule : « Évolution ou conception ? La peau du requin » -> « Évolution ou conception, La peau du requin »"),
                        ("CodeOrigine", "Ajouter le nom d'origine jw.org entre parenthèses, ex. « (jwb-142_F_04_r720P) »"),
                        ("SupprGuillemets", "Supprimer les guillemets « » et “ ”"),
                        ("EspacesNormaux", "Remplacer les espaces insécables (devant « : », « ? », « ! ») par des espaces normaux"),
                    ] {
                        let mut v = s.regles.get(key).copied().unwrap_or(key != "SupprGuillemets");
                        if ui.checkbox(&mut v, t(name)).changed() { s.regles.insert(key.to_string(), v); }
                    }
                    hint(ui, t("Toujours appliqué, car Windows refuse ces caractères : « ? » supprimé ; « / » et « \\ » remplacés par « - » ; * < > | \" remplacés par un espace. Les accents, apostrophes et virgules sont gardés."));
                    ui.label(t("Aperçu (vous pouvez modifier le titre d'exemple) :"));
                    ui.add(egui::TextEdit::singleline(&mut self.ui.sample).desired_width(800.0));
                    let code = if s.regles.get("CodeOrigine").copied().unwrap_or(true) { " (jwb-142_F_04_r720P)" } else { "" };
                    ui.strong(format!("{}{code}.mp4", names::safe_name(&self.ui.sample, &s.regles)));
                    ui.colored_label(egui::Color32::from_rgb(120, 60, 0), t("Ce qu'implique un changement de règle :\n• Les règles s'appliquent aux prochains téléchargements. Les fichiers déjà présents gardent leur nom actuel.\n• Tant que le nom d'origine fait partie des noms, ces fichiers restent reconnus : rien n'est retéléchargé.\n• Après un changement, cliquez sur « Analyser le dossier racine » : rien n'est modifié sans votre accord."));
                }); }
            });
            ui.separator();
            ui.horizontal(|ui| {
                if big(ui, true, ic("🔄", "Règles par défaut")) { s.regles.clear(); }
                ui.add_space(30.0);
                save = big(ui, true, format!("💾  {}", t("Enregistrer")));
                cancel = cancel_button(ui);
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
            t("Règles de nommage ou rangement modifiés. Cliquez sur « Analyser le dossier racine » pour renommer ou déplacer les vidéos déjà présentes.").into()
        } else { t("Paramètres enregistrés.").into() };
    }

    fn links_window(&mut self, ctx: &egui::Context) {
        let Some(text) = self.ui.links.as_mut() else { return };
        let (mut show, mut close) = (false, false);
        let mut open = true;
        let screen = ctx.screen_rect().size();
        let (width, height) = ((screen.x * 0.9 - 40.0).max(600.0), (screen.y * 0.45).max(220.0));
        egui::Window::new(t("Télécharger un lien jw.org")).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).open(&mut open).collapsible(false).resizable(true).default_width(width).min_width(500.0).show(ctx, |ui| {
            ui.set_min_width(width - 30.0);
            ui.label(t("Collez un ou plusieurs liens de vidéos ou de catégories (un par ligne)."));
            egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink([false, false]).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(text).desired_width(f32::INFINITY).desired_rows((height / 18.0) as usize));
            });
            let (v, c) = parse_links(text);
            let found = v.len() + c.len() + page_links(text).len();
            ui.label(tf("{0} lien(s) reconnu(s).", &[&found]));
            bottom_right(ui, |ui| { close = close_button(ui); show = big(ui, found > 0, ic("👁", "Afficher")); });
        });
        close |= !open;
        if show && self.busy.is_none() { if let Some(t) = self.ui.links.take() { self.open_links(&t); } }
        if close { self.ui.links = None; }
    }

    fn export_window(&mut self, ctx: &egui::Context) {
        let Some((mut source, mut filter, mut retired, mut unknown)) = self.ui.export else { return };
        let (mut go, mut close) = (false, false);
        let mut open = true;
        egui::Window::new(t("Exporter une liste")).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).open(&mut open).collapsible(false).show(ctx, |ui| {
            ui.label(t("Quelles vidéos ?"));
            ui.radio_value(&mut source, Source::Shown, tf("Les vidéos affichées dans la liste ({0})", &[&self.rows.len()]));
            ui.radio_value(&mut source, Source::Checked, t("Les vidéos cochées"));
            ui.radio_value(&mut source, Source::All, t("Tout le catalogue jw.org"));
            ui.radio_value(&mut source, Source::Folder, t("Les vidéos présentes dans le dossier racine"));
            ui.radio_value(&mut source, Source::Orphans, t("Les vidéos retirées de jw.org ou non reconnues"));
            if source == Source::Orphans {
                ui.horizontal(|ui| { ui.checkbox(&mut retired, t("Retirées")); ui.checkbox(&mut unknown, t("Non reconnues")); });
            }
            ui.separator();
            ui.add_enabled_ui(!matches!(source, Source::Folder | Source::Orphans), |ui| {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut filter, Filter::All, t("Toutes"));
                    ui.radio_value(&mut filter, Filter::Present, t("Présentes"));
                    ui.radio_value(&mut filter, Filter::Todo, t("À télécharger"));
                });
            });
            ui.separator();
            ui.checkbox(&mut self.s.export_groupe, t("Grouper par catégorie"));
            ui.horizontal(|ui| {
                ui.label(t("Format :"));
                ui.radio_value(&mut self.s.export_format, "pdf".to_string(), "PDF");
                ui.radio_value(&mut self.s.export_format, "xlsx".to_string(), "Excel (.xlsx)");
            });
            ui.label(t("Dossier des exports (par défaut, le dossier racine) :"));
            ui.horizontal(|ui| {
                let mut shown = if self.s.export_dossier.trim().is_empty() { self.s.dossier.clone() } else { self.s.export_dossier.clone() };
                if ui.add(egui::TextEdit::singleline(&mut shown).desired_width(420.0)).changed() { self.s.export_dossier = shown.clone(); }
                if ui.button(ic("📂", "Parcourir…")).clicked() { browse(&mut shown, t("Dossier des exports")); self.s.export_dossier = shown; }
                if self.s.export_dossier == self.s.dossier { self.s.export_dossier.clear(); }
            });
            ui.checkbox(&mut self.s.ouvrir_export, t("Ouvrir le fichier après l'export"));
            ui.collapsing(t("Contenu du PDF"), |ui| {
                ui.checkbox(&mut self.s.pdf_titre, t("Titre"));
                ui.add(egui::TextEdit::singleline(&mut self.s.pdf_titre_texte).desired_width(350.0));
                ui.checkbox(&mut self.s.pdf_date, t("Date"));
                ui.checkbox(&mut self.s.pdf_racine, t("Dossier racine"));
                ui.checkbox(&mut self.s.pdf_resume, t("Résumé"));
                ui.checkbox(&mut self.s.pdf_sommaire, t("Sommaire"));
            });
            ui.horizontal(|ui| { go = big(ui, true, ic("📤", "Exporter")); close = close_button(ui); });
        });
        close |= !open;
        self.ui.export = Some((source, filter, retired, unknown));
        if go && self.busy.is_none() { self.ui.export = None; let _ = self.s.save(); self.start_export(source, filter, retired, unknown); }
        if close { self.ui.export = None; }
    }

    pub(crate) fn path_of_current(&self) -> Vec<String> { plan::two(&names_of(&self.roots, &self.current)) }

    pub(crate) fn whole_checked(&mut self) -> bool { find(&mut self.roots, &self.rows_key).map_or(false, |n| n.checked) }

}

/// Explication des deux façons de supprimer, avec un avertissement en rouge pour la définitive.
fn delete_help(ui: &mut egui::Ui) {
    ui.add_space(4.0);
    ui.group(|ui| {
        ui.set_width(ui.available_width());
        ui.strong(t("Mettre à la corbeille"));
        ui.label(t("Les fichiers vont dans la corbeille : vous pouvez les récupérer. Si votre dossier est dans Box, Box les garde aussi dans sa propre corbeille. Un fichier restauré est rangé dans « _Restaurés après suppression »."));
    });
    ui.group(|ui| {
        ui.set_width(ui.available_width());
        ui.strong(t("Supprimer définitivement"));
        ui.label(t("Les fichiers sont effacés tout de suite."));
        ui.label(egui::RichText::new(t("⚠ Impossible à annuler : les fichiers ne pourront plus être récupérés.")).color(egui::Color32::from_rgb(200, 0, 0)).strong());
    });
}

/// Bouton de suppression définitive, en rouge.
fn danger(ui: &mut egui::Ui, enabled: bool, text: impl Into<String>) -> bool {
    let label = egui::RichText::new(text.into()).size(15.0).color(egui::Color32::WHITE);
    ui.add_enabled(enabled, egui::Button::new(label).fill(egui::Color32::from_rgb(190, 20, 20)).min_size(egui::vec2(90.0, 36.0))).clicked()
}

/// Zone de lecture de taille fixe, qui suit seulement celle de l'application.
fn reader(ui: &mut egui::Ui) -> egui::ScrollArea {
    let screen = ui.ctx().screen_rect().size();
    ui.set_width((screen.x - 120.0).clamp(400.0, 900.0));
    ui.style_mut().text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(15.0));
    let height = (screen.y - 220.0).max(200.0);
    egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink([false, false])
}

/// Boutons des fenêtres, à la taille de ceux de la barre principale.
fn big(ui: &mut egui::Ui, enabled: bool, text: impl Into<String>) -> bool {
    let label = egui::RichText::new(text.into()).size(15.0);
    ui.add_enabled(enabled, egui::Button::new(label).min_size(egui::vec2(90.0, 36.0))).clicked()
}
/// Boutons en bas à droite, côte à côte : le premier ajouté est le plus à droite (« Fermer » ou « Annuler »).
fn bottom_right(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(6.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
}
fn close_button(ui: &mut egui::Ui) -> bool { big(ui, true, format!("✖  {}", t("Fermer"))) }
fn cancel_button(ui: &mut egui::Ui) -> bool { big(ui, true, format!("✖  {}", t("Annuler"))) }

#[cfg(test)]
mod tests {
    #[test]
    fn links() {
        let (v, c) = super::parse_links("https://www.jw.org/finder?wtlocale=F&lank=pub-thv_F_1_VIDEO https://www.jw.org/fr/bibliotheque/videos/#fr/categories/ChildrenSongs");
        assert_eq!(v, ["pub-thv_1_VIDEO"]);
        assert_eq!(c, ["ChildrenSongs"]);
    }
}
