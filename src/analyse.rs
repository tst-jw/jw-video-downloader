//! Analyse du dossier racine (comme la v3) : reconnaît les vidéos et propose, sans rien modifier.
//! Rien n'est appliqué sans validation, rien n'est supprimé ni écrasé.
use crate::{api::{self, Media, VFile}, download, md5, names, plan, settings::Settings};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

const DUPLICATES: &str = "_Doublons";
const RETIRED: &str = "_Retirées de jw.org";
const UNKNOWN: &str = "_Non reconnues";

pub struct Proposal {
    pub kind: &'static str,
    pub src: PathBuf,
    pub dest: PathBuf,
    pub actionable: bool,
    pub checked: bool,
    pub why: String,
}

pub struct Report { pub root: PathBuf, pub rows: Vec<Proposal>, pub summary: String }

/// Noms d'origine jw.org contenus dans un nom de fichier (« jwb-142_F_04_r720P »).
fn codes(stem: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for token in stem.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')) {
        let mut from = 0;
        while let Some(i) = token[from..].find("_r") {
            let digits = from + i + 2;
            let end = digits + token[digits..].bytes().take_while(u8::is_ascii_digit).count();
            if end > digits && token[end..].starts_with('P') {
                let code = token[..=end].trim_start_matches(['_', '-']);
                out.push(code);
            }
            from = digits;
        }
    }
    out
}

/// (langue, clé jw.org) déduites d'un nom d'origine.
fn key_from_code(code: &str) -> Option<(String, String)> {
    let p: Vec<&str> = code.rsplitn(2, "_r").nth(1)?.split('_').collect();
    let n = p.len();
    let track: u32 = p.last()?.parse().ok()?;
    if n >= 4 && p[n - 2].eq_ignore_ascii_case("cnt") {
        Some((p[n - 3].to_uppercase(), format!("docid-{}_{track}_VIDEO", p[..n - 3].join("_"))))
    } else if n >= 3 {
        Some((p[n - 2].to_uppercase(), format!("pub-{}_{track}_VIDEO", p[..n - 2].join("_"))))
    } else { None }
}

fn orig_code(f: &VFile) -> String {
    let name = f.url.rsplit('/').next().unwrap_or("");
    name.rsplit_once('.').map_or(name, |x| x.0).to_lowercase()
}

fn walk(dir: &Path, root: &Path, videos: &mut Vec<(PathBuf, u64)>, parts: &mut usize) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            let special = dir == root && [DUPLICATES, RETIRED, UNKNOWN].iter().any(|s| e.file_name() == *s);
            if !special { walk(&p, root, videos, parts); }
            continue;
        }
        let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        if ext == "part" { *parts += 1; }
        if ext == "mp4" || ext == "m4v" {
            if let Ok(md) = e.metadata() { videos.push((p, md.len())); }
        }
    }
}

struct Catalog { media: HashMap<String, Media>, paths: HashMap<String, Vec<Vec<String>>> }

fn catalog(s: &Settings, cancel: &AtomicBool, status: &dyn Fn(String)) -> Result<Catalog, String> {
    let mut leaves = Vec::new();
    status("Lecture des catégories de jw.org…".into());
    // Audiodescription toujours comprise, pour ne pas la croire retirée.
    plan::leaves(&s.langue, "VideoOnDemand", &[], true, cancel, &mut leaves)?;
    let mut c = Catalog { media: HashMap::new(), paths: HashMap::new() };
    for (i, (key, path)) in leaves.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) { return Err("interrompu".into()); }
        status(format!("Catalogue jw.org : catégorie {}/{}…", i + 1, leaves.len()));
        // Une erreur arrête tout : un catalogue incomplet ferait passer des vidéos pour retirées.
        for m in api::category_media(&s.langue, key)? {
            if m.key.is_empty() { continue; }
            let p = c.paths.entry(m.key.clone()).or_default();
            if !p.contains(path) { p.push(path.clone()); }
            c.media.entry(m.key.clone()).or_insert(m);
        }
    }
    Ok(c)
}

pub fn analyse(s: &Settings, cancel: &AtomicBool, status: &dyn Fn(String)) -> Result<Report, String> {
    let root = PathBuf::from(s.dossier.trim());
    if s.dossier.trim().is_empty() || !root.is_dir() { return Err(format!("Le dossier racine n'existe pas : {}", s.dossier)); }
    let (mut videos, mut parts) = (Vec::new(), 0);
    walk(&root, &root, &mut videos, &mut parts);
    videos.sort();
    let mut c = catalog(s, cancel, status)?;

    let mut by_code: HashMap<String, (String, VFile)> = HashMap::new();
    let mut by_size: HashMap<u64, Vec<(String, VFile)>> = HashMap::new();
    for (key, m) in &c.media {
        for f in &m.files {
            by_code.insert(orig_code(f), (key.clone(), f.clone()));
            if f.filesize > 0 { by_size.entry(f.filesize).or_default().push((key.clone(), f.clone())); }
        }
    }

    let mut rows = Vec::new();
    let mut found: Vec<(PathBuf, String, VFile, &str)> = Vec::new();
    let (mut ok, total) = (0, videos.len());
    for (i, (file, size)) in videos.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) { return Err("interrompu".into()); }
        status(format!("Analyse {}/{total}…", i + 1));
        let stem = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let codes = codes(&stem);
        // 1. Nom d'origine.
        let mut hit = codes.iter().find_map(|x| by_code.get(&x.to_lowercase())).map(|(k, f)| (k.clone(), f.clone(), "le nom d'origine"));
        if let Some((_, f, _)) = &hit {
            if f.filesize > 0 && f.filesize != size {
                rows.push(Proposal { kind: "Incomplète", src: file, dest: PathBuf::new(), actionable: false, checked: false,
                    why: format!("Taille différente de celle de jw.org ({size} au lieu de {} octets) : fichier incomplet ou vidéo mise à jour. Rien n'est changé.", f.filesize) });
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
                        Some(m) => if let Some(f) = m.files.iter().find(|f| orig_code(f) == code && (f.filesize == 0 || f.filesize == size)).cloned() {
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
                    ("Retirée de jw.org", RETIRED, "Son nom d'origine ne correspond plus à aucune vidéo de jw.org.")
                } else {
                    ("Non reconnue", UNKNOWN, "Ni le nom d'origine, ni la taille, ni l'empreinte MD5 ne correspondent (autre langue, vidéo modifiée ou pas de jw.org).")
                };
                let dest = root.join(folder).join(file.file_name().unwrap_or_default());
                // Proposée mais non cochée : à vous de décider.
                rows.push(Proposal { kind, src: file, dest, actionable: true, checked: false, why: why.into() });
            }
        }
    }

    // Bon nom et bon dossier ; le fichier déjà bien nommé est gardé en cas de doublon.
    let mode = if s.sous_dossier { s.rangement.as_str() } else { "racine" };
    let name_of = |key: &str, f: &VFile| names::target_name(&c.media[key], f, &s.regles);
    found.sort_by_key(|x| (x.0.file_name().map_or(true, |n| n.to_string_lossy() != name_of(&x.1, &x.2)), x.0.clone()));
    let mut keeper: HashMap<String, PathBuf> = HashMap::new();
    let mut targets: HashSet<String> = HashSet::new();
    for (file, key, f, how) in found {
        let id = format!("{key}|{}", orig_code(&f));
        let base = file.file_name().unwrap_or_default().to_owned();
        if let Some(first) = keeper.get(&id) {
            rows.push(Proposal { kind: "Doublon", dest: root.join(DUPLICATES).join(&base), src: file, actionable: true, checked: true,
                why: format!("Même vidéo et même qualité que « {} » (reconnue par {how}).", first.display()) });
            continue;
        }
        keeper.insert(id, file.clone());
        let dirs: Vec<PathBuf> = c.paths.get(&key).map_or(vec![], |v| v.iter().map(|p| root.join(names::target_dir(p, mode, &s.regles))).collect());
        let current = file.parent().unwrap_or(&root).to_path_buf();
        // Hors catégories : la vidéo reste dans son dossier.
        let dir = if dirs.contains(&current) { current.clone() } else { dirs.first().cloned().unwrap_or(current.clone()) };
        let dest = dir.join(name_of(&key, &f));
        let low = dest.to_string_lossy().to_lowercase();
        if dest == file { ok += 1; targets.insert(low); continue; }
        let same = low == file.to_string_lossy().to_lowercase();
        let conflict = (dest.exists() && !same) || !targets.insert(low);
        let renamed = dest.file_name() != Some(base.as_os_str());
        let moved = dir != current;
        let kind = if conflict { "Conflit" } else if renamed && moved { "Renommer et déplacer" } else if moved { "Déplacer" } else { "Renommer" };
        let mut why = format!("« {} » ({}), reconnue par {how}.", c.media[&key].title, f.label);
        if conflict { why.push_str(" Un autre fichier porte déjà ce nom : rien n'est fait."); }
        rows.push(Proposal { kind, src: file, dest, actionable: !conflict, checked: !conflict, why });
    }
    let summary = format!("{total} vidéo(s) analysée(s), {ok} déjà en ordre, {} proposition(s), {parts} téléchargement(s) interrompu(s).", rows.len());
    Ok(Report { root, rows, summary })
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

/// Applique les lignes cochées ; les sous-titres du même nom suivent la vidéo.
pub fn apply(report: &Report, lang: &str) -> String {
    let (mut done, mut errors) = (0, 0);
    for r in report.rows.iter().filter(|r| r.checked && r.actionable) {
        let mut dest = r.dest.clone();
        // Dans les dossiers « _ », un nom déjà pris reçoit un numéro.
        if ["Doublon", "Retirée de jw.org", "Non reconnue"].contains(&r.kind) {
            let stem = r.dest.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let ext = r.dest.extension().unwrap_or_default().to_string_lossy().into_owned();
            let mut n = 2;
            while dest.exists() { dest.set_file_name(format!("{stem} ({n}).{ext}")); n += 1; }
        }
        let result = move_safe(&r.src, &dest);
        if result.is_ok() {
            for x in ["srt", "vtt"] {
                let sub = r.src.with_extension(x);
                if sub.exists() { let _ = move_safe(&sub, &dest.with_extension(x)); }
            }
        }
        let file = dest.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let from = r.src.to_string_lossy();
        match result {
            Ok(()) => { done += 1; download::log_line(&report.root, lang, r.kind, "", "", &file, 0, &format!("{from} -> {}", dest.display()), ""); }
            Err(e) => { errors += 1; download::log_line(&report.root, lang, "Erreur analyse", "", "", &file, 0, &format!("{from} : {e}"), ""); }
        }
    }
    format!("Analyse appliquée : {done} fichier(s) rangé(s), {errors} erreur(s). Rien n'a été supprimé.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_names() {
        assert_eq!(codes("Titre (jwb-142_F_04_r720P)"), ["jwb-142_F_04_r720P"]);
        assert_eq!(key_from_code("thv_F_01_r720P"), Some(("F".into(), "pub-thv_1_VIDEO".into())));
        assert_eq!(key_from_code("501100026_F_cnt_1_r720P"), Some(("F".into(), "docid-501100026_1_VIDEO".into())));
    }
}
