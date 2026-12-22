//! Téléchargement avec reprise (.part + HTTP Range), limite de vitesse, sous-titres et journal.
use crate::i18n::{tf};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering}, Mutex},
    thread,
    time::{Duration, Instant},
};

const UA: &str = "JW-Video-Downloader/4.0";

#[derive(Clone)]
pub struct Job {
    pub title: String,
    pub category: String,
    pub url: String,
    pub size: u64,
    pub target: PathBuf,
    pub sub_url: Option<String>,
    /// La vidéo est déjà là (à `target`) : seuls les sous-titres manquent.
    pub subs_only: bool,
    /// Remplace le fichier existant ; l'ancien est gardé dans « _Remplacées ».
    pub replace: bool,
    /// Ancien fichier remplacé, à mettre de côté.
    pub old: Option<PathBuf>,
}

pub struct Options { pub root: PathBuf, pub lang: String, pub sub_format: String, pub limit: u64, pub parallel: usize, pub rules: std::collections::BTreeMap<String, bool> }

pub enum Event {
    /// (numéro, total, titre, octets reçus au total, octets à recevoir au total)
    Progress(usize, usize, String, u64, u64),
    Finished(String),
}

pub fn log_path(root: &Path) -> PathBuf {
    let s = crate::settings::Settings::load();
    let ext = if s.journal_format == "txt" || s.journal_format == "html" { s.journal_format.as_str() } else { "csv" };
    let dir = if s.dossier_journal.trim().is_empty() { root.to_path_buf() } else { PathBuf::from(s.dossier_journal.trim()) };
    let _ = std::fs::create_dir_all(&dir);
    dir.join(format!("{}.{ext}", crate::journals::OPS_NAME))
}

#[cfg(windows)]
pub fn now() -> String {
    #[repr(C)]
    #[derive(Default)]
    struct T { y: u16, m: u16, dow: u16, d: u16, h: u16, mi: u16, s: u16, ms: u16 }
    #[link(name = "kernel32")]
    extern "system" { fn GetLocalTime(t: *mut T); }
    let mut t = T::default();
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.y, t.m, t.d, t.h, t.mi, t.s)
}
#[cfg(not(windows))]
pub fn now() -> String { String::new() }

static LOG_LOCK: Mutex<()> = Mutex::new(());

/// Une ligne du journal CSV, même format que la v3.
#[allow(clippy::too_many_arguments)]
pub fn log_line(root: &Path, lang: &str, state: &str, category: &str, title: &str, file: &str, size: u64, detail: &str, url: &str) {
    if !crate::settings::Settings::load().journal { return; }
    let _lock = LOG_LOCK.lock();
    let p = log_path(root);
    let new = !p.exists();
    let kind = p.extension().unwrap_or_default().to_string_lossy().into_owned();
    let Ok(mut f) = OpenOptions::new().create(true).append(true).open(p) else { return };
    let mb = if size > 0 { format!("{:.1}", size as f64 / 1048576.0).replace('.', ",") } else { String::new() };
    let cells = [&now(), state, category, title, file, &mb, lang, detail, url];
    const HEAD: [&str; 9] = ["Date", "Statut", "Catégorie", "Titre", "Fichier", "Taille (Mo)", "Langue", "Détail", "Lien"];
    let (head, line) = match kind.as_str() {
        "txt" => ("\u{feff}".to_string(), HEAD.iter().zip(cells).filter(|x| !x.1.is_empty()).map(|(h, c)| if *h == "Date" { c.to_string() } else { format!("{h} : {c}") }).collect::<Vec<_>>().join(" | ")),
        // Le tableau n'est pas refermé : les lignes s'ajoutent à la suite, les navigateurs l'acceptent.
        "html" => (format!("\u{feff}<!DOCTYPE html><meta charset=\"utf-8\"><title>Journal</title><style>body{{font:13px 'Segoe UI',sans-serif}}table{{border-collapse:collapse}}td,th{{border:1px solid #ccc;padding:3px 6px;text-align:left}}</style><table><tr>{}</tr>\r\n", HEAD.map(|h| format!("<th>{h}</th>")).concat()),
            format!("<tr>{}</tr>", cells.map(|c| format!("<td>{}</td>", crate::export::esc(c))).concat())),
        _ => (format!("\u{feff}{}\r\n", HEAD.join(";")), cells.iter().map(|c| format!("\"{}\"", c.replace('"', "\"\""))).collect::<Vec<_>>().join(";")),
    };
    if new { let _ = f.write_all(head.as_bytes()); }
    let _ = f.write_all(format!("{line}\r\n").as_bytes());
}

fn log(o: &Options, job: &Job, state: &str, file: &str, detail: &str) {
    log_line(&o.root, &o.lang, state, &job.category, &job.title, file, job.size, detail, &job.url);
}

fn file_name(p: &Path) -> String { p.file_name().unwrap_or_default().to_string_lossy().into_owned() }

fn part_path(target: &Path) -> PathBuf {
    let mut s = target.as_os_str().to_owned();
    s.push(".part");
    s.into()
}

fn part_len(part: &Path) -> u64 { fs::metadata(part).map_or(0, |m| m.len()) }

/// Un essai : complète le .part. `progress` reçoit la taille actuelle du .part.
fn fetch_part(job: &Job, part: &Path, limit: u64, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Result<bool, String> {
    let mut have = part_len(part);
    if job.size > 0 && have > job.size { let _ = fs::remove_file(part); have = 0; }
    if job.size > 0 && have == job.size { return Ok(true); }
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30)).timeout_read(Duration::from_secs(120)).build();
    let mut req = agent.get(&job.url).set("User-Agent", UA);
    if have > 0 { req = req.set("Range", &format!("bytes={have}-")); }
    let resp = req.call().map_err(|e| e.to_string())?;
    let resumed = have > 0 && resp.status() == 206;
    let mut out = if resumed { OpenOptions::new().append(true).open(part) } else { have = 0; File::create(part) }
        .map_err(|e| e.to_string())?;
    let mut input = resp.into_reader();
    let mut buf = vec![0u8; 65536];
    let (start, mut got) = (Instant::now(), 0u64);
    while !cancel.load(Ordering::Relaxed) {
        let n = input.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 { break; }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        progress(have + got);
        if limit > 0 {
            let wait = Duration::from_secs_f64(got as f64 / limit as f64).saturating_sub(start.elapsed());
            thread::sleep(wait.min(Duration::from_secs(1)));
        }
    }
    Ok(resumed)
}

/// Date de dernière modification (heure locale), « 2026-12-20 ».
#[cfg(windows)]
pub fn modified(file: &Path) -> Option<String> {
    use std::os::windows::fs::MetadataExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn FileTimeToSystemTime(file: *const u64, system: *mut [u16; 8]) -> i32;
        fn SystemTimeToTzSpecificLocalTime(zone: *const u8, utc: *const [u16; 8], local: *mut [u16; 8]) -> i32;
    }
    let time = fs::metadata(file).ok()?.last_write_time();
    let (mut utc, mut local) = ([0u16; 8], [0u16; 8]);
    let ok = unsafe { FileTimeToSystemTime(&time, &mut utc) != 0 && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) != 0 };
    ok.then(|| format!("{:04}-{:02}-{:02}", local[0], local[1], local[3]))
}
#[cfg(not(windows))]
pub fn modified(_: &Path) -> Option<String> { None }

/// Déplace l'ancienne version (et ses sous-titres) dans « _Remplacées » du dossier de sa langue,
/// avec sa date de modification à la fin du nom, sans rien écraser.
fn set_aside(root: &Path, target: &Path, file: &Path, rules: &std::collections::BTreeMap<String, bool>) -> Result<(), String> {
    let mut parts = target.strip_prefix(root).unwrap_or(target).components();
    let base = match (parts.next(), parts.next()) { (Some(lang), Some(_)) => root.join(lang), _ => root.to_path_buf() };
    let dir = base.join(crate::analyse::REPLACED);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // Nommée d'après le titre inscrit dans les propriétés de la vidéo ; à défaut, d'après son nom actuel.
    let stem = crate::meta::title(file).map(|t| crate::names::safe_name(&t, rules)).filter(|t| !t.is_empty())
        .unwrap_or_else(|| file.file_stem().unwrap_or_default().to_string_lossy().into_owned());
    let stem = modified(file).map_or(stem.clone(), |d| format!("{stem} ({d})"));
    let mut dest = stem.clone();
    let mut n = 2;
    while ["mp4", "m4v", "srt", "vtt"].iter().any(|x| dir.join(format!("{dest}.{x}")).exists()) { dest = format!("{stem} {n}"); n += 1; }
    for ext in ["srt", "vtt"] {
        let sub = file.with_extension(ext);
        if sub.is_file() { let _ = fs::rename(&sub, dir.join(format!("{dest}.{ext}"))); }
    }
    let ext = file.extension().unwrap_or_default().to_string_lossy().into_owned();
    fs::rename(file, dir.join(format!("{dest}.{ext}"))).map_err(|e| e.to_string())
}

/// Ok(None) : interrompu. Ok(Some(reprise)) : vidéo complète.
fn video(job: &Job, root: &Path, rules: &std::collections::BTreeMap<String, bool>, limit: u64, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Result<Option<bool>, String> {
    let dir = job.target.parent().ok_or("dossier invalide")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let part = part_path(&job.target);
    let mut resumed = part_len(&part) > 0;
    let mut error = String::new();
    for attempt in 0..4 {
        if attempt > 0 { thread::sleep(Duration::from_secs(3)); }
        if cancel.load(Ordering::Relaxed) { return Ok(None); }
        match fetch_part(job, &part, limit, cancel, progress) {
            Ok(r) => resumed |= r && attempt > 0,
            Err(e) => { error = e; continue; }
        }
        if cancel.load(Ordering::Relaxed) { return Ok(None); }
        let len = part_len(&part);
        if job.size == 0 || len == job.size {
            if job.replace {
                if let Some(old) = job.old.as_ref().filter(|p| p.is_file()) { set_aside(root, &job.target, old, rules)?; }
                // Un autre fichier porte déjà le nouveau nom : le garder aussi.
                if job.target.is_file() { set_aside(root, &job.target, &job.target, rules)?; }
            }
            fs::rename(&part, &job.target).map_err(|e| e.to_string())?;
            return Ok(Some(resumed));
        }
        error = format!("Taille incorrecte ({len} au lieu de {})", job.size);
    }
    Err(error)
}

fn subtitle(job: &Job, o: &Options) {
    let Some(url) = &job.sub_url else { return };
    let dest = job.target.with_extension(&o.sub_format);
    let result = (|| -> Result<(), String> {
        let text = ureq::get(url).set("User-Agent", UA).timeout(Duration::from_secs(60))
            .call().map_err(|e| e.to_string())?.into_string().map_err(|e| e.to_string())?;
        let text = text.trim_start_matches('\u{feff}');
        let text = if o.sub_format == "srt" { crate::subs::vtt_to_srt(text) } else { text.to_string() };
        fs::write(&dest, format!("\u{feff}{text}")).map_err(|e| e.to_string())
    })();
    match result {
        Ok(()) => log(o, job, "Sous-titres", &file_name(&dest), &dest.to_string_lossy()),
        Err(e) => log(o, job, "Erreur sous-titres", &file_name(&dest), &e),
    }
}

/// Jusqu'à `parallel` téléchargements à la fois ; la limite de vitesse est partagée.
pub fn run(jobs: Vec<Job>, o: Options, cancel: &AtomicBool, send: &(dyn Fn(Event) + Sync)) {
    let total: u64 = jobs.iter().filter(|j| !j.subs_only).map(|j| j.size).sum();
    let count = jobs.len();
    let workers = o.parallel.clamp(1, 4).min(count.max(1));
    let limit = o.limit / workers as u64;
    let next = AtomicUsize::new(0);
    let (received, done, errors) = (AtomicU64::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                if cancel.load(Ordering::Relaxed) { break; }
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(job) = jobs.get(i) else { break };
                let report = || send(Event::Progress(i + 1, count, job.title.clone(), received.load(Ordering::Relaxed), total));
                report();
                if job.subs_only { subtitle(job, &o); continue; }
                let (mut counted, mut last) = (0u64, Instant::now());
                let mut progress = |n: u64| {
                    if n >= counted { received.fetch_add(n - counted, Ordering::Relaxed); }
                    else { received.fetch_sub(counted - n, Ordering::Relaxed); }
                    counted = n;
                    if last.elapsed() >= Duration::from_millis(200) { last = Instant::now(); report(); }
                };
                let name = file_name(&job.target);
                match video(job, &o.root, &o.rules, limit, cancel, &mut progress) {
                    Ok(Some(resumed)) => {
                        done.fetch_add(1, Ordering::Relaxed);
                        let state = if resumed { "Téléchargée (reprise)" } else { "Téléchargée" };
                        log(&o, job, state, &name, &job.target.to_string_lossy());
                        subtitle(job, &o);
                    }
                    Ok(None) => log(&o, job, "Interrompue", &name, "Partie conservée, reprise au prochain lancement"),
                    Err(e) => { errors.fetch_add(1, Ordering::Relaxed); log(&o, job, "Erreur", &name, &e); }
                }
            });
        }
    });
    let mut msg = tf("Terminé : {0} vidéo(s) téléchargée(s)", &[&done.into_inner()]);
    let errors = errors.into_inner();
    if errors > 0 { msg.push_str(&tf(", {0} erreur(s) (voir le journal)", &[&errors])); }
    if cancel.load(Ordering::Relaxed) { msg = tf("Arrêté. {0}. Les téléchargements interrompus reprendront la prochaine fois", &[&msg]); }
    send(Event::Finished(msg + "."));
}
