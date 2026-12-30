//! Vérification du dossier sur jw.org : vidéos abîmées, mises à jour ou retirées.
use crate::i18n::{t, tf};
use crate::{convert, names, analyse::{self, Proposal, Report}, api, catalog::{self, Catalog}, download::{Job, SoundJob}, md5, settings::Settings, sound::{self, Format, Tags}};
use std::{collections::HashMap, fs, path::{Path, PathBuf}, sync::atomic::{AtomicBool, Ordering}, time::UNIX_EPOCH};

/// L'empreinte d'un fichier inchangé (même taille, même date) n'est calculée qu'une fois.
struct Cache { map: HashMap<String, (u64, u64, String)>, file: PathBuf }

impl Cache {
    fn load() -> Self {
        let file = catalog::data_dir().join("empreintes-v4.tsv");
        let map = fs::read_to_string(&file).unwrap_or_default().lines().filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            Some((c.first()?.to_string(), (c.get(1)?.parse().ok()?, c.get(2)?.parse().ok()?, c.get(3)?.to_string())))
        }).collect();
        Cache { map, file }
    }
    fn md5(&mut self, p: &Path) -> Option<String> {
        let md = fs::metadata(p).ok()?;
        let time = md.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
        let key = p.to_string_lossy().to_lowercase();
        if let Some((len, t, sum)) = self.map.get(&key) { if *len == md.len() && *t == time { return Some(sum.clone()); } }
        let sum = md5::hex(fs::File::open(p).ok()?).ok()?;
        self.map.insert(key, (md.len(), time, sum.clone()));
        Some(sum)
    }
    fn save(&self) {
        let text: String = self.map.iter().map(|(k, v)| format!("{k}\t{}\t{}\t{}\r\n", v.0, v.1, v.2)).collect();
        let _ = fs::write(&self.file, text);
    }
}

/// `full` : compare aussi les empreintes MD5 et cherche les vidéos retirées ; sinon les tailles seulement.
pub fn check(s: &Settings, c: &Catalog, full: bool, cancel: &AtomicBool, status: &dyn Fn(String)) -> Result<Report, String> {
    let root = PathBuf::from(s.dossier.trim());
    if s.dossier.trim().is_empty() || !root.is_dir() { return Err(tf("Le dossier racine n'existe pas : {0}", &[&s.dossier])); }
    let mut videos = analyse::videos(&root).0;
    videos.extend(analyse::audio_files(&root, c));
    let by_code: HashMap<String, (&api::Media, &api::VFile)> = c.media.values()
        .flat_map(|m| m.files.iter().map(move |f| (catalog::orig_code(&f.url), (m, f)))).collect();
    let mut cache = Cache::load();
    let mut rows = Vec::new();
    let (mut ok, total) = (0, videos.len());
    // Pour que le bilan tombe juste : chaque vidéo est comptée une fois.
    let (mut other, mut unknown) = (0, 0);
    let mut unknown_names: Vec<String> = Vec::new();
    let mut off_names: Vec<String> = Vec::new();
    for (i, (file, size)) in videos.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) { break; }
        if full { status(tf("Vérification {0}/{1}…", &[&(i + 1), &total])); }
        let stem = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        if analyse::other_language(&stem, s).is_some() { other += 1; continue; }
        let codes = analyse::codes(&stem);
        let audio = if sound::is_sound(&file) { analyse::audio_code(&file) } else { Vec::new() };
        let Some((m, f)) = codes.iter().map(|x| x.to_lowercase()).chain(audio).find_map(|x| by_code.get(&x)).copied() else {
            let name = || file.strip_prefix(&root).unwrap_or(&file).display().to_string();
            if !full { unknown += 1; unknown_names.push(name()); continue; }
            let Some((lang, key)) = codes.iter().find_map(|x| analyse::key_from_code(x)) else { unknown += 1; unknown_names.push(name()); continue; };
            if lang == s.langue.to_uppercase() && api::media_item(&s.langue, &key)?.is_none() {
                let rel = file.strip_prefix(s.lang_root()).or_else(|_| file.strip_prefix(&root)).unwrap_or(&file);
                let dest = s.lang_root().join(analyse::kind_in(&s.lang_root(), &file)).join(analyse::RETIRED).join(analyse::without_kind(rel));
                let code = codes.first().map(|x| x.to_string()).unwrap_or_default();
                rows.push(Proposal { kind: "Retirée de jw.org", src: file, dest, actionable: true, checked: true,
                    why: t("Elle n'est plus sur jw.org : à ranger dans « _Retirées de jw.org ».").into(), job: None, orphan: Some((analyse::RETIRED, code)) });
            } else if lang == s.langue.to_uppercase() { off_names.push(name()); } else { unknown += 1; unknown_names.push(name()); }
            continue;
        };
        let (kind, why) = if f.filesize > 0 && f.filesize != size {
            ("Mise à jour", {
                let mut why = tf("« {0} » : taille différente de jw.org ({1} au lieu de {2} octets).", &[&m.title, &size, &f.filesize]);
                // La date à laquelle jw.org a remplacé le fichier.
                if !f.modified.is_empty() { why.push_str(&tf(" Mise à jour sur jw.org le {0}.", &[&api::fr_date(&f.modified)])); }
                why
            })
        } else if full && !f.checksum.is_empty() && cache.md5(&file).map_or(false, |x| !x.eq_ignore_ascii_case(&f.checksum)) {
            ("Abîmée", tf("« {0} » : l'empreinte MD5 du fichier est différente de celle de jw.org.", &[&m.title]))
        } else {
            ok += 1;
            continue;
        };
        // Même rangement et même nom que pour un nouveau téléchargement.
        let dirs: Vec<PathBuf> = c.home(&m.key).iter().map(|p| s.lang_root().join(s.kind_dir(m.is_audio())).join(names::target_dir(p, s, &m.published))).collect();
        let current = file.parent().unwrap_or(&root).to_path_buf();
        let dir = if dirs.contains(&current) { current } else { dirs.first().cloned().unwrap_or_else(|| if current.starts_with(s.lang_root()) { current } else { s.lang_root() }) };
        let target = if s.noms_origine { file.clone() } else { dir.join(names::target_name(m, f, &s.regles)) };
        let had = convert::subtitle_of(&file).is_some();
        let sub_url = f.subtitles.as_ref().map(|x| x.url.clone()).filter(|u| (s.sous_titres_fichier || had) && !u.is_empty());
        // Le son que la vidéo avait est refait d'après la nouvelle.
        let sound = sound::siblings(&file).next().filter(|_| !m.is_audio()).map(|p| SoundJob {
            format: if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("m4a")) { Format::M4a } else { Format::Mp3(s.qualite_mp3) },
            keep_video: true, lang: s.langue.clone(), duration: m.duration,
            tags: Tags { title: m.title.clone(), album: c.home(&m.key).and_then(|p| p.last().cloned()).unwrap_or_default(), image: m.image() },
        });
        let job = Job { script: None, title: m.title.clone(), category: String::new(), url: f.url.clone(), size: f.filesize,
            target: target.clone(), sub_url, subs_only: false, replace: true, old: Some(file.clone()), sound };
        rows.push(Proposal { kind, src: file, dest: target, actionable: true, checked: true,
            why: why + t(" Cocher pour la retélécharger ; l'ancien fichier sera gardé dans « _Remplacées »."), job: Some(job), orphan: None });
    }
    cache.save();
    if s.noms_origine { analyse::keep_in_place(&mut rows); }
    // Bilan complet : les lignes ci-dessous s'additionnent au nombre de vidéos du dossier.
    let count = |kind: &str| rows.iter().filter(|r| r.kind == kind).count();
    let (updated, damaged, retired) = (count("Mise à jour"), count("Abîmée"), count("Retirée de jw.org"));
    let mut summary = tf("{0} fichier(s) dans le dossier, dont :\n• {1} identique(s) à jw.org", &[&total, &ok]);
    for (n, label) in [
        (updated, "• {0} mise(s) à jour sur jw.org (à retélécharger)"),
        (damaged, "• {0} abîmée(s) (empreinte différente de jw.org)"),
        (retired, "• {0} retirée(s) de jw.org"),
        (other, "• {0} dans une autre langue (non contrôlée(s) ici)"),
        (off_names.len(), "• {0} publiée(s) sur jw.org mais hors des catégories (à ranger dans « _Hors catalogue » par « Analyser le dossier racine »)"),
        (unknown, "• {0} non reconnue(s) (absente(s) du catalogue de jw.org, voir « Analyser le dossier racine »)"),
    ] {
        if n > 0 { summary.push('\n'); summary.push_str(&tf(label, &[&n])); }
        // Les noms des fichiers, sous la ligne qui les compte.
        let names = if label.contains("hors des catégories") { &off_names } else if label.contains("non reconnue") { &unknown_names } else { continue };
        for f in names { summary.push_str(&format!("\n      – {f}")); }
    }
    // Déjà rangées à part (hors du total ci-dessus) : retirées de jw.org et anciennes versions.
    let filed = |dir: &str| analyse::lang_dirs(&root, dir).iter().map(|d| analyse::aside_files(d).len()).sum::<usize>();
    let (filed_retired, filed_replaced) = (filed(analyse::RETIRED), filed(analyse::REPLACED));
    if filed_retired + filed_replaced > 0 {
        summary.push_str(t("\nDéjà rangées à part (en plus) :"));
        if filed_retired > 0 { summary.push('\n'); summary.push_str(&tf("• {0} retirée(s) de jw.org, dans « _Retirées de jw.org »", &[&filed_retired])); }
        if filed_replaced > 0 { summary.push('\n'); summary.push_str(&tf("• {0} ancienne(s) version(s), dans « _Remplacées »", &[&filed_replaced])); }
    }
    if cancel.load(Ordering::Relaxed) { summary.push('\n'); summary.push_str(t("Contrôle interrompu : le bilan est incomplet.")); }
    Ok(Report { title: "Contrôle de mes fichiers", root, rows, summary, seen: total })
}
