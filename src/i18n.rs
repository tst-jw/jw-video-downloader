//! Langue de l'interface. Le français sert de clé ; les traductions sont dans assets/traductions.txt.
use std::{collections::HashMap, sync::{atomic::{AtomicUsize, Ordering}, OnceLock}};

/// Dans l'ordre des colonnes du fichier.
pub const LANGUAGES: [(&str, &str); 7] = [("fr", "Français"), ("en", "English"), ("es", "Español"), ("pt", "Português"),
    ("de", "Deutsch"), ("it", "Italiano"), ("nl", "Nederlands")];

static CURRENT: AtomicUsize = AtomicUsize::new(0);

fn table() -> &'static HashMap<&'static str, Vec<&'static str>> {
    static TABLE: OnceLock<HashMap<&'static str, Vec<&'static str>>> = OnceLock::new();
    TABLE.get_or_init(|| {
        include_str!("../assets/traductions.txt").lines().skip(1).map(|line| {
            let mut cells = line.split('¦').map(|c| -> &'static str {
                if c.contains("\\n") { Box::leak(c.replace("\\n", "\n").into_boxed_str()) } else { c }
            });
            let key = cells.next().unwrap_or("");
            (key, cells.collect())
        }).collect()
    })
}

/// Texte dans la langue choisie ; en français s'il n'est pas traduit.
pub fn t(fr: &'static str) -> &'static str {
    let text = match CURRENT.load(Ordering::Relaxed) {
        0 => fr,
        n => table().get(fr).and_then(|x| x.get(n - 1)).copied().unwrap_or(fr),
    };
    // « Comme Windows » devient « Comme Linux » ou « Comme macOS ».
    #[cfg(not(windows))]
    let text = crate::unix::words(text);
    text
}

/// Comme `t`, avec {0}, {1}… remplacés par les valeurs.
pub fn tf(fr: &'static str, values: &[&dyn std::fmt::Display]) -> String {
    let mut out = t(fr).to_string();
    for (i, v) in values.iter().enumerate() { out = out.replace(&format!("{{{i}}}"), &v.to_string()); }
    out
}

/// Libellé précédé de son icône.

#[cfg(windows)]
fn windows_language() -> &'static str {
    #[link(name = "kernel32")]
    extern "system" { fn GetUserDefaultUILanguage() -> u16; }
    match unsafe { GetUserDefaultUILanguage() } & 0x3ff {
        0x0c => "fr", 0x0a => "es", 0x16 => "pt", 0x07 => "de", 0x10 => "it", 0x13 => "nl", _ => "en",
    }
}
#[cfg(not(windows))]
fn windows_language() -> &'static str { crate::unix::language() }

/// `code` : « auto » (comme Windows) ou un code de LANGUAGES.
pub fn set(code: &str) {
    let code = if code == "auto" { windows_language() } else { code };
    CURRENT.store(LANGUAGES.iter().position(|l| l.0 == code).unwrap_or(0), Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    #[test]
    fn complete() {
        for (key, values) in super::table() { assert_eq!(values.len(), 6, "{key}"); }
    }
}
