//! Parcours des catégories et préparation de la liste des téléchargements.
use crate::{api::{self, Media}, download::Job, names, present, settings::Settings};
use std::{collections::HashSet, path::{Path, PathBuf}, sync::atomic::{AtomicBool, Ordering}};

/// Une branche cochée (ou partiellement cochée) de l'arbre.
pub struct Pick { pub key: String, pub path: Vec<String>, pub container: bool }

/// Chemin v3 : « Catégorie, Sous-catégorie » (les deux derniers niveaux).
pub fn two(path: &[String]) -> Vec<String> { path[path.len().saturating_sub(2)..].to_vec() }

/// Toutes les sous-catégories finales sous `key` : (clé, chemin).
pub fn leaves(lang: &str, key: &str, path: &[String], ad: bool, cancel: &AtomicBool, out: &mut Vec<(String, Vec<String>)>) -> Result<(), String> {
    for s in api::subcategories(lang, key, ad)? {
        if cancel.load(Ordering::Relaxed) { return Err("interrompu".into()); }
        let mut p = path.to_vec();
        p.push(s.name.clone());
        if s.kind == "container" { leaves(lang, &s.key, &p, ad, cancel, out)?; } else { out.push((s.key, two(&p))); }
    }
    Ok(())
}

/// Vidéos des catégories cochées, plus celles cochées une à une.
pub fn collect(s: &Settings, picks: Vec<Pick>, chosen: Vec<(Media, Vec<String>)>, excluded: &HashSet<String>,
               cancel: &AtomicBool, status: &dyn Fn(String)) -> Result<Vec<(Media, Vec<String>)>, String> {
    let mut cats = Vec::new();
    for p in picks {
        if p.container { leaves(&s.langue, &p.key, &p.path, s.audiodescription, cancel, &mut cats)?; }
        else { cats.push((p.key, two(&p.path))); }
    }
    let mut out = chosen;
    for (i, (key, path)) in cats.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) { return Err("interrompu".into()); }
        status(format!("Préparation : catégorie {}/{}…", i + 1, cats.len()));
        out.extend(api::category_media(&s.langue, key)?.into_iter()
            .filter(|m| !excluded.contains(&m.key)).map(|m| (m, path.clone())));
    }
    Ok(out)
}

pub fn jobs(s: &Settings, videos: Vec<(Media, Vec<String>)>) -> Vec<Job> {
    let root = PathBuf::from(s.dossier.trim());
    let index = present::scan(&s.dossier);
    let mode = if s.sous_dossier { s.rangement.as_str() } else { "racine" };
    let mut seen = HashSet::new();
    let mut jobs = Vec::new();
    for (m, path) in videos {
        let Some(f) = m.pick(&s.qualite, s.sous_titres) else { continue };
        if !seen.insert(f.url.clone()) { continue; }
        let sub_url = f.subtitles.as_ref().map(|x| x.url.clone()).filter(|u| s.sous_titres_fichier && !u.is_empty());
        let found = present::find(&index, &f.url, f.filesize);
        let subs_only = found.is_some();
        let target = found.map(Path::to_path_buf).unwrap_or_else(||
            root.join(names::target_dir(&path, mode, &s.regles)).join(names::target_name(&m, f, &s.regles)));
        if subs_only && (sub_url.is_none() || target.with_extension(&s.format_sous_titres).exists()) { continue; }
        jobs.push(Job { title: m.title.clone(), category: path.join(", "), url: f.url.clone(), size: f.filesize, target, sub_url, subs_only });
    }
    jobs
}
