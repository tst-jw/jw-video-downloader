//! Téléchargement avec reprise (.part + HTTP Range), limite de vitesse, sous-titres et journal.
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

const UA: &str = "JW-Video-Downloader/4.0";
const LOG_NAME: &str = "JW Video Downloader - journal.csv";

pub struct Job {
    pub title: String,
    pub category: String,
    pub url: String,
    pub size: u64,
    pub target: PathBuf,
    pub sub_url: Option<String>,
    /// La vidéo est déjà là (à `target`) : seuls les sous-titres manquent.
    pub subs_only: bool,
}

pub struct Options { pub root: PathBuf, pub lang: String, pub sub_format: String, pub limit: u64 }

pub enum Event {
    /// (numéro, total, titre, octets reçus au total, octets à recevoir au total)
    Progress(usize, usize, String, u64, u64),
    Finished(String),
}

pub fn log_path(root: &Path) -> PathBuf { root.join(LOG_NAME) }

#[cfg(windows)]
fn now() -> String {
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
fn now() -> String { String::new() }

/// Une ligne du journal CSV, même format que la v3.
fn log(o: &Options, job: &Job, state: &str, file: &str, detail: &str) {
    let p = log_path(&o.root);
    let new = !p.exists();
    let Ok(mut f) = OpenOptions::new().create(true).append(true).open(p) else { return };
    if new { let _ = f.write_all("\u{feff}Date;Statut;Catégorie;Titre;Fichier;Taille (Mo);Langue;Détail;Lien\r\n".as_bytes()); }
    let mb = format!("{:.1}", job.size as f64 / 1048576.0).replace('.', ",");
    let line = [&now(), state, &job.category, &job.title, file, &mb, &o.lang, detail, &job.url]
        .iter().map(|c| format!("\"{}\"", c.replace('"', "\"\""))).collect::<Vec<_>>().join(";");
    let _ = f.write_all(format!("{line}\r\n").as_bytes());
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

/// Ok(None) : interrompu. Ok(Some(reprise)) : vidéo complète.
fn video(job: &Job, limit: u64, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Result<Option<bool>, String> {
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

pub fn run(jobs: Vec<Job>, o: Options, cancel: &AtomicBool, send: &dyn Fn(Event)) {
    let total: u64 = jobs.iter().filter(|j| !j.subs_only).map(|j| j.size).sum();
    let count = jobs.len();
    let (mut before, mut done, mut errors) = (0u64, 0, 0);
    for (i, job) in jobs.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) { break; }
        send(Event::Progress(i + 1, count, job.title.clone(), before, total));
        if job.subs_only { subtitle(job, &o); continue; }
        let mut last = Instant::now();
        let mut progress = |n: u64| {
            if last.elapsed() >= Duration::from_millis(200) {
                last = Instant::now();
                send(Event::Progress(i + 1, count, job.title.clone(), before + n, total));
            }
        };
        let name = file_name(&job.target);
        match video(job, o.limit, cancel, &mut progress) {
            Ok(Some(resumed)) => {
                done += 1;
                let state = if resumed { "Téléchargée (reprise)" } else { "Téléchargée" };
                log(&o, job, state, &name, &job.target.to_string_lossy());
                subtitle(job, &o);
            }
            Ok(None) => log(&o, job, "Interrompue", &name, "Partie conservée, reprise au prochain lancement"),
            Err(e) => { errors += 1; log(&o, job, "Erreur", &name, &e); }
        }
        before += job.size;
    }
    let mut msg = format!("Terminé : {done} vidéo(s) téléchargée(s)");
    if errors > 0 { msg.push_str(&format!(", {errors} erreur(s) (voir le journal)")); }
    if cancel.load(Ordering::Relaxed) { msg = format!("Arrêté. {msg}. La vidéo interrompue reprendra la prochaine fois"); }
    send(Event::Finished(msg + "."));
}
