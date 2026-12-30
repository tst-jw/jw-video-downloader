//! Le contenu des fenêtres : Activité, suppression, export, liens, questions, messages.
//! Les Paramètres sont dans settings_window.rs.
use crate::extras::{big, browse, cancel_button, close_button, danger, delete_help, fold, foot, link_kinds, open, open_links_count, size_text, LinkKind};
use crate::i18n::{t, tf};
use crate::icons::{Icon, Kind};
use crate::panel::{self, card, card_with, hint, Look};
use crate::theme::{self, Tone};
use crate::{actions, analyse, api, convert, export::{Filter, Source}, present, sound, update, App, Msg};
use eframe::egui;
use egui_extras::{Column, TableBuilder};
use std::{cell::Cell, path::{Path, PathBuf}, thread};

/// Couleur de la pastille d'une ligne du journal.
fn log_tone(kind: &str) -> Tone {
    match kind {
        "Téléchargement" => Tone::Orange, "Terminé" => Tone::Green, "Arrêté" => Tone::Red, "Whisper" => Tone::Violet,
        "Information" => Tone::Muted, _ => Tone::Link,
    }
}

/// Qualité écrite dans le nom d'origine : « (T-famv_F_01_r720P) » -> « 720p ».
fn quality_of(stem: &str) -> Option<String> {
    let code = analyse::codes(stem).into_iter().next()?;
    let digits: String = code.rsplit_once("_r")?.1.chars().take_while(char::is_ascii_digit).collect();
    (!digits.is_empty()).then(|| format!("{digits}p"))
}

fn name_of(p: &Path) -> String { p.file_name().unwrap_or_default().to_string_lossy().into_owned() }

/// Taille d'un petit fichier : en Ko sous 1 Mo, pour ne pas afficher « 0,0 Mo ».
fn small_size(b: u64) -> String { if b < 1048576 { format!("{} Ko", b.div_ceil(1024)) } else { size_text(b) } }

/// « ## 4.18.0 » (ou « ## 3.9.0 · 17/12/2026 ») puis ses lignes « - … » : version, date, lignes.
fn versions() -> Vec<(&'static str, &'static str, Vec<&'static str>)> {
    let mut out: Vec<(&str, &str, Vec<&str>)> = Vec::new();
    for line in include_str!("../CHANGELOG.md").lines() {
        if let Some(v) = line.strip_prefix("## ") { let (v, date) = v.split_once(" · ").unwrap_or((v, "")); out.push((v.trim(), date.trim(), Vec::new())); }
        else if let (Some(last), false) = (out.last_mut(), line.trim().is_empty()) { last.2.push(line); }
    }
    out
}

/// Liste à puces, avec les lignes coupées sous leur texte.
fn bullet(ui: &mut egui::Ui, text: &str) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label("•");
        ui.add(egui::Label::new(text).wrap());
    });
}

/// Les nouveautés de chaque version ; le numéro n'est écrit que s'il y en a plusieurs.
fn version_lines(ui: &mut egui::Ui, notes: &[(String, Vec<String>)]) {
    for (i, (version, lines)) in notes.iter().enumerate() {
        if notes.len() > 1 {
            if i > 0 { ui.add_space(8.0); }
            ui.horizontal(|ui| theme::pill(ui, version, Tone::Link, false));
        }
        for line in lines { bullet(ui, line); }
    }
}

/// Les mises en page de transcription proposées : (réglage, aperçu, nom, précision).
const MODELS: [(&str, Option<&[u8]>, &str, &str); 4] = [
    ("actuel", Some(include_bytes!("../assets/modele-actuel.png")), "Actuelle", "toute simple"),
    ("livret", Some(include_bytes!("../assets/modele-livret.png")), "Livret", "repères en marge"),
    ("bandeau", Some(include_bytes!("../assets/modele-bandeau.png")), "Bandeau", "titre sur fond foncé"),
    ("perso", None, "Personnalisée", "un fichier Word"),
];

/// La mise en page en liste déroulante, avec son aperçu au survol, et « Choisir… » pour un fichier Word.
pub(crate) fn layout_picker(ui: &mut egui::Ui, s: &mut crate::settings::Settings) {
    let current = MODELS.iter().position(|m| m.0 == s.modele).unwrap_or(0);
    ui.horizontal(|ui| {
        ui.label(t("Mise en page :"));
        egui::ComboBox::from_id_salt("layout").width(150.0).selected_text(t(MODELS[current].2)).show_ui(ui, |ui| {
            for (key, picture, name, under) in MODELS {
                let item = ui.selectable_label(MODELS[current].0 == key, t(name));
                if item.clicked() { s.modele = key.into(); }
                item.on_hover_ui(|ui| {
                    if let Some(texture) = picture.and_then(|p| panel::texture(ui.ctx(), key, p)) { ui.add(egui::Image::new(&texture).max_width(200.0)); }
                    ui.label(t(under));
                });
            }
        });
        if s.modele == "perso" {
            if ui.button(t("Choisir…")).clicked() {
                let mut d = rfd::FileDialog::new().add_filter("Word", &["docx", "dotx"]);
                if let Some(parent) = Path::new(&s.modele_perso).parent().filter(|p| p.is_dir()) { d = d.set_directory(parent); }
                if let Some(p) = d.pick_file() { s.modele_perso = p.display().to_string(); }
            }
            let name = Path::new(&s.modele_perso).file_name().map_or(t("Aucun fichier choisi").to_string(), |n| n.to_string_lossy().into_owned());
            hint(ui, name);
        }
    });
}

/// Choix de la mise en page, enregistré aussitôt. Vrai si quelque chose a changé.
fn models(ui: &mut egui::Ui, s: &mut crate::settings::Settings) -> bool {
    let mut changed = false;
    ui.columns(MODELS.len(), |cols| for (col, (key, picture, name, under)) in cols.iter_mut().zip(MODELS) {
        let on = s.modele == key || (key == "actuel" && !MODELS.iter().any(|m| m.0 == s.modele));
        if panel::thumbnail(col, key, picture, t(name), t(under), on) && !on { s.modele = key.into(); changed = true; }
    });
    if s.modele == "perso" {
        theme::right_row(ui, |ui| {
            if big(ui, true, Icon::Doc, t("Créer une mise en page à modifier")) {
                let chosen = rfd::FileDialog::new().add_filter("Word", &["docx"]).set_file_name(format!("{}.docx", t("Ma mise en page"))).save_file();
                if let Some(p) = chosen {
                    if std::fs::write(&p, convert::starter()).is_ok() {
                        s.modele_perso = p.display().to_string();
                        changed = true;
                        open(&p);
                    }
                }
            }
            if big(ui, true, Icon::Folder, t("Choisir…")) {
                let mut d = rfd::FileDialog::new().add_filter("Word", &["docx", "dotx"]);
                if let Some(parent) = Path::new(&s.modele_perso).parent().filter(|p| p.is_dir()) { d = d.set_directory(parent); }
                if let Some(p) = d.pick_file() { s.modele_perso = p.display().to_string(); changed = true; }
            }
            let mut shown = if s.modele_perso.is_empty() { t("Aucun fichier choisi").to_string() } else { s.modele_perso.clone() };
            ui.add(egui::TextEdit::singleline(&mut shown).interactive(false).desired_width(f32::INFINITY));
        });
        ui.label(egui::RichText::new(t("Codes reconnus : {TITRE} {DUREE} {REFERENCE} {DATE} {CATEGORIE} {SOUSCATEGORIE} {LIEN} {COPYRIGHT} {TEXTE} (obligatoire).")).size(12.0));
    }
    if changed { let _ = s.save(); }
    changed
}

impl App {
    pub(crate) fn windows(&mut self, ctx: &egui::Context) {
        self.report_window(ctx);
        self.confirm_window(ctx);
        self.news_windows(ctx);
        self.activity_window(ctx);
        self.settings_window(ctx);
        self.notice_window(ctx);
        // Le Guide remplace l'ancien mode d'emploi.
        crate::guide::window(ctx, &mut self.ui.manual, &mut self.ui.guide_page);
        self.about_window(ctx);
        self.links_window(ctx);
        self.export_window(ctx);
        self.delete_window(ctx);
        self.subtitle_windows(ctx);
        self.feedback_window(ctx);
        self.update_window(ctx);
        self.which_window(ctx);
        self.many_window(ctx);
        self.journal_window(ctx);
        self.journal_convert_window(ctx);
        self.cache_window(ctx);
        self.transcribe_window(ctx);
        self.history_window(ctx);
        self.whats_new_window(ctx);
        self.after_windows(ctx);
    }

    fn activity_window(&mut self, ctx: &egui::Context) {
        if !self.ui.activity { return; }
        let (mut close, mut cancel, mut clear, mut proposals, mut open_file) = (false, false, false, false, false);
        let mut open = true;
        let running = self.busy.is_some();
        let rows = self.report.as_ref().map_or(0, |r| r.rows.len());
        let (progress, text) = (self.progress.0, self.progress.1.clone());
        let u = &self.ui;
        let log = &u.log;
        let head = if running { t("Opération en cours").to_string() } else if u.doing.is_empty() { t("Aucune activité").to_string() } else { tf("Dernière opération : {0}", &[&u.doing]) };
        let auto = &mut self.s.activite_auto;
        let look = Look { id: "activity", icon: Icon::Log, title: t("Activité"), head: &head, size: [912.0, 606.0], scroll: false };
        panel::window(ctx, look, &mut open, |ui| {
            if running {
                panel::note(ui, t("Opération en cours"));
                if !u.doing.is_empty() { panel::strong(ui, u.doing.as_str()); }
                ui.scope(|ui| {
                    ui.visuals_mut().extreme_bg_color = egui::Color32::from_white_alpha(38);
                    ui.add(egui::ProgressBar::new(progress).desired_width(ui.available_width()).desired_height(10.0).fill(theme::SKY));
                });
                if !text.is_empty() { panel::note(ui, text.as_str()); }
                return;
            }
            panel::note(ui, if u.ended.is_empty() { t("Rien en cours").to_string() } else { tf("Terminée à {0}", &[&u.ended]) });
            if u.seen.is_none() && rows == 0 && u.downloaded.is_none() { return; }
            panel::rule(ui);
            if let Some(n) = u.seen { panel::figure(ui, n.to_string(), t("fichier(s) vérifié(s)")); }
            if rows > 0 { panel::figure(ui, rows.to_string(), t("proposition(s) à voir")); }
            if let Some((done, errors)) = u.downloaded { panel::figure(ui, done.to_string(), tf("fichier(s) téléchargé(s), {0} erreur(s)", &[&errors])); }
        }, |ui| {
            let height = (ui.available_height() - 122.0).max(80.0);
            card(ui, t("Journal des activités"), |ui| {
                egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if log.is_empty() { hint(ui, t("Le déroulement des analyses, contrôles, téléchargements et autres opérations s'affiche ici, avec l'heure.")); }
                    for (i, line) in log.iter().enumerate() {
                        panel::stripe(ui, i, |ui| {
                            panel::cell(ui, 62.0, |ui| { if !line.kind.is_empty() { ui.label(egui::RichText::new(&line.time).monospace().color(theme::tone(ui, Tone::Muted))); } });
                            panel::cell(ui, 122.0, |ui| { if !line.kind.is_empty() { theme::pill(ui, t(line.kind), log_tone(line.kind), false); } });
                            ui.add(egui::Label::new(&line.text).wrap());
                        });
                    }
                });
            });
            card(ui, "", |ui| panel::toggle(ui, auto, t("Ouvrir cette fenêtre toute seule"), t("Au début d'une analyse ou d'un contrôle.")));
        }, |ui| {
            close = close_button(ui);
            if running { cancel = big(ui, true, Icon::CancelOp, t("Annuler l'opération")); }
            clear = theme::small_button(ui, !log.is_empty() && !running, Icon::Broom, t("Vider le journal")).clicked();
            open_file = theme::small_button(ui, true, Icon::Doc, t("Fichier du journal")).clicked();
            if rows > 0 { proposals = theme::primary(ui, !running, Icon::Clip, tf("Voir les propositions ({0})", &[&rows])).clicked(); }
        });
        if cancel { self.ui.cmds.push(crate::commands::Cmd::Stop); }
        if clear { self.ui.log.clear(); self.ui.log_progress = false; }
        if open_file { let p = crate::journals::file(&self.s); if p.exists() { crate::win::open(&p); } else { self.status = t("Le journal est vide pour l'instant.").into(); } }
        if proposals { self.ui.report_open = true; }
        if close || !open { self.ui.activity = false; let _ = self.s.save(); }
    }

    fn about_window(&mut self, ctx: &egui::Context) {
        if !self.ui.about { return; }
        let (mut close, mut open) = (false, true);
        let look = Look { id: "about", icon: Icon::Info, title: "", head: t("À propos"), size: [700.0, 440.0], scroll: true };
        panel::window(ctx, look, &mut open, |ui| panel::brand(ui, crate::APP_NAME, &format!("{} {}", t("Version"), crate::VERSION)), |ui| {
            card(ui, "", |ui| ui.add(egui::Label::new(t("L'application télécharge les vidéos et les audios de jw.org avec les liens officiels de son API.")).wrap()));
            card(ui, "", |ui| {
                let repo = "https://github.com/tst-jw/jw-video-downloader";
                let license = "https://github.com/tst-jw/jw-video-downloader/blob/main/LICENSE";
                for (name, value, button, url) in [("Statut", t("Projet personnel, gratuit et non officiel."), "", ""), ("Auteur", "tst-jw", t("Profil GitHub"), "https://github.com/tst-jw"),
                    ("Projet", "jw-video-downloader", t("Projet sur GitHub"), repo), ("Langage", t("Écrite en Rust, avec l'aide de Claude (Anthropic)."), "", ""),
                    ("Licence", t("Code sous licence MIT."), t("Voir la licence"), license)] {
                    ui.horizontal(|ui| {
                        panel::cell(ui, 70.0, |ui| hint(ui, t(name)));
                        if !value.is_empty() { ui.add(egui::Label::new(theme::bold(ui, value)).wrap()); }
                        if !button.is_empty() && theme::small_button(ui, true, Icon::Ext, button).on_hover_text(url).clicked() { crate::win::open_url(url); }
                    });
                }
            });
            card(ui, t("Composants inclus"), |ui| {
                for (name, value, url) in [("LAME", t("Création des MP3 (licence LGPL)."), "https://lame.sourceforge.io"),
                    ("Whisper", t("Sous-titres et transcriptions, avec whisper.cpp (licence MIT)."), "https://github.com/ggml-org/whisper.cpp"),
                    ("Selawik", t("Police d'écriture de Microsoft (licence OFL)."), "https://github.com/microsoft/Selawik")] {
                    ui.horizontal(|ui| {
                        panel::cell(ui, 70.0, |ui| { ui.add(egui::Label::new(theme::bold(ui, name))); });
                        // Le bouton d'abord, à droite : le texte se replie dans la place qui reste.
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::small_button(ui, true, Icon::Ext, t("Site")).on_hover_text(url).clicked() { crate::win::open_url(url); }
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(value).wrap()));
                        });
                    });
                }
                if theme::small_button(ui, true, Icon::Doc, t("Textes des licences")).on_hover_text(t("Ouvrir le texte complet des licences (LGPL, MIT, OFL).")).clicked() {
                    // Le texte accompagne le programme : il s'ouvre même sans internet.
                    let p = std::env::temp_dir().join("jw-video-downloader-licences.txt");
                    if std::fs::write(&p, include_str!("../LICENCES-TIERS.md")).is_ok() { crate::win::open(&p); }
                }
            });
            card(ui, "", |ui| ui.horizontal_wrapped(|ui| {
                // La phrase et le lien se suivent comme un seul paragraphe.
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.label(t("L'application n'est ni affiliée à jw.org ni approuvée par ses éditeurs. Les vidéos et les audios restent la propriété de leurs auteurs : respectez les "));
                let terms = t("https://www.jw.org/fr/conditions-d-utilisation/");
                if ui.link(t("conditions d'utilisation de jw.org")).on_hover_text(terms).clicked() { crate::win::open_url(terms); }
                ui.label(".");
            }));
        }, |ui| close = close_button(ui));
        if close || !open { self.ui.about = false; }
    }

    /// « Quoi de neuf » : une seule fois, au premier lancement après une mise à jour.
    fn whats_new_window(&mut self, ctx: &egui::Context) {
        // Le message sur le nouveau nom du programme passe d'abord.
        if self.ui.whats_new.is_empty() || self.ui.notice.is_some() || self.ui.root.is_some() { return; }
        let (mut close, mut open) = (false, true);
        let notes = &self.ui.whats_new;
        let look = Look { id: "whats_new", icon: Icon::Star, title: t("Quoi de neuf"), head: t("Nouveautés"), size: [820.0, 560.0], scroll: true };
        panel::window(ctx, look, &mut open, |ui| {
            panel::note(ui, t("L'application a été mise à jour."));
            panel::strong(ui, tf("Version {0}", &[&crate::VERSION]));
            panel::note(ui, t("Vos réglages n'ont pas changé."));
        }, |ui| {
            card(ui, "", |ui| version_lines(ui, notes));
        }, |ui| close = close_button(ui));
        if !(close || !open) { return; }
        self.ui.whats_new.clear();
        self.startup();
    }

    fn history_window(&mut self, ctx: &egui::Context) {
        if !self.ui.history { return; }
        let list = versions();
        // La première version PowerShell de la liste.
        let first = list.iter().position(|v| v.0.starts_with("3.")).unwrap_or(list.len());
        let (mut close, mut open) = (false, true);
        // Version choisie dans le panneau : la liste défile jusqu'à sa carte.
        let jump = Cell::new(None);
        let page = Cell::new(self.ui.history_page);
        let look = Look { id: "history", icon: Icon::History, title: t("Historique des versions"), head: t("Ce qui a changé"), size: [912.0, 606.0], scroll: true };
        panel::window(ctx, look, &mut open, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (i, (version, ..)) in list.iter().enumerate() {
                if i == 0 { panel::group(ui, t("Rust, depuis la 4.0.0")); }
                if i == first { panel::group(ui, t("PowerShell, 1.0.0 à 3.9.0")); }
                let right = if *version == crate::VERSION { t("actuelle") } else { "" };
                if panel::entry(ui, None, version, right, page.get() == i).clicked() { page.set(i); jump.set(Some(i)); }
            }
        }, |ui| {
            for (i, (version, date, lines)) in list.iter().enumerate() {
                if i == first { card(ui, t("La première application, en PowerShell"), |ui| ui.add(egui::Label::new(t("Avant la 4.0.0, l'outil était un script PowerShell. Voici un résumé de ses 18 versions.")).wrap())); }
                let r = ui.scope(|ui| card(ui, "", |ui| {
                    ui.horizontal(|ui| {
                        theme::pill(ui, version, Tone::Link, false);
                        if *version == crate::VERSION { theme::pill(ui, t("votre version"), Tone::Green, false); }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| hint(ui, *date));
                    });
                    for line in lines { bullet(ui, line.trim_start_matches("- ")); }
                })).response;
                if jump.get() == Some(i) { r.scroll_to_me(Some(egui::Align::Min)); }
            }
        }, |ui| close = close_button(ui));
        self.ui.history_page = page.get();
        if close || !open { self.ui.history = false; }
    }

    fn delete_window(&mut self, ctx: &egui::Context) {
        let Some(path) = ctx.data(|d| d.get_temp::<PathBuf>(actions::delete_id())) else { return };
        let (mut bin, mut forever, mut no) = (false, false, false);
        let mut open = true;
        let subtitle = convert::subtitle_of(&path);
        let has_subtitles = subtitle.is_some();
        let id = egui::Id::new("delete_subtitles");
        let mut subtitles = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(true);
        let idle = self.busy.is_none();
        let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let audio = sound::is_sound(&path);
        // Le son à côté d'une vidéo : supprimé avec elle, ou gardé, au choix.
        let beside = if audio { None } else { sound::siblings(&path).next() };
        let sound_id = egui::Id::new("delete_sound");
        let mut with_sound = ctx.data(|d| d.get_temp::<bool>(sound_id)).unwrap_or(true);
        // Les documents : jamais cochés au départ, ils ont pu être retravaillés à la main.
        let docs = actions::documents(&path);
        let docs_id = egui::Id::new("delete_documents");
        let mut with_docs = ctx.data(|d| d.get_temp::<bool>(docs_id)).unwrap_or(false);
        let generated = subtitle.as_deref().is_some_and(crate::whisper::is_generated);
        let look = Look { id: "delete", icon: Icon::Bin, title: if audio { t("Supprimer l'audio ?") } else { t("Supprimer la vidéo ?") }, head: t("Que faut-il supprimer ?"), size: [860.0, 400.0], scroll: true };
        panel::window(ctx, look, &mut open, |ui| {
            panel::strong(ui, stem.rsplit_once(" (").map_or(stem.as_str(), |x| x.0));
            let mut facts: Vec<String> = path.metadata().map(|m| size_text(m.len())).into_iter().collect();
            if !audio { facts.extend(quality_of(&stem)); }
            facts.extend(sound::siblings(&path).filter(|x| *x != path).map(|x| tf("audio .{0}", &[&x.extension().unwrap_or_default().to_string_lossy()])));
            if let Some(s) = &subtitle { facts.push(tf("sous-titres .{0}", &[&s.extension().unwrap_or_default().to_string_lossy()])); }
            panel::note(ui, facts.join(", "));
            panel::rule(ui);
            panel::note(ui, fold(&path.parent().unwrap_or(&path).display().to_string()));
        }, |ui| {
            if has_subtitles || beside.is_some() || !docs.is_empty() {
                card(ui, "", |ui| {
                    if let Some(x) = &beside {
                        let ext = x.extension().unwrap_or_default().to_string_lossy().into_owned();
                        theme::checkbox(ui, &mut with_sound, tf("Supprimer aussi l'audio (.{0})", &[&ext]));
                    }
                    if has_subtitles { theme::checkbox(ui, &mut subtitles, if generated { t("Supprimer aussi les sous-titres générés") } else { t("Supprimer aussi les sous-titres") }); }
                    if !docs.is_empty() { theme::checkbox(ui, &mut with_docs, tf("Supprimer aussi les documents Word et PDF ({0})", &[&docs.len()])); }
                });
            }
            delete_help(ui);
        }, |ui| {
            no = cancel_button(ui);
            forever = danger(ui, idle, t("Supprimer définitivement"));
            bin = theme::primary(ui, idle, Icon::Bin, t("Mettre à la corbeille")).clicked();
        });
        ctx.data_mut(|d| { d.insert_temp(id, subtitles); d.insert_temp(sound_id, with_sound); d.insert_temp(docs_id, with_docs); });
        if !(bin || forever || no || !open) { return; }
        ctx.data_mut(|d| { d.remove::<PathBuf>(actions::delete_id()); d.remove::<bool>(id); d.remove::<bool>(sound_id); d.remove::<bool>(docs_id); });
        if !(bin || forever) { return; }
        self.status = if actions::delete(std::slice::from_ref(&path), true, beside.is_some() && with_sound, has_subtitles && subtitles, with_docs && !docs.is_empty(), forever, &self.s.dossier) == 0 {
            self.flagged.retain(|x| x.1 != path);
            tf(if forever { "Fichier supprimé : {0}" } else { "Fichier mis à la corbeille : {0}" }, &[&path.display()])
        } else { tf("Suppression impossible : {0}", &[&path.display()]) };
        self.note(self.status.clone());
        self.untick_deleted();
        self.index = present::scan(&self.s.dossier);
        self.refresh();
    }

    /// Les lignes dont le fichier vient d'être supprimé sont décochées, pour ne pas être retéléchargées par mégarde.
    fn untick_deleted(&mut self) {
        for r in &mut self.rows { if r.found.as_deref().is_some_and(|p| !p.exists()) { r.checked = false; } }
        self.keep_rows();
    }

    /// Touche Suppr sur une ligne cochée parmi d'autres : laquelle des deux suppressions ?
    fn which_window(&mut self, ctx: &egui::Context) {
        if !self.ui.which { return; }
        let ticked = self.ticked();
        let count = ticked.iter().filter(|&&i| self.rows[i].found.is_some()).count();
        let Some(current) = self.selected().first().map(|&i| (self.rows[i].m.title.clone(), self.rows[i].m.is_audio())) else { self.ui.which = false; return };
        let (mut one, mut all, mut no, mut open) = (false, false, false, true);
        let look = Look { id: "which", icon: Icon::Bin, title: t("Supprimer des fichiers"), head: t("Que faut-il supprimer ?"), size: [760.0, 300.0], scroll: true };
        panel::window(ctx, look, &mut open, |ui| panel::strong(ui, &current.0), |ui| {
            ui.label(tf("La ligne surlignée est cochée, avec d'autres. Fichiers cochés présents sur le disque : {0}.", &[&count]));
            hint(ui, t("La fenêtre suivante montre ce qui sera supprimé, avant de valider."));
        }, |ui| {
            no = cancel_button(ui);
            all = theme::primary(ui, true, Icon::Bin, &tf("Les {0} fichiers cochés", &[&count])).clicked();
            one = theme::primary(ui, true, Icon::Bin, t(if current.1 { "Cet audio seulement" } else { "Cette vidéo seulement" })).clicked();
        });
        if !(one || all || no || !open) { return; }
        self.ui.which = false;
        if one { self.ui.cmds.push(crate::commands::Cmd::DeleteSel); }
        if all { self.ui.many_cmds.push(crate::commands::Cmd::DeleteSel); }
    }

    /// Sans bloquer l'application.
    pub(crate) fn check_update(&mut self, asked: bool) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        thread::spawn(move || { let _ = tx.send(Msg::Update(update::check(), asked)); ctx.request_repaint(); });
    }

    fn update_window(&mut self, ctx: &egui::Context) {
        let Some(release) = self.ui.update.clone() else { return };
        let (mut yes, mut no, mut open_flag) = (false, false, true);
        let idle = self.busy.is_none();
        let title = tf("Version {0}", &[&release.version]);
        let look = Look { id: "update", icon: Icon::Restart, title: &title, head: "", size: if release.notes.is_empty() { [620.0, 290.0] } else { [760.0, 480.0] }, scroll: true };
        panel::window(ctx, look, &mut open_flag, |ui| panel::note(ui, tf("Vous avez la {0}", &[&crate::VERSION])), |ui| {
            card(ui, if release.notes.is_empty() { t("Mise à jour disponible") } else { t("Nouveautés") }, |ui| {
                if release.notes.is_empty() { ui.label(tf("La version {0} est disponible (vous avez la {1}).", &[&release.version, &crate::VERSION])); }
                version_lines(ui, &release.notes);
            });
            hint(ui, t("L'application se ferme, puis se rouvre. Vos réglages ne changent pas."));
        }, |ui| {
            no = cancel_button(ui);
            yes = theme::primary(ui, idle, Icon::Restart, t("Installer et redémarrer")).clicked();
        });
        if !(yes || no || !open_flag) { return; }
        self.ui.update = None;
        if !yes { return; }
        self.status = t("Téléchargement de la mise à jour…").into();
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        thread::spawn(move || { let _ = tx.send(Msg::Updated(update::install(&release))); ctx.request_repaint(); });
    }

    fn feedback_window(&mut self, ctx: &egui::Context) {
        let Some((idea, text)) = self.ui.feedback.as_mut() else { return };
        let (mut github, mut close, mut open_flag) = (false, false, true);
        let ready = !text.trim().is_empty();
        let look = Look { id: "feedback", icon: Icon::Bug, title: t("Bug ou amélioration"), head: t("Que voulez-vous nous dire ?"), size: [820.0, 440.0], scroll: false };
        panel::window(ctx, look, &mut open_flag, |ui| {
            for (i, line) in ["Écrivez votre message.", "La page GitHub du projet s'ouvre, déjà remplie.", "Relisez, puis validez là-bas. Un compte GitHub est nécessaire."].into_iter().enumerate() { panel::step(ui, i + 1, t(line)); }
        }, |ui| {
            ui.columns(2, |cols| {
                if panel::option(&mut cols[0], Icon::Bug, t("Signaler un bug"), t("quelque chose ne marche pas"), !*idea) { *idea = false; }
                if panel::option(&mut cols[1], Icon::Star, t("Proposer une amélioration"), t("une idée pour l'appli"), *idea) { *idea = true; }
            });
            card(ui, t("Votre message"), |ui| {
                hint(ui, if *idea { t("Que voudriez-vous pouvoir faire ?") } else { t("Que faisiez-vous, et que s'est-il passé ?") });
                let height = (ui.available_height() - 16.0).max(60.0);
                egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(text).desired_width(f32::INFINITY).min_size(egui::vec2(0.0, height - 2.0)));
                });
            });
        }, |ui| {
            close = close_button(ui);
            github = theme::primary(ui, ready, Icon::Ext, t("Ouvrir sur GitHub")).clicked();
        });
        if github { actions::feedback(*idea, text); }
        if github || close || !open_flag { self.ui.feedback = None; }
    }

    fn journal_window(&mut self, ctx: &egui::Context) {
        let Some((files, all)) = self.ui.journal_delete.as_ref() else { return };
        let (mut yes, mut no, mut open_flag) = (false, false, true);
        let total: u64 = files.iter().map(|x| x.1).sum();
        let title = t(if *all { "Supprimer tous les journaux" } else { "Supprimer le journal actuel" });
        let look = Look { id: "journal_delete", icon: Icon::Trash, title, head: "", size: [700.0, 290.0], scroll: true };
        panel::window(ctx, look, &mut open_flag, |ui| panel::strong(ui, tf("{0} fichier(s), {1}", &[&files.len(), &small_size(total)])), |ui| {
            card(ui, t("Fichiers"), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, (p, size)) in files.iter().enumerate() { file_row(ui, i, &p.display().to_string(), *size); }
            });
            theme::danger_box(ui, |ui| { ui.add(egui::Label::new(theme::warning(ui, t("⚠ Impossible à annuler : ces fichiers sont effacés tout de suite, sans passer par la corbeille."))).wrap()); });
        }, |ui| {
            no = cancel_button(ui);
            yes = danger(ui, true, t("Supprimer définitivement"));
        });
        if !(yes || no || !open_flag) { return; }
        let Some((files, _)) = self.ui.journal_delete.take() else { return };
        if !yes { return; }
        let paths: Vec<PathBuf> = files.into_iter().map(|x| x.0).collect();
        let left = crate::journals::remove(&paths);
        self.ui.log.clear();
        self.ui.log_progress = false;
        self.status = if left == 0 { tf("{0} journal(aux) supprimé(s).", &[&paths.len()]) } else { tf("{0} fichier(s) n'ont pas pu être supprimés.", &[&left]) };
    }

    fn many_window(&mut self, ctx: &egui::Context) {
        let Some((files, mode, with_sound, with_docs)) = self.ui.many.as_mut() else { return };
        let (mut bin, mut forever, mut no, mut open_flag) = (false, false, false, true);
        let idle = self.busy.is_none();
        // La liste des fichiers (et leur taille) est calculée avant la fenêtre : les boutons en dépendent.
        let mut list = Vec::new();
        let beside = *mode != 2 && files.iter().any(|p| sound::siblings(p).any(|x| x != *p));
        let docs: usize = if *mode != 2 { files.iter().map(|p| actions::documents(p).len()).sum() } else { 0 };
        for p in files.iter() {
            if *mode != 2 { list.push(p.clone()); }
            if *mode != 2 && *with_docs { list.extend(actions::documents(p)); }
            if *mode != 2 && *with_sound { list.extend(sound::siblings(p).filter(|x| x != p)); }
            if *mode != 1 { list.extend(["srt", "vtt"].iter().map(|x| p.with_extension(x)).filter(|x| x.is_file())); }
        }
        let list: Vec<(String, u64)> = list.iter().map(|p| (name_of(p), p.metadata().map_or(0, |m| m.len()))).collect();
        let size: u64 = list.iter().map(|x| x.1).sum();
        let ready = idle && !list.is_empty();
        let gone = if *with_docs { docs } else { 0 };
        let look = Look { id: "many", icon: Icon::Bin, title: t("Supprimer des fichiers"), head: t("Que faut-il supprimer ?"), size: [880.0, 540.0], scroll: false };
        panel::window(ctx, look, &mut open_flag, |ui| {
            panel::figure(ui, list.len().to_string(), t("fichier(s)"));
            panel::figure(ui, size_text(size), t("au total"));
            panel::rule(ui);
            panel::note(ui, { let subs = list.iter().filter(|x| x.0.ends_with(".srt") || x.0.ends_with(".vtt")).count(); tf("{0} fichier(s) vidéo ou audio et {1} sous-titre(s)", &[&(list.len() - subs - gone), &subs]) });
            if gone > 0 { panel::note(ui, tf("{0} document(s)", &[&gone])); }
        }, |ui| {
            // La hauteur des explications change avec la langue : on garde celle de l'image précédente.
            let id = ui.id().with("help");
            let help = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(170.0);
            let height = (ui.available_height() - help - 96.0).max(60.0);
            card(ui, "", |ui| {
                panel::segments(ui, mode, &[(0, t("Fichiers et sous-titres")), (1, t("Fichiers seuls")), (2, t("Sous-titres seuls"))]);
                hint(ui, t("« Seuls » : les autres fichiers sont gardés."));
                if beside { theme::checkbox(ui, with_sound, t("Supprimer aussi l'audio des vidéos")); }
                if docs > 0 { theme::checkbox(ui, with_docs, tf("Supprimer aussi les documents Word et PDF ({0})", &[&docs])); }
                egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink([false, false]).show_rows(ui, 27.0, list.len(), |ui, range| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for i in range { file_row(ui, i, &list[i].0, list[i].1); }
                });
            });
            let used = ui.scope(delete_help).response.rect.height();
            ui.data_mut(|d| d.insert_temp(id, used));
        }, |ui| {
            no = cancel_button(ui);
            forever = danger(ui, ready, t("Supprimer définitivement"));
            bin = theme::primary(ui, ready, Icon::Bin, t("Mettre à la corbeille")).clicked();
        });
        if !(bin || forever || no || !open_flag) { return; }
        let Some((files, mode, with_sound, with_docs)) = self.ui.many.take() else { return };
        if !(bin || forever) { return; }
        let left = actions::delete(&files, mode != 2, mode != 2 && with_sound, mode != 1, mode != 2 && with_docs, forever, &self.s.dossier);
        self.status = if left == 0 { t("Fichiers supprimés.").into() } else { tf("{0} fichier(s) n'ont pas pu être supprimés.", &[&left]) };
        self.note(self.status.clone());
        self.untick_deleted();
        self.reread();
    }

    /// Ouverture des sous-titres et outil de conversion.
    fn subtitle_windows(&mut self, ctx: &egui::Context) {
        if let Some(file) = ctx.data(|d| d.get_temp::<PathBuf>(actions::edit_id())) {
            ctx.data_mut(|d| d.remove::<PathBuf>(actions::edit_id()));
            convert::edit(&self.s, &file);
        }
        if let Some(file) = ctx.data(|d| d.get_temp::<PathBuf>(actions::convert_id())) {
            ctx.data_mut(|d| d.remove::<PathBuf>(actions::convert_id()));
            self.ui.convert = Some((file.display().to_string(), true, true, String::new()));
        }
        let folder = self.s.dossier.clone();
        let Some((file, word, clean, message)) = self.ui.convert.as_mut() else { return };
        let (mut go, mut close, mut open_flag) = (false, false, true);
        let ready = Path::new(file.as_str()).is_file();
        let look = Look { id: "convert", icon: Icon::Swap, title: t("Convertir des sous-titres"), head: "", size: [860.0, 600.0], scroll: true };
        let s = &mut self.s;
        panel::window(ctx, look, &mut open_flag, |ui| panel::note(ui, t("Un fichier .srt ou .vtt devient un document.")), |ui| {
            card(ui, t("Fichier de sous-titres"), |ui| {
                // Le bouton d'abord, à droite : le champ prend la place qui reste, rien n'est coupé.
                theme::right_row(ui, |ui| {
                    if big(ui, true, Icon::Folder, t("Parcourir…")) {
                        let mut d = rfd::FileDialog::new().add_filter("srt, vtt", &["srt", "vtt"]);
                        let parent = Path::new(file.as_str()).parent().filter(|p| p.is_dir()).map_or(PathBuf::from(&folder), Path::to_path_buf);
                        if parent.is_dir() { d = d.set_directory(parent); }
                        if let Some(p) = d.pick_file() { *file = p.display().to_string(); message.clear(); }
                    }
                    ui.add(egui::TextEdit::singleline(file).desired_width(f32::INFINITY));
                });
            });
            ui.columns(2, |cols| {
                if panel::option(&mut cols[0], Icon::Doc, "Word (.docx)", "", *word) { *word = true; }
                if panel::option(&mut cols[1], Icon::Doc, "PDF", "", !*word) { *word = false; }
            });
            card(ui, t("Mise en page"), |ui| if models(ui, s) { message.clear(); });
            card(ui, "", |ui| theme::checkbox(ui, clean, t("Retirer les minutages")));
            if !message.is_empty() { ui.label(message.as_str()); }
        }, |ui| {
            close = close_button(ui);
            go = theme::primary(ui, ready, Icon::Swap, t("Convertir")).clicked();
        });
        let mut done = None;
        if go {
            match convert::convert(&self.s, Path::new(file.as_str()), *word, !*clean) {
                // Le document est créé et ouvert : la fenêtre se referme et la sélection est vidée (pas de second fichier par erreur).
                Ok((dest, ignored)) => {
                    open(&dest);
                    let mut m = tf("Document créé : {0}", &[&dest.display()]);
                    if ignored { m = format!("{m} {}", t("Le PDF n'a pas pu suivre la mise en page : il faut Word ou LibreOffice.")); }
                    done = Some(m);
                }
                Err(e) => *message = tf("Conversion impossible : {0}", &[&e]),
            }
        }
        let failed = go && done.is_none() && !message.is_empty();
        if failed { let m = message.clone(); self.note(m); }
        if let Some(m) = done { self.note(m.clone()); self.status = m; self.ui.convert = None; return; }
        if close || !open_flag { self.ui.convert = None; }
    }

    fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some(c) = &self.ui.confirm else { return };
        if c.jobs.iter().all(|j| j.script.is_some()) { return self.script_window(ctx); }
        let (mut yes, mut no) = (false, false);
        let mut open = true;
        let idle = self.busy.is_none();
        let look = Look { id: "confirm", icon: Icon::Download, title: t("Lancer le téléchargement ?"), head: "", size: [620.0, 260.0], scroll: true };
        panel::window(ctx, look, &mut open, |_| {}, |ui| {
            let mut tiles = vec![(c.jobs.len().to_string(), t("fichier(s)")), (size_text(c.size), t("au total"))];
            if let Some((free, _)) = c.space { tiles.push((size_text(free), t("libres sur le disque"))); }
            panel::tiles(ui, &tiles);
            let Some((free, total)) = c.space else { return };
            if c.size > free {
                theme::danger_box(ui, |ui| { ui.add(egui::Label::new(theme::warning(ui, t("ATTENTION : espace disque insuffisant."))).wrap()); });
                return;
            }
            card(ui, "", |ui| {
                let used = total.saturating_sub(free) + c.size;
                ui.add(egui::ProgressBar::new(used as f32 / total.max(1) as f32).desired_height(10.0).fill(theme::SKY));
                hint(ui, tf("Il restera {0} sur le disque après le téléchargement.", &[&size_text(free - c.size)]));
            });
        }, |ui| { no = cancel_button(ui); yes = theme::primary(ui, idle, Icon::Download, t("Télécharger")).clicked(); });
        no |= !open;
        if yes { if let Some(c) = self.ui.confirm.take() { self.run_jobs(c.jobs); } }
        if no { self.ui.confirm = None; self.status = t("Téléchargement non lancé.").into(); }
    }

    /// La confirmation de « Sous-titres seuls » : ce qui sera créé, et sa mise en page.
    fn script_window(&mut self, ctx: &egui::Context) {
        let Some(c) = &self.ui.confirm else { return };
        let (mut yes, mut no, mut open) = (false, false, true);
        let without = self.ui.without_subs;
        let s = &mut self.s;
        let before = (s.st_fichier, s.st_word, s.modele.clone(), s.modele_perso.clone());
        // Les vidéos pour lesquelles les cases cochées créent quelque chose.
        let count = |s: &crate::settings::Settings| c.jobs.iter().filter(|j| j.script.is_some_and(|h| (s.st_fichier && !h.sub) || (s.st_word && !h.word))).count();
        let ready = self.busy.is_none() && count(s) > 0 && !(s.st_word && s.modele == "perso" && !Path::new(&s.modele_perso).is_file());
        let look = Look { id: "confirm", icon: Icon::Download, title: t("Télécharger les sous-titres ?"), head: "", size: [660.0, 410.0], scroll: true };
        panel::window(ctx, look, &mut open, |_| {}, |ui| {
            let mut tiles = vec![(count(s).to_string(), t("vidéo(s) à traiter"))];
            if without > 0 { tiles.push((without.to_string(), t("vidéo(s) sans sous-titres"))); }
            panel::tiles(ui, &tiles);
            card(ui, t("Fichiers créés"), |ui| crate::settings_window::script_choices(ui, s));
            if without > 0 { hint(ui, t("Les vidéos sans sous-titres sur jw.org sont laissées et notées dans « Activité ».")); }
        }, |ui| { no = cancel_button(ui); yes = theme::primary(ui, ready, Icon::Download, t("Télécharger")).clicked(); });
        if before != (s.st_fichier, s.st_word, s.modele.clone(), s.modele_perso.clone()) { let _ = s.save(); }
        no |= !open;
        if yes { if let Some(c) = self.ui.confirm.take() { self.run_jobs(c.jobs); } }
        if no { self.ui.confirm = None; self.status = t("Téléchargement non lancé.").into(); }
    }

    fn news_windows(&mut self, ctx: &egui::Context) {
        if self.ui.ask_news {
            let (mut yes, mut no, mut never) = (false, false, false);
            let mut open = true;
            let look = Look { id: "news_ask", icon: Icon::Star, title: t("Nouveautés"), head: "", size: [600.0, 235.0], scroll: true };
            panel::window(ctx, look, &mut open, |ui| panel::note(ui, t("Au démarrage")), |ui| {
                ui.label(theme::bold(ui, t("Rechercher sur jw.org ?")).size(15.5));
                card(ui, "", |ui| for (icon, text) in [(Icon::Star, "Les nouvelles vidéos et audios des 30 derniers jours"), (Icon::Refresh, "Les mises à jour de vos fichiers")] {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                        crate::icons::disc(ui.painter(), r.center(), 9.0, icon, Kind::Normal, true);
                        ui.add(egui::Label::new(t(text)).wrap());
                    });
                });
            }, |ui| {
                no = big(ui, true, Icon::X, t("Non"));
                yes = theme::primary(ui, true, Icon::Check, t("Oui")).clicked();
                never = big(ui, true, Icon::Bell, t("Ne plus demander"));
            });
            no |= !open;
            if never { self.s.scan_demarrage = "jamais".into(); let _ = self.s.save(); }
            if yes || no || never { self.ui.ask_news = false; }
            if yes && self.busy.is_none() { self.start_news(true); }
        }
        let Some(news) = self.ui.news.as_mut() else { return };
        let (mut show, mut close) = (false, false);
        let mut open = true;
        let shown = news.shown(news.days, news.updated_only);
        let has_shown = !shown.is_empty();
        let (mut days, mut only) = (news.days, news.updated_only);
        let head = if shown.is_empty() { t("Rien de publié sur cette période.").to_string() } else if only { tf("{0} fichier(s) mis à jour sur cette période", &[&shown.len()]) } else { tf("{0} publication(s) sur cette période.", &[&shown.len()]).trim_end_matches('.').to_string() };
        let look = Look { id: "news_result", icon: Icon::Star, title: t("Nouveautés"), head: &head, size: [862.0, 556.0], scroll: false };
        panel::window(ctx, look, &mut open, |ui| {
            // Filtres, d'après la date de publication sur jw.org.
            ui.spacing_mut().item_spacing.y = 3.0;
            panel::group(ui, t("Depuis"));
            for (n, name) in [(1, "Dernier jour"), (7, "7 derniers jours"), (15, "15 derniers jours"), (30, "30 derniers jours")] {
                if panel::entry(ui, None, t(name), &news.shown(n, only).len().to_string(), days == n).clicked() { days = n; }
            }
            panel::rule(ui);
            panel::group(ui, t("Afficher"));
            for (value, icon, name) in [(false, Icon::Star, "Nouvelles"), (true, Icon::Refresh, "Mises à jour")] {
                if panel::entry(ui, Some(icon), t(name), &news.shown(days, value).len().to_string(), only == value).clicked() { only = value; }
            }
        }, |ui| {
            panel::tiles(ui, &[(news.since_visit.to_string(), t("depuis votre dernière visite")), (news.changed.to_string(), t("mises à jour dans votre dossier"))]);
            card(ui, "", |ui| {
                let height = (ui.available_height() - 52.0).max(80.0);
                ui.style_mut().interaction.selectable_labels = false;
                ui.spacing_mut().item_spacing.y = 0.0;
                theme::table(ui);
                // Largeurs fixes pour les dates, tout le reste au titre. Pas de colonnes réglables :
                // à la première image de la fenêtre, egui les réduirait à la largeur des en-têtes et les garderait ainsi.
                TableBuilder::new(ui).max_scroll_height(height).min_scrolled_height(height).striped(true)
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(Column::exact(88.0)).column(Column::exact(108.0)).column(Column::exact(62.0)).column(Column::remainder().clip(true))
                    .header(28.0, |mut header| {
                        for name in ["Publiée le", "Mise à jour le", "Type", "Titre et catégorie"] { header.col(|ui| { theme::header_cell(ui); ui.add(egui::Label::new(theme::bold(ui, t(name))).selectable(false)); }); }
                    }).body(|body| {
                        body.rows(42.0, shown.len(), |mut line| {
                            let (m, path) = &news.list[shown[line.index()]];
                            line.col(|ui| { if m.news_date().len() >= 10 { ui.label(api::fr_date(m.news_date())); } });
                            line.col(|ui| { if let Some(d) = m.updated() { ui.label(api::fr_date(&d)); } });
                            line.col(|ui| { ui.label(if m.is_audio() { t("Audio") } else { t("Vidéo") }); });
                            line.col(|ui| {
                                ui.vertical(|ui| {
                                    ui.add_space(3.0);
                                    ui.add(egui::Label::new(&m.title).truncate());
                                    let category = path.join(", ");
                                    let grey = egui::RichText::new(category).size(12.5).color(theme::tone(ui, theme::Tone::Muted));
                                    ui.add(egui::Label::new(grey).truncate());
                                });
                            });
                        });
                    });
            });
        }, |ui| { close = close_button(ui); show = theme::primary(ui, has_shown, Icon::Eye, t("Les afficher dans la liste")).clicked(); });
        (news.days, news.updated_only) = (days, only);
        close |= !open;
        if show {
            if let Some(news) = self.ui.news.take() {
                let list = shown.iter().map(|&i| news.list[i].clone()).collect::<Vec<_>>();
                let msg = tf("Nouveautés publiées sur jw.org : {0} fichier(s).", &[&list.len()]);
                self.show_list(list, msg, false);
            }
        }
        if close { self.ui.news = None; }
    }

    fn notice_window(&mut self, ctx: &egui::Context) {
        let Some(n) = &self.ui.notice else { return };
        let mut ok = false;
        let mut open = true;
        let look = Look { id: "notice", icon: n.icon, title: n.title, head: "", size: [520.0, 210.0], scroll: true };
        panel::window(ctx, look, &mut open, |_| {}, |ui| card(ui, n.head, |ui| { ui.add(egui::Label::new(&n.text).wrap()); }), |ui| ok = close_button(ui));
        if ok || !open { self.ui.notice = None; }
    }

    /// Après un changement de format : d'abord convertir ou non, puis effacer ou non l'ancien fichier.
    fn journal_convert_window(&mut self, ctx: &egui::Context) {
        let Some((old, new, step, message)) = self.ui.journal_convert.as_mut() else { return };
        let (mut yes, mut no, mut open_flag) = (false, false, true);
        let erase = *step;
        let (icon, title) = if erase { (Icon::Trash, t("Effacer l'ancien journal ?")) } else { (Icon::Swap, t("Convertir l'ancien journal ?")) };
        let look = Look { id: "journal_convert", icon, title, head: "", size: [640.0, if erase { 250.0 } else { 300.0 }], scroll: true };
        panel::window(ctx, look, &mut open_flag, |ui| panel::note(ui, tf("Question {0} sur 2", &[&(erase as usize + 1)])), |ui| {
            if erase {
                card(ui, "", |ui| {
                    if !message.is_empty() { theme::pill(ui, message.trim_end_matches('.'), Tone::Green, false); }
                    ui.label(name_of(old));
                    hint(ui, t("Il ne passera pas par la corbeille."));
                });
                return;
            }
            card(ui, t("Ancien"), |ui| { ui.label(name_of(old)); hint(ui, t("gardé pour l'instant")); });
            card(ui, t("Nouveau"), |ui| { ui.label(name_of(new)); });
        }, |ui| {
            if erase {
                no = big(ui, true, Icon::Save, t("Conserver"));
                yes = danger(ui, true, t("Effacer"));
            } else {
                no = big(ui, true, Icon::X, t("Non"));
                yes = theme::primary(ui, true, Icon::Swap, t("Oui, convertir")).clicked();
            }
        });
        // La croix et Échap arrêtent là : rien n'est effacé.
        if !open_flag { self.ui.journal_convert = None; return; }
        if !(yes || no) { return; }
        if erase {
            if yes && crate::journals::remove(std::slice::from_ref(old)) > 0 {
                let text = old.display().to_string();
                self.ui.notice(Icon::Info, t("Journal"), t("Suppression impossible"), text);
            }
            self.ui.journal_convert = None;
            return;
        }
        if yes {
            match crate::journals::convert(old, new) {
                Ok(n) => *message = tf("{0} ligne(s) converties.", &[&n]),
                Err(e) => {
                    self.ui.journal_convert = None;
                    self.ui.notice(Icon::Info, t("Journal"), t("Conversion impossible"), e.to_string());
                    return;
                }
            }
        }
        *step = true;
    }

    fn links_window(&mut self, ctx: &egui::Context) {
        let Some(text) = self.ui.links.as_mut() else { return };
        let (mut show, mut close) = (false, false);
        let mut open = true;
        let list = link_kinds(text);
        let found = open_links_count(text);
        let look = Look { id: "links", icon: Icon::Link, title: t("Télécharger un lien jw.org"), head: t("Collez vos liens ici"), size: [912.0, 540.0], scroll: false };
        panel::window(ctx, look, &mut open, |ui| {
            for (i, line) in ["Ouvrez une vidéo, un audio ou une catégorie sur jw.org.", "Cliquez sur « Partager », puis copiez le lien.", "Collez-le à droite, un lien par ligne."].into_iter().enumerate() { panel::step(ui, i + 1, t(line)); }
        }, |ui| {
            card(ui, t("Vos liens"), |ui| {
                egui::ScrollArea::vertical().id_salt("links_text").max_height(150.0).min_scrolled_height(150.0).auto_shrink([false, false]).show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(text).desired_width(f32::INFINITY).min_size(egui::vec2(0.0, 148.0)));
                });
            });
            card_with(ui, t("Liens reconnus"), &if list.is_empty() { String::new() } else { tf("{0} sur {1}", &[&found, &list.len().max(found)]) }, |ui| {
                let height = (ui.available_height() - 14.0).max(60.0);
                if list.is_empty() { hint(ui, t("Collez un ou plusieurs liens de vidéos, d'audios ou de catégories (un par ligne).")); }
                egui::ScrollArea::vertical().max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (i, (kind, key)) in list.iter().enumerate() {
                        let (name, tone, help) = match kind {
                            LinkKind::Video => ("Vidéo", Tone::Green, "1 fichier"),
                            LinkKind::Category => ("Catégorie", Tone::Green, "tout le contenu de la catégorie"),
                            LinkKind::Page => ("Page", Tone::Link, "le fichier sera cherché sur cette page"),
                            LinkKind::Unknown => ("Non reconnu", Tone::Red, "ne mène à aucun fichier"),
                        };
                        panel::stripe(ui, i, |ui| {
                            panel::cell(ui, 112.0, |ui| theme::pill(ui, t(name), tone, false));
                            let width = (ui.available_width() - 268.0).max(80.0);
                            panel::cell(ui, width, |ui| ui.add(egui::Label::new(key).truncate()));
                            hint(ui, t(help));
                        });
                    }
                });
            });
        }, |ui| { close = close_button(ui); show = theme::primary(ui, found > 0, Icon::Eye, t("Afficher")).clicked(); });
        close |= !open;
        if show && self.busy.is_none() { if let Some(t) = self.ui.links.take() { self.open_links(&t); } }
        if close { self.ui.links = None; }
    }

    fn export_window(&mut self, ctx: &egui::Context) {
        let Some((mut source, mut filter, mut retired, mut unknown)) = self.ui.export else { return };
        let (mut go, mut close) = (false, false);
        let mut open = true;
        let shown = self.rows.len();
        let s = &mut self.s;
        // Le résumé du panneau : ce qui va être créé avec les choix affichés.
        let pdf = s.export_format != "xlsx";
        let what = match source {
            Source::Shown => tf("Les fichiers affichés dans la liste ({0})", &[&shown]), Source::Checked => t("Les fichiers cochés").into(), Source::All => t("Tout le catalogue jw.org").into(),
            Source::Folder => t("Les fichiers présents dans le dossier racine").into(), Source::Orphans => t("Les fichiers retirés de jw.org ou non reconnus").into(),
        };
        let grouped = s.export_groupe;
        let folder = if s.export_dossier.trim().is_empty() { s.dossier.clone() } else { s.export_dossier.clone() };
        let opens = s.ouvrir_export;
        let look = Look { id: "export", icon: Icon::Upload, title: t("Exporter une liste"), head: t("Vos choix"), size: [912.0, 580.0], scroll: true };
        panel::window(ctx, look, &mut open, |ui| {
            panel::note(ui, t("Vous allez créer"));
            panel::strong(ui, if pdf { t("un fichier PDF") } else { t("un fichier Excel") });
            panel::note(ui, what);
            if grouped { panel::note(ui, t("Groupées par catégorie")); }
            panel::rule(ui);
            panel::note(ui, t("Dans ce dossier"));
            panel::strong(ui, fold(&folder));
            if opens { panel::note(ui, t("Il s'ouvrira tout seul.")); }
        }, |ui| {
            ui.columns(2, |cols| {
                card(&mut cols[0], t("Quels fichiers ?"), |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    ui.radio_value(&mut source, Source::Shown, tf("Les fichiers affichés dans la liste ({0})", &[&shown]));
                    ui.radio_value(&mut source, Source::Checked, t("Les fichiers cochés"));
                    ui.radio_value(&mut source, Source::All, t("Tout le catalogue jw.org"));
                    ui.radio_value(&mut source, Source::Folder, t("Les fichiers présents dans le dossier racine"));
                    ui.radio_value(&mut source, Source::Orphans, t("Les fichiers retirés de jw.org ou non reconnus"));
                    ui.add_enabled_ui(source == Source::Orphans, |ui| ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        theme::checkbox(ui, &mut retired, t("Retirées"));
                        theme::checkbox(ui, &mut unknown, t("Non reconnues"));
                    }));
                    ui.add_space(2.0);
                    ui.label(theme::bold(ui, t("Garder")));
                    ui.add_enabled_ui(!matches!(source, Source::Folder | Source::Orphans), |ui| {
                        panel::segments(ui, &mut filter, &[(Filter::All, t("Toutes")), (Filter::Present, t("Présentes")), (Filter::Todo, t("À télécharger"))]);
                    });
                });
                card(&mut cols[1], t("Format"), |ui| {
                    ui.columns(2, |cols| {
                        if panel::option(&mut cols[0], Icon::Doc, "PDF", "", pdf) { s.export_format = "pdf".into(); }
                        if panel::option(&mut cols[1], Icon::Log, "Excel", "", !pdf) { s.export_format = "xlsx".into(); }
                    });
                    theme::checkbox(ui, &mut s.export_groupe, t("Grouper par catégorie"));
                });
                card(&mut cols[1], t("Contenu du PDF"), |ui| ui.add_enabled_ui(pdf, |ui| {
                    ui.horizontal(|ui| {
                        theme::checkbox(ui, &mut s.pdf_titre, t("Titre"));
                        ui.add(egui::TextEdit::singleline(&mut s.pdf_titre_texte).desired_width(f32::INFINITY));
                    });
                    ui.horizontal_wrapped(|ui| {
                        theme::checkbox(ui, &mut s.pdf_date, t("Date"));
                        theme::checkbox(ui, &mut s.pdf_racine, t("Dossier racine"));
                        theme::checkbox(ui, &mut s.pdf_resume, t("Résumé"));
                        theme::checkbox(ui, &mut s.pdf_sommaire, t("Sommaire"));
                    });
                }));
            });
            card_with(ui, t("Dossier des exports"), t("par défaut, le dossier racine"), |ui| {
                theme::right_row(ui, |ui| {
                    let mut dir = folder.clone();
                    if big(ui, true, Icon::Folder, t("Parcourir…")) { browse(&mut dir, t("Dossier des exports")); s.export_dossier = dir.clone(); }
                    if ui.add(egui::TextEdit::singleline(&mut dir).desired_width(f32::INFINITY)).changed() { s.export_dossier = dir; }
                    if s.export_dossier == s.dossier { s.export_dossier.clear(); }
                });
                theme::checkbox(ui, &mut s.ouvrir_export, t("Ouvrir le fichier après l'export"));
            });
        }, |ui| { close = close_button(ui); go = theme::primary(ui, true, Icon::Upload, t("Exporter")).clicked(); });
        close |= !open;
        self.ui.export = Some((source, filter, retired, unknown));
        if go && self.busy.is_none() { self.ui.export = None; let _ = self.s.save(); self.start_export(source, filter, retired, unknown); }
        if close { self.ui.export = None; }
    }
}

/// Un fichier et sa taille, dans une liste.
fn file_row(ui: &mut egui::Ui, i: usize, name: &str, size: u64) {
    panel::stripe(ui, i, |ui| {
        let width = (ui.available_width() - 80.0).max(80.0);
        panel::cell(ui, width, |ui| ui.add(egui::Label::new(name).truncate()));
        hint(ui, small_size(size));
    });
}

/// Couleurs et titres de la fenêtre des propositions.
fn kind_look(kind: &str) -> (Tone, Icon, usize) {
    match kind {
        "Mise à jour" => (Tone::Orange, Icon::Download, 1),
        "Abîmée" | "Incomplète" => (Tone::Red, Icon::Download, 1),
        "Retirée de jw.org" => (Tone::Red, Icon::X, 2),
        "Non reconnue" => (Tone::Muted, Icon::Info, 2),
        "Conflit" => (Tone::Red, Icon::Info, 0),
        "Renommer" | "Renommer et déplacer" => (Tone::Link, Icon::Pencil, 0),
        "Sous-titres" => (Tone::Link, Icon::Cc, 0),
        "Doublon" => (Tone::Muted, Icon::Copy, 0),
        _ => (Tone::Link, Icon::Folder, 0),
    }
}
const GROUPS: [&str; 3] = ["Noms et dossiers à corriger", "À télécharger à nouveau", "Retirées ou non reconnues"];
const ROW: f32 = 44.0;
const HEAD: f32 = 38.0;

impl App {
    fn report_window(&mut self, ctx: &egui::Context) {
        if !self.ui.report_open { return; }
        let Some(report) = self.report.as_mut() else { self.ui.report_open = false; return };
        let (mut apply, mut close, mut edit) = (false, false, None);
        let busy = self.busy.is_some();
        let mut open = true;
        let mut kinds: Vec<(&'static str, usize)> = Vec::new();
        for r in &report.rows { match kinds.iter_mut().find(|k| k.0 == r.kind) { Some(k) => k.1 += 1, None => kinds.push((r.kind, 1)) } }
        kinds.sort_by_key(|k| kind_look(k.0).2);
        // Un type choisi à gauche et qui n'existe plus : tout est affiché.
        let mut only = self.ui.report_kind.filter(|k| kinds.iter().any(|x| x.0 == *k));
        let shown = only;
        let total = report.rows.len();
        let checked = report.rows.iter().filter(|r| r.checked && r.actionable).count();
        let summary = report.summary.lines().next().unwrap_or_default().trim_end_matches(", dont :").to_string();
        let head = tf("{0} proposition(s)", &[&shown.map_or(total, |k| kinds.iter().find(|x| x.0 == k).map_or(0, |x| x.1))]);
        let look = Look { id: "report", icon: Icon::Search, title: t(report.title), head: &head, size: [912.0, 606.0], scroll: false };
        panel::window(ctx, look, &mut open, |ui| {
            panel::note(ui, summary);
            panel::note(ui, t("Rien n'est supprimé."));
            panel::rule(ui);
            ui.spacing_mut().item_spacing.y = 3.0;
            if panel::entry(ui, Some(Icon::Clip), t("Tout"), &total.to_string(), only.is_none()).clicked() { only = None; }
            for (kind, n) in &kinds {
                if panel::entry(ui, Some(kind_look(kind).1), t(kind), &n.to_string(), only == Some(*kind)).clicked() { only = Some(*kind); }
            }
        }, |ui| edit = proposals(ui, report, shown), |ui| {
            close = close_button(ui);
            apply = theme::primary(ui, !busy && checked > 0, Icon::Applied, tf("Appliquer les lignes cochées ({0})", &[&checked])).clicked();
            foot(ui, &tf("{0} cochée(s) sur {1}", &[&checked, &total]));
        });
        self.ui.report_kind = only;
        close |= !open;
        if let Some(i) = edit {
            let stem = report.rows[i].src.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            self.ui.title = Some((i, stem, String::new()));
        }
        if let Some((i, title, sub)) = self.ui.title.as_mut() {
            let (mut ok, mut cancel) = (false, false);
            let mut open = true;
            let s = &self.s;
            // Le chemin que prendra ce fichier, avec ce qui est tapé.
            let dest = report.rows.get(*i).and_then(|r| {
                let (folder, code) = r.orphan.as_ref()?;
                let dir: PathBuf = sub.split(['\\', '/']).map(|x| crate::names::safe_name(x, &s.regles)).filter(|x| !x.is_empty()).collect();
                let ext = r.src.extension().unwrap_or_default().to_string_lossy().into_owned();
                Some(analyse::orphan_dest(&report.root, folder, &dir, title, code, &ext, s))
            });
            let file = report.rows.get(*i).map(|r| name_of(&r.src)).unwrap_or_default();
            let ready = !title.trim().is_empty();
            let look = Look { id: "video_title", icon: Icon::Pencil, title: t("Titre du fichier"), head: "", size: [640.0, 300.0], scroll: true };
            panel::window(ctx, look, &mut open, |ui| {
                panel::note(ui, t("Fichier"));
                panel::strong(ui, fold(&file));
            }, |ui| {
                card(ui, t("Titre"), |ui| ui.add(egui::TextEdit::singleline(title).desired_width(f32::INFINITY)));
                card_with(ui, t("Sous-dossier"), t("facultatif, niveaux séparés par « \\ »"), |ui| {
                    ui.add(egui::TextEdit::singleline(sub).desired_width(f32::INFINITY));
                    if let Some(d) = &dest { hint(ui, format!("→ {}", d.strip_prefix(&report.root).unwrap_or(d).display())); }
                });
            }, |ui| { cancel = cancel_button(ui); ok = theme::primary(ui, ready, Icon::Check, "OK").clicked(); });
            cancel |= !open;
            if ok {
                if let (Some(r), Some(dest)) = (report.rows.get_mut(*i), dest) { r.dest = dest; r.checked = true; }
            }
            if ok || cancel { self.ui.title = None; }
        }
        let mut jobs = Vec::new();
        if apply {
            let (msg, j) = analyse::apply(report, &self.s.langue);
            self.note(msg.clone());
            self.status = msg;
            jobs = j;
            self.index = present::scan(&self.s.dossier);
            self.refresh();
        }
        if apply { self.report = None; }
        if apply || close { self.ui.report_open = false; self.ui.title = None; self.ui.report_kind = None; }
        if !jobs.is_empty() { self.run_jobs(jobs); }
    }
}

/// Les propositions, une carte par groupe. Seules les lignes visibles sont dessinées : il peut y en avoir des milliers.
/// Renvoie la ligne dont on veut modifier le titre.
fn proposals(ui: &mut egui::Ui, report: &mut analyse::Report, only: Option<&'static str>) -> Option<usize> {
    let mut edit = None;
    let root = report.root.clone();
    let short = |p: &Path| p.strip_prefix(&root).unwrap_or(p).display().to_string();
    let mut groups: Vec<Vec<usize>> = vec![Vec::new(); GROUPS.len()];
    for (i, r) in report.rows.iter().enumerate() { if only.map_or(true, |k| r.kind == k) { groups[kind_look(r.kind).2].push(i); } }
    let height = |n: usize| if n == 0 { 0.0 } else { HEAD + n as f32 * ROW + 20.0 };
    let total: f32 = groups.iter().map(|g| height(g.len())).sum();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show_viewport(ui, |ui, view| {
        ui.set_height(total);
        let area = ui.max_rect();
        let mut top = 0.0;
        for (list, name) in groups.iter().zip(GROUPS).filter(|g| !g.0.is_empty()) {
            let start = top;
            top += height(list.len());
            if top < view.top() || start > view.bottom() { continue; }
            let frame = egui::Rect::from_min_size(area.min + egui::vec2(1.0, start + 1.0), egui::vec2(area.width() - 2.0, height(list.len()) - 11.0));
            panel::card_back(ui, frame);
            let inner = frame.shrink2(egui::vec2(14.0, 6.0));
            if start + HEAD > view.top() {
                let line = egui::Rect::from_min_size(inner.min, egui::vec2(inner.width(), HEAD - 6.0));
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(line).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                    ui.add_space(8.0);
                    let can = list.iter().any(|&i| report.rows[i].actionable);
                    let mut all = can && list.iter().all(|&i| report.rows[i].checked || !report.rows[i].actionable);
                    if ui.add_enabled_ui(can, |ui| theme::checkbox(ui, &mut all, "").on_hover_text(t("Cocher ou décocher tout le groupe"))).inner.changed() {
                        for &i in list { if report.rows[i].actionable { report.rows[i].checked = all; } }
                    }
                    ui.label(theme::bold(ui, t(name)).size(14.5));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.add_space(8.0); hint(ui, list.len().to_string()); });
                });
            }
            let first = (((view.top() - start - HEAD) / ROW).floor().max(0.0) as usize).min(list.len());
            let last = (((view.bottom() - start - HEAD) / ROW).ceil().max(0.0) as usize).min(list.len());
            for k in first..last {
                let i = list[k];
                let r = &mut report.rows[i];
                let rect = egui::Rect::from_min_size(inner.min + egui::vec2(0.0, HEAD - 6.0 + k as f32 * ROW), egui::vec2(inner.width(), ROW));
                if k % 2 == 1 { ui.painter().rect_filled(rect, 4.0, ui.visuals().faint_bg_color); }
                // Une seule bulle par ligne : la raison, puis les chemins en entier (les textes coupés n'ont pas la leur).
                ui.interact(rect, ui.id().with(("why", i)), egui::Sense::hover()).on_hover_ui(|ui| {
                    ui.set_max_width(520.0);
                    ui.add(egui::Label::new(theme::bold(ui, &r.why)).wrap());
                    let new = (!r.dest.as_os_str().is_empty() && r.dest != r.src).then_some(&r.dest);
                    for (name, path) in [("Actuel", Some(&r.src)), ("Nouveau", new)] {
                        let Some(path) = path else { continue };
                        ui.add_space(3.0);
                        hint(ui, t(name));
                        ui.add(egui::Label::new(short(path)).wrap());
                    }
                });
                ui.allocate_new_ui(egui::UiBuilder::new().id_salt(("row", i)).max_rect(rect.shrink2(egui::vec2(8.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                    ui.add_enabled_ui(r.actionable, |ui| theme::checkbox(ui, &mut r.checked, ""));
                    panel::cell(ui, 148.0, |ui| theme::pill(ui, t(r.kind), kind_look(r.kind).0, false));
                    let button = if r.orphan.is_some() { 150.0 } else { 0.0 };
                    let width = (ui.available_width() - button).max(80.0);
                    ui.allocate_ui_with_layout(egui::vec2(width, 38.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.style_mut().interaction.selectable_labels = false;
                        ui.add_space(2.0);
                        cut(ui, short(&r.src), 12.5, theme::tone(ui, Tone::Muted));
                        let after = if r.job.as_ref().map_or(false, |j| !j.subs_only) { t("nouvelle version à télécharger").to_string() }
                            else if r.dest.as_os_str().is_empty() || r.dest == r.src { r.why.lines().next().unwrap_or_default().to_string() } else { short(&r.dest) };
                        cut(ui, format!("→ {after}"), egui::TextStyle::Body.resolve(ui.style()).size, ui.visuals().text_color());
                    });
                    if r.orphan.is_some() && theme::small_button(ui, true, Icon::Pencil, t("Modifier le titre…")).clicked() { edit = Some(i); }
                });
            }
        }
    });
    edit
}

/// Une ligne coupée, sans bulle à elle (un `Label` coupé affiche la sienne, par-dessus celle de la ligne).
fn cut(ui: &mut egui::Ui, text: String, size: f32, color: egui::Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text, egui::FontId::proportional(size), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(ui.available_width());
    let galley = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    ui.painter().galley(rect.min, galley, color);
}

#[cfg(test)]
mod tests {
    #[test]
    fn history() {
        let v = super::versions();
        assert!(v.len() > 10 && v.iter().all(|x| !x.2.is_empty()));
        assert_eq!(v.iter().filter(|x| !x.0.starts_with('4') && !x.1.is_empty()).count(), 18);
        assert_eq!(v.last().map(|x| x.0), Some("1.0.0"));
        assert_eq!(v[0].0, crate::VERSION);
    }
    #[test]
    fn quality() {
        assert_eq!(super::quality_of("Titre (T-famv_F_01_r720P)").as_deref(), Some("720p"));
        assert_eq!(super::quality_of("Titre"), None);
    }
}
