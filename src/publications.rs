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

/// Le titre d'un livre d'après ses enregistrements ; rien pour les autres branches.
pub fn book_title(key: &str, list: &[Media]) -> Option<String> {
    if key.strip_prefix(BOOKS)?.is_empty() { return None; }
    list.first()?.place.first().filter(|n| !n.is_empty()).cloned()
}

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
    let parts: Vec<&str> = key.split(':').collect();
    match parts.as_slice() {
        [_, code, year] => issue_nodes(lang, code, year),
        _ => {
            let code = parts.last().copied().unwrap_or("");
            let max = last.get(code).copied().unwrap_or(0);
            Ok((FIRST_YEAR..=max).rev().map(|y| node(format!("{MAGAZINES}:{code}:{y}"), y.to_string(), true)).collect())
        }
    }
}

/// Les numéros d'une année, dans l'ordre de parution, nommés comme sur jw.org (« Septembre 2026 », « N° 2 2016 »).
fn issue_nodes(lang: &str, code: &str, year: &str) -> Result<Vec<SubCat>, String> {
    let page = library(lang, MAGAZINES_DOC)?;
    let url = format!("{}?pubFilter={code}&yearFilter={year}", canonical(&page)?);
    let mut issues: Vec<String> = audio_links(&api::fetch(&url)?).into_iter()
        .filter(|(c, issue)| c == code && issue.starts_with(year)).map(|x| x.1).collect();
    issues.sort();
    issues.dedup();
    let names = parallel(&issues, |issue| read(lang, &format!("pub={code}&issue={issue}")).map(|x| x.2))?;
    Ok(issues.iter().zip(names).map(|(issue, name)| {
        let name = if name.is_empty() { issue.clone() } else { name };
        node(format!("{MAGAZINES}:{code}:{year}:{issue}"), name, false)
    }).collect())
}

/// Les enregistrements d'une branche finale (un livre de la Bible, un livre, un numéro d'une revue).
pub fn media(lang: &str, key: &str) -> Result<Vec<Media>, String> {
    let parts: Vec<&str> = key.split(':').collect();
    match parts.as_slice() {
        [BIBLE, num] => {
            let num: u32 = num.parse().unwrap_or(0);
            Ok(bible(lang)?.into_iter().find(|b| b.0 == num).map(|b| b.2).unwrap_or_default())
        }
        [BOOKS, code] => publication(lang, code, ""),
        [MAGAZINES, code, _, issue] => publication(lang, code, issue),
        _ => Ok(Vec::new()),
    }
}

/// Lit les branches finales d'une branche dépliée (les livres de la Bible, les livres), par paquets :
/// l'arbre prend ses couleurs sans attendre un clic. Ce qui est illisible sera relu au clic.
pub fn read_branch(lang: &str, keys: &[String], send: impl Fn(Vec<(String, Vec<Media>)>)) {
    if keys.first().is_some_and(|k| k.starts_with(BIBLE)) {
        // Toute la Bible tient dans un seul appel.
        let Ok(books) = bible(lang) else { return };
        send(books.into_iter().map(|(num, _, list)| (format!("{BIBLE}:{num}"), list)).filter(|x| keys.contains(&x.0)).collect());
        return;
    }
    for group in keys.chunks(8) {
        let Ok(lists) = parallel(group, |k| Ok(media(lang, k).ok())) else { continue };
        send(group.iter().cloned().zip(lists).filter_map(|(k, list)| Some((k, list?))).collect());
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
    #[serde(default, rename = "formattedDate")] date: String,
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
    #[serde(default)] docid: u64,
    #[serde(default)] mimetype: String,
}

#[derive(Deserialize, Clone)]
struct Link {
    url: String,
    #[serde(default, rename = "modifiedDatetime")] modified: String,
    #[serde(default)] checksum: String,
}

/// (nom de la publication, enregistrements, date du numéro) ; rien si jw.org n'en a pas.
fn read(lang: &str, query: &str) -> Result<(String, Vec<Track>, String), String> {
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
    Ok((plain(&answer.name), tracks, plain(&answer.date.replace("<sup>o</sup>", "°"))))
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
    // Un chapitre d'un livre ou un article a son numéro de page ; un chapitre de la Bible, sa référence.
    if x.docid > 0 { m.page = format!("docid={}", x.docid); }
    else if x.booknum > 0 && x.track > 0 { m.page = format!("pub=nwt&bible={:02}{:03}000", x.booknum, x.track); }
    m.files.push(VFile { url, filesize: x.filesize, modified: x.file.modified, label: String::new(), mimetype: x.mimetype,
        checksum: x.file.checksum, subtitled: false, subtitles: None });
    m
}

/// Le dossier d'un numéro : « 2026-09, Septembre 2026 ». Le début garde les numéros dans l'ordre
/// (avec le jour pour ceux qui paraissaient deux fois par mois).
fn issue_folder(issue: &str, name: &str) -> String {
    let mut code = [issue.get(..4), issue.get(4..6), issue.get(6..8)].into_iter().flatten().collect::<Vec<_>>().join("-");
    if !name.is_empty() { code = format!("{code}, {name}"); }
    code
}

/// Un livre (`issue` vide) ou un numéro d'une revue.
fn publication(lang: &str, code: &str, issue: &str) -> Result<Vec<Media>, String> {
    let query = if issue.is_empty() { format!("pub={code}") } else { format!("pub={code}&issue={issue}") };
    let (name, mut tracks, date) = read(lang, &query)?;
    // Les articles d'une revue sont numérotés, pour rester dans l'ordre une fois dans un dossier.
    if !issue.is_empty() {
        for x in &mut tracks { if x.track > 0 { x.title = format!("{:02}. {}", x.track, x.title); } }
    }
    let (mut place, mut published) = (vec![name], String::new());
    if let (Some(year), Some(month)) = (issue.get(..4), issue.get(4..6)) {
        place.push(year.into());
        place.push(issue_folder(issue, &date));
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

/// Au-delà, un numéro ne peut plus être une parution récente : sa date de couverture précède de peu sa mise en ligne.
const RECENT_MONTHS: u32 = 6;

/// « 2026-12-30 » ou « 202612 » -> rang du mois.
fn month_rank(date: &str) -> u32 {
    let digits: String = date.chars().filter(char::is_ascii_digit).take(6).collect();
    let n: u32 = digits.parse().unwrap_or(0);
    n / 100 * 12 + n % 100
}

/// Ce qui a déjà été vu : identifiant -> jour de la première fois (vide : déjà là à la première recherche).
type Seen = BTreeMap<String, String>;

fn read_seen(file: &Path) -> Option<Seen> {
    Some(std::fs::read_to_string(file).ok()?.lines().filter_map(|l| l.split_once('\t').map(|(a, b)| (a.into(), b.into()))).collect())
}

fn write_seen(file: &Path, seen: &Seen) {
    if let Some(dir) = file.parent() { let _ = std::fs::create_dir_all(dir); }
    let _ = std::fs::write(file, seen.iter().map(|(a, b)| format!("{a}\t{b}\r\n")).collect::<String>());
}

/// Note ce qui n'avait pas encore été vu et le rend ; la première fois, tout est noté sans rien annoncer.
fn note_new(seen: Option<Seen>, ids: &[String], today: &str) -> (Seen, Vec<String>) {
    let first = seen.is_none();
    let mut seen = seen.unwrap_or_default();
    let mut new = Vec::new();
    for id in ids {
        if seen.contains_key(id) { continue; }
        seen.insert(id.clone(), if first { String::new() } else { today.into() });
        if !first { new.push(id.clone()); }
    }
    (seen, new)
}

/// Les livres ajoutés ces 30 derniers jours (depuis `cutoff`), vus pour la première fois par « Nouveautés » :
/// (enregistrements, combien sont nouveaux depuis la dernière visite).
fn new_books(lang: &str, data: &Path, cutoff: &str, today: &str) -> Result<(Vec<Media>, usize), String> {
    let codes: Vec<String> = books(lang)?.into_iter().map(|x| x.0).collect();
    // Une liste vide : la page n'a pas été comprise, rien n'est noté.
    if codes.is_empty() { return Ok(Default::default()); }
    let file = data.join(format!("livres-connus-{lang}.txt"));
    let (mut seen, new) = note_new(read_seen(&file), &codes, today);
    let (mut out, mut count) = (Vec::new(), 0);
    for code in codes {
        let Some(day) = seen.get(&code).filter(|d| d.as_str() >= cutoff).cloned() else { continue };
        match publication(lang, &code, "") {
            Ok(list) if !list.is_empty() => {
                if new.contains(&code) { count += list.len(); }
                out.extend(list.into_iter().map(|mut m| { m.released = day.clone(); m }));
            }
            // Illisible cette fois : il sera annoncé à la prochaine recherche.
            _ => if new.contains(&code) { seen.remove(&code); },
        }
    }
    write_seen(&file, &seen);
    Ok((out, count))
}

/// Jour de mise en ligne d'un numéro : la date médiane de ses fichiers. Quelques-uns sont prêts plus tôt,
/// d'autres sont corrigés plus tard.
fn release_day(list: &[Media]) -> Option<String> {
    let mut days: Vec<&str> = list.iter().filter_map(|m| m.files.first()?.modified.get(..10)).collect();
    days.sort();
    days.get(days.len() / 2).map(|d| d.to_string())
}

/// Les numéros des revues mis en ligne depuis `cutoff`, d'après la date de leurs fichiers.
fn new_magazines(lang: &str, data: &Path, cutoff: &str, today: &str) -> Result<(Vec<Media>, usize), String> {
    let oldest = month_rank(today).saturating_sub(RECENT_MONTHS);
    let issues: Vec<(String, String)> = audio_links(&library(lang, MAGAZINES_DOC)?).into_iter()
        .filter(|x| !x.1.is_empty() && month_rank(&x.1) >= oldest).collect();
    let lists = parallel(&issues, |x| publication(lang, &x.0, &x.1))?;
    let (mut out, mut ids) = (Vec::new(), Vec::new());
    for ((code, issue), list) in issues.iter().zip(lists) {
        let Some(day) = release_day(&list) else { continue };
        if day.as_str() < cutoff { continue; }
        ids.push(format!("{code} {issue}"));
        out.push((format!("{code} {issue}"), list.into_iter().map(|mut m| { m.released = day.clone(); m }).collect::<Vec<_>>()));
    }
    if issues.is_empty() { return Ok(Default::default()); }
    let file = data.join(format!("revues-connues-{lang}.txt"));
    let (seen, new) = note_new(read_seen(&file), &ids, today);
    write_seen(&file, &seen);
    let count = out.iter().filter(|x| new.contains(&x.0)).map(|x| x.1.len()).sum();
    Ok((out.into_iter().flat_map(|x| x.1).collect(), count))
}

/// Pour « Nouveautés » : les revues parues et les livres ajoutés récemment, et le nombre de fichiers nouveaux
/// depuis la dernière visite. Une bibliothèque de jw.org illisible est seulement laissée de côté.
pub fn news(lang: &str, data: &Path, cutoff: &str, today: &str) -> (Vec<Media>, usize) {
    let mut out: (Vec<Media>, usize) = Default::default();
    for (list, count) in [new_magazines(lang, data, cutoff, today), new_books(lang, data, cutoff, today)].into_iter().flatten() {
        out.0.extend(list);
        out.1 += count;
    }
    out
}

/// Ajoute au catalogue les publications dont un fichier est dans le dossier : l'analyse, le contrôle et
/// l'export les reconnaissent alors comme les autres audios. Les autres publications ne sont pas lues.
pub fn add_present(c: &mut Catalog, s: &Settings) -> Result<(), String> {
    let root = Path::new(s.dossier.trim());
    if s.dossier.trim().is_empty() || !root.is_dir() { return Ok(()); }
    let mut known: HashSet<String> = c.media.values().flat_map(|m| m.files.iter().map(|f| catalog::orig_code(&f.url))).collect();
    let mut wanted = std::collections::BTreeSet::new();
    for file in analyse::sounds(root) {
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
    fn issue_folders() {
        assert_eq!(issue_folder("202609", "Septembre 2026"), "2026-09, Septembre 2026");
        assert_eq!(issue_folder("20121115", "15 novembre 2012"), "2012-11-15, 15 novembre 2012");
        assert_eq!(issue_folder("201604", ""), "2016-04");
    }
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
    fn seen() {
        let ids = |x: &[&str]| x.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let (seen, new) = note_new(None, &ids(&["a", "b"]), "2026-12-30");
        assert!(new.is_empty() && seen["a"].is_empty());
        let (seen, new) = note_new(Some(seen), &ids(&["a", "b", "c"]), "2027-01-02");
        assert_eq!((new, seen["c"].as_str()), (ids(&["c"]), "2027-01-02"));
        assert_eq!(month_rank("2027-01-02") - month_rank("202612"), 1);
    }
    #[test]
    #[ignore = "réseau"]
    fn live_news() {
        let dir = std::env::temp_dir().join(format!("jw-news-{}", std::process::id()));
        let today = crate::extras::days_ago(0);
        let cutoff = crate::extras::days_ago(30);
        let show = |l: &[Media]| l.iter().map(|m| (m.released.clone(), m.place.join(", "))).collect::<std::collections::BTreeSet<_>>();
        let (first, count) = news("F", &dir, &cutoff, &today);
        println!("{} {count} {:?}", first.len(), show(&first));
        assert!(count == 0 && !first.is_empty() && first.iter().all(|m| m.published.len() == 10));
        // Un livre absent du registre est annoncé comme nouveau.
        let file = dir.join("livres-connus-F.txt");
        let mut seen = read_seen(&file).unwrap();
        seen.remove("lff").unwrap();
        write_seen(&file, &seen);
        let (second, count) = news("F", &dir, &cutoff, &today);
        assert!(count > 50 && second.len() == first.len() + count);
        std::fs::remove_dir_all(dir).unwrap();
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
    fn links() {
        let track = |json: &str| to_media(serde_json::from_str(json).unwrap(), &[], "");
        let chapter = track(r#"{"file":{"url":"https://x/nwt_19_Ps_F_005.mp3"},"booknum":19,"track":5,"docid":0}"#);
        assert_eq!(chapter.finder().unwrap(), "pub=nwt&bible=19005000");
        assert_eq!(track(r#"{"file":{"url":"https://x/lff_F_01.mp3"},"docid":1102021355}"#).finder().unwrap(), "docid=1102021355");
        // Sans page connue, pas de lien plutôt qu'un lien mort.
        assert_eq!(track(r#"{"file":{"url":"https://x/abc_F.mp3"}}"#).finder(), None);
    }
    #[test]
    #[ignore = "réseau"]
    fn live() {
        let b = subcategories("F", BIBLE).unwrap();
        assert_eq!(b.len(), 66);
        println!("{:?}", b.iter().map(|x| &x.name).collect::<Vec<_>>());
        let genese = media("F", "$bible:1").unwrap();
        assert_eq!(genese.len(), 50);
        println!("{:?}", genese[0].finder());
        let books = subcategories("F", BOOKS).unwrap();
        println!("{} livres : {:?}", books.len(), books.iter().take(4).map(|x| &x.name).collect::<Vec<_>>());
        assert!(books.len() > 20 && !media("F", "$livres:lff").unwrap().is_empty());
        let m = subcategories("F", MAGAZINES).unwrap();
        println!("{:?}", m.iter().map(|x| &x.name).collect::<Vec<_>>());
        let w = subcategories("F", "$revues:w").unwrap();
        assert!(w.len() > 10);
        let issues = subcategories("F", "$revues:w:2025").unwrap();
        let year = media("F", &issues[0].key).unwrap();
        println!("{} {:?} {:?}", year.len(), year[0].place, year[0].title);
        assert!(year.len() > 50);
        // Toutes les publications lues ont une page sur jw.org.
        for x in year.iter().chain(&media("F", "$livres:lff").unwrap()).chain(&media("F", "$bible:19").unwrap()) { assert!(x.finder().is_some(), "{}", x.key); }
        println!("{:?} {:?}", year[0].finder(), media("F", "$livres:lff").unwrap()[0].finder());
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
