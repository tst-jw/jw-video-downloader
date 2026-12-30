//! Toutes les actions de l'application, d'où qu'elles viennent : menus, barres de boutons,
//! clic droit ou raccourci clavier. Les actions sur la sélection portent sur les lignes surlignées.
use crate::i18n::{t, tf};
use crate::icons::{Icon, Kind};
use crate::{actions, api, convert, extras, keys, plan, set_checked, sound, theme, App};
use eframe::egui;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    // Fichier
    Export, OpenRoot, Quit,
    // Sélection
    CheckAll, UncheckAll, CheckList, UncheckList, CheckMissing, ShowSelection, SelectRows, ExpandAll, CollapseAll,
    // Outils
    Download, Analyse, Verify, News, Links, Transcribe, Convert, Reread, Stop, Activity,
    // Paramètres, aide
    Settings, Guide, FocusFilter, SearchAll,
    // Lignes sélectionnées : plusieurs à la fois
    ToggleSel, DownloadSel, DownloadSound, CopyLinks, CopyLibraryLinks, EmailLinks, DeleteSel, DeleteChecked, GenerateSubs, DownloadSubs, ExportSel,
    // Lignes sélectionnées : une seule
    OpenVideo, OpenJw, OpenLibrary, ShowInFolder, CopyFile, OpenSubs, ConvertSubs,
}

/// Identifiants de toutes les fenêtres (pour Échap).
const WINDOWS: [&str; 27] = ["move_videos", "report", "video_title", "confirm", "news_ask", "news_result", "activity", "settings", "notice", "guide", "about",
    "links", "export", "delete", "many", "convert", "feedback", "update", "journal_delete", "journal_convert", "transcribe", "history", "cache",
    "library", "reorder", "subs", "whats_new"];

/// Ce que permet la sélection actuelle (pour griser boutons et menus).
pub struct Sel {
    /// Lignes sélectionnées (visibles).
    pub n: usize,
    /// Dont présentes sur le disque.
    pub present: usize,
    /// Toutes les lignes sélectionnées sont déjà sur le disque.
    pub all_present: bool,
    /// Lignes cochées de la liste affichée, et combien d'entre elles sont sur le disque.
    pub checked: usize,
    pub checked_present: usize,
    /// Vidéos sélectionnées dont le son n'est pas sur le disque.
    pub no_sound: usize,
    /// Une seule ligne, présente sur le disque.
    pub one_file: bool,
    /// Une seule ligne, dont le fichier présent est un son (audio ou son seul).
    pub audio: bool,
    /// Une seule ligne, présente, avec un fichier de sous-titres.
    pub one_subs: bool,
    /// Sélectionnées, présentes et sans aucun sous-titre (ni sur jw.org ni sur le PC) : Whisper peut en générer.
    pub gen: usize,
    /// Sélectionnées, présentes, sans fichier de sous-titres alors que jw.org en propose.
    pub missing_subs: usize,
}

impl Cmd {
    /// L'action est-elle possible avec cette sélection ? Sinon, pourquoi (bulle d'aide).
    pub fn allowed(self, s: &Sel) -> Result<(), &'static str> {
        use Cmd::*;
        match self {
            DownloadSel => if s.n == 0 { Err("Sélectionnez un ou plusieurs fichiers dans la liste") }
                else if s.all_present { Err("Déjà téléchargée : rien à télécharger") } else { Ok(()) },
            DownloadSound => if s.n == 0 { Err("Sélectionnez un ou plusieurs fichiers dans la liste") }
                else if s.no_sound == 0 { Err("L'audio est déjà sur le disque") } else { Ok(()) },
            ToggleSel | CopyLinks | CopyLibraryLinks | EmailLinks | ExportSel =>
                if s.n == 0 { Err("Sélectionnez un ou plusieurs fichiers dans la liste") } else { Ok(()) },
            DeleteSel => if s.n == 0 { Err("Sélectionnez un ou plusieurs fichiers dans la liste") }
                else if s.present == 0 { Err("Aucun des fichiers sélectionnés n'est sur le disque") } else { Ok(()) },
            DeleteChecked => if s.checked_present == 0 { Err("Aucun fichier coché n'est présent sur le disque.") } else { Ok(()) },
            OpenJw | OpenLibrary => if s.n == 1 { Ok(()) } else { Err("Sélectionnez un seul fichier") },
            OpenVideo | ShowInFolder | CopyFile => if s.n != 1 { Err("Sélectionnez un seul fichier") }
                else if !s.one_file { Err("Ce fichier n'est pas encore téléchargé") } else { Ok(()) },
            OpenSubs | ConvertSubs => if s.n != 1 { Err("Sélectionnez un seul fichier") }
                else if !s.one_subs { Err("Pas de fichier de sous-titres pour cette vidéo") } else { Ok(()) },
            DownloadSubs => if s.n == 0 { Err("Sélectionnez un ou plusieurs fichiers dans la liste") }
                else if s.missing_subs == 0 { Err("Seulement pour une vidéo sans fichier de sous-titres, quand jw.org en propose") } else { Ok(()) },
            GenerateSubs => if s.n == 0 { Err("Sélectionnez un ou plusieurs fichiers dans la liste") }
                else if s.gen == 0 { Err("Seulement pour une vidéo téléchargée qui n'a aucun sous-titre, ni sur jw.org ni sur le PC") } else { Ok(()) },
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
        let text = match self {
            Export => "Exporter une liste…", OpenRoot => "Ouvrir le dossier racine", Quit => "Quitter",
            CheckAll => "Tout cocher", UncheckAll => "Tout décocher", CheckList => "Cocher la liste",
            UncheckList => "Décocher la liste", CheckMissing => "Cocher les non téléchargées",
            ShowSelection => "Voir la sélection", SelectRows => "Sélectionner toutes les lignes",
            ExpandAll => "Tout déplier", CollapseAll => "Tout replier",
            Download => "Télécharger la sélection", Analyse => "Analyser le dossier racine", Verify => "Contrôler mes fichiers",
            News => "Nouveautés", Links => "Télécharger un lien jw.org", Transcribe => "Transcription d'une vidéo…", Convert => "Convertir des sous-titres…",
            Reread => "Relire le dossier", Stop => "Arrêter", Activity => "Activité", Settings => "Paramètres…", Guide => "Guide",
            FocusFilter => "Filtrer la liste", SearchAll => "Chercher partout",
            ToggleSel => "Cocher ou décocher",
            DownloadSel => "Télécharger", DownloadSound => "Télécharger l'audio seul", CopyLinks => "Copier les liens jw.org", CopyLibraryLinks => "Copier les liens JW Library",
            EmailLinks => "Envoyer les liens par e-mail", DeleteSel => "Supprimer…", DeleteChecked => "Supprimer les fichiers cochés…",
            OpenVideo => "Ouvrir la vidéo", OpenJw => "Ouvrir sur jw.org", OpenLibrary => "Ouvrir dans JW Library",
            ShowInFolder => "Afficher dans le dossier", CopyFile => "Copier le fichier (pour l'envoyer)",
            OpenSubs => "Ouvrir les sous-titres", GenerateSubs => "Générer les sous-titres", DownloadSubs => "Télécharger les sous-titres", ExportSel => "Exporter la sélection en Excel", ConvertSubs => "Convertir les sous-titres…",
        };
        let _ = n;
        t(text).to_string()
    }

    /// Icône de la pastille (menus, clic droit, boutons).
    pub fn icon(self) -> Icon {
        use Cmd::*;
        match self {
            Export | ExportSel => Icon::Upload, OpenRoot => Icon::Folder, Quit => Icon::Exit,
            CheckAll | CheckList | ToggleSel => Icon::BoxCheck, UncheckAll | UncheckList => Icon::BoxX, CheckMissing => Icon::Download,
            ShowSelection => Icon::Eye, SelectRows => Icon::Log, ExpandAll => Icon::Expand, CollapseAll => Icon::Collapse,
            Download | DownloadSel | DownloadSound | DownloadSubs => Icon::Download, Analyse => Icon::Search, Verify => Icon::Check, News => Icon::Star, Links | CopyLinks => Icon::Link,
            Transcribe => Icon::Mic, Convert | ConvertSubs => Icon::Swap, Reread => Icon::Refresh, Stop => Icon::Stop, Activity => Icon::Log,
            Settings => Icon::Gear, Guide | OpenLibrary => Icon::Book, FocusFilter => Icon::Filter, SearchAll => Icon::SearchAll,
            CopyLibraryLinks => Icon::CopyBook, EmailLinks => Icon::Mail, DeleteSel | DeleteChecked => Icon::Trash, GenerateSubs => Icon::Mic,
            OpenVideo => Icon::Play, OpenJw => Icon::Globe, ShowInFolder => Icon::ShowFolder, CopyFile => Icon::Copy, OpenSubs => Icon::Cc,
        }
    }

    /// Couleur de la pastille : rouge pour supprimer, violet pour Whisper.
    pub fn kind(self) -> Kind {
        match self { Cmd::DeleteSel | Cmd::DeleteChecked => Kind::Danger, Cmd::GenerateSubs | Cmd::Transcribe => Kind::Violet, _ => Kind::Normal }
    }
}

/// Entrée de menu : grisée (avec la raison en bulle) si l'action n'est pas possible, raccourci à droite.
pub fn item(ui: &mut egui::Ui, cmd: Cmd, sel: &Sel, enabled: bool, out: &mut Vec<Cmd>) {
    let allowed = cmd.allowed(sel);
    // Suppression de plusieurs fichiers : l'entrée dit combien, et lesquels.
    let label = match cmd {
        Cmd::OpenVideo if sel.audio => t("Ouvrir l'audio").to_string(),
        Cmd::DeleteSel if sel.n > 1 && sel.present > 1 => tf("Supprimer les {0} fichiers sélectionnés…", &[&sel.present]),
        Cmd::DeleteChecked if sel.checked_present > 1 => tf("Supprimer les {0} fichiers cochés…", &[&sel.checked_present]),
        _ => cmd.label(sel.n),
    };
    let r = theme::menu_item(ui, cmd.icon(), &label, cmd.shortcut().map(|k| keys::text(&k)), enabled && allowed.is_ok(), cmd.kind());
    let r = match allowed { Err(why) => r.on_disabled_hover_text(t(why)), Ok(()) => r };
    if r.clicked() { out.push(cmd); ui.close_menu(); }
}

/// Menu du clic droit : il agit sur toutes les lignes sélectionnées. Sur une ligne cochée (`checked`),
/// il propose aussi de supprimer toutes les lignes cochées de la liste.
pub fn row_menu(ui: &mut egui::Ui, sel: &Sel, checked: bool, idle: bool, out: &mut Vec<Cmd>) {
    ui.set_min_width(270.0);
    ui.spacing_mut().button_padding = egui::vec2(8.0, 3.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    for c in [Cmd::OpenVideo, Cmd::OpenLibrary, Cmd::OpenJw] { item(ui, c, sel, true, out); }
    ui.separator();
    item(ui, Cmd::DownloadSel, sel, idle, out);
    item(ui, Cmd::DownloadSound, sel, idle, out);
    ui.separator();
    for c in [Cmd::CopyLinks, Cmd::CopyLibraryLinks, Cmd::EmailLinks] { item(ui, c, sel, true, out); }
    item(ui, Cmd::ExportSel, sel, idle, out);
    ui.separator();
    item(ui, Cmd::DownloadSubs, sel, idle, out);
    item(ui, Cmd::GenerateSubs, sel, idle, out);
    for c in [Cmd::OpenSubs, Cmd::ConvertSubs, Cmd::CopyFile, Cmd::ShowInFolder] { item(ui, c, sel, true, out); }
    ui.separator();
    item(ui, Cmd::DeleteSel, sel, idle, out);
    if checked && sel.checked > 1 { item(ui, Cmd::DeleteChecked, sel, idle, out); }
}

impl App {
    /// Indices des lignes sélectionnées et visibles (le filtre cache les autres).
    pub(crate) fn selected(&self) -> Vec<usize> {
        (0..self.rows.len()).filter(|&i| self.rows[i].selected && extras::matches(&self.rows[i].m.title, &self.ui.filter)).collect()
    }

    pub(crate) fn sel_info(&self) -> Sel {
        let s = self.selected();
        let one = (s.len() == 1).then(|| &self.rows[s[0]]);
        let ticked: Vec<&crate::Row> = self.rows.iter().filter(|r| r.checked && extras::matches(&r.m.title, &self.ui.filter)).collect();
        Sel {
            checked: ticked.len(),
            checked_present: ticked.iter().filter(|r| r.found.is_some()).count(),
            n: s.len(),
            present: s.iter().filter(|&&i| self.rows[i].found.is_some()).count(),
            all_present: !s.is_empty() && s.iter().all(|&i| {
                let r = &self.rows[i];
                // Sous-titres seuls : avec « Document Word », il peut rester à le créer.
                if self.s.subs_only() { return r.m.is_audio() || (r.sub.is_some() && !self.s.st_word); }
                let want = plan::Want::settings(&self.s);
                want.missing(r.file().is_some(), r.sound.is_some(), r.m.is_audio()) == (false, false)
            }),
            no_sound: s.iter().filter(|&&i| !self.rows[i].m.is_audio() && self.rows[i].sound.is_none()).count(),
            audio: one.map_or(false, |r| r.m.is_audio() || r.found.as_deref().is_some_and(sound::is_sound)),
            one_file: one.map_or(false, |r| r.found.is_some()),
            one_subs: one.is_some_and(|r| r.sub.is_some()),
            gen: s.iter().filter(|&&i| crate::subgen::eligible(&self.rows[i])).count(),
            missing_subs: s.iter().filter(|&&i| !self.rows[i].m.is_audio() && self.rows[i].subs == "Disponibles").count(),
        }
    }

    /// Raccourcis clavier de la fenêtre principale (hors saisie de texte pour ceux de la liste).
    pub(crate) fn shortcuts(&mut self, ctx: &egui::Context) {
        // Une fenêtre ouverte garde le clavier pour elle (sauf F1).
        let typing = ctx.wants_keyboard_input();
        let dialog = self.dialog_open(ctx);
        use Cmd::*;
        // Les raccourcis avec Maj d'abord : Ctrl+F répondrait aussi à Ctrl+Maj+F.
        let global = [SearchAll, CheckAll, UncheckAll, ShowSelection, Download, Export, OpenRoot, Quit, Links, News, Analyse, Verify, Convert, Settings, Guide, Reread, FocusFilter, Stop, Activity];
        let list = [SelectRows, CopyLinks, ToggleSel, DeleteSel, OpenVideo];
        let sel = self.sel_info();
        self.escape(ctx);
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

    /// Échap ferme la fenêtre du dessus, comme son bouton « Fermer » ou « Annuler ».
    fn escape(&mut self, ctx: &egui::Context) {
        // Un menu ou une liste déroulante ouverte se ferme d'abord.
        if ctx.memory(|m| m.any_popup_open()) { return; }
        let top = ctx.memory(|m| m.layer_ids().filter(|l| m.areas().visible_last_frame(l) && WINDOWS.iter().any(|w| l.id == egui::Id::new(w))).last());
        let Some(top) = top else { return };
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            ctx.data_mut(|d| d.insert_temp(crate::panel::escape_id(), top.id));
            ctx.request_repaint();
        }
    }

    /// Une fenêtre secondaire est ouverte.
    fn dialog_open(&self, ctx: &egui::Context) -> bool { self.ui.manual || self.asking(ctx) }

    /// Une fenêtre attend une réponse (toutes, sauf le Guide et l'Activité).
    pub(crate) fn asking(&self, ctx: &egui::Context) -> bool {
        let u = &self.ui;
        u.settings || !u.whats_new.is_empty() || u.reorder.is_some() || u.move_videos.is_some() || u.subs.is_some() || u.cache.is_some() || u.about || u.history || u.confirm.is_some() || u.news.is_some() || u.ask_news || u.many.is_some() || u.journal_delete.is_some() || u.journal_convert.is_some() || u.transcribe.is_some()
            || u.update.is_some() || u.feedback.is_some() || u.notice.is_some() || u.links.is_some() || u.convert.is_some()
            || u.export.is_some() || (u.report_open && self.report.is_some())
            // Suppression d'une seule vidéo : la demande est gardée dans egui (voir delete_window).
            || ctx.data(|d| d.get_temp::<std::path::PathBuf>(crate::actions::delete_id())).is_some()
    }

    /// Lance les commandes demandées pendant l'image.
    pub(crate) fn run_cmds(&mut self, ctx: &egui::Context) {
        let cmds = std::mem::take(&mut self.ui.cmds);
        let any = !cmds.is_empty();
        for c in cmds { self.run(ctx, c); }
        // Les cases changées par une commande doivent entrer dans la sélection, sinon la prochaine image les efface.
        if any { self.keep_rows(); }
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
                // La branche « Audio » seulement si le réglage le demande.
                let audio = self.s.inclure_audio;
                for n in &mut self.roots { if audio || n.key != api::AUDIO_ROOT { set_checked(n, true); } }
                self.excluded.clear();
                // Une liste libre (recherche, liens…) : ses vidéos sont cochées une à une.
                if self.rows_key.is_empty() { for r in self.rows.iter().filter(|r| audio || !r.m.is_audio()) { self.chosen.insert(r.m.key.clone(), (r.m.clone(), r.path.clone())); } }
                self.sync_rows();
                self.status.clear();
            }
            UncheckAll => { self.clear_selection(); self.status.clear(); }
            CheckList => for r in self.rows.iter_mut().filter(|r| shown(r)) { r.checked = true; },
            UncheckList => for r in self.rows.iter_mut().filter(|r| shown(r)) { r.checked = false; },
            CheckMissing => {
                let (q, subs) = (self.s.qualite.clone(), self.s.sous_titres);
                let s = self.s.clone();
                for r in self.rows.iter_mut().filter(|r| shown(r)) { r.checked = !r.complete(&s) && r.m.pick(&q, subs).is_some(); }
            }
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
            Transcribe => if idle { self.ui.transcribe = Some((String::new(), true, String::new(), String::new())); },
            Reread => self.reread(),
            Stop => if let Some(b) = &self.busy { b.store(true, std::sync::atomic::Ordering::Relaxed); self.note(t("Arrêt demandé…")); },
            Activity => self.ui.activity = !self.ui.activity,
            Settings => if idle { self.open_settings(0); },
            Guide => self.ui.manual = true,
            FocusFilter => self.ui.focus_filter = true,
            SearchAll => if idle { self.start_search(); },
            ToggleSel => {
                let v = !sel.iter().all(|&i| self.rows[i].checked);
                for &i in &sel { self.rows[i].checked = v; }
            }
            DownloadSel | DownloadSound => if idle {
                let videos = sel.iter().map(|&i| (self.rows[i].m.clone(), self.rows[i].path.clone())).filter(|v| c == DownloadSel || !v.0.is_audio()).collect();
                let want = if c == DownloadSel { plan::Want::settings(&self.s) } else { plan::Want::SOUND };
                let jobs = plan::jobs_for(&self.s, videos, want);
                self.planned(jobs);
            },
            CopyLinks | CopyLibraryLinks => {
                let text: Vec<String> = sel.iter().filter_map(|&i| {
                    let m = &self.rows[i].m;
                    if c == CopyLinks { actions::link(&lang, m) } else { actions::library_link(&lang, m) }
                }).collect();
                ctx.output_mut(|o| o.copied_text = text.join("\n"));
                self.status = tf("{0} lien(s) copié(s).", &[&text.len()]);
            }
            EmailLinks => {
                let link = |i: usize| actions::library_link(&lang, &self.rows[i].m).unwrap_or_default();
                let (subject, body) = match sel.as_slice() {
                    [i] => (self.rows[*i].m.title.clone(), link(*i)),
                    _ => (t("Fichiers de jw.org").to_string(), sel.iter().map(|&i| format!("{}\n{}", self.rows[i].m.title, link(i))).collect::<Vec<_>>().join("\n\n")),
                };
                actions::launch(&format!("mailto:?subject={}&body={}", actions::encode(&subject), actions::encode(&body)));
            }
            DeleteSel => if idle {
                let files: Vec<PathBuf> = sel.iter().filter_map(|&i| self.rows[i].found.clone()).collect();
                match files.as_slice() {
                    [] => self.status = t("Aucun des fichiers sélectionnés n'est sur le disque.").into(),
                    [one] => ctx.data_mut(|d| d.insert_temp(actions::delete_id(), one.clone())),
                    _ => self.ui.many = Some((files, 0, true, false)),
                }
            },
            // La fenêtre des fichiers cochés relit les lignes au moment de confirmer.
            DeleteChecked => if idle { ctx.data_mut(|d| d.insert_temp(actions::many_id(), true)); },
            OpenVideo => if let Some(p) = first.and_then(|r| r.found.clone()) { extras::open(&p); },
            OpenJw => if let Some(r) = first { if let Some(url) = actions::link(&lang, &r.m) { ctx.open_url(egui::OpenUrl::new_tab(url)); } },
            OpenLibrary => if let Some(r) = first { if let Some(url) = actions::library_app(&lang, &r.m) { actions::launch(&url); } },
            ShowInFolder => if let Some(p) = first.and_then(|r| r.found.clone()) { actions::show_file(&p); },
            CopyFile => if let Some(p) = first.and_then(|r| r.found.clone()) { actions::copy_file(&p); self.status = t("Fichier copié : collez-le dans un e-mail ou une messagerie.").into(); },
            OpenSubs => if let Some(f) = first.and_then(|r| r.sub.clone()) { convert::edit(&self.s, &f); },
            ConvertSubs => if let Some(f) = first.and_then(|r| r.sub.clone()) {
                self.ui.convert = Some((f.display().to_string(), true, true, String::new()));
            },
            GenerateSubs => if idle { self.start_subgen(sel); },
            // Présentes ou non, sans toucher aux réglages : la confirmation propose le fichier et le document Word.
            DownloadSubs => if idle {
                let videos = sel.iter().map(|&i| (self.rows[i].m.clone(), self.rows[i].path.clone())).collect();
                let jobs = plan::jobs_for(&self.s, videos, plan::Want::SUBS);
                self.planned(jobs);
            },
            ExportSel => if idle {
                let videos = sel.iter().map(|&i| (self.rows[i].m.clone(), self.rows[i].path.clone())).collect();
                self.export_selection(videos);
            },
        }
    }
}
