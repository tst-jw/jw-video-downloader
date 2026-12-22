//! Index des fichiers déjà présents sous le dossier racine (nom sans extension, minuscules -> taille, chemin).
use std::{collections::HashMap, fs, path::{Path, PathBuf}};

pub type Index = HashMap<String, Vec<(u64, PathBuf)>>;

pub fn scan(root: &str) -> Index {
    let mut m = HashMap::new();
    if !root.trim().is_empty() { walk(Path::new(root), &mut m, 0); }
    m
}

/// Les vidéos à part ne comptent pas comme déjà téléchargées.
const ASIDE: [&str; 5] = ["_Doublons", "_Remplacées", "_Retirées de jw.org", "_Non reconnues", "_Hors catalogue"];

fn walk(dir: &Path, m: &mut Index, depth: u32) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth < 8 && !ASIDE.iter().any(|a| e.file_name() == *a) { walk(&p, m, depth + 1); }
        } else if p.extension().map_or(false, |x| x.eq_ignore_ascii_case("mp4")) {
            if let (Some(s), Ok(md)) = (p.file_stem(), e.metadata()) {
                m.entry(s.to_string_lossy().to_lowercase()).or_default().push((md.len(), p.clone()));
            }
        }
    }
}

/// Présente : un fichier dont le nom contient le nom d'origine (ex. jwb-142_F_04_r720P) avec la même taille.
pub fn find<'a>(idx: &'a Index, url: &str, size: u64) -> Option<&'a Path> {
    let code = url.rsplit('/').next().unwrap_or("").rsplit_once('.').map_or("", |x| x.0).to_lowercase();
    if code.is_empty() { return None; }
    idx.iter().filter(|(name, _)| name.contains(&code))
        .find_map(|(_, files)| files.iter().find(|f| f.0 == size).map(|f| f.1.as_path()))
}
