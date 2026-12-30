//! Analyse du dossier racine (comme la v3) : reconnaît les vidéos et propose, sans rien modifier.
//! Rien n'est appliqué sans validation, rien n'est supprimé ni écrasé.
use crate::{actions, whisper};
use crate::i18n::{t, tf};
use crate::{api::{self, VFile}, catalog::{self, Catalog}, download::{self, Job}, md5, names, present, publications, settings::Settings, sound};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

pub const DUPLICATES: &str = "_Doublons";
/// Ce qui suit une vidéo quand elle est déplacée ou renommée : ses sous-titres et son son.
const FOLLOWERS: [&str; 4] = ["srt", "vtt", "mp3", "m4a"];
pub const RETIRED: &str = "_Retirées de jw.org";
pub const UNKNOWN: &str = "_Non reconnues";
/// Vidéos publiées sur jw.org mais absentes des catégories (ex. aide du site).
pub const OFF_CATALOG: &str = "_Hors catalogue";
pub const RESTORED: &str = "_Restaurés après suppression";
pub const REPLACED: &str = "_Remplacées";
/// Les dossiers de la langue qui séparent les vidéos et les audios ; les dossiers « _ » sont dedans.
const KINDS: [&str; 3] = ["Vidéo", "Video", "Audio"];

/// « Vidéo » ou « Audio » pour un fichier à part, dans ce dossier de langue. Le son d'une vidéo va avec les vidéos.
pub fn kind_in(lang: &Path, file: &Path) -> &'static str {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    if sound::is_sound(file) && codes(&stem).is_empty() { "Audio" }
    else if lang.join("Video").is_dir() { "Video" }
    else if lang.join("Vidéo").is_dir() || lang.file_name().is_some_and(|x| x == "Français") { "Vidéo" }
    else { "Video" }
}

/// Chemin sans son premier dossier « Vidéo » ou « Audio ».
pub fn without_kind(rel: &Path) -> &Path {
    KINDS.iter().find_map(|k| rel.strip_prefix(k).ok()).unwrap_or(rel)
}

pub struct Proposal {
    pub kind: &'static str,
    pub src: PathBuf,
    pub dest: PathBuf,
    pub actionable: bool,
    pub checked: bool,
    pub why: String,
    /// Téléchargement à faire quand la ligne est appliquée.
    pub job: Option<download::Job>,
    /// Vidéo retirée ou non reconnue : (dossier « _ », nom d'origine), pour « Modifier le titre… ».
    pub orphan: Option<(&'static str, String)>,
}

pub struct Report { pub title: &'static str, pub root: PathBuf, pub rows: Vec<Proposal>, pub summary: String,
    /// Nombre de vidéos vérifiées.
    pub seen: usize }

/// Nom sans la date « (2026-12-21) » ajoutée à la fin des vidéos remplacées.
fn split_date(stem: &str) -> (&str, Option<&str>) {
    match stem.strip_suffix(')').and_then(|x| x.rsplit_once(" (")) {
        Some((base, d)) if d.len() == 10 && d.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() }) => (base, Some(d)),
        _ => (stem, None),
    }
}

/// Numéro « (2) » ajouté à la fin quand un nom était déjà pris.
fn split_number(stem: &str) -> (&str, Option<&str>) {
    match stem.strip_suffix(')').and_then(|x| x.rsplit_once(" (")) {
        Some((base, n)) if !n.is_empty() && n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit()) => (base, Some(n)),
        _ => (stem, None),
    }
}

/// Noms d'origine jw.org contenus dans un nom de fichier (« jwb-142_F_04_r720P »).
pub fn codes(stem: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for token in stem.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')) {
        let mut from = 0;
        while let Some(i) = token[from..].find("_r") {
            let digits = from + i + 2;
            let end = digits + token[digits..].bytes().take_while(u8::is_ascii_digit).count();
            if end > digits && token[end..].starts_with(['P', 'p']) {
                let code = token[..=end].trim_start_matches(['_', '-']);
                out.push(code);
            }
            from = digits;
        }
    }
    out
}

impl Proposal {
    pub fn info(kind: &'static str, src: PathBuf, why: String) -> Self {
        Proposal { kind, src, dest: PathBuf::new(), actionable: false, checked: false, why, job: None, orphan: None }
    }
}

/// (langue, clé jw.org) déduites d'un nom d'origine.
pub fn key_from_code(code: &str) -> Option<(String, String)> {
    let p: Vec<&str> = code.rsplitn(2, "_r").nth(1)?.split('_').collect();
    let n = p.len();
    let track: u32 = p.last()?.parse().ok()?;
    if n >= 4 && p[n - 2].eq_ignore_ascii_case("cnt") {
        Some((p[n - 3].to_uppercase(), format!("docid-{}_{track}_VIDEO", p[..n - 3].join("_"))))
    } else {
        // « pub_F_piste » ou, pour les périodiques, « pub_F_202607_piste » : la langue est faite de lettres.
        let l = (1..n.saturating_sub(1)).rev().find(|&i| p[i].chars().all(|c| c.is_ascii_uppercase()) && !p[i].is_empty())?;
        let publication: Vec<&str> = p[..n - 1].iter().enumerate().filter(|x| x.0 != l).map(|x| *x.1).collect();
        Some((p[l].to_string(), format!("pub-{}_{track}_VIDEO", publication.join("_"))))
    }
}


fn walk(dir: &Path, root: &Path, wanted: &[&str], videos: &mut Vec<(PathBuf, u64)>, parts: &mut usize) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            // « _Retirées » existe aussi dans chaque dossier de langue.
            let special = (dir == root && [DUPLICATES, RETIRED, UNKNOWN, REPLACED, RESTORED].iter().any(|s| e.file_name() == *s))
                || (dir.parent() == Some(root) && (e.file_name() == RETIRED || e.file_name() == REPLACED || e.file_name() == RESTORED))
                || (dir.file_name().is_some_and(|n| KINDS.iter().any(|k| n == *k)) && (dir.parent() == Some(root) || dir.parent().and_then(Path::parent) == Some(root))
                    && [DUPLICATES, RETIRED, UNKNOWN, REPLACED, RESTORED].iter().any(|s| e.file_name() == *s));
            if !special { walk(&p, root, wanted, videos, parts); }
            continue;
        }
        let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        if ext == "part" { *parts += 1; }
        if wanted.contains(&ext.as_str()) {
            if let Ok(md) = e.metadata() { videos.push((p, md.len())); }
        }
    }
}

/// Vidéos du dossier (hors dossiers « _ » de la racine) et nombre de fichiers .part.
pub fn videos(root: &Path) -> (Vec<(PathBuf, u64)>, usize) {
    let (mut v, mut parts) = (Vec::new(), 0);
    walk(root, root, &["mp4", "m4v"], &mut v, &mut parts);
    v.sort();
    (v, parts)
}

/// Fichiers son qui ne sont pas à côté d'une vidéo du même nom (ceux-là la suivent).
fn lone_sounds(root: &Path) -> Vec<(PathBuf, u64)> {
    let (mut v, mut parts) = (Vec::new(), 0);
    walk(root, root, &sound::EXTENSIONS, &mut v, &mut parts);
    v.retain(|(p, _)| !["mp4", "m4v"].iter().any(|x| p.with_extension(x).is_file()));
    v.sort();
    v
}

/// Tous les fichiers son seuls du dossier, ceux des dossiers « à part » compris.
pub fn sounds(root: &Path) -> Vec<PathBuf> {
    let aside = [REPLACED, RETIRED, DUPLICATES, UNKNOWN, RESTORED].iter().flat_map(|name| lang_dirs(root, name)).flat_map(|d| aside_files(&d));
    lone_sounds(root).into_iter().map(|x| x.0).chain(aside.filter(|p| sound::is_sound(p))).collect()
}

/// Les fichiers d'un dossier « à part » : les vidéos, et les sons qui n'accompagnent pas une vidéo.
pub fn aside_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = videos(dir).0.into_iter().chain(lone_sounds(dir)).map(|x| x.0).collect();
    v.sort();
    v
}

/// Les audios de jw.org présents dans le dossier (partie « Audio »), reconnus à leur nom.
pub fn audio_files(root: &Path, c: &Catalog) -> Vec<(PathBuf, u64)> {
    let codes: HashSet<String> = c.media.values().filter(|m| m.is_audio()).flat_map(|m| m.files.iter().map(|f| catalog::orig_code(&f.url))).collect();
    let mut v = lone_sounds(root);
    v.retain(|(p, _)| audio_code(p).iter().any(|k| codes.contains(k)));
    v
}

/// Noms d'origine possibles d'un audio de jw.org ; aucun pour le son d'une vidéo (« _r720P »).
pub fn audio_code(file: &Path) -> Vec<String> {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    if codes(&stem).is_empty() { present::keys(&stem) } else { Vec::new() }
}

/// Les fichiers son seuls à ranger : le son d'une vidéo sous « Vidéo », un audio de jw.org sous « Audio ».
/// Les autres fichiers son (musique personnelle…) ne sont jamais touchés.
fn sound_rows(rows: &mut Vec<Proposal>, s: &Settings, c: &Catalog, root: &Path, targets: &mut HashSet<String>) -> Result<(), String> {
    let mut videos: HashMap<String, &str> = HashMap::new();
    let mut audios: HashMap<String, (&str, &VFile)> = HashMap::new();
    for (key, m) in &c.media {
        for f in &m.files {
            let code = catalog::orig_code(&f.url);
            if m.is_audio() { audios.insert(code, (key, f)); } else { videos.insert(present::without_quality(&code).to_string(), key); }
        }
    }
    let memory = catalog::memory(&s.langue);
    // Les publications audio de jw.org (« osg », « sjjm »…), d'après le catalogue et la mémoire de l'outil.
    let publications: HashSet<String> = audios.keys().chain(memory.keys()).filter_map(|x| audio_name(x, &s.langue)).map(|x| x.0).collect();
    for (file, size) in lone_sounds(root) {
        let stem = file.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
        if other_language(&stem, s).is_some() { continue; }
        let original = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let (key, name) = if codes(&stem).is_empty() {
            let Some((key, f)) = audio_code(&file).iter().find_map(|k| audios.get(k)).copied() else {
                rows.push(old_audio(file, s, root, &memory, &publications)?);
                continue;
            };
            // Taille différente : fichier incomplet ou mis à jour, signalé par le contrôle.
            if f.filesize > 0 && f.filesize != size { continue; }
            (key, names::target_name(&c.media[key], f, &s.regles))
        } else {
            let Some(key) = codes(&stem).iter().find_map(|x| videos.get(present::without_quality(&x.to_lowercase()))) else {
                // Le son d'une vidéo que jw.org n'a plus : à ranger avec les vidéos retirées.
                let code = codes(&stem)[0].to_string();
                if let Some((lang, key)) = key_from_code(&code) {
                    if lang == s.langue.to_uppercase() && api::media_item(&s.langue, &key)?.is_none() {
                        rows.push(retired_sound(file, s, root, &memory, &code));
                    }
                }
                continue;
            };
            (*key, original.clone())
        };
        let m = &c.media[key];
        let dirs: Vec<PathBuf> = c.home(key).iter().map(|p| s.lang_root().join(s.kind_dir(m.is_audio())).join(names::target_dir(p, s, &m.published))).collect();
        let current = file.parent().unwrap_or(root).to_path_buf();
        let Some(dir) = (if dirs.contains(&current) { Some(current.clone()) } else { dirs.first().cloned() }) else { continue };
        let dest = dir.join(&name);
        let low = dest.to_string_lossy().to_lowercase();
        if dest == file { targets.insert(low); continue; }
        let same = low == file.to_string_lossy().to_lowercase();
        let conflict = (dest.exists() && !same) || !targets.insert(low);
        let kind = if conflict { "Conflit" } else if name == original { "Déplacer" } else if dir != current { "Renommer et déplacer" } else { "Renommer" };
        let mut why = tf("Audio « {0} » : à ranger avec les autres.", &[&m.title]);
        if conflict { why.push_str(t(" Un autre fichier porte déjà ce nom : rien n'est fait.")); }
        rows.push(Proposal { kind, src: file, dest, actionable: !conflict, checked: !conflict, why, job: None, orphan: None });
    }
    Ok(())
}

/// (publication, piste) d'un nom d'origine d'audio : « osg_F_001 » -> (« osg », 1). Seulement dans la langue choisie.
fn audio_name(code: &str, lang: &str) -> Option<(String, u32)> {
    let low = code.to_lowercase();
    let (publication, rest) = low.split_once(&format!("_{}_", lang.to_lowercase()))?;
    let mut parts = rest.split('_');
    let numbers: Vec<u32> = parts.by_ref().map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let valid = !publication.is_empty() && publication.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && (1..=2).contains(&numbers.len());
    valid.then(|| (publication.to_string(), numbers[numbers.len() - 1]))
}

/// Ligne « Retirée de jw.org » d'un son, rangée proposée sous son titre si la mémoire de l'outil le connaît.
fn retired_sound(file: PathBuf, s: &Settings, root: &Path, memory: &HashMap<String, catalog::Seen>, code: &str) -> Proposal {
    let ext = file.extension().unwrap_or_default().to_string_lossy().into_owned();
    let dest = match memory.get(&code.to_lowercase()) {
        Some(m) => {
            let parts: Vec<String> = m.path.split(", ").map(String::from).collect();
            orphan_dest(root, RETIRED, &names::target_dir(&parts, s, &m.date), &m.title, code, &ext, s)
        }
        None => {
            let rel = without_language(&file, root, s);
            s.lang_root().join(kind_in(&s.lang_root(), &file)).join(RETIRED).join(without_kind(&rel))
        }
    };
    Proposal { kind: "Retirée de jw.org", src: file, dest, actionable: true, checked: true,
        why: t("Son nom d'origine ne correspond plus à aucun fichier de jw.org.").into(), job: None, orphan: Some((RETIRED, code.to_string())) }
}

/// Un son absent du catalogue : retiré de jw.org si c'est sûr (nom d'origine ou mémoire de l'outil) ;
/// sinon il reste à sa place et il est seulement signalé.
fn old_audio(file: PathBuf, s: &Settings, root: &Path, memory: &HashMap<String, catalog::Seen>, publications: &HashSet<String>) -> Result<Proposal, String> {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    for code in audio_code(&file) {
        let name = audio_name(&code, &s.langue);
        let key = match (memory.get(&code), &name) {
            (Some(seen), _) => seen.key.clone(),
            (None, Some((publication, track))) if publications.contains(publication) => format!("pub-{publication}_{track}_AUDIO"),
            _ => continue,
        };
        // Toujours publié (hors des catégories) : on n'y touche pas.
        if api::media_item(&s.langue, &key)?.is_some() { break; }
        // Le nom d'origine avec ses majuscules, tel qu'il est écrit dans le nom du fichier.
        let original = stem.to_lowercase().find(&code).and_then(|i| stem.get(i..i + code.len())).map_or(code.clone(), String::from);
        return Ok(retired_sound(file, s, root, memory, &original));
    }
    Ok(Proposal::info("Non reconnue", file, t("Son non reconnu comme venant de jw.org : il reste à sa place.").into()))
}

/// Dossiers « _ » d'un nom donné : ceux de « Vidéo » et d'« Audio » dans chaque langue, et les anciens
/// (à la racine, ou directement dans le dossier de la langue).
pub fn lang_dirs(root: &Path, name: &str) -> Vec<PathBuf> {
    let mut out = vec![root.join(name)];
    for d in fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()) {
        out.extend(std::iter::once(d.join(name)).chain(KINDS.iter().map(|k| d.join(k).join(name))).filter(|p| p.is_dir()));
    }
    out
}

/// Langue d'après le nom d'origine, si elle n'est pas celle choisie.
pub fn other_language(stem: &str, s: &Settings) -> Option<String> {
    let lang = codes(stem).iter().find_map(|x| key_from_code(x))?.0;
    (lang != s.langue.to_uppercase()).then_some(lang)
}

/// Chemin sous la racine, sans le dossier de langue.
fn without_language(path: &Path, root: &Path, s: &Settings) -> PathBuf {
    let rel = path.strip_prefix(root).unwrap_or(path);
    let mut parts = rel.components();
    let first = parts.next().map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
    // Un dossier tout en chiffres vient d'une ancienne erreur de détection.
    if (!first.is_empty() && first.chars().all(|c| c.is_ascii_digit())) || first == s.lang_dir(&s.langue) || s.noms_langues.keys().any(|c| s.lang_dir(c) == first) { parts.as_path().to_path_buf() } else { rel.to_path_buf() }
}

pub fn analyse(s: &Settings, cancel: &AtomicBool, status: &dyn Fn(String)) -> Result<Report, String> {
    let root = PathBuf::from(s.dossier.trim());
    if s.dossier.trim().is_empty() || !root.is_dir() { return Err(tf("Le dossier racine n'existe pas : {0}", &[&s.dossier])); }
    let (videos, parts) = videos(&root);
    // Audiodescription toujours comprise, pour ne pas la croire retirée.
    let mut c = Catalog::load(s, true, cancel, status)?;
    publications::add_present(&mut c, s)?;
    let memory = catalog::memory(&s.langue);

    let mut by_code: HashMap<String, (String, VFile)> = HashMap::new();
    let mut by_size: HashMap<u64, Vec<(String, VFile)>> = HashMap::new();
    for (key, m) in &c.media {
        for f in &m.files {
            by_code.insert(catalog::orig_code(&f.url), (key.clone(), f.clone()));
            if f.filesize > 0 { by_size.entry(f.filesize).or_default().push((key.clone(), f.clone())); }
        }
    }

    let mut rows = Vec::new();
    let mut found: Vec<(PathBuf, String, VFile, &str)> = Vec::new();
    let (mut ok, total) = (0, videos.len());
    for (i, (file, size)) in videos.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) { return Err(t("interrompu").into()); }
        status(tf("Analyse {0}/{1}…", &[&(i + 1), &total]));
        let stem = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        // Autre langue : seulement la ranger dans son dossier.
        if let Some(lang) = other_language(&stem, s) {
            let folder = root.join(s.lang_dir(&lang));
            if !file.starts_with(&folder) {
                let dest = folder.join(without_language(&file, &root, s));
                rows.push(Proposal { kind: "Autre langue", why: tf("Fichier d'une autre langue : à ranger dans « {0} ».", &[&s.lang_dir(&lang)]),
                    actionable: !dest.exists(), checked: !dest.exists(), src: file, dest, job: None, orphan: None });
            }
            continue;
        }
        let codes = codes(&stem);
        // 1. Nom d'origine.
        let mut hit = codes.iter().find_map(|x| by_code.get(&x.to_lowercase())).map(|(k, f)| (k.clone(), f.clone(), "le nom d'origine"));
        if let Some((_, f, _)) = &hit {
            if f.filesize > 0 && f.filesize != size {
                rows.push(Proposal::info("Incomplète", file, tf("Taille différente de celle de jw.org ({0} au lieu de {1} octets) : fichier incomplet ou mis à jour. Voir « Contrôler mes fichiers ».", &[&size, &f.filesize])));
                continue;
            }
        }
        // 2. Taille puis empreinte MD5.
        if hit.is_none() {
            if let Some(cands) = by_size.get(&size) {
                if cands.iter().any(|x| !x.1.checksum.is_empty()) {
                    let sum = fs::File::open(&file).and_then(md5::hex).unwrap_or_default();
                    hit = cands.iter().find(|x| x.1.checksum.eq_ignore_ascii_case(&sum)).map(|(k, f)| (k.clone(), f.clone(), "la taille et l'empreinte MD5"));
                } else if cands.len() == 1 {
                    hit = Some((cands[0].0.clone(), cands[0].1.clone(), "la taille (probable)"));
                }
            }
        }
        // 3. Vidéo encore publiée mais hors des catégories ; sinon retirée ou non reconnue.
        let mut retired = false;
        if hit.is_none() {
            if let Some((code, (lang, key))) = codes.iter().find_map(|x| key_from_code(x).map(|k| (x.to_lowercase(), k))) {
                if lang == s.langue.to_uppercase() {
                    match api::media_item(&s.langue, &key)? {
                        Some(m) => if let Some(f) = m.files.iter().find(|f| catalog::orig_code(&f.url) == code && (f.filesize == 0 || f.filesize == size)).cloned() {
                            hit = Some((key.clone(), f, "le nom d'origine (hors des catégories)"));
                            c.media.insert(key, m);
                        },
                        None => retired = true,
                    }
                }
            }
        }
        match hit {
            Some((key, f, how)) => found.push((file, key, f, how)),
            None => {
                let (kind, folder, why) = if retired {
                    ("Retirée de jw.org", RETIRED, "Son nom d'origine ne correspond plus à aucun fichier de jw.org.")
                } else {
                    ("Non reconnue", UNKNOWN, "Ni le nom d'origine, ni la taille, ni l'empreinte MD5 ne correspondent (autre langue, fichier modifié ou pas de jw.org).")
                };
                // Retirée : titre et sous-dossier retrouvés dans la mémoire de l'outil.
                let code = codes.first().map(|x| x.to_string()).unwrap_or_default();
                let rel = without_language(&file, &root, s);
                let mut dest = s.lang_root().join(kind_in(&s.lang_root(), &file)).join(folder).join(without_kind(&rel));
                if let Some(m) = memory.get(&code.to_lowercase()) {
                    let parts: Vec<String> = m.path.split(", ").map(String::from).collect();
                    let ext = file.extension().unwrap_or_default().to_string_lossy().into_owned();
                    dest = orphan_dest(&root, folder, &names::target_dir(&parts, s, &m.date), &m.title, &code, &ext, s);
                }
                // Proposée mais non cochée : à vous de décider.
                rows.push(Proposal { kind, src: file, dest, actionable: true, checked: retired, why: t(why).into(), job: None, orphan: Some((folder, code)) });
            }
        }
    }

    // Bon nom et bon dossier ; le fichier déjà bien nommé est gardé en cas de doublon.
    let name_of = |key: &str, f: &VFile| names::target_name(&c.media[key], f, &s.regles);
    found.sort_by_key(|x| (x.0.file_name().map_or(true, |n| n.to_string_lossy() != name_of(&x.1, &x.2)), x.0.clone()));
    let mut keeper: HashMap<String, PathBuf> = HashMap::new();
    let mut targets: HashSet<String> = HashSet::new();
    for (file, key, f, how) in found {
        if s.noms_origine { ok += 1; subtitle_row(&mut rows, s, &c.media[&key].title, &f, &file, &file); continue; }
        let id = format!("{key}|{}", catalog::orig_code(&f.url));
        let base = file.file_name().unwrap_or_default().to_owned();
        if let Some(first) = keeper.get(&id) {
            rows.push(Proposal { kind: "Doublon", dest: s.lang_root().join(kind_in(&s.lang_root(), &file)).join(DUPLICATES).join(&base), src: file, actionable: true, checked: true,
                why: tf("Même contenu et même qualité que « {0} » (reconnu par {1}).", &[&first.display(), &t(how)]), job: None, orphan: None });
            continue;
        }
        keeper.insert(id, file.clone());
        let kind_dir = s.kind_dir(c.media[&key].is_audio());
        let dirs: Vec<PathBuf> = c.home(&key).iter().map(|p| s.lang_root().join(kind_dir).join(names::target_dir(p, s, &c.media[&key].published))).collect();
        let current = file.parent().unwrap_or(&root).to_path_buf();
        // Hors catégories : rangée dans « _Hors catalogue », dans le dossier de sa langue.
        let dir = if dirs.contains(&current) { current.clone() } else { dirs.first().cloned().unwrap_or_else(|| s.lang_root().join(kind_dir).join(OFF_CATALOG)) };
        let dest = dir.join(name_of(&key, &f));
        let low = dest.to_string_lossy().to_lowercase();
        if dest == file { ok += 1; targets.insert(low); subtitle_row(&mut rows, s, &c.media[&key].title, &f, &file, &dest); continue; }
        let same = low == file.to_string_lossy().to_lowercase();
        let conflict = (dest.exists() && !same) || !targets.insert(low);
        let renamed = dest.file_name() != Some(base.as_os_str());
        let moved = dir != current;
        let kind = if conflict { "Conflit" } else if renamed && moved { "Renommer et déplacer" } else if moved { "Déplacer" } else { "Renommer" };
        let mut why = tf("« {0} » ({1}), reconnue par {2}.", &[&c.media[&key].title, &f.label, &t(how)]);
        if conflict { why.push_str(t(" Un autre fichier porte déjà ce nom : rien n'est fait.")); }
        rows.push(Proposal { kind, src: file.clone(), dest: dest.clone(), actionable: !conflict, checked: !conflict, why, job: None, orphan: None });
        subtitle_row(&mut rows, s, &c.media[&key].title, &f, &file, if conflict { &file } else { &dest });
    }
    sound_rows(&mut rows, s, &c, &root, &mut targets)?;
    // Fichiers « à part » : vidéos et audios, dans « Vidéo » et « Audio » de leur langue. Ceux des anciens
    // emplacements sont proposés au déplacement. « _Hors catalogue » est analysé avec les autres, plus haut.
    // Même nom que ceux de jw.org, « Titre (nom d'origine) » ; la date et le numéro restent à la fin.
    let mut aside_total = 0;
    for special in [REPLACED, RETIRED, DUPLICATES, UNKNOWN, RESTORED] {
        for dir in lang_dirs(&root, special) {
            for file in aside_files(&dir) {
                if cancel.load(Ordering::Relaxed) { return Err(t("interrompu").into()); }
                aside_total += 1;
                let full = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let (stem, number) = split_number(&full);
                let (base, date) = split_date(stem);
                // Le nom d'origine garde ses majuscules ; les recherches se font en minuscules.
                let code = codes(base).first().map(|x| x.to_string());
                let lows: Vec<String> = match &code { Some(x) => vec![x.to_lowercase()], None if sound::is_sound(&file) => audio_code(&file), None => Vec::new() };
                let found = if special == RESTORED { None }
                    else if let Some((key, f)) = lows.iter().find_map(|x| by_code.get(x)) {
                        Some((names::target_name(&c.media[key], f, &s.regles).rsplit_once('.').map_or(String::new(), |x| x.0.to_string()), "le catalogue de jw.org"))
                    } else if let Some((x, m)) = lows.iter().find_map(|x| memory.get(x).map(|m| (x, m))) {
                        Some((format!("{} ({})", names::safe_name(&m.title, &s.regles), code.clone().unwrap_or_else(|| x.clone())), "la mémoire de l'outil"))
                    } else {
                        crate::meta::title(&file).map(|x| names::safe_name(&x, &s.regles)).filter(|x| !x.is_empty())
                            .map(|title| (match &code { Some(cd) => format!("{title} ({cd})"), None => title }, "le titre inscrit dans les propriétés du fichier"))
                    }.filter(|x| !x.0.is_empty());
                let ext = file.extension().unwrap_or_default().to_string_lossy().into_owned();
                // Les remplacées portent leur date de modification à la fin du nom.
                let date = date.map(String::from).or_else(|| if special == REPLACED { download::modified(&file) } else { None });
                let how = found.as_ref().map(|x| x.1);
                let mut name = found.map_or_else(|| base.to_string(), |x| x.0);
                if let Some(d) = &date { name.push_str(&format!(" ({d})")); }
                if let Some(n) = number { name.push_str(&format!(" ({n})")); }
                // Déjà bien nommé (les majuscules seules ne comptent pas) : le nom ne change pas.
                let renamed = name.to_lowercase() != full.to_lowercase();
                let name = if renamed { format!("{name}.{ext}") } else { format!("{full}.{ext}") };
                // Le dossier de la langue : celui où il est déjà ; à la racine, celui du nom d'origine.
                let lang = if dir == root.join(special) { root.join(s.lang_dir(&other_language(&full, s).unwrap_or_else(|| s.langue.clone()))) }
                    else { root.join(dir.strip_prefix(&root).ok().and_then(|d| d.iter().next()).unwrap_or_default()) };
                let inside = file.parent().and_then(|p| p.strip_prefix(&dir).ok()).unwrap_or(Path::new(""));
                let target = lang.join(kind_in(&lang, &file)).join(special).join(without_kind(inside));
                let current = file.parent().unwrap_or(&root).to_path_buf();
                let moved = target != current;
                if !moved && !renamed { ok += 1; continue; }
                let dest = target.join(&name);
                let low = dest.to_string_lossy().to_lowercase();
                let conflict = (dest.exists() && low != file.to_string_lossy().to_lowercase()) || !targets.insert(low);
                let mut why = match how {
                    Some(how) if renamed => tf("Fichier à part (« {0} ») : nom d'après {1}.", &[&special, &t(how)]),
                    _ => String::new(),
                };
                if moved {
                    if !why.is_empty() { why.push(' '); }
                    why.push_str(&tf("À ranger dans le dossier « {0} ».", &[&target.strip_prefix(&root).unwrap_or(&target).display()]));
                }
                if conflict { why.push_str(t(" Un autre fichier porte déjà ce nom : rien n'est fait.")); }
                // Une vidéo non reconnue nommée d'après ses seules propriétés : à vous de décider.
                let checked = !conflict && !(special == UNKNOWN && renamed && how == Some("le titre inscrit dans les propriétés du fichier"));
                let kind = if conflict { "Conflit" } else if renamed && moved { "Renommer et déplacer" } else if moved { "Déplacer" } else { "Renommer" };
                rows.push(Proposal { kind, src: file, dest, actionable: !conflict, checked, why, job: None, orphan: None });
            }
        }
    }
    let total = total + aside_total;
    if s.noms_origine { keep_in_place(&mut rows); }
    else { for dir in emptied(&root, &rows) {
        rows.push(Proposal { kind: "Dossier vide", src: dir, dest: PathBuf::new(), actionable: true, checked: true,
            why: t("Dossier vide après le rangement : il sera supprimé.").into(), job: None, orphan: None });
    } }
    let summary = tf("{0} fichier(s) analysé(s), {1} déjà en ordre, {2} proposition(s), {3} téléchargement(s) interrompu(s).", &[&total, &ok, &rows.len(), &parts]);
    Ok(Report { title: "Analyse du dossier : propositions", root, rows, summary, seen: total })
}

/// Dossier de JW Library gardé : aucun renommage ni déplacement. Les vidéos retirées ou non reconnues sont seulement signalées.
pub fn keep_in_place(rows: &mut Vec<Proposal>) {
    rows.retain(|r| r.job.is_some() || ["Incomplète", "Retirée de jw.org", "Non reconnue"].contains(&r.kind));
    for r in rows.iter_mut().filter(|r| r.job.is_none()) {
        (r.actionable, r.checked, r.orphan, r.dest) = (false, false, None, PathBuf::new());
        if r.kind == "Retirée de jw.org" { r.why = t("Elle n'est plus sur jw.org.").into(); }
    }
}

/// Dossiers qui seront vides une fois les lignes appliquées, les plus profonds d'abord.
fn emptied(root: &Path, rows: &[Proposal]) -> Vec<PathBuf> {
    let mut leaving = HashSet::new();
    for r in rows.iter().filter(|r| r.checked && r.actionable && r.job.is_none()) {
        leaving.insert(r.src.clone());
        for x in FOLLOWERS { leaving.insert(r.src.with_extension(x)); }
        leaving.extend(actions::documents(&r.src));
    }
    let arriving: Vec<&Path> = rows.iter().filter(|r| r.checked && r.actionable).map(|r| r.dest.as_path()).collect();
    fn visit(dir: &Path, leaving: &HashSet<PathBuf>, arriving: &[&Path], out: &mut Vec<PathBuf>) -> bool {
        let Ok(rd) = fs::read_dir(dir) else { return false };
        let mut empty = !arriving.iter().any(|d| d.starts_with(dir));
        for e in rd.flatten() {
            let p = e.path();
            let gone = if e.file_type().map_or(false, |t| t.is_dir()) { visit(&p, leaving, arriving, out) } else { leaving.contains(&p) };
            empty &= gone;
        }
        if empty { out.push(dir.to_path_buf()); }
        empty
    }
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(root) else { return out };
    for e in rd.flatten() {
        let special = [DUPLICATES, UNKNOWN].iter().any(|s| e.file_name() == *s);
        if (!special || leaving.iter().any(|p| p.starts_with(e.path()))) && e.file_type().map_or(false, |t| t.is_dir()) { visit(&e.path(), &leaving, &arriving, &mut out); }
    }
    out
}

/// Déplace sans jamais écraser.
fn move_safe(src: &Path, dest: &Path) -> Result<(), String> {
    let err = |e: std::io::Error| e.to_string();
    if let Some(d) = dest.parent() { fs::create_dir_all(d).map_err(err)?; }
    if src.to_string_lossy().to_lowercase() == dest.to_string_lossy().to_lowercase() {
        // Changement de majuscules seulement : passer par un nom temporaire.
        let tmp = src.with_extension("renommage");
        fs::rename(src, &tmp).map_err(err)?;
        return fs::rename(&tmp, dest).map_err(err);
    }
    if dest.exists() { return Err("un fichier porte déjà ce nom".into()); }
    fs::rename(src, dest).map_err(err)
}

/// Chemin d'une vidéo retirée ou non reconnue dont on connaît le titre.
pub fn orphan_dest(root: &Path, folder: &str, sub: &Path, title: &str, code: &str, ext: &str, s: &Settings) -> PathBuf {
    let mut name = names::safe_name(title, &s.regles);
    if !code.is_empty() { name.push_str(&format!(" ({code})")); }
    let lang = root.join(s.lang_dir(&s.langue));
    let kind = kind_in(&lang, Path::new(&format!("{name}.{ext}")));
    lang.join(kind).join(folder).join(sub).join(format!("{name}.{ext}"))
}

fn subtitle_row(rows: &mut Vec<Proposal>, s: &Settings, title: &str, f: &VFile, src: &Path, dest: &Path) {
    let Some(url) = f.subtitles.as_ref().map(|x| x.url.clone()).filter(|u| s.sous_titres_fichier && !u.is_empty()) else { return };
    if ["srt", "vtt"].iter().any(|x| src.with_extension(x).exists() || dest.with_extension(x).exists()) { return; }
    let job = Job { title: title.into(), category: String::new(), url: f.url.clone(), size: f.filesize,
        target: dest.into(), sub_url: Some(url), subs_only: true, replace: false, old: None, sound: None, script: None };
    rows.push(Proposal { kind: "Sous-titres", src: src.into(), dest: dest.with_extension(&s.format_sous_titres), actionable: true, checked: true,
        why: tf("« {0} » : sous-titres disponibles sur jw.org mais absents à côté de la vidéo.", &[&title]), job: Some(job), orphan: None });
}

/// Applique les lignes cochées ; les sous-titres du même nom suivent la vidéo.
/// Renvoie le bilan et les téléchargements à lancer ensuite.
pub fn apply(report: &Report, lang: &str) -> (String, Vec<Job>) {
    let (mut done, mut errors, mut removed) = (0, 0, 0);
    let mut jobs = Vec::new();
    for r in report.rows.iter().filter(|r| r.checked && r.actionable) {
        // remove_dir refuse un dossier qui contient encore quelque chose.
        if r.kind == "Dossier vide" {
            if fs::remove_dir(&r.src).is_ok() {
                removed += 1;
                download::log_line(&report.root, lang, r.kind, "", "", "", 0, &r.src.to_string_lossy(), "");
            }
            continue;
        }
        if let Some(job) = &r.job {
            let mut job = job.clone();
            // La vidéo a pu rester à son ancienne place.
            if job.subs_only && !job.target.exists() { job.target = r.src.clone(); }
            jobs.push(job);
            continue;
        }
        let mut dest = r.dest.clone();
        // Dans les dossiers « _ », un nom déjà pris reçoit un numéro.
        if r.orphan.is_some() || r.kind == "Doublon" {
            let stem = r.dest.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let ext = r.dest.extension().unwrap_or_default().to_string_lossy().into_owned();
            let mut n = 2;
            while dest.exists() { dest.set_file_name(format!("{stem} ({n}).{ext}")); n += 1; }
        }
        let result = move_safe(&r.src, &dest);
        if result.is_ok() {
            for x in FOLLOWERS {
                let sub = r.src.with_extension(x);
                if sub.exists() && move_safe(&sub, &dest.with_extension(x)).is_ok() { whisper::renamed(&sub, &dest.with_extension(x)); }
            }
            actions::move_documents(&r.src, &dest);
        }
        let file = dest.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let from = r.src.to_string_lossy();
        match result {
            Ok(()) => { done += 1; download::log_line(&report.root, lang, r.kind, "", "", &file, 0, &format!("{from} -> {}", dest.display()), ""); }
            Err(e) => { errors += 1; download::log_line(&report.root, lang, "Erreur analyse", "", "", &file, 0, &format!("{from} : {e}"), ""); }
        }
    }
    let extra = if removed > 0 { tf(" {0} dossier(s) vide(s) supprimé(s).", &[&removed]) } else { String::new() };
    (tf("Appliqué : {0} fichier(s) rangé(s), {1} erreur(s). Rien n'a été supprimé.", &[&done, &errors]) + &extra, jobs)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aside_in_kind_folders() {
        let dir = std::env::temp_dir().join(format!("jw-aside-{}", std::process::id()));
        let s = Settings { dossier: dir.to_string_lossy().into_owned(), ..Default::default() };
        for (d, name) in [("Français/Vidéo/Films", "a.mp4"), ("Français/Vidéo/_Doublons", "b.mp4"), ("Français/Audio/_Doublons", "c.mp3"),
                          ("_Doublons", "d.mp4"), ("Français/Vidéo/_Doublons", "b.mp3")] {
            fs::create_dir_all(dir.join(d)).unwrap();
            fs::write(dir.join(d).join(name), "x").unwrap();
        }
        // Les dossiers « _ » ne comptent pas comme des vidéos rangées, et tous les emplacements sont reconnus.
        assert_eq!(videos(&dir).0.iter().map(|x| x.0.file_name().unwrap().to_owned()).collect::<Vec<_>>(), ["a.mp4"]);
        let mut found: Vec<String> = lang_dirs(&dir, DUPLICATES).iter().flat_map(|d| aside_files(d))
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        found.sort();
        // « b.mp3 » accompagne « b.mp4 » : il n'est pas compté à part.
        assert_eq!(found, ["b.mp4", "c.mp3", "d.mp4"]);
        let lang = s.lang_root();
        assert_eq!(kind_in(&lang, Path::new("osg_F_001.mp3")), "Audio");
        assert_eq!(kind_in(&lang, Path::new("x (jwb-1_F_04_r720P).mp3")), "Vidéo");
        assert_eq!(orphan_dest(&dir, RETIRED, Path::new("S"), "T", "osg_F_001", "mp3", &s), lang.join("Audio").join(RETIRED).join("S").join("T (osg_F_001).mp3"));
        assert_eq!(audio_name("osg_f_001", "F"), Some(("osg".into(), 1)));
        assert_eq!(audio_name("mes chansons_f_1", "F"), None);
        assert_eq!(audio_name("osg_e_001", "F"), None);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn in_place() {
        let mut rows: Vec<Proposal> = ["Renommer", "Doublon", "Conflit", "Autre langue", "Retirée de jw.org", "Incomplète"].into_iter()
            .map(|k| Proposal { actionable: true, checked: true, ..Proposal::info(k, "a.mp4".into(), String::new()) }).collect();
        keep_in_place(&mut rows);
        assert_eq!(rows.iter().map(|r| r.kind).collect::<Vec<_>>(), ["Retirée de jw.org", "Incomplète"]);
        assert!(rows.iter().all(|r| !r.actionable && !r.checked));
    }
    #[test]
    fn dates() {
        assert_eq!(split_date("Titre (jwb-1_F_04_r720P) (2026-12-21)"), ("Titre (jwb-1_F_04_r720P)", Some("2026-12-21")));
        assert_eq!(split_date("Titre (jwb-1_F_04_r720P)"), ("Titre (jwb-1_F_04_r720P)", None));
    }
    #[test]
    fn original_names() {
        assert_eq!(codes("Titre (jwb-142_F_04_r720P)"), ["jwb-142_F_04_r720P"]);
        assert_eq!(codes("Titre (jwb-142_f_04_r720p)"), ["jwb-142_f_04_r720p"]);
        assert_eq!(key_from_code("thv_F_01_r720P"), Some(("F".into(), "pub-thv_1_VIDEO".into())));
        assert_eq!(key_from_code("mwbv_F_202607_02_r720P"), Some(("F".into(), "pub-mwbv_202607_2_VIDEO".into())));
        assert_eq!(key_from_code("jwb-142_F_04_r720P"), Some(("F".into(), "pub-jwb-142_4_VIDEO".into())));
        assert_eq!(key_from_code("501100026_F_cnt_1_r720P"), Some(("F".into(), "docid-501100026_1_VIDEO".into())));
    }
}
