//! « Générer les sous-titres » : la partie visible de Whisper (lancement, suivi dans « Activité », Paramètres).
use crate::i18n::{t, tf};
use crate::icons::{Icon, Kind};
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

/// Une vidéo à transcrire : son titre, son fichier, où écrire le .srt, et `own` si l'utilisateur l'a choisie lui-même.
pub(crate) struct Job { pub title: String, pub video: PathBuf, pub srt: PathBuf, pub own: bool }

pub(crate) enum Event {
    /// Avancement total (0 à 1) et texte de la barre.
    Progress(f32, String),
    /// Ligne du journal « Activité ».
    Note(String),
    /// Fini (ou arrêté) : bilan.
    Done(String),
}

fn clock(secs: f64) -> String { let s = secs.round() as u64; format!("{}:{:02}", s / 60, s % 60) }

fn model_name(key: &str) -> &'static str { match key { "base" => "Rapide", "turbo" => "Très précis", _ => "Précis" } }

/// Nom du modèle chez OpenAI.
fn official(key: &str) -> &'static str { match key { "base" => "base", "turbo" => "large-v3-turbo (q5_0)", _ => "small" } }

const WHISPER_URL: &str = "https://github.com/openai/whisper";
const CPP_URL: &str = "https://github.com/ggml-org/whisper.cpp";

const BUSY: &str = "Pendant la transcription, l'ordinateur est fortement sollicité : il peut ralentir, chauffer et souffler plus fort. Sur un portable, branchez le chargeur.";

/// Réglage « Puissance utilisée » : clé, nom, bulle d'aide.
const POWERS: [(&str, &str, &str); 3] = [
    ("econome", "Économe : pour un petit PC, ou pour continuer à travailler", "Un quart du processeur, et les autres programmes passent en premier. C'est le réglage le plus lent."),
    ("equilibre", "Équilibré (conseillé)", "La moitié du processeur, et les autres programmes passent en premier."),
    ("maximum", "Maximum : le plus rapide, mais le PC peut devenir lent", "Jusqu'à 8 fils de calcul, sans laisser la priorité aux autres programmes. À choisir quand vous n'utilisez pas l'ordinateur."),
];

impl App {
    pub(crate) fn start_subgen(&mut self, sel: Vec<usize>) {
        let videos: Vec<Job> = sel.iter().map(|&i| &self.rows[i]).filter(|r| eligible(r))
            .filter_map(|r| { let v = r.found.clone()?; Some(Job { title: r.m.title.clone(), srt: v.with_extension("srt"), video: v, own: false }) }).collect();
        if videos.is_empty() { self.status = t("Aucune vidéo sélectionnée sans sous-titres.").into(); return; }
        self.begin_activity(&tf("Génération des sous-titres (Whisper) : {0} vidéo(s)", &[&videos.len()]));
        let model = whisper::model_key(&self.s.whisper_modele);
        let (words, lang, power) = (self.s.whisper_mots.clone(), whisper::language(&self.s.langue), self.s.whisper_puissance.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        self.busy = Some(cancel.clone());
        self.progress = (0.0, String::new());
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        thread::spawn(move || {
            let send = move |e: Event| { let _ = tx.send(Msg::Subgen(e)); ctx.request_repaint(); };
            let summary = run(videos, model, &words, lang, &power, cancel, send.clone());
            send(Event::Done(summary));
        });
    }

    /// « Transcription d'une vidéo… » : une vidéo ou un son choisi sur le disque, hors des listes.
    pub(crate) fn start_transcription(&mut self, video: PathBuf, srt: PathBuf) {
        let title = video.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        self.begin_activity(&tf("Transcription (Whisper) : {0}", &[&title]));
        let model = whisper::model_key(&self.s.whisper_modele);
        let (words, lang, power) = (self.s.whisper_mots.clone(), whisper::language(&self.s.langue), self.s.whisper_puissance.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        self.busy = Some(cancel.clone());
        self.progress = (0.0, String::new());
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        thread::spawn(move || {
            let send = move |e: Event| { let _ = tx.send(Msg::Subgen(e)); ctx.request_repaint(); };
            let summary = run(vec![Job { title, video, srt, own: true }], model, &words, lang, &power, cancel, send.clone());
            send(Event::Done(summary));
        });
    }

    pub(crate) fn transcribe_window(&mut self, ctx: &egui::Context) {
        let Some((file, same, other, message)) = self.ui.transcribe.as_mut() else { return };
        let (mut go, mut close, mut open_flag) = (false, false, true);
        let model = whisper::model_key(&self.s.whisper_modele);
        let installed = whisper::installed(model).is_some();
        let ready = std::path::Path::new(file.as_str()).is_file() && (*same || std::path::Path::new(other.as_str()).is_dir()) && self.busy.is_none();
        crate::extras::shell_medium(ctx, t("Transcription d'une vidéo"), "transcribe", &mut open_flag, |ui| {
            ui.label(t("Vidéo ou fichier son à transcrire (mp4, m4v, mov, mp3, m4a, wav, wma) :"));
            crate::theme::right_row(ui, |ui| {
                if crate::theme::button(ui, true, Icon::Folder, t("Parcourir…"), Kind::Normal).clicked() {
                    let mut d = rfd::FileDialog::new().add_filter("vidéo, son", &["mp4", "m4v", "mov", "mp3", "m4a", "wav", "wma"]);
                    if let Some(parent) = std::path::Path::new(file.as_str()).parent().filter(|p| p.is_dir()) { d = d.set_directory(parent); }
                    if let Some(p) = d.pick_file() { *file = p.display().to_string(); message.clear(); }
                }
                ui.add(egui::TextEdit::singleline(file).desired_width(f32::INFINITY));
            });
            ui.add_space(6.0);
            ui.label(crate::theme::bold(ui, t("Où enregistrer le sous-titre (.srt) ?")));
            ui.radio_value(same, true, t("Au même endroit que la vidéo (même nom)"));
            ui.radio_value(same, false, t("Dans un autre dossier :"));
            ui.add_enabled_ui(!*same, |ui| {
                crate::theme::right_row(ui, |ui| {
                    if crate::theme::button(ui, true, Icon::Folder, t("Parcourir…"), Kind::Normal).clicked() {
                        let mut d = rfd::FileDialog::new().set_title(t("Dossier du sous-titre"));
                        if std::path::Path::new(other.as_str()).is_dir() { d = d.set_directory(other.as_str()); }
                        if let Some(p) = d.pick_folder() { *other = p.display().to_string(); }
                    }
                    ui.add(egui::TextEdit::singleline(other).desired_width(f32::INFINITY));
                });
            });
            ui.add_space(6.0);
            let info = if installed { tf("Modèle : {0} (déjà téléchargé). Se change dans Paramètres › Sous-titres.", &[&t(model_name(model))]) }
                else { tf("Modèle : {0}, téléchargé une seule fois au premier usage. Se change dans Paramètres › Sous-titres.", &[&t(model_name(model))]) };
            ui.label(egui::RichText::new(info).weak());
            ui.label(egui::RichText::new(t(BUSY)).weak());
            ui.label(egui::RichText::new(t("Si un sous-titre du même nom existe déjà, il n'est pas écrasé : le nouveau reçoit « (2) ».")).weak());
            if !message.is_empty() { ui.label(message.as_str()); }
        }, |ui| crate::extras::bottom_right(ui, |ui| {
            close = crate::extras::close_button(ui);
            go = crate::theme::button(ui, ready, Icon::Mic, t("Transcrire"), Kind::Violet).clicked();
        }));
        if go {
            let video = PathBuf::from(file.as_str());
            let dir = if *same { video.parent().map(PathBuf::from).unwrap_or_default() } else { PathBuf::from(other.as_str()) };
            let srt = dir.join(format!("{}.srt", video.file_stem().unwrap_or_default().to_string_lossy()));
            self.ui.transcribe = None;
            self.start_transcription(video, srt);
        } else if close || !open_flag { self.ui.transcribe = None; }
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

fn run(videos: Vec<Job>, model: &'static str, words: &str, lang: &'static str, power: &str, cancel: Arc<AtomicBool>,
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
    let threads = whisper::threads(power, whisper::cores());
    // Rendue à la fin du travail, même en cas d'arrêt.
    let _low = (power != "maximum").then(crate::win::LowPriority::new);
    send(Event::Note(t(BUSY).into()));
    send(Event::Note(tf("Puissance : {0} fil(s) de calcul sur {1}. Se change dans Paramètres › Sous-titres.", &[&threads, &whisper::cores()])));
    let n = videos.len();
    let (mut done, mut failed) = (0, 0);
    for (i, Job { title, video, srt, own }) in videos.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) { break; }
        send(Event::Note(format!("[{}/{n}] {title}", i + 1)));
        if !own && convert::subtitle_of(&video).is_some() { send(Event::Note(t("   A déjà des sous-titres : rien n'est fait.").into())); continue; }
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
        match engine.transcribe(&samples, lang, words, threads, cancel.clone(), progress) {
            Ok(cues) if cues.is_empty() => { failed += 1; send(Event::Note(t("   Aucune parole reconnue : pas de fichier créé.").into())); }
            Ok(cues) => {
                // Un fichier choisi par l'utilisateur : un sous-titre déjà présent n'est jamais écrasé.
                let mut srt = srt;
                if own {
                    let (stem, dir) = (srt.file_stem().unwrap_or_default().to_string_lossy().into_owned(), srt.parent().map(PathBuf::from).unwrap_or_default());
                    let mut n = 2;
                    while srt.exists() { srt = dir.join(format!("{stem} ({n}).srt")); n += 1; }
                }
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
    ui.label(egui::RichText::new(t("Comment ça marche : Whisper découpe le son en morceaux de 30 secondes et devine les mots les plus probables, avec un « modèle » déjà entraîné. \
Plus le modèle est gros, moins il se trompe, mais plus il est lent. L'application calcule avec le processeur et la mémoire vive ; elle n'utilise pas la carte graphique.")).weak());
    ui.add_space(4.0);
    ui.label(crate::theme::bold(ui, t("Modèle")));
    for (key, _, size) in whisper::MODELS {
        ui.horizontal(|ui| {
            let label = match key {
                "base" => tf("Rapide (environ {0} Mo) : plus léger, mais plus d'erreurs", &[&size]),
                "turbo" => tf("Très précis (environ {0} Mo) : le meilleur, mais environ 5 fois plus lent que Précis", &[&size]),
                _ => tf("Précis (environ {0} Mo, conseillé) : environ 3 fois plus lent, bien meilleur", &[&size]),
            };
            let tip = tf("Modèle « {0} » de Whisper. Mémoire vive utilisée pendant la transcription : environ {1} Mo.", &[&official(key), &whisper::memory(key)]);
            if ui.radio(whisper::model_key(&s.whisper_modele) == key, label).on_hover_text(tip).clicked() { s.whisper_modele = key.into(); }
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
    ui.weak(tf("Mémoire vive nécessaire : environ {0} Mo (Rapide), {1} Mo (Précis), {2} Mo (Très précis).",
        &[&whisper::memory("base"), &whisper::memory("small"), &whisper::memory("turbo")]));
    ui.add_space(4.0);
    ui.label(crate::theme::bold(ui, t("Puissance utilisée")));
    ui.label(t(BUSY));
    let cores = whisper::cores();
    for (key, label, tip) in POWERS {
        let on = if POWERS.iter().any(|p| p.0 == s.whisper_puissance) { s.whisper_puissance == key } else { key == "equilibre" };
        let label = format!("{} ({})", t(label), tf("{0} fil(s) de calcul sur {1}", &[&whisper::threads(key, cores), &cores]));
        if ui.radio(on, label).on_hover_text(t(tip)).clicked() { s.whisper_puissance = key.into(); }
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.weak(tf("Dossier des modèles : {0}", &[&whisper::dir().display()]));
        if whisper::dir().is_dir() && crate::theme::small_button(ui, true, crate::icons::Icon::ShowFolder, t("Ouvrir")).clicked() { crate::extras::open(&whisper::dir()); }
    });
    ui.label(t("Mots à privilégier (séparés par des virgules) : Whisper reprend leur orthographe."));
    ui.add(egui::TextEdit::multiline(&mut s.whisper_mots).desired_rows(3).desired_width(f32::INFINITY));
    ui.horizontal(|ui| {
        ui.weak(t("Gardez la liste courte (une cinquantaine de mots au plus) : Whisper n'en lit que le début."));
        if crate::theme::small_button(ui, true, crate::icons::Icon::Reset, t("Liste par défaut")).clicked() { s.whisper_mots = WORDS.into(); }
    });
    ui.add_space(4.0);
    ui.label(crate::theme::bold(ui, t("À propos de Whisper")));
    ui.label(egui::RichText::new(t("Whisper est créé par OpenAI et publié gratuitement en code ouvert (licence MIT). L'application l'utilise à travers whisper.cpp, de Georgi Gerganov et de la communauté ggml (licence MIT).")).weak());
    ui.horizontal_wrapped(|ui| {
        ui.hyperlink_to("Whisper (OpenAI)", WHISPER_URL).on_hover_text(WHISPER_URL);
        ui.label("·");
        ui.hyperlink_to("whisper.cpp (ggml)", CPP_URL).on_hover_text(CPP_URL);
    });
}
