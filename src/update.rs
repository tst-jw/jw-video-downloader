//! Mise à jour de l'application d'après les versions publiées sur GitHub.
use crate::i18n::{t, tf};
use std::{fs, io::Read, path::{Path, PathBuf}, process::Command, sync::OnceLock, time::Duration};

const LATEST: &str = "https://api.github.com/repos/tst-jw/jw-video-downloader/releases/latest";

#[derive(Clone)]
pub struct Release { pub version: String, pub notes: Vec<(String, Vec<String>)>, url: String, size: u64 }

/// L'historique d'une version publiée.
const CHANGES: &str = "https://raw.githubusercontent.com/tst-jw/jw-video-downloader/";

fn numbers(v: &str) -> Vec<u32> { v.trim_start_matches('v').split('.').map(|x| x.parse().unwrap_or(0)).collect() }

/// None : l'application est à jour.
pub fn check() -> Result<Option<Release>, String> {
    #[derive(serde::Deserialize)] struct Asset { name: String, browser_download_url: String, size: u64 }
    #[derive(serde::Deserialize)] struct Latest { tag_name: String, assets: Vec<Asset> }
    let text = match ureq::get(LATEST).set("User-Agent", "JW-Video-Downloader").timeout(Duration::from_secs(20)).call() {
        Ok(r) => r.into_string().map_err(|e| e.to_string())?,
        Err(ureq::Error::Status(404, _)) => return Err(t("Aucune version publiée accessible sur GitHub (le projet est peut-être encore privé).").into()),
        Err(e) => return Err(e.to_string()),
    };
    let latest: Latest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if numbers(&latest.tag_name) <= numbers(crate::VERSION) { return Ok(None); }
    let asset = latest.assets.into_iter().find(|a| a.name.ends_with(ASSET)).ok_or_else(|| t("Cette version ne contient pas de programme.").to_string())?;
    // Sans l'historique (réseau), la mise à jour est quand même proposée.
    let changes = ureq::get(&format!("{CHANGES}{}/CHANGELOG.md", latest.tag_name)).set("User-Agent", "JW-Video-Downloader").timeout(Duration::from_secs(10)).call()
        .ok().and_then(|r| r.into_string().ok()).unwrap_or_default();
    Ok(Some(Release { notes: news(&changes, crate::VERSION), version: latest.tag_name.trim_start_matches('v').into(), url: asset.browser_download_url, size: asset.size }))
}

/// Les versions de l'historique plus récentes que `current`, chacune avec ses lignes.
fn news(changes: &str, current: &str) -> Vec<(String, Vec<String>)> {
    let mut newer = false;
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for line in changes.lines() {
        if let Some(v) = line.strip_prefix("## ") {
            // « 3.9.0 · 17/12/2026 » : la date ne fait pas partie du numéro.
            let v = v.split(" · ").next().unwrap_or(v).trim();
            newer = numbers(v) > numbers(current);
            if newer { out.push((v.into(), Vec::new())); }
        } else if let (true, Some(l), Some(last)) = (newer, line.strip_prefix("- "), out.last_mut()) { last.1.push(l.trim().to_string()); }
    }
    out.retain(|(_, lines)| !lines.is_empty());
    out
}

/// Ce qu'il faut montrer au premier lancement après une mise à jour. `seen` : dernière version vue ;
/// vide (réglages d'avant la 4.19.0) : seulement la version en cours, l'ancienne n'étant pas connue.
pub fn whats_new(seen: &str) -> Vec<(String, Vec<String>)> {
    let changes = include_str!("../CHANGELOG.md");
    if seen.is_empty() { news(changes, "0").into_iter().filter(|(v, _)| v == crate::VERSION).collect() } else { news(changes, seen) }
}

/// Fin du nom du fichier publié pour ce système.
#[cfg(windows)]
const ASSET: &str = ".exe";
#[cfg(target_os = "macos")]
const ASSET: &str = "macos-arm64.zip";
#[cfg(not(any(windows, target_os = "macos")))]
const ASSET: &str = "linux-x86_64.AppImage";

/// Nom que prend le programme après une mise à jour ; il ne change plus ensuite.
pub const FIXED_NAME: &str = "jw-video-downloader.exe";

/// Chemin du programme quand il a été renommé pendant cette session.
static RENAMED: OnceLock<PathBuf> = OnceLock::new();

/// Le programme en cours. Windows continue d'annoncer l'ancien chemin après un renommage.
pub fn exe() -> Result<PathBuf, String> {
    // Linux : le fichier AppImage, et non le programme qu'il contient.
    #[cfg(target_os = "linux")]
    if let Some(p) = std::env::var_os("APPIMAGE").filter(|p| !p.is_empty()) { return Ok(p.into()); }
    // macOS : l'application entière (« ….app/Contents/MacOS/programme »).
    #[cfg(target_os = "macos")]
    if let Some(p) = std::env::current_exe().ok().and_then(|p| p.ancestors().find(|a| a.extension().is_some_and(|x| x == "app")).map(Path::to_path_buf)) { return Ok(p); }
    match RENAMED.get() { Some(p) => Ok(p.clone()), None => std::env::current_exe().map_err(|e| e.to_string()) }
}

pub fn renamed() -> bool { RENAMED.get().is_some() }

/// Version écrite dans un nom publié : « jw-video-downloader_4.16.1.exe », ou avec « (1) » ajouté par le navigateur.
fn published_version<'a>(name: &'a str, extension: &str) -> Option<&'a str> {
    let lower = name.to_ascii_lowercase();
    let end = lower.strip_suffix(extension)?.len();
    let mut rest = name.get(..end)?.get("jw-video-downloader_".len()..)?;
    if !lower.starts_with("jw-video-downloader_") { return None; }
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if let Some((before, copy)) = rest.strip_suffix(')').and_then(|r| r.rsplit_once('(')) {
        if digits(copy) { rest = before.strip_suffix(' ').unwrap_or(before); }
    }
    (rest.split('.').count() == 3 && rest.split('.').all(digits)).then_some(rest)
}

/// Donne le nom fixe à un programme publié dont le nom annonce une autre version que la sienne.
/// Rien n'est écrasé ; si le renommage est impossible, le programme garde son nom.
fn rename_to_fixed(exe: &Path, version: &str) -> Option<PathBuf> {
    let named = published_version(exe.file_name()?.to_str()?, ".exe")?;
    if named == version { return None; }
    let target = exe.with_file_name(FIXED_NAME);
    // `rename` remplacerait un fichier existant : on vérifie d'abord.
    if fs::symlink_metadata(&target).is_ok() { return None; }
    fs::rename(exe, &target).ok()?;
    Some(target)
}

/// À appeler une fois au démarrage, avant tout le reste.
pub fn settle_name() {
    if !cfg!(windows) { return; }
    let Ok(current) = std::env::current_exe() else { return };
    if let Some(p) = rename_to_fixed(&current, crate::VERSION) { let _ = RENAMED.set(p); }
}

/// Efface l'ancien programme laissé par la mise à jour précédente, même sous un nom avec version.
pub fn clean() {
    let Ok(exe) = exe() else { return };
    let _ = fs::remove_file(exe.with_extension("old"));
    // Sous macOS, l'application est un dossier.
    #[cfg(target_os = "macos")]
    if exe.extension().is_some_and(|x| x == "app") { let _ = fs::remove_dir_all(exe.with_extension("old")); }
    let Some(dir) = exe.parent() else { return };
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_name().to_str().map_or(false, |n| published_version(n, ".old").is_some()) { let _ = fs::remove_file(entry.path()); }
    }
}

/// Télécharge la nouvelle version, la met à la place de l'application et la lance.
pub fn install(r: &Release) -> Result<(), String> {
    let exe = exe()?;
    let (new, old) = (exe.with_extension("new"), exe.with_extension("old"));
    let mut data = Vec::new();
    ureq::get(&r.url).set("User-Agent", "JW-Video-Downloader").call().map_err(|e| e.to_string())?
        .into_reader().take(200 << 20).read_to_end(&mut data).map_err(|e| e.to_string())?;
    if data.len() as u64 != r.size || !data.starts_with(MAGIC) { return Err(tf("Taille incorrecte ({0} au lieu de {1})", &[&data.len(), &r.size])); }
    #[cfg(target_os = "macos")]
    return replace_app(&exe, &new, &old, &data);
    #[cfg(not(target_os = "macos"))]
    replace_file(&exe, &new, &old, &data)
}

/// Ce qu'il faut faire quand macOS refuse la mise à jour.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const BLOCKED: &str = "macOS a refusé la mise à jour. Ouvrez Réglages Système › Confidentialité et sécurité › Gestion des apps, activez JW Video Downloader, puis relancez la mise à jour.";

/// Premiers octets attendus, selon le système.
const MAGIC: &[u8] = if cfg!(windows) { b"MZ" } else if cfg!(target_os = "macos") { b"PK" } else { b"\x7fELF" };

/// macOS : l'application est un dossier « .app », livré dans un fichier .zip.
#[cfg(target_os = "macos")]
fn replace_app(app: &Path, new: &Path, old: &Path, zip: &[u8]) -> Result<(), String> {
    // Lancée depuis « Téléchargements », macOS l'exécute depuis une copie en lecture seule.
    if app.components().any(|c| c.as_os_str() == "AppTranslocation") || app.extension().map_or(true, |x| x != "app") {
        return Err(t("Déplacez d'abord l'application dans le dossier Applications, puis relancez la mise à jour.").into());
    }
    let clear = || { let _ = fs::remove_dir_all(new); };
    clear();
    fs::create_dir(new).map_err(|e| e.to_string())?;
    let result = (|| {
        let file = new.join("maj.zip");
        fs::write(&file, zip).map_err(|e| e.to_string())?;
        let done = Command::new("ditto").args(["-x", "-k"]).arg(&file).arg(new).status().is_ok_and(|s| s.success());
        let fresh = fs::read_dir(new).ok().into_iter().flatten().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "app"));
        let fresh = fresh.filter(|_| done).ok_or_else(|| t("Cette version ne contient pas de programme.").to_string())?;
        let _ = fs::remove_dir_all(old);
        // macOS peut réserver le remplacement d'une application à celles de « Gestion des apps ».
        fs::rename(app, old).map_err(|e| if e.kind() == std::io::ErrorKind::PermissionDenied { t(BLOCKED).to_string() } else { e.to_string() })?;
        if let Err(e) = fs::rename(&fresh, app) { let _ = fs::rename(old, app); return Err(e.to_string()); }
        Ok(())
    })();
    clear();
    result?;
    Command::new("open").arg("-n").arg(app).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn replace_file(exe: &Path, new: &Path, old: &Path, data: &[u8]) -> Result<(), String> {
    fs::write(new, data).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; fs::set_permissions(new, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?; }
    let _ = fs::remove_file(old);
    // Windows permet de renommer un programme en cours, pas de l'écraser.
    fs::rename(exe, old).map_err(|e| e.to_string())?;
    if let Err(e) = fs::rename(new, exe) { let _ = fs::rename(old, exe); return Err(e.to_string()); }
    Command::new(exe).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions() { assert!(super::numbers("v4.10.0") > super::numbers("4.9.1")); }

    #[test]
    fn news_since() {
        let text = "# Historique\n\n## 4.19.0\n- a\n- b\n\n## 4.18.1\n- c\n\n## 4.18.0\n- d\n\n## 3.9.0 · 17/12/2026\n- e\n";
        let group = |v: &str, lines: &[&str]| (v.to_string(), lines.iter().map(|l| l.to_string()).collect::<Vec<_>>());
        assert_eq!(super::news(text, "4.18.0"), [group("4.19.0", &["a", "b"]), group("4.18.1", &["c"])]);
        assert!(super::news("", "4.18.0").is_empty());
        // Le vrai fichier : la version en cours est annoncée, les versions PowerShell jamais.
        let real = include_str!("../CHANGELOG.md");
        let found = super::news(real, "4.18.0");
        assert!(found.iter().any(|(v, lines)| v == crate::VERSION && !lines.is_empty()));
        assert!(found.iter().all(|(v, _)| super::numbers(v) > super::numbers("4.18.0")));
        assert!(super::news(real, crate::VERSION).is_empty());
    }

    #[test]
    fn whats_new_once() {
        let versions = |seen: &str| super::whats_new(seen).into_iter().map(|x| x.0).collect::<Vec<_>>();
        assert_eq!(versions(""), [crate::VERSION]);
        assert!(versions(crate::VERSION).is_empty());
        let list = versions("4.17.1");
        assert!(list.contains(&crate::VERSION.to_string()) && list.contains(&"4.18.0".to_string()) && !list.contains(&"4.17.1".to_string()));
    }

    #[test]
    fn published_names() {
        use super::published_version as v;
        for name in ["jw-video-downloader_4.16.1.exe", "jw-video-downloader_4.16.1 (1).exe", "jw-video-downloader_4.16.1(2).exe", "JW-Video-Downloader_4.16.1.EXE"] {
            assert_eq!(v(name, ".exe"), Some("4.16.1"), "{name}");
        }
        for name in ["jw-video-downloader.exe", "JW.exe", "jw-video-downloader_test.exe", "jw-video-downloader_4.16.exe",
            "jw-video-downloader_4.16.1 - Copie.exe", "mon jw-video-downloader_4.16.1.exe", "jw-video-downloader_4.16.1 (ancien).exe", "é.exe"] {
            assert_eq!(v(name, ".exe"), None, "{name}");
        }
    }

    /// La mise à jour remplace le programme, garde l'ancien à côté et lance le nouveau.
    #[cfg(target_os = "linux")]
    #[test]
    fn replaces_file() {
        use std::{fs, os::unix::fs::PermissionsExt};
        let dir = std::env::temp_dir().join(format!("jw-maj-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (exe, new, old) = (dir.join("jw.AppImage"), dir.join("jw.new"), dir.join("jw.old"));
        fs::write(&exe, "ancien").unwrap();
        super::replace_file(&exe, &new, &old, b"#!/bin/sh\ntouch \"$0.lance\"\n").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(fs::metadata(&exe).unwrap().permissions().mode() & 0o111 != 0 && !new.exists());
        assert_eq!(fs::read_to_string(&old).unwrap(), "ancien");
        assert!(dir.join("jw.AppImage.lance").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn replaces_app() {
        use std::{fs, process::Command};
        let dir = std::env::temp_dir().join(format!("jw-maj-{}", std::process::id()));
        let app = |sub: &str, text: &str| {
            let a = dir.join(sub).join("Essai.app");
            fs::create_dir_all(a.join("Contents")).unwrap();
            fs::write(a.join("Contents/version"), text).unwrap();
            a
        };
        let (current, next) = (app("la", "ancien"), app("autre", "nouveau"));
        let zip = dir.join("maj.zip");
        assert!(Command::new("ditto").args(["-c", "-k", "--keepParent"]).arg(&next).arg(&zip).status().unwrap().success());
        let (new, old) = (current.with_extension("new"), current.with_extension("old"));
        super::replace_app(&current, &new, &old, &fs::read(&zip).unwrap()).unwrap();
        assert_eq!(fs::read_to_string(current.join("Contents/version")).unwrap(), "nouveau");
        assert_eq!(fs::read_to_string(old.join("Contents/version")).unwrap(), "ancien");
        assert!(!new.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn renaming_never_overwrites() {
        use std::fs;
        let dir = std::env::temp_dir().join(format!("jw-nom-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (old, fixed) = (dir.join("jw-video-downloader_4.16.1.exe"), dir.join(super::FIXED_NAME));
        fs::write(&old, "nouveau").unwrap();
        // Nom encore exact (fichier fraîchement téléchargé) : inchangé.
        assert_eq!(super::rename_to_fixed(&old, "4.16.1"), None);
        fs::write(&fixed, "déjà là").unwrap();
        assert_eq!(super::rename_to_fixed(&old, "4.17.1"), None);
        assert_eq!(fs::read_to_string(&fixed).unwrap(), "déjà là");
        assert!(old.exists());
        fs::remove_file(&fixed).unwrap();
        assert_eq!(super::rename_to_fixed(&old, "4.17.1"), Some(fixed.clone()));
        assert!(!old.exists() && fs::read_to_string(&fixed).unwrap() == "nouveau");
        fs::remove_dir_all(&dir).unwrap();
    }
}
