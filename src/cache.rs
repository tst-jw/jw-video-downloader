//! « Vider le cache » : les fichiers de l'application qui peuvent être effacés, avec leur dossier.
//! Jamais proposés : réglages, mémoire des vidéos, registre des sous-titres générés, journaux, et le
//! dossier « Restauration » (il peut contenir des vidéos de l'utilisateur).
use crate::i18n::{t, tf};
use crate::icons::{Icon, Kind};
use crate::panel::{self, card, card_with, hint, Look};
use crate::{catalog::data_dir, extras, theme, whisper, App};
use eframe::egui;
use std::{fs, path::{Path, PathBuf}};

pub(crate) struct Entry {
    title: &'static str,
    help: &'static str,
    folder: PathBuf,
    /// Fichiers ou dossiers à effacer.
    paths: Vec<PathBuf>,
    size: u64,
    checked: bool,
}

pub(crate) struct Window { entries: Vec<Entry>, message: String }

fn size_of(p: &Path) -> u64 {
    let Ok(md) = fs::symlink_metadata(p) else { return 0 };
    if !md.is_dir() { return md.len(); }
    fs::read_dir(p).into_iter().flatten().flatten().map(|e| size_of(&e.path())).sum()
}

/// Les fichiers d'un dossier (pas ses sous-dossiers) portant cette extension.
fn with_extension(dir: &Path, ext: &str) -> Vec<PathBuf> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().map_or(false, |x| x.eq_ignore_ascii_case(ext))).collect()
}

fn entry(title: &'static str, help: &'static str, folder: PathBuf, paths: Vec<PathBuf>, checked: bool) -> Entry {
    let paths: Vec<PathBuf> = paths.into_iter().filter(|p| p.exists()).collect();
    let size = paths.iter().map(|p| size_of(p)).sum();
    Entry { title, help, folder, paths, size, checked }
}

/// Nombre d'éléments sans conséquence, au début de la liste.
const SAFE: usize = 4;

fn entries() -> Vec<Entry> {
    let data = data_dir();
    let temp = std::env::temp_dir();
    let models = whisper::dir();
    let exe = crate::update::exe().unwrap_or_default();
    let beside = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    vec![
        entry("Cache de jw.org", "Listes de vidéos lues sur jw.org, gardées 24 h. Elles seront relues sur internet.",
            data.join("cache"), vec![data.join("cache")], true),
        entry("Fichiers temporaires des exports PDF", "Restes de la création des PDF. Ils ne servent plus.",
            if temp.join("JW-Video-Downloader").is_dir() { temp.join("JW-Video-Downloader") } else { temp.clone() },
            vec![temp.join("JW-Video-Downloader"), temp.join("JW-Video-Downloader-sous-titres.docx")], true),
        entry("Restes de mise à jour", "Ancien programme (.old) ou mise à jour inachevée (.new), à côté de l'application.",
            beside, vec![exe.with_extension("old"), exe.with_extension("new")], true),
        entry("Modèles Whisper inachevés", "Téléchargements de modèles interrompus (.part).",
            models.clone(), with_extension(&models, "part"), true),
        entry("Empreintes des vidéos", "Accélèrent le contrôle des fichiers. Sans elles, le prochain contrôle complet sera long.",
            data.clone(), vec![data.join("empreintes-v4.tsv")], false),
        entry("Modèles Whisper", "Nécessaires aux sous-titres automatiques. Ils seront téléchargés à nouveau au prochain usage.",
            models.clone(), with_extension(&models, "bin"), false),
    ]
}

fn size_text(b: u64) -> String {
    if b == 0 { t("vide").to_string() }
    else if b < 1048576 { format!("{} Ko", b.div_ceil(1024)) }
    else { format!("{:.1} Mo", b as f64 / 1048576.0) }
}

/// Efface ; renvoie le nombre d'éléments restés en place.
fn remove(paths: &[PathBuf]) -> usize {
    paths.iter().filter(|p| {
        let done = if p.is_dir() { fs::remove_dir_all(p) } else { fs::remove_file(p) };
        done.is_err() && p.exists()
    }).count()
}

/// Lien cliquable vers un dossier.
fn folder_link(ui: &mut egui::Ui, dir: &Path) {
    let link = ui.add_enabled(dir.is_dir(), egui::Link::new(egui::RichText::new(extras::fold(&dir.display().to_string())).size(13.0)));
    if link.on_hover_text(t("Ouvrir ce dossier")).clicked() { extras::open(dir); }
}

impl App {
    pub(crate) fn open_cache_window(&mut self) { self.ui.cache = Some(Window { entries: entries(), message: String::new() }); }

    pub(crate) fn cache_window(&mut self, ctx: &egui::Context) {
        let Some(window) = self.ui.cache.as_mut() else { return };
        let idle = self.busy.is_none();
        let (mut go, mut close, mut open) = (false, false, true);
        let total: u64 = window.entries.iter().filter(|e| e.checked).map(|e| e.size).sum();
        let look = Look { id: "cache", icon: Icon::Broom, title: t("Vider le cache"), head: t("Que faut-il effacer ?"), size: [912.0, 606.0], scroll: true };
        panel::window(ctx, look, &mut open, |ui| {
            panel::figure(ui, size_text(total), t("à libérer, effacés tout de suite, sans passer par la corbeille"));
            panel::rule(ui);
            panel::note(ui, t("Toujours conservés : réglages, mémoire des vidéos, sous-titres générés, journaux et fichiers en attente de la corbeille."));
            folder_link(ui, &data_dir());
            if let Some(local) = whisper::dir().parent() { folder_link(ui, local); }
        }, |ui| {
            if !window.message.is_empty() { card(ui, "", |ui| ui.label(theme::bold(ui, window.message.as_str()))); }
            // Les deux derniers éléments servent encore à l'application.
            let (safe, useful) = window.entries.split_at_mut(SAFE);
            for (title, list) in [("Sans conséquence", safe), ("Utile : sera recréé ou téléchargé à nouveau", useful)] {
                let size: u64 = list.iter().map(|e| e.size).sum();
                card_with(ui, t(title), &size_text(size), |ui| for e in list {
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(e.size > 0, |ui| theme::checkbox(ui, &mut e.checked, theme::bold(ui, t(e.title))));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(size_text(e.size)));
                    });
                    ui.horizontal_top(|ui| {
                        ui.add_space(20.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            hint(ui, t(e.help));
                            folder_link(ui, &e.folder);
                        });
                    });
                });
            }
        }, |ui| {
            close = extras::close_button(ui);
            go = theme::button(ui, idle && total > 0, Icon::Broom, &tf("Effacer ({0})", &[&size_text(total)]), Kind::Danger)
                .on_hover_text(t("Effacer les éléments cochés (impossible pendant un travail en cours)")).clicked();
        });
        if go {
            let paths: Vec<PathBuf> = window.entries.iter().filter(|e| e.checked).flat_map(|e| e.paths.clone()).collect();
            let left = remove(&paths);
            window.message = if left == 0 { tf("Cache vidé : {0} libérés.", &[&size_text(total)]) }
                else { tf("{0} élément(s) n'ont pas pu être effacés (fichier en cours d'utilisation ?).", &[&left]) };
            window.entries = entries();
        }
        if close || !open { self.ui.cache = None; }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn never_the_user_files() {
        let data = crate::catalog::data_dir();
        for e in super::entries() {
            for p in e.paths {
                let name = p.to_string_lossy();
                assert!(p != data && !name.contains("Restauration") && !name.ends_with("reglages.json") && !name.contains("memoire-videos"), "{name}");
            }
        }
    }
}
