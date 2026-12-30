//! Sous-titres : éditeur, et conversion en Word ou PDF d'après un modèle de mise en page.
use crate::{analyse, api, download, export, i18n::t, modele, settings::Settings};
use std::{borrow::Cow, fs, path::{Path, PathBuf}};

/// Fichier de sous-titres à côté d'une vidéo.
pub fn subtitle_of(video: &Path) -> Option<PathBuf> {
    ["srt", "vtt"].iter().map(|x| video.with_extension(x)).find(|p| p.is_file())
}

/// Éditeurs proposés au téléchargement, avec la page officielle de chacun.
#[cfg(windows)]
pub const EDITOR_SITES: &[(&str, &str)] =
    &[("Subtitle Edit", "https://www.nikse.dk/subtitleedit"), ("Notepad++", "https://notepad-plus-plus.org/downloads/")];
#[cfg(not(windows))]
pub const EDITOR_SITES: &[(&str, &str)] = &[("Subtitle Edit", "https://github.com/SubtitleEdit/subtitleedit/releases")];

/// Vrai si ni Subtitle Edit ni Notepad++ n'est détecté, et qu'aucun autre éditeur que le Bloc-notes n'a été choisi.
pub fn no_editor(chosen: &str, found: &[(&str, PathBuf)]) -> bool {
    let chosen = Path::new(chosen);
    let own = chosen.exists() && !chosen.as_os_str().is_empty() && !chosen.file_name().is_some_and(|n| n.eq_ignore_ascii_case("notepad.exe"));
    !own && !found.iter().any(|e| EDITOR_SITES.iter().any(|s| s.0 == e.0))
}

/// Éditeurs trouvés sur le PC, le préféré d'abord.
#[cfg(not(windows))]
pub fn editors() -> Vec<(&'static str, PathBuf)> { crate::unix::editors() }
/// Éditeurs trouvés sur le PC, le préféré d'abord.
#[cfg(windows)]
pub fn editors() -> Vec<(&'static str, PathBuf)> {
    let places = |sub: &str| ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA", "WINDIR"].iter()
        .filter_map(|v| std::env::var_os(v)).map(|d| PathBuf::from(d).join(sub)).find(|p| p.is_file());
    [("Subtitle Edit", "Subtitle Edit\\SubtitleEdit.exe"), ("Notepad++", "Notepad++\\notepad++.exe"), ("Bloc-notes", "notepad.exe")]
        .into_iter().filter_map(|(name, sub)| places(sub).map(|p| (name, p))).collect()
}

pub fn edit(s: &Settings, file: &Path) {
    let chosen = PathBuf::from(&s.editeur);
    #[cfg(not(windows))]
    { let found = editors(); return crate::unix::edit(if chosen.exists() { Some(&chosen) } else { found.first().map(|e| e.1.as_path()) }, file); }
    #[cfg(windows)]
    let editor = if chosen.is_file() { chosen } else { editors().into_iter().next().map_or(PathBuf::from("notepad.exe"), |e| e.1) };
    #[cfg(windows)]
    let _ = std::process::Command::new(editor).arg(file).spawn();
}

/// (début, fin en secondes, texte) de chaque sous-titre, .srt ou .vtt.
pub fn cues(text: &str) -> Vec<(f64, f64, String)> {
    let text = crate::subs::vtt_to_srt(text.trim_start_matches('\u{feff}'));
    let seconds = |t: &str| t.trim().replace(',', ".").split(':').fold(0.0, |a, x| a * 60.0 + x.parse::<f64>().unwrap_or(0.0));
    let mut out = Vec::new();
    for block in text.replace('\r', "").split("\n\n") {
        let mut lines = block.lines().skip_while(|l| !l.contains("-->"));
        let Some((a, b)) = lines.next().and_then(|l| l.split_once("-->")) else { continue };
        let mut words = lines.collect::<Vec<_>>().join(" ");
        for tag in ["<i>", "</i>", "<b>", "</b>", "<u>", "</u>"] { words = words.replace(tag, ""); }
        if !words.trim().is_empty() { out.push((seconds(a), seconds(b), words.trim().to_string())); }
    }
    out
}

/// Paragraphes : nouveau à chaque prise de parole (tiret), ou après une fin de phrase suivie
/// d'une pause, ou quand le paragraphe devient long.
pub fn paragraphs(cues: &[(f64, f64, String)]) -> Vec<(f64, String)> {
    let mut out: Vec<(f64, String)> = Vec::new();
    let mut end = 0.0;
    for (start, stop, words) in cues {
        let new = match out.last() {
            None => true,
            Some((_, p)) => {
                let sentence = p.trim_end_matches(['"', '”', '»', ' ']).ends_with(['.', '!', '?', '…']);
                words.starts_with('-') || words.starts_with('—') || (sentence && (start - end > 0.9 || p.chars().count() > 550))
            }
        };
        match out.last_mut() {
            Some((_, p)) if !new => { p.push(' '); p.push_str(words); }
            _ => out.push((*start, words.clone())),
        }
        end = *stop;
    }
    out
}

pub struct Sheet {
    title: String, info: Vec<String>, link: String, paragraphs: Vec<(f64, String)>, times: bool, copyright: String,
    /// Pour les codes d'un modèle : {DUREE}, {REFERENCE}, {DATE}, {CATEGORIE}, {SOUSCATEGORIE}.
    duration: String, code: String, date: String, category: String, subcategory: String,
}

/// « pub-jwb_201710_8_VIDEO » -> « jwb.201710-8.v ».
fn reference(key: &str) -> String {
    let inner = key.trim_start_matches("pub-").trim_start_matches("docid-").trim_end_matches("_VIDEO");
    let p: Vec<&str> = inner.split('_').collect();
    match p.as_slice() { [a, issue, track] => format!("{a}.{issue}-{track}.v"), [a, track] => format!("{a}.{track}.v"), _ => inner.to_string() }
}

fn minutes(t: f64) -> String { let t = t as u64; format!("{}:{:02}", t / 60, t % 60) }

/// Clé jw.org d'après le nom du fichier (« … (jwb_F_201710_08_r720P) » ou « … jwb_F_201710_08 »).
fn key_of(stem: &str) -> Option<(String, String)> {
    analyse::codes(stem).iter().find_map(|x| analyse::key_from_code(x)).or_else(|| {
        let last = stem.trim_end_matches(')').rsplit([' ', '(']).next()?;
        analyse::key_from_code(&format!("{last}_r720P"))
    })
}

fn sheet(file: &Path, times: bool) -> Result<Sheet, String> {
    let text = String::from_utf8_lossy(&fs::read(file).map_err(|e| e.to_string())?).into_owned();
    let cues = cues(&text);
    let Some(last) = cues.last().map(|c| c.1) else { return Err(crate::i18n::t("Aucun sous-titre lu dans ce fichier.").into()) };
    let stem = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let mut title = stem.rsplit_once(" (").map_or(stem.clone(), |x| x.0.to_string());
    let (mut duration, mut code, mut link) = (minutes(last), String::new(), String::new());
    let (mut date, mut category, mut subcategory) = (String::new(), String::new(), String::new());
    if let Some((lang, key)) = key_of(&stem) {
        code = reference(&key);
        link = format!("https://www.jw.org/finder?srcid=jwlshare&wtlocale={lang}&lank={key}");
        // Titre et durée exacts de jw.org ; sinon ceux du fichier.
        if let Ok(Some(m)) = api::media_item(&lang, &key) {
            title = m.title.clone();
            duration = minutes(m.duration);
            date = api::fr_date(&m.published);
            if let Some(names) = api::category_names(&lang, &m.primary) { (category, subcategory) = names; }
        }
    }
    let info = [format!("Durée : {duration}"), code.clone(), "Source jw.org".to_string()].into_iter().filter(|x| !x.is_empty()).collect();
    let year: String = download::now().chars().take(4).collect();
    Ok(Sheet { title, info, link, paragraphs: paragraphs(&cues), times, copyright: copyright(&year), duration, code, date, category, subcategory })
}

fn esc(t: &str) -> String { export::esc(t) }

fn copyright(year: &str) -> String { format!("www.jw.org © {year} Watch Tower Bible and Tract Society of Pennsylvania") }

fn html(d: &Sheet) -> String {
    let mut h = format!("<!DOCTYPE html><html lang=\"fr\"><head><meta charset=\"utf-8\"><title>{}</title><style>\
@page{{size:A4;margin:10mm 10mm 16mm 10mm;\
@bottom-left{{content:\"{}\";font:8pt 'Noto Sans',sans-serif;color:#7f7f7f}}\
@bottom-right{{content:counter(page) \" / \" counter(pages);font:bold 12pt 'Noto Sans',sans-serif;color:#7f7f7f;border-top:1px solid #d9d9d9}}}}\
body{{font:12pt/1.2 'Noto Sans','Segoe UI',sans-serif;margin:0;color:#000}}\
.title{{font-weight:bold;background:#d9d9d9;line-height:1.38}}.info{{color:#7f7f7f}}.info b{{color:#000;font-weight:normal}}\
.rule{{border-bottom:1px solid #d9d9d9;padding-bottom:1pt;min-height:1.2em}}a{{color:#0563c1}}p{{margin:6pt 0 0}}.t{{color:#7f7f7f}}\
</style></head><body><div class=\"title\">{}</div><br><div class=\"info\">{}</div><div>&nbsp;</div>",
        esc(&d.title), d.copyright, esc(&d.title), d.info.iter().map(|x| esc(x)).collect::<Vec<_>>().join(" <b>|</b> "));
    if !d.link.is_empty() { h.push_str(&format!("<div><a href=\"{0}\">{0}</a></div>", esc(&d.link))); }
    h.push_str("<div class=\"rule\">&nbsp;</div>");
    for (start, text) in &d.paragraphs {
        let time = if d.times { format!("<span class=\"t\">[{}]</span> ", minutes(*start)) } else { String::new() };
        h.push_str(&format!("<p>{time}{}</p>", esc(text)));
    }
    h + "</body></html>"
}

const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
const GREY: &str = "<w:color w:val=\"7F7F7F\"/>";
const RULE: &str = "<w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"D9D9D9\"/></w:pBdr>";

fn run(text: &str, style: &str) -> String { format!("<w:r><w:rPr>{style}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>", esc(text)) }
fn para(props: &str, runs: &str) -> String { format!("<w:p><w:pPr>{props}</w:pPr>{runs}</w:p>") }

fn docx(d: &Sheet) -> Vec<u8> {
    let mut body = para("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"D9D9D9\"/><w:spacing w:line=\"276\" w:lineRule=\"auto\"/>", &run(&d.title, "<w:b/>"));
    body += &para("", "");
    let info: Vec<String> = d.info.iter().map(|x| run(x, GREY)).collect();
    body += &para("", &info.join(&run(" | ", "")));
    body += &para(RULE, "");
    if d.link == "{LIEN}" {
        body += &para(RULE, &run(&d.link, ""));
        body += &para(RULE, "");
    } else if !d.link.is_empty() {
        body += &para(RULE, &format!("<w:hyperlink r:id=\"rLink\">{}</w:hyperlink>", run(&d.link, "<w:color w:val=\"0563C1\"/><w:u w:val=\"single\"/>")));
        body += &para(RULE, "");
    }
    for (start, text) in &d.paragraphs {
        let time = if d.times { run(&format!("[{}] ", minutes(*start)), GREY) } else { String::new() };
        body += &para("<w:spacing w:before=\"120\"/>", &(time + &run(text, "")));
    }
    let document = format!("{XML}<w:document {NS}><w:body>{body}<w:sectPr><w:footerReference w:type=\"default\" r:id=\"rFooter\"/>\
<w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"567\" w:right=\"567\" w:bottom=\"567\" w:left=\"567\" w:header=\"567\" w:footer=\"567\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>");
    // Trait court et numéros de page : le XML du modèle.
    let footer = include_str!("../assets/pied-de-page.xml").replace("{COPYRIGHT}", &esc(&d.copyright));
    let styles = format!("{XML}<w:styles {NS}><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/>\
<w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:rPr><w:rFonts w:ascii=\"Noto Sans\" w:hAnsi=\"Noto Sans\" w:cs=\"Noto Sans\"/><w:sz w:val=\"24\"/><w:szCs w:val=\"24\"/><w:lang w:val=\"fr-BE\"/></w:rPr></w:style></w:styles>");
    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let link = if d.link.is_empty() || d.link == "{LIEN}" { String::new() } else { format!("<Relationship Id=\"rLink\" Type=\"{REL}/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>", esc(&d.link)) };
    let rels = format!("{XML}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rStyles\" Type=\"{REL}/styles\" Target=\"styles.xml\"/><Relationship Id=\"rFooter\" Type=\"{REL}/footer\" Target=\"footer1.xml\"/>{link}</Relationships>");
    let root = format!("{XML}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"word/document.xml\"/></Relationships>");
    const WORD: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let types = format!("{XML}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/word/document.xml\" ContentType=\"{WORD}.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"{WORD}.styles+xml\"/>\
<Override PartName=\"/word/footer1.xml\" ContentType=\"{WORD}.footer+xml\"/></Types>");
    export::zip(&[("[Content_Types].xml", types), ("_rels/.rels", root), ("word/document.xml", document),
        ("word/styles.xml", styles), ("word/footer1.xml", footer), ("word/_rels/document.xml.rels", rels)])
}

/// Avec Microsoft Word, le PDF a exactement la mise en page du document.
fn word_pdf(document: &[u8], dest: &Path) -> bool {
    let source = std::env::temp_dir().join("JW-Video-Downloader-sous-titres.docx");
    if fs::write(&source, document).is_err() { return false; }
    let done = crate::win::word_pdf(&source, dest) && dest.is_file();
    let _ = fs::remove_file(&source);
    done
}

/// Le modèle Word à remplir ; None : la mise en page habituelle de l'application.
fn template(s: &Settings) -> Result<Option<Cow<'static, [u8]>>, String> {
    Ok(match s.modele.as_str() {
        "livret" => Some(modele::LIVRET.into()),
        "bandeau" => Some(modele::BANDEAU.into()),
        "perso" => {
            let file = Path::new(&s.modele_perso);
            if !file.is_file() { return Err(t("Choisissez le fichier Word de votre mise en page.").into()); }
            if fs::metadata(file).map_err(|e| e.to_string())?.len() > 20_000_000 { return Err(t("Ce fichier Word de mise en page est illisible.").into()); }
            Some(fs::read(file).map_err(|e| e.to_string())?.into())
        }
        _ => None,
    })
}

fn fill(d: &Sheet, template: &[u8]) -> Result<Vec<u8>, String> {
    let mut codes: Vec<(&str, String)> = Vec::new();
    // Sans sous-catégorie, la virgule qui la précède disparaît avec elle.
    if d.subcategory.is_empty() { codes.push((", {SOUSCATEGORIE}", String::new())); }
    codes.extend([("{TITRE}", d.title.clone()), ("{DUREE}", d.duration.clone()), ("{REFERENCE}", d.code.clone()), ("{DATE}", d.date.clone()),
        ("{CATEGORIE}", d.category.clone()), ("{SOUSCATEGORIE}", d.subcategory.clone()), ("{COPYRIGHT}", d.copyright.clone())]);
    let paragraphs: Vec<(String, String)> = d.paragraphs.iter()
        .map(|(start, text)| (if d.times { minutes(*start) } else { String::new() }, text.clone())).collect();
    modele::fill(template, &modele::Fill { codes: &codes, link: &d.link, paragraphs: &paragraphs })
}

/// Un modèle de départ à modifier dans Word : la mise en page actuelle avec les codes à la place des valeurs.
pub fn starter() -> Vec<u8> {
    let code = |x: &str| x.to_string();
    docx(&Sheet {
        title: code("{TITRE}"), info: vec![code("Durée : {DUREE}"), code("{REFERENCE}"), code("Source jw.org")], link: code("{LIEN}"),
        paragraphs: vec![(0.0, code("{TEXTE}"))], times: false, copyright: code("{COPYRIGHT}"),
        duration: String::new(), code: String::new(), date: String::new(), category: String::new(), subcategory: String::new(),
    })
}

/// Écrit le document à côté du sous-titre, sans écraser un fichier existant.
/// Le booléen est vrai si le PDF n'a pas pu suivre le modèle choisi (ni Word ni LibreOffice).
pub fn convert(s: &Settings, file: &Path, word: bool, times: bool) -> Result<(PathBuf, bool), String> {
    let template = template(s)?;
    let sheet = sheet(file, times)?;
    let document = match &template { Some(m) => fill(&sheet, m)?, None => docx(&sheet) };
    let ext = if word { "docx" } else { "pdf" };
    let stem = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let mut dest = file.with_file_name(format!("{stem}.{ext}"));
    let mut n = 2;
    while dest.exists() { dest = file.with_file_name(format!("{stem} ({n}).{ext}")); n += 1; }
    if word { fs::write(&dest, document).map_err(|e| e.to_string())?; return Ok((dest, false)); }
    if word_pdf(&document, &dest) { return Ok((dest, false)); }
    Ok((export::pdf(&html(&sheet), &dest)?, template.is_some()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn sheet_parts() {
        let c = super::cues("WEBVTT\n\n00:01.000 --> 00:02.000\nBonjour.\n\n00:05.000 --> 00:06.000\nSuite\n\n00:06.000 --> 00:07.000\nfin.\n");
        assert_eq!(super::paragraphs(&c).len(), 2);
        assert_eq!(super::reference("pub-jwb_201710_8_VIDEO"), "jwb.201710-8.v");
    }

    /// Les modèles fournis et le modèle de départ se remplissent sans laisser de code.
    #[test]
    fn templates_leave_no_code() {
        for template in [crate::modele::LIVRET.to_vec(), crate::modele::BANDEAU.to_vec(), super::starter()] {
            let mut sheet = super::Sheet {
                title: "Titre".into(), info: vec![], link: "https://www.jw.org/".into(), paragraphs: vec![(1.0, "Texte".into())], times: true,
                copyright: "©".into(), duration: "1:00".into(), code: "a.1.v".into(), date: "01/01/2026".into(), category: "Cat".into(), subcategory: String::new(),
            };
            let out = super::fill(&sheet, &template).unwrap();
            assert!(crate::modele::leftovers(&out).is_empty());
            sheet.subcategory = "Sous".into();
            assert!(crate::modele::leftovers(&super::fill(&sheet, &template).unwrap()).is_empty());
        }
    }

    /// Essai manuel : JW_SRT=video.srt JW_MODELE=bandeau JW_WORD=1 cargo test essai_modele -- --ignored
    #[test]
    #[ignore = "manuel"]
    fn essai_modele() {
        let var = |n: &str| std::env::var(n).unwrap_or_default();
        let s = crate::settings::Settings { modele: var("JW_MODELE"), modele_perso: var("JW_PERSO"), ..Default::default() };
        println!("{:?}", super::convert(&s, std::path::Path::new(&var("JW_SRT")), var("JW_WORD") == "1", false));
    }
}
