//! Menu du clic droit sur une vidéo, et dossiers « à part » (retirées, doublons…).
use crate::api::Media;
use crate::i18n::t;
use crate::icons::{Icon, Kind};
use crate::{convert, analyse, extras, settings::Settings, sound, theme};
use eframe::egui;
use std::path::{Path, PathBuf};

pub fn link(lang: &str, m: &Media) -> Option<String> { m.finder().map(|q| format!("https://www.jw.org/finder?wtlocale={lang}&{q}&srcid=share")) }

/// Lien qui ouvre la vidéo dans JW Library.
pub fn library_link(lang: &str, m: &Media) -> Option<String> { m.finder().map(|q| format!("https://www.jw.org/finder?srcid=jwlshare&wtlocale={lang}&{q}")) }

/// La même page, ouverte directement dans JW Library.
pub fn library_app(lang: &str, m: &Media) -> Option<String> { m.finder().map(|q| format!("jwlibrary:///finder?srcid=jwlshare&wtlocale={lang}&{q}")) }

/// Confie l'adresse à Windows (mailto:, jwlibrary:) : le navigateur ne les traite pas toujours.
pub fn launch(url: &str) { crate::win::open_url(url); }

pub fn encode(t: &str) -> String {
    t.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Signalement d'un bug ou demande d'amélioration, sur GitHub.
pub fn feedback(idea: bool, text: &str) {
    let subject = format!("{} {} : {}", crate::APP_NAME, crate::VERSION, if idea { "amélioration" } else { "bug" });
    // Les adresses trop longues sont refusées par Windows.
    let body = encode(&text.chars().take(1500).collect::<String>());
    launch(&format!("https://github.com/tst-jw/jw-video-downloader/issues/new?title={}&body={body}", encode(&subject)));
}

/// Copie le fichier lui-même dans le presse-papiers (à coller dans un mail ou une messagerie).
pub fn copy_file(p: &Path) { crate::win::copy_file(p); }

pub fn show_file(p: &Path) {
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", p.display())).spawn(); }
    #[cfg(not(windows))]
    crate::unix::show(p);
}

/// Entrée de menu : petite pastille, texte.
fn entry(ui: &mut egui::Ui, icon: Icon, text: &'static str, kind: Kind) -> bool {
    let hit = theme::menu_item(ui, icon, t(text), None, true, kind).clicked();
    if hit { ui.close_menu(); }
    hit
}

fn file_entries(ui: &mut egui::Ui, p: &Path) {
    if entry(ui, Icon::Play, if sound::is_sound(p) { "Ouvrir l'audio" } else { "Ouvrir la vidéo" }, Kind::Normal) { extras::open(p); }
    let subtitle = convert::subtitle_of(p);
    ui.add_enabled_ui(subtitle.is_some(), |ui| {
        if entry(ui, Icon::Cc, "Ouvrir les sous-titres", Kind::Normal) { ui.ctx().data_mut(|d| d.insert_temp(edit_id(), subtitle.clone().unwrap_or_default())); }
        if entry(ui, Icon::Swap, "Convertir les sous-titres…", Kind::Normal) { ui.ctx().data_mut(|d| d.insert_temp(convert_id(), subtitle.clone().unwrap_or_default())); }
    });
    if entry(ui, Icon::Copy, "Copier le fichier (pour l'envoyer)", Kind::Normal) { copy_file(p); }
    if entry(ui, Icon::ShowFolder, "Afficher le fichier dans le dossier", Kind::Normal) { show_file(p); }
    ui.separator();
    // La confirmation est demandée par la fenêtre principale.
    if entry(ui, Icon::Trash, "Supprimer du dossier racine…", Kind::Danger) { ui.ctx().data_mut(|d| d.insert_temp(delete_id(), p.to_path_buf())); }
}

/// Clic droit sur un fichier (aussi les vidéos « à part »).
pub fn file_menu(ui: &mut egui::Ui, p: &Path) {
    ui.set_min_width(260.0);
    ui.spacing_mut().button_padding = egui::vec2(8.0, 3.0);
    ui.spacing_mut().item_spacing.y = 2.0;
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
    p.starts_with("\\\\") || ["\\box\\", "/box/", "/cloudstorage/", "onedrive", "dropbox", "google drive", "mon drive"].iter().any(|x| p.contains(x))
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
            let dir = base.join(analyse::kind_in(&base, &file.path())).join(analyse::RESTORED);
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
    let files: Vec<PathBuf> = files.iter().map(|f| {
        if let (true, Some(stage), Some(name)) = (synced(f), stage.as_ref(), f.file_name()) {
            // Le premier dossier sous la racine est celui de la langue.
            let mut parts = f.strip_prefix(root).unwrap_or(Path::new("")).components();
            let lang = match (parts.next(), parts.next()) { (Some(l), Some(_)) => l.as_os_str().to_owned(), _ => "_".into() };
            let dir = stage.join(lang);
            let staged = dir.join(name);
            if std::fs::create_dir_all(&dir).is_ok() && !staged.exists() && move_file(f, &staged) { return staged; }
        }
        f.clone()
    }).collect();
    // Une seule opération de Windows pour tous les fichiers, sans PowerShell.
    crate::win::to_bin(&files);
    // Ne réussit que pour les dossiers vides.
    for d in stage.iter().flat_map(|s| std::fs::read_dir(s).into_iter().flatten().flatten()) { let _ = std::fs::remove_dir(d.path()); }
}

/// Documents Word et PDF faits des sous-titres : à côté de la vidéo, sous son nom exact, ou suivi de « (2) », « (3) »…
pub fn documents(video: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(stem)) = (video.parent(), video.file_stem().map(|s| s.to_string_lossy().into_owned())) else { return Vec::new() };
    let numbered = |name: &str| name.strip_prefix(&stem).is_some_and(|rest| rest.is_empty()
        || rest.strip_prefix(" (").and_then(|r| r.strip_suffix(')')).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            // « nom (2) » peut être une autre vidéo : ses documents sont alors les siens.
            && !["mp4", "m4v", "mp3", "m4a"].iter().any(|x| dir.join(format!("{name}.{x}")).is_file()));
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("docx") || x.eq_ignore_ascii_case("pdf"))
            && p.file_stem().is_some_and(|s| numbered(&s.to_string_lossy())) && p.is_file())
        .collect();
    found.sort();
    found
}

/// Les documents suivent leur vidéo (`from` devient `to`), sans jamais écraser : un nom pris reçoit un numéro.
pub fn move_documents(from: &Path, to: &Path) {
    let (Some(old), Some(new), Some(dir)) = (from.file_stem(), to.file_stem(), to.parent()) else { return };
    let (old, new) = (old.to_string_lossy(), new.to_string_lossy());
    for doc in documents(from) {
        let (Some(stem), Some(ext)) = (doc.file_stem(), doc.extension()) else { continue };
        let (stem, ext) = (stem.to_string_lossy(), ext.to_string_lossy().into_owned());
        let mut dest = dir.join(format!("{new}{}.{ext}", stem.strip_prefix(&*old).unwrap_or_default()));
        if dest == doc { continue; }
        // Changement de majuscules seulement : ce n'est pas un autre fichier.
        let same = dest.to_string_lossy().to_lowercase() == doc.to_string_lossy().to_lowercase();
        let mut n = 2;
        while !same && dest.exists() { dest = dir.join(format!("{new} ({n}).{ext}")); n += 1; }
        move_file(&doc, &dest);
    }
}

/// Supprime les vidéos, leur son, leurs sous-titres et leurs documents, au choix : à la corbeille ou définitivement.
/// Rend le nombre de fichiers restés en place.
pub fn delete(videos: &[std::path::PathBuf], video: bool, audio: bool, subtitles: bool, docs: bool, forever: bool, root: &str) -> usize {
    let mut files = Vec::new();
    for p in videos {
        if video { files.push(p.clone()); }
        if audio { files.extend(sound::siblings(p).filter(|x| x != p)); }
        if subtitles { files.extend(["srt", "vtt"].iter().map(|x| p.with_extension(x))); }
        if docs { files.extend(documents(p)); }
    }
    files.retain(|f| f.is_file());
    if forever { for f in &files { let _ = std::fs::remove_file(f); } } else { to_bin(&files, Path::new(root.trim())); }
    files.iter().filter(|f| f.is_file()).count()
}

/// Contenu des dossiers « _ » de la racine.
pub fn aside(s: &Settings) -> Vec<(&'static str, Vec<PathBuf>)> {
    let root = PathBuf::from(s.dossier.trim());
    if s.dossier.trim().is_empty() { return Vec::new(); }
    [("Retirées de jw.org", analyse::RETIRED), ("Anciennes versions (remplacées)", analyse::REPLACED), ("Hors catalogue", analyse::OFF_CATALOG), ("Doublons", analyse::DUPLICATES), ("Non reconnues", analyse::UNKNOWN)]
        .into_iter().map(|(name, dir)| (name, analyse::lang_dirs(&root, dir).iter().flat_map(|d| analyse::aside_files(d)).collect::<Vec<_>>()))
        .filter(|x| !x.1.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn documents_follow_without_overwriting() {
        let dir = std::env::temp_dir().join(format!("jwvd-follow-{}", std::process::id()));
        let to = dir.join("ailleurs");
        std::fs::create_dir_all(&to).unwrap();
        for name in ["A (1_F).docx", "A (1_F) (2).pdf", "ailleurs/B (1_F).docx"] { std::fs::write(dir.join(name), name).unwrap(); }
        super::move_documents(&dir.join("A (1_F).mp4"), &to.join("B (1_F).mp4"));
        let read = |name: &str| std::fs::read_to_string(to.join(name)).unwrap();
        assert_eq!(read("B (1_F).docx"), "ailleurs/B (1_F).docx");
        assert_eq!(read("B (1_F) (2).docx"), "A (1_F).docx");
        assert_eq!(read("B (1_F) (2).pdf"), "A (1_F) (2).pdf");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn documents_of_a_video_only() {
        let dir = std::env::temp_dir().join(format!("jwvd-docs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["Titre (1_F).mp4", "Titre (1_F).docx", "Titre (1_F) (2).pdf", "Titre (1_F) notes.docx", "Titre (1_F) (bis).pdf", "Titre.pdf", "Titre (1_F).srt"] {
            std::fs::write(dir.join(name), "x").unwrap();
        }
        let found: Vec<String> = super::documents(&dir.join("Titre (1_F).mp4")).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(found, ["Titre (1_F) (2).pdf", "Titre (1_F).docx"]);
    }
}
