//! Menu du clic droit sur une vidéo, et dossiers « à part » (retirées, doublons…).
use crate::i18n::{t};
use crate::{convert, analyse, api::Media, extras, settings::Settings};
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

/// Signalement d'un bug ou demande d'amélioration, par e-mail ou sur GitHub.
pub fn feedback(idea: bool, text: &str, mail: bool) {
    let subject = format!("{} {} : {}", crate::APP_NAME, crate::VERSION, if idea { "amélioration" } else { "bug" });
    // Les adresses trop longues sont refusées par Windows.
    let body = encode(&text.chars().take(1500).collect::<String>());
    if mail { launch(&format!("mailto:redacted@example.invalid?subject={}&body={body}", encode(&subject))); }
    else { launch(&format!("https://github.com/tst-jw/jw-video-downloader/issues/new?title={}&body={body}", encode(&subject))); }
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

/// Entrée de menu : icône, espace, texte.
fn entry(ui: &mut egui::Ui, icon: &str, text: &'static str) -> bool {
    let hit = ui.button(format!("{icon}    {}", t(text))).clicked();
    if hit { ui.close_menu(); }
    hit
}

pub fn video_menu(ui: &mut egui::Ui, lang: &str, m: &Media, file: Option<&Path>) {
    ui.set_min_width(300.0);
    ui.spacing_mut().button_padding = egui::vec2(12.0, 7.0);
    let url = link(lang, &m.key);
    let library = library_link(lang, &m.key);
    if entry(ui, "📖", "Ouvrir dans JW Library") { launch(&format!("jwlibrary:///finder?srcid=jwlshare&wtlocale={lang}&lank={}", m.key)); }
    if entry(ui, "📋", "Copier le lien JW Library") { ui.output_mut(|o| o.copied_text = library.clone()); }
    if entry(ui, "🌐", "Ouvrir sur jw.org") { ui.ctx().open_url(egui::OpenUrl::new_tab(url.clone())); }
    if entry(ui, "🔗", "Copier le lien jw.org") { ui.output_mut(|o| o.copied_text = url.clone()); }
    ui.separator();
    if entry(ui, "✉", "Envoyer le lien par e-mail") { launch(&format!("mailto:?subject={}&body={}", encode(&m.title), encode(&library))); }
    if entry(ui, "🗑", "Supprimer les fichiers cochés…") { ui.ctx().data_mut(|d| d.insert_temp(many_id(), true)); }
    ui.separator();
    match file {
        Some(p) => file_menu(ui, p),
        None => { ui.add_enabled_ui(false, |ui| file_entries(ui, Path::new(""))); }
    }
}

fn file_entries(ui: &mut egui::Ui, p: &Path) {
    if entry(ui, "▶", "Ouvrir la vidéo") { extras::open(p); }
    let subtitle = convert::subtitle_of(p);
    ui.add_enabled_ui(subtitle.is_some(), |ui| {
        if entry(ui, "📝", "Ouvrir les sous-titres") { ui.ctx().data_mut(|d| d.insert_temp(edit_id(), subtitle.clone().unwrap_or_default())); }
        if entry(ui, "🔄", "Convertir les sous-titres…") { ui.ctx().data_mut(|d| d.insert_temp(convert_id(), subtitle.clone().unwrap_or_default())); }
    });
    if entry(ui, "📄", "Copier le fichier (pour l'envoyer)") { copy_file(p); }
    if entry(ui, "📁", "Afficher le fichier dans le dossier") { show_file(p); }
    ui.separator();
    // La confirmation est demandée par la fenêtre principale.
    if entry(ui, "🗑", "Supprimer du dossier racine…") { ui.ctx().data_mut(|d| d.insert_temp(delete_id(), p.to_path_buf())); }
}

/// Clic droit sur un fichier (aussi les vidéos « à part »).
pub fn file_menu(ui: &mut egui::Ui, p: &Path) {
    ui.set_min_width(300.0);
    ui.spacing_mut().button_padding = egui::vec2(12.0, 7.0);
    file_entries(ui, p);
}

/// Demande de suppression faite depuis un menu.
pub fn delete_id() -> egui::Id { egui::Id::new("delete_request") }
pub fn many_id() -> egui::Id { egui::Id::new("delete_many_request") }
pub fn edit_id() -> egui::Id { egui::Id::new("edit_request") }
pub fn convert_id() -> egui::Id { egui::Id::new("convert_request") }

/// Le dossier est synchronisé ou en réseau : Windows n'y garde rien dans sa corbeille.
fn synced(p: &Path) -> bool {
    let p = p.to_string_lossy().to_lowercase();
    p.starts_with("\\\\") || ["\\box\\", "onedrive", "dropbox", "google drive", "mon drive"].iter().any(|x| p.contains(x))
}

/// Les fichiers d'un dossier synchronisé ne vont pas dans la corbeille de Windows : ils passent par
/// ce dossier local (un par langue). « Restaurer » les y remet, et `restored` les rapporte.
fn stage_dir() -> Option<std::path::PathBuf> { dirs::data_local_dir().map(|d| d.join("JW-Video-Downloader").join("Restauration")) }

/// Déplace, même d'un disque à l'autre.
fn move_file(from: &Path, to: &Path) -> bool {
    std::fs::rename(from, to).is_ok() || (std::fs::copy(from, to).is_ok() && std::fs::remove_file(from).is_ok())
}

/// Rapporte les fichiers restaurés depuis la corbeille dans « _Restaurés après suppression »
/// du dossier de leur langue, sans rien écraser.
pub fn restored(root: &str) -> usize {
    let root = std::path::PathBuf::from(root.trim());
    let Some(stage) = stage_dir() else { return 0 };
    if !root.is_dir() { return 0; }
    let mut count = 0;
    for lang in std::fs::read_dir(&stage).into_iter().flatten().flatten() {
        for file in std::fs::read_dir(lang.path()).into_iter().flatten().flatten() {
            let mut base = root.clone();
            if lang.file_name() != "_" { base.push(lang.file_name()); }
            let dir = base.join(analyse::RESTORED);
            if std::fs::create_dir_all(&dir).is_err() { continue; }
            let name = file.file_name().to_string_lossy().into_owned();
            let (mut dest, mut n) = (dir.join(&name), 2);
            while dest.exists() { dest = dir.join(format!("{n} - {name}")); n += 1; }
            if move_file(&file.path(), &dest) { count += 1; }
        }
        let _ = std::fs::remove_dir(lang.path());
    }
    count
}

/// Met des fichiers à la corbeille de Windows.
fn to_bin(files: &[std::path::PathBuf], root: &Path) {
    let stage = stage_dir();
    let files: Vec<String> = files.iter().map(|f| {
        if let (true, Some(stage), Some(name)) = (synced(f), stage.as_ref(), f.file_name()) {
            // Le premier dossier sous la racine est celui de la langue.
            let mut parts = f.strip_prefix(root).unwrap_or(Path::new("")).components();
            let lang = match (parts.next(), parts.next()) { (Some(l), Some(_)) => l.as_os_str().to_owned(), _ => "_".into() };
            let dir = stage.join(lang);
            let staged = dir.join(name);
            if std::fs::create_dir_all(&dir).is_ok() && !staged.exists() && move_file(f, &staged) { return staged.display().to_string(); }
        }
        f.display().to_string()
    }).collect();
    // Par paquets : une variable d'environnement a une taille limitée.
    for group in files.chunks(40) {
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-Command", "Add-Type -AssemblyName Microsoft.VisualBasic; $env:JW_FILES -split '\\|' | ForEach-Object { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($_,'OnlyErrorDialogs','SendToRecycleBin') }"]).env("JW_FILES", group.join("|"));
        #[cfg(windows)]
        { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
        let _ = c.status();
    }
    // Ne réussit que pour les dossiers vides.
    for d in stage.iter().flat_map(|s| std::fs::read_dir(s).into_iter().flatten().flatten()) { let _ = std::fs::remove_dir(d.path()); }
}

/// Supprime les vidéos, leurs sous-titres, ou les deux : à la corbeille ou définitivement.
/// Rend le nombre de fichiers restés en place.
pub fn delete(videos: &[std::path::PathBuf], video: bool, subtitles: bool, forever: bool, root: &str) -> usize {
    let mut files = Vec::new();
    for p in videos {
        if video { files.push(p.clone()); }
        if subtitles { files.extend(["srt", "vtt"].iter().map(|x| p.with_extension(x))); }
    }
    files.retain(|f| f.is_file());
    if forever { for f in &files { let _ = std::fs::remove_file(f); } } else { to_bin(&files, Path::new(root.trim())); }
    files.iter().filter(|f| f.is_file()).count()
}

/// Contenu des dossiers « _ » de la racine.
pub fn aside(s: &Settings) -> Vec<(&'static str, Vec<PathBuf>)> {
    let root = PathBuf::from(s.dossier.trim());
    if s.dossier.trim().is_empty() { return Vec::new(); }
    [("Retirées de jw.org", analyse::RETIRED), ("Anciennes versions (remplacées)", analyse::REPLACED), ("Doublons", "_Doublons"), ("Non reconnues", "_Non reconnues")]
        .into_iter().map(|(name, dir)| {
            let dirs = if dir == analyse::RETIRED || dir == analyse::REPLACED { analyse::lang_dirs(&root, dir) } else { vec![root.join(dir)] };
            (name, dirs.iter().flat_map(|d| analyse::videos(d).0).map(|x| x.0).collect::<Vec<_>>())
        })
        .filter(|x| !x.1.is_empty()).collect()
}
