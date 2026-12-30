//! Couleurs de l'arbre : quelles vidéos sont sous chaque catégorie et sous-catégorie.
use crate::{api::{self, Media}, present, publications, settings::Settings};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct TreeData {
    nodes: HashMap<String, Vec<String>>,
    media: HashMap<String, Media>,
    /// Sous-catégorie qui contient chaque vidéo.
    owner: HashMap<String, String>,
    /// « Bible » et « Livres » dépliés : leurs branches finales.
    pub groups: HashMap<String, Vec<String>>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum State { None, Partial, All }

fn walk(s: &Settings, key: &str, t: &mut TreeData) -> Vec<String> {
    let mut all = Vec::new();
    // Une catégorie illisible est laissée sans couleur plutôt que colorée à tort.
    let Ok(subs) = api::subcategories(&s.langue, key, s.audiodescription) else { return all };
    for sub in subs {
        // Les publications lues ne sont pas lues d'avance.
        if publications::is_publication(&sub.key) { continue; }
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
    for root in [api::VIDEO_ROOT, api::AUDIO_ROOT] {
        let keys = walk(s, root, &mut t);
        t.nodes.insert(root.into(), keys);
    }
    t
}

impl TreeData {
    /// Une branche lue à la demande.
    pub fn add(&mut self, node: &str, list: &[Media]) {
        for m in list {
            self.owner.insert(m.key.clone(), node.into());
            self.media.insert(m.key.clone(), m.clone());
        }
        self.nodes.insert(node.into(), list.iter().map(|m| m.key.clone()).collect());
    }
    /// Clés de toutes les vidéos sous une catégorie ou une sous-catégorie.
    /// La vidéo et la sous-catégorie qui la contient.
    pub fn video(&self, key: &str) -> Option<(&Media, &str)> {
        Some((self.media.get(key)?, self.owner.get(key)?.as_str()))
    }
    pub fn keys(&self, node: &str) -> Option<&Vec<String>> { self.nodes.get(node) }

    /// Pour chaque vidéo : (taille à la qualité choisie, déjà présente).
    pub fn sizes(&self, s: &Settings, index: &present::Index) -> HashMap<String, (u64, bool)> {
        self.media.iter().filter_map(|(k, m)| {
            let f = m.pick(&s.qualite, s.sous_titres)?;
            let (file, sound) = present::locate(index, m, f);
            Some((k.clone(), (f.filesize, file.is_some() || sound.is_some())))
        }).collect()
    }

    /// Couleur de chaque catégorie, avec (vidéos présentes, vidéos en tout).
    pub fn states(&self, sizes: &HashMap<String, (u64, bool)>) -> HashMap<String, (State, usize, usize)> {
        let here: HashSet<&str> = sizes.iter().filter(|x| x.1.1).map(|x| x.0.as_str()).collect();
        // Un groupe n'a sa couleur qu'une fois toutes ses branches lues.
        let groups: Vec<(&String, Vec<String>)> = self.groups.iter().filter_map(|(node, subs)| {
            let lists = subs.iter().map(|k| self.nodes.get(k)).collect::<Option<Vec<_>>>()?;
            Some((node, lists.into_iter().flatten().cloned().collect()))
        }).collect();
        self.nodes.iter().chain(groups.iter().map(|(node, keys)| (*node, keys))).filter(|(_, keys)| !keys.is_empty()).map(|(node, keys)| {
            let n = keys.iter().filter(|k| here.contains(k.as_str())).count();
            let state = if n == 0 { State::None } else if n == keys.len() { State::All } else { State::Partial };
            (node.clone(), (state, n, keys.len()))
        }).collect()
    }
}
