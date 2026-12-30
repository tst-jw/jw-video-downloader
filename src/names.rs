//! Noms de fichiers et de dossiers, règles de la v3.
use crate::{api::{Media, VFile}, settings::Settings};
use std::{collections::BTreeMap, path::PathBuf};

fn rule(rules: &BTreeMap<String, bool>, key: &str) -> bool {
    rules.get(key).copied().unwrap_or(key != "SupprGuillemets")
}

/// Nom acceptable par Windows, avec les règles de renommage.
pub fn safe_name(name: &str, rules: &BTreeMap<String, bool>) -> String {
    let mut n = name.to_string();
    if rule(rules, "EspacesNormaux") { n = n.replace(['\u{a0}', '\u{202f}', '\u{2007}'], " "); }
    if rule(rules, "SupprExclam") { n = n.replace('!', ""); }
    // « ? » suivi d'autre texte : virgule.
    if rule(rules, "QuestionVirgule") {
        let mut parts = n.split('?');
        let mut out = parts.next().unwrap_or("").to_string();
        for p in parts {
            let next = p.trim_start();
            if next.starts_with(|c: char| c.is_alphanumeric() || "«“\"([".contains(c)) {
                out.truncate(out.trim_end().len());
                out.push_str(", ");
                out.push_str(next);
            } else {
                out.push_str(p);
            }
        }
        n = out;
    }
    if n.contains(':') {
        let virgule = rule(rules, "DeuxPointsVirgule");
        let mut parts = n.split(':');
        let mut out = parts.next().unwrap_or("").to_string();
        for p in parts {
            let spaced = out.ends_with(char::is_whitespace);
            out.truncate(out.trim_end().len());
            out.push_str(if virgule { ", " } else if spaced { " - " } else { "-" });
            out.push_str(p.trim_start());
        }
        n = out;
    }
    if rule(rules, "SupprGuillemets") { n = n.replace(['«', '»', '“', '”', '„'], ""); }
    n = n.replace('?', "").replace(['/', '\\'], "-");
    n = n.chars().map(|c| if c.is_control() || "<>:\"|*".contains(c) { ' ' } else { c }).collect();
    while n.contains("  ") { n = n.replace("  ", " "); }
    n = n.replace(" ,", ",");
    let n = n.trim_matches([' ', '.', ',']);
    n.chars().take(150).collect::<String>().trim().to_string()
}

/// « Titre (nom d'origine).mp4 »
pub fn target_name(m: &Media, f: &VFile, rules: &BTreeMap<String, bool>) -> String {
    let orig = original(f);
    let (stem, ext) = orig.rsplit_once('.').unwrap_or((orig, "mp4"));
    if m.place.is_empty() { return file_name(&m.title, stem, ext, rules); }
    // Publication lue : le nom d'origine est toujours gardé, c'est lui qui la fait reconnaître.
    let mut rules = rules.clone();
    rules.insert("CodeOrigine".into(), true);
    file_name(&m.title, stem, ext, &rules)
}

pub fn file_name(title: &str, stem: &str, ext: &str, rules: &BTreeMap<String, bool>) -> String {
    let mut n = safe_name(title, rules);
    if rule(rules, "CodeOrigine") { n.push_str(&format!(" ({stem})")); }
    format!("{n}.{ext}")
}

/// Où enregistrer une nouvelle vidéo. Dossier de JW Library gardé : nom d'origine, sans sous-dossier.
pub fn target(m: &Media, f: &VFile, path: &[String], s: &Settings) -> PathBuf {
    if s.noms_origine { return PathBuf::from(s.dossier.trim()).join(original(f)); }
    s.lang_root().join(s.kind_dir(m.is_audio())).join(target_dir(path, s, &m.published)).join(target_name(m, f, &s.regles))
}

/// Nom du fichier sur jw.org : « jwb-142_F_04_r720P.mp4 ».
fn original(f: &VFile) -> &str { f.url.split(['?', '#']).next().unwrap_or("").rsplit('/').next().unwrap_or("") }

/// Sous-dossier selon le rangement choisi ; `path` = [Catégorie, Sous-catégorie], et pour un numéro
/// d'une revue [Revue, Année, Numéro] : le numéro a son dossier dans celui de l'année.
pub fn target_dir(path: &[String], s: &Settings, published: &str) -> PathBuf {
    let (path, issue) = match path { [a, b, c] if !published.is_empty() => (vec![a.clone(), b.clone()], Some(c)), _ => (path.to_vec(), None) };
    let path = path.as_slice();
    let mode = s.rangement.as_str();
    let segs: Vec<String> = match mode {
        "racine" => vec![],
        "categorie" => path.first().cloned().into_iter().collect(),
        "imbrique" => path.iter().chain(issue).cloned().collect(),
        "modele" if !path.is_empty() => {
            let cat = path.first().cloned().unwrap_or_default();
            let sub = path.get(1).cloned().unwrap_or_default();
            let year: String = published.chars().take(4).collect();
            s.modele_dossier.split(['\\', '/']).map(|x| x.replace("{Catégorie}", &cat).replace("{Sous-catégorie}", &sub)
                .replace("{Année}", &year).replace("{Langue}", &s.langue).replace("{Chemin}", &path.join(", "))).chain(issue.cloned()).collect()
        }
        _ => std::iter::once(path.join(", ")).chain(issue.cloned()).collect(),
    };
    segs.iter().map(|x| safe_name(x, &s.regles)).filter(|x| !x.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rename() {
        let r = BTreeMap::new();
        assert_eq!(safe_name("Courage ! Leçon 1 : Dieu", &r), "Courage Leçon 1, Dieu");
        assert_eq!(safe_name("Évolution ou conception ? La peau", &r), "Évolution ou conception, La peau");
        assert_eq!(safe_name("Qui est Dieu ?", &r), "Qui est Dieu");
    }
    #[test]
    fn issue_dirs() {
        let path = ["Revue".to_string(), "2026".to_string(), "2026-09, Septembre 2026".to_string()];
        let mut s = Settings::default();
        let dir = |s: &Settings| target_dir(&path, s, "2026-09-01").iter().map(|x| x.to_string_lossy().into_owned()).collect::<Vec<_>>();
        s.rangement = String::new();
        assert_eq!(dir(&s), ["Revue, 2026", "2026-09, Septembre 2026"]);
        s.rangement = "imbrique".into();
        assert_eq!(dir(&s), ["Revue", "2026", "2026-09, Septembre 2026"]);
        s.rangement = "racine".into();
        assert!(dir(&s).is_empty());
    }
    #[test]
    fn targets() {
        let m: Media = serde_json::from_str(r#"{"title": "Qui est Dieu ?", "files": [{"progressiveDownloadURL": "https://x/a/bhtv_F_02_r720P.mp4"}]}"#).unwrap();
        let path = ["A".to_string(), "B".to_string()];
        let mut s = Settings { dossier: "racine".into(), ..Default::default() };
        assert_eq!(target(&m, &m.files[0], &path, &s), PathBuf::from("racine").join("Français").join("Vidéo").join("A, B").join("Qui est Dieu (bhtv_F_02_r720P).mp4"));
        s.noms_origine = true;
        assert_eq!(target(&m, &m.files[0], &path, &s), PathBuf::from("racine").join("bhtv_F_02_r720P.mp4"));
    }
}
