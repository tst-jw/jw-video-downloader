//! La fenêtre Paramètres : les onglets sur le panneau bleu, en trois groupes ; les réglages en cartes, avec des interrupteurs.
use crate::extras::{big, browse, cancel_button, journal_place, LAYOUTS};
use crate::i18n::{self, t, tf};
use crate::icons::{Icon, Kind};
use crate::panel::{self, card, hint, setting, toggle, toggle_with, wide, Look};
use crate::settings::Settings;
use crate::theme::{self, Tone};
use crate::{after::{self, Answer}, convert, names, present, App};
use eframe::egui;
use std::path::Path;

/// Onglets : icône, nom, et le groupe qui commence à cet onglet.
const TABS: [(Icon, &str, &str); 7] = [(Icon::Download, "Téléchargement", "Vidéos"), (Icon::Folder, "Dossiers", ""), (Icon::Pencil, "Noms des fichiers", ""),
    (Icon::Cc, "Sous-titres", "Sous-titres"), (Icon::Mic, "Whisper", ""), (Icon::Power, "Général", "Application"), (Icon::Doc, "Journal et ménage", "")];
/// Onglet « Dossiers » : ouvert par un clic sur « Dossier racine : » dans la barre d'état.
pub(crate) const FOLDERS: u8 = 1;
const NAMES: u8 = 2;

/// Ce qu'un clic dans un onglet demande de faire une fois la fenêtre dessinée.
#[derive(Default)]
struct Asked { cache: bool, journals: Option<bool>, shortcut: bool }

impl App {
    pub(crate) fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.ui.settings { return; }
        // Le dossier choisi semble être celui de JW Library : la question passe avant l'enregistrement.
        let mut kept = false;
        if self.ui.library {
            let Some(answer) = after::library_question(ctx, &self.s.dossier) else { return };
            self.ui.library = false;
            match answer {
                Answer::Back => return,
                Answer::Other => { browse(&mut self.s.dossier, t("Dossier racine où enregistrer tous les fichiers")); return; }
                Answer::Keep => { self.s.noms_origine = true; kept = true; }
            }
        }
        let (mut open_flag, mut save, mut cancel, mut defaults) = (true, false, false, false);
        let mut asked = Asked::default();
        let shown = self.ui.page;
        let mut page = shown;
        let (s, sample) = (&mut self.s, &mut self.ui.sample);
        let look = Look { id: "settings", icon: Icon::Gear, title: t("Paramètres"), head: t(TABS[shown as usize % TABS.len()].1), size: [912.0, 606.0], scroll: true };
        panel::window(ctx, look, &mut open_flag, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            for (i, (icon, name, group)) in TABS.iter().enumerate() {
                if !group.is_empty() { panel::group(ui, t(group)); }
                if panel::entry(ui, Some(*icon), t(name), "", shown as usize == i).clicked() { page = i as u8; }
            }
        }, |ui| match shown {
            0 => downloads(ui, s),
            1 => folders(ui, s),
            2 => file_names(ui, s, sample),
            3 => subtitles(ui, s),
            4 => crate::subgen::settings_ui(ui, s),
            5 => general(ui, s, &mut asked),
            _ => journal(ui, s, &mut asked),
        }, |ui| {
            cancel = cancel_button(ui);
            save = theme::primary(ui, true, Icon::Save, t("Enregistrer")).clicked();
            if shown == NAMES { defaults = big(ui, true, Icon::Reset, t("Règles par défaut")); }
        });
        save |= kept;
        if save {
            let library = after::is_library(&self.s.dossier);
            if !library { self.s.noms_origine = false; }
            let moved = self.ui.backup.as_ref().map_or(false, |old| old.dossier != self.s.dossier);
            if library && moved && !self.s.noms_origine { self.ui.library = true; return; }
        }
        self.ui.page = page;
        if defaults { self.s.regles.clear(); }
        if asked.cache { self.open_cache_window(); }
        if asked.shortcut {
            match crate::shortcut::create() {
                Ok(link) => self.ui.notice(Icon::Ext, t("Raccourci"), t("Raccourci créé sur le Bureau"), link.display().to_string()),
                Err(e) => self.ui.notice(Icon::Info, t("Raccourci"), t("Le raccourci n'a pas pu être créé."), e),
            }
        }
        if let Some(all) = asked.journals {
            let files = if all { crate::journals::found(&self.s) } else { crate::journals::current(&self.s) };
            if files.is_empty() { self.ui.notice(Icon::Info, t("Journal"), t("Rien à supprimer"), t("Aucun journal à supprimer.")); } else { self.ui.journal_delete = Some((files, all)); }
        }
        if !(save || cancel || !open_flag) { return; }
        self.ui.settings = false;
        let Some(old) = self.ui.backup.take() else { return };
        if !save {
            theme::choose(ctx, &old.theme);
            i18n::set(&old.langue_interface);
            self.s = old;
            return;
        }
        let _ = self.s.save();
        self.index = present::scan(&self.s.dossier);
        self.refresh();
        // Nouveau format : proposer de convertir l'ancien journal.
        let convert_log = if old.journal_format != self.s.journal_format {
            let from = crate::journals::file(&old);
            (from.metadata().map_or(0, |m| m.len()) > 0).then(|| (from, crate::journals::file(&self.s)))
        } else { None };
        if let Some((from, to)) = convert_log { self.ui.journal_convert = Some((from, to, false, String::new())); }
        if old.audiodescription != self.s.audiodescription { self.reset_language(); } else { self.load_tree(); }
        self.status = t("Paramètres enregistrés.").into();
        // Les vidéos déjà présentes : proposer de les analyser, ou de télécharger leurs sous-titres.
        let count = self.index.files.values().map(Vec::len).sum();
        let subs = !old.sous_titres_fichier && self.s.sous_titres_fichier && count > 0;
        self.ui.reorder = after::Reorder::new(&old, &self.s, count).map(|r| after::Reorder { subs, ..r });
        if subs && self.ui.reorder.is_none() { self.start_subs(); }
        // Le nouveau fichier est créé tout de suite.
        if old.journal_format != self.s.journal_format { self.note(tf("Journal au format {0}.", &[&crate::journals::kind(&self.s).to_uppercase()])); }
    }
}

/// Ce que « Sous-titres seuls » crée : le fichier de sous-titres, le document Word, et sa mise en page.
pub(crate) fn script_choices(ui: &mut egui::Ui, s: &mut Settings) {
    theme::checkbox(ui, &mut s.st_fichier, t("Fichier de sous-titres"));
    ui.indent("st_fichier", |ui| hint(ui, t("Au format choisi dans l'onglet « Sous-titres » (.srt ou .vtt).")));
    theme::checkbox(ui, &mut s.st_word, t("Document Word"));
    ui.indent("st_word", |ui| {
        hint(ui, t("Sans les minutages."));
        ui.add_enabled_ui(s.st_word, |ui| crate::windows::layout_picker(ui, s));
    });
    if !s.st_fichier && !s.st_word { theme::danger_box(ui, |ui| { ui.add(egui::Label::new(theme::warning(ui, t("Cochez au moins une des deux cases."))).wrap()); }); }
}

fn downloads(ui: &mut egui::Ui, s: &mut Settings) {
    card(ui, t("Audio et sous-titres"), |ui| {
        let help = match s.son.as_str() {
            "soustitres" => t("Ni vidéo ni audio : seulement le texte des vidéos cochées."),
            "son" => t("Seul l'audio est gardé. La vidéo qui sert à le préparer est effacée ensuite."),
            "les_deux" => t("La vidéo, et son audio dans un fichier à côté."),
            _ => t("La vidéo seule. L'audio seul reste possible par clic droit."),
        };
        setting(ui, t("Ce que je garde"), help, 440.0, |ui| panel::segments(ui, &mut s.son,
            &[("video".to_string(), t("Vidéo")), ("les_deux".to_string(), t("Vidéo + audio")), ("son".to_string(), t("Audio seul")), ("soustitres".to_string(), t("Sous-titres seuls"))]));
        if s.son == "soustitres" {
            script_choices(ui, s);
            return;
        }
        setting(ui, t("Format de l'audio"), t("MP3 : lu partout. M4A : audio d'origine copié tel quel, sans perte."), 130.0, |ui| panel::segments(ui, &mut s.format_son,
            &[("mp3".to_string(), "MP3"), ("m4a".to_string(), "M4A")]));
        let help = match s.qualite_mp3 {
            0..=64 => t("Léger : 64 kbit/s, mono, environ 5 Mo pour 10 minutes. Sans effet avec M4A."),
            65..=128 => t("Normal : 128 kbit/s, environ 10 Mo pour 10 minutes. Sans effet avec M4A."),
            _ => t("Élevé : 192 kbit/s, environ 14 Mo pour 10 minutes. Sans effet avec M4A."),
        };
        ui.add_enabled_ui(s.format_son != "m4a", |ui| setting(ui, t("Qualité du MP3"), help, 220.0, |ui| panel::segments(ui, &mut s.qualite_mp3,
            &[(64, t("Léger")), (128, t("Normal")), (192, t("Élevé"))])));
    });
    card(ui, t("Vidéo"), |ui| {
        let only = s.son == "son";
        let subs = s.subs_only();
        let unused = if only { t("Ne sert pas avec « Audio seul ».") } else { "" };
        // Sous-titres seuls : ni qualité ni incrustation à choisir.
        if !subs {
            ui.add_enabled_ui(!only, |ui| setting(ui, t("Qualité"), unused, 160.0, |ui| {
                egui::ComboBox::from_id_salt("s_quality").width(150.0).selected_text(if s.qualite == "Meilleure dispo" { t("Meilleure dispo").to_string() } else { s.qualite.clone() }).show_ui(ui, |ui| {
                    for q in crate::QUALITIES { ui.selectable_value(&mut s.qualite, q.to_string(), t(q)); }
                });
            }));
            ui.add_enabled_ui(!only, |ui| toggle(ui, &mut s.sous_titres, t("Sous-titres incrustés"), t("Si jw.org les propose.")));
        }
        toggle(ui, &mut s.audiodescription, t("Inclure la catégorie « Audiodescription »"), t("Dans la colonne Catégories, « Tout cocher » et les téléchargements."));
    });
    card(ui, t("Audio"), |ui| {
        toggle(ui, &mut s.inclure_audio, t("Inclure l'audio dans « Tout cocher »"), t("Désactivé, « Tout cocher » ne prend que les vidéos. Activé, il prend aussi l'audio : musique, Bible, livres et revues lus, environ 30 Go de plus en français. La branche « Audio » se coche toujours à la main."));
    });
    card(ui, t("Vitesse"), |ui| {
        setting(ui, t("Téléchargements simultanés"), "", 60.0, |ui| ui.add_sized([52.0, 27.0], egui::DragValue::new(&mut s.simultanes).range(1..=4)));
        let limited = s.limite_vitesse;
        toggle_with(ui, &mut s.limite_vitesse, t("Limiter la vitesse"), "", 180.0, |ui| ui.add_enabled_ui(limited, |ui| {
            ui.label(t("Mo/s au total"));
            ui.add_sized([52.0, 27.0], egui::DragValue::new(&mut s.vitesse_max).range(0.5..=100.0).speed(0.5));
        }).inner);
    });
}

fn folders(ui: &mut egui::Ui, s: &mut Settings) {
    card(ui, t("Où sont rangés les fichiers"), |ui| {
        wide(ui, t("Dossier racine"), "", |ui| theme::right_row(ui, |ui| {
            if big(ui, true, Icon::Folder, t("Parcourir…")) { browse(&mut s.dossier, t("Dossier racine où enregistrer tous les fichiers")); }
            ui.add(egui::TextEdit::singleline(&mut s.dossier).desired_width(f32::INFINITY));
        }));
        if s.noms_origine || after::is_library(&s.dossier) {
            toggle(ui, &mut s.noms_origine, t("Garder les fichiers tels quels"), t("Conseillé dans le dossier de JW Library : ni renommage, ni classement par dossiers."));
        }
        if s.noms_origine { return; }
        wide(ui, t("Rangement"), "", |ui| {
            let current = LAYOUTS.iter().find(|l| l.0 == s.rangement).map_or("", |l| t(l.1));
            egui::ComboBox::from_id_salt("s_layout").selected_text(current).width(ui.available_width() - 2.0).show_ui(ui, |ui| {
                for (key, name) in LAYOUTS { ui.selectable_value(&mut s.rangement, key.to_string(), t(name)); }
            });
        });
        if s.rangement == "modele" {
            wide(ui, t("Modèle de dossier"), t("Balises : {Catégorie} {Sous-catégorie} {Année} {Langue}. « \\ » crée un sous-dossier dans le dossier."), |ui| {
                ui.add(egui::TextEdit::singleline(&mut s.modele_dossier).desired_width(f32::INFINITY));
            });
        }
        s.sous_dossier = s.rangement != "racine";
        let path = ["JW Télédiffusion".to_string(), "Émissions mensuelles".to_string()];
        let example = s.lang_root().join(s.kind_dir(false)).join(names::target_dir(&path, s, "2024-01-01"));
        ui.colored_label(theme::tone(ui, Tone::Link), tf("Exemple : {0}", &[&example.display()]));
    });
    card(ui, t("Bon à savoir"), |ui| hint(ui, t("« Analyser le dossier racine » vérifie tous les fichiers, y compris les fichiers à part, et propose de les renommer ou de les déplacer selon vos réglages. Les fichiers à part restent dans leur dossier et ne comptent pas comme déjà téléchargés.")));
}

/// Règles de nommage : clé, nom, exemple.
const RULES: [(&str, &str, &str); 6] = [
    ("SupprExclam", "Supprimer les points d'exclamation « ! »", ""),
    ("DeuxPointsVirgule", "Deux-points remplacés par une virgule", "« Jésus : sa vie » devient « Jésus, sa vie » (sinon un tiret)."),
    ("QuestionVirgule", "Point d'interrogation suivi d'un texte remplacé par une virgule", "« Évolution ou conception ? La peau du requin » devient « Évolution ou conception, La peau du requin »."),
    ("SupprGuillemets", "Supprimer les guillemets « » et “ ”", ""),
    ("EspacesNormaux", "Espaces insécables remplacés par des espaces normaux", "Devant « : », « ? », « ! »."),
    ("CodeOrigine", "Ajouter le nom d'origine jw.org", "Entre parenthèses, ex. « (jwb-142_F_04_r720P) »."),
];

fn file_names(ui: &mut egui::Ui, s: &mut Settings, sample: &mut String) {
    if s.noms_origine { card(ui, t("Dossier de JW Library"), |ui| hint(ui, t("Ces règles ne s'appliquent pas : les fichiers gardent leur nom jw.org (Paramètres › Dossiers)."))); }
    card(ui, "", |ui| wide(ui, t("Aperçu"), t("Vous pouvez modifier le titre d'exemple."), |ui| {
        ui.add(egui::TextEdit::singleline(sample).desired_width(f32::INFINITY));
        let code = if s.regles.get("CodeOrigine").copied().unwrap_or(true) { " (jwb-142_F_04_r720P)" } else { "" };
        ui.add(egui::Label::new(theme::bold(ui, format!("→ {}{code}.mp4", names::safe_name(sample, &s.regles)))).wrap());
    }));
    card(ui, t("Règles"), |ui| for (key, name, help) in RULES {
        let mut v = s.regles.get(key).copied().unwrap_or(key != "SupprGuillemets");
        if toggle(ui, &mut v, t(name), if help.is_empty() { "" } else { t(help) }) { s.regles.insert(key.to_string(), v); }
    });
    card(ui, t("Bon à savoir"), |ui| {
        hint(ui, t("Toujours appliqué, car Windows refuse ces caractères : « ? » supprimé ; « / » et « \\ » remplacés par « - » ; * < > | \" remplacés par un espace. Les accents, apostrophes et virgules sont gardés."));
        ui.colored_label(theme::tone(ui, Tone::Orange), t("Pour appliquer les nouvelles règles aux fichiers déjà présents, relancez l'analyse : elle vous proposera les nouveaux noms."));
    });
}

/// Choix d'un éditeur : un .exe, une application macOS ou n'importe quel programme Linux.
fn editor_dialog() -> rfd::FileDialog {
    let d = rfd::FileDialog::new();
    if cfg!(windows) { d.add_filter("exe", &["exe"]) } else if cfg!(target_os = "macos") { d.add_filter("app", &["app"]).set_directory("/Applications") } else { d }
}

fn subtitles(ui: &mut egui::Ui, s: &mut Settings) {
    card(ui, t("Sous-titres de jw.org"), |ui| {
        toggle_with(ui, &mut s.sous_titres_fichier, t("Sous-titres dans un fichier séparé"), t("Téléchargés avec la vidéo, sous le même nom."), 80.0, |ui| {
            egui::ComboBox::from_id_salt("s_format").selected_text(format!(".{}", s.format_sous_titres)).width(70.0).show_ui(ui, |ui| {
                for f in ["srt", "vtt"] { ui.selectable_value(&mut s.format_sous_titres, f.to_string(), format!(".{f}")); }
            });
        });
    });
    card(ui, t("Ouvrir et corriger"), |ui| {
        let found = convert::editors();
        wide(ui, t("Éditeur de sous-titres"), "", |ui| theme::right_row(ui, |ui| {
            if big(ui, true, Icon::Folder, t("Parcourir…")) {
                if let Some(p) = editor_dialog().pick_file() { s.editeur = p.display().to_string(); }
            }
            let current = if s.editeur.is_empty() { found.first().map_or(String::new(), |e| e.0.to_string()) }
                else { found.iter().find(|e| e.1 == Path::new(&s.editeur)).map_or(s.editeur.clone(), |e| e.0.to_string()) };
            egui::ComboBox::from_id_salt("s_editor").selected_text(current).width(ui.available_width() - 2.0).show_ui(ui, |ui| {
                for (name, path) in &found { ui.selectable_value(&mut s.editeur, path.display().to_string(), *name); }
            });
        }));
        if !convert::no_editor(&s.editeur, &found) { return; }
        hint(ui, if cfg!(windows) { t("Ni Subtitle Edit ni Notepad++ n'a été trouvé sur ce PC.") } else { t("Subtitle Edit n'a pas été trouvé sur ce PC.") });
        ui.horizontal_wrapped(|ui| for (name, url) in convert::EDITOR_SITES {
            let tip = tf("Ouvre le site officiel dans votre navigateur : {0}", &[&url]);
            if theme::small_button(ui, true, Icon::Ext, &tf("Télécharger {0}", &[&name])).on_hover_text(tip).clicked() { crate::win::open_url(url); }
        });
    });
}

fn general(ui: &mut egui::Ui, s: &mut Settings, asked: &mut Asked) {
    card(ui, t("Apparence"), |ui| {
        setting(ui, t("Thème"), "", 330.0, |ui| {
            let list = [("systeme".to_string(), t("Comme Windows")), ("clair".to_string(), t("Clair")), ("sombre".to_string(), t("Sombre"))];
            if panel::segments(ui, &mut s.theme, &list) { theme::choose(ui.ctx(), &s.theme); }
        });
        setting(ui, t("Langue de l'application"), t("La langue des vidéos et des audios se choisit avec le bouton « Langue » en haut de la fenêtre principale."), 180.0, |ui| {
            let current = if s.langue_interface == "auto" { t("Comme Windows") } else { i18n::LANGUAGES.iter().find(|l| l.0 == s.langue_interface).map_or("", |l| l.1) };
            egui::ComboBox::from_id_salt("s_ui_lang").selected_text(current).width(170.0).show_ui(ui, |ui| {
                for (code, name) in std::iter::once(("auto", t("Comme Windows"))).chain(i18n::LANGUAGES) {
                    if ui.selectable_label(s.langue_interface == code, name).clicked() { s.langue_interface = code.into(); i18n::set(code); }
                }
            });
        });
    });
    card(ui, t("Au démarrage"), |ui| {
        toggle(ui, &mut s.maj, t("Rechercher une nouvelle version de l'application"), "");
        toggle(ui, &mut s.nouveautes, t("Signaler les nouveautés"), t("Celles parues sur jw.org depuis la dernière visite."));
        setting(ui, t("Rechercher les nouveautés sur jw.org"), "", 200.0, |ui| {
            let choices = [("demander", t("Toujours demander")), ("toujours", t("Toujours")), ("jamais", t("Jamais"))];
            let current = choices.iter().find(|c| c.0 == s.scan_demarrage).map_or("", |c| c.1);
            egui::ComboBox::from_id_salt("s_scan").width(190.0).selected_text(current).show_ui(ui, |ui| {
                for (k, n) in choices { ui.selectable_value(&mut s.scan_demarrage, k.to_string(), n); }
            });
        });
    });
    card(ui, t("Le programme"), |ui| {
        let place = crate::update::exe().map(|p| p.display().to_string()).unwrap_or_default();
        wide(ui, t("Où il est rangé"), &place, |ui| {
            asked.shortcut |= theme::button(ui, true, Icon::Ext, t("Créer un raccourci sur le Bureau"), Kind::Normal)
                .on_hover_text(t("Pour lancer l'application d'un double-clic, sans chercher où elle est rangée.")).clicked();
        });
    });
}

fn journal(ui: &mut egui::Ui, s: &mut Settings, asked: &mut Asked) {
    card(ui, t("Activité"), |ui| {
        toggle(ui, &mut s.activite_auto, t("Ouvrir « Activité » toute seule"), t("Au début d'une analyse ou d'un contrôle. La fenêtre (Outils › Activité, Ctrl+J) montre le déroulement en direct, avec la progression et un bouton Annuler."));
    });
    card(ui, t("Journal"), |ui| {
        toggle(ui, &mut s.journal, t("Tenir un journal"), t("Un seul fichier note les téléchargements, sous-titres, déplacements et erreurs, ainsi que les activités de la fenêtre Activité, avec la date."));
        let on = s.journal;
        wide(ui, t("Format du journal"), t("Après un changement de format, l'application propose de convertir l'ancien journal, puis de l'effacer."), |ui| ui.add_enabled_ui(on, |ui| {
            for (key, name) in [("csv", "CSV : tableau à ouvrir dans Excel"), ("txt", "Texte (.txt) : une ligne lisible par opération"), ("html", "Page web (.html) : tableau à ouvrir dans un navigateur")] {
                ui.radio_value(&mut s.journal_format, key.to_string(), t(name));
            }
        }));
        wide(ui, t("Enregistré dans"), "", |ui| {
            let current = crate::journals::ops_dir(s);
            journal_place(ui, &mut s.dossier_journal, current, t("Dossier du journal"), t("Dossier racine"));
        });
    });
    card(ui, t("Ménage"), |ui| {
        wide(ui, t("Supprimer les journaux"), t("Les journaux supprimés ne vont pas dans la corbeille."), |ui| ui.horizontal_wrapped(|ui| {
            if theme::small_button(ui, true, Icon::Trash, t("Supprimer le journal actuel")).clicked() { asked.journals = Some(false); }
            if theme::small_button(ui, true, Icon::Broom, t("Supprimer tous les journaux…")).clicked() { asked.journals = Some(true); }
        }));
        setting(ui, t("Cache de l'application"), t("Fichiers temporaires et fichiers que l'application peut recréer. La fenêtre montre leur taille et leur dossier avant d'effacer."), 200.0, |ui| {
            asked.cache |= theme::button(ui, true, Icon::Broom, t("Vider le cache…"), Kind::Normal).on_hover_text(t("Choisir les fichiers temporaires à effacer")).clicked();
        });
    });
}
