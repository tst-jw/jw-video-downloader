// Adapted directly from Thomas original src/whisper.rs (MIT).
use std::{fs,path::Path,sync::{Arc,atomic::{AtomicBool,Ordering}}};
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
