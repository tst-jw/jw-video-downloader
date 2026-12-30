//! Exports PDF (via Microsoft Edge) et Excel (.xlsx écrit directement), comme dans la v3.
use crate::i18n::{t, tf};
use crate::{actions, analyse, api::Media, catalog::{self, Catalog}, md5, names, present, settings::Settings};
use std::{collections::{HashMap, HashSet}, fs, path::{Path, PathBuf}, sync::atomic::{AtomicBool, Ordering}};

#[derive(Clone, Copy, PartialEq)]
pub enum Source { Shown, Checked, All, Folder, Orphans }

#[derive(Clone, Copy, PartialEq)]
pub enum Filter { All, Present, Todo }

#[derive(Clone)]
pub struct Entry {
    pub title: String,
    /// Catégorie, ou sous-dossier pour les exports du dossier.
    pub group: String,
    pub duration: String,
    pub published: String,
    pub file: String,
    pub size: u64,
    pub status: &'static str,
    pub subs: &'static str,
    pub url: String,
    /// Lu au début du titre ; vide en cas de doute.
    pub speaker: String,
    /// jw.org propose des sous-titres.
    pub script: Option<bool>,
    /// Page de la vidéo sur jw.org.
    pub page: String,
}

/// La page jw.org, quand il y en a une.
fn page(lang: &str, m: &crate::api::Media) -> String { actions::link(lang, m).unwrap_or_default() }

/// « Prénom Nom : Titre » -> « Prénom Nom ». Seulement quand tout ressemble à un nom de personne.
pub fn speaker(title: &str) -> &str {
    let Some((name, rest)) = title.split_once(':') else { return "" };
    let name = name.trim();
    // Premiers mots qui ne commencent pas un nom, dans les langues de l'application.
    const NOT: [&str; 40] = ["Le", "La", "Les", "Un", "Une", "Des", "Notre", "Nos", "The", "A", "An", "Our", "El", "Los", "Las", "Nuestro", "O", "Os", "As", "Nosso",
        "Der", "Die", "Das", "Ein", "Eine", "Unser", "Il", "Lo", "Gli", "Nostro", "De", "Het", "Een", "Onze", "Rapport", "Assemblée", "Nouvelles", "Bible", "Jéhovah", "Jésus"];
    let words: Vec<&str> = name.split_whitespace().collect();
    let letters = |w: &str| w.chars().all(|c| c.is_alphabetic() || "-'’.".contains(c));
    let capital = |w: &str| w.chars().next().is_some_and(char::is_uppercase);
    let ok = !rest.trim().is_empty() && (2..=4).contains(&words.len()) && !NOT.contains(&words[0])
        && words.iter().all(|w| letters(w) && (capital(w) || ["de", "van", "von", "der", "den", "da", "di", "le", "la"].contains(w)))
        && capital(words[0]) && capital(words[words.len() - 1]);
    if ok { name } else { "" }
}

fn date(iso: &str) -> String {
    match (iso.get(0..4), iso.get(5..7), iso.get(8..10)) { (Some(y), Some(m), Some(d)) => format!("{d}/{m}/{y}"), _ => String::new() }
}

fn clock(d: f64) -> String { if d > 0.0 { let d = d as u64; format!("{:02}:{:02}:{:02}", d / 3600, d / 60 % 60, d % 60) } else { String::new() } }

fn subs_state(video: Option<&Path>, available: bool) -> &'static str {
    if video.map_or(false, |p| ["srt", "vtt"].iter().any(|x| p.with_extension(x).exists())) { t("Téléchargés") }
    else if available { "Disponibles" } else { "Aucun" }
}

/// Entrées à partir de vidéos de jw.org (dans l'ordre reçu).
pub fn from_media(s: &Settings, videos: &[(Media, Vec<String>)], filter: Filter) -> Vec<Entry> {
    let index = present::scan(&s.dossier);
    videos.iter().filter_map(|(m, path)| {
        let f = m.pick(&s.qualite, s.sous_titres)?;
        let (video, sound) = present::locate(&index, m, f);
        let complete = crate::plan::complete(s, m.is_audio(), video.is_some(), sound.is_some());
        let has_video = video.is_some();
        let found = video.or(sound);
        // Des sous-titres téléchargés sans la vidéo.
        let alone = found.is_none().then(|| index.subtitle(&f.url, Path::new(&names::target_name(m, f, &s.regles)))).flatten().is_some();
        let found = found.as_deref();
        if (filter == Filter::Present && !complete) || (filter == Filter::Todo && complete) { return None; }
        let available = m.files.iter().any(|f| f.subtitles.as_ref().map_or(false, |x| !x.url.is_empty()));
        Some(Entry {
            title: m.title.clone(), group: path.join(", "), duration: clock(m.duration), published: date(&m.published),
            file: names::target_name(m, f, &s.regles), size: f.filesize,
            status: if has_video { "Présente" } else if complete { "Absente" } else { "À télécharger" },
            subs: if alone && !m.is_audio() { t("Téléchargés") } else { subs_state(found, available) }, url: f.url.clone(),
            speaker: speaker(&m.title).into(), script: (!m.is_audio()).then_some(available), page: page(&s.langue, m),
        })
    }).collect()
}

/// Une ligne par fichier vidéo du dossier racine, triées par sous-dossier puis ordre de jw.org.
pub fn from_folder(s: &Settings, c: &Catalog, cancel: &AtomicBool, status: &dyn Fn(String)) -> Result<Vec<Entry>, String> {
    let root = PathBuf::from(s.dossier.trim());
    if !root.is_dir() { return Err(t("le dossier racine n'existe pas").into()); }
    // Ici les dossiers « _Retirées » et « _Non reconnues » comptent aussi.
    let mut videos = analyse::videos(&root).0;
    videos.extend(analyse::audio_files(&root, c));
    for dir in analyse::lang_dirs(&root, analyse::RETIRED).into_iter().chain(analyse::lang_dirs(&root, analyse::UNKNOWN)) { videos.extend(analyse::videos(&dir).0); }

    let mut order: HashMap<&str, (usize, usize)> = HashMap::new();
    for (g, (_, keys)) in c.groups.iter().enumerate() {
        for (i, k) in keys.iter().enumerate() { order.entry(k).or_insert((g, i)); }
    }
    let mut by_code = HashMap::new();
    let mut by_size: HashMap<u64, Vec<_>> = HashMap::new();
    for m in c.media.values() {
        for f in &m.files {
            by_code.insert(catalog::orig_code(&f.url), (m, f));
            by_size.entry(f.filesize).or_default().push((m, f));
        }
    }
    let memory = catalog::memory(&s.langue);
    let total = videos.len();
    let mut out = Vec::new();
    for (i, (file, size)) in videos.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) { return Err(t("interrompu").into()); }
        status(tf("Lecture du dossier {0}/{1}…", &[&(i + 1), &total]));
        let stem = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        if analyse::other_language(&stem, s).is_some() { continue; }
        let codes = analyse::codes(&stem);
        let mut hit = codes.iter().find_map(|x| by_code.get(&x.to_lowercase())).copied();
        if hit.is_none() {
            if let Some(c) = by_size.get(&size) {
                let sum = fs::File::open(&file).and_then(md5::hex).unwrap_or_default();
                hit = c.iter().find(|x| x.1.checksum.eq_ignore_ascii_case(&sum)).copied();
            }
        }
        let rel = file.parent().and_then(|p| p.strip_prefix(&root).ok()).map(|p| p.display().to_string()).unwrap_or_default();
        let group = if rel.is_empty() { t("(dossier racine)").to_string() } else { rel };
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let entry = match hit {
            Some((m, f)) => Entry {
                title: m.title.clone(), group, duration: clock(m.duration), published: date(&m.published), file: name, size,
                status: if f.filesize > 0 && f.filesize != size { "Différente" } else { "Présente" },
                subs: subs_state(Some(&file), f.subtitles.as_ref().map_or(false, |x| !x.url.is_empty())), url: f.url.clone(),
                speaker: speaker(&m.title).into(), script: (!m.is_audio()).then(|| m.files.iter().any(|f| f.subtitles.as_ref().is_some_and(|x| !x.url.is_empty()))),
                page: page(&s.langue, m),
            },
            None => {
                let seen = codes.iter().find_map(|x| memory.get(&x.to_lowercase()));
                Entry {
                    title: seen.map_or(stem.clone(), |x| x.title.clone()), group, duration: String::new(), published: String::new(),
                    file: name, size, status: if codes.is_empty() { "Non reconnue" } else { "Retirée de jw.org" },
                    subs: subs_state(Some(&file), false), url: String::new(),
                    speaker: String::new(), script: None, page: String::new(),
                }
            }
        };
        let pos = hit.and_then(|h| order.get(h.0.key.as_str())).copied().unwrap_or((usize::MAX, usize::MAX));
        out.push((pos, entry));
    }
    out.sort_by_cached_key(|(pos, e)| (e.group != t("(dossier racine)"), crate::api::natural_key(&e.group), *pos, crate::api::natural_key(&e.title)));
    Ok(out.into_iter().map(|x| x.1).collect())
}

fn mb(b: u64) -> f64 { b as f64 / 1048576.0 }

fn size_text(b: u64) -> String {
    let t = if b >= 1 << 30 { format!("{:.1} Go", b as f64 / (1u64 << 30) as f64) } else { format!("{:.1} Mo", mb(b)) };
    t.replace('.', ",")
}

pub(crate) fn esc(t: &str) -> String {
    t.chars().filter(|c| !c.is_control()).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Groupes dans l'ordre d'apparition.
fn groups(entries: &[Entry], group: bool) -> Vec<(String, Vec<&Entry>)> {
    let mut out: Vec<(String, Vec<&Entry>)> = Vec::new();
    let mut seen = HashMap::new();
    for e in entries {
        let k = if group { e.group.clone() } else { String::new() };
        let i = *seen.entry(k.clone()).or_insert_with(|| { out.push((k, Vec::new())); out.len() - 1 });
        out[i].1.push(e);
    }
    out
}

fn html(entries: &[Entry], s: &Settings, description: &str, now: &str) -> String {
    let title = if s.pdf_titre_texte.is_empty() { t("Liste des fichiers jw.org") } else { &s.pdf_titre_texte };
    let groups = groups(entries, s.export_groupe);
    let mut h = format!("<!DOCTYPE html><html lang=\"fr\"><head><meta charset=\"utf-8\"><title>{}</title><style>\
@page{{size:A4 landscape;margin:12mm}}body{{font-family:'Segoe UI',Arial,sans-serif;font-size:9pt;color:#222}}h1{{font-size:18pt;color:#1f3a5f;margin:0 0 6px}}\
.meta{{color:#555}}.box{{border:1px solid #cfd8e3;background:#f5f8fb;padding:8px 12px;margin:10px 0}}.toc{{columns:2}}\
.sec{{font-size:11pt;background:#e8eef5;color:#1f3a5f;padding:4px 8px}}tbody.first{{break-inside:avoid;page-break-inside:avoid}}table{{width:100%;border-collapse:collapse}}\
th,td{{text-align:left;padding:2px 6px;border-bottom:1px solid #ddd;vertical-align:top}}th{{background:#f4f4f4}}tr{{page-break-inside:avoid}}\
.ok{{color:#008000}}.todo{{color:#8b0000}}.no{{color:#5b6675}}</style></head><body>", esc(title));
    if s.pdf_titre { h.push_str(&format!("<h1>{}</h1>", esc(title))); }
    let mut meta = Vec::new();
    if s.pdf_date { meta.push(tf("Exportée le {0}", &[&now])); }
    meta.push(tf("Contenu : {0}", &[&esc(description)]));
    meta.push(tf("Langue : {0} · Qualité : {1}", &[&esc(&s.langue), &esc(&s.qualite)]));
    if s.pdf_racine { meta.push(tf("Dossier racine : {0}", &[&esc(&s.dossier)])); }
    h.push_str(&format!("<div class=\"meta\">{}</div>", meta.join("<br>")));
    if s.pdf_resume {
        let total: u64 = entries.iter().map(|e| e.size).sum();
        h.push_str(&format!("<div class=\"box\"><b>{}</b> {} · <b>{}</b>", entries.len(), t("fichier(s)"), size_text(total)));
        for st in ["Présente", "Absente", "À télécharger", "Différente", "Retirée de jw.org", "Non reconnue"] {
            let n = entries.iter().filter(|e| e.status == st).count();
            if n > 0 { h.push_str(&format!(" &nbsp; {} : <b>{n}</b>", t(st))); }
        }
        h.push_str("</div>");
    }
    if s.pdf_sommaire && s.export_groupe && groups.len() > 1 {
        h.push_str("<b>Sommaire</b><ol class=\"toc\">");
        for (i, (name, items)) in groups.iter().enumerate() { h.push_str(&format!("<li><a href=\"#g{i}\">{}</a> ({})</li>", esc(name), items.len())); }
        h.push_str("</ol>");
    }
    for (i, (name, items)) in groups.iter().enumerate() {
        // Titre de section, en-têtes et première vidéo forment un bloc insécable.
        h.push_str("<table><tbody class=\"first\">");
        let th = |name: &'static str| format!("<th>{}</th>", t(name));
        if s.export_groupe { h.push_str(&format!("<tr><th class=\"sec\" colspan=\"8\" id=\"g{i}\">{} ({})</th></tr>", esc(name), items.len())); }
        h.push_str(&format!("<tr>{}", th("Titre")));
        for name in ["Durée", "Taille", "Publiée le", presence(entries), "Sous-titres"] { h.push_str(&th(name)); }
        if !s.export_groupe { h.push_str(&th("Catégorie")); }
        h.push_str(&th("Nom de fichier"));
        h.push_str("</tr>");
        for (n, e) in items.iter().enumerate() {
            if n == 1 { h.push_str("</tbody><tbody>"); }
            h.push_str(&format!("<tr><td>{}</td>", esc(&e.title)));
            let class = match e.status { "Présente" => "ok", "Absente" => "no", _ => "todo" };
            h.push_str(&format!("<td>{}</td><td>{}</td><td>{}</td><td class=\"{class}\">{}</td><td>{}</td>",
                e.duration, size_text(e.size), e.published, t(shown_status(e)), t(e.subs)));
            if !s.export_groupe { h.push_str(&format!("<td>{}</td>", esc(&e.group))); }
            h.push_str(&format!("<td>{}</td></tr>", esc(&e.file)));
        }
        h.push_str("</tbody></table>");
    }
    h + "</body></html>"
}

/// Nom de la colonne de présence, d'après ce que la liste contient.
fn presence(entries: &[Entry]) -> &'static str {
    let audios = entries.iter().filter(|e| crate::sound::is_sound(Path::new(&e.file))).count();
    if audios == 0 { "Vidéo" } else if audios == entries.len() { "Audio" } else { "Fichier" }
}

/// Au masculin pour un audio.
fn shown_status(e: &Entry) -> &'static str {
    if e.status == "Présente" && crate::sound::is_sound(Path::new(&e.file)) { "Présent" } else { e.status }
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |mut c, &b| {
        c ^= b as u32;
        for _ in 0..8 { c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }; }
        c
    })
}

/// Archive ZIP sans compression (suffisant pour un classeur).
pub(crate) fn zip(files: &[(&str, String)]) -> Vec<u8> {
    zip_bytes(&files.iter().map(|(n, t)| (*n, t.as_bytes().to_vec())).collect::<Vec<_>>())
}

/// Même archive, avec des fichiers binaires (images d'un modèle Word, par exemple).
pub(crate) fn zip_bytes(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let (mut out, mut dir) = (Vec::new(), Vec::new());
    for (name, data) in files {
        let offset = out.len() as u32;
        let mut common = Vec::new();
        common.extend(20u16.to_le_bytes());
        common.extend(0x800u16.to_le_bytes()); // noms en UTF-8
        common.extend([0u8; 2]); // sans compression
        common.extend([0, 0, 0x21, 0]); // date fixe
        common.extend(crc32(data).to_le_bytes());
        common.extend((data.len() as u32).to_le_bytes());
        common.extend((data.len() as u32).to_le_bytes());
        common.extend((name.len() as u16).to_le_bytes());
        common.extend([0u8; 2]);
        out.extend(0x04034b50u32.to_le_bytes());
        out.extend(&common);
        out.extend(name.as_bytes());
        out.extend(data);
        dir.extend(0x02014b50u32.to_le_bytes());
        dir.extend(20u16.to_le_bytes());
        dir.extend(&common);
        dir.extend([0u8; 10]);
        dir.extend(offset.to_le_bytes());
        dir.extend(name.as_bytes());
    }
    let start = out.len() as u32;
    out.extend(&dir);
    out.extend(0x06054b50u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((dir.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0u8; 2]);
    out
}

fn xlsx(entries: &[Entry], s: &Settings) -> Vec<u8> {
    const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
    let cell = |r: String, v: &str, style: u8| format!("<c r=\"{r}\" t=\"inlineStr\" s=\"{style}\"><is><t xml:space=\"preserve\">{}</t></is></c>", esc(v));
    let cols = [t("Titre"), t("Orateur"), t("Script"), t("Lien jw.org"), t("Durée"), t("Taille (Mo)"), t("Publiée le"), t(presence(entries)), t("Sous-titres"), t("Catégorie"), t("Nom de fichier"), t("Lien de téléchargement")];
    let letter = |i: usize| (b'A' + i as u8) as char;
    let mut rows = String::from("<row r=\"1\">");
    for (i, c) in cols.iter().enumerate() { rows.push_str(&cell(format!("{}1", letter(i)), c, 1)); }
    rows.push_str("</row>");
    let mut r = 1;
    // (cellule, adresse) des liens cliquables.
    let mut links: Vec<(String, &str)> = Vec::new();
    for (_, items) in groups(entries, s.export_groupe) {
        for e in items {
            r += 1;
            rows.push_str(&format!("<row r=\"{r}\">"));
            let script = e.script.map_or("", |x| if x { t("Oui") } else { t("Non") });
            for (i, v) in [e.title.as_str(), e.speaker.as_str(), script].iter().enumerate() { rows.push_str(&cell(format!("{}{r}", letter(i)), v, 0)); }
            if !e.page.is_empty() {
                rows.push_str(&cell(format!("D{r}"), t("Ouvrir"), 3));
                links.push((format!("D{r}"), e.page.as_str()));
            }
            rows.push_str(&cell(format!("E{r}"), &e.duration, 0));
            rows.push_str(&format!("<c r=\"F{r}\" s=\"2\"><v>{:.1}</v></c>", mb(e.size)));
            for (i, v) in [e.published.as_str(), t(shown_status(e)), t(e.subs), e.group.as_str(), e.file.as_str(), e.url.as_str()].iter().enumerate() { rows.push_str(&cell(format!("{}{r}", letter(i + 6)), v, 0)); }
            rows.push_str("</row>");
        }
    }
    let widths: String = [60, 24, 9, 14, 12, 12, 12, 16, 14, 38, 70, 80].iter().enumerate()
        .map(|(i, w)| format!("<col min=\"{n}\" max=\"{n}\" width=\"{w}\" customWidth=\"1\"/>", n = i + 1)).collect();
    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let hyperlinks: String = links.iter().enumerate().map(|(i, l)| format!("<hyperlink ref=\"{}\" r:id=\"rId{}\"/>", l.0, i + 1)).collect();
    let hyperlinks = if hyperlinks.is_empty() { hyperlinks } else { format!("<hyperlinks>{hyperlinks}</hyperlinks>") };
    let sheet = format!("{HEAD}<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"{REL}\"><sheetViews><sheetView workbookViewId=\"0\">\
<pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews><cols>{widths}</cols><sheetData>{rows}</sheetData><autoFilter ref=\"A1:L{r}\"/>{hyperlinks}</worksheet>");
    let sheet_rels: String = links.iter().enumerate()
        .map(|(i, l)| format!("<Relationship Id=\"rId{}\" Type=\"{REL}/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>", i + 1, esc(l.1))).collect();
    let styles = format!("{HEAD}<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
<fonts count=\"3\"><font><sz val=\"10\"/><name val=\"Segoe UI\"/></font><font><b/><sz val=\"10\"/><name val=\"Segoe UI\"/></font><font><u/><sz val=\"10\"/><color rgb=\"FF0563C1\"/><name val=\"Segoe UI\"/></font></fonts>\
<fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills>\
<borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf/></cellStyleXfs>\
<cellXfs count=\"4\"><xf xfId=\"0\"/><xf fontId=\"1\" xfId=\"0\" applyFont=\"1\"/><xf numFmtId=\"4\" xfId=\"0\" applyNumberFormat=\"1\"/><xf fontId=\"2\" xfId=\"0\" applyFont=\"1\"/></cellXfs></styleSheet>");
    let types = format!("{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
<Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/></Types>");
    let rels = |body: String| format!("{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{body}</Relationships>");
    zip(&[
        ("[Content_Types].xml", types),
        ("_rels/.rels", rels(format!("<Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"xl/workbook.xml\"/>"))),
        ("xl/workbook.xml", format!("{HEAD}<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"{REL}\"><sheets><sheet name=\"Fichiers\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>")),
        ("xl/_rels/workbook.xml.rels", rels(format!("<Relationship Id=\"rId1\" Type=\"{REL}/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"{REL}/styles\" Target=\"styles.xml\"/>"))),
        ("xl/worksheets/sheet1.xml", sheet),
        ("xl/worksheets/_rels/sheet1.xml.rels", rels(sheet_rels)),
        ("xl/styles.xml", styles),
    ])
}

/// PDF avec Edge sans fenêtre ; à défaut, la page HTML est gardée.
pub(crate) fn pdf(page: &str, dest: &Path) -> Result<PathBuf, String> {
    let tmp = std::env::temp_dir().join("JW-Video-Downloader");
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let source = tmp.join("liste.html");
    fs::write(&source, format!("\u{feff}{page}")).map_err(|e| e.to_string())?;
    #[cfg(not(windows))]
    if crate::unix::browser_pdf(&source, dest, &tmp) || crate::unix::office_pdf(&source, dest) { return Ok(dest.to_path_buf()); }
    let edge = ["ProgramFiles(x86)", "ProgramFiles"].iter().filter_map(|v| std::env::var_os(v))
        .map(|p| PathBuf::from(p).join("Microsoft\\Edge\\Application\\msedge.exe")).find(|p| p.exists());
    if let Some(edge) = edge {
        let url = format!("file:///{}", source.to_string_lossy().replace('\\', "/").replace(' ', "%20").replace('#', "%23"));
        let _ = std::process::Command::new(edge)
            .args(["--headless", "--disable-gpu", "--no-first-run", "--no-pdf-header-footer"])
            .arg(format!("--user-data-dir={}", tmp.join("edge-profil").display()))
            .arg(format!("--print-to-pdf={}", dest.display())).arg(url).status();
        for _ in 0..40 {
            if dest.exists() { return Ok(dest.to_path_buf()); }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }
    let fallback = dest.with_extension("html");
    fs::copy(&source, &fallback).map_err(|e| e.to_string())?;
    Ok(fallback)
}

pub fn write(entries: &[Entry], s: &Settings, description: &str, now: &str) -> Result<PathBuf, String> {
    let dir = PathBuf::from(if s.export_dossier.trim().is_empty() { s.dossier.trim() } else { s.export_dossier.trim() });
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let title = if s.pdf_titre_texte.is_empty() { t("Liste des fichiers jw.org") } else { &s.pdf_titre_texte };
    // « 2026-12-20 08:30:00 » -> « 2026-12-20 08h30 » (et les secondes, pour ne rien écraser)
    let stamp = now.replacen(':', "h", 1).replace(':', "m");
    let base = dir.join(format!("{} - {stamp}", names::safe_name(title, &s.regles)));
    let ext = if s.export_format == "xlsx" { "xlsx" } else { "pdf" };
    let dest = PathBuf::from(format!("{}.{ext}", base.display()));
    if ext == "xlsx" { fs::write(&dest, xlsx(entries, s)).map_err(|e| e.to_string())?; return Ok(dest); }
    pdf(&html(entries, s, description, now), &dest)
}

/// Chemins uniques d'une liste cochée, remis dans l'ordre de jw.org.
pub fn in_jw_order(c: &Catalog, videos: Vec<(Media, Vec<String>)>) -> Vec<(Media, Vec<String>)> {
    let wanted: HashSet<String> = videos.iter().map(|v| v.0.key.clone()).collect();
    let mut out = c.ordered(|m| wanted.contains(&m.key));
    let known: HashSet<String> = out.iter().map(|v| v.0.key.clone()).collect();
    out.extend(videos.into_iter().filter(|v| !known.contains(&v.0.key)));
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn crc() { assert_eq!(super::crc32(b"123456789"), 0xCBF4_3926); }

    #[test]
    fn speakers() {
        assert_eq!(super::speaker("Geoffrey Jackson : Le vrai pardon (Ps. 130:3)"), "Geoffrey Jackson");
        assert_eq!(super::speaker("David H. Splane: Be Loyal"), "David H. Splane");
        for title in ["Rapport de filiale : Nigéria", "Le vrai pardon : un exemple", "Introduction", "Partie 2 : La foi", "Assemblée régionale : samedi", "The Flood: A Warning", "Der Glaube: stark bleiben"] {
            assert_eq!(super::speaker(title), "", "{title}");
        }
    }
}
