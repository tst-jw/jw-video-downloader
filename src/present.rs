//! Index des fichiers déjà présents sous le dossier racine (nom sans extension, minuscules -> taille).
use std::{collections::HashMap, fs, path::Path};

pub fn scan(root: &str) -> HashMap<String, Vec<u64>> {
    let mut m = HashMap::new();
    if !root.trim().is_empty() { walk(Path::new(root), &mut m, 0); }
    m
}

fn walk(dir: &Path, m: &mut HashMap<String, Vec<u64>>, depth: u32) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth < 8 && e.file_name() != "_Doublons" { walk(&p, m, depth + 1); }
        } else if p.extension().map_or(false, |x| x.eq_ignore_ascii_case("mp4")) {
            if let (Some(s), Ok(md)) = (p.file_stem(), e.metadata()) {
                m.entry(s.to_string_lossy().to_lowercase()).or_default().push(md.len());
            }
        }
    }
}

/// Présente : un fichier dont le nom contient le nom d'origine (ex. jwb-142_F_04_r720P) avec la même taille.
pub fn is_present(idx: &HashMap<String, Vec<u64>>, url: &str, size: u64) -> bool {
    let code = url.rsplit('/').next().unwrap_or("").rsplit_once('.').map_or("", |x| x.0).to_lowercase();
    if code.is_empty() { return false; }
    idx.iter().any(|(name, sizes)| name.contains(&code) && sizes.contains(&size))
}
