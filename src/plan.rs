//! Parcours des catégories et préparation de la liste des téléchargements.
use crate::i18n::{t, tf};
use crate::{actions, after::Subs, analyse, api::{self, Media}, catalog::{self, Catalog}, convert, download::{Have, Job, SoundJob}, names, present, publications, settings::Settings, sound::{Format, Tags}};
use std::{collections::{HashMap, HashSet}, path::PathBuf, sync::atomic::{AtomicBool, Ordering}};

/// Une branche cochée (ou partiellement cochée) de l'arbre.
pub struct Pick { pub key: String, pub path: Vec<String>, pub container: bool }

/// Chemin v3 : « Catégorie, Sous-catégorie » (les deux derniers niveaux).
pub fn two(path: &[String]) -> Vec<String> { path[path.len().saturating_sub(2)..].to_vec() }

/// Toutes les sous-catégories finales sous `key` : (clé, chemin).
/// Les publications lues sont comprises seulement avec `publications` (ou à partir de l'une de leurs branches) :
/// les parcours de tout le catalogue ne les lisent pas.
pub fn leaves(lang: &str, key: &str, path: &[String], ad: bool, publications: bool, cancel: &AtomicBool, out: &mut Vec<(String, Vec<String>)>) -> Result<(), String> {
    for s in api::subcategories(lang, key, ad)? {
        if !publications && publications::is_publication(&s.key) { continue; }
        if cancel.load(Ordering::Relaxed) { return Err(t("interrompu").into()); }
        let mut p = path.to_vec();
        if !api::is_level(&s.key) { p.push(s.name.clone()); }
        if s.kind == "container" { leaves(lang, &s.key, &p, ad, publications, cancel, out)?; } else { out.push((s.key, two(&p))); }
    }
    Ok(())
}

/// Sous-catégories de l'arbre d'une langue (clé → chemin) et, à la demande, les clés de leurs vidéos.
#[derive(Default)]
struct Homes { lang: String, paths: HashMap<String, Vec<String>>, media: HashMap<String, HashSet<String>> }

/// Le dossier d'une vidéo : celui de sa catégorie principale sur jw.org, même si elle a été cochée ailleurs.
/// Si elle n'en a pas, ou n'y figure pas, `path` (la catégorie d'où elle vient) est gardé.
pub fn home(lang: &str, m: &Media, path: Vec<String>) -> Vec<String> {
    static HOMES: std::sync::Mutex<Option<Homes>> = std::sync::Mutex::new(None);
    if !m.place.is_empty() { return m.place.clone(); }
    if m.primary.is_empty() { return path; }
    let Ok(mut guard) = HOMES.lock() else { return path };
    if guard.as_ref().map_or(true, |h| h.lang != lang) {
        // Les mêmes lectures que pour l'arbre : déjà en cache.
        let (mut list, cancel) = (Vec::new(), AtomicBool::new(false));
        for root in [api::VIDEO_ROOT, api::AUDIO_ROOT] {
            if leaves(lang, root, &[], true, false, &cancel, &mut list).is_err() { return path; }
        }
        *guard = Some(Homes { lang: lang.into(), paths: list.into_iter().collect(), media: HashMap::new() });
    }
    let Some(h) = guard.as_mut() else { return path };
    let Some(home) = h.paths.get(&m.primary) else { return path };
    if !h.media.contains_key(&m.primary) {
        let Ok(list) = api::category_media(lang, &m.primary) else { return path };
        h.media.insert(m.primary.clone(), list.into_iter().map(|m| m.key).collect());
    }
    if h.media[&m.primary].contains(&m.key) { home.clone() } else { path }
}

/// Vidéos des catégories cochées, plus celles cochées une à une.
pub fn collect(s: &Settings, picks: Vec<Pick>, chosen: Vec<(Media, Vec<String>)>, excluded: &HashSet<String>,
               cancel: &AtomicBool, status: &dyn Fn(String)) -> Result<Vec<(Media, Vec<String>)>, String> {
    let mut cats = Vec::new();
    for p in picks {
        if p.container { leaves(&s.langue, &p.key, &p.path, s.audiodescription, true, cancel, &mut cats)?; }
        else { cats.push((p.key, two(&p.path))); }
    }
    let mut out = chosen;
    for (i, (key, path)) in cats.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) { return Err(t("interrompu").into()); }
        status(tf("Préparation : catégorie {0}/{1}…", &[&(i + 1), &cats.len()]));
        out.extend(api::category_media(&s.langue, key)?.into_iter()
            .filter(|m| !excluded.contains(&m.key)).map(|m| { let path = if m.place.is_empty() { path.clone() } else { m.place.clone() }; (m, path) }));
    }
    Ok(out)
}

/// Ce que l'on veut obtenir pour une vidéo (un audio de jw.org est toujours pris tel quel).
#[derive(Clone, Copy)]
pub struct Want {
    pub video: bool,
    pub sound: bool,
    /// Les sous-titres seuls, sans la vidéo ni le son.
    pub subs: bool,
}

impl Want {
    /// D'après le réglage « Son ».
    pub fn settings(s: &Settings) -> Self { let subs = s.subs_only(); Want { video: !subs && s.son != "son", sound: !subs && s.son != "video", subs } }
    /// « Télécharger le son seul ».
    pub const SOUND: Want = Want { video: false, sound: true, subs: false };
    /// « Télécharger les sous-titres ».
    pub const SUBS: Want = Want { video: false, sound: false, subs: true };

    /// Ce qui manque : (la vidéo, le son).
    pub fn missing(self, video: bool, sound: bool, audio: bool) -> (bool, bool) {
        // Un audio est un fichier à lui seul.
        if audio { return (!video, false); }
        // Un audio seul ne remplace jamais la vidéo ; il n'est pas refait quand on la télécharge.
        (self.video && !video, self.sound && !sound)
    }
}

/// Ce que le réglage « Ce que je garde » demande est déjà là : c'est ce que montrent l'arbre, les
/// compteurs, la liste et l'export. `audio` : un audio de jw.org, qui n'est qu'un fichier.
pub fn complete(s: &Settings, audio: bool, video: bool, sound: bool) -> bool {
    if audio { return video; }
    match s.son.as_str() { "son" => sound, "les_deux" => video && sound, _ => video }
}

pub fn jobs(s: &Settings, videos: Vec<(Media, Vec<String>)>) -> Vec<Job> { jobs_for(s, videos, Want::settings(s)) }

pub fn jobs_for(s: &Settings, videos: Vec<(Media, Vec<String>)>, want: Want) -> Vec<Job> {
    let index = present::scan(&s.dossier);
    let mut seen = HashSet::new();
    let mut jobs = Vec::new();
    for (m, path) in videos {
        let Some(f) = m.pick(&s.qualite, s.sous_titres) else { continue };
        if !seen.insert(f.url.clone()) { continue; }
        let path = home(&s.langue, &m, path);
        let audio = m.is_audio();
        let (video, sound) = present::locate(&index, &m, f);
        if want.subs {
            if !audio { jobs.extend(script_job(s, &index, &m, f, &path, video)); }
            continue;
        }
        let (need_video, need_sound) = want.missing(video.is_some(), sound.is_some(), audio);
        let sound_job = |keep_video: bool| SoundJob {
            format: s.sound_format(), keep_video, lang: s.langue.clone(), duration: m.duration,
            tags: Tags { title: m.title.clone(), album: path.last().cloned().unwrap_or_default(), image: m.image() },
        };
        let sub_url = f.subtitles.as_ref().map(|x| x.url.clone()).filter(|u| s.sous_titres_fichier && !u.is_empty() && want.video);
        let mut job = Job { title: m.title.clone(), category: path.join(", "), url: f.url.clone(), size: f.filesize, target: PathBuf::new(),
            sub_url, subs_only: false, replace: false, old: None, sound: None, script: None };
        if need_video {
            job.target = names::target(&m, f, &path, s);
            job.sound = need_sound.then(|| sound_job(true));
        } else if let Some(video) = video {
            // La vidéo est là : seuls son son et ses sous-titres peuvent manquer, rien n'est retéléchargé.
            if job.sub_url.as_ref().is_some_and(|_| video.with_extension(&s.format_sous_titres).exists()) { job.sub_url = None; }
            if !need_sound && job.sub_url.is_none() { continue; }
            (job.target, job.subs_only) = (video, true);
            job.sound = need_sound.then(|| sound_job(true));
        } else if need_sound {
            // Le son seul : tiré d'une vidéo légère, qui n'est pas gardée.
            let light = s.sound_format() == Format::Mp3(64);
            let source = m.pick(if light { "240p" } else { "480p" }, false).unwrap_or(f);
            (job.url, job.size, job.sub_url) = (source.url.clone(), source.filesize, None);
            job.target = names::target(&m, f, &path, s);
            job.sound = Some(sound_job(false));
        } else {
            continue;
        }
        jobs.push(job);
    }
    jobs
}

/// Les sous-titres seuls d'une vidéo, au nom qu'aurait celle-ci. Sans adresse (`sub_url`) : jw.org n'en propose pas.
fn script_job(s: &Settings, index: &present::Index, m: &Media, f: &api::VFile, path: &[String], video: Option<PathBuf>) -> Option<Job> {
    let offered = |f: &&api::VFile| f.subtitles.as_ref().is_some_and(|x| !x.url.is_empty());
    let source = Some(f).filter(offered).or_else(|| m.files.iter().find(offered));
    let target = video.unwrap_or_else(|| names::target(m, f, path, s));
    // Des sous-titres déjà là, peut-être sous un autre dossier : ils servent, rien n'est retéléchargé.
    let target = match index.subtitle(&f.url, &target) { Some(found) => found.with_extension("mp4"), None => target };
    let have = Have { sub: convert::subtitle_of(&target).is_some(), word: actions::documents(&target).iter().any(|d| d.extension().is_some_and(|x| x.eq_ignore_ascii_case("docx"))) };
    if have.sub && have.word { return None; }
    let sub_url = source.and_then(|x| x.subtitles.as_ref()).map(|x| x.url.clone()).filter(|_| !have.sub);
    Some(Job { title: m.title.clone(), category: path.join(", "), url: source.unwrap_or(f).url.clone(), size: f.filesize, target,
        sub_url, subs_only: true, replace: false, old: None, sound: None, script: Some(have) })
}

/// Les vidéos du dossier racine sans sous-titres à côté, alors que jw.org en propose.
pub fn missing_subs(s: &Settings, c: &Catalog) -> Subs {
    let by_code: HashMap<String, _> = c.media.values().flat_map(|m| m.files.iter().map(move |f| (catalog::orig_code(&f.url), (m, f)))).collect();
    let mut out = Subs::default();
    for (stem, files) in present::scan(&s.dossier).files {
        let Some((m, f)) = analyse::codes(&stem).iter().find_map(|x| by_code.get(&x.to_lowercase())).copied() else { continue };
        for (size, target) in files {
            if f.filesize > 0 && f.filesize != size { continue; }
            out.present += 1;
            if convert::subtitle_of(&target).is_some() { out.have += 1; continue; }
            let Some(url) = f.subtitles.as_ref().map(|x| x.url.clone()).filter(|u| !u.is_empty()) else { out.none += 1; continue };
            let category = c.home(&m.key).map_or(String::new(), |p| p.join(", "));
            out.jobs.push(Job { title: m.title.clone(), category, url: f.url.clone(), size: f.filesize, target, sub_url: Some(url), subs_only: true, replace: false, old: None, sound: None, script: None });
        }
    }
    out.jobs.sort_by(|a, b| a.target.cmp(&b.target));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sound_alone_is_not_the_video() {
        let with = |son: &str| Settings { son: son.into(), ..Default::default() };
        for (son, only_sound, only_video) in [("video", false, true), ("son", true, false), ("les_deux", false, false), ("soustitres", false, true)] {
            assert_eq!(complete(&with(son), false, false, true), only_sound, "{son}");
            assert_eq!(complete(&with(son), false, true, false), only_video, "{son}");
        }
        // Réglage « Vidéo » : la vidéo est téléchargée, l'audio déjà là n'est pas refait.
        assert_eq!(Want::settings(&with("video")).missing(false, true, false), (true, false));
        assert_eq!(Want::settings(&with("son")).missing(false, true, false), (false, false));
    }
    #[test]
    fn subtitles_alone() {
        let dir = std::env::temp_dir().join(format!("jw-alone-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let m: Media = serde_json::from_str(r#"{"title": "A", "languageAgnosticNaturalKey": "a", "files": [
            {"progressiveDownloadURL": "https://x/bhtv_F_09_r720P.mp4", "mimetype": "video/mp4", "filesize": 3, "subtitles": {"url": "https://x/720.vtt"}}]}"#).unwrap();
        let s = Settings { dossier: dir.to_string_lossy().into_owned(), son: "soustitres".into(), ..Default::default() };
        let one = || jobs(&s, vec![(m.clone(), vec!["Films".to_string()])]);
        // Vidéo absente : le travail vise le nom qu'elle aurait.
        let first = one().remove(0);
        assert!(first.subs_only && first.sub_url.as_deref() == Some("https://x/720.vtt") && first.script.is_some_and(|h| !h.sub && !h.word));
        // Sous-titres déjà là : plus rien à télécharger, reste le document Word.
        std::fs::create_dir_all(first.target.parent().unwrap()).unwrap();
        std::fs::write(first.target.with_extension("srt"), "x").unwrap();
        let second = one().remove(0);
        assert!(second.sub_url.is_none() && second.script.is_some_and(|h| h.sub && !h.word));
        std::fs::write(first.target.with_extension("docx"), "x").unwrap();
        assert!(one().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn subtitles() {
        let dir = std::env::temp_dir().join(format!("jw-subs-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Français")).unwrap();
        let media = |key: &str, code: &str, sub: &str| -> Media { serde_json::from_str(&format!(
            r#"{{"title": "{key}", "languageAgnosticNaturalKey": "{key}", "files": [{{"progressiveDownloadURL": "https://x/{code}.mp4", "filesize": 3, "subtitles": {{"url": "{sub}"}}}}]}}"#)).unwrap() };
        let list = [media("a", "bhtv_F_01_r720P", "https://x/1.vtt"), media("b", "bhtv_F_02_r720P", "https://x/2.vtt"), media("c", "bhtv_F_03_r720P", ""), media("d", "bhtv_F_04_r720P", "https://x/4.vtt")];
        for n in ["A (bhtv_F_01_r720P)", "B (bhtv_F_02_r720P)", "C (bhtv_F_03_r720P)"] { std::fs::write(dir.join("Français").join(format!("{n}.mp4")), "abc").unwrap(); }
        std::fs::write(dir.join("Français").join("B (bhtv_F_02_r720P).srt"), "x").unwrap();
        let c = Catalog { media: list.into_iter().map(|m| (m.key.clone(), m)).collect(), groups: vec![], homes: Default::default() };
        let s = Settings { dossier: dir.to_string_lossy().into_owned(), ..Default::default() };
        let r = missing_subs(&s, &c);
        assert_eq!((r.present, r.have, r.none, r.jobs.len()), (3, 1, 1, 1));
        assert!(r.jobs[0].subs_only && r.jobs[0].title == "a");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod home_tests {
    #[test]
    #[ignore = "réseau"]
    fn live_primary_category() {
        let m = crate::api::media_item("F", "pub-jwb-137_6_VIDEO").unwrap().unwrap();
        let path = super::home("F", &m, vec!["Adolescents".into(), "Objectifs".into()]);
        assert_eq!(path, ["Rubriques", "Une journée avec"]);
        assert_eq!(crate::api::category_path("F", &m.primary).unwrap(), path);
    }
}
