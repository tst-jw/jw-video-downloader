//! Questions posées après un choix : dossier de JW Library, nouvelle analyse, sous-titres des vidéos déjà présentes.
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::panel::{self, card, hint, Look};
use crate::{catalog::Catalog, download, extras, names, plan, settings::Settings, theme, App, Msg};
use eframe::egui;
use std::path::Path;

/// Nombre de vidéos de jw.org de la langue choisie qui ne sont pas dans le dossier « Vidéo ».
fn old_place(s: &Settings) -> usize {
    let root = s.lang_root();
    let (new, off) = (root.join(s.kind_dir(false)), root.join(crate::analyse::OFF_CATALOG));
    crate::analyse::videos(&root).0.iter()
        .filter(|(p, _)| !p.starts_with(&new) && !p.starts_with(&off))
        .filter(|(p, _)| p.file_stem().is_some_and(|x| !crate::analyse::codes(&x.to_string_lossy()).is_empty()))
        .count()
}

/// Ce dossier semble être celui des vidéos de JW Library, ou le contient.
pub(crate) fn is_library(dir: &str) -> bool {
    let named = |x: &str| ["jwlibrary", "jwlibrarysignlanguage"].contains(&x.replace(' ', "").to_lowercase().as_str());
    let dir = dir.trim();
    if dir.is_empty() { return false; }
    dir.split(['\\', '/']).any(named) || ["JW Library", "JWLibrary", "JW Library Sign Language"].iter().any(|x| Path::new(dir).join(x).is_dir())
}

pub(crate) enum Answer { Other, Keep, Back }

/// La question « Dossier de JW Library ».
pub(crate) fn library_question(ctx: &egui::Context, dir: &str) -> Option<Answer> {
    let (mut open, mut other, mut keep) = (true, false, false);
    let (mut other_button, mut keep_button) = (false, false);
    let look = Look { id: "library", icon: Icon::Info, title: t("Dossier de JW Library"), head: t("Que voulez-vous faire ?"), size: [700.0, 400.0], scroll: true };
    panel::window(ctx, look, &mut open, |ui| {
        panel::note(ui, t("Ce dossier semble être celui où JW Library garde ses vidéos, ou le contenir."));
        panel::strong(ui, extras::fold(dir));
    }, |ui| {
        other = panel::option(ui, Icon::Folder, t("Choisir un autre dossier"), t("Conseillé. Vos vidéos et celles de JW Library restent séparées."), true);
        keep = panel::option(ui, Icon::Info, t("Garder ce dossier"), t("Le renommage et le classement par dossiers sont désactivés : les fichiers gardent leur nom jw.org, et l'analyse ne propose plus de les renommer ni de les déplacer."), false);
        hint(ui, t("Dans JW Library, il faudra encore cliquer sur le petit nuage de chaque vidéo, une par une, pour qu'elle soit prise en charge."));
    }, |ui| {
        keep_button = extras::big(ui, true, Icon::Check, t("Garder ce dossier"));
        other_button = theme::primary(ui, true, Icon::Folder, t("Choisir un autre dossier")).clicked();
    });
    if other || other_button { Some(Answer::Other) } else if keep || keep_button { Some(Answer::Keep) } else if !open { Some(Answer::Back) } else { None }
}

/// Après « Enregistrer » : le rangement ou les noms ont changé.
pub(crate) struct Reorder {
    pub layout: bool,
    pub names: bool,
    /// Vidéos déjà présentes.
    pub count: usize,
    /// (avant, après), un exemple par changement.
    pub examples: Vec<(String, String)>,
    /// Les sous-titres viennent aussi d'être activés : l'analyse les propose ; sinon, la question suit.
    pub subs: bool,
}

/// Titres d'exemple : le premier que la nouvelle règle change est montré.
const TITLES: [&str; 4] = ["Pourquoi étudier la Bible ?", "Courage ! Leçon 1 : Dieu nous aide", "Évolution ou conception ? La peau du requin", "« Que ton Royaume vienne »"];

impl Reorder {
    pub(crate) fn new(old: &Settings, new: &Settings, count: usize) -> Option<Self> {
        let freed = old.noms_origine && !new.noms_origine;
        let layout = freed || old.rangement != new.rangement || (new.rangement == "modele" && old.modele_dossier != new.modele_dossier);
        let names = freed || old.regles != new.regles;
        if new.noms_origine || count == 0 || !(layout || names) { return None; }
        let mut examples = Vec::new();
        let path = ["JW Télédiffusion".to_string(), "Émissions mensuelles".to_string()];
        if layout {
            let dir = |s: &Settings| if s.noms_origine { String::new() } else { names::target_dir(&path, s, "2026-05-01").to_string_lossy().into_owned() };
            let show = |d: String| if d.is_empty() { t("dossier racine, sans sous-dossier").to_string() } else { d };
            examples.push((show(dir(old)), show(dir(new))));
        }
        if names {
            let name = |s: &Settings, title: &str| if s.noms_origine { "mwbv_F_202605_01_r720P.mp4".to_string() } else { names::file_name(title, "mwbv_F_202605_01_r720P", "mp4", &s.regles) };
            // Une règle peut ne changer aucun de ces titres (espaces insécables) : pas d'exemple alors.
            if let Some(x) = TITLES.iter().map(|x| (name(old, x), name(new, x))).find(|x| x.0 != x.1) { examples.push(x); }
        }
        Some(Reorder { layout, names, count, examples, subs: false })
    }
}

/// Sous-titres qui manquent aux vidéos déjà présentes.
#[derive(Default)]
pub(crate) struct Subs { pub present: usize, pub have: usize, pub none: usize, pub jobs: Vec<download::Job> }

impl App {
    /// Une seule fois : des vidéos rangées avant la 4.21.0, hors du dossier « Vidéo ». Rend vrai si la question s'affiche.
    pub(crate) fn propose_move(&mut self) -> bool {
        if self.s.dossiers_vus { return false; }
        self.s.dossiers_vus = true;
        let _ = self.s.save();
        if self.s.noms_origine { return false; }
        let count = old_place(&self.s);
        if count > 0 { self.ui.move_videos = Some(count); }
        count > 0
    }

    fn move_window(&mut self, ctx: &egui::Context) {
        let Some(count) = self.ui.move_videos else { return };
        let (mut open, mut go, mut later) = (true, false, false);
        let look = Look { id: "move_videos", icon: Icon::Folder, title: t("Dossiers « Vidéo » et « Audio »"),
            head: &tf("{0} vidéo(s) à déplacer", &[&count]), size: [720.0, 390.0], scroll: true };
        let lang = self.s.lang_dir(&self.s.langue);
        let (root, folder) = (self.s.lang_root(), self.s.kind_dir(false));
        let idle = self.busy.is_none();
        panel::window(ctx, look, &mut open, |ui| {
            panel::note(ui, t("Vos vidéos sont désormais rangées dans"));
            panel::strong(ui, extras::fold(&root.join(folder).display().to_string()));
        }, |ui| {
            card(ui, "", |ui| {
                ui.add(egui::Label::new(t("L'analyse du dossier racine vous propose de les y déplacer, avec leurs sous-titres. Rien n'est retéléchargé.")).wrap());
                ui.add(egui::Label::new(theme::bold(ui, t("Rien ne change avant votre accord."))).wrap());
                hint(ui, t("Avec « Plus tard », elles restent à leur place, toujours reconnues ; chaque analyse pourra le proposer."));
                hint(ui, tf("Elle porte sur la langue choisie : {0}. Pour une autre langue, changez de langue puis relancez l'analyse.", &[&lang]));
            });
        }, |ui| {
            later = extras::big(ui, true, Icon::Undo, t("Plus tard"));
            go = theme::primary(ui, idle, Icon::Search, t("Analyser maintenant")).clicked();
        });
        if !(go || later || !open) { return; }
        self.ui.move_videos = None;
        if go {
            self.start_analysis();
            self.ui.show_report = true;
        } else {
            self.startup();
        }
    }

    pub(crate) fn after_windows(&mut self, ctx: &egui::Context) {
        self.move_window(ctx);
        self.reorder_window(ctx);
        self.subs_window(ctx);
    }

    fn reorder_window(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.ui.reorder else { return };
        let (mut open, mut go, mut later) = (true, false, false);
        let look = Look { id: "reorder", icon: if r.layout { Icon::Refresh } else { Icon::Pencil }, title: t("Analyser vos fichiers ?"),
            head: &tf("{0} fichier(s) déjà présent(s)", &[&r.count]), size: [700.0, if r.examples.len() > 1 { 410.0 } else { 350.0 }], scroll: true };
        let lang = self.s.lang_dir(&self.s.langue);
        let idle = self.busy.is_none();
        panel::window(ctx, look, &mut open, |ui| {
            panel::note(ui, t("Vous avez changé"));
            panel::strong(ui, match (r.layout, r.names) { (true, true) => t("le rangement des dossiers et les noms des fichiers"), (true, false) => t("le rangement des dossiers"), _ => t("les noms des fichiers") });
        }, |ui| {
            if !r.examples.is_empty() {
                card(ui, t("Ce qui change"), |ui| for (before, after) in &r.examples {
                    hint(ui, tf("Avant : {0}", &[before]));
                    ui.add(egui::Label::new(format!("→ {after}")).wrap());
                });
            }
            card(ui, "", |ui| {
                ui.add(egui::Label::new(t("L'analyse cherche les fichiers à renommer ou à déplacer, puis vous montre la liste.")).wrap());
                ui.add(egui::Label::new(theme::bold(ui, t("Rien ne change avant votre accord."))).wrap());
                hint(ui, tf("Elle porte sur la langue choisie : {0}. Pour une autre langue, changez de langue puis relancez l'analyse.", &[&lang]));
            });
        }, |ui| {
            later = extras::big(ui, true, Icon::Undo, t("Plus tard"));
            go = theme::primary(ui, idle, Icon::Search, t("Analyser maintenant")).clicked();
        });
        if !(go || later || !open) { return; }
        let subs = r.subs;
        self.ui.reorder = None;
        if go {
            self.start_analysis();
            self.ui.show_report = true;
        } else {
            self.status = t("Règles de nommage ou rangement modifiés. Cliquez sur « Analyser le dossier racine » pour renommer ou déplacer les fichiers déjà présents.").into();
            if subs { self.start_subs(); }
        }
    }

    /// Compte les sous-titres qui manquent, puis pose la question.
    pub(crate) fn start_subs(&mut self) {
        if self.busy.is_some() { return; }
        self.ui.doing("Sous-titres", t("Sous-titres des vidéos présentes"));
        self.ui.logging = true;
        self.ui.log_progress = false;
        self.note(t("Recherche des sous-titres qui manquent aux vidéos déjà présentes."));
        self.task(|s, cancel, send| match Catalog::load(&s, true, &cancel, &|t| send(Msg::Status(t))) {
            Ok(c) => send(Msg::Subs(plan::missing_subs(&s, &c))),
            Err(e) => send(Msg::Failed(tf("Recherche des sous-titres impossible : {0}", &[&e]))),
        });
    }

    pub(crate) fn found_subs(&mut self, r: Subs) {
        let m = tf("Sous-titres : {0} à télécharger, {1} déjà présent(s), {2} vidéo(s) sans sous-titres sur jw.org.", &[&r.jobs.len(), &r.have, &r.none]);
        self.end_activity(&m, true);
        self.status = m;
        if !r.jobs.is_empty() { self.ui.subs = Some(r); }
    }

    fn subs_window(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.ui.subs else { return };
        let (mut open, mut go, mut later) = (true, false, false);
        let look = Look { id: "subs", icon: Icon::Cc, title: t("Sous-titres"), head: t("Compléter vos vidéos déjà présentes ?"), size: [720.0, 410.0], scroll: true };
        let lang = self.s.lang_dir(&self.s.langue);
        let idle = self.busy.is_none();
        panel::window(ctx, look, &mut open, |ui| {
            panel::note(ui, t("Vous avez activé"));
            panel::strong(ui, t("les sous-titres dans un fichier séparé"));
        }, |ui| {
            panel::tiles(ui, &[(r.present.to_string(), t("vidéos dans votre dossier racine")), (r.jobs.len().to_string(), t("sous-titres à télécharger")), (r.have.to_string(), t("déjà présents"))]);
            card(ui, "", |ui| {
                ui.add(egui::Label::new(t("Voulez-vous télécharger en une seule fois les sous-titres qui manquent ? Chaque fichier sera placé à côté de sa vidéo, avec le même nom.").replace(" ?", "\u{a0}?")).wrap());
                ui.add(egui::Label::new(theme::bold(ui, t("Les vidéos ne sont pas retéléchargées."))).wrap());
                let mut text = tf("Langue concernée : {0}.", &[&lang]);
                if r.none > 0 { text = tf("{0} vidéo(s) sans sous-titres sur jw.org.", &[&r.none]) + " " + &text; }
                hint(ui, text);
            });
            hint(ui, t("Avec « Plus tard », l'analyse du dossier racine pourra encore les proposer."));
        }, |ui| {
            later = extras::big(ui, true, Icon::Undo, t("Plus tard"));
            go = theme::primary(ui, idle, Icon::Download, tf("Télécharger les sous-titres ({0})", &[&r.jobs.len()])).clicked();
        });
        if !(go || later || !open) { return; }
        let r = self.ui.subs.take().unwrap_or_default();
        if !go { return; }
        self.run_jobs(r.jobs);
        self.ui.doing("Sous-titres", t("Sous-titres des vidéos présentes"));
        self.ui.activity = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn move_once() {
        let dir = std::env::temp_dir().join(format!("jw-move-{}", std::process::id()));
        let s = Settings { dossier: dir.to_string_lossy().into_owned(), ..Default::default() };
        for d in ["Français/Enfants", "Français/Vidéo/Enfants", "Français/_Remplacées", "Français/_Hors catalogue"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
            std::fs::write(dir.join(d).join("A (bhtv_F_01_r720P).mp4"), "x").unwrap();
        }
        std::fs::write(dir.join("Français/mes vacances.mp4"), "x").unwrap();
        assert_eq!(old_place(&s), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn library() {
        for d in ["C:\\Users\\x\\Videos\\JW Library", "D:/videos/jwlibrary/", "C:\\JW Library\\Français"] { assert!(is_library(d), "{d}"); }
        for d in ["", "C:\\Users\\x\\Downloads\\Vidéos jw.org", "D:\\JW Library copie"] { assert!(!is_library(d), "{d}"); }
        let dir = std::env::temp_dir().join(format!("jw-lib-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("JW Library")).unwrap();
        assert!(is_library(&dir.to_string_lossy()));
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn reorder() {
        let old = Settings::default();
        assert!(Reorder::new(&old, &old, 10).is_none());
        let mut new = old.clone();
        new.rangement = "imbrique".into();
        assert!(Reorder::new(&old, &new, 0).is_none());
        let r = Reorder::new(&old, &new, 10).unwrap();
        assert!(r.layout && !r.names && r.examples[0].0 == "JW Télédiffusion, Émissions mensuelles");
        new = old.clone();
        new.regles.insert("SupprExclam".into(), false);
        let r = Reorder::new(&old, &new, 10).unwrap();
        assert!(r.names && r.examples.len() == 1 && r.examples[0].1.contains('!'));
        // Dossier de JW Library gardé : jamais de renommage ni de déplacement.
        new.noms_origine = true;
        assert!(Reorder::new(&old, &new, 10).is_none());
    }
}
