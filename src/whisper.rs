//! Sous-titres automatiques : Whisper (whisper.cpp) intégré au programme, sans rien installer.
//! Le modèle est téléchargé une seule fois, au premier usage, dans le dossier de l'utilisateur.
use std::{collections::HashSet, fs, io::{Read, Write}, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex, OnceLock}, time::Duration};

/// (clé dans les réglages, fichier, taille en Mo, comme Windows l'affiche).
pub const MODELS: [(&str, &str, u64); 3] = [("base", "ggml-base.bin", 142), ("small", "ggml-small.bin", 466),
    ("turbo", "ggml-large-v3-turbo-q5_0.bin", 547)];
const URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/";

/// %LOCALAPPDATA%\JW-Video-Downloader\Whisper
pub fn dir() -> PathBuf { dirs::data_local_dir().unwrap_or_default().join("JW-Video-Downloader").join("Whisper") }

/// Clé d'un modèle connu ; « small » si le réglage est vide ou inconnu.
pub fn model_key(setting: &str) -> &'static str { MODELS.iter().find(|m| m.0 == setting).map_or(MODELS[1].0, |m| m.0) }

/// Mémoire vive occupée pendant la transcription, en Mo. Base et small : chiffres de whisper.cpp (README, « Memory usage »).
/// Turbo q5_0 n'y figure pas : mesuré avec une vraie vidéo, small donnant dans le même essai 70 Mo de plus que son chiffre officiel.
pub fn memory(model: &str) -> u64 { match model { "base" => 388, "turbo" => 1050, _ => 852 } }

/// Nombre de fils de calcul pour `cores` processeurs logiques, selon le réglage « Puissance utilisée ».
/// Au-delà de 8, whisper.cpp ne gagne presque plus rien.
pub fn threads(power: &str, cores: usize) -> usize {
    match power { "econome" => (cores / 4).clamp(1, 4), "maximum" => cores.clamp(1, 8), _ => (cores / 2).clamp(1, 8) }
}

/// Processeurs logiques de ce PC.
pub fn cores() -> usize { std::thread::available_parallelism().map_or(4, |n| n.get()) }

fn file_of(model: &str) -> &'static str { MODELS.iter().find(|m| m.0 == model).map_or(MODELS[1].1, |m| m.1) }

pub fn path(model: &str) -> PathBuf { dir().join(file_of(model)) }

/// Taille du modèle sur le disque, s'il est déjà téléchargé.
pub fn installed(model: &str) -> Option<u64> { fs::metadata(path(model)).ok().filter(|m| m.len() > 1 << 20).map(|m| m.len()) }

pub fn remove(model: &str) -> std::io::Result<()> { fs::remove_file(path(model)) }

/// Télécharge le modèle (fichier « .part » renommé à la fin : un téléchargement coupé ne laisse pas de modèle abîmé).
pub fn download(model: &str, cancel: &AtomicBool, progress: &dyn Fn(u64, u64)) -> Result<PathBuf, String> {
    let target = path(model);
    fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let part = target.with_extension("part");
    let response = ureq::get(&format!("{URL}{}", file_of(model))).set("User-Agent", "JW-Video-Downloader")
        .timeout(Duration::from_secs(3600)).call().map_err(|e| format!("Téléchargement du modèle impossible : {e}"))?;
    let total: u64 = response.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut reader = response.into_reader();
    let mut out = fs::File::create(&part).map_err(|e| e.to_string())?;
    let (mut got, mut buf, mut last) = (0u64, vec![0u8; 1 << 16], 0u64);
    loop {
        if cancel.load(Ordering::Relaxed) { drop(out); let _ = fs::remove_file(&part); return Err("Arrêté".into()); }
        let n = reader.read(&mut buf).map_err(|e| format!("Téléchargement du modèle coupé : {e}"))?;
        if n == 0 { break; }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        if got - last >= 1 << 20 { progress(got, total); last = got; }
    }
    drop(out);
    if (total > 0 && got != total) || got < 1 << 20 {
        let _ = fs::remove_file(&part);
        return Err(format!("Modèle incomplet ({got} octets sur {total})"));
    }
    fs::rename(&part, &target).map_err(|e| e.to_string())?;
    Ok(target)
}

/// Code Whisper de la langue jw.org (F = français…) ; « auto » si elle n'est pas connue.
pub fn language(jw: &str) -> &'static str {
    match jw {
        "F" => "fr", "E" => "en", "S" => "es", "T" | "TPO" => "pt", "X" => "de", "I" => "it", "O" => "nl", "U" => "ru",
        "P" => "pl", "J" => "ja", "KO" => "ko", "CHS" | "CH" => "zh", "TK" => "tr", "M" => "ro", "A" => "ar", "SW" => "sv",
        "D" => "da", "N" => "no", "FI" => "fi", "G" => "el", "H" => "hu", "B" => "cs", "K" => "uk", _ => "auto",
    }
}

/// Une ligne de sous-titres : début et fin en centièmes de seconde, texte.
pub type Cue = (i64, i64, String);

/// Phrases que Whisper invente parfois sur la musique ou le silence.
const INVENTED: [&str; 8] = ["sous-titrage", "sous-titres réalisés", "merci d'avoir regardé", "abonnez-vous", "amara.org",
    "thanks for watching", "subtitles by", "♪"];

pub struct Engine { ctx: whisper_rs::WhisperContext }

impl Engine {
    pub fn load(model: &Path) -> Result<Self, String> {
        whisper_rs::install_logging_hooks();
        let params = whisper_rs::WhisperContextParameters::default;
        // Un chemin avec des accents peut gêner whisper.cpp : on lui donne alors le fichier en mémoire.
        let ctx = whisper_rs::WhisperContext::new_with_params(model, params())
            .or_else(|e| match fs::read(model) {
                Ok(data) => whisper_rs::WhisperContext::new_from_buffer_with_params(&data, params()),
                Err(_) => Err(e),
            })
            .map_err(|e| format!("Modèle Whisper illisible ({e:?}). Supprimez-le dans Paramètres › Sous-titres : il sera téléchargé à nouveau."))?;
        Ok(Self { ctx })
    }

    /// Transcrit le son (16 kHz mono). `progress` reçoit l'avancement en pour cent.
    pub fn transcribe(&self, samples: &[f32], lang: &'static str, words: &str, threads: usize, cancel: Arc<AtomicBool>,
                      progress: impl FnMut(i32) + 'static) -> Result<Vec<Cue>, String> {
        use whisper_rs::{FullParams, SamplingStrategy};
        let mut state = self.ctx.create_state().map_err(|e| format!("{e:?}"))?;
        let mut p = FullParams::new(SamplingStrategy::Greedy { best_of: 2 });
        p.set_n_threads(threads as i32);
        p.set_language(Some(lang));
        p.set_translate(false);
        p.set_print_special(false);
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_timestamps(false);
        p.set_suppress_nst(true);
        // Lignes courtes, coupées entre deux mots, comme de vrais sous-titres.
        p.set_token_timestamps(true);
        p.set_max_len(84);
        p.set_split_on_word(true);
        let prompt = prompt(words);
        if !prompt.is_empty() { p.set_initial_prompt(&prompt); }
        p.set_progress_callback_safe(progress);
        // « Arrêter » : whisper.cpp demande régulièrement s'il doit s'interrompre.
        unsafe extern "C" fn abort(data: *mut std::ffi::c_void) -> bool {
            unsafe { (*(data as *const AtomicBool)).load(Ordering::Relaxed) }
        }
        unsafe {
            p.set_abort_callback(Some(abort));
            p.set_abort_callback_user_data(Arc::as_ptr(&cancel) as *mut std::ffi::c_void);
        }
        let result = state.full(p, samples);
        if cancel.load(Ordering::Relaxed) { return Err("Arrêté".into()); }
        result.map_err(|e| format!("Whisper : {e:?}"))?;
        let mut cues = Vec::new();
        for s in state.as_iter() {
            let text = s.to_str_lossy().map(|t| t.trim().to_string()).unwrap_or_default();
            if text.is_empty() || s.no_speech_probability() > 0.8 { continue; }
            let low = text.to_lowercase();
            if INVENTED.iter().any(|w| low.contains(w)) || low.trim_matches(|c: char| !c.is_alphanumeric()).is_empty() { continue; }
            cues.push((s.start_timestamp(), s.end_timestamp(), text));
        }
        Ok(cues)
    }
}

/// Mots à privilégier -> amorce donnée à Whisper (il reprend leur orthographe).
pub fn prompt(words: &str) -> String {
    let list: Vec<&str> = words.split([',', ';', '\n']).map(str::trim).filter(|w| !w.is_empty()).collect();
    if list.is_empty() { String::new() } else { format!("{}.", list.join(", ")) }
}

fn stamp(cs: i64) -> String {
    let ms = cs.max(0) * 10;
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

/// Texte coupé en deux lignes au plus, au milieu, entre deux mots.
fn wrap(text: &str) -> String {
    if text.chars().count() <= 42 { return text.to_string(); }
    let half = text.len() / 2;
    let cut = text.char_indices().filter(|(_, c)| *c == ' ').map(|(i, _)| i).min_by_key(|&i| (i as i64 - half as i64).abs());
    match cut { Some(i) => format!("{}\r\n{}", &text[..i], text[i + 1..].trim_start()), None => text.to_string() }
}

pub fn to_srt(cues: &[Cue]) -> String {
    let mut out = String::new();
    for (n, (a, b, text)) in cues.iter().enumerate() {
        let b = (*b).max(*a + 50);
        out.push_str(&format!("{}\r\n{} --> {}\r\n{}\r\n\r\n", n + 1, stamp(*a), stamp(b), wrap(text)));
    }
    out
}

/// Sous-titres générés par l'application (noms de fichiers), pour la colonne « Générés ».
fn registry_path() -> PathBuf { dirs::config_dir().unwrap_or_default().join("JW-Video-Downloader").join("sous-titres-generes.json") }

fn registry() -> &'static Mutex<HashSet<String>> {
    static R: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(fs::read_to_string(registry_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()))
}

fn key(srt: &Path) -> String { srt.file_name().map_or(String::new(), |n| n.to_string_lossy().to_lowercase()) }

pub fn mark(srt: &Path) {
    let Ok(mut set) = registry().lock() else { return };
    set.insert(key(srt));
    if let Ok(text) = serde_json::to_string_pretty(&*set) { let _ = fs::write(registry_path(), text); }
}

/// Des sous-titres générés le restent sous leur nouveau nom.
pub fn renamed(from: &Path, to: &Path) { if is_generated(from) { mark(to); } }

/// Nom d'origine jw.org entre parenthèses (« (pkon_F_035_r720P) ») : il reste après un renommage.
fn origin(name: &str) -> Option<&str> {
    let (_, rest) = name.rsplit_once('(')?;
    let code = rest.split(')').next()?;
    code.contains("_r").then_some(code)
}

pub fn is_generated(srt: &Path) -> bool {
    let Ok(set) = registry().lock() else { return false };
    let k = key(srt);
    set.contains(&k) || origin(&k).map_or(false, |c| set.iter().any(|x| origin(x) == Some(c)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn power() {
        assert_eq!([2, 4, 8, 16, 32].map(|n| super::threads("econome", n)), [1, 1, 2, 4, 4]);
        assert_eq!([1, 4, 8, 16, 32].map(|n| super::threads("equilibre", n)), [1, 2, 4, 8, 8]);
        assert_eq!([1, 4, 8, 16].map(|n| super::threads("maximum", n)), [1, 4, 8, 8]);
        assert_eq!(super::model_key("turbo"), "turbo");
        assert_eq!(super::model_key("autre"), "small");
    }

    #[test]
    fn srt() {
        let cues = vec![(0, 250, "Bonjour.".to_string()), (12_345, 12_600, "Une phrase un peu longue qui doit être coupée en deux lignes.".to_string())];
        let s = super::to_srt(&cues);
        assert!(s.starts_with("1\r\n00:00:00,000 --> 00:00:02,500\r\nBonjour.\r\n\r\n2\r\n00:02:03,450 --> 00:02:06,000\r\n"));
        assert!(s.contains("coupée\r\n") || s.lines().count() == 9);
        assert_eq!(super::prompt(" Jéhovah, Béthel ;\nArmaguédon "), "Jéhovah, Béthel, Armaguédon.");
        assert_eq!(super::language("F"), "fr");
        assert_eq!(super::origin("titre (pkon_f_035_r720p).srt"), Some("pkon_f_035_r720p"));
        assert_eq!(super::origin("titre (2024).srt"), None);
    }
}
