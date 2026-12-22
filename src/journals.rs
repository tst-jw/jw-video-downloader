//! Où sont enregistrés les journaux, et leur nettoyage à la demande.
//! Deux journaux : celui des opérations (téléchargements, déplacements, erreurs : « JW Video Downloader - journal.csv »,
//! par défaut dans le dossier racine) et celui des activités (la fenêtre Activité : « journal-des-activites.txt »,
//! par défaut dans les données de l'application).
use crate::{catalog, settings::Settings};
use std::path::{Path, PathBuf};

pub const OPS_NAME: &str = "JW Video Downloader - journal";
pub const ACTIVITY_FILE: &str = "journal-des-activites.txt";

fn custom(path: &str) -> Option<PathBuf> {
    let p = path.trim();
    (!p.is_empty()).then(|| PathBuf::from(p))
}

/// Dossier du journal des opérations (le dossier racine tant qu'aucun autre n'est choisi).
pub fn ops_dir(s: &Settings) -> PathBuf { custom(&s.dossier_journal).unwrap_or_else(|| PathBuf::from(s.dossier.trim())) }

/// Dossier du journal des activités (les données de l'application tant qu'aucun autre n'est choisi).
pub fn activity_dir(s: &Settings) -> PathBuf { custom(&s.dossier_activites).unwrap_or_else(catalog::data_dir) }

/// Le fichier du journal des activités.
pub fn activity_file(s: &Settings) -> PathBuf { activity_dir(s).join(ACTIVITY_FILE) }

fn is_journal(name: &str) -> bool {
    let lower = name.to_lowercase();
    let ext_ok = ["csv", "txt", "html"].iter().any(|e| lower.ends_with(&format!(".{e}")));
    (lower.starts_with(&OPS_NAME.to_lowercase()) && ext_ok) || lower.starts_with("journal-des-activites")
}

/// Tous les fichiers de journal trouvés (actuels, anciens et temporaires), avec leur taille.
pub fn found(s: &Settings) -> Vec<(PathBuf, u64)> {
    let mut dirs: Vec<PathBuf> = vec![ops_dir(s), PathBuf::from(s.dossier.trim()), activity_dir(s), catalog::data_dir(), std::env::temp_dir()];
    // Les journaux d'une ancienne version se trouvaient aussi dans les dossiers de langue.
    if let Ok(rd) = std::fs::read_dir(s.dossier.trim()) { dirs.extend(rd.flatten().map(|e| e.path()).filter(|p| p.is_dir())); }
    let mut out: Vec<(PathBuf, u64)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_file() && is_journal(&name) && seen.insert(p.to_string_lossy().to_lowercase()) {
                out.push((p, e.metadata().map(|m| m.len()).unwrap_or(0)));
            }
        }
    }
    out.sort();
    out
}

/// Le journal des opérations actuel (le fichier dans le format choisi).
pub fn current_ops(s: &Settings) -> Vec<(PathBuf, u64)> {
    let ext = if s.journal_format == "txt" || s.journal_format == "html" { s.journal_format.as_str() } else { "csv" };
    let p = ops_dir(s).join(format!("{OPS_NAME}.{ext}"));
    if p.is_file() { vec![(p.clone(), std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0))] } else { Vec::new() }
}

/// Supprime les fichiers ; renvoie le nombre de fichiers qui n'ont pas pu l'être.
pub fn remove(files: &[PathBuf]) -> usize { files.iter().filter(|p| std::fs::remove_file(p).is_err() && p.exists()).count() }

pub fn show(p: &Path) { crate::win::open(p); }

#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        assert!(super::is_journal("JW Video Downloader - journal.csv"));
        assert!(super::is_journal("JW Video Downloader - journal.HTML"));
        assert!(super::is_journal("journal-des-activites.txt"));
        assert!(!super::is_journal("JW Video Downloader - journal.mp4"));
        assert!(!super::is_journal("notes.txt"));
    }
}
