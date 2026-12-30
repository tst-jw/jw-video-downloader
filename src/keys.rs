//! Raccourcis clavier : une seule liste, utilisée par les menus (texte affiché) et par la fenêtre.
use eframe::egui::{Key, KeyboardShortcut, Modifiers};

const fn ctrl(k: Key) -> KeyboardShortcut { KeyboardShortcut::new(Modifiers::COMMAND, k) }
const fn ctrl_shift(k: Key) -> KeyboardShortcut { KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), k) }
const fn bare(k: Key) -> KeyboardShortcut { KeyboardShortcut::new(Modifiers::NONE, k) }

pub const DOWNLOAD: KeyboardShortcut = ctrl(Key::D);
pub const EXPORT: KeyboardShortcut = ctrl(Key::E);
pub const OPEN_ROOT: KeyboardShortcut = ctrl(Key::O);
pub const QUIT: KeyboardShortcut = ctrl(Key::Q);
pub const LINKS: KeyboardShortcut = ctrl(Key::L);
pub const NEWS: KeyboardShortcut = ctrl(Key::N);
pub const ANALYSE: KeyboardShortcut = ctrl(Key::R);
pub const VERIFY: KeyboardShortcut = ctrl(Key::K);
pub const ACTIVITY: KeyboardShortcut = ctrl(Key::J);
pub const CONVERT: KeyboardShortcut = ctrl(Key::T);
pub const SETTINGS: KeyboardShortcut = ctrl(Key::Comma);
pub const GUIDE: KeyboardShortcut = bare(Key::F1);
pub const REREAD: KeyboardShortcut = bare(Key::F5);
pub const FILTER: KeyboardShortcut = ctrl(Key::F);
pub const SEARCH_ALL: KeyboardShortcut = ctrl_shift(Key::F);
pub const CHECK_ALL: KeyboardShortcut = ctrl_shift(Key::A);
pub const UNCHECK_ALL: KeyboardShortcut = ctrl_shift(Key::D);
pub const SHOW_SELECTION: KeyboardShortcut = ctrl_shift(Key::S);
pub const SELECT_ROWS: KeyboardShortcut = ctrl(Key::A);
pub const COPY_LINKS: KeyboardShortcut = ctrl(Key::C);
pub const TOGGLE: KeyboardShortcut = bare(Key::Space);
pub const OPEN: KeyboardShortcut = bare(Key::Enter);
/// Sur un Mac, la touche « supprimer » est celle du retour arrière.
pub const DELETE: KeyboardShortcut = bare(if cfg!(target_os = "macos") { Key::Backspace } else { Key::Delete });
pub const STOP: KeyboardShortcut = bare(Key::Escape);

/// Texte affiché dans les menus et les bulles, à la française : « Ctrl+Maj+F ».
pub fn text(k: &KeyboardShortcut) -> String {
    let mut out = String::new();
    if k.modifiers.command || k.modifiers.ctrl { out.push_str(if cfg!(target_os = "macos") { "Cmd+" } else { "Ctrl+" }); }
    if k.modifiers.shift { out.push_str("Maj+"); }
    if k.modifiers.alt { out.push_str("Alt+"); }
    out.push_str(match k.logical_key {
        Key::Comma => ",", Key::Space => "Espace", Key::Enter => "Entrée", Key::Delete => "Suppr", Key::Escape => "Échap", Key::Backspace => "Retour arrière",
        other => other.name(),
    });
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        let main = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
        assert_eq!(super::text(&super::SEARCH_ALL), format!("{main}+Maj+F"));
        assert_eq!(super::text(&super::SETTINGS), format!("{main}+,"));
        assert_eq!(super::text(&super::REREAD), "F5");
    }
}
