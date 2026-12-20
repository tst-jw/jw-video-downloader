//! Mise à jour de l'application d'après les versions publiées sur GitHub.
use crate::i18n::{t, tf};
use std::{fs, io::Read, path::PathBuf, process::Command, time::Duration};

const LATEST: &str = "https://api.github.com/repos/tst-jw/jw-video-downloader/releases/latest";

#[derive(Clone)]
pub struct Release { pub version: String, url: String, size: u64 }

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
    let asset = latest.assets.into_iter().find(|a| a.name.ends_with(".exe")).ok_or_else(|| t("Cette version ne contient pas de programme.").to_string())?;
    Ok(Some(Release { version: latest.tag_name.trim_start_matches('v').into(), url: asset.browser_download_url, size: asset.size }))
}

fn old_path() -> Option<PathBuf> { std::env::current_exe().ok().map(|p| p.with_extension("old")) }

/// Efface l'ancien programme laissé par la mise à jour précédente.
pub fn clean() { if let Some(p) = old_path() { let _ = fs::remove_file(p); } }

/// Télécharge la nouvelle version, la met à la place de l'application et la lance.
pub fn install(r: &Release) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (new, old) = (exe.with_extension("new"), exe.with_extension("old"));
    let mut data = Vec::new();
    ureq::get(&r.url).set("User-Agent", "JW-Video-Downloader").call().map_err(|e| e.to_string())?
        .into_reader().take(200 << 20).read_to_end(&mut data).map_err(|e| e.to_string())?;
    if data.len() as u64 != r.size || !data.starts_with(b"MZ") { return Err(tf("Taille incorrecte ({0} au lieu de {1})", &[&data.len(), &r.size])); }
    fs::write(&new, &data).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&old);
    // Windows permet de renommer un programme en cours, pas de l'écraser.
    fs::rename(&exe, &old).map_err(|e| e.to_string())?;
    if let Err(e) = fs::rename(&new, &exe) { let _ = fs::rename(&old, &exe); return Err(e.to_string()); }
    Command::new(&exe).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions() { assert!(super::numbers("v4.10.0") > super::numbers("4.9.1")); }
}
