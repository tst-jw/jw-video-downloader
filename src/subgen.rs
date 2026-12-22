//! « Générer les sous-titres » : la partie visible de Whisper (lancement, suivi dans « Activité », Paramètres).
use crate::i18n::{t, tf};
use crate::{audio, convert, settings::Settings, whisper, App, Msg, Row};
use eframe::egui::{self, Color32};
use std::{path::PathBuf, sync::{atomic::{AtomicBool, Ordering}, Arc}, thread, time::Instant};

/// Couleur de « Générés » dans la colonne Sous-titres.
pub const VIOLET: Color32 = Color32::from_rgb(130, 50, 190);

/// Mots à privilégier proposés par défaut.
pub const WORDS: &str = "Jéhovah, Jésus-Christ, Témoins de Jéhovah, Béthel, Salle du Royaume, Royaume de Dieu, Armaguédon, \
collège central, proclamateur, pionnier, assemblée régionale, Tour de Garde, Réveillez-vous !, JW Library, jw.org, \
Genèse, Exode, Lévitique, Deutéronome, Ecclésiaste, Ésaïe, Jérémie, Ézéchiel, Osée, Habacuc, Sophonie, Aggée, Zacharie, \
Malachie, Matthieu, Actes, Romains, Corinthiens, Galates, Éphésiens, Philippiens, Colossiens, Thessaloniciens, Timothée, \
Hébreux, Révélation";

/// Whisper peut créer des sous-titres : vidéo sur le disque, sans sous-titres ni sur jw.org ni sur le PC.
pub(crate) fn eligible(r: &Row) -> bool { r.found.is_some() && r.subs == "Aucun" }

pub(crate) enum Event {
    /// Avancement total (0 à 1) et texte de la barre.
    Progress(f32, String),
    /// Ligne du journal « Activité ».
    Note(String),
    /// Fini (ou arrêté) : bilan.
    Done(String),
}

fn clock(secs: f64) -> String { let s = secs.round() as u64; format!("{}:{:02}", s / 60, s % 60) }

fn model_name(key: &str) -> &'static str { if key == "base" { "Rapide" } else { "Précis" } }

impl App {
    pub(crate) fn start_subgen(&mut self, sel: Vec<usize>) {
        let videos: Vec<(String, PathBuf)> = sel.iter().map(|&i| &self.rows[i]).filter(|r| eligible(r))
            .filter_map(|r| Some((r.m.title.clone(), r.found.clone()?))).collect();
        if videos.is_empty() { self.status = t("Aucune vidéo sélectionnée sans sous-titres.").into(); return; }
        self.begin_activity(&tf("Génération des sous-titres (Whisper) : {0} vidéo(s)", &[&videos.len()]));
        let model = if self.s.whisper_modele == "base" { "base" } else { "small" };
        let (words, lang) = (self.s.whisper_mots.clone(), whisper::language(&self.s.langue));
        let cancel = Arc::new(AtomicBool::new(false));
        self.busy = Some(cancel.clone());
        self.progress = (0.0, String::new());
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        thread::spawn(move || {
            let send = move |e: Event| { let _ = tx.send(Msg::Subgen(e)); ctx.request_repaint(); };
            let summary = run(videos, model, &words, lang, cancel, send.clone());
            send(Event::Done(summary));
        });
    }

    pub(crate) fn on_subgen(&mut self, e: Event) {
        match e {
            Event::Progress(f, text) => { self.progress = (f, text.clone()); self.status = text; }
            Event::Note(line) => self.note(line),
            Event::Done(summary) => {
                self.busy = None;
                self.end_activity(&summary);
                self.status = summary.replace('\n', "  ");
                self.refresh();
            }
        }
    }
}

fn run(videos: Vec<(String, PathBuf)>, model: &'static str, words: &str, lang: &'static str, cancel: Arc<AtomicBool>,
       send: impl Fn(Event) + Clone + 'static) -> String {
    let path = match whisper::installed(model) {
        Some(_) => whisper::path(model),
        None => {
            let size = whisper::MODELS.iter().find(|m| m.0 == model).map_or(0, |m| m.2);
            send(Event::Note(tf("Premier usage : téléchargement du modèle « {0} » (environ {1} Mo), une seule fois.", &[&t(model_name(model)), &size])));
            let progress = |got: u64, total: u64| {
                let mo = |b: u64| b / 1_048_576;
                let f = if total > 0 { got as f32 / total as f32 } else { 0.0 };
                send(Event::Progress(f, tf("Modèle Whisper : {0} / {1} Mo", &[&mo(got), &mo(total)])));
            };
            match whisper::download(model, &cancel, &progress) {
                Ok(p) => { send(Event::Note(t("Modèle téléchargé.").into())); p }
                Err(e) => return tf("Sous-titres non générés : {0}", &[&e]),
            }
        }
    };
    send(Event::Note(tf("Chargement du modèle « {0} »…", &[&t(model_name(model))])));
    let engine = match whisper::Engine::load(&path) { Ok(e) => e, Err(e) => return tf("Sous-titres non générés : {0}", &[&e]) };
    let n = videos.len();
    let (mut done, mut failed) = (0, 0);
    for (i, (title, video)) in videos.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) { break; }
        send(Event::Note(format!("[{}/{n}] {title}", i + 1)));
        if convert::subtitle_of(&video).is_some() { send(Event::Note(t("   A déjà des sous-titres : rien n'est fait.").into())); continue; }
        send(Event::Progress(i as f32 / n as f32, tf("Sous-titres {0}/{1} : lecture du son", &[&(i + 1), &n])));
        let started = Instant::now();
        let samples = match audio::read(&video, &cancel) {
            Ok(s) if s.len() > audio::RATE as usize => s,
            Ok(_) => { failed += 1; send(Event::Note(t("   Pas de son dans cette vidéo.").into())); continue; }
            Err(e) => { if cancel.load(Ordering::Relaxed) { break; } failed += 1; send(Event::Note(tf("   Erreur : {0}", &[&e]))); continue; }
        };
        send(Event::Note(tf("   Son lu ({0}). Transcription en cours…", &[&clock(samples.len() as f64 / audio::RATE as f64)])));
        let s2 = send.clone();
        let progress = move |p: i32| {
            let p = p.clamp(0, 100);
            s2(Event::Progress((i as f32 + p as f32 / 100.0) / n as f32, tf("Sous-titres {0}/{1} : {2} %", &[&(i + 1), &n, &p])));
        };
        match engine.transcribe(&samples, lang, words, cancel.clone(), progress) {
            Ok(cues) if cues.is_empty() => { failed += 1; send(Event::Note(t("   Aucune parole reconnue : pas de fichier créé.").into())); }
            Ok(cues) => {
                let srt = video.with_extension("srt");
                match std::fs::write(&srt, whisper::to_srt(&cues)) {
                    Ok(()) => {
                        whisper::mark(&srt);
                        done += 1;
                        let name = srt.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        send(Event::Note(tf("   Créé : {0} ({1} lignes, en {2})", &[&name, &cues.len(), &clock(started.elapsed().as_secs_f64())])));
                    }
                    Err(e) => { failed += 1; send(Event::Note(tf("   Écriture impossible : {0}", &[&e]))); }
                }
            }
            Err(e) => { if cancel.load(Ordering::Relaxed) { break; } failed += 1; send(Event::Note(tf("   Erreur : {0}", &[&e]))); }
        }
    }
    let mut summary = tf("Sous-titres générés : {0} sur {1}.", &[&done, &n]);
    if failed > 0 { summary.push_str(&tf(" Échecs : {0}.", &[&failed])); }
    if cancel.load(Ordering::Relaxed) { summary.push_str(t(" Arrêté avant la fin.")); }
    summary
}

/// Partie « Sous-titres automatiques » de l'onglet Sous-titres des Paramètres.
pub fn settings_ui(ui: &mut egui::Ui, s: &mut Settings) {
    ui.separator();
    ui.label(crate::theme::bold(ui, t("Sous-titres automatiques (Whisper)")));
    ui.label(egui::RichText::new(t("Pour une vidéo téléchargée qui n'a aucun sous-titre (ni sur jw.org, ni sur le PC) : clic droit › « Générer les sous-titres ». \
Whisper écoute la vidéo et écrit un fichier .srt au même nom, sur ce PC, sans rien envoyer sur internet. Dans la liste, ces sous-titres sont marqués « Générés », en violet.")).weak());
    ui.label(t("Modèle :"));
    for (key, _, size) in whisper::MODELS {
        ui.horizontal(|ui| {
            let label = if key == "base" { tf("Rapide (environ {0} Mo) : plus léger, mais plus d'erreurs", &[&size]) }
                else { tf("Précis (environ {0} Mo, conseillé) : environ 3 fois plus lent, bien meilleur", &[&size]) };
            if ui.radio(s.whisper_modele == key, label).clicked() { s.whisper_modele = key.into(); }
            match whisper::installed(key) {
                Some(bytes) => {
                    ui.label(egui::RichText::new(tf("téléchargé ({0} Mo)", &[&(bytes / 1_048_576)])).color(crate::GREEN));
                    if crate::theme::button(ui, true, crate::icons::Icon::Trash, t("Supprimer le modèle"), crate::icons::Kind::Normal).on_hover_text(t("Libère la place sur le disque. Il sera téléchargé à nouveau au prochain usage.")).clicked() {
                        let _ = whisper::remove(key);
                    }
                }
                None => { ui.weak(t("pas encore téléchargé (il le sera au premier usage)")); }
            }
        });
    }
    ui.horizontal(|ui| {
        ui.weak(tf("Dossier des modèles : {0}", &[&whisper::dir().display()]));
        if whisper::dir().is_dir() && crate::theme::small_button(ui, crate::icons::Icon::ShowFolder, t("Ouvrir")).clicked() { crate::extras::open(&whisper::dir()); }
    });
    ui.label(t("Mots à privilégier (séparés par des virgules) : Whisper reprend leur orthographe."));
    ui.add(egui::TextEdit::multiline(&mut s.whisper_mots).desired_rows(3).desired_width(f32::INFINITY));
    ui.horizontal(|ui| {
        ui.weak(t("Gardez la liste courte (une cinquantaine de mots au plus) : Whisper n'en lit que le début."));
        if crate::theme::small_button(ui, crate::icons::Icon::Reset, t("Liste par défaut")).clicked() { s.whisper_mots = WORDS.into(); }
    });
}
