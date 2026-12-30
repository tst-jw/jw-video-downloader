//! Raccourci de l'application sur le Bureau, sans PowerShell ni programme lancé en cachette.
use crate::{i18n::t, update};
use std::path::{Path, PathBuf};

const NAME: &str = "JW Video Downloader";

/// Le raccourci créé, ou pourquoi il ne l'a pas été.
pub fn create() -> Result<PathBuf, String> {
    let app = update::exe()?;
    let desktop = dirs::desktop_dir().filter(|d| d.is_dir()).ok_or_else(|| t("Le Bureau est introuvable.").to_string())?;
    write(&app, &desktop)
}

/// Windows : un fichier .lnk, écrit par Windows lui-même (COM).
#[cfg(windows)]
fn write(app: &Path, desktop: &Path) -> Result<PathBuf, String> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    let link = desktop.join(format!("{NAME}.lnk"));
    let (app, file) = (app.to_path_buf(), link.clone());
    // Fil à part : COM y est initialisé sans gêner la fenêtre.
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let done = (|| -> windows::core::Result<()> {
            let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            shortcut.SetPath(&HSTRING::from(app.as_os_str()))?;
            if let Some(dir) = app.parent() { shortcut.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?; }
            shortcut.cast::<IPersistFile>()?.Save(&HSTRING::from(file.as_os_str()), true)
        })();
        CoUninitialize();
        done.map_err(|e| e.message().to_string())
    }).join().map_err(|_| t("Le raccourci n'a pas pu être créé.").to_string())??;
    Ok(link)
}

/// macOS : un lien vers l'application, que le Finder suit comme un alias.
#[cfg(target_os = "macos")]
fn write(app: &Path, desktop: &Path) -> Result<PathBuf, String> {
    let link = desktop.join(NAME);
    // Seul un ancien lien est remplacé, jamais un vrai fichier ou dossier.
    if link.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()) { let _ = std::fs::remove_file(&link); }
    std::os::unix::fs::symlink(app, &link).map_err(|e| e.to_string())?;
    Ok(link)
}

/// Linux : un lanceur « .desktop », avec l'icône de l'application.
#[cfg(not(any(windows, target_os = "macos")))]
fn write(app: &Path, desktop: &Path) -> Result<PathBuf, String> {
    use std::os::unix::fs::PermissionsExt;
    let icon = crate::catalog::data_dir().join("icone.png");
    let _ = std::fs::create_dir_all(crate::catalog::data_dir());
    std::fs::write(&icon, include_bytes!("../assets/logo.png")).map_err(|e| e.to_string())?;
    let link = desktop.join("jw-video-downloader.desktop");
    std::fs::write(&link, entry(app, &icon)).map_err(|e| e.to_string())?;
    std::fs::set_permissions(&link, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    Ok(link)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn entry(app: &Path, icon: &Path) -> String {
    // Dans « Exec », entre guillemets : « " ` $ \ » sont précédés d'une barre, et « % » est doublé.
    let mut exec = String::new();
    for c in app.to_string_lossy().chars() {
        match c {
            '"' | '`' | '$' => { exec.push_str("\\\\"); exec.push(c); }
            '\\' => exec.push_str("\\\\\\\\"),
            '%' => exec.push_str("%%"),
            _ => exec.push(c),
        }
    }
    format!("[Desktop Entry]\nType=Application\nName={NAME}\nExec=\"{exec}\"\nIcon={}\nTerminal=false\n", icon.display())
}

#[cfg(all(test, not(any(windows, target_os = "macos"))))]
mod tests {
    #[test]
    fn launcher() {
        let dir = std::env::temp_dir().join(format!("jwvd-shortcut-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = super::entry(std::path::Path::new("/a b/100% $x.AppImage"), &dir.join("i.png"));
        assert!(text.contains("Exec=\"/a b/100%% \\\\$x.AppImage\"\n"), "{text}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
