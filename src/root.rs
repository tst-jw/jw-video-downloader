//! Choix du dossier racine : au tout premier lancement, ou quand le dossier enregistré est introuvable.
//! Tant que la question est affichée, le reste de l'application attend.
use crate::i18n::{t, tf};
use crate::icons::{Icon, Kind};
use crate::panel::{self, card, hint, Look};
use crate::{after::{self, Answer}, extras, settings::Settings, theme, App};
use eframe::egui;
use std::path::Path;

pub(crate) struct Ask {
    /// Dossier proposé, puis choisi.
    dir: String,
    /// Le dossier enregistré (question « introuvable ») ; None au premier lancement.
    missing: Option<String>,
    message: String,
    /// Étape du premier lancement : 0 dossier, 1 rangement, 2 téléchargement.
    step: usize,
    /// Question « Dossier de JW Library » affichée à la place.
    library: bool,
}

impl Ask {
    /// La question à poser au démarrage, s'il y en a une.
    pub(crate) fn at_start(s: &Settings) -> Option<Self> {
        if s.pending {
            let message = if s.unreadable {
                Settings::keep_unreadable();
                t("Vos réglages n'ont pas pu être lus (une copie est gardée sous « reglages.illisible.json »). Choisissez de nouveau le dossier racine.").to_string()
            } else if Path::new(&s.dossier).is_dir() {
                t("Un dossier « Vidéos jw.org » existe déjà : il est proposé ci-dessous.").to_string()
            } else { String::new() };
            return Some(Ask { dir: s.dossier.clone(), missing: None, message, step: 0, library: false });
        }
        let saved = s.dossier.trim();
        (!Path::new(saved).is_dir()).then(|| Ask { dir: saved.to_string(), missing: Some(saved.to_string()), message: String::new(), step: 0, library: false })
    }
}

/// Un rangement et son explication, dans l'ordre de la question.
const CHOICES: [(&str, &str); 5] = [("virgule", "Conseillé. Un seul niveau de dossiers, noms complets."), ("imbrique", "Deux niveaux, comme sur jw.org."),
    ("categorie", "Peu de dossiers, mais plus remplis."), ("racine", "Aucun dossier de catégorie."), ("modele", "Vous composez les dossiers : catégorie, année, langue…")];

const QUALITIES: [(&str, &str); 5] = [("1080p", "La plus nette, fichiers plus lourds. N'existe pas pour toutes les vidéos."), ("720p", "Conseillée : nette sur un écran d'ordinateur, taille raisonnable."),
    ("480p", "Image correcte, fichiers plus légers."), ("360p", "Pour une petite place ou une connexion lente."), ("240p", "La plus légère, image peu détaillée.")];

/// Bouton rond et son texte, avec l'explication dessous (`below`) ou à droite.
fn choice(ui: &mut egui::Ui, value: &mut String, key: &str, name: &str, help: &str, below: bool) {
    let on = value == key;
    let text = if on { theme::bold(ui, name) } else { egui::RichText::new(name) };
    if below {
        ui.spacing_mut().item_spacing.y = 0.0;
        if ui.radio(on, text).clicked() { *value = key.into(); }
        ui.horizontal(|ui| { ui.add_space(22.0); hint(ui, help); });
        ui.add_space(4.0);
    } else {
        ui.horizontal(|ui| {
            panel::cell(ui, 72.0, |ui| if ui.radio(on, text).clicked() { *value = key.into(); });
            hint(ui, help);
        });
    }
}

/// Étape 1 : le dossier racine, et l'avertissement pour JW Library. Rend vrai si « Parcourir… » est cliqué.
fn step_folder(ui: &mut egui::Ui, dir: &mut String) -> bool {
    let mut browse = false;
    card(ui, t("Dossier racine"), |ui| {
        ui.add(egui::Label::new(t("Tous vos fichiers seront dans ce dossier, avec un sous-dossier par langue. L'application s'en souviendra pour les prochaines versions.")).wrap());
        theme::right_row(ui, |ui| {
            browse = theme::small_button(ui, true, Icon::Folder, t("Parcourir…")).clicked();
            ui.add(egui::TextEdit::singleline(dir).desired_width(f32::INFINITY)).on_hover_text(t("Dossier racine où enregistrer tous les fichiers"));
        });
        if let Some((free, _)) = extras::free_space(Path::new(dir.trim())) { hint(ui, tf("Espace libre sur ce disque : {0}", &[&extras::size_text(free)])); }
    });
    theme::warn_box(ui, Icon::Info, t("Vous utilisez JW Library ?"), |ui| {
        ui.add(egui::Label::new(theme::bold(ui, t("Ne choisissez pas son dossier de vidéos."))).wrap());
        ui.add(egui::Label::new(t("JW Library gère elle-même ses fichiers : les renommer ou les déplacer l'empêcherait de les retrouver.")).wrap());
        ui.add(egui::Label::new(t("Si vous le choisissez quand même, n'utilisez ni le renommage ni le classement par dossiers.")).wrap());
    });
    browse
}

/// Étape 2 : le rangement, avec un exemple.
fn step_layout(ui: &mut egui::Ui, s: &mut Settings, dir: &str) {
    if s.noms_origine {
        card(ui, t("Dossier de JW Library"), |ui| ui.add(egui::Label::new(t("Vous avez gardé le dossier de JW Library : les vidéos y seront enregistrées avec leur nom jw.org, sans sous-dossier. Il n'y a rien à choisir ici.")).wrap()));
        return;
    }
    card(ui, t("Votre rangement"), |ui| {
        for (key, help) in CHOICES {
            let name = extras::LAYOUTS.iter().find(|l| l.0 == key).map_or("", |l| t(l.1));
            choice(ui, &mut s.rangement, key, name, t(help), true);
        }
        if s.rangement == "modele" {
            ui.add(egui::TextEdit::singleline(&mut s.modele_dossier).desired_width(f32::INFINITY));
            hint(ui, t("Balises : {Catégorie} {Sous-catégorie} {Année} {Langue}. « \\ » crée un sous-dossier dans le dossier."));
        }
        s.sous_dossier = s.rangement != "racine";
    });
    card(ui, t("Ce que cela donne"), |ui| {
        let top = dir.trim().rsplit(['\\', '/']).find(|x| !x.is_empty()).unwrap_or_default().to_string();
        let path = ["JW Télédiffusion".to_string(), "Émissions mensuelles".to_string()];
        let mut names = vec![top, s.lang_dir(&s.langue), s.kind_dir(false).to_string()];
        names.extend(crate::names::target_dir(&path, s, "2026-05-01").iter().map(|x| x.to_string_lossy().into_owned()));
        names.push(crate::names::file_name("Émission de mai 2026", "jwb-142_F_05_r720P", "mp4", &s.regles));
        ui.spacing_mut().item_spacing.y = 4.0;
        for (level, name) in names.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.add_space(level as f32 * 22.0);
                let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                crate::icons::disc(ui.painter(), r.center(), 9.0, if level + 1 == names.len() { Icon::Play } else { Icon::Folder }, Kind::Normal, true);
                ui.label(name);
            });
        }
    });
}

/// Étape 3 : la qualité, les sous-titres et l'audiodescription.
fn step_download(ui: &mut egui::Ui, s: &mut Settings) {
    card(ui, t("Qualité des vidéos"), |ui| for (name, help) in QUALITIES { choice(ui, &mut s.qualite, name, name, t(help), false); });
    card(ui, "", |ui| {
        panel::toggle(ui, &mut s.sous_titres_fichier, t("Sous-titres dans un fichier séparé"), t("Un fichier .srt à côté de la vidéo, avec le même nom."));
        panel::toggle(ui, &mut s.audiodescription, t("Afficher la catégorie « Audiodescription »"), t("Les vidéos avec une description parlée des images."));
    });
    card(ui, "", |ui| {
        ui.add(egui::Label::new(theme::bold(ui, t("Rien n'est téléchargé maintenant."))).wrap());
        ui.add(egui::Label::new(t("Vous cocherez ensuite ce que vous voulez.")).wrap());
    });
}

impl App {
    pub(crate) fn root_window(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.ui.root.as_mut() else { return };
        if ask.library {
            let Some(answer) = after::library_question(ctx, ask.dir.trim()) else { return };
            ask.library = false;
            match answer {
                Answer::Back => {}
                Answer::Other => extras::browse(&mut ask.dir, t("Dossier racine où enregistrer tous les fichiers")),
                Answer::Keep => { self.s.noms_origine = true; if ask.missing.is_none() { ask.step = 1; } else { self.use_root(); } }
            }
            return;
        }
        if ask.missing.is_none() { self.first_window(ctx) } else { self.missing_window(ctx) }
    }

    /// Premier lancement : dossier racine, rangement, téléchargement.
    fn first_window(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.ui.root.as_mut() else { return };
        let s = &mut self.s;
        let step = ask.step;
        let (mut open, mut next, mut back, mut help, mut browse) = (true, false, false, false, false);
        let head = [t("Où ranger vos fichiers ?"), t("Comment classer vos fichiers ?"), t("Comment télécharger ?")][step];
        let look = Look { id: "root", icon: Icon::Folder, title: "", head, size: [820.0, 580.0], scroll: true };
        panel::window(ctx, look, &mut open, |ui| {
            panel::welcome(ui, t("Bienvenue"), crate::APP_NAME);
            panel::rule(ui);
            ui.spacing_mut().item_spacing.y = 3.0;
            for (i, (icon, name)) in [(Icon::Folder, t("Dossier racine")), (Icon::CopyBook, t("Rangement")), (Icon::Download, t("Téléchargement"))].into_iter().enumerate() {
                // Une étape déjà faite se rouvre d'un clic.
                if panel::entry(ui, Some(if i < step { Icon::Check } else { icon }), &format!("{}. {name}", i + 1), "", i == step).clicked() && i < step { ask.step = i; }
            }
            ui.add_space(10.0);
            panel::note(ui, t("Tout reste modifiable dans les Paramètres."));
        }, |ui| {
            if !ask.message.is_empty() { card(ui, "", |ui| ui.add(egui::Label::new(ask.message.as_str()).wrap())); }
            match step { 0 => browse = step_folder(ui, &mut ask.dir), 1 => step_layout(ui, s, &ask.dir), _ => step_download(ui, s) }
        }, |ui| {
            next = if step < 2 { theme::primary(ui, true, Icon::Play, t("Suivant")).clicked() } else { theme::primary(ui, true, Icon::Check, t("Commencer")).clicked() };
            if step > 0 { back = extras::big(ui, true, Icon::Back, t("Précédent")); } else { help = extras::big(ui, true, Icon::Book, t("En savoir plus")); }
            extras::foot(ui, &tf("Étape {0} sur 3", &[&(step + 1)]));
        });
        if browse { extras::browse(&mut ask.dir, t("Dossier racine où enregistrer tous les fichiers")); }
        if back { ask.step -= 1; }
        if next {
            ask.message.clear();
            let library = after::is_library(&ask.dir);
            if !library { s.noms_origine = false; }
            if step == 0 && !Path::new(ask.dir.trim()).is_absolute() { ask.message = tf("Dossier inaccessible : {0}", &[&t("indiquez un chemin complet")]); }
            else if step == 0 && library && !s.noms_origine { ask.library = true; }
            else if step < 2 { ask.step += 1; }
            else { self.use_root(); }
        } else if help {
            self.ui.manual = true;
            self.ui.guide_page = crate::guide::library_page();
        } else if !open {
            // La croix ferme l'application : la question reviendra.
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Le dossier enregistré n'existe plus ou n'est pas branché.
    fn missing_window(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.ui.root.as_mut() else { return };
        let (mut use_it, mut retry, mut later, mut browse, mut open) = (false, false, false, false, true);
        let look = Look { id: "root", icon: Icon::Folder, title: t("Dossier racine introuvable"), head: t("Le disque est-il branché ?"), size: [820.0, 380.0], scroll: true };
        let saved = ask.missing.clone().unwrap_or_default();
        panel::window(ctx, look, &mut open, |ui| {
            panel::strong(ui, extras::fold(&saved));
            panel::rule(ui);
            panel::note(ui, t("Disque débranché, dossier renommé ou pas encore créé."));
        }, |ui| {
            card(ui, t("Que faire ?"), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, (name, help)) in [("Réessayer", "après avoir rebranché le disque"), ("Choisir un autre…", "si le dossier a été déplacé ou renommé"),
                    ("Le créer", "le même dossier, vide"), ("Plus tard", "continuer sans changer le réglage")].into_iter().enumerate() {
                    panel::stripe(ui, i, |ui| { panel::cell(ui, 190.0, |ui| ui.label(theme::bold(ui, t(name)))); ui.add(egui::Label::new(t(help)).wrap()); });
                }
            });
            if !ask.message.is_empty() { card(ui, "", |ui| ui.add(egui::Label::new(ask.message.as_str()).wrap())); }
        }, |ui| {
            let button = |ui: &mut egui::Ui, icon: Icon, text: &'static str, kind: Kind, help: &'static str| {
                theme::button(ui, true, icon, t(text), kind).on_hover_text(t(help)).clicked()
            };
            later = button(ui, Icon::X, "Plus tard", Kind::Normal, "Continuer en gardant ce dossier dans les réglages");
            use_it = button(ui, Icon::Folder, "Le créer", Kind::Normal, "Créer ce dossier, vide");
            browse = button(ui, Icon::Folder, "Choisir un autre…", Kind::Normal, "Choisir un autre dossier");
            retry = button(ui, Icon::Reset, "Réessayer", Kind::Main, "Vérifier de nouveau si le dossier est accessible");
        });
        if browse {
            let before = ask.dir.clone();
            extras::browse(&mut ask.dir, t("Dossier racine où enregistrer tous les fichiers"));
            if ask.dir != before {
                if !after::is_library(&ask.dir) { self.s.noms_origine = false; }
                if after::is_library(&ask.dir) && !self.s.noms_origine { ask.library = true; } else { use_it = true; }
            }
        }
        if retry {
            if Path::new(&ask.dir).is_dir() { use_it = true; }
            else { ask.message = t("Le dossier est toujours introuvable.").to_string(); }
        }
        if use_it { self.use_root(); } else if !open || later { self.ui.root = None; self.startup(); }
    }

    /// Crée le dossier s'il le faut, enregistre les choix et démarre.
    fn use_root(&mut self) {
        let Some(ask) = self.ui.root.as_mut() else { return };
        let dir = ask.dir.trim().to_string();
        let made = if !Path::new(&dir).is_absolute() { Err(t("indiquez un chemin complet").to_string()) }
            else { std::fs::create_dir_all(&dir).map_err(|e| e.to_string()) };
        if let Err(e) = made { ask.message = tf("Dossier inaccessible : {0}", &[&e]); ask.step = 0; return; }
        self.s.dossier = dir;
        let first = std::mem::take(&mut self.s.pending);
        let _ = self.s.save();
        self.ui.root = None;
        self.ui.manual = false;
        self.reread();
        // L'arbre a été lu avant le choix : le relire avec « Audiodescription ».
        if first && self.s.audiodescription { self.reset_language(); } else { self.load_tree(); }
        self.startup();
    }
}
