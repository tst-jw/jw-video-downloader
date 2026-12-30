//! Publications lues en MP3 (Bible, livres, revues), sous « Audio ».
//! L'API n'a pas de liste des publications : celle des livres et des revues est lue dans la bibliothèque
//! de jw.org, les fichiers avec GETPUBMEDIALINKS (un appel par publication). Rien n'est lu avant qu'une
//! branche soit ouverte, cochée, ou que l'un de ses fichiers soit trouvé dans le dossier.
use crate::{analyse, api::{self, Media, SubCat, VFile}, catalog::{self, Catalog}, i18n::t, settings::Settings};
use serde::Deserialize;
use std::{collections::{BTreeMap, HashSet}, path::Path};

/// Les clés de cette partie de l'arbre commencent par « $ ».
const BIBLE: &str = "$bible";
const BOOKS: &str = "$livres";
const MAGAZINES: &str = "$revues";
const SITE: &str = "https://www.jw.org/";
/// Rubriques « Livres » et « Revues » de la bibliothèque de jw.org.
const BOOKS_DOC: u32 = 1011210;
const MAGAZINES_DOC: u32 = 1011209;
/// Aucune revue n'a d'enregistrement plus ancien.
const FIRST_YEAR: u32 = 2011;

pub fn is_publication(key: &str) -> bool { key.starts_with('$') }

fn node(key: String, name: String, container: bool) -> SubCat {
    SubCat { key, kind: if container { "container" } else { "ondemand" }.into(), name, tags: Vec::new() }
}

/// Les trois branches ajoutées sous « Audio ».
pub fn roots() -> Vec<SubCat> {
    [(BIBLE, t("Bible")), (BOOKS, t("Livres")), (MAGAZINES, t("Revues"))].map(|(k, n)| node(k.into(), n.into(), true)).into()
}

pub fn subcategories(lang: &str, key: &str) -> Result<Vec<SubCat>, String> {
    if key == BIBLE {
        return Ok(bible(lang)?.into_iter().map(|(num, name, _)| node(format!("{BIBLE}:{num}"), name, false)).collect());
    }
    if key == BOOKS {
        return Ok(books(lang)?.into_iter().map(|(code, name)| node(format!("{BOOKS}:{code}"), name, false)).collect());
    }
    let latest = library(lang, MAGAZINES_DOC)?;
    // Dernière année enregistrée de chaque revue, d'après les dernières parutions.
    let mut last: BTreeMap<String, u32> = BTreeMap::new();
    for (code, issue) in audio_links(&latest) {
        let year = issue.get(..4).and_then(|y| y.parse().ok()).unwrap_or(0);
        let max = last.entry(code).or_default();
        *max = (*max).max(year);
    }
    if key == MAGAZINES {
        return Ok(options(&latest, "pubFilter").into_iter().filter(|o| last.contains_key(&o.0))
            .map(|(code, name)| node(format!("{MAGAZINES}:{code}"), name, true)).collect());
    }
    let code = key.rsplit(':').next().unwrap_or("");
    let max = last.get(code).copied().unwrap_or(0);
    Ok((FIRST_YEAR..=max).rev().map(|y| node(format!("{MAGAZINES}:{code}:{y}"), y.to_string(), false)).collect())
}

/// Les enregistrements d'une branche finale (un livre de la Bible, un livre, une année d'une revue).
pub fn media(lang: &str, key: &str) -> Result<Vec<Media>, String> {
    let parts: Vec<&str> = key.split(':').collect();
    match parts.as_slice() {
        [BIBLE, num] => {
            let num: u32 = num.parse().unwrap_or(0);
            Ok(bible(lang)?.into_iter().find(|b| b.0 == num).map(|b| b.2).unwrap_or_default())
        }
        [BOOKS, code] => publication(lang, code, ""),
        [MAGAZINES, code, year] => {
            let page = library(lang, MAGAZINES_DOC)?;
            let url = format!("{}?pubFilter={code}&yearFilter={year}", canonical(&page)?);
            let mut issues: Vec<String> = audio_links(&api::fetch(&url)?).into_iter()
                .filter(|(c, issue)| c == code && issue.starts_with(year)).map(|x| x.1).collect();
            issues.sort();
            issues.dedup();
            Ok(parallel(&issues, |issue| publication(lang, code, issue))?.into_iter().flatten().collect())
        }
        _ => Ok(Vec::new()),
    }
}

/// Plusieurs lectures à la fois ; la première erreur est rendue.
fn parallel<T: Sync, R: Send>(items: &[T], read: impl Fn(&T) -> Result<R, String> + Sync) -> Result<Vec<R>, String> {
    let mut out = Vec::new();
    for group in items.chunks(4) {
        let read = &read;
        let done: Vec<_> = std::thread::scope(|s| {
            let handles: Vec<_> = group.iter().map(|x| s.spawn(move || read(x))).collect();
            handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("lecture interrompue".into()))).collect()
        });
        for r in done { out.push(r?); }
    }
    Ok(out)
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default, rename = "pubName")] name: String,
    #[serde(default)] files: BTreeMap<String, BTreeMap<String, Vec<Track>>>,
}

#[derive(Deserialize, Clone)]
struct Track {
    #[serde(default)] title: String,
    file: Link,
    #[serde(default)] filesize: u64,
    #[serde(default)] duration: f64,
    #[serde(default)] booknum: u32,
    #[serde(default)] track: u32,
    #[serde(default)] mimetype: String,
}

#[derive(Deserialize, Clone)]
struct Link {
    url: String,
    #[serde(default, rename = "modifiedDatetime")] modified: String,
    #[serde(default)] checksum: String,
}

/// (nom de la publication, enregistrements) ; rien si jw.org n'en a pas.
fn read(lang: &str, query: &str) -> Result<(String, Vec<Track>), String> {
    let url = format!("{}?output=json&alllangs=0&fileformat=MP3&langwritten={lang}&txtCMSLang={lang}&{query}", api::PUB_MEDIA);
    let text = match api::fetch(&url) {
        Ok(t) => t,
        // 404 : pas d'enregistrement ; 400 : abréviation inconnue (un fichier qui ressemble à un nom de jw.org).
        Err(e) if e.contains("status code 404") || e.contains("status code 400") => return Ok(Default::default()),
        Err(e) => return Err(e),
    };
    let answer: Answer = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let mut tracks: Vec<Track> = answer.files.into_values().flat_map(|formats| formats.into_values().flatten())
        .filter(|x| x.mimetype == "audio/mpeg").collect();
    tracks.sort_by_key(|x| (x.booknum, x.track));
    Ok((plain(&answer.name), tracks))
}

/// `place` : [dossier, sous-dossier] où ces fichiers sont rangés.
fn to_media(x: Track, place: &[String], published: &str) -> Media {
    let url = x.file.url.clone();
    let mut m: Media = serde_json::from_str("{}").expect("vidéo vide");
    m.key = format!("${}", catalog::orig_code(&url));
    m.title = plain(&x.title);
    m.duration = x.duration;
    m.published = published.into();
    m.place = place.to_vec();
    m.files.push(VFile { url, filesize: x.filesize, modified: x.file.modified, label: String::new(), mimetype: x.mimetype,
        checksum: x.file.checksum, subtitled: false, subtitles: None });
    m
}

/// Un livre (`issue` vide) ou un numéro d'une revue.
fn publication(lang: &str, code: &str, issue: &str) -> Result<Vec<Media>, String> {
    let query = if issue.is_empty() { format!("pub={code}") } else { format!("pub={code}&issue={issue}") };
    let (name, tracks) = read(lang, &query)?;
    let (mut place, mut published) = (vec![name], String::new());
    if let (Some(year), Some(month)) = (issue.get(..4), issue.get(4..6)) {
        place.push(year.into());
        published = format!("{year}-{month}-{}", issue.get(6..8).unwrap_or("01"));
    }
    Ok(tracks.into_iter().map(|x| to_media(x, &place, &published)).collect())
}

/// La Bible en un seul appel : (numéro, nom du livre, chapitres).
fn bible(lang: &str) -> Result<Vec<(u32, String, Vec<Media>)>, String> {
    let mut books: BTreeMap<u32, Vec<Track>> = BTreeMap::new();
    for x in read(lang, "pub=nwt")?.1 { if x.booknum > 0 { books.entry(x.booknum).or_default().push(x); } }
    books.into_iter().map(|(num, tracks)| {
        // « Genèse - Chapitre 1 » ; sans tiret (les Psaumes…), le nom est demandé à jw.org.
        let name = match tracks[0].title.rsplit_once(" - ") {
            Some((name, _)) => plain(name),
            None => read(lang, &format!("pub=nwt&booknum={num}"))?.0,
        };
        let place = ["Bible".to_string(), name.clone()];
        Ok((num, name, tracks.into_iter().map(|x| to_media(x, &place, "")).collect()))
    }).collect()
}

fn library(lang: &str, doc: u32) -> Result<String, String> {
    api::fetch(&format!("{SITE}finder?wtlocale={lang}&docid={doc}&srcid=share"))
}

/// Les livres qui ont un enregistrement : (abréviation, titre). La bibliothèque en montre 12 par page.
fn books(lang: &str) -> Result<Vec<(String, String)>, String> {
    let first = library(lang, BOOKS_DOC)?;
    let base = canonical(&first)?;
    let starts: Vec<usize> = (1..=last_start(&first) / 12).map(|i| i * 12).collect();
    let mut pages = parallel(&starts, |n| api::fetch(&format!("{base}?start={n}")))?;
    pages.insert(0, first);
    let names: BTreeMap<String, String> = options(&pages[0], "pubFilter").into_iter().collect();
    let mut seen = HashSet::new();
    Ok(pages.iter().flat_map(|p| audio_links(p)).filter(|x| seen.insert(x.0.clone()))
        .map(|(code, _)| { let name = names.get(&code).cloned().unwrap_or_else(|| code.clone()); (code, name) }).collect())
}

fn canonical(page: &str) -> Result<String, String> {
    page.split_once("<link rel=\"canonical\" href=\"").and_then(|x| x.1.split_once('"')).map(|x| x.0.to_string())
        .filter(|u| u.starts_with(SITE)).ok_or_else(|| t("La bibliothèque de jw.org n'a pas pu être lue.").into())
}

/// Le plus grand « ?start= » de la pagination.
fn last_start(page: &str) -> usize {
    page.split("?start=").skip(1).filter_map(|x| x.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()).max().unwrap_or(0)
}

/// Les boutons « Audio » d'une page : (abréviation, numéro de la revue ou rien).
fn audio_links(page: &str) -> Vec<(String, String)> {
    page.split("data-jsonurl=\"").skip(1).filter_map(|x| {
        let url = x.split_once('"')?.0.replace("&amp;", "&");
        if !url.contains("fileformat=MP3") { return None; }
        let value = |key: &str| url.split(['?', '&']).find_map(|p| p.strip_prefix(key)).unwrap_or("").to_string();
        let (code, issue) = (value("pub="), value("issue="));
        let safe = |s: &str| s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        (!code.is_empty() && safe(&code) && safe(&issue)).then_some((code, issue))
    }).collect()
}

/// Les choix d'une liste déroulante : (valeur, texte).
fn options(page: &str, id: &str) -> Vec<(String, String)> {
    let Some(list) = page.split_once(&format!("id=\"{id}\"")).and_then(|x| x.1.split_once("</select>")) else { return Vec::new() };
    list.0.split("<option").skip(1).filter_map(|x| {
        let value = x.split_once("value=\"")?.1.split_once('"')?.0;
        let text = x.split_once('>')?.1.split_once('<')?.0;
        (!value.is_empty()).then(|| (value.to_string(), plain(text)))
    }).collect()
}

/// Texte sans balises ni entités HTML.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(['<', '&']) {
        out.push_str(&rest[..i]);
        let tag = rest[i..].starts_with('<');
        let Some(end) = rest[i..].find(if tag { '>' } else { ';' }) else { rest = &rest[i..]; break };
        if !tag {
            let name = &rest[i + 1..i + end];
            let number = name.strip_prefix("#x").and_then(|n| u32::from_str_radix(n, 16).ok())
                .or_else(|| name.strip_prefix('#').and_then(|n| n.parse().ok())).and_then(char::from_u32);
            match number.or(match name { "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'), "quot" => Some('"'), "apos" => Some('\''), "nbsp" => Some('\u{a0}'), _ => None }) {
                Some(c) => out.push(c),
                None => out.push_str(&rest[i..i + end + 1]),
            }
        }
        rest = &rest[i + end + 1..];
    }
    out.push_str(rest);
    out.trim().to_string()
}

/// La publication d'après un nom d'origine en minuscules : (abréviation, numéro de la revue ou rien).
/// « nwt_01_ge_f_01 », « lff_f_01 », « w_f_202609_01 ».
fn from_code(code: &str, lang: &str) -> Option<(String, String)> {
    let p: Vec<&str> = code.split('_').collect();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let lang = lang.to_lowercase();
    if !p.last().is_some_and(|x| digits(x)) { return None; }
    let (name, issue) = match p.as_slice() {
        ["nwt", _, _, l, _] if *l == lang => ("nwt", ""),
        [name, l, _] if *l == lang => (*name, ""),
        [name, l, issue, _] if *l == lang && digits(issue) && (issue.len() == 6 || issue.len() == 8) => (*name, *issue),
        _ => return None,
    };
    (!name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then(|| (name.to_string(), issue.to_string()))
}

/// Ajoute au catalogue les publications dont un fichier est dans le dossier : l'analyse, le contrôle et
/// l'export les reconnaissent alors comme les autres audios. Les autres publications ne sont pas lues.
pub fn add_present(c: &mut Catalog, s: &Settings) -> Result<(), String> {
    let root = Path::new(s.dossier.trim());
    if s.dossier.trim().is_empty() || !root.is_dir() { return Ok(()); }
    let mut known: HashSet<String> = c.media.values().flat_map(|m| m.files.iter().map(|f| catalog::orig_code(&f.url))).collect();
    let mut wanted = std::collections::BTreeSet::new();
    for (file, _) in analyse::sounds(root) {
        let codes = analyse::audio_code(&file);
        if codes.iter().any(|x| known.contains(x)) { continue; }
        if let Some(p) = codes.iter().find_map(|x| from_code(x, &s.langue)) { wanted.insert(p); }
    }
    for (code, issue) in wanted {
        let list = if code == "nwt" { bible(&s.langue)?.into_iter().flat_map(|b| b.2).collect() } else { publication(&s.langue, &code, &issue)? };
        for m in list {
            if !m.files.iter().all(|f| known.insert(catalog::orig_code(&f.url))) { continue; }
            c.homes.insert(m.key.clone(), m.place.clone());
            c.media.insert(m.key.clone(), m);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codes() {
        let got = |c: &str| from_code(c, "F").map(|x| format!("{}/{}", x.0, x.1));
        assert_eq!(got("nwt_01_ge_f_01").as_deref(), Some("nwt/"));
        assert_eq!(got("lff_f_01").as_deref(), Some("lff/"));
        assert_eq!(got("w_f_202609_01").as_deref(), Some("w/202609"));
        assert_eq!(got("w_f_20121115_01").as_deref(), Some("w/20121115"));
        assert_eq!(got("lff_e_01"), None);
        assert_eq!(got("jwb-142_f_04"), Some("jwb-142/".into()));
        assert_eq!(got("ma chanson"), None);
    }
    #[test]
    fn html() {
        assert_eq!(plain("N<sup>o</sup>&nbsp;1 &#39;a&#x27; &amp; b &zz; c"), "No\u{a0}1 'a' & b &zz; c");
        let page = r#"<select id="pubFilter"><option value="">Tout</option><option a="b" value="bh">La Bible &amp; vous</option></select>
            <a data-jsonurl="https://x/G?output=json&amp;pub=bh&amp;fileformat=MP3%2CAAC&amp;issue=202601"></a><a data-jsonurl="https://x/G?pub=zz&amp;fileformat=PDF"></a>
            <a href="fr/livres/?start=12"></a><a href="fr/livres/?start=120"></a>"#;
        assert_eq!(options(page, "pubFilter"), [("bh".to_string(), "La Bible & vous".to_string())]);
        assert_eq!(audio_links(page), [("bh".to_string(), "202601".to_string())]);
        assert_eq!(last_start(page), 120);
    }
    #[test]
    #[ignore = "réseau"]
    fn live() {
        let b = subcategories("F", BIBLE).unwrap();
        assert_eq!(b.len(), 66);
        println!("{:?}", b.iter().map(|x| &x.name).collect::<Vec<_>>());
        assert_eq!(media("F", "$bible:1").unwrap().len(), 50);
        let books = subcategories("F", BOOKS).unwrap();
        println!("{} livres : {:?}", books.len(), books.iter().take(4).map(|x| &x.name).collect::<Vec<_>>());
        assert!(books.len() > 20 && !media("F", "$livres:lff").unwrap().is_empty());
        let m = subcategories("F", MAGAZINES).unwrap();
        println!("{:?}", m.iter().map(|x| &x.name).collect::<Vec<_>>());
        let w = subcategories("F", "$revues:w").unwrap();
        assert!(w.len() > 10);
        let year = media("F", "$revues:w:2025").unwrap();
        println!("{} {:?} {:?}", year.len(), year[0].place, year[0].title);
        assert!(year.len() > 50);
        for lang in ["E", "T", "X"] { assert!(!subcategories(lang, BOOKS).unwrap().is_empty() && !subcategories(lang, MAGAZINES).unwrap().is_empty(), "{lang}"); }
    }
    #[test]
    #[ignore = "réseau"]
    fn live_present() {
        let dir = std::env::temp_dir().join(format!("jw-pubs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["a (nwt_19_Ps_F_001)", "b (lff_F_01)", "c (w_F_202609_01)", "ma chanson", "d (zzz_F_01)"] { std::fs::write(dir.join(format!("{n}.mp3")), "x").unwrap(); }
        let mut c = Catalog { media: Default::default(), groups: Vec::new(), homes: Default::default() };
        let s = Settings { dossier: dir.to_string_lossy().into_owned(), langue: "F".into(), ..Default::default() };
        add_present(&mut c, &s).unwrap();
        for k in ["$nwt_19_ps_f_001", "$lff_f_01", "$w_f_202609_01"] { println!("{k} {:?}", c.home(k).unwrap()); }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
