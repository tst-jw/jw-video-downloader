//! Catalogue complet de jw.org et mémoire locale des vidéos vues (fichiers compatibles v3).
use crate::i18n::{t, tf};
use crate::{api::{self, Media}, plan, settings::Settings};
use std::{collections::{HashMap, HashSet}, fs, path::PathBuf, sync::atomic::{AtomicBool, Ordering}};

pub struct Catalog {
    pub media: HashMap<String, Media>,
    /// Sous-catégories dans l'ordre de jw.org : (chemin, clés des vidéos).
    pub groups: Vec<(Vec<String>, Vec<String>)>,
    /// Vidéo → chemin de sa catégorie principale.
    pub homes: HashMap<String, Vec<String>>,
}

impl Catalog {
    /// Toute erreur arrête la lecture : un catalogue incomplet ferait passer des vidéos pour retirées.
    pub fn load(s: &Settings, audiodescription: bool, cancel: &AtomicBool, status: &dyn Fn(String)) -> Result<Self, String> {
        let mut leaves = Vec::new();
        status(t("Lecture des catégories de jw.org…").into());
        plan::leaves(&s.langue, api::VIDEO_ROOT, &[], audiodescription, false, cancel, &mut leaves)?;
        plan::leaves(&s.langue, api::AUDIO_ROOT, &[], audiodescription, false, cancel, &mut leaves)?;
        let mut c = Catalog { media: HashMap::new(), groups: Vec::new(), homes: HashMap::new() };
        for (i, (key, path)) in leaves.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) { return Err(t("interrompu").into()); }
            status(tf("Catalogue jw.org : catégorie {0}/{1}…", &[&(i + 1), &leaves.len()]));
            let mut keys = Vec::new();
            for m in api::category_media(&s.langue, key)? {
                if m.key.is_empty() { continue; }
                keys.push(m.key.clone());
                if m.primary == *key { c.homes.insert(m.key.clone(), path.clone()); }
                c.media.entry(m.key.clone()).or_insert(m);
            }
            c.groups.push((path.clone(), keys));
        }
        c.remember(&s.langue);
        Ok(c)
    }

    /// Le dossier d'une vidéo : sa catégorie principale sur jw.org, sinon la première où elle se trouve.
    pub fn home(&self, key: &str) -> Option<&Vec<String>> {
        self.homes.get(key).or_else(|| self.groups.iter().find(|g| g.1.iter().any(|k| k == key)).map(|g| &g.0))
    }

    /// Les vidéos voulues, dans l'ordre de jw.org, chacune une fois avec son chemin.
    pub fn ordered(&self, wanted: impl Fn(&Media) -> bool) -> Vec<(Media, Vec<String>)> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for (path, keys) in &self.groups {
            for k in keys {
                let Some(m) = self.media.get(k) else { continue };
                if wanted(m) && seen.insert(k) { out.push((m.clone(), self.homes.get(k).unwrap_or(path).clone())); }
            }
        }
        out
    }

    fn remember(&self, lang: &str) {
        let mut mem = memory(lang);
        for (m, path) in self.ordered(|_| true) {
            for f in &m.files {
                mem.insert(orig_code(&f.url), Seen { title: m.title.clone(), path: path.join(", "), key: m.key.clone(), date: m.published.clone() });
            }
        }
        let text: String = mem.iter().map(|(code, s)| format!("{code}\t{}\t{}\t{}\t{}\r\n", clean(&s.title), clean(&s.path), s.key, s.date)).collect();
        let _ = fs::create_dir_all(data_dir());
        let _ = fs::write(memory_file(lang), text);
    }
}

pub struct Seen { pub title: String, pub path: String, pub key: String, pub date: String }

pub fn data_dir() -> PathBuf { dirs::config_dir().unwrap_or_default().join("JW-Video-Downloader") }

fn memory_file(lang: &str) -> PathBuf { data_dir().join(format!("memoire-videos-{lang}.tsv")) }

fn clean(t: &str) -> String { t.replace(['\t', '\r', '\n'], " ") }

/// Nom d'origine (minuscules, sans extension) d'un lien de téléchargement.
pub fn orig_code(url: &str) -> String {
    let name = url.rsplit('/').next().unwrap_or("");
    name.rsplit_once('.').map_or(name, |x| x.0).to_lowercase()
}

pub fn memory(lang: &str) -> HashMap<String, Seen> {
    fs::read_to_string(memory_file(lang)).unwrap_or_default().trim_start_matches('\u{feff}').lines().filter_map(|l| {
        let c: Vec<&str> = l.split('\t').collect();
        (c.len() >= 5).then(|| (c[0].to_string(), Seen { title: c[1].into(), path: c[2].into(), key: c[3].into(), date: c[4].into() }))
    }).collect()
}

/// Vidéos apparues depuis la dernière visite (liste « videos-connues » de la v3).
pub fn new_keys(lang: &str, c: &Catalog) -> HashSet<String> {
    let file = data_dir().join(format!("videos-connues-{lang}.txt"));
    let old = fs::read_to_string(&file).ok();
    let mut known: HashSet<String> = old.iter().flat_map(|t| t.trim_start_matches('\u{feff}').lines().map(String::from)).collect();
    let new: HashSet<String> = if old.is_some() { c.media.keys().filter(|k| !known.contains(*k)).cloned().collect() } else { HashSet::new() };
    known.extend(c.media.keys().cloned());
    let _ = fs::create_dir_all(data_dir());
    let _ = fs::write(file, known.into_iter().collect::<Vec<_>>().join("\r\n"));
    new
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn primary_category_wins() {
        let list = |keys: &[&str]| keys.iter().map(|k| k.to_string()).collect::<Vec<_>>();
        let mut c = Catalog { media: HashMap::new(), homes: HashMap::new(),
            groups: vec![(list(&["Adolescents", "Objectifs"]), list(&["a", "b"])), (list(&["Rubriques", "Une journée avec"]), list(&["a"]))] };
        c.homes.insert("a".into(), list(&["Rubriques", "Une journée avec"]));
        assert_eq!(c.home("a").unwrap()[0], "Rubriques");
        assert_eq!(c.home("b").unwrap()[0], "Adolescents");
        assert!(c.home("x").is_none());
    }
}
