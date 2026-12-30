//! Linux et macOS : ce que win.rs et les autres modules demandent au système sous Windows.
use std::{collections::HashMap, ffi::OsStr, path::{Path, PathBuf}, process::{Command, Stdio}, sync::{Mutex, OnceLock}};

pub const MAC: bool = cfg!(target_os = "macos");

/// Lance un programme sans l'attendre (un fil le termine proprement, sans laisser de processus fantôme).
fn launch(mut c: Command) -> bool {
    match c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        Ok(mut child) => { std::thread::spawn(move || child.wait()); true }
        Err(_) => false,
    }
}

/// Un programme lancé en silence jusqu'au bout ; vrai s'il a réussi.
fn run(c: &mut Command) -> bool {
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// Comme un double-clic : fichier, dossier ou adresse.
pub fn open(target: &OsStr) -> bool {
    let mut c = Command::new(if MAC { "open" } else { "xdg-open" });
    c.arg(target);
    launch(c)
}

/// Adresse « file:// » d'un chemin, tout caractère spécial codé.
pub fn file_url(p: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let full = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    full.as_os_str().as_bytes().iter().fold("file://".to_string(), |mut out, &b| {
        if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) { out.push(b as char) } else { out.push_str(&format!("%{b:02X}")) }
        out
    })
}

/// Montre le fichier, sélectionné, dans le Finder ou le gestionnaire de fichiers.
pub fn show(p: &Path) {
    let p = p.to_path_buf();
    std::thread::spawn(move || {
        if MAC { run(Command::new("open").arg("-R").arg(&p)); return; }
        let shown = run(Command::new("dbus-send").args(["--session", "--print-reply", "--reply-timeout=5000", "--dest=org.freedesktop.FileManager1",
            "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1.ShowItems"]).arg(format!("array:string:{}", file_url(&p))).arg("string:"));
        if !shown { if let Some(dir) = p.parent() { open(dir.as_os_str()); } }
    });
}

/// Corbeille du système.
pub fn to_bin(files: &[PathBuf]) -> bool {
    if files.is_empty() { return true; }
    #[allow(unused_mut)]
    let mut trash = trash::TrashContext::default();
    // Par le système plutôt que par le Finder, qui demanderait l'autorisation de le piloter.
    #[cfg(target_os = "macos")]
    { use trash::macos::{DeleteMethod, TrashContextExtMacos}; trash.set_delete_method(DeleteMethod::NsFileManager); }
    // Un par un : un fichier refusé n'empêche pas les autres.
    files.iter().filter(|f| f.exists()).fold(true, |ok, f| trash.delete(f).is_ok() && ok)
}

/// Met le fichier lui-même dans le presse-papiers.
pub fn copy_file(f: &Path) -> bool {
    // Sous Linux, le contenu disparaît avec l'objet : il est gardé jusqu'à la fermeture de l'application.
    static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);
    let full = std::path::absolute(f).unwrap_or_else(|_| f.to_path_buf());
    let Ok(mut slot) = CLIPBOARD.lock() else { return false };
    if slot.is_none() { *slot = arboard::Clipboard::new().ok(); }
    slot.as_mut().is_some_and(|c| c.set().file_list(&[full]).is_ok())
}

/// Le fil en cours, et ceux qu'il lance, passent après les autres programmes. macOS ne le permet que
/// pour toute l'application et sans retour possible : rien n'y est changé.
pub fn low_priority() {
    #[cfg(target_os = "linux")]
    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 10); }
}

/// Date et heure locales d'un instant (secondes depuis 1970) : année, mois, jour, heures, minutes, secondes.
pub fn local(secs: i64) -> (u32, u32, u32, u32, u32, u32) {
    let time = secs as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&time, &mut tm); }
    ((tm.tm_year + 1900) as u32, tm.tm_mon as u32 + 1, tm.tm_mday as u32, tm.tm_hour as u32, tm.tm_min as u32, tm.tm_sec as u32)
}

pub fn now() -> (u32, u32, u32, u32, u32, u32) {
    local(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64))
}

/// (place libre, taille) du disque d'un dossier.
#[allow(clippy::unnecessary_cast)]
pub fn free_space(dir: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.ancestors().find(|p| p.is_dir())?.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut s) } != 0 { return None; }
    Some((s.f_bavail as u64 * s.f_frsize as u64, s.f_blocks as u64 * s.f_frsize as u64))
}

/// Code de la langue du système, « fr », « en »… ; en anglais si elle n'est pas traduite, comme sous Windows.
pub fn language() -> &'static str {
    let system = sys_locale::get_locale().unwrap_or_default().to_lowercase();
    ["fr", "es", "pt", "de", "it", "nl"].into_iter().find(|l| system.starts_with(l)).unwrap_or("en")
}

/// Un texte écrit pour Windows, avec les mots de ce système.
fn adapt(text: &str) -> String {
    let text = text.replace("Windows", if MAC { "macOS" } else { "Linux" });
    if !MAC { return text; }
    text.replace("Ctrl+", "Cmd+").replace("Strg+", "Cmd+").split_inclusive(|c: char| !c.is_alphanumeric())
        .map(|w| w.strip_prefix("PC").filter(|end| !end.starts_with(char::is_alphanumeric)).map_or(w.to_string(), |end| format!("Mac{end}"))).collect()
}

/// Comme `adapt`, pour les textes de l'interface (chacun n'est transformé qu'une fois).
pub fn words(text: &'static str) -> &'static str {
    static DONE: OnceLock<Mutex<HashMap<&'static str, &'static str>>> = OnceLock::new();
    // Les caractères refusés par Windows le restent, quel que soit le système.
    if text.contains("< > |") || !(text.contains("Windows") || MAC && ["Ctrl+", "Strg+", "PC"].iter().any(|w| text.contains(w))) { return text; }
    let Ok(mut done) = DONE.get_or_init(Default::default).lock() else { return text };
    done.entry(text).or_insert_with(|| Box::leak(adapt(text).into_boxed_str()))
}

/// Une ligne du Guide pour ce système ; None : elle ne concerne que Windows.
pub fn guide_line(line: &str) -> Option<String> {
    // Les captures de SmartScreen ne concernent que Windows.
    if line.contains("assets/smartscreen") { return None; }
    if line.contains("SmartScreen") {
        return Some(if MAC { "- **macOS refuse d'ouvrir l'application** : elle n'est pas enregistrée chez Apple. Après ce premier essai, ouvrez **Réglages Système › Confidentialité et sécurité**, descendez jusqu'au message sur l'application, puis cliquez sur **Ouvrir quand même**, encore **Ouvrir quand même**, et confirmez avec Touch ID ou votre mot de passe." }
            else { "- **L'application ne s'ouvre pas ?** Clic droit sur le fichier › **Propriétés**, puis autorisez son **exécution comme un programme**." }.into());
    }
    if line.contains("Windows Defender") {
        return MAC.then(|| "- **macOS refuse la mise à jour ?** Dans **Réglages Système › Confidentialité et sécurité › Gestion des apps**, activez **JW Video Downloader**, puis relancez la mise à jour. macOS peut le redemander après une nouvelle version.".into());
    }
    if line.contains("jw-video-downloader.exe") {
        return Some(format!("- **Nom du programme** : l'application garde le nom de son fichier, « {} » au départ. La version est affichée dans la barre de titre.", if MAC { "JW Video Downloader" } else { "jw-video-downloader-linux-x86_64.AppImage" }));
    }
    let data = if MAC { "~/Library/Application Support/JW-Video-Downloader/Whisper" } else { "~/.local/share/JW-Video-Downloader/Whisper" };
    Some(adapt(&line.replace("AppData\\Local\\JW-Video-Downloader\\Whisper", data)).replace("Ctrl+clic", if MAC { "Cmd+clic" } else { "Ctrl+clic" }))
}

/// Premier programme trouvé : chemins complets, ou noms cherchés dans le PATH.
fn find(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    names.iter().find_map(|n| if n.starts_with('/') { Some(PathBuf::from(n)).filter(|p| p.exists()) } else { std::env::split_paths(&path).map(|d| d.join(n)).find(|p| p.is_file()) })
}

/// Éditeurs de sous-titres trouvés, le préféré d'abord.
pub fn editors() -> Vec<(&'static str, PathBuf)> {
    let known: &[(&'static str, &[&str])] = if MAC {
        &[("Subtitle Edit", &["/Applications/Subtitle Edit.app"]), ("TextEdit", &["/System/Applications/TextEdit.app"])]
    } else {
        &[("Subtitle Edit", &["subtitleedit", "dk.nikse.subtitleedit", "/var/lib/flatpak/exports/bin/dk.nikse.subtitleedit"]),
            ("GNOME Text Editor", &["gnome-text-editor"]), ("gedit", &["gedit"]), ("Kate", &["kate"]), ("Xed", &["xed"]), ("Mousepad", &["mousepad"])]
    };
    let mut out: Vec<_> = known.iter().filter_map(|(name, places)| find(places).map(|p| (*name, p))).collect();
    // Flatpak installé pour un seul utilisateur.
    if let Some(own) = dirs::data_dir().map(|d| d.join("flatpak/exports/bin/dk.nikse.subtitleedit")).filter(|p| !MAC && p.exists()) {
        if out.first().map_or(true, |e| e.0 != "Subtitle Edit") { out.insert(0, ("Subtitle Edit", own)); }
    }
    out
}

/// Ouvre un sous-titre dans l'éditeur choisi, sinon dans celui du système.
pub fn edit(editor: Option<&Path>, file: &Path) {
    let Some(editor) = editor else { open(file.as_os_str()); return };
    let mut c = if editor.extension().is_some_and(|x| x == "app") { let mut c = Command::new("open"); c.arg("-a").arg(editor); c } else { Command::new(editor) };
    c.arg(file);
    if !launch(c) { open(file.as_os_str()); }
}

/// PDF d'une page HTML : Chrome ou un navigateur de la même famille, sans fenêtre.
pub fn browser_pdf(source: &Path, dest: &Path, work: &Path) -> bool {
    let known: &[&str] = if MAC {
        &["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser", "/Applications/Chromium.app/Contents/MacOS/Chromium"]
    } else { &["google-chrome", "google-chrome-stable", "microsoft-edge", "brave-browser", "chromium", "chromium-browser"] };
    let Some(browser) = find(known) else { return false };
    run(Command::new(browser).args(["--headless", "--disable-gpu", "--no-first-run", "--no-pdf-header-footer"])
        .arg(format!("--user-data-dir={}", work.join("navigateur").display()))
        .arg(format!("--print-to-pdf={}", dest.display())).arg(file_url(source))) && dest.is_file()
}

/// PDF d'un document (Word ou HTML) par LibreOffice, sans fenêtre et sans gêner celui qui serait ouvert.
pub fn office_pdf(source: &Path, dest: &Path) -> bool {
    let Some(office) = find(&["soffice", "libreoffice", "/Applications/LibreOffice.app/Contents/MacOS/soffice"]) else { return false };
    let work = std::env::temp_dir().join(format!("jw-pdf-{}", std::process::id()));
    if std::fs::create_dir_all(&work).is_err() { return false; }
    let made = work.join(source.file_name().unwrap_or_default()).with_extension("pdf");
    let done = run(Command::new(office).arg(format!("-env:UserInstallation={}", file_url(&work.join("profil"))))
        .args(["--headless", "--convert-to", "pdf", "--outdir"]).arg(&work).arg(source)) && std::fs::copy(&made, dest).is_ok();
    let _ = std::fs::remove_dir_all(&work);
    done
}

/// Son d'une vidéo ou d'un fichier audio, décodé dans le programme (symphonia) : 16 kHz mono.
pub fn sound(path: &Path, cancel: &std::sync::atomic::AtomicBool) -> Result<Vec<f32>, String> {
    use symphonia::core::{audio::SampleBuffer, codecs::{DecoderOptions, CODEC_TYPE_NULL}, errors::Error, formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, probe::Hint};
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hint = Hint::new();
    if let Some(x) = path.extension().and_then(|x| x.to_str()) { hint.with_extension(x); }
    let source = MediaSourceStream::new(Box::new(file), Default::default());
    let mut format = symphonia::default::get_probe().format(&hint, source, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| format!("Vidéo illisible : {e}"))?.format;
    // La première piste que l'on sait décoder : l'image et le texte sont passés.
    let (id, mut decoder) = format.tracks().iter().filter(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .find_map(|t| symphonia::default::get_codecs().make(&t.codec_params, &DecoderOptions::default()).ok().map(|d| (t.id, d)))
        .ok_or("Pas de piste son lisible dans ce fichier")?;
    let mut out: Option<crate::audio::Resampler> = None;
    let mut buffer: Option<SampleBuffer<f32>> = None;
    loop {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) { return Err("Arrêté".into()); }
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(format!("Lecture du son : {e}")),
        };
        if packet.track_id() != id { continue; }
        let data = match decoder.decode(&packet) {
            Ok(d) => d,
            // Un paquet abîmé : le suivant est lu.
            Err(Error::DecodeError(_)) => continue,
            Err(e) => return Err(format!("Son impossible à décoder : {e}")),
        };
        let spec = *data.spec();
        if buffer.as_ref().map_or(true, |b| b.capacity() < data.frames() * spec.channels.count()) { buffer = Some(SampleBuffer::new(data.capacity() as u64, spec)); }
        let Some(b) = buffer.as_mut() else { continue };
        b.copy_interleaved_ref(data);
        out.get_or_insert_with(|| crate::audio::Resampler::new(spec.rate, spec.channels.count() as u32)).push(b.samples());
    }
    Ok(out.map_or_else(Vec::new, |r| r.out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() { assert_eq!(file_url(Path::new("/a b/é, #1.mp4")), "file:///a%20b/%C3%A9%2C%20%231.mp4"); }

    #[test]
    fn wording() {
        let system = if MAC { "macOS" } else { "Linux" };
        assert_eq!(words("Comme Windows"), format!("Comme {system}"));
        assert_eq!(words("PDF"), "PDF");
        assert_eq!(adapt("sur ce PC. PCS, Ctrl+J"), if MAC { "sur ce Mac. PCS, Cmd+J" } else { "sur ce PC. PCS, Ctrl+J" });
        // Le Guide ne parle plus de Windows, et garde ses passages en gras fermés.
        for s in crate::guide::sections() { for l in s.lines { assert!(!l.contains("Windows") && !l.contains(".exe") && l.matches("**").count() % 2 == 0, "{l}"); } }
    }

    #[test]
    fn dates_and_space() {
        assert!((2001..2003).contains(&local(1_009_800_000).0));
        let (free, total) = free_space(&std::env::temp_dir().join("absent")).unwrap();
        assert!(free <= total && total > 0);
    }

    #[test]
    #[ignore = "touche à la vraie corbeille et au presse-papiers"]
    fn system_bin_and_clipboard() {
        let f = dirs::home_dir().unwrap().join(format!("jw essai, é {}.txt", std::process::id()));
        std::fs::write(&f, "essai").unwrap();
        assert!(copy_file(&f), "presse-papiers");
        assert!(to_bin(&[f.clone()]) && !f.exists(), "corbeille");
    }

    #[test]
    fn wav() {
        // 1 s de silence en 8 kHz mono 16 bits.
        let mut w = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x80\x3e\0\0".to_vec();
        w[4..8].copy_from_slice(&(36u32 + 16_000).to_le_bytes());
        w.extend(vec![0u8; 16_000]);
        let f = std::env::temp_dir().join(format!("jw-son-{}.wav", std::process::id()));
        std::fs::write(&f, w).unwrap();
        let s = sound(&f, &Default::default()).unwrap();
        std::fs::remove_file(f).unwrap();
        assert!(!s.is_empty());
    }
}
