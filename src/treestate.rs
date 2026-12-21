//! Couleurs de l'arbre : quelles vidéos sont sous chaque catégorie et sous-catégorie.
use crate::{api::{self, Media}, present, settings::Settings};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct TreeData {
    nodes: HashMap<String, Vec<String>>,
    media: HashMap<String, Media>,
    /// Sous-catégorie qui contient chaque vidéo.
    owner: HashMap<String, String>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum State { None, Partial, All }

fn walk(s: &Settings, key: &str, t: &mut TreeData) -> Vec<String> {
    let mut all = Vec::new();
    // Une catégorie illisible est laissée sans couleur plutôt que colorée à tort.
    let Ok(subs) = api::subcategories(&s.langue, key, s.audiodescription) else { return all };
    for sub in subs {
        let keys = if sub.kind == "container" {
            walk(s, &sub.key, t)
        } else {
            let Ok(list) = api::category_media(&s.langue, &sub.key) else { continue };
            list.into_iter().filter(|m| !m.key.is_empty()).map(|m| {
                let k = m.key.clone();
                t.owner.entry(k.clone()).or_insert_with(|| sub.key.clone());
                t.media.entry(k.clone()).or_insert(m);
                k
            }).collect()
        };
        all.extend(keys.iter().cloned());
        t.nodes.insert(sub.key, keys);
    }
    all
}

pub fn load(s: &Settings) -> TreeData {
    let mut t = TreeData::default();
    walk(s, "VideoOnDemand", &mut t);
    t
}

impl TreeData {
    /// Clés de toutes les vidéos sous une catégorie ou une sous-catégorie.
    /// La vidéo et la sous-catégorie qui la contient.
    pub fn video(&self, key: &str) -> Option<(&Media, &str)> {
        Some((self.media.get(key)?, self.owner.get(key)?.as_str()))
    }
    pub fn keys(&self, node: &str) -> Option<&Vec<String>> { self.nodes.get(node) }

    /// Couleur de chaque catégorie, avec (vidéos présentes, vidéos en tout).
    pub fn states(&self, s: &Settings, index: &present::Index) -> HashMap<String, (State, usize, usize)> {
        let here: HashSet<&str> = self.media.iter()
            .filter(|(_, m)| m.pick(&s.qualite, s.sous_titres).map_or(false, |f| present::find(index, &f.url, f.filesize).is_some()))
            .map(|(k, _)| k.as_str()).collect();
        self.nodes.iter().filter(|(_, keys)| !keys.is_empty()).map(|(node, keys)| {
            let n = keys.iter().filter(|k| here.contains(k.as_str())).count();
            let state = if n == 0 { State::None } else if n == keys.len() { State::All } else { State::Partial };
            (node.clone(), (state, n, keys.len()))
        }).collect()
    }
}
