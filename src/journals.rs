//! Le journal : un seul fichier pour les opérations (téléchargements, déplacements, erreurs) et les activités
//! (ce que montre la fenêtre Activité), « JW Video Downloader - journal.csv » (ou .txt, .html), par défaut dans
//! le dossier racine. Son écriture, sa conversion d'un format à l'autre et son nettoyage à la demande.
use crate::{catalog, settings::Settings};
use std::{fs, io::Write, path::{Path, PathBuf}, sync::Mutex};

pub const OPS_NAME: &str = "JW Video Downloader - journal";
/// Colonnes d'une ligne du journal (mêmes que la v3).
pub const HEAD: [&str; 9] = ["Date", "Statut", "Catégorie", "Titre", "Fichier", "Taille (Mo)", "Langue", "Détail", "Lien"];
/// Statut des lignes venues de la fenêtre Activité.
pub const ACTIVITY: &str = "Activité";

pub type Cells = [String; 9];

static LOCK: Mutex<()> = Mutex::new(());

fn custom(path: &str) -> Option<PathBuf> {
    let p = path.trim();
    (!p.is_empty()).then(|| PathBuf::from(p))
}

/// Dossier du journal : celui choisi, sinon le dossier racine (les données de l'application tant qu'il n'existe pas).
pub fn ops_dir(s: &Settings) -> PathBuf {
    custom(&s.dossier_journal).or_else(|| custom(&s.dossier).filter(|p| p.is_dir())).unwrap_or_else(catalog::data_dir)
}

/// csv, txt ou html.
pub fn kind(s: &Settings) -> &'static str {
    match s.journal_format.as_str() { "txt" => "txt", "html" => "html", _ => "csv" }
}

/// Le fichier du journal, dans le format choisi.
pub fn file(s: &Settings) -> PathBuf { ops_dir(s).join(format!("{OPS_NAME}.{}", kind(s))) }

fn header(kind: &str) -> String {
    match kind {
        "txt" => "\u{feff}".to_string(),
        // Le tableau n'est pas refermé : les lignes s'ajoutent à la suite, les navigateurs l'acceptent.
        "html" => format!("\u{feff}<!DOCTYPE html><meta charset=\"utf-8\"><title>Journal</title><style>body{{font:13px 'Segoe UI',sans-serif}}table{{border-collapse:collapse}}td,th{{border:1px solid #ccc;padding:3px 6px;text-align:left}}</style><table><tr>{}</tr>\r\n", HEAD.map(|h| format!("<th>{h}</th>")).concat()),
        _ => format!("\u{feff}{}\r\n", HEAD.join(";")),
    }
}

fn row(kind: &str, cells: &Cells) -> String {
    match kind {
        "txt" => HEAD.iter().zip(cells).filter(|x| !x.1.is_empty()).map(|(h, c)| if *h == "Date" { c.to_string() } else { format!("{h} : {c}") }).collect::<Vec<_>>().join(" | "),
        "html" => format!("<tr>{}</tr>", cells.iter().map(|c| format!("<td>{}</td>", crate::export::esc(c))).collect::<String>()),
        _ => cells.iter().map(|c| format!("\"{}\"", c.replace('"', "\"\""))).collect::<Vec<_>>().join(";"),
    }
}

fn kind_of(p: &Path) -> String { p.extension().unwrap_or_default().to_string_lossy().to_lowercase() }

/// Ajoute une ligne ; le format suit l'extension du fichier.
pub fn append(p: &Path, cells: Cells) {
    let _lock = LOCK.lock();
    if let Some(d) = p.parent() { let _ = fs::create_dir_all(d); }
    let kind = kind_of(p);
    let new = !p.exists();
    let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(p) else { return };
    let cells = cells.map(|c| c.replace(['\r', '\n'], " "));
    if new { let _ = f.write_all(header(&kind).as_bytes()); }
    let _ = f.write_all(format!("{}\r\n", row(&kind, &cells)).as_bytes());
}

fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => { cell.push('"'); chars.next(); }
            '"' => quoted = !quoted,
            ';' if !quoted => row.push(std::mem::take(&mut cell)),
            '\r' if !quoted => {}
            '\n' if !quoted => { row.push(std::mem::take(&mut cell)); rows.push(std::mem::take(&mut row)); }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() { row.push(cell); rows.push(row); }
    rows
}

/// Les lignes d'un journal, quel que soit son format (sans la ligne de titres).
pub fn parse(text: &str, kind: &str) -> Vec<Cells> {
    let text = text.trim_start_matches('\u{feff}');
    let cells = |v: Vec<String>| -> Cells { let mut v = v.into_iter(); std::array::from_fn(|_| v.next().unwrap_or_default()) };
    match kind {
        "html" => text.lines().filter_map(|l| l.strip_prefix("<tr><td>")?.strip_suffix("</td></tr>"))
            .map(|l| cells(l.split("</td><td>").map(|c| c.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")).collect()))
            .collect(),
        "txt" => text.lines().filter(|l| !l.trim().is_empty()).map(|line| {
            let mut out: Cells = Default::default();
            let mut last = 0;
            for (n, part) in line.split(" | ").enumerate() {
                match part.split_once(" : ").and_then(|(h, v)| HEAD.iter().position(|x| *x == h).map(|i| (i, v))) {
                    Some((i, v)) => { out[i] = v.to_string(); last = i; }
                    None if n == 0 => out[0] = part.to_string(),
                    None => { out[last].push_str(" | "); out[last].push_str(part); }
                }
            }
            out
        }).collect(),
        _ => parse_csv(text).into_iter().filter(|r| r.iter().any(|c| !c.is_empty()) && r[0] != HEAD[0]).map(cells).collect(),
    }
}

/// Reprend les lignes de `old` dans `new` (dans le format de `new`), classées par date. `old` n'est pas touché.
pub fn convert(old: &Path, new: &Path) -> Result<usize, String> {
    let _lock = LOCK.lock();
    let err = |e: std::io::Error| e.to_string();
    let read = |p: &Path| -> Result<Vec<Cells>, String> { Ok(parse(&String::from_utf8_lossy(&fs::read(p).map_err(err)?), &kind_of(p))) };
    let mut rows = read(old)?;
    let count = rows.len();
    if count == 0 { return Err("aucune ligne lisible dans l'ancien journal".into()); }
    if new.is_file() { rows.extend(read(new)?); }
    rows.sort_by(|a, b| a[0].cmp(&b[0]));
    let kind = kind_of(new);
    let text = header(&kind) + &rows.iter().map(|r| format!("{}\r\n", row(&kind, r))).collect::<String>();
    if let Some(d) = new.parent() { fs::create_dir_all(d).map_err(err)?; }
    // Écrit à côté puis mis en place : le journal n'est jamais à moitié écrit.
    let tmp = new.with_extension("conversion");
    fs::write(&tmp, text).map_err(err)?;
    fs::rename(&tmp, new).map_err(err)?;
    Ok(count)
}

fn is_journal(name: &str) -> bool {
    let lower = name.to_lowercase();
    let ext_ok = ["csv", "txt", "html"].iter().any(|e| lower.ends_with(&format!(".{e}")));
    (lower.starts_with(&OPS_NAME.to_lowercase()) && ext_ok) || lower.starts_with("journal-des-activites")
}

fn size(p: &Path) -> u64 { fs::metadata(p).map_or(0, |m| m.len()) }

/// Tous les fichiers de journal non vides (actuel, anciens et temporaires), avec leur taille.
pub fn found(s: &Settings) -> Vec<(PathBuf, u64)> {
    let mut dirs: Vec<PathBuf> = vec![ops_dir(s), PathBuf::from(s.dossier.trim()), catalog::data_dir(), std::env::temp_dir()];
    // Jusqu'à la 4.15, les activités avaient leur propre fichier, dont le dossier pouvait être choisi.
    dirs.extend(custom(&s.dossier_activites));
    // Les journaux d'une ancienne version se trouvaient aussi dans les dossiers de langue.
    if let Ok(rd) = fs::read_dir(s.dossier.trim()) { dirs.extend(rd.flatten().map(|e| e.path()).filter(|p| p.is_dir())); }
    let mut out: Vec<(PathBuf, u64)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for dir in dirs {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_file() && size(&p) > 0 && is_journal(&name) && seen.insert(p.to_string_lossy().to_lowercase()) {
                out.push((p.clone(), size(&p)));
            }
        }
    }
    out.sort();
    out
}

/// Le journal actuel (le fichier dans le format choisi).
pub fn current(s: &Settings) -> Vec<(PathBuf, u64)> {
    let p = file(s);
    if p.is_file() && size(&p) > 0 { vec![(p.clone(), size(&p))] } else { Vec::new() }
}

/// Supprime les fichiers ; renvoie le nombre de fichiers qui n'ont pas pu l'être.
pub fn remove(files: &[PathBuf]) -> usize { files.iter().filter(|p| fs::remove_file(p).is_err() && p.exists()).count() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(is_journal("JW Video Downloader - journal.csv"));
        assert!(is_journal("JW Video Downloader - journal.HTML"));
        assert!(is_journal("journal-des-activites.txt"));
        assert!(!is_journal("JW Video Downloader - journal.mp4"));
        assert!(!is_journal("notes.txt"));
    }

    #[test]
    fn every_format_reads_back() {
        let a: Cells = ["2026-12-21 10:00:00", "Téléchargé", "Films", "Jésus : « Viens » ; suis-moi", "a | b.mp4", "55,6", "F", "<ok> & \"oui\"", "https://x"].map(String::from);
        let mut b: Cells = Default::default();
        b[0] = "2026-12-22 09:00:00".into(); b[1] = ACTIVITY.into(); b[7] = "Analyse : terminée".into();
        for kind in ["csv", "txt", "html"] {
            let text = header(kind) + &[&a, &b].map(|r| format!("{}\r\n", row(kind, r))).concat();
            assert_eq!(parse(&text, kind), vec![a.clone(), b.clone()], "{kind}");
        }
    }

    #[test]
    fn conversion_keeps_both_files_lines_in_date_order() {
        let dir = std::env::temp_dir().join(format!("jw-journal-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (old, new) = (dir.join("j.csv"), dir.join("j.html"));
        let line = |date: &str| -> Cells { let mut c: Cells = Default::default(); c[0] = date.into(); c[1] = ACTIVITY.into(); c };
        append(&old, line("2026-12-20 10:00:00"));
        append(&new, line("2026-12-22 10:00:00"));
        assert_eq!(convert(&old, &new), Ok(1));
        let rows = parse(&fs::read_to_string(&new).unwrap(), "html");
        assert_eq!(rows.iter().map(|r| r[0].as_str()).collect::<Vec<_>>(), ["2026-12-20 10:00:00", "2026-12-22 10:00:00"]);
        assert!(old.is_file());
        let _ = fs::remove_dir_all(&dir);
    }
}
