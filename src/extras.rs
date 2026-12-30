//! Étapes 5 à 7 : vérification, nouveautés, recherche, liens, exports. Les fenêtres sont dans windows.rs et settings_window.rs.
use crate::i18n::{t, tf};
use crate::{publications, analyse, api::{self, Media}, catalog::{self, Catalog}, download, export::{self, Filter, Source}, find, names_of, picks_of, plan, set_checked, theme, i18n, update,
            settings::Settings, verify, App, Msg};
use crate::icons::{Icon, Kind};
use eframe::egui;
use std::{collections::HashSet, path::{Path, PathBuf}, sync::{atomic::AtomicBool, mpsc, Arc, Mutex}, thread};

pub type Videos = Vec<(Media, Vec<String>)>;

/// Fenêtre « Nouvelles vidéos » : les vidéos des 30 derniers jours, filtrées par période.
pub(crate) struct News { pub list: Videos, pub days: i64, pub changed: usize, pub since_visit: usize, pub updated_only: bool }

impl News {
    /// Les vidéos publiées (ou seulement mises à jour) depuis `days` jours : leurs numéros dans la liste.
    pub(crate) fn shown(&self, days: i64, updated_only: bool) -> Vec<usize> {
        let cutoff = days_ago(days);
        let keep = |m: &Media| if updated_only { m.updated().map_or(false, |d| d >= cutoff) } else { m.news_date().get(..10).map_or(false, |d| d >= cutoff.as_str()) };
        (0..self.list.len()).filter(|&i| keep(&self.list[i].0)).collect()
    }
}

/// Une ligne de la fenêtre « Activité » : l'heure, le type d'opération (pastille) et le texte.
pub(crate) struct LogLine { pub time: String, pub kind: &'static str, pub text: String }

/// Fenêtre d'un message : icône et titre à gauche, l'essentiel en gras puis le détail à droite.
pub(crate) struct Notice { pub icon: Icon, pub title: &'static str, pub head: &'static str, pub text: String }

/// Téléchargement à confirmer : les fichiers, leur taille, et (place libre, taille du disque) si elles sont connues.
pub(crate) struct Confirm { pub jobs: Vec<download::Job>, pub size: u64, pub space: Option<(u64, u64)> }

/// Date et heure locales (jour, mois, année, heures, minutes, secondes).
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
        let n = crate::unix::now();
        (n.2, n.1, n.0, n.3, n.4, n.5)
    }
}

/// Heure actuelle « HH:MM:SS ».
pub(crate) fn clock() -> String { let n = local_now(); format!("{:02}:{:02}:{:02}", n.3, n.4, n.5) }

/// Date et heure actuelles « AAAA-MM-JJ HH:MM:SS », comme dans le journal.
fn stamp() -> String { let n = local_now(); format!("{}-{:02}-{:02} {:02}:{:02}:{:02}", n.2, n.1, n.0, n.3, n.4, n.5) }

/// Date (AAAA-MM-JJ, UTC) d'il y a `n` jours.
pub(crate) fn days_ago(n: i64) -> String {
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
    pub(crate) confirm: Option<Confirm>,
    pub ask_news: bool,
    pub(crate) news: Option<News>,
    /// La recherche de nouveautés vient du démarrage de l'application.
    pub(crate) news_startup: bool,
    pub(crate) settings: bool,
    pub(crate) page: u8, // onglet des Paramètres (voir TABS)
    pub(crate) manual: bool,
    pub(crate) submenu: u32,
    /// Actions demandées pour les fichiers cochés de la liste (les autres : la ligne courante).
    pub(crate) many_cmds: Vec<crate::commands::Cmd>,
    /// Touche Suppr : demander s'il faut supprimer la ligne courante ou les fichiers cochés.
    pub(crate) which: bool,
    pub(crate) about: bool,
    /// Suppression groupée : (vidéos, 0 tout / 1 vidéos / 2 sous-titres)
    pub(crate) many: Option<(Vec<PathBuf>, u8, bool, bool)>,
    pub(crate) update: Option<update::Release>,
    /// (amélioration plutôt que bug, message)
    pub(crate) feedback: Option<(bool, String)>,
    pub(crate) backup: Option<Settings>,
    /// Paramètres : le nouveau dossier racine semble être celui de JW Library, question en cours.
    pub(crate) library: bool,
    pub(crate) reorder: Option<crate::after::Reorder>,
    /// Question du premier lancement : nombre de vidéos à déplacer dans le dossier « Vidéo ».
    pub(crate) move_videos: Option<usize>,
    pub(crate) subs: Option<crate::after::Subs>,
    /// « Sous-titres seuls » : vidéos sans sous-titres sur jw.org, pour la confirmation.
    pub(crate) without_subs: usize,
    /// Montrer les propositions dès la fin de l'analyse (demandée depuis la question ci-dessus).
    pub(crate) show_report: bool,
    pub(crate) sample: String,
    pub(crate) notice: Option<Notice>,
    pub(crate) links: Option<String>,
    /// Nouveautés à montrer au premier lancement après une mise à jour (vide : aucune).
    pub(crate) whats_new: Vec<(String, Vec<String>)>,
    pub(crate) history: bool,
    /// Type de proposition affiché seul (None : tous).
    pub(crate) report_kind: Option<&'static str>,
    /// Version choisie dans l'historique.
    pub(crate) history_page: usize,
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
    pub(crate) log: Vec<LogLine>,
    /// Type de l'opération suivie, son nom, et l'heure de fin de la dernière.
    pub(crate) log_kind: &'static str,
    pub(crate) doing: String,
    pub(crate) ended: String,
    /// Derniers chiffres : vidéos vérifiées, puis (fichiers téléchargés, erreurs).
    pub(crate) seen: Option<usize>,
    pub(crate) downloaded: Option<(usize, usize)>,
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

pub(crate) const LAYOUTS: [(&str, &str); 5] = [
    ("racine", "Tout dans le dossier racine"),
    ("virgule", "Un dossier « Catégorie, Sous-catégorie »"),
    ("imbrique", "Un dossier Catégorie, contenant un dossier Sous-catégorie"),
    ("categorie", "Un dossier par catégorie seulement"),
    ("modele", "Modèle personnalisé"),
];

impl Panels {
    pub(crate) fn notice(&mut self, icon: Icon, title: &'static str, head: &'static str, text: impl Into<String>) {
        self.notice = Some(Notice { icon, title, head, text: text.into() });
    }
    /// Une opération commence : son nom s'affiche dans « Activité ».
    pub(crate) fn doing(&mut self, kind: &'static str, what: impl Into<String>) { self.log_kind = kind; self.doing = what.into(); }
}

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

/// Ce que donne chaque lien collé.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum LinkKind { Video, Category, Page, Unknown }

/// Les liens collés, un par un, avec la clé trouvée (ou le texte s'il n'est pas reconnu).
pub(crate) fn link_kinds(text: &str) -> Vec<(LinkKind, String)> {
    let mut out: Vec<(LinkKind, String)> = Vec::new();
    for word in text.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|w| !w.is_empty()) {
        let (videos, cats) = parse_links(word);
        let found: Vec<(LinkKind, String)> = videos.into_iter().map(|k| (LinkKind::Video, k)).chain(cats.into_iter().map(|k| (LinkKind::Category, k))).collect();
        let found = if !found.is_empty() { found } else { vec![(if page_links(word).is_empty() { LinkKind::Unknown } else { LinkKind::Page }, word.to_string())] };
        for f in found { if !out.contains(&f) { out.push(f); } }
    }
    out
}

/// Nombre de liens qui peuvent être ouverts.
pub(crate) fn open_links_count(text: &str) -> usize { link_kinds(text).iter().filter(|x| x.0 != LinkKind::Unknown).count() }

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

/// (place libre, taille) du disque d'un dossier.
#[cfg(windows)]
pub(crate) fn free_space(dir: &Path) -> Option<(u64, u64)> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" { fn GetDiskFreeSpaceExW(path: *const u16, free: *mut u64, total: *mut u64, all: *mut u64) -> i32; }
    let path: Vec<u16> = dir.ancestors().find(|p| p.is_dir())?.as_os_str().encode_wide().chain(Some(0)).collect();
    let (mut free, mut total, mut all) = (0, 0, 0);
    (unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, &mut total, &mut all) } != 0).then_some((free, total))
}
#[cfg(not(windows))]
pub(crate) fn free_space(dir: &Path) -> Option<(u64, u64)> { crate::unix::free_space(dir) }

const SAMPLE: &str = "Jésus : « Que ton Royaume vienne ! » Pourquoi prier ? Ce que dit la Bible";

/// Où est enregistré le journal : le chemin, « Choisir… », « Par défaut » et « Ouvrir le dossier ».
pub(crate) fn journal_place(ui: &mut egui::Ui, custom: &mut String, current: PathBuf, pick: &str, default: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(current.display().to_string());
        if custom.trim().is_empty() { ui.label(egui::RichText::new(format!("({default})")).weak()); }
    });
    ui.horizontal_wrapped(|ui| {
        if theme::small_button(ui, true, Icon::Folder, t("Choisir un autre dossier…")).clicked() {
            let mut d = current.display().to_string();
            browse(&mut d, pick);
            if Path::new(&d).is_dir() { *custom = d; }
        }
        if theme::small_button(ui, !custom.trim().is_empty(), Icon::Reset, t("Dossier par défaut")).clicked() { custom.clear(); }
        if theme::small_button(ui, current.is_dir(), Icon::ShowFolder, t("Ouvrir le dossier")).clicked() { open(&current); }
    });
}

/// Un chemin que l'on peut couper après chaque « \\ » ou « / » : dans le panneau étroit, il passe à la ligne aux bons endroits.
pub(crate) fn fold(path: &str) -> String { path.replace('\\', "\\\u{200b}").replace('/', "/\u{200b}").replace('_', "_\u{200b}") }

/// Texte discret en bas à gauche, à ajouter après les boutons.
pub(crate) fn foot(ui: &mut egui::Ui, text: &str) {
    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.add(egui::Label::new(egui::RichText::new(text).size(13.0).color(theme::tone(ui, theme::Tone::Muted))).truncate()); });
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
        if picks.is_empty() && self.chosen.is_empty() { self.status = t("Rien n'est coché.").into(); return; }
        let (chosen, excluded) = (self.chosen.values().cloned().collect::<Vec<_>>(), self.excluded.clone());
        self.status = t("Préparation…").into();
        self.ui.doing("Téléchargement", t("Préparation du téléchargement"));
        self.task(move |s, cancel, send| {
            match plan::collect(&s, picks, chosen, &excluded, &cancel, &|t| send(Msg::Status(t))) {
                Ok(videos) => send(Msg::Planned(plan::jobs(&s, videos))),
                Err(e) => send(Msg::Failed(tf("Téléchargement non lancé : {0}", &[&e]))),
            }
        });
    }

    /// Demande confirmation, avec la taille et la place libre.
    pub(crate) fn planned(&mut self, jobs: Vec<download::Job>) {
        // « Sous-titres seuls » : les vidéos pour lesquelles jw.org n'en propose pas sont notées, puis laissées.
        let (without, jobs): (Vec<_>, Vec<_>) = jobs.into_iter().partition(|j| j.script.is_some_and(|h| !h.sub) && j.sub_url.is_none());
        for j in &without { self.note(tf("Pas de sous-titres sur jw.org : « {0} ».", &[&j.title])); }
        self.ui.without_subs = without.len();
        if jobs.is_empty() {
            self.status = if without.is_empty() { t("Rien à télécharger : tout ce qui est coché est déjà là.").into() }
                else { tf("Rien à télécharger : {0} vidéo(s) sans sous-titres sur jw.org.", &[&without.len()]) };
            return;
        }
        let size: u64 = jobs.iter().filter(|j| !j.subs_only).map(|j| j.size).sum();
        self.status = t("En attente de confirmation.").into();
        self.ui.confirm = Some(Confirm { space: free_space(Path::new(self.s.dossier.trim())), jobs, size });
    }

    pub(crate) fn run_jobs(&mut self, jobs: Vec<download::Job>) {
        let root = PathBuf::from(self.s.dossier.trim());
        if let Err(e) = std::fs::create_dir_all(&root) { self.status = tf("Dossier inaccessible : {0}", &[&e]); return; }
        let o = download::Options {
            root, lang: self.s.langue.clone(), sub_format: self.s.format_sous_titres.clone(),
            settings: self.s.clone(),
            limit: if self.s.limite_vitesse { (self.s.vitesse_max.max(0.1) * 1048576.0) as u64 } else { 0 },
            parallel: self.s.simultanes as usize, rules: self.s.regles.clone(),
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.busy = Some(cancel.clone());
        self.progress = (0.0, String::new());
        self.ui.doing("Téléchargement", t("Téléchargement"));
        let (tx, c) = (Mutex::new(self.tx.clone()), self.ctx.clone());
        thread::spawn(move || download::run(jobs, o, &cancel, &|e| {
            if let Ok(t) = tx.lock() { let _ = t.send(Msg::Download(e)); }
            c.request_repaint();
        }));
    }

    /// Ajoute une ligne au journal des activités, avec l'heure. Le journal garde tout, jusqu'à ce qu'on le vide.
    pub(crate) fn note(&mut self, line: impl Into<String>) {
        let line = line.into();
        let kind = if self.ui.logging { self.ui.log_kind } else { "Information" };
        self.note_as(kind, line.clone(), line);
    }

    /// Comme `note`, avec le type de la pastille ; `line` : le texte complet, pour le fichier du journal.
    pub(crate) fn note_as(&mut self, kind: &'static str, text: String, line: String) {
        self.ui.log.push(LogLine { time: clock(), kind, text });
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
        self.ui.log.push(LogLine { time: clock(), kind: self.ui.log_kind, text: line });
        self.ui.log_progress = true;
    }

    /// Une opération longue commence : la fenêtre « Activité » s'ouvre si le réglage le demande, sinon elle reste à un clic.
    pub(crate) fn begin_activity(&mut self, kind: &'static str, what: &str) {
        self.ui.doing(kind, what);
        self.ui.logging = true;
        self.ui.log_progress = false;
        if self.s.activite_auto { self.ui.activity = true; }
        self.note(what);
    }

    /// L'opération suivie est finie (`ok`) ou arrêtée : on ajoute le bilan et on arrête de suivre.
    pub(crate) fn end_activity(&mut self, summary: &str, ok: bool) {
        for (i, l) in summary.lines().map(str::trim).filter(|l| !l.is_empty()).enumerate() {
            // Une seule pastille pour tout le bilan.
            self.note_as(if i > 0 { "" } else if ok { "Terminé" } else { "Arrêté" }, l.into(), l.into());
        }
        self.ui.logging = false;
        self.ui.log_progress = false;
        self.ui.ended = clock();
    }

    pub(crate) fn start_analysis(&mut self) {
        self.begin_activity("Analyse", t("Analyse du dossier racine"));
        self.report = None;
        self.ui.report_open = false;
        self.ui.show_report = false;
        self.task(|s, cancel, send| send(Msg::Analysis(analyse::analyse(&s, &cancel, &|t| send(Msg::Status(t))))));
    }

    pub(crate) fn start_verify(&mut self) {
        self.begin_activity("Contrôle", t("Contrôle de mes fichiers"));
        self.reread();
        self.report = None;
        self.ui.report_open = false;
        self.ui.show_report = false;
        self.task(|s, cancel, send| {
            let status = |t| send(Msg::Status(t));
            send(Msg::Analysis(Catalog::load(&s, true, &cancel, &status).and_then(|mut c| {
                publications::add_present(&mut c, &s)?;
                verify::check(&s, &c, true, &cancel, &status)
            })));
        });
    }

    pub(crate) fn start_news(&mut self, startup: bool) {
        self.begin_activity("Nouveautés", t("Recherche des nouveautés"));
        self.report = None;
        self.ui.report_open = false;
        self.ui.show_report = false;
        self.ui.news_startup = startup;
        self.task(|s, cancel, send| {
            let status = |t| send(Msg::Status(t));
            api::clear_cache();
            match Catalog::load(&s, s.audiodescription, &cancel, &status) {
                Ok(mut c) => {
                    let since_visit = catalog::new_keys(&s.langue, &c).len();
                    // Les vidéos publiées ces 30 derniers jours, d'après leur date de publication sur jw.org.
                    let cutoff = days_ago(30);
                    // Publiées ou mises à jour ces 30 derniers jours.
                    let mut list = c.ordered(|m| m.published.get(..10).map_or(false, |d| d >= cutoff.as_str()) || m.updated().map_or(false, |d| d >= cutoff));
                    status(t("Lecture des revues et des livres lus…").into());
                    let (recorded, new) = publications::news(&s.langue, &catalog::data_dir(), &cutoff, &days_ago(0));
                    list.extend(recorded.into_iter().map(|m| { let path = m.place.clone(); (m, path) }));
                    let since_visit = since_visit + new;
                    // Tri stable : les pistes d'une même publication restent dans l'ordre.
                    list.sort_by(|a, b| b.0.news_date().cmp(a.0.news_date()));
                    let updated = publications::add_present(&mut c, &s).and_then(|()| verify::check(&s, &c, false, &cancel, &status))
                        .ok().filter(|r| !r.rows.is_empty());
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
        self.status = tf("{0} publication(s) ces 30 derniers jours, {1} mise(s) à jour.", &[&list.len(), &changed]);
        self.end_activity(&self.status.clone(), true);
        if let Some(r) = &updated { self.flag(r); }
        self.ui.news = Some(News { list, days: 1, changed, since_visit, updated_only: false });
        self.report = updated;
    }

    pub(crate) fn start_search(&mut self) {
        let words = self.ui.filter.trim().to_string();
        if words.is_empty() { self.status = t("Tapez un ou plusieurs mots dans « Filtrer ».").into(); return; }
        self.ui.filter.clear();
        let what = tf("Recherche « {0} » dans tout jw.org", &[&words]);
        self.ui.doing("Recherche", what.clone());
        self.note_as("Recherche", what.clone(), what);
        self.task(move |s, cancel, send| {
            match Catalog::load(&s, s.audiodescription, &cancel, &|t| send(Msg::Status(t))) {
                Ok(c) => {
                    let list = c.ordered(|m| matches(&m.title, &words));
                    let msg = tf("Recherche « {0} » dans tout jw.org : {1} résultat(s).", &[&words, &list.len()]);
                    send(Msg::Found(list, msg, false));
                }
                Err(e) => send(Msg::Failed(tf("Recherche impossible : {0}", &[&e]))),
            }
        });
    }

    pub(crate) fn open_links(&mut self, text: &str) {
        if let Some(lang) = text.split("wtlocale=").nth(1).map(|x| x.chars().take_while(char::is_ascii_alphabetic).collect::<String>().to_uppercase()) {
            if !lang.is_empty() && lang != self.s.langue { self.s.langue = lang; self.reset_language(); }
        }
        let (videos, cats) = parse_links(text);
        let pages = page_links(&text.replace("&amp;", "&"));
        if videos.is_empty() && cats.is_empty() && pages.is_empty() {
            self.status = t("Aucun lien reconnu.").into();
            self.ui.notice(Icon::Link, t("Liens jw.org"), t("Aucun lien reconnu"), text.trim());
            return;
        }
        self.ui.doing("Recherche", t("Télécharger un lien jw.org"));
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
                if plan::leaves(&s.langue, &key, &base, s.audiodescription, false, &cancel, &mut leaves).is_err() { bad += 1; continue; }
                if leaves.is_empty() { leaves.push((key, base)); }
                for (leaf, path) in leaves {
                    match api::category_media(&s.langue, &leaf) {
                        Ok(m) => list.extend(m.into_iter().map(|m| (m, path.clone()))),
                        Err(_) => bad += 1,
                    }
                }
            }
            let mut msg = tf("{0} fichier(s) trouvé(s) depuis le(s) lien(s).", &[&list.len()]);
            if bad > 0 { msg.push_str(&tf(" {0} lien(s) introuvable(s) dans cette langue.", &[&bad])); }
            if list.is_empty() { send(Msg::Failed(tf("Liens : rien trouvé dans la langue {0}. {1} lien(s) introuvable(s).", &[&s.langue, &bad]))); return; }
            send(Msg::Found(list, msg, true));
        });
    }

    /// « Exporter en Excel » (clic droit) : dans le dossier des exports, puis le fichier s'ouvre.
    pub(crate) fn export_selection(&mut self, videos: Videos) {
        self.ui.doing("Export", t("Exporter une liste"));
        self.task(move |mut s, _, send| {
            s.export_format = "xlsx".into();
            let entries = export::from_media(&s, &videos, Filter::All);
            let result = if entries.is_empty() { Err(t("rien à exporter avec ces choix").into()) }
                else { export::write(&entries, &s, t("Fichiers de jw.org"), &download::now()) };
            match result {
                Ok(path) => { open(&path); send(Msg::Exported(tf("Export terminé : {0} fichier(s). {1}", &[&entries.len(), &path.display()]))); }
                Err(e) => send(Msg::Failed(tf("Export impossible : {0}", &[&e]))),
            }
        });
    }

    pub(crate) fn start_export(&mut self, source: Source, filter: Filter, retired: bool, unknown: bool) {
        let shown: Videos = self.rows.iter().filter(|r| matches(&r.m.title, &self.ui.filter)).map(|r| (r.m.clone(), r.path.clone())).collect();
        let mut picks = Vec::new();
        picks_of(&self.roots, &[], &mut picks);
        let (chosen, excluded) = (self.chosen.values().cloned().collect::<Vec<_>>(), self.excluded.clone());
        self.ui.doing("Export", t("Exporter une liste"));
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
                        let mut c = Catalog::load(&s, true, &cancel, &status)?;
                        publications::add_present(&mut c, &s)?;
                        let mut e = export::from_folder(&s, &c, &cancel, &status)?;
                        if source == Source::Orphans {
                            e.retain(|x| (retired && x.status == "Retirée de jw.org") || (unknown && x.status == "Non reconnue"));
                        }
                        e
                    }
                };
                if entries.is_empty() { return Err(t("rien à exporter avec ces choix").into()); }
                let what = match source {
                    Source::Shown => "fichiers affichés", Source::Checked => "fichiers cochés", Source::All => "catalogue complet de jw.org",
                    Source::Folder => "fichiers présents dans le dossier racine", Source::Orphans => "fichiers retirés ou non reconnus",
                };
                status(t("Création du fichier…").into());
                Ok((export::write(&entries, &s, t(what), &download::now())?, entries.len()))
            })();
            match result {
                Ok((path, n)) => {
                    if s.ouvrir_export { open(&path); }
                    send(Msg::Exported(tf("Export terminé : {0} fichier(s). {1}", &[&n, &path.display()])));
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
        ui.menu_button(t("Cocher"), |ui| {
            roomy(ui);
            item(ui, Cmd::CheckAll, &sel, true, &mut out);
            item(ui, Cmd::UncheckAll, &sel, true, &mut out);
            ui.separator();
            for c in [Cmd::CheckList, Cmd::UncheckList, Cmd::CheckMissing, Cmd::ShowSelection] { item(ui, c, &sel, true, &mut out); }
            ui.separator();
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
                theme::sub_menu(ui, Icon::Play, t("Langue des vidéos et des audios"), |ui| {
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

    pub(crate) fn filter_bar(&mut self, ui: &mut egui::Ui) {
        let (checked, _, picks) = self.checked;
        ui.horizontal(|ui| {
            let text = if checked > 0 { format!("{} ({checked})", t("Voir les fichiers cochés")) } else { t("Voir les fichiers cochés").to_string() };
            if theme::small_button(ui, checked > 0 || picks > 0, Icon::Eye, &text)
                .on_hover_text(tf("Afficher tous les fichiers cochés, de toutes les catégories ({0}).", &[&crate::keys::text(&crate::keys::SHOW_SELECTION)]))
                .on_disabled_hover_text(t("Aucun fichier coché.")).clicked() { self.ui.cmds.push(crate::commands::Cmd::ShowSelection); }
            let shown = !self.rows.is_empty() || !self.current.is_empty();
            if theme::small_button(ui, shown, Icon::X, t("Vider la liste"))
                .on_hover_text(t("Vider la liste affichée et le filtre. Les coches et les fichiers ne changent pas."))
                .on_disabled_hover_text(t("La liste est déjà vide.")).clicked() { self.clear_list(); }
            ui.label(t("Filtrer :"));
            // La place qui reste après le bouton de recherche.
            let width = (ui.available_width() - 250.0).clamp(110.0, 260.0);
            let field = ui.add(egui::TextEdit::singleline(&mut self.ui.filter).desired_width(width).hint_text(t("mots du titre…"))
                .margin(egui::Margin { left: 4.0, right: 20.0, top: 2.0, bottom: 2.0 }))
                .on_hover_text(tf("Filtrer : ne garde dans la liste affichée que les titres contenant ces mots ({0}).\n« traduc* » : les mots qui commencent par « traduc ».", &[&crate::keys::text(&crate::keys::FILTER)]));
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
            let search = theme::small_button(ui, self.busy.is_none(), Icon::SearchAll, t("Chercher partout"))
                .on_hover_text(tf("Cherche ces mots dans tout le catalogue de jw.org, pas seulement dans la liste affichée ({0}, ou Entrée dans le champ).", &[&crate::keys::text(&crate::keys::SEARCH_ALL)]));
            if (search.clicked() || enter) && self.busy.is_none() { self.start_search(); }
        });
    }

    pub(crate) fn path_of_current(&self) -> Vec<String> { plan::two(&names_of(&self.roots, &self.current)) }

    pub(crate) fn whole_checked(&mut self) -> bool { find(&mut self.roots, &self.rows_key).map_or(false, |n| n.checked) }

}

/// Explication des deux façons de supprimer, côte à côte, avec un avertissement en rouge pour la définitive.
pub(crate) fn delete_help(ui: &mut egui::Ui) {
    ui.columns(2, |cols| {
        theme::choice_box(&mut cols[0], Icon::Bin, Kind::Normal, t("Mettre à la corbeille"), |ui| {
            ui.label(t("Les fichiers vont dans la corbeille : vous pouvez les récupérer. Si votre dossier est dans Box, Box les garde aussi dans sa propre corbeille. Un fichier restauré est rangé dans « _Restaurés après suppression »."));
        });
        theme::choice_box(&mut cols[1], Icon::Trash, Kind::Danger, t("Supprimer définitivement"), |ui| {
            ui.label(t("Les fichiers sont effacés tout de suite."));
            ui.label(theme::warning(ui, t("⚠ Impossible à annuler : les fichiers ne pourront plus être récupérés.")));
        });
    });
}

/// Bouton de suppression définitive, en rouge.
pub(crate) fn danger(ui: &mut egui::Ui, enabled: bool, text: impl Into<String>) -> bool {
    theme::button(ui, enabled, Icon::Trash, &text.into(), Kind::Danger).clicked()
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
pub(crate) fn big(ui: &mut egui::Ui, enabled: bool, icon: Icon, text: impl Into<String>) -> bool {
    theme::button(ui, enabled, icon, &text.into(), Kind::Normal).clicked()
}
pub(crate) fn close_button(ui: &mut egui::Ui) -> bool { big(ui, true, Icon::X, t("Fermer")) }
pub(crate) fn cancel_button(ui: &mut egui::Ui) -> bool { big(ui, true, Icon::Undo, t("Annuler")) }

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
