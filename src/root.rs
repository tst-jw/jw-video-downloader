//! Choix du dossier racine : au tout premier lancement, ou quand le dossier enregistré est introuvable.
//! Tant que la question est affichée, le reste de l'application attend.
use crate::i18n::{t, tf};
use crate::icons::{Icon, Kind};
use crate::panel::{self, card, hint, Look};
use crate::{extras, settings::Settings, theme, App};
use eframe::egui;
use std::path::Path;

pub(crate) struct Ask {
    /// Dossier proposé, puis choisi.
    dir: String,
    /// Le dossier enregistré (question « introuvable ») ; None au premier lancement.
    missing: Option<String>,
    message: String,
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
            return Some(Ask { dir: s.dossier.clone(), missing: None, message });
        }
        let saved = s.dossier.trim();
        (!Path::new(saved).is_dir()).then(|| Ask { dir: saved.to_string(), missing: Some(saved.to_string()), message: String::new() })
    }
}

impl App {
    pub(crate) fn root_window(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.ui.root.as_mut() else { return };
        let first = ask.missing.is_none();
        let (mut use_it, mut retry, mut later, mut browse, mut open) = (false, false, false, false, true);
        let look = if first {
            Look { id: "root", icon: Icon::Folder, title: "", head: t("Où ranger vos vidéos ?"), size: [760.0, 450.0], scroll: true }
        } else {
            Look { id: "root", icon: Icon::Folder, title: t("Dossier racine introuvable"), head: t("Le disque est-il branché ?"), size: [820.0, 380.0], scroll: true }
        };
        let missing = ask.missing.clone();
        panel::window(ctx, look, &mut open, |ui| {
            let Some(saved) = &missing else { panel::brand(ui, t("Bienvenue"), crate::APP_NAME); return };
            panel::strong(ui, extras::fold(saved));
            panel::rule(ui);
            panel::note(ui, t("Disque débranché, dossier renommé ou pas encore créé."));
        }, |ui| {
            if first {
                card(ui, t("Dossier racine"), |ui| {
                    ui.add(egui::Label::new(t("Toutes vos vidéos seront rangées dans ce dossier. Ce choix est gardé pour les prochaines versions ; vous pourrez le changer dans les Paramètres.")).wrap());
                    ui.add(egui::TextEdit::singleline(&mut ask.dir).desired_width(f32::INFINITY))
                        .on_hover_text(t("Dossier racine où enregistrer toutes les vidéos"));
                    if let Some((free, _)) = extras::free_space(Path::new(ask.dir.trim())) { hint(ui, tf("Espace libre sur ce disque : {0}", &[&extras::size_text(free)])); }
                });
                card(ui, t("Vos vidéos seront rangées ainsi"), |ui| {
                    let top = Path::new(ask.dir.trim()).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    for (level, name) in [top.as_str(), "Français", "JW Télédiffusion, Émissions mensuelles"].into_iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add_space(level as f32 * 24.0);
                            let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                            crate::icons::disc(ui.painter(), r.center(), 9.0, Icon::Folder, Kind::Normal, true);
                            ui.label(name);
                        });
                    }
                });
            } else {
                card(ui, t("Que faire ?"), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (i, (name, help)) in [("Réessayer", "après avoir rebranché le disque"), ("Choisir un autre…", "si le dossier a été déplacé ou renommé"),
                        ("Le créer", "le même dossier, vide"), ("Plus tard", "continuer sans changer le réglage")].into_iter().enumerate() {
                        panel::stripe(ui, i, |ui| { panel::cell(ui, 190.0, |ui| ui.label(theme::bold(ui, t(name)))); ui.add(egui::Label::new(t(help)).wrap()); });
                    }
                });
            }
            if !ask.message.is_empty() { card(ui, "", |ui| ui.add(egui::Label::new(ask.message.as_str()).wrap())); }
        }, |ui| {
            let button = |ui: &mut egui::Ui, icon: Icon, text: &'static str, kind: Kind, help: &'static str| {
                theme::button(ui, true, icon, t(text), kind).on_hover_text(t(help)).clicked()
            };
            if first {
                use_it = button(ui, Icon::Check, "Utiliser ce dossier", Kind::Main, "Enregistrer ce choix et commencer (le dossier est créé s'il n'existe pas)");
                browse = button(ui, Icon::Folder, "Parcourir…", Kind::Normal, "Choisir un autre dossier");
            } else {
                later = button(ui, Icon::X, "Plus tard", Kind::Normal, "Continuer en gardant ce dossier dans les réglages");
                use_it = button(ui, Icon::Folder, "Le créer", Kind::Normal, "Créer ce dossier, vide");
                browse = button(ui, Icon::Folder, "Choisir un autre…", Kind::Normal, "Choisir un autre dossier");
                retry = button(ui, Icon::Reset, "Réessayer", Kind::Main, "Vérifier de nouveau si le dossier est accessible");
            }
        });
        if browse {
            let before = ask.dir.clone();
            extras::browse(&mut ask.dir, t("Dossier racine où enregistrer toutes les vidéos"));
            // Au premier lancement, le dossier choisi reste à confirmer ; sinon il est pris tout de suite.
            if !first && ask.dir != before { use_it = true; }
        }
        if retry {
            if Path::new(&ask.dir).is_dir() { use_it = true; }
            else { ask.message = t("Le dossier est toujours introuvable.").to_string(); }
        }
        if use_it {
            let dir = ask.dir.trim().to_string();
            let made = if !Path::new(&dir).is_absolute() { Err(t("indiquez un chemin complet").to_string()) }
                else { std::fs::create_dir_all(&dir).map_err(|e| e.to_string()) };
            if let Err(e) = made { ask.message = tf("Dossier inaccessible : {0}", &[&e]); return; }
            self.s.dossier = dir;
            self.s.pending = false;
            let _ = self.s.save();
            self.ui.root = None;
            self.reread();
            self.load_tree();
            self.startup();
        } else if !open || later {
            // La croix au premier lancement ferme l'application : la question reviendra.
            if first { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
            else { self.ui.root = None; self.startup(); }
        }
    }
}
