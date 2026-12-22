//! Étapes 5 à 7 : vérification, nouveautés, recherche, liens, exports, paramètres, historique.
use crate::i18n::{t, tf};
use crate::{analyse, api::{self, Media}, catalog::{self, Catalog}, download, export::{self, Filter, Source}, find, names, names_of, picks_of, plan, present, set_checked, theme, i18n, actions, convert, update,
            settings::Settings, verify, App, Msg};
use crate::icons::{Icon, Kind};
use eframe::egui;
use egui_extras::{Column, TableBuilder};
use std::{collections::HashSet, path::{Path, PathBuf}, sync::{atomic::AtomicBool, mpsc, Arc, Mutex}, thread};

pub type Videos = Vec<(Media, Vec<String>)>;

/// Fenêtre « Nouvelles vidéos » : les vidéos des 30 derniers jours, filtrées par période.
pub(crate) struct News { list: Videos, days: i64, changed: usize, since_visit: usize, updated_only: bool }

/// Date et heure locales (jour, mois, année, heures, minutes, secondes). Sans Windows : en UTC.
fn local_now() -> (u32, u32, u32, u32, u32, u32) {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTime { year: u16, month: u16, day_of_week: u16, day: u16, hour: u16, minute: u16, second: u16, millis: u16 }
        extern "system" { fn GetLocalTime(t: *mut SystemTime); }
        let mut t = SystemTime { year: 0, month: 0, day_of_week: 0, day: 0, hour: 0, minute: 0, second: 0, millis: 0 };
        unsafe { GetLocalTime(&mut t) };
        return (t.day as u32, t.month as u32, t.year as u32, t.hour as u32, t.minute as u32, t.second as u32);
    }
    #[cfg(not(windows))]
    {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let d = ymd(secs / 86400);
        let n = |a: usize, b: usize| d[a..b].parse::<u32>().unwrap_or(0);
        let day_secs = (secs % 86400) as u32;
        (n(8, 10), n(5, 7), n(0, 4), day_secs / 3600, day_secs % 3600 / 60, day_secs % 60)
    }
}

/// Heure actuelle « HH:MM:SS ».
pub(crate) fn clock() -> String { let n = local_now(); format!("{:02}:{:02}:{:02}", n.3, n.4, n.5) }

/// Date et heure actuelles « AAAA-MM-JJ HH:MM:SS », comme dans le journal.
fn stamp() -> String { let n = local_now(); format!("{}-{:02}-{:02} {:02}:{:02}:{:02}", n.2, n.1, n.0, n.3, n.4, n.5) }

/// Date (AAAA-MM-JJ, UTC) d'il y a `n` jours.
fn days_ago(n: i64) -> String {
    ymd(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) / 86400 - n)
}

/// « JJ/MM/AAAA » (UTC) d'une date de fichier ; vide si elle est inconnue.
pub(crate) fn dmy(t: Option<std::time::SystemTime>) -> String {
    let Some(secs) = t.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64) else { return String::new() };
    let d = ymd(secs / 86400);
    format!("{}/{}/{}", &d[8..10], &d[5..7], &d[..4])
}

/// Date « AAAA-MM-JJ » d'un nombre de jours depuis 1970.
fn ymd(now: i64) -> String {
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
    pub(crate) confirm: Option<(Vec<download::Job>, String)>,
    pub ask_news: bool,
    pub(crate) news: Option<News>,
    /// La recherche de nouveautés vient du démarrage de l'application.
    pub(crate) news_startup: bool,
    pub(crate) settings: bool,
    pub(crate) page: u8, // onglet des Paramètres (voir TABS)
    pub(crate) manual: bool,
    pub(crate) submenu: u32,
    pub(crate) about: bool,
    /// Suppression groupée : (vidéos, 0 tout / 1 vidéos / 2 sous-titres)
    pub(crate) many: Option<(Vec<PathBuf>, u8)>,
    pub(crate) update: Option<update::Release>,
    /// (amélioration plutôt que bug, message)
    pub(crate) feedback: Option<(bool, String)>,
    pub(crate) backup: Option<Settings>,
    pub(crate) sample: String,
    pub(crate) notice: Option<(&'static str, String)>,
    pub(crate) links: Option<String>,
    pub(crate) history: bool,
    pub(crate) report_sort: Option<(usize, bool)>,
    /// Fenêtre des propositions ouverte (elle ne s'ouvre que sur demande, depuis la fenêtre Activité).
    pub(crate) report_open: bool,
    /// (fichier, Word, sans minutages, message)
    pub(crate) convert: Option<(String, bool, bool, String)>,
    pub(crate) export: Option<(Source, Filter, bool, bool)>,
    pub(crate) title: Option<(usize, String, String)>,
    pub(crate) guide_page: usize,
    /// Commandes demandées (menus, barres, clic droit, raccourcis), exécutées en fin d'image.
    pub(crate) cmds: Vec<crate::commands::Cmd>,
    pub(crate) focus_filter: bool,
    /// Fenêtre « Activité » ouverte, son journal et l'opération suivie (analyse ou contrôle).
    pub(crate) activity: bool,
    pub(crate) log: Vec<String>,
    pub(crate) logging: bool,
    /// La dernière ligne du journal est un avancement (« Analyse 5/300… ») : la suivante la remplace.
    pub(crate) log_progress: bool,
    /// Fenêtre « Supprimer les journaux » : (fichiers trouvés, tous les journaux ou seulement l'actuel).
    /// Fenêtre « Transcription d'une vidéo » : (fichier, même dossier que la vidéo, autre dossier, message).
    pub(crate) transcribe: Option<(String, bool, String, String)>,
    pub(crate) journal_delete: Option<(Vec<(PathBuf, u64)>, bool)>,
    /// Question du dossier racine (premier lancement ou dossier introuvable).
    pub(crate) root: Option<crate::root::Ask>,
    pub(crate) cache: Option<crate::cache::Window>,
    /// Changement de format du journal : (ancien fichier, nouveau, question de l'effacement, message).
    pub(crate) journal_convert: Option<(PathBuf, PathBuf, bool, String)>,
}

/// Onglets des Paramètres.
const TABS: [(Icon, &str); 7] = [(Icon::Download, "Téléchargement"), (Icon::Cabinet, "Rangement"), (Icon::Cc, "Sous-titres"), (Icon::Pencil, "Renommage"),
    (Icon::Power, "Démarrage"), (Icon::Doc, "Journal"), (Icon::Theme, "Apparence")];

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

/// Tous les mots sont dans le titre, sans tenir compte des majuscules ni des accents.
/// Un mot avec « * » désigne les mots du titre qui commencent ainsi (« traduc* » : traduction, traducteurs…).
pub fn matches(title: &str, words: &str) -> bool {
    let t = plain(title);
    let text: Vec<char> = t.chars().collect();
    plain(words).split_whitespace().all(|w| {
        if !w.contains('*') { return t.contains(w); }
        let pattern: Vec<char> = w.chars().collect();
        (0..text.len()).filter(|&i| text[i].is_alphanumeric() && (i == 0 || !text[i - 1].is_alphanumeric()))
            .any(|i| glob(&pattern, &text[i..]))
    })
}

/// Le motif au début de `text` ; « * » remplace des lettres d'un même mot. Sans « * » final, le mot doit s'arrêter là.
fn glob(pattern: &[char], text: &[char]) -> bool {
    match pattern.split_first() {
        None => text.first().map_or(true, |c| !c.is_alphanumeric()),
        Some((&'*', rest)) => {
            if rest.iter().all(|&c| c == '*') { return true; }
            let word = text.iter().take_while(|c| c.is_alphanumeric()).count();
            (0..=word).any(|n| glob(rest, &text[n..]))
        }
        Some((c, rest)) => text.first() == Some(c) && glob(rest, &text[1..]),
    }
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

fn hint(ui: &mut egui::Ui, text: &str) { ui.label(egui::RichText::new(text).weak()); }

/// Où est enregistré un journal : le chemin, « Choisir… », « Par défaut » et « Ouvrir le dossier ».
fn journal_place(ui: &mut egui::Ui, custom: &mut String, current: PathBuf, label: &str, pick: &str, default: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        ui.label(theme::bold(ui, current.display().to_string()));
        if custom.trim().is_empty() { ui.label(egui::RichText::new(format!("({default})")).weak()); }
    });
    ui.horizontal_wrapped(|ui| {
        if big(ui, true, Icon::Folder, t("Choisir un autre dossier…")) {
            let mut d = current.display().to_string();
            browse(&mut d, pick);
            if Path::new(&d).is_dir() { *custom = d; }
        }
        if big(ui, !custom.trim().is_empty(), Icon::Reset, t("Dossier par défaut")) { custom.clear(); }
        if big(ui, current.is_dir(), Icon::ShowFolder, t("Ouvrir le dossier")) { open(&current); }
    });
}

pub(crate) fn browse(dir: &mut String, title: &str) {
    let mut d = rfd::FileDialog::new().set_title(title);
    if Path::new(dir.as_str()).is_dir() { d = d.set_directory(dir.as_str()); }
    if let Some(p) = d.pick_folder() { *dir = p.display().to_string(); }
}

pub(crate) fn size_text(b: u64) -> String { if b < 1 << 30 { format!("{:.1} Mo", b as f64 / 1048576.0) } else { gb(b) } }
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

    /// Ajoute une ligne au journal des activités, avec l'heure. Le journal garde tout, jusqu'à ce qu'on le vide.
    pub(crate) fn note(&mut self, line: impl Into<String>) {
        let line = line.into();
        self.ui.log.push(format!("[{}]  {line}", clock()));
        self.ui.log_progress = false;
        let extra = self.ui.log.len().saturating_sub(5000);
        self.ui.log.drain(..extra);
        // Aussi dans le journal (avec la date), pour retrouver ce qui s'est passé les autres jours.
        // Paramètres ouverts : ce qui est enregistré vaut tant qu'on n'a pas validé.
        let s = self.ui.backup.as_ref().unwrap_or(&self.s);
        if s.journal {
            let mut cells: crate::journals::Cells = Default::default();
            cells[0] = stamp();
            cells[1] = crate::journals::ACTIVITY.into();
            cells[6] = s.langue.clone();
            cells[7] = line;
            crate::journals::append(&crate::journals::file(s), cells);
        }
    }

    /// Une ligne d'avancement (« Analyse 5/300… ») : elle remplace la précédente au lieu de s'ajouter.
    pub(crate) fn note_progress(&mut self, line: String) {
        if self.ui.log_progress { self.ui.log.pop(); }
        self.ui.log.push(format!("[{}]  {line}", clock()));
        self.ui.log_progress = true;
    }

    /// Une opération longue commence : la fenêtre « Activité » s'ouvre si le réglage le demande, sinon elle reste à un clic.
    pub(crate) fn begin_activity(&mut self, what: &str) {
        self.ui.logging = true;
        self.ui.log_progress = false;
        if self.s.activite_auto { self.ui.activity = true; }
        self.note(what);
    }

    /// L'opération suivie est finie : on ajoute le bilan et on arrête de suivre.
    pub(crate) fn end_activity(&mut self, summary: &str) {
        for l in summary.lines().filter(|l| !l.trim().is_empty()) { self.note(l.trim()); }
        self.ui.logging = false;
        self.ui.log_progress = false;
    }

    fn activity_window(&mut self, ctx: &egui::Context) {
        if !self.ui.activity { return; }
        let (mut close, mut cancel, mut clear, mut proposals, mut open_file) = (false, false, false, false, false);
        let mut open = true;
        let following = self.ui.logging && self.busy.is_some();
        let rows = self.report.as_ref().map_or(0, |r| r.rows.len());
        let (progress, text) = (self.progress.0, self.progress.1.clone());
        let log = &self.ui.log;
        let auto = &mut self.s.activite_auto;
        shell(ctx, t("Activité"), "activity", &mut open, false, |ui| {
            ui.label(theme::bold(ui, if following { t("Opération en cours") } else if log.is_empty() { t("Aucune activité") } else { t("Journal des activités") }));
            if following {
                let text = if text.is_empty() { t("…").to_string() } else { text.clone() };
                ui.add(egui::ProgressBar::new(progress).desired_width(ui.available_width()).fill(theme::SKY).text(text));
            }
            ui.add_space(4.0);
            let height = (ui.available_height() - 34.0).max(80.0);
            egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                if log.is_empty() { ui.weak(t("Le déroulement des analyses, contrôles, téléchargements et autres opérations s'affiche ici, avec l'heure.")); }
                for line in log { ui.add(egui::Label::new(egui::RichText::new(line).monospace()).wrap()); }
            });
            theme::checkbox(ui, auto, t("Ouvrir cette fenêtre toute seule au début d'une analyse ou d'un contrôle"));
        }, |ui| {
            ui.add_space(6.0);
            theme::right_row(ui, |ui| {
                close = close_button(ui);
                cancel = big(ui, following, Icon::CancelOp, t("Annuler l'opération"));
                clear = big(ui, !log.is_empty() && !following, Icon::Broom, t("Vider le journal"));
                open_file = big(ui, true, Icon::Doc, t("Fichier du journal"));
                if rows > 0 { proposals = big(ui, !following, Icon::Clip, tf("Voir les propositions ({0})", &[&rows])); }
            });
        });
        if cancel { self.ui.cmds.push(crate::commands::Cmd::Stop); }
        if clear { self.ui.log.clear(); self.ui.log_progress = false; }
        if open_file { let p = crate::journals::file(&self.s); if p.exists() { crate::win::open(&p); } else { self.status = t("Le journal est vide pour l'instant.").into(); } }
        if proposals { self.ui.report_open = true; }
        if close || !open { self.ui.activity = false; let _ = self.s.save(); }
    }

    pub(crate) fn start_analysis(&mut self) {
        self.begin_activity(t("Analyse du dossier racine"));
        self.report = None;
        self.ui.report_open = false;
        self.task(|s, cancel, send| send(Msg::Analysis(analyse::analyse(&s, &cancel, &|t| send(Msg::Status(t))))));
    }

    pub(crate) fn start_verify(&mut self) {
        self.begin_activity(t("Contrôle de mes fichiers"));
        self.reread();
        self.report = None;
        self.ui.report_open = false;
        self.task(|s, cancel, send| {
            let status = |t| send(Msg::Status(t));
            send(Msg::Analysis(Catalog::load(&s, true, &cancel, &status).and_then(|c| verify::check(&s, &c, true, &cancel, &status))));
        });
    }

    pub(crate) fn start_news(&mut self, startup: bool) {
        self.begin_activity(t("Recherche des nouvelles vidéos"));
        self.report = None;
        self.ui.report_open = false;
        self.ui.news_startup = startup;
        self.task(|s, cancel, send| {
            let status = |t| send(Msg::Status(t));
            api::clear_cache();
            match Catalog::load(&s, s.audiodescription, &cancel, &status) {
                Ok(c) => {
                    let since_visit = catalog::new_keys(&s.langue, &c).len();
                    // Les vidéos publiées ces 30 derniers jours, d'après leur date de publication sur jw.org.
                    let cutoff = days_ago(30);
                    // Publiées ou mises à jour ces 30 derniers jours.
                    let mut list = c.ordered(|m| m.published.get(..10).map_or(false, |d| d >= cutoff.as_str()) || m.updated().map_or(false, |d| d >= cutoff));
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
        self.end_activity(&self.status.clone());
        if let Some(r) = &updated { self.flag(r); }
        self.ui.news = Some(News { list, days: 1, changed, since_visit, updated_only: false });
        self.report = updated;
    }

    pub(crate) fn start_search(&mut self) {
        let words = self.ui.filter.trim().to_string();
        if words.is_empty() { self.status = t("Tapez un ou plusieurs mots dans « Filtrer ».").into(); return; }
        self.ui.filter.clear();
        self.note(tf("Recherche « {0} » dans tout jw.org", &[&words]));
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
        use crate::commands::{item, Cmd};
        let idle = self.busy.is_none();
        let sel = self.sel_info();
        let mut out = Vec::new();
        // Menus espacés, raccourcis à droite.
        let roomy = |ui: &mut egui::Ui| {
            ui.set_min_width(330.0);
            ui.spacing_mut().button_padding = egui::vec2(14.0, 8.0);
            ui.spacing_mut().item_spacing.y = 4.0;
        };
        ui.spacing_mut().button_padding = egui::vec2(10.0, 5.0);
        ui.menu_button(t("Fichier"), |ui| {
            roomy(ui);
            item(ui, Cmd::Export, &sel, idle, &mut out);
            item(ui, Cmd::OpenRoot, &sel, true, &mut out);
            ui.separator();
            item(ui, Cmd::Quit, &sel, true, &mut out);
        });
        ui.menu_button(t("Sélection"), |ui| {
            roomy(ui);
            item(ui, Cmd::CheckAll, &sel, true, &mut out);
            item(ui, Cmd::UncheckAll, &sel, true, &mut out);
            ui.separator();
            for c in [Cmd::CheckList, Cmd::UncheckList, Cmd::CheckMissing, Cmd::ShowSelection] { item(ui, c, &sel, true, &mut out); }
            ui.separator();
            item(ui, Cmd::SelectRows, &sel, true, &mut out);
            item(ui, Cmd::FocusFilter, &sel, true, &mut out);
        });
        ui.menu_button(t("Outils"), |ui| {
            roomy(ui);
            item(ui, Cmd::Download, &sel, idle, &mut out);
            ui.separator();
            for c in [Cmd::Analyse, Cmd::Verify, Cmd::News, Cmd::SearchAll, Cmd::Links, Cmd::Transcribe] { item(ui, c, &sel, idle, &mut out); }
            ui.separator();
            item(ui, Cmd::Convert, &sel, true, &mut out);
            item(ui, Cmd::Reread, &sel, true, &mut out);
            item(ui, Cmd::Activity, &sel, true, &mut out);
        });
        ui.menu_button(t("Paramètres"), |ui| {
            roomy(ui);
            item(ui, Cmd::Settings, &sel, idle, &mut out);
            ui.separator();
            // Changer d'identifiant referme le sous-menu quand la souris passe ailleurs.
            ui.push_id(self.ui.submenu, |ui| {
            theme::sub_menu(ui, Icon::Theme, t("Apparence"), |ui| {
                roomy(ui);
                for (key, icon, name) in [("systeme", Icon::Screen, "Comme Windows"), ("clair", Icon::Sun, "Clair"), ("sombre", Icon::Moon, "Sombre")] {
                    let on = self.s.theme == key;
                    if theme::choice(ui, Some(icon), t(name), on).clicked() {
                        self.s.theme = key.into(); theme::choose(ui.ctx(), key); let _ = self.s.save(); ui.close_menu();
                    }
                }
            });
            theme::sub_menu(ui, Icon::Globe, t("Langue de l'application"), |ui| {
                roomy(ui);
                // « Comme Windows » : même bouton que dans Apparence ; les langues, précédées de leur code.
                let auto = self.s.langue_interface == "auto";
                if theme::choice(ui, Some(Icon::Screen), t("Comme Windows"), auto).clicked() {
                    self.s.langue_interface = "auto".into(); i18n::set("auto"); let _ = self.s.save(); ui.close_menu();
                }
                for (code, name) in i18n::LANGUAGES {
                    if theme::choice_code(ui, code, name, self.s.langue_interface == code).clicked() {
                        self.s.langue_interface = code.into(); i18n::set(code); let _ = self.s.save(); ui.close_menu();
                    }
                }
            });
            ui.add_enabled_ui(idle, |ui| {
                theme::sub_menu(ui, Icon::Play, t("Langue des vidéos"), |ui| {
                    roomy(ui);
                    let mut chosen = None;
                    egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                        for l in &self.langs {
                            if theme::choice(ui, None, &l.label(), l.code == self.s.langue).clicked() && l.code != self.s.langue { chosen = Some(l.code.clone()); }
                        }
                    });
                    if let Some(code) = chosen { self.s.langue = code; self.reset_language(); ui.close_menu(); }
                });
            }); });
        });
        ui.menu_button(t("Aide"), |ui| {
            roomy(ui);
            item(ui, Cmd::Guide, &sel, true, &mut out);
            ui.separator();
            let plain = |ui: &mut egui::Ui, icon: Icon, text: &str| { let hit = theme::menu_item(ui, icon, text, None, true, Kind::Normal).clicked(); if hit { ui.close_menu(); } hit };
            if plain(ui, Icon::Globe, t("Site jw.org")) { ui.ctx().open_url(egui::OpenUrl::new_tab("https://www.jw.org/")); }
            if plain(ui, Icon::Log, t("Afficher le journal (activités)")) { self.ui.activity = true; }
            if plain(ui, Icon::History, t("Historique des versions")) { self.ui.history = true; }
            ui.separator();
            if plain(ui, Icon::Bug, t("Signaler un bug ou proposer une amélioration…")) { self.ui.feedback = Some((false, String::new())); }
            if plain(ui, Icon::Restart, t("Rechercher une mise à jour")) { self.check_update(true); }
            ui.separator();
            if plain(ui, Icon::Info, t("À propos")) { self.ui.about = true; }
        });
        self.ui.cmds.extend(out);
    }

    pub(crate) fn clear_selection(&mut self) {
        self.chosen.clear();
        self.excluded.clear();
        for n in &mut self.roots { set_checked(n, false); }
        for r in &mut self.rows { r.checked = false; }
    }

    fn help_windows(&mut self, ctx: &egui::Context) {
        // Le Guide remplace l'ancien mode d'emploi.
        crate::guide::window(ctx, &mut self.ui.manual, &mut self.ui.guide_page);
        let mut close = false;
        shell_medium(ctx, t("À propos"), "about", &mut self.ui.about, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(6.0);
                theme::logo_size(ui, 72.0);
                ui.add_space(6.0);
                ui.label(theme::bold(ui, crate::APP_NAME).size(24.0).color(ui.visuals().hyperlink_color));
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
        }, |ui| bottom_right(ui, |ui| { close = close_button(ui); }));
        if close { self.ui.about = false; }
    }

    pub(crate) fn filter_bar(&mut self, ui: &mut egui::Ui) {
        let (checked, _, picks) = self.checked;
        ui.horizontal(|ui| {
            let text = if checked > 0 { format!("{} ({checked})", t("Voir la sélection")) } else { t("Voir la sélection").to_string() };
            if theme::small_button(ui, checked > 0 || picks > 0, Icon::Eye, &text)
                .on_hover_text(tf("Afficher toutes les vidéos cochées, de toutes les catégories ({0}).", &[&crate::keys::text(&crate::keys::SHOW_SELECTION)]))
                .on_disabled_hover_text(t("Aucune vidéo cochée.")).clicked() { self.ui.cmds.push(crate::commands::Cmd::ShowSelection); }
            let shown = !self.rows.is_empty() || !self.current.is_empty();
            if theme::small_button(ui, shown, Icon::X, t("Vider la liste"))
                .on_hover_text(t("Vider la liste affichée et le filtre. Les coches et les fichiers ne changent pas."))
                .on_disabled_hover_text(t("La liste est déjà vide.")).clicked() { self.clear_list(); }
            ui.label(t("Filtrer :"));
            // La place qui reste après le bouton de recherche.
            let width = (ui.available_width() - 250.0).clamp(110.0, 260.0);
            let field = ui.add(egui::TextEdit::singleline(&mut self.ui.filter).desired_width(width).hint_text(t("mots du titre…"))
                .margin(egui::Margin { left: 4.0, right: 20.0, top: 2.0, bottom: 2.0 }))
                .on_hover_text(tf("Filtrer : ne garde dans la liste affichée que les vidéos dont le titre contient ces mots ({0}).\n« traduc* » : les mots qui commencent par « traduc ».", &[&crate::keys::text(&crate::keys::FILTER)]));
            if std::mem::take(&mut self.ui.focus_filter) { field.request_focus(); }
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            // Petite croix dans le champ : efface seulement le texte.
            if !self.ui.filter.is_empty() {
                let rect = egui::Rect::from_center_size(egui::pos2(field.rect.right() - 10.0, field.rect.center().y), egui::vec2(16.0, 16.0));
                let cross = ui.interact(rect, field.id.with("clear"), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                let color = if cross.hovered() { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color() };
                let stroke = egui::Stroke::new(1.5_f32, color);
                for d in [egui::vec2(3.5, 3.5), egui::vec2(3.5, -3.5)] { ui.painter().line_segment([rect.center() - d, rect.center() + d], stroke); }
                if cross.on_hover_text(t("Effacer le texte du filtre")).clicked() { self.ui.filter.clear(); }
            }
            let search = theme::small_button(ui, self.busy.is_none(), Icon::SearchAll, t("Chercher dans toutes les vidéos"))
                .on_hover_text(tf("Cherche ces mots dans tout le catalogue de jw.org, pas seulement dans la liste affichée ({0}, ou Entrée dans le champ).", &[&crate::keys::text(&crate::keys::SEARCH_ALL)]));
            if (search.clicked() || enter) && self.busy.is_none() { self.start_search(); }
        });
    }

    pub(crate) fn windows(&mut self, ctx: &egui::Context) {
        self.report_window(ctx);
        self.confirm_window(ctx);
        self.news_windows(ctx);
        self.activity_window(ctx);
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
        self.journal_window(ctx);
        self.journal_convert_window(ctx);
        self.cache_window(ctx);
        self.transcribe_window(ctx);
        if self.ui.history {
            let mut close = false;
            shell(ctx, t("Historique des versions"), "history", &mut self.ui.history, true,
                |ui| { ui.style_mut().text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(15.0)); ui.label(include_str!("../CHANGELOG.md").replace('→', ">")); },
                |ui| bottom_right(ui, |ui| { close = close_button(ui); }));
            if close { self.ui.history = false; }
        }
    }

    fn report_window(&mut self, ctx: &egui::Context) {
        if !self.ui.report_open { return; }
        let Some(report) = self.report.as_mut() else { self.ui.report_open = false; return };
        let (mut apply, mut close, mut edit) = (false, false, None);
        let busy = self.busy.is_some();
        let mut open = true;
        let sort = &mut self.ui.report_sort;
        shell(ctx, t(report.title), "report", &mut open, false, |ui| {
            ui.label(&report.summary);
            ui.label(t("Seules les lignes cochées seront appliquées. Survolez une ligne pour l'explication. Rien n'est supprimé."));
            ui.separator();
            // Le tableau prend toute la place qui reste (en-tête compris).
            let table_height = (ui.available_height() - 36.0).max(80.0);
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
                theme::table(ui);
                let mut table = TableBuilder::new(ui).max_scroll_height(table_height).min_scrolled_height(table_height).striped(false).resizable(true).cell_layout(egui::Layout::left_to_right(egui::Align::Center));
                for width in [28.0, 170.0, 420.0, 420.0, 130.0] { table = table.column(Column::initial(width).at_least(24.0).clip(true)); }
                table.header(30.0, |mut header| {
                    header.col(|ui| theme::header_cell(ui));
                    for (i, name) in ["Proposition", "Nom de fichier", "Destination"].into_iter().enumerate() {
                        let sorted = sort.and_then(|(c, asc)| (c == i).then_some(asc));
                        let cell = header.col(|ui| {
                            theme::header_cell(ui);
                            ui.add(egui::Label::new(theme::bold(ui, t(name))).selectable(false));
                            crate::view::arrows(ui, sorted);
                        }).1;
                        if cell.interact(egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            *sort = Some((i, sorted != Some(true)));
                        }
                    }
                    header.col(|ui| theme::header_cell(ui));
                })
                .body(|body| {
                    body.rows(24.0, order.len(), |mut line| {
                        let i = order[line.index()];
                        let r = &mut report.rows[i];
                        line.col(|ui| { theme::row_line(ui); ui.add_enabled_ui(r.actionable, |ui| theme::checkbox(ui, &mut r.checked, "")); });
                        line.col(|ui| { theme::row_line(ui); ui.label(t(r.kind)).on_hover_text(&r.why); });
                        line.col(|ui| { theme::row_line(ui); ui.label(short(&r.src)).on_hover_text(&r.why); });
                        line.col(|ui| { theme::row_line(ui); ui.label(dest(r)).on_hover_text(&r.why); });
                        line.col(|ui| { theme::row_line(ui); if r.orphan.is_some() && big(ui, true, Icon::Pencil, t("Modifier le titre…")) { edit = Some(i); } });
                    });
                });
            });
        }, |ui| bottom_right(ui, |ui| {
            close = close_button(ui);
            apply = big(ui, !busy, Icon::Applied, t("Appliquer les lignes cochées"));
        }));
        close |= !open;
        if let Some(i) = edit {
            let stem = report.rows[i].src.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            self.ui.title = Some((i, stem, String::new()));
        }
        if let Some((i, title, sub)) = self.ui.title.as_mut() {
            let (mut ok, mut cancel) = (false, false);
            let mut open = true;
            shell_small(ctx, t("Titre de la vidéo"), "video_title", &mut open, |ui| {
                ui.label(t("Titre :"));
                ui.add(egui::TextEdit::singleline(title).desired_width(f32::INFINITY));
                ui.label(t("Sous-dossier (facultatif, niveaux séparés par « \\ ») :"));
                ui.add(egui::TextEdit::singleline(sub).desired_width(f32::INFINITY));
            }, |ui| bottom_right(ui, |ui| { cancel = cancel_button(ui); ok = big(ui, true, Icon::Check, "OK"); }));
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
            self.note(msg.clone());
            self.status = msg;
            jobs = j;
            self.index = present::scan(&self.s.dossier);
            self.refresh();
        }
        if apply { self.report = None; }
        if apply || close { self.ui.report_open = false; self.ui.title = None; }
        if !jobs.is_empty() { self.run_jobs(jobs); }
    }

    fn delete_window(&mut self, ctx: &egui::Context) {
        let Some(path) = ctx.data(|d| d.get_temp::<PathBuf>(actions::delete_id())) else { return };
        let (mut bin, mut forever, mut no) = (false, false, false);
        let mut open = true;
        let has_subtitles = convert::subtitle_of(&path).is_some();
        let id = egui::Id::new("delete_subtitles");
        let mut subtitles = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(true);
        let idle = self.busy.is_none();
        shell_delete(ctx, t("Supprimer la vidéo ?"), "delete", &mut open, |ui| {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            ui.label(theme::bold(ui, stem.rsplit_once(" (").map_or(stem.as_str(), |x| x.0)));
            ui.label(egui::RichText::new(path.display().to_string()).size(12.5).color(theme::tone(ui, theme::Tone::Muted)));
            if has_subtitles {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut subtitles, true, t("Supprimer la vidéo et ses sous-titres"));
                    ui.add_space(12.0);
                    ui.radio_value(&mut subtitles, false, t("Supprimer uniquement la vidéo"));
                });
            }
            delete_help(ui);
        }, |ui| bottom_right(ui, |ui| {
            no = cancel_button(ui);
            forever = danger(ui, idle, t("Supprimer définitivement"));
            bin = theme::primary(ui, idle, Icon::Bin, t("Mettre à la corbeille")).clicked();
        }));
        ctx.data_mut(|d| d.insert_temp(id, subtitles));
        if !(bin || forever || no || !open) { return; }
        ctx.data_mut(|d| { d.remove::<PathBuf>(actions::delete_id()); d.remove::<bool>(id); });
        if !(bin || forever) { return; }
        self.status = if actions::delete(std::slice::from_ref(&path), true, has_subtitles && subtitles, forever, &self.s.dossier) == 0 {
            self.flagged.retain(|x| x.1 != path);
            tf(if forever { "Vidéo supprimée : {0}" } else { "Vidéo mise à la corbeille : {0}" }, &[&path.display()])
        } else { tf("Suppression impossible : {0}", &[&path.display()]) };
        self.note(self.status.clone());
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
        let idle = self.busy.is_none();
        shell_small(ctx, t("Mise à jour"), "update", &mut open_flag,
            |ui| { ui.label(tf("La version {0} est disponible (vous avez la {1}).", &[&release.version, &crate::VERSION])); },
            |ui| bottom_right(ui, |ui| {
                no = cancel_button(ui);
                yes = big(ui, idle, Icon::Restart, t("Installer et redémarrer"));
            }));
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
        let ready = !text.trim().is_empty();
        shell_medium(ctx, t("Bug ou amélioration"), "feedback", &mut open_flag, |ui| {
            ui.horizontal(|ui| {
                ui.radio_value(idea, false, t("Signaler un bug"));
                ui.radio_value(idea, true, t("Proposer une amélioration"));
            });
            ui.label(t("Votre message :"));
            ui.add(egui::TextEdit::multiline(text).desired_width(f32::INFINITY).desired_rows(8));
            ui.label(egui::RichText::new(t("Votre message sera envoyé sur la page GitHub du projet (un compte GitHub est nécessaire).")).weak());
        }, |ui| bottom_right(ui, |ui| {
            close = close_button(ui);
            github = big(ui, ready, Icon::Ext, t("Ouvrir sur GitHub"));
        }));
        if github { actions::feedback(*idea, text); }
        if github || close || !open_flag { self.ui.feedback = None; }
    }

    fn journal_window(&mut self, ctx: &egui::Context) {
        let Some((files, all)) = self.ui.journal_delete.as_ref() else { return };
        let (mut yes, mut no, mut open_flag) = (false, false, true);
        let total: u64 = files.iter().map(|x| x.1).sum();
        // En Ko sous 1 Mo : un petit journal ne s'affiche pas « 0,0 Mo ».
        let size_text = |b: u64| if b < 1048576 { format!("{} Ko", b.div_ceil(1024)) } else { format!("{:.1} Mo", b as f64 / 1048576.0) };
        shell_medium(ctx, t(if *all { "Supprimer tous les journaux" } else { "Supprimer le journal actuel" }), "journal_delete", &mut open_flag, |ui| {
            ui.label(theme::bold(ui, tf("{0} fichier(s), {1}", &[&files.len(), &size_text(total)])));
            for (p, size) in files { ui.label(format!("{}  ({})", p.display(), size_text(*size))); }
            ui.add_space(6.0);
            ui.label(theme::warning(ui, t("⚠ Impossible à annuler : ces fichiers sont effacés tout de suite, sans passer par la corbeille.")));
        }, |ui| bottom_right(ui, |ui| {
            no = cancel_button(ui);
            yes = danger(ui, true, t("Supprimer définitivement"));
        }));
        if !(yes || no || !open_flag) { return; }
        let Some((files, _)) = self.ui.journal_delete.take() else { return };
        if !yes { return; }
        let paths: Vec<PathBuf> = files.into_iter().map(|x| x.0).collect();
        let left = crate::journals::remove(&paths);
        self.ui.log.clear();
        self.ui.log_progress = false;
        self.status = if left == 0 { tf("{0} journal(aux) supprimé(s).", &[&paths.len()]) } else { tf("{0} fichier(s) n'ont pas pu être supprimés.", &[&left]) };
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
        let idle = self.busy.is_none();
        // La liste des fichiers (et leur taille) est calculée avant la fenêtre : les boutons en dépendent.
        let mut list = Vec::new();
        for p in files.iter() {
            if *mode != 2 { list.push(p.clone()); }
            if *mode != 1 { list.extend(["srt", "vtt"].iter().map(|x| p.with_extension(x)).filter(|x| x.is_file())); }
        }
        let size: u64 = list.iter().filter_map(|p| p.metadata().ok()).map(|m| m.len()).sum();
        let ready = idle && !list.is_empty();
        shell_delete(ctx, t("Supprimer les fichiers cochés"), "many", &mut open_flag, |ui| {
            ui.radio_value(mode, 0, t("Vidéos et sous-titres"));
            ui.radio_value(mode, 1, t("Vidéos seules (garder les sous-titres)"));
            ui.radio_value(mode, 2, t("Sous-titres seuls (garder les vidéos)"));
            ui.label(theme::bold(ui, tf("{0} fichier(s), {1} Mo", &[&list.len(), &format!("{:.1}", size as f64 / 1048576.0)])));
            egui::ScrollArea::vertical().id_salt("many_list").max_height(70.0).show(ui, |ui| {
                for p in &list { ui.label(p.file_name().unwrap_or_default().to_string_lossy()); }
            });
            delete_help(ui);
        }, |ui| bottom_right(ui, |ui| {
            no = cancel_button(ui);
            forever = danger(ui, ready, t("Supprimer définitivement"));
            bin = theme::primary(ui, ready, Icon::Bin, t("Mettre à la corbeille")).clicked();
        }));
        if !(bin || forever || no || !open_flag) { return; }
        let Some((files, mode)) = self.ui.many.take() else { return };
        if !(bin || forever) { return; }
        let left = actions::delete(&files, mode != 2, mode != 1, forever, &self.s.dossier);
        self.status = if left == 0 { t("Fichiers supprimés.").into() } else { tf("{0} fichier(s) n'ont pas pu être supprimés.", &[&left]) };
        self.note(self.status.clone());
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
        let ready = Path::new(file.as_str()).is_file();
        shell_small(ctx, t("Convertir des sous-titres"), "convert", &mut open_flag, |ui| {
            ui.label(t("Fichier de sous-titres (.srt ou .vtt) :"));
            // Le bouton d'abord, à droite : le champ prend la place qui reste, rien n'est coupé.
            theme::right_row(ui, |ui| {
                if big(ui, true, Icon::Folder, t("Parcourir…")) {
                    let mut d = rfd::FileDialog::new().add_filter("srt, vtt", &["srt", "vtt"]);
                    let parent = Path::new(file.as_str()).parent().filter(|p| p.is_dir()).map_or(PathBuf::from(&folder), Path::to_path_buf);
                    if parent.is_dir() { d = d.set_directory(parent); }
                    if let Some(p) = d.pick_file() { *file = p.display().to_string(); message.clear(); }
                }
                ui.add(egui::TextEdit::singleline(file).desired_width(f32::INFINITY));
            });
            ui.horizontal(|ui| {
                ui.label(t("Format :"));
                ui.radio_value(word, true, "Word (.docx)");
                ui.radio_value(word, false, "PDF");
            });
            theme::checkbox(ui, clean, t("Retirer les minutages"));
            if !message.is_empty() { ui.label(message.as_str()); }
        }, |ui| bottom_right(ui, |ui| {
            close = close_button(ui);
            go = big(ui, ready, Icon::Swap, t("Convertir"));
        }));
        let mut done = None;
        if go {
            match convert::convert(Path::new(file.as_str()), *word, !*clean) {
                // Le document est créé et ouvert : la fenêtre se referme et la sélection est vidée (pas de second fichier par erreur).
                Ok(dest) => { open(&dest); done = Some(tf("Document créé : {0}", &[&dest.display()])); }
                Err(e) => *message = tf("Conversion impossible : {0}", &[&e]),
            }
        }
        let failed = go && done.is_none() && !message.is_empty();
        if failed { let m = message.clone(); self.note(m); }
        if let Some(m) = done { self.note(m.clone()); self.status = m; self.ui.convert = None; return; }
        if close || !open_flag { self.ui.convert = None; }
    }

    fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some((_, text)) = &self.ui.confirm else { return };
        let (mut yes, mut no) = (false, false);
        let mut open = true;
        let idle = self.busy.is_none();
        shell_small(ctx, t("Lancer le téléchargement ?"), "confirm", &mut open, |ui| { ui.label(text); },
            |ui| bottom_right(ui, |ui| { no = cancel_button(ui); yes = theme::primary(ui, idle, Icon::Download, t("Télécharger")).clicked(); }));
        no |= !open;
        if yes { if let Some((jobs, _)) = self.ui.confirm.take() { self.run_jobs(jobs); } }
        if no { self.ui.confirm = None; self.status = t("Téléchargement non lancé.").into(); }
    }

    fn news_windows(&mut self, ctx: &egui::Context) {
        if self.ui.ask_news {
            let (mut yes, mut no, mut never) = (false, false, false);
            let mut open = true;
            shell_small(ctx, t("Nouvelles vidéos"), "news_ask", &mut open,
                |ui| { ui.label(t("Rechercher les nouvelles vidéos et les vidéos mises à jour sur jw.org ?")); },
                |ui| bottom_right(ui, |ui| {
                    no = big(ui, true, Icon::X, t("Non"));
                    yes = big(ui, true, Icon::Check, t("Oui"));
                    never = big(ui, true, Icon::Bell, t("Ne plus demander"));
                }));
            no |= !open;
            if never { self.s.scan_demarrage = "jamais".into(); let _ = self.s.save(); }
            if yes || no || never { self.ui.ask_news = false; }
            if yes && self.busy.is_none() { self.start_news(true); }
        }
        let Some(news) = self.ui.news.as_mut() else { return };
        let (mut show, mut close) = (false, false);
        let mut open = true;
        let cutoff = days_ago(news.days);
        let in_period = |m: &api::Media, only_updated: bool| if only_updated { m.updated().map_or(false, |d| d >= cutoff) }
            else { m.published.get(..10).map_or(false, |d| d >= cutoff.as_str()) };
        let shown: Vec<usize> = (0..news.list.len()).filter(|&i| in_period(&news.list[i].0, news.updated_only)).collect();
        let has_shown = !shown.is_empty();
        // Petite fenêtre, qu'elle s'ouvre au démarrage ou par le bouton.
        let size = egui::vec2(win_size(ctx).x.min(540.0), win_size(ctx).y.min(320.0));
        shell_sized(ctx, t("Nouvelles vidéos"), "news_result", &mut open, false, size, |ui| {
            ui.label(tf("Vidéos de votre dossier mises à jour sur jw.org : {0}.", &[&news.changed]));
            if news.since_visit > 0 { ui.label(tf("Apparues sur jw.org depuis votre dernière visite : {0}.", &[&news.since_visit])); }
            // Filtres de période, d'après la date de publication sur jw.org.
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut news.updated_only, false, t("Nouvelles"));
                ui.selectable_value(&mut news.updated_only, true, t("Mises à jour"));
                ui.separator();
                ui.label(theme::bold(ui, t("Depuis :")));
                for (days, name) in [(1, "Dernier jour"), (7, "7 derniers jours"), (15, "15 derniers jours"), (30, "30 derniers jours")] {
                    ui.selectable_value(&mut news.days, days, t(name));
                }
            });
            ui.label(egui::RichText::new(if shown.is_empty() { t("Aucune vidéo publiée sur cette période.").to_string() } else { tf("{0} vidéo(s) publiée(s) sur cette période.", &[&shown.len()]) }).strong());
            let height = (ui.available_height() - 36.0).max(80.0);
            egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
                ui.style_mut().interaction.selectable_labels = false;
                theme::table(ui);
                let mut table = TableBuilder::new(ui).max_scroll_height(height).min_scrolled_height(height).striped(false).resizable(true)
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center));
                for width in [75.0, 100.0, 220.0, 110.0] { table = table.column(Column::initial(width).at_least(60.0).clip(true)); }
                table.header(28.0, |mut header| {
                    for name in ["Publiée le", "Mise à jour le", "Titre", "Catégorie"] { header.col(|ui| { theme::header_cell(ui); ui.add(egui::Label::new(theme::bold(ui, t(name))).selectable(false)); }); }
                }).body(|body| {
                    body.rows(22.0, shown.len(), |mut line| {
                        let (m, path) = &news.list[shown[line.index()]];
                        let p = &m.published;
                        line.col(|ui| { theme::row_line(ui); if let (Some(y), Some(mo), Some(d)) = (p.get(0..4), p.get(5..7), p.get(8..10)) { ui.label(format!("{d}/{mo}/{y}")); } });
                        line.col(|ui| { theme::row_line(ui); if let Some(d) = m.updated() { ui.label(api::fr_date(&d)); } });
                        line.col(|ui| { theme::row_line(ui); ui.label(&m.title); });
                        line.col(|ui| { theme::row_line(ui); ui.label(path.join(", ")); });
                    });
                });
            });
        }, |ui| bottom_right(ui, |ui| { close = close_button(ui); show = big(ui, has_shown, Icon::Eye, t("Les afficher dans la liste")); }));
        close |= !open;
        if show {
            if let Some(news) = self.ui.news.take() {
                let cutoff = days_ago(news.days);
                let only = news.updated_only;
                let list: Videos = news.list.into_iter().filter(|v| if only { v.0.updated().map_or(false, |d| d >= cutoff) }
                    else { v.0.published.get(..10).map_or(false, |d| d >= cutoff.as_str()) }).collect();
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
        shell_small(ctx, title, "notice", &mut open, |ui| { ui.label(text); }, |ui| bottom_right(ui, |ui| { ok = close_button(ui); }));
        if ok || !open { self.ui.notice = None; }
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.ui.settings { return; }
        let (mut open_flag, mut save, mut cancel, mut defaults) = (true, false, false, false);
        let mut jdel: Option<bool> = None;
        let mut empty_cache = false;
        let shown = self.ui.page;
        shell(ctx, t("Paramètres"), "settings", &mut open_flag, false, |ui| {
            // Onglets
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (i, (icon, name)) in TABS.iter().enumerate() {
                    if theme::tab(ui, *icon, t(name), self.ui.page as usize == i).clicked() { self.ui.page = i as u8; }
                }
            });
            ui.separator();
            let page = self.ui.page;
            let s = &mut self.s;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                match page {
                    0 => {
                    theme::field(ui, t("Dossier racine :"), |ui| {
                        ui.add(egui::TextEdit::singleline(&mut s.dossier).desired_width(ui.available_width() - 150.0));
                        if big(ui, true, Icon::Folder, t("Parcourir…")) { browse(&mut s.dossier, t("Dossier racine où enregistrer toutes les vidéos")); }
                    });
                    theme::field(ui, t("Qualité :"), |ui| {
                        egui::ComboBox::from_id_salt("s_quality").selected_text(if s.qualite == "Meilleure dispo" { t("Meilleure dispo").to_string() } else { s.qualite.clone() }).show_ui(ui, |ui| {
                            for q in crate::QUALITIES { ui.selectable_value(&mut s.qualite, q.to_string(), t(q)); }
                        });
                        ui.add_space(8.0);
                        theme::checkbox(ui, &mut s.sous_titres, t("Sous-titres incrustés (si jw.org les propose)"));
                    });
                    theme::field(ui, t("Téléchargements simultanés :"), |ui| {
                        ui.add(egui::DragValue::new(&mut s.simultanes).range(1..=4));
                        ui.add_space(8.0);
                        theme::checkbox(ui, &mut s.limite_vitesse, t("Limiter la vitesse à"));
                        ui.add(egui::DragValue::new(&mut s.vitesse_max).range(0.5..=100.0).speed(0.5));
                        ui.label(t("Mo/s au total"));
                    });
                    theme::checkbox(ui, &mut s.audiodescription, t("Inclure la catégorie « Audiodescription » (dans la colonne Catégories, « Tout cocher » et les téléchargements)"));
                    ui.separator();
                    ui.label(theme::bold(ui, t("Cache de l'application")));
                    hint(ui, t("Fichiers temporaires et fichiers que l'application peut recréer. La fenêtre montre leur taille et leur dossier avant d'effacer."));
                    empty_cache = theme::button(ui, true, Icon::Broom, t("Vider le cache…"), Kind::Normal)
                        .on_hover_text(t("Choisir les fichiers temporaires à effacer")).clicked();
                    }
                    1 => {
                    theme::field(ui, t("Rangement :"), |ui| {
                        let current = LAYOUTS.iter().find(|l| l.0 == s.rangement).map_or("", |l| t(l.1));
                        egui::ComboBox::from_id_salt("s_layout").selected_text(current).width(430.0).show_ui(ui, |ui| {
                            for (key, name) in LAYOUTS { ui.selectable_value(&mut s.rangement, key.to_string(), t(name)); }
                        });
                    });
                    if s.rangement == "modele" {
                        theme::field(ui, t("Modèle :"), |ui| {
                            ui.add(egui::TextEdit::singleline(&mut s.modele_dossier).desired_width(500.0));
                        });
                        hint(ui, t("Balises : {Catégorie} {Sous-catégorie} {Année} {Langue}. « \\ » crée un sous-dossier dans le dossier."));
                    }
                    s.sous_dossier = s.rangement != "racine";
                    let path = ["JW Télédiffusion".to_string(), "Émissions mensuelles".to_string()];
                    let example = s.lang_root().join(names::target_dir(&path, s, "2024-01-01"));
                    ui.colored_label(theme::tone(ui, theme::Tone::Link), tf("Exemple : {0}", &[&example.display()]));
                    hint(ui, t("« Analyser le dossier racine » vérifie toutes les vidéos, y compris les vidéos à part, et propose de les renommer ou de les déplacer selon vos réglages. Les vidéos à part restent dans leur dossier et ne comptent pas comme déjà téléchargées."));
                    }
                    2 => {
                    theme::line_of(ui, |ui| {
                        theme::checkbox(ui, &mut s.sous_titres_fichier, t("Télécharger aussi les sous-titres dans un fichier séparé (même nom que la vidéo)"));
                        egui::ComboBox::from_id_salt("s_format").selected_text(format!(".{}", s.format_sous_titres)).width(70.0).show_ui(ui, |ui| {
                            for f in ["srt", "vtt"] { ui.selectable_value(&mut s.format_sous_titres, f.to_string(), format!(".{f}")); }
                        });
                    });
                    let found = convert::editors();
                    theme::field(ui, t("Éditeur de sous-titres :"), |ui| {
                        let current = if s.editeur.is_empty() { found.first().map_or(String::new(), |e| e.0.to_string()) }
                            else { found.iter().find(|e| e.1 == Path::new(&s.editeur)).map_or(s.editeur.clone(), |e| e.0.to_string()) };
                        egui::ComboBox::from_id_salt("s_editor").selected_text(current).width(300.0).show_ui(ui, |ui| {
                            for (name, path) in &found { ui.selectable_value(&mut s.editeur, path.display().to_string(), *name); }
                        });
                        if big(ui, true, Icon::Folder, t("Parcourir…")) {
                            if let Some(p) = rfd::FileDialog::new().add_filter("exe", &["exe"]).pick_file() { s.editeur = p.display().to_string(); }
                        }
                    });
                    if convert::no_editor(&s.editeur, &found) {
                        ui.horizontal_wrapped(|ui| {
                            hint(ui, t("Ni Subtitle Edit ni Notepad++ n'a été trouvé sur ce PC."));
                            for (name, url) in convert::EDITOR_SITES {
                                let tip = tf("Ouvre le site officiel dans votre navigateur : {0}", &[&url]);
                                if theme::button(ui, true, Icon::Ext, &tf("Télécharger {0}", &[&name]), Kind::Normal).on_hover_text(tip).clicked() { crate::win::open_url(url); }
                            }
                        });
                    }
                    crate::subgen::settings_ui(ui, s);
                    }
                    3 => {
                    for (key, name) in [
                        ("SupprExclam", "Supprimer les points d'exclamation « ! »"),
                        ("DeuxPointsVirgule", "Remplacer les deux-points par une virgule : « Jésus : sa vie » -> « Jésus, sa vie » (sinon par un tiret)"),
                        ("QuestionVirgule", "Remplacer un point d'interrogation suivi d'un texte par une virgule : « Évolution ou conception ? La peau du requin » -> « Évolution ou conception, La peau du requin »"),
                        ("CodeOrigine", "Ajouter le nom d'origine jw.org entre parenthèses, ex. « (jwb-142_F_04_r720P) »"),
                        ("SupprGuillemets", "Supprimer les guillemets « » et “ ”"),
                        ("EspacesNormaux", "Remplacer les espaces insécables (devant « : », « ? », « ! ») par des espaces normaux"),
                    ] {
                        let mut v = s.regles.get(key).copied().unwrap_or(key != "SupprGuillemets");
                        if theme::checkbox(ui, &mut v, t(name)).changed() { s.regles.insert(key.to_string(), v); }
                    }
                    hint(ui, t("Toujours appliqué, car Windows refuse ces caractères : « ? » supprimé ; « / » et « \\ » remplacés par « - » ; * < > | \" remplacés par un espace. Les accents, apostrophes et virgules sont gardés."));
                    ui.label(t("Aperçu (vous pouvez modifier le titre d'exemple) :"));
                    ui.add(egui::TextEdit::singleline(&mut self.ui.sample).desired_width(800.0));
                    let code = if s.regles.get("CodeOrigine").copied().unwrap_or(true) { " (jwb-142_F_04_r720P)" } else { "" };
                    ui.label(theme::bold(ui, format!("{}{code}.mp4", names::safe_name(&self.ui.sample, &s.regles))));
                    ui.colored_label(theme::tone(ui, theme::Tone::Orange), t("Pour appliquer les nouvelles règles aux fichiers déjà présents, relancez l'analyse : elle vous proposera les nouveaux noms."));
                    }
                    4 => {
                    theme::checkbox(ui, &mut s.maj, t("Au démarrage, rechercher une nouvelle version de l'application"));
                    theme::checkbox(ui, &mut s.nouveautes, t("Au démarrage, signaler les nouvelles vidéos de jw.org depuis la dernière visite"));
                    theme::line_of(ui, |ui| {
                        ui.label(t("Au démarrage, rechercher sur jw.org :"));
                        let choices = [("demander", t("Toujours demander")), ("toujours", t("Toujours")), ("jamais", t("Jamais"))];
                        let current = choices.iter().find(|c| c.0 == s.scan_demarrage).map_or("", |c| t(c.1));
                        egui::ComboBox::from_id_salt("s_scan").selected_text(current).show_ui(ui, |ui| {
                            for (k, n) in choices { ui.selectable_value(&mut s.scan_demarrage, k.to_string(), t(n)); }
                        });
                    });
                    }
                    5 => {
                    theme::checkbox(ui, &mut s.activite_auto, t("Ouvrir la fenêtre « Activité » toute seule au début d'une analyse ou d'un contrôle"));
                    hint(ui, t("La fenêtre Activité (Outils › Activité, Ctrl+J) montre en direct le déroulement de l'analyse et du contrôle, avec la progression et un bouton Annuler."));
                    ui.separator();
                    ui.label(theme::bold(ui, t("Journal")));
                    theme::checkbox(ui, &mut s.journal, t("Tenir un journal"));
                    hint(ui, t("Un seul fichier note les téléchargements, sous-titres, déplacements et erreurs, ainsi que les activités de la fenêtre Activité, avec la date."));
                    ui.add_enabled_ui(s.journal, |ui| {
                        ui.label(t("Format du journal :"));
                        for (key, name) in [("csv", "CSV : tableau à ouvrir dans Excel"), ("txt", "Texte (.txt) : une ligne lisible par opération"), ("html", "Page web (.html) : tableau à ouvrir dans un navigateur")] {
                            ui.radio_value(&mut s.journal_format, key.to_string(), t(name));
                        }
                    });
                    { let cur = crate::journals::ops_dir(s); journal_place(ui, &mut s.dossier_journal, cur, t("Enregistré dans : "), t("Dossier du journal"), t("Dossier racine")); }
                    hint(ui, t("Après un changement de format, l'application propose de convertir l'ancien journal, puis de l'effacer."));
                    ui.separator();
                    ui.label(theme::bold(ui, t("Nettoyage")));
                    hint(ui, t("Les journaux supprimés ne vont pas dans la corbeille."));
                    ui.horizontal_wrapped(|ui| {
                        if big(ui, true, Icon::Trash, t("Supprimer le journal actuel")) { jdel = Some(false); }
                        if big(ui, true, Icon::Broom, t("Supprimer tous les journaux…")) { jdel = Some(true); }
                    });
                    }
                    _ => {
                        ui.label(theme::bold(ui, t("Apparence")));
                        ui.horizontal(|ui| {
                            for (key, name) in [("systeme", t("Comme Windows")), ("clair", t("Clair")), ("sombre", t("Sombre"))] {
                                if ui.radio(s.theme == key, t(name)).clicked() { s.theme = key.into(); theme::choose(ui.ctx(), key); }
                            }
                        });
                        ui.add_space(6.0);
                        ui.label(theme::bold(ui, t("Langue de l'application")));
                        let current = if s.langue_interface == "auto" { t("Comme Windows") } else { i18n::LANGUAGES.iter().find(|l| l.0 == s.langue_interface).map_or("", |l| l.1) };
                        egui::ComboBox::from_id_salt("s_ui_lang").selected_text(current).width(220.0).show_ui(ui, |ui| {
                            for (code, name) in std::iter::once(("auto", t("Comme Windows"))).chain(i18n::LANGUAGES) {
                                if ui.selectable_label(s.langue_interface == code, name).clicked() { s.langue_interface = code.into(); i18n::set(code); }
                            }
                        });
                        hint(ui, t("La langue des vidéos se choisit avec le bouton « Langue » en haut de la fenêtre principale."));
                    }
                }
            });
        }, |ui| bottom_right(ui, |ui| {
            cancel = cancel_button(ui);
            save = theme::primary(ui, true, Icon::Save, t("Enregistrer")).clicked();
            if shown == 3 { defaults = big(ui, true, Icon::Reset, t("Règles par défaut")); }
        }));
        if defaults { self.s.regles.clear(); }
        if empty_cache { self.open_cache_window(); }
        if let Some(all) = jdel {
            let files = if all { crate::journals::found(&self.s) } else { crate::journals::current(&self.s) };
            if files.is_empty() { self.ui.notice = Some((t("Journal"), t("Aucun journal à supprimer.").into())); } else { self.ui.journal_delete = Some((files, all)); }
        }
        if !(save || cancel || !open_flag) { return; }
        self.ui.settings = false;
        let Some(old) = self.ui.backup.take() else { return };
        if !save {
            theme::choose(ctx, &old.theme);
            i18n::set(&old.langue_interface);
            self.s = old;
            return;
        }
        let _ = self.s.save();
        self.index = present::scan(&self.s.dossier);
        self.refresh();
        // Nouveau format : proposer de convertir l'ancien journal.
        let convert_log = if old.journal_format != self.s.journal_format {
            let from = crate::journals::file(&old);
            (from.metadata().map_or(0, |m| m.len()) > 0).then(|| (from, crate::journals::file(&self.s)))
        } else { None };
        if let Some((from, to)) = convert_log { self.ui.journal_convert = Some((from, to, false, String::new())); }
        if old.audiodescription != self.s.audiodescription { self.reset_language(); } else { self.load_tree(); }
        self.status = if old.regles != self.s.regles || old.rangement != self.s.rangement || old.modele_dossier != self.s.modele_dossier {
            t("Règles de nommage ou rangement modifiés. Cliquez sur « Analyser le dossier racine » pour renommer ou déplacer les vidéos déjà présentes.").into()
        } else { t("Paramètres enregistrés.").into() };
        // Le nouveau fichier est créé tout de suite.
        if old.journal_format != self.s.journal_format { self.note(tf("Journal au format {0}.", &[&crate::journals::kind(&self.s).to_uppercase()])); }
    }

    /// Après un changement de format : d'abord convertir ou non, puis effacer ou non l'ancien fichier.
    fn journal_convert_window(&mut self, ctx: &egui::Context) {
        let Some((old, new, step, message)) = self.ui.journal_convert.as_mut() else { return };
        let (mut yes, mut no, mut open_flag) = (false, false, true);
        let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let erase = *step;
        shell_small(ctx, t("Journal"), "journal_convert", &mut open_flag, |ui| {
            if !message.is_empty() { ui.label(message.as_str()); }
            if erase {
                ui.label(tf("Effacer l'ancien fichier « {0} » ? Il ne passera pas par la corbeille.", &[&name(old)]));
            } else {
                ui.label(tf("Conserver l'ancien journal « {0} » et le convertir dans le nouveau format (« {1} ») ?", &[&name(old), &name(new)]));
            }
        }, |ui| bottom_right(ui, |ui| {
            if erase {
                no = big(ui, true, Icon::Save, t("Conserver"));
                yes = danger(ui, true, t("Effacer"));
            } else {
                no = big(ui, true, Icon::X, t("Non"));
                yes = big(ui, true, Icon::Swap, t("Oui, convertir"));
            }
        }));
        // La croix et Échap arrêtent là : rien n'est effacé.
        if !open_flag { self.ui.journal_convert = None; return; }
        if !(yes || no) { return; }
        if erase {
            if yes && crate::journals::remove(std::slice::from_ref(old)) > 0 { self.ui.notice = Some((t("Journal"), tf("Suppression impossible : {0}", &[&old.display()]))); }
            self.ui.journal_convert = None;
            return;
        }
        if yes {
            match crate::journals::convert(old, new) {
                Ok(n) => *message = tf("{0} ligne(s) converties.", &[&n]),
                Err(e) => {
                    let text = tf("Conversion impossible : {0}", &[&e]);
                    self.ui.journal_convert = None;
                    self.ui.notice = Some((t("Journal"), text));
                    return;
                }
            }
        }
        *step = true;
    }

    fn links_window(&mut self, ctx: &egui::Context) {
        let Some(text) = self.ui.links.as_mut() else { return };
        let (mut show, mut close) = (false, false);
        let mut open = true;
        let (v, c) = parse_links(text);
        let found = v.len() + c.len() + page_links(text).len();
        shell(ctx, t("Télécharger un lien jw.org"), "links", &mut open, false, |ui| {
            ui.label(t("Collez un ou plusieurs liens de vidéos ou de catégories (un par ligne)."));
            let height = (ui.available_height() - 30.0).max(80.0);
            egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink([false, false]).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(text).desired_width(f32::INFINITY).desired_rows((height / 18.0) as usize));
            });
            ui.label(tf("{0} lien(s) reconnu(s).", &[&found]));
        }, |ui| bottom_right(ui, |ui| { close = close_button(ui); show = big(ui, found > 0, Icon::Eye, t("Afficher")); }));
        close |= !open;
        if show && self.busy.is_none() { if let Some(t) = self.ui.links.take() { self.open_links(&t); } }
        if close { self.ui.links = None; }
    }

    fn export_window(&mut self, ctx: &egui::Context) {
        let Some((mut source, mut filter, mut retired, mut unknown)) = self.ui.export else { return };
        let (mut go, mut close) = (false, false);
        let mut open = true;
        shell_medium(ctx, t("Exporter une liste"), "export", &mut open, |ui| {
            ui.label(t("Quelles vidéos ?"));
            ui.radio_value(&mut source, Source::Shown, tf("Les vidéos affichées dans la liste ({0})", &[&self.rows.len()]));
            ui.radio_value(&mut source, Source::Checked, t("Les vidéos cochées"));
            ui.radio_value(&mut source, Source::All, t("Tout le catalogue jw.org"));
            ui.radio_value(&mut source, Source::Folder, t("Les vidéos présentes dans le dossier racine"));
            ui.radio_value(&mut source, Source::Orphans, t("Les vidéos retirées de jw.org ou non reconnues"));
            if source == Source::Orphans {
                ui.horizontal(|ui| { theme::checkbox(ui, &mut retired, t("Retirées")); theme::checkbox(ui, &mut unknown, t("Non reconnues")); });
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
            theme::checkbox(ui, &mut self.s.export_groupe, t("Grouper par catégorie"));
            ui.horizontal(|ui| {
                ui.label(t("Format :"));
                ui.radio_value(&mut self.s.export_format, "pdf".to_string(), "PDF");
                ui.radio_value(&mut self.s.export_format, "xlsx".to_string(), "Excel (.xlsx)");
            });
            ui.label(t("Dossier des exports (par défaut, le dossier racine) :"));
            theme::line_of(ui, |ui| {
                let mut shown = if self.s.export_dossier.trim().is_empty() { self.s.dossier.clone() } else { self.s.export_dossier.clone() };
                if ui.add(egui::TextEdit::singleline(&mut shown).desired_width(420.0)).changed() { self.s.export_dossier = shown.clone(); }
                if big(ui, true, Icon::Folder, t("Parcourir…")) { browse(&mut shown, t("Dossier des exports")); self.s.export_dossier = shown; }
                if self.s.export_dossier == self.s.dossier { self.s.export_dossier.clear(); }
            });
            theme::checkbox(ui, &mut self.s.ouvrir_export, t("Ouvrir le fichier après l'export"));
            ui.collapsing(t("Contenu du PDF"), |ui| {
                theme::checkbox(ui, &mut self.s.pdf_titre, t("Titre"));
                ui.add(egui::TextEdit::singleline(&mut self.s.pdf_titre_texte).desired_width(350.0));
                theme::checkbox(ui, &mut self.s.pdf_date, t("Date"));
                theme::checkbox(ui, &mut self.s.pdf_racine, t("Dossier racine"));
                theme::checkbox(ui, &mut self.s.pdf_resume, t("Résumé"));
                theme::checkbox(ui, &mut self.s.pdf_sommaire, t("Sommaire"));
            });
        }, |ui| bottom_right(ui, |ui| { close = close_button(ui); go = big(ui, true, Icon::Upload, t("Exporter")); }));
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
    theme::choice_box(ui, Icon::Bin, Kind::Normal, t("Mettre à la corbeille"), |ui| {
        ui.label(t("Les fichiers vont dans la corbeille : vous pouvez les récupérer. Si votre dossier est dans Box, Box les garde aussi dans sa propre corbeille. Un fichier restauré est rangé dans « _Restaurés après suppression »."));
    });
    theme::choice_box(ui, Icon::Trash, Kind::Danger, t("Supprimer définitivement"), |ui| {
        ui.label(t("Les fichiers sont effacés tout de suite."));
        ui.label(theme::warning(ui, t("⚠ Impossible à annuler : les fichiers ne pourront plus être récupérés.")));
    });
}

/// Bouton de suppression définitive, en rouge.
fn danger(ui: &mut egui::Ui, enabled: bool, text: impl Into<String>) -> bool {
    theme::button(ui, enabled, Icon::Trash, &text.into(), Kind::Danger).clicked()
}

/// Taille unique de toutes les fenêtres : elle suit seulement celle de l'application.
pub(crate) fn win_size(ctx: &egui::Context) -> egui::Vec2 {
    let screen = ctx.screen_rect().size();
    egui::vec2((screen.x - 80.0).clamp(480.0, 900.0), (screen.y - 140.0).clamp(280.0, 560.0))
}

/// Fenêtre standard : toujours de la même taille, centrée, le contenu défile et les boutons restent en bas à droite.
/// `scroll` : le contenu défile verticalement ; sinon il gère lui-même sa hauteur (tableaux, journal).
pub(crate) fn shell(ctx: &egui::Context, title: &str, id: &str, open: &mut bool, scroll: bool,
                    body: impl FnOnce(&mut egui::Ui), buttons: impl FnOnce(&mut egui::Ui)) {
    shell_sized(ctx, title, id, open, scroll, win_size(ctx), body, buttons);
}

/// Petite fenêtre pour une question courte (Oui/Non, confirmation, message) : toujours la même petite taille.
pub(crate) fn shell_small(ctx: &egui::Context, title: &str, id: &str, open: &mut bool,
                          body: impl FnOnce(&mut egui::Ui), buttons: impl FnOnce(&mut egui::Ui)) {
    let screen = ctx.screen_rect().size();
    let size = egui::vec2((screen.x - 80.0).clamp(300.0, 460.0), (screen.y - 140.0).clamp(150.0, 185.0));
    shell_sized(ctx, title, id, open, true, size, body, buttons);
}

/// Fenêtre de suppression : assez grande pour lire les deux explications et l'avertissement sans défiler.
pub(crate) fn shell_delete(ctx: &egui::Context, title: &str, id: &str, open: &mut bool,
                           body: impl FnOnce(&mut egui::Ui), buttons: impl FnOnce(&mut egui::Ui)) {
    let screen = ctx.screen_rect().size();
    let size = egui::vec2((screen.x - 80.0).clamp(300.0, 640.0), (screen.y - 140.0).clamp(260.0, 400.0));
    shell_sized(ctx, title, id, open, true, size, body, buttons);
}

/// Fenêtre un peu plus haute que la petite : Exporter, Bug ou amélioration, Supprimer plusieurs fichiers, À propos (explications et boutons toujours lisibles).
pub(crate) fn shell_medium(ctx: &egui::Context, title: &str, id: &str, open: &mut bool,
                           body: impl FnOnce(&mut egui::Ui), buttons: impl FnOnce(&mut egui::Ui)) {
    let screen = ctx.screen_rect().size();
    let size = egui::vec2((screen.x - 80.0).clamp(300.0, 600.0), (screen.y - 140.0).clamp(260.0, 380.0));
    shell_sized(ctx, title, id, open, true, size, body, buttons);
}

/// La fenêtre qu'Échap vient de désigner.
pub(crate) fn escape_id() -> egui::Id { egui::Id::new("escape_window") }

/// Échap sur cette fenêtre : même effet que sa croix (donc que « Fermer » ou « Annuler »).
fn escaped(ctx: &egui::Context, id: &str, open: &mut bool) {
    if ctx.data(|d| d.get_temp::<egui::Id>(escape_id())) == Some(egui::Id::new(id)) {
        *open = false;
        ctx.data_mut(|d| d.remove::<egui::Id>(escape_id()));
    }
}

fn shell_sized(ctx: &egui::Context, title: &str, id: &str, open: &mut bool, scroll: bool, size: egui::Vec2,
               body: impl FnOnce(&mut egui::Ui), buttons: impl FnOnce(&mut egui::Ui)) {
    escaped(ctx, id, open);
    if !*open { return; }
    // Bandeau de titre et marges compris, la fenêtre garde la taille d'avant.
    let outer = size + egui::vec2(12.0, 46.0);
    let v = ctx.style().visuals.clone();
    let frame = egui::Frame::none().fill(v.window_fill).rounding(v.window_rounding).stroke(v.window_stroke).shadow(v.window_shadow);
    egui::Window::new(title).id(egui::Id::new(id)).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .title_bar(false).frame(frame).resizable(false).fixed_size(outer).show(ctx, |ui| {
        ui.set_min_size(outer);
        ui.set_max_size(outer);
        let side = |top: f32, bottom: f32| egui::Frame::none().inner_margin(egui::Margin { left: 16.0, right: 16.0, top, bottom });
        egui::TopBottomPanel::top(egui::Id::new(id).with("title")).frame(side(10.0, 9.0)).show_separator_line(true).show_inside(ui, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (r, cross) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
                if cross.hovered() { ui.painter().rect_filled(r, 6.0, ui.visuals().selection.bg_fill); }
                let stroke = egui::Stroke::new(1.5_f32, ui.visuals().text_color());
                for d in [egui::vec2(5.0, 5.0), egui::vec2(5.0, -5.0)] { ui.painter().line_segment([r.center() - d, r.center() + d], stroke); }
                if cross.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { *open = false; }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.add(egui::Label::new(theme::bold(ui, title).size(17.0)).truncate().selectable(false)); });
            });
        });
        egui::TopBottomPanel::bottom(egui::Id::new(id).with("buttons")).frame(side(3.0, 9.0)).show_separator_line(true).show_inside(ui, buttons);
        egui::CentralPanel::default().frame(side(10.0, 6.0)).show_inside(ui, |ui| {
            if scroll { egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, body); } else { body(ui); }
        });
    });
}

/// Assombrit l'appli derrière une fenêtre ouverte ; les clics n'y passent plus.
// PanelResizeLine : seul rang entre les panneaux et les fenêtres.
pub(crate) fn dim(ctx: &egui::Context) {
    let rect = ctx.screen_rect();
    egui::Area::new(egui::Id::new("dim")).order(egui::Order::PanelResizeLine).fixed_pos(rect.min).show(ctx, |ui| {
        ui.allocate_rect(rect, egui::Sense::click_and_drag());
        ui.painter().rect_filled(rect, 0.0, egui::Color32::from_rgba_unmultiplied(11, 23, 38, 115));
    });
}

/// Boutons des fenêtres, à la taille de ceux de la barre principale.
fn big(ui: &mut egui::Ui, enabled: bool, icon: Icon, text: impl Into<String>) -> bool {
    theme::button(ui, enabled, icon, &text.into(), Kind::Normal).clicked()
}
/// Boutons en bas à droite, côte à côte : le premier ajouté est le plus à droite (« Fermer » ou « Annuler »).
pub(crate) fn bottom_right(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(6.0);
    theme::right_row(ui, add);
}
pub(crate) fn close_button(ui: &mut egui::Ui) -> bool { big(ui, true, Icon::X, t("Fermer")) }
fn cancel_button(ui: &mut egui::Ui) -> bool { big(ui, true, Icon::Undo, t("Annuler")) }

#[cfg(test)]
mod tests {
    #[test]
    fn filter() {
        use super::matches;
        assert!(matches("Jéhovah aide les traducteurs", "jého* traduc*"));
        assert!(matches("La traduction de la Bible", "traduc* bible"));
        assert!(matches("L’amour ne disparaît jamais", "amou*"));
        assert!(!matches("La retraduction", "traduc*"));
        assert!(matches("La retraduction", "traduc"));
        assert!(matches("La retraduction", "*tion"));
        assert!(matches("Porte-à-porte", "porte-à*"));
        assert!(!matches("Une journée", "traduc*"));
    }

    #[test]
    fn links() {
        let (v, c) = super::parse_links("https://www.jw.org/finder?wtlocale=F&lank=pub-thv_F_1_VIDEO https://www.jw.org/fr/bibliotheque/videos/#fr/categories/ChildrenSongs");
        assert_eq!(v, ["pub-thv_1_VIDEO"]);
        assert_eq!(c, ["ChildrenSongs"]);
    }
}
