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
    let orig = f.url.split(['?', '#']).next().unwrap_or("").rsplit('/').next().unwrap_or("");
    let (stem, ext) = orig.rsplit_once('.').unwrap_or((orig, "mp4"));
    let mut n = safe_name(&m.title, rules);
    if rule(rules, "CodeOrigine") { n.push_str(&format!(" ({stem})")); }
    format!("{n}.{ext}")
}

/// Sous-dossier selon le rangement choisi ; `path` = [Catégorie, Sous-catégorie].
pub fn target_dir(path: &[String], s: &Settings, published: &str) -> PathBuf {
    let mode = if s.sous_dossier { s.rangement.as_str() } else { "racine" };
    let segs: Vec<String> = match mode {
        "racine" => vec![],
        "categorie" => path.first().cloned().into_iter().collect(),
        "imbrique" => path.to_vec(),
        "modele" if !path.is_empty() => {
            let cat = path.first().cloned().unwrap_or_default();
            let sub = path.get(1).cloned().unwrap_or_default();
            let year: String = published.chars().take(4).collect();
            s.modele_dossier.split(['\\', '/']).map(|x| x.replace("{Catégorie}", &cat).replace("{Sous-catégorie}", &sub)
                .replace("{Année}", &year).replace("{Langue}", &s.langue).replace("{Chemin}", &path.join(", "))).collect()
        }
        _ => vec![path.join(", ")],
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
}
