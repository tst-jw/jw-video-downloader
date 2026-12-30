//! Toutes les actions de l'application, d'où qu'elles viennent : menus, barres de boutons,
//! clic droit ou raccourci clavier. Les actions sur des fichiers portent sur la ligne courante (surlignée)
//! ou, depuis le sous-menu du clic droit, sur les lignes cochées de la liste affichée.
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
    CheckAll, UncheckAll, CheckList, UncheckList, CheckMissing, ShowSelection, ExpandAll, CollapseAll,
    // Outils
    Download, Analyse, Verify, News, Links, Transcribe, Convert, Reread, Stop, Activity,
    // Paramètres, aide
    Settings, Guide, FocusFilter, SearchAll,
    // Ligne courante ou lignes cochées
    ToggleSel, DownloadSel, DownloadSound, CopyLinks, CopyLibraryLinks, EmailLinks, DeleteSel, DeleteKey, GenerateSubs, DownloadSubs, ExportSel,
    // Ligne courante seulement
    OpenVideo, OpenJw, OpenLibrary, ShowInFolder, CopyFile, OpenSubs, ConvertSubs,
}

/// Identifiants de toutes les fenêtres (pour Échap).
const WINDOWS: [&str; 28] = ["move_videos", "report", "video_title", "confirm", "news_ask", "news_result", "activity", "settings", "notice", "guide", "about",
    "links", "export", "delete", "which", "many", "convert", "feedback", "update", "journal_delete", "journal_convert", "transcribe", "history", "cache",
    "library", "reorder", "subs", "whats_new"];

/// Ce que permettent des lignes (la courante, ou les cochées) : pour griser boutons et menus.
pub struct Sel {
    /// Nombre de lignes.
    pub n: usize,
    /// Dont présentes sur le disque.
    pub present: usize,
    /// Toutes ces lignes sont déjà sur le disque.
    pub all_present: bool,
    /// Vidéos parmi elles dont le son n'est pas sur le disque.
    pub no_sound: usize,
    /// Une seule ligne, présente sur le disque.
    pub one_file: bool,
    /// Une seule ligne, dont le fichier présent est un son (audio ou son seul).
    pub audio: bool,
    /// Une seule ligne, présente, avec un fichier de sous-titres.
    pub one_subs: bool,
    /// Présentes et sans aucun sous-titre (ni sur jw.org ni sur le PC) : Whisper peut en générer.
    pub gen: usize,
    /// Présentes, sans fichier de sous-titres alors que jw.org en propose.
    pub missing_subs: usize,
}

impl Cmd {
    /// L'action est-elle possible sur ces lignes ? Sinon, pourquoi (bulle d'aide).
    pub fn allowed(self, s: &Sel) -> Result<(), &'static str> {
        use Cmd::*;
        match self {
            DownloadSel => if s.n == 0 { Err("Cliquez d'abord sur un fichier de la liste") }
                else if s.all_present { Err("Déjà téléchargée : rien à télécharger") } else { Ok(()) },
            DownloadSound => if s.n == 0 { Err("Cliquez d'abord sur un fichier de la liste") }
                else if s.no_sound == 0 { Err("L'audio est déjà sur le disque") } else { Ok(()) },
            ToggleSel | CopyLinks | CopyLibraryLinks | EmailLinks | ExportSel =>
                if s.n == 0 { Err("Cliquez d'abord sur un fichier de la liste") } else { Ok(()) },
            DeleteSel => if s.n == 0 { Err("Cliquez d'abord sur un fichier de la liste") }
                else if s.present == 0 { Err(if s.n == 1 { "Ce fichier n'est pas encore téléchargé" } else { "Aucun de ces fichiers n'est sur le disque" }) } else { Ok(()) },
            OpenJw | OpenLibrary => if s.n == 1 { Ok(()) } else { Err("Cliquez d'abord sur un fichier de la liste") },
            OpenVideo | ShowInFolder | CopyFile => if s.n != 1 { Err("Cliquez d'abord sur un fichier de la liste") }
                else if !s.one_file { Err("Ce fichier n'est pas encore téléchargé") } else { Ok(()) },
            OpenSubs | ConvertSubs => if s.n != 1 { Err("Cliquez d'abord sur un fichier de la liste") }
                else if !s.one_subs { Err("Pas de fichier de sous-titres pour cette vidéo") } else { Ok(()) },
            DownloadSubs => if s.n == 0 { Err("Cliquez d'abord sur un fichier de la liste") }
                else if s.missing_subs == 0 { Err("Seulement pour une vidéo sans fichier de sous-titres, quand jw.org en propose") } else { Ok(()) },
            GenerateSubs => if s.n == 0 { Err("Cliquez d'abord sur un fichier de la liste") }
                else if s.gen == 0 { Err("Seulement pour une vidéo téléchargée qui n'a aucun sous-titre, ni sur jw.org ni sur le PC") } else { Ok(()) },
            _ => Ok(()),
        }
    }

    pub fn shortcut(self) -> Option<egui::KeyboardShortcut> {
        use Cmd::*;
        Some(match self {
            Export => keys::EXPORT, OpenRoot => keys::OPEN_ROOT, Quit => keys::QUIT,
            CheckAll => keys::CHECK_ALL, UncheckAll => keys::UNCHECK_ALL, ShowSelection => keys::SHOW_SELECTION, CheckList => keys::SELECT_ROWS,
            Download => keys::DOWNLOAD, Analyse => keys::ANALYSE, Verify => keys::VERIFY, News => keys::NEWS, Links => keys::LINKS,
            Convert => keys::CONVERT, Reread => keys::REREAD, Stop => keys::STOP, Activity => keys::ACTIVITY, Settings => keys::SETTINGS, Guide => keys::GUIDE,
            FocusFilter => keys::FILTER, SearchAll => keys::SEARCH_ALL, ToggleSel => keys::TOGGLE, CopyLinks => keys::COPY_LINKS,
            DeleteSel | DeleteKey => keys::DELETE, OpenVideo => keys::OPEN,
            _ => return None,
        })
    }

    pub fn label(self) -> String {
        use Cmd::*;
        let text = match self {
            Export => "Exporter une liste…", OpenRoot => "Ouvrir le dossier racine", Quit => "Quitter",
            CheckAll => "Tout cocher", UncheckAll => "Tout décocher", CheckList => "Cocher la liste",
            UncheckList => "Décocher la liste", CheckMissing => "Cocher les non téléchargées",
            ShowSelection => "Voir les fichiers cochés",
            ExpandAll => "Tout déplier", CollapseAll => "Tout replier",
            Download => "Télécharger les fichiers cochés", Analyse => "Analyser le dossier racine", Verify => "Contrôler mes fichiers",
            News => "Nouveautés", Links => "Télécharger un lien jw.org", Transcribe => "Transcription d'une vidéo…", Convert => "Convertir des sous-titres…",
            Reread => "Relire le dossier", Stop => "Arrêter", Activity => "Activité", Settings => "Paramètres…", Guide => "Guide",
            FocusFilter => "Filtrer la liste", SearchAll => "Chercher partout",
            ToggleSel => "Cocher ou décocher",
            DownloadSel => "Télécharger", DownloadSound => "Télécharger l'audio seul", CopyLinks => "Copier les liens jw.org", CopyLibraryLinks => "Copier les liens JW Library",
            EmailLinks => "Envoyer les liens par e-mail", DeleteSel | DeleteKey => "Supprimer…",
            OpenVideo => "Ouvrir la vidéo", OpenJw => "Ouvrir sur jw.org", OpenLibrary => "Ouvrir dans JW Library",
            ShowInFolder => "Afficher dans le dossier", CopyFile => "Copier le fichier (pour l'envoyer)",
            OpenSubs => "Ouvrir les sous-titres", GenerateSubs => "Générer les sous-titres", DownloadSubs => "Télécharger les sous-titres", ExportSel => "Exporter en Excel", ConvertSubs => "Convertir les sous-titres…",
        };
        t(text).to_string()
    }

    /// Icône de la pastille (menus, clic droit, boutons).
    pub fn icon(self) -> Icon {
        use Cmd::*;
        match self {
            Export | ExportSel => Icon::Upload, OpenRoot => Icon::Folder, Quit => Icon::Exit,
            CheckAll | CheckList | ToggleSel => Icon::BoxCheck, UncheckAll | UncheckList => Icon::BoxX, CheckMissing => Icon::Download,
            ShowSelection => Icon::Eye, ExpandAll => Icon::Expand, CollapseAll => Icon::Collapse,
            Download | DownloadSel | DownloadSound | DownloadSubs => Icon::Download, Analyse => Icon::Search, Verify => Icon::Check, News => Icon::Star, Links | CopyLinks => Icon::Link,
            Transcribe => Icon::Mic, Convert | ConvertSubs => Icon::Swap, Reread => Icon::Refresh, Stop => Icon::Stop, Activity => Icon::Log,
            Settings => Icon::Gear, Guide | OpenLibrary => Icon::Book, FocusFilter => Icon::Filter, SearchAll => Icon::SearchAll,
            CopyLibraryLinks => Icon::CopyBook, EmailLinks => Icon::Mail, DeleteSel | DeleteKey => Icon::Trash, GenerateSubs => Icon::Mic,
            OpenVideo => Icon::Play, OpenJw => Icon::Globe, ShowInFolder => Icon::ShowFolder, CopyFile => Icon::Copy, OpenSubs => Icon::Cc,
        }
    }

    /// Couleur de la pastille : rouge pour supprimer, violet pour Whisper.
    pub fn kind(self) -> Kind {
        match self { Cmd::DeleteSel | Cmd::DeleteKey => Kind::Danger, Cmd::GenerateSubs | Cmd::Transcribe => Kind::Violet, _ => Kind::Normal }
    }
}

/// Entrée de menu : grisée (avec la raison en bulle) si l'action n'est pas possible, raccourci à droite.
pub fn item(ui: &mut egui::Ui, cmd: Cmd, sel: &Sel, enabled: bool, out: &mut Vec<Cmd>) {
    let label = if cmd == Cmd::OpenVideo && sel.audio { t("Ouvrir l'audio").to_string() } else { cmd.label() };
    named(ui, cmd, &label, cmd.shortcut(), sel, enabled, out);
}

/// La même, avec un autre libellé.
fn named(ui: &mut egui::Ui, cmd: Cmd, label: &str, key: Option<egui::KeyboardShortcut>, sel: &Sel, enabled: bool, out: &mut Vec<Cmd>) {
    let allowed = cmd.allowed(sel);
    let r = theme::menu_item(ui, cmd.icon(), label, key.map(|k| keys::text(&k)), enabled && allowed.is_ok(), cmd.kind());
    let r = match allowed { Err(why) => r.on_disabled_hover_text(t(why)), Ok(()) => r };
    if r.clicked() { out.push(cmd); ui.close_menu(); }
}

/// Choix en tête du menu : ce fichier (`false`) ou les fichiers cochés. Remis à « ce fichier » à chaque clic droit.
pub fn menu_scope() -> egui::Id { egui::Id::new("row_menu_scope") }

/// Menu du clic droit sur une ligne (`sel`). Si elle est cochée et que la liste en compte plusieurs
/// (`ticked`), un choix en tête fait porter les mêmes actions sur les fichiers cochés (mises dans `many`).
/// Pas de sous-menu : faute de place à droite, il recouvrirait le menu et un clic lancerait une action.
pub fn row_menu(ui: &mut egui::Ui, sel: &Sel, ticked: Option<&Sel>, idle: bool, out: &mut Vec<Cmd>, many: &mut Vec<Cmd>) {
    ui.set_min_width(300.0);
    ui.spacing_mut().button_padding = egui::vec2(8.0, 3.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    let mut on_ticked = ticked.is_some() && ui.data(|d| d.get_temp::<bool>(menu_scope())).unwrap_or(false);
    if let Some(ticked) = ticked {
        crate::panel::segments(ui, &mut on_ticked, &[(false, t("Ce fichier")), (true, &tf("Les {0} cochés", &[&ticked.n]))]);
        ui.data_mut(|d| d.insert_temp(menu_scope(), on_ticked));
        ui.separator();
    }
    // Les actions qui suivent visent le choix fait en tête.
    let (target, list) = match ticked { Some(x) if on_ticked => (x, &mut *many), _ => (sel, &mut *out) };
    if !on_ticked {
        for c in [Cmd::OpenVideo, Cmd::OpenLibrary, Cmd::OpenJw] { item(ui, c, target, true, list); }
        ui.separator();
    }
    item(ui, Cmd::DownloadSel, target, idle, list);
    item(ui, Cmd::DownloadSound, target, idle, list);
    ui.separator();
    for c in [Cmd::CopyLinks, Cmd::CopyLibraryLinks, Cmd::EmailLinks] { item(ui, c, target, true, list); }
    item(ui, Cmd::ExportSel, target, idle, list);
    ui.separator();
    item(ui, Cmd::DownloadSubs, target, idle, list);
    item(ui, Cmd::GenerateSubs, target, idle, list);
    if !on_ticked {
        for c in [Cmd::OpenSubs, Cmd::ConvertSubs, Cmd::CopyFile, Cmd::ShowInFolder] { item(ui, c, target, true, list); }
    }
    ui.separator();
    // Les deux suppressions restent toujours visibles : aucun doute sur ce qui partira.
    let Some(ticked) = ticked else { item(ui, Cmd::DeleteSel, sel, idle, out); return };
    named(ui, Cmd::DeleteSel, t(if sel.audio { "Supprimer cet audio…" } else { "Supprimer cette vidéo…" }), Some(keys::DELETE), sel, idle, out);
    let label = if ticked.present > 1 { tf("Supprimer les {0} fichiers cochés…", &[&ticked.present]) } else { t("Supprimer le fichier coché présent…").to_string() };
    named(ui, Cmd::DeleteSel, &label, None, ticked, idle, many);
}

impl App {
    /// La ligne courante, si elle est affichée (le filtre cache les autres).
    pub(crate) fn selected(&self) -> Vec<usize> {
        (0..self.rows.len()).filter(|&i| self.rows[i].selected && extras::matches(&self.rows[i].m.title, &self.ui.filter)).collect()
    }

    /// Les lignes cochées de la liste affichée.
    pub(crate) fn ticked(&self) -> Vec<usize> {
        (0..self.rows.len()).filter(|&i| self.rows[i].checked && extras::matches(&self.rows[i].m.title, &self.ui.filter)).collect()
    }

    /// La ligne courante est cochée, avec d'autres : ses actions peuvent aussi viser les cochées.
    fn among_ticked(&self) -> bool { self.selected().first().is_some_and(|&i| self.rows[i].checked) && self.ticked().len() > 1 }

    pub(crate) fn sel_info(&self) -> Sel { self.sel_of(self.selected()) }

    pub(crate) fn sel_of(&self, s: Vec<usize>) -> Sel {
        let one = (s.len() == 1).then(|| &self.rows[s[0]]);
        Sel {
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
        let list = [CheckList, CopyLinks, ToggleSel, DeleteKey, OpenVideo];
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
            if c.allowed(&sel).is_err() { continue; }
            if let Some(k) = c.shortcut() { if ctx.input_mut(|i| i.consume_shortcut(&k)) {
                // Ctrl+C depuis une ligne cochée avec d'autres : les liens de toutes les cochées.
                if c == CopyLinks && self.among_ticked() { self.ui.many_cmds.push(c); } else { self.ui.cmds.push(c); }
            } }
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
        u.settings || !u.whats_new.is_empty() || u.reorder.is_some() || u.move_videos.is_some() || u.subs.is_some() || u.cache.is_some() || u.about || u.history || u.confirm.is_some() || u.news.is_some() || u.ask_news || u.many.is_some() || u.which || u.journal_delete.is_some() || u.journal_convert.is_some() || u.transcribe.is_some()
            || u.update.is_some() || u.feedback.is_some() || u.notice.is_some() || u.links.is_some() || u.convert.is_some()
            || u.export.is_some() || (u.report_open && self.report.is_some())
            // Suppression d'une seule vidéo : la demande est gardée dans egui (voir delete_window).
            || ctx.data(|d| d.get_temp::<std::path::PathBuf>(crate::actions::delete_id())).is_some()
    }

    /// Lance les commandes demandées pendant l'image.
    pub(crate) fn run_cmds(&mut self, ctx: &egui::Context) {
        let cmds = std::mem::take(&mut self.ui.cmds);
        let many = std::mem::take(&mut self.ui.many_cmds);
        let any = !cmds.is_empty() || !many.is_empty();
        for c in cmds { self.run(ctx, c, false); }
        for c in many { self.run(ctx, c, true); }
        // Les cases changées par une commande doivent entrer dans la sélection, sinon la prochaine image les efface.
        if any { self.keep_rows(); }
    }

    /// `ticked` : l'action vise les lignes cochées de la liste, et non la ligne courante.
    fn run(&mut self, ctx: &egui::Context, c: Cmd, ticked: bool) {
        use Cmd::*;
        let idle = self.busy.is_none();
        let sel = if ticked { self.ticked() } else { self.selected() };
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
                    [] => self.status = t("Aucun de ces fichiers n'est sur le disque").into(),
                    [one] => ctx.data_mut(|d| d.insert_temp(actions::delete_id(), one.clone())),
                    _ => self.ui.many = Some((files, 0, true, false)),
                }
            },
            // Touche Suppr : la ligne courante, les cochées, ou la question quand les deux sont possibles.
            DeleteKey => if idle {
                let ticked = self.ticked();
                let present = ticked.iter().filter(|&&i| self.rows[i].found.is_some()).count();
                match sel.first() {
                    None => if !ticked.is_empty() { self.run(ctx, DeleteSel, true) },
                    Some(&i) if !self.rows[i].checked || ticked.len() < 2 => self.run(ctx, DeleteSel, false),
                    Some(&i) if self.rows[i].found.is_none() => self.run(ctx, DeleteSel, true),
                    Some(_) if present < 2 => self.run(ctx, DeleteSel, false),
                    Some(_) => self.ui.which = true,
                }
            },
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
