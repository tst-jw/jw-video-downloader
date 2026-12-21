//! Toutes les actions de l'application, d'où qu'elles viennent : menus, barres de boutons,
//! clic droit ou raccourci clavier. Les actions sur la sélection portent sur les lignes surlignées.
use crate::i18n::{t, tf};
use crate::{actions, convert, extras, keys, plan, set_checked, App};
use eframe::egui;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    // Fichier
    Export, OpenRoot, Quit,
    // Sélection
    CheckAll, UncheckAll, CheckList, UncheckList, CheckMissing, ShowSelection, SelectRows, ExpandAll, CollapseAll,
    // Outils
    Download, Analyse, Verify, News, Links, Convert, Reread, Stop, Activity,
    // Paramètres, aide
    Settings, Guide, FocusFilter, SearchAll,
    // Lignes sélectionnées : plusieurs à la fois
    CheckSel, UncheckSel, ToggleSel, DownloadSel, CopyLinks, CopyLibraryLinks, EmailLinks, DeleteSel,
    // Lignes sélectionnées : une seule
    OpenVideo, OpenJw, OpenLibrary, ShowInFolder, CopyFile, OpenSubs, ConvertSubs,
}

/// Ce que permet la sélection actuelle (pour griser boutons et menus).
pub struct Sel {
    /// Lignes sélectionnées (visibles).
    pub n: usize,
    /// Dont présentes sur le disque.
    pub present: usize,
    /// Une seule ligne, présente sur le disque.
    pub one_file: bool,
    /// Une seule ligne, présente, avec un fichier de sous-titres.
    pub one_subs: bool,
}

impl Cmd {
    /// L'action est-elle possible avec cette sélection ? Sinon, pourquoi (bulle d'aide).
    pub fn allowed(self, s: &Sel) -> Result<(), &'static str> {
        use Cmd::*;
        match self {
            CheckSel | UncheckSel | ToggleSel | DownloadSel | CopyLinks | CopyLibraryLinks | EmailLinks =>
                if s.n == 0 { Err("Sélectionnez une ou plusieurs vidéos dans la liste") } else { Ok(()) },
            DeleteSel => if s.n == 0 { Err("Sélectionnez une ou plusieurs vidéos dans la liste") }
                else if s.present == 0 { Err("Aucune des vidéos sélectionnées n'est sur le disque") } else { Ok(()) },
            OpenJw | OpenLibrary => if s.n == 1 { Ok(()) } else { Err("Sélectionnez une seule vidéo") },
            OpenVideo | ShowInFolder | CopyFile => if s.n != 1 { Err("Sélectionnez une seule vidéo") }
                else if !s.one_file { Err("Cette vidéo n'est pas encore téléchargée") } else { Ok(()) },
            OpenSubs | ConvertSubs => if s.n != 1 { Err("Sélectionnez une seule vidéo") }
                else if !s.one_subs { Err("Pas de fichier de sous-titres pour cette vidéo") } else { Ok(()) },
            _ => Ok(()),
        }
    }

    pub fn shortcut(self) -> Option<egui::KeyboardShortcut> {
        use Cmd::*;
        Some(match self {
            Export => keys::EXPORT, OpenRoot => keys::OPEN_ROOT, Quit => keys::QUIT,
            CheckAll => keys::CHECK_ALL, UncheckAll => keys::UNCHECK_ALL, ShowSelection => keys::SHOW_SELECTION, SelectRows => keys::SELECT_ROWS,
            Download => keys::DOWNLOAD, Analyse => keys::ANALYSE, Verify => keys::VERIFY, News => keys::NEWS, Links => keys::LINKS,
            Convert => keys::CONVERT, Reread => keys::REREAD, Stop => keys::STOP, Activity => keys::ACTIVITY, Settings => keys::SETTINGS, Guide => keys::GUIDE,
            FocusFilter => keys::FILTER, SearchAll => keys::SEARCH_ALL, ToggleSel => keys::TOGGLE, CopyLinks => keys::COPY_LINKS,
            DeleteSel => keys::DELETE, OpenVideo => keys::OPEN,
            _ => return None,
        })
    }

    /// Libellé avec son icône ; `n` : nombre de vidéos sélectionnées, affiché pour les actions groupables.
    pub fn label(self, n: usize) -> String {
        use Cmd::*;
        let (icon, text) = match self {
            Export => ("📤", "Exporter une liste…"), OpenRoot => ("📂", "Ouvrir le dossier racine"), Quit => ("✖", "Quitter"),
            CheckAll => ("☑", "Tout cocher"), UncheckAll => ("☐", "Tout décocher"), CheckList => ("☑", "Cocher la liste"),
            UncheckList => ("☐", "Décocher la liste"), CheckMissing => ("⬇", "Cocher les non téléchargées"),
            ShowSelection => ("👁", "Voir la sélection"), SelectRows => ("▤", "Sélectionner toutes les lignes"),
            ExpandAll => ("▾", "Tout déplier"), CollapseAll => ("▴", "Tout replier"),
            Download => ("⬇", "Télécharger la sélection"), Analyse => ("🔍", "Analyser le dossier racine"), Verify => ("✔", "Contrôler mes fichiers"),
            News => ("⭐", "Nouvelles vidéos"), Links => ("🔗", "Télécharger un lien jw.org"), Convert => ("🔄", "Convertir des sous-titres…"),
            Reread => ("🔄", "Relire le dossier"), Stop => ("⏹", "Arrêter"), Activity => ("📜", "Activité"), Settings => ("⚙", "Paramètres…"), Guide => ("📖", "Guide"),
            FocusFilter => ("🔎", "Filtrer la liste"), SearchAll => ("🔍", "Chercher dans toutes les vidéos"),
            CheckSel => ("☑", "Cocher"), UncheckSel => ("☐", "Décocher"), ToggleSel => ("☑", "Cocher ou décocher"),
            DownloadSel => ("⬇", "Télécharger"), CopyLinks => ("🔗", "Copier les liens jw.org"), CopyLibraryLinks => ("📋", "Copier les liens JW Library"),
            EmailLinks => ("✉", "Envoyer les liens par e-mail"), DeleteSel => ("🗑", "Supprimer…"),
            OpenVideo => ("▶", "Ouvrir la vidéo"), OpenJw => ("🌐", "Ouvrir sur jw.org"), OpenLibrary => ("📖", "Ouvrir dans JW Library"),
            ShowInFolder => ("📁", "Afficher dans le dossier"), CopyFile => ("📄", "Copier le fichier (pour l'envoyer)"),
            OpenSubs => ("📝", "Ouvrir les sous-titres"), ConvertSubs => ("🔄", "Convertir les sous-titres…"),
        };
        let groupable = matches!(self, CheckSel | UncheckSel | DownloadSel | CopyLinks | CopyLibraryLinks | EmailLinks | DeleteSel);
        if groupable && n > 0 { format!("{icon}  {} ({})", t(text), tf(if n == 1 { "{0} vidéo" } else { "{0} vidéos" }, &[&n])) }
        else { format!("{icon}  {}", t(text)) }
    }
}

/// Entrée de menu : grisée (avec la raison en bulle) si l'action n'est pas possible, raccourci à droite.
pub fn item(ui: &mut egui::Ui, cmd: Cmd, sel: &Sel, enabled: bool, out: &mut Vec<Cmd>) {
    let allowed = cmd.allowed(sel);
    let mut b = egui::Button::new(cmd.label(sel.n));
    if let Some(k) = cmd.shortcut() { b = b.shortcut_text(keys::text(&k)); }
    let r = ui.add_enabled(enabled && allowed.is_ok(), b);
    let r = match allowed { Err(why) => r.on_disabled_hover_text(t(why)), Ok(()) => r };
    if r.clicked() { out.push(cmd); ui.close_menu(); }
}

/// Bouton d'une barre : même règle, raccourci dans la bulle.
pub fn button(ui: &mut egui::Ui, cmd: Cmd, sel: &Sel, enabled: bool, help: &'static str, out: &mut Vec<Cmd>) {
    let allowed = cmd.allowed(sel);
    let r = crate::theme::bar_button(ui, enabled && allowed.is_ok(), cmd.label(sel.n));
    let tip = match cmd.shortcut() { Some(k) => format!("{}  ({})", t(help), keys::text(&k)), None => t(help).to_string() };
    let r = match allowed { Err(why) => r.on_disabled_hover_text(t(why)), Ok(()) => r.on_hover_text(tip) };
    if r.clicked() { out.push(cmd); }
}

/// Menu du clic droit : il agit sur toutes les lignes sélectionnées.
pub fn row_menu(ui: &mut egui::Ui, sel: &Sel, idle: bool, out: &mut Vec<Cmd>) {
    ui.set_min_width(340.0);
    ui.spacing_mut().button_padding = egui::vec2(12.0, 7.0);
    if sel.n > 1 { ui.label(crate::theme::bold(ui, tf("{0} vidéos sélectionnées", &[&sel.n]))); ui.separator(); }
    for c in [Cmd::OpenVideo, Cmd::OpenLibrary, Cmd::OpenJw] { item(ui, c, sel, true, out); }
    ui.separator();
    for c in [Cmd::CheckSel, Cmd::UncheckSel, Cmd::DownloadSel] { item(ui, c, sel, idle || matches!(c, Cmd::CheckSel | Cmd::UncheckSel), out); }
    ui.separator();
    for c in [Cmd::CopyLinks, Cmd::CopyLibraryLinks, Cmd::EmailLinks] { item(ui, c, sel, true, out); }
    ui.separator();
    for c in [Cmd::OpenSubs, Cmd::ConvertSubs, Cmd::CopyFile, Cmd::ShowInFolder] { item(ui, c, sel, true, out); }
    ui.separator();
    item(ui, Cmd::DeleteSel, sel, idle, out);
}

impl App {
    /// Indices des lignes sélectionnées et visibles (le filtre cache les autres).
    pub(crate) fn selected(&self) -> Vec<usize> {
        (0..self.rows.len()).filter(|&i| self.rows[i].selected && extras::matches(&self.rows[i].m.title, &self.ui.filter)).collect()
    }

    pub(crate) fn sel_info(&self) -> Sel {
        let s = self.selected();
        let one = (s.len() == 1).then(|| &self.rows[s[0]]);
        Sel {
            n: s.len(),
            present: s.iter().filter(|&&i| self.rows[i].found.is_some()).count(),
            one_file: one.map_or(false, |r| r.found.is_some()),
            one_subs: one.and_then(|r| r.found.as_deref()).and_then(convert::subtitle_of).is_some(),
        }
    }

    /// Raccourcis clavier de la fenêtre principale (hors saisie de texte pour ceux de la liste).
    pub(crate) fn shortcuts(&mut self, ctx: &egui::Context) {
        // Une fenêtre ouverte garde le clavier pour elle (sauf F1).
        let typing = ctx.wants_keyboard_input();
        let dialog = self.dialog_open();
        use Cmd::*;
        // Les raccourcis avec Maj d'abord : Ctrl+F répondrait aussi à Ctrl+Maj+F.
        let global = [SearchAll, CheckAll, UncheckAll, ShowSelection, Download, Export, OpenRoot, Quit, Links, News, Analyse, Verify, Convert, Settings, Guide, Reread, FocusFilter, Stop];
        let list = [SelectRows, CopyLinks, ToggleSel, DeleteSel, OpenVideo];
        let sel = self.sel_info();
        for c in global {
            if dialog && c != Guide { continue; }
            if typing && !matches!(c, Guide | Stop | Settings | Download) && c != SearchAll { continue; }
            if c == Stop && self.busy.is_none() { continue; }
            if let Some(k) = c.shortcut() { if ctx.input_mut(|i| i.consume_shortcut(&k)) { self.ui.cmds.push(c); } }
        }
        if typing || dialog { return; }
        for c in list {
            if c.allowed(&sel).is_err() && c != SelectRows { continue; }
            if let Some(k) = c.shortcut() { if ctx.input_mut(|i| i.consume_shortcut(&k)) { self.ui.cmds.push(c); } }
        }
    }

    /// Une fenêtre secondaire est ouverte.
    fn dialog_open(&self) -> bool {
        let u = &self.ui;
        u.settings || u.manual || u.about || u.history || u.confirm.is_some() || u.news.is_some() || u.ask_news || u.many.is_some()
            || u.update.is_some() || u.feedback.is_some() || u.notice.is_some() || u.links.is_some() || u.convert.is_some()
            || u.export.is_some() || self.report.is_some()
    }

    /// Lance les commandes demandées pendant l'image.
    pub(crate) fn run_cmds(&mut self, ctx: &egui::Context) {
        for c in std::mem::take(&mut self.ui.cmds) { self.run(ctx, c); }
    }

    fn run(&mut self, ctx: &egui::Context, c: Cmd) {
        use Cmd::*;
        let idle = self.busy.is_none();
        let sel = self.selected();
        let first = sel.first().map(|&i| &self.rows[i]);
        let lang = self.s.langue.clone();
        let filter = self.ui.filter.clone();
        let shown = |r: &crate::Row| extras::matches(&r.m.title, &filter);
        match c {
            Export => if idle { self.ui.export = Some((crate::export::Source::Shown, crate::export::Filter::All, true, true)); },
            OpenRoot => {
                let p = PathBuf::from(self.s.dossier.trim());
                if p.is_dir() { extras::open(&p); } else { self.status = t("Le dossier racine n'existe pas encore.").into(); }
            }
            Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            CheckAll => {
                // Toutes les vidéos de toutes les catégories (même celles pas encore ouvertes).
                for n in &mut self.roots { set_checked(n, true); }
                self.excluded.clear();
                // Une liste libre (recherche, liens…) : ses vidéos sont cochées une à une.
                if self.rows_key.is_empty() { for r in &self.rows { self.chosen.insert(r.m.key.clone(), (r.m.clone(), r.path.clone())); } }
                self.sync_rows();
                self.status.clear();
            }
            UncheckAll => { self.clear_selection(); self.status.clear(); }
            CheckList => for r in self.rows.iter_mut().filter(|r| shown(r)) { r.checked = true; },
            UncheckList => for r in self.rows.iter_mut().filter(|r| shown(r)) { r.checked = false; },
            CheckMissing => for r in self.rows.iter_mut().filter(|r| shown(r)) { r.checked = r.found.is_none() && r.size > 0; },
            ShowSelection => self.show_selection(),
            SelectRows => for r in self.rows.iter_mut() { r.selected = shown(r); },
            ExpandAll => crate::view::expand_all(&mut self.roots),
            CollapseAll => crate::view::collapse(ctx, &mut self.roots),
            Download => if idle { self.start_download(); },
            Analyse => if idle { self.start_analysis(); },
            Verify => if idle { self.start_verify(); },
            News => if idle { self.start_news(false); },
            Links => if idle { self.ui.links = Some(String::new()); },
            Convert => self.ui.convert = Some((String::new(), true, true, String::new())),
            Reread => self.reread(),
            Stop => if let Some(b) = &self.busy { b.store(true, std::sync::atomic::Ordering::Relaxed); self.note(t("Arrêt demandé…")); },
            Activity => self.ui.activity = true,
            Settings => if idle { self.open_settings(0); },
            Guide => self.ui.manual = true,
            FocusFilter => self.ui.focus_filter = true,
            SearchAll => if idle { self.start_search(); },
            CheckSel => for &i in &sel { self.rows[i].checked = true; },
            UncheckSel => for &i in &sel { self.rows[i].checked = false; },
            ToggleSel => {
                let v = !sel.iter().all(|&i| self.rows[i].checked);
                for &i in &sel { self.rows[i].checked = v; }
            }
            DownloadSel => if idle {
                let videos = sel.iter().map(|&i| (self.rows[i].m.clone(), self.rows[i].path.clone())).collect();
                let jobs = plan::jobs(&self.s, videos);
                self.planned(jobs);
            },
            CopyLinks | CopyLibraryLinks => {
                let text: Vec<String> = sel.iter().map(|&i| {
                    let k = &self.rows[i].m.key;
                    if c == CopyLinks { actions::link(&lang, k) } else { actions::library_link(&lang, k) }
                }).collect();
                ctx.output_mut(|o| o.copied_text = text.join("\n"));
                self.status = tf("{0} lien(s) copié(s).", &[&text.len()]);
            }
            EmailLinks => {
                let (subject, body) = match sel.as_slice() {
                    [i] => (self.rows[*i].m.title.clone(), actions::library_link(&lang, &self.rows[*i].m.key)),
                    _ => (t("Vidéos de jw.org").to_string(), sel.iter().map(|&i| format!("{}\n{}", self.rows[i].m.title, actions::library_link(&lang, &self.rows[i].m.key))).collect::<Vec<_>>().join("\n\n")),
                };
                actions::launch(&format!("mailto:?subject={}&body={}", actions::encode(&subject), actions::encode(&body)));
            }
            DeleteSel => if idle {
                let files: Vec<PathBuf> = sel.iter().filter_map(|&i| self.rows[i].found.clone()).collect();
                match files.as_slice() {
                    [] => self.status = t("Aucune des vidéos sélectionnées n'est sur le disque.").into(),
                    [one] => ctx.data_mut(|d| d.insert_temp(actions::delete_id(), one.clone())),
                    _ => self.ui.many = Some((files, 0)),
                }
            },
            OpenVideo => if let Some(p) = first.and_then(|r| r.found.clone()) { extras::open(&p); },
            OpenJw => if let Some(r) = first { ctx.open_url(egui::OpenUrl::new_tab(actions::link(&lang, &r.m.key))); },
            OpenLibrary => if let Some(r) = first { actions::launch(&format!("jwlibrary:///finder?srcid=jwlshare&wtlocale={lang}&lank={}", r.m.key)); },
            ShowInFolder => if let Some(p) = first.and_then(|r| r.found.clone()) { actions::show_file(&p); },
            CopyFile => if let Some(p) = first.and_then(|r| r.found.clone()) { actions::copy_file(&p); self.status = t("Fichier copié : collez-le dans un e-mail ou une messagerie.").into(); },
            OpenSubs => if let Some(f) = first.and_then(|r| r.found.as_deref()).and_then(convert::subtitle_of) { convert::edit(&self.s, &f); },
            ConvertSubs => if let Some(f) = first.and_then(|r| r.found.as_deref()).and_then(convert::subtitle_of) {
                self.ui.convert = Some((f.display().to_string(), true, true, String::new()));
            },
        }
    }
}

/// Petit bouton à icône seule (actions à une vidéo), son nom en bulle.
pub fn icon(ui: &mut egui::Ui, cmd: Cmd, sel: &Sel, help: &'static str, out: &mut Vec<Cmd>) {
    let allowed = cmd.allowed(sel);
    let glyph = cmd.label(0).split_whitespace().next().unwrap_or("").to_string();
    let b = egui::Button::new(egui::RichText::new(glyph).size(16.0)).min_size(egui::vec2(36.0, 32.0));
    let r = crate::theme::raised(ui, allowed.is_ok(), b);
    let tip = match cmd.shortcut() { Some(k) => format!("{}  ({})", t(help), keys::text(&k)), None => t(help).to_string() };
    let r = match allowed { Err(why) => r.on_disabled_hover_text(format!("{tip}\n{}", t(why))), Ok(()) => r.on_hover_text(tip) };
    if r.clicked() { out.push(cmd); }
}
