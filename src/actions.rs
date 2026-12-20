//! Menu du clic droit sur une vidéo, et dossiers « à part » (retirées, doublons…).
use crate::i18n::{t};
use crate::{analyse, api::Media, extras, settings::Settings};
use eframe::egui;
use std::{path::{Path, PathBuf}, process::Command};

pub fn link(lang: &str, key: &str) -> String { format!("https://www.jw.org/finder?wtlocale={lang}&lank={key}&srcid=share") }

/// Lien qui ouvre la vidéo dans JW Library.
fn library_link(lang: &str, key: &str) -> String { format!("https://www.jw.org/finder?srcid=jwlshare&wtlocale={lang}&lank={key}") }

/// Confie l'adresse à Windows (mailto:, jwlibrary:) : le navigateur ne les traite pas toujours.
fn launch(url: &str) { let _ = Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn(); }

fn encode(t: &str) -> String {
    t.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Copie le fichier lui-même dans le presse-papiers (à coller dans un mail ou une messagerie).
fn copy_file(p: &Path) {
    let mut c = Command::new("powershell");
    c.args(["-NoProfile", "-Command", "Set-Clipboard -LiteralPath $env:JW_FILE"]).env("JW_FILE", p);
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
    let _ = c.spawn();
}

fn show_file(p: &Path) {
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; let _ = Command::new("explorer").raw_arg(format!("/select,\"{}\"", p.display())).spawn(); }
    #[cfg(not(windows))]
    let _ = p;
}

pub fn video_menu(ui: &mut egui::Ui, lang: &str, m: &Media, file: Option<&Path>) {
    ui.set_min_width(300.0);
    ui.spacing_mut().button_padding = egui::vec2(12.0, 7.0);
    let url = link(lang, &m.key);
    if ui.button(t("Copier le lien jw.org")).clicked() { ui.output_mut(|o| o.copied_text = url.clone()); ui.close_menu(); }
    let library = library_link(lang, &m.key);
    if ui.button(t("Copier le lien JW Library")).clicked() { ui.output_mut(|o| o.copied_text = library.clone()); ui.close_menu(); }
    if ui.button(t("Ouvrir dans JW Library")).clicked() {
        launch(&format!("jwlibrary:///finder?srcid=jwlshare&wtlocale={lang}&lank={}", m.key));
        ui.close_menu();
    }
    if ui.button(t("Envoyer le lien par e-mail")).clicked() {
        launch(&format!("mailto:?subject={}&body={}", encode(&m.title), encode(&library)));
        ui.close_menu();
    }
    if ui.button(t("Ouvrir sur jw.org")).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(url.clone())); ui.close_menu(); }
    ui.separator();
    ui.add_enabled_ui(file.is_some(), |ui| {
        if ui.button(t("Ouvrir la vidéo")).clicked() { if let Some(p) = file { extras::open(p); } ui.close_menu(); }
        if ui.button(t("Copier le fichier (pour l'envoyer)")).clicked() { if let Some(p) = file { copy_file(p); } ui.close_menu(); }
        if ui.button(t("Afficher le fichier dans le dossier")).clicked() { if let Some(p) = file { show_file(p); } ui.close_menu(); }
    });
}

/// Clic droit sur une vidéo « à part ».
pub fn file_menu(ui: &mut egui::Ui, p: &Path) {
    ui.set_min_width(280.0);
    ui.spacing_mut().button_padding = egui::vec2(12.0, 7.0);
    if ui.button(t("Ouvrir la vidéo")).clicked() { extras::open(p); ui.close_menu(); }
    if ui.button(t("Copier le fichier (pour l'envoyer)")).clicked() { copy_file(p); ui.close_menu(); }
    if ui.button(t("Afficher le fichier dans le dossier")).clicked() { show_file(p); ui.close_menu(); }
}

/// Contenu des dossiers « _ » de la racine.
pub fn aside(s: &Settings) -> Vec<(&'static str, Vec<PathBuf>)> {
    let root = PathBuf::from(s.dossier.trim());
    if s.dossier.trim().is_empty() { return Vec::new(); }
    [("Retirées de jw.org", analyse::RETIRED), ("Anciennes versions (remplacées)", analyse::REPLACED), ("Doublons", "_Doublons"), ("Non reconnues", "_Non reconnues")]
        .into_iter().map(|(name, dir)| {
            let dirs = if dir == analyse::RETIRED { analyse::retired_dirs(&root) } else { vec![root.join(dir)] };
            (name, dirs.iter().flat_map(|d| analyse::videos(d).0).map(|x| x.0).collect::<Vec<_>>())
        })
        .filter(|x| !x.1.is_empty()).collect()
}
