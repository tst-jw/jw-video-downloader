//! Index des fichiers déjà présents sous le dossier racine (nom sans extension, minuscules -> taille, chemin).
use std::{collections::HashMap, fs, path::{Path, PathBuf}};

use crate::{api::{Media, VFile}, sound};

#[derive(Default)]
pub struct Index {
    /// Nom sans extension (minuscules) -> (taille, chemin).
    pub files: HashMap<String, Vec<(u64, PathBuf)>>,
    /// Fichiers son, par nom d'origine sans la qualité : « jwb-142_f_04 ».
    sounds: HashMap<String, PathBuf>,
    /// Fichiers de sous-titres, par nom entier et par nom d'origine sans la qualité.
    subtitles: HashMap<String, PathBuf>,
}

pub fn scan(root: &str) -> Index {
    let mut m = Index::default();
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
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("srt") || x.eq_ignore_ascii_case("vtt")) {
            if let Some(stem) = p.file_stem() {
                for key in keys(&stem.to_string_lossy().to_lowercase()) { m.subtitles.entry(key).or_insert_with(|| p.clone()); }
            }
        } else if sound::is_sound(&p) || p.extension().map_or(false, |x| x.eq_ignore_ascii_case("mp4")) {
            if let (Some(s), Ok(md)) = (p.file_stem(), e.metadata()) {
                let stem = s.to_string_lossy().to_lowercase();
                if sound::is_sound(&p) && md.len() > 0 {
                    for key in keys(&stem) { m.sounds.insert(key, p.clone()); }
                }
                m.files.entry(stem).or_default().push((md.len(), p.clone()));
            }
        }
    }
}

/// Présente : un fichier dont le nom contient le nom d'origine (ex. jwb-142_F_04_r720P) avec la même taille.
pub fn find<'a>(idx: &'a Index, url: &str, size: u64) -> Option<&'a Path> {
    let code = url.rsplit('/').next().unwrap_or("").rsplit_once('.').map_or("", |x| x.0).to_lowercase();
    if code.is_empty() { return None; }
    idx.files.iter().filter(|(name, _)| name.contains(&code))
        .find_map(|(_, files)| files.iter().find(|f| f.0 == size).map(|f| f.1.as_path()))
}

/// « jwb-142_f_04_r720p » -> « jwb-142_f_04 » : le son d'une vidéo vaut pour toutes ses qualités.
pub fn without_quality(code: &str) -> &str {
    match code.rsplit_once("_r") {
        Some((base, q)) if q.strip_suffix('p').is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())) => base,
        _ => code,
    }
}

/// Noms d'origine possibles d'un fichier (en minuscules) : son nom entier et ce qui est entre parenthèses.
pub fn keys(stem: &str) -> Vec<String> {
    let inside = stem.split('(').skip(1).filter_map(|x| x.split_once(')')).map(|x| x.0);
    std::iter::once(stem).chain(inside).map(|x| without_quality(x).to_string()).collect()
}

/// Le fichier son d'une vidéo, d'après son adresse sur jw.org.
pub fn sound_of<'a>(idx: &'a Index, url: &str) -> Option<&'a Path> {
    let code = url.rsplit('/').next().unwrap_or("").rsplit_once('.').map_or("", |x| x.0).to_lowercase();
    idx.sounds.get(without_quality(&code)).map(PathBuf::as_path)
}

impl Index {
    /// Le fichier de sous-titres d'une vidéo absente : d'après son nom d'origine, ou le nom qu'elle aurait (`target`).
    pub fn subtitle(&self, url: &str, target: &Path) -> Option<&Path> {
        let code = url.rsplit('/').next().unwrap_or("").rsplit_once('.').map_or("", |x| x.0).to_lowercase();
        let name = target.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
        // Les numéros seuls, entre parenthèses, ne désignent pas une vidéo.
        for key in [without_quality(&code), without_quality(&name)] {
            if key.contains(|c: char| !c.is_ascii_digit()) { if let Some(p) = self.subtitles.get(key) { return Some(p); } }
        }
        None
    }
}

/// (le fichier, le son à part) d'une vidéo ; un audio de jw.org n'a que le fichier.
pub fn locate(idx: &Index, m: &Media, f: &VFile) -> (Option<PathBuf>, Option<PathBuf>) {
    let file = find(idx, &f.url, f.filesize).map(Path::to_path_buf);
    if m.is_audio() { return (file, None); }
    let sound = file.as_deref().and_then(|v| sound::siblings(v).next()).or_else(|| sound_of(idx, &f.url).map(Path::to_path_buf));
    (file, sound)
}

#[cfg(test)]
mod tests {
    #[test]
    fn sound_names() {
        assert_eq!(super::keys("titre (jwb-142_f_04_r720p) (2)"), ["titre (jwb-142_f_04_r720p) (2)", "jwb-142_f_04", "2"]);
        assert_eq!(super::keys("osg_f_119"), ["osg_f_119"]);
    }
}
