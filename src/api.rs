//! API mediator de jw.org + cache disque de 24 h (%APPDATA%\JW-Video-Downloader\cache).
use crate::publications;
use serde::Deserialize;
use std::{fs, path::PathBuf, time::{Duration, SystemTime}};

const API: &str = "https://b.jw-cdn.org/apis/mediator/v1";
pub const PUB_MEDIA: &str = "https://b.jw-cdn.org/apis/pub-media/GETPUBMEDIALINKS";
const TTL: u64 = 24 * 3600;

#[derive(Deserialize, Clone, Debug)]
pub struct Language { pub code: String, pub name: String, #[serde(default)] pub vernacular: String }
impl Language {
    pub fn label(&self) -> String {
        if !self.vernacular.is_empty() && self.vernacular != self.name {
            format!("{} - {} [{}]", self.name, self.vernacular, self.code)
        } else { format!("{} [{}]", self.name, self.code) }
    }
}

#[derive(Deserialize, Clone, Debug)]
pub struct SubCat {
    pub key: String,
    #[serde(default, rename = "type")] pub kind: String,
    #[serde(default)] pub name: String,
    #[serde(default)] pub tags: Vec<String>,
}

fn or_empty<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_default())
}

#[derive(Deserialize, Clone, Debug)]
pub struct VFile {
    #[serde(default, rename = "progressiveDownloadURL")] pub url: String,
    #[serde(default)] pub filesize: u64,
    /// Date de la dernière mise à jour du fichier sur jw.org.
    #[serde(default, rename = "modifiedDatetime")] pub modified: String,
    /// Nul pour les audios.
    #[serde(default, deserialize_with = "or_empty")] pub label: String,
    #[serde(default)] pub mimetype: String,
    #[serde(default)] pub checksum: String,
    #[serde(default)] pub subtitled: bool,
    #[serde(default)] pub subtitles: Option<Subtitles>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Subtitles { #[serde(default)] pub url: String }

#[derive(Deserialize, Clone, Debug)]
pub struct Media {
    #[serde(default)] pub guid: String,
    #[serde(default, rename = "primaryCategory")] pub primary: String,
    #[serde(default, rename = "languageAgnosticNaturalKey")] pub key: String,
    #[serde(default)] pub title: String,
    #[serde(default)] pub duration: f64,
    #[serde(default, rename = "firstPublished")] pub published: String,
    #[serde(default)] pub files: Vec<VFile>,
    /// Images de la vidéo, par forme puis par taille.
    #[serde(default)] pub images: serde_json::Value,
    /// Publication lue : [dossier, sous-dossier] où la ranger. Vide pour tout le reste.
    #[serde(skip)] pub place: Vec<String>,
    /// Publication lue annoncée par « Nouveautés » : jour de sa mise en ligne (ou de sa découverte).
    #[serde(skip)] pub released: String,
    /// Publication lue : ce qui désigne sa page dans un lien « finder » (`docid=…` ou verset).
    #[serde(skip)] pub page: String,
}

impl Media {
    /// Un audio de jw.org (partie « Audio » de l'arbre), et non une vidéo.
    pub fn is_audio(&self) -> bool {
        self.files.iter().any(|f| f.mimetype.starts_with("audio/")) && !self.files.iter().any(|f| f.mimetype.starts_with("video/"))
    }
    /// La partie d'un lien « finder » qui désigne cette page sur jw.org, s'il y en a une.
    pub fn finder(&self) -> Option<String> {
        if !self.page.is_empty() { Some(self.page.clone()) }
        // La clé d'une publication lue (« $… ») n'existe pas sur jw.org.
        else if self.key.is_empty() || self.key.starts_with('$') { None }
        else { Some(format!("lank={}", self.key)) }
    }
    /// La date montrée par « Nouveautés ».
    pub fn news_date(&self) -> &str { if self.released.is_empty() { &self.published } else { &self.released } }
    /// Adresse d'une image, carrée de préférence (pochette des MP3).
    pub fn image(&self) -> String {
        ["sqr", "lsr", "lss", "wss"].iter().flat_map(|shape| ["lg", "xl", "md"].iter().map(move |size| (shape, size)))
            .find_map(|(shape, size)| self.images[*shape][*size].as_str()).unwrap_or_default().to_string()
    }
    /// Fichier mp4 le plus proche de la qualité demandée (la plus haute ≤ demandée, sinon la plus basse).
    /// `subtitled` : préférer la version avec sous-titres incrustés.
    /// Date (AAAA-MM-JJ) du fichier le plus récemment mis à jour sur jw.org, si c'est après la publication.
    pub fn updated(&self) -> Option<String> {
        let day = |s: &str| s.get(..10).map(String::from);
        let last = self.files.iter().filter_map(|f| day(&f.modified)).max()?;
        (last.as_str() > day(&self.published)?.as_str()).then_some(last)
    }
    pub fn pick(&self, quality: &str, subtitled: bool) -> Option<&VFile> {
        // Un audio n'a qu'un fichier : ni qualité, ni sous-titres incrustés.
        if self.is_audio() { return self.files.iter().find(|f| !f.url.is_empty()); }
        let want = if quality.starts_with("Meilleure") { u32::MAX } else { height(quality) };
        let mut v: Vec<(u32, &VFile)> = self.files.iter()
            .filter(|f| f.mimetype == "video/mp4" && !f.url.is_empty()).map(|f| (height(&f.label), f)).collect();
        if v.iter().any(|x| x.1.subtitled == subtitled) { v.retain(|x| x.1.subtitled == subtitled); }
        v.sort_by_key(|x| x.0);
        v.iter().rev().find(|x| x.0 <= want).or(v.first()).map(|x| x.1)
    }
}

/// « 2026-12-18T15:36:02Z » -> « 18/12/2026 ».
pub fn fr_date(iso: &str) -> String {
    match (iso.get(0..4), iso.get(5..7), iso.get(8..10)) { (Some(y), Some(m), Some(d)) => format!("{d}/{m}/{y}"), _ => String::new() }
}

pub fn height(label: &str) -> u32 {
    label.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0)
}

/// Tri naturel : « Leçon 2 » avant « Leçon 10 ».
pub fn natural_key(t: &str) -> String {
    let mut out = String::new();
    let mut num = String::new();
    for c in t.to_lowercase().chars().chain(std::iter::once('\0')) {
        if c.is_ascii_digit() { num.push(c); continue; }
        if !num.is_empty() {
            let n = num.trim_start_matches('0');
            out.push_str(&format!("{:0>12}", n));
            num.clear();
        }
        if c != '\0' { out.push(c); }
    }
    out
}

fn cache_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("JW-Video-Downloader").join("cache")
}

pub fn fetch(url: &str) -> Result<String, String> {
    let name: String = url.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let path = cache_dir().join(format!("{}.json", &name[name.len().saturating_sub(150)..]));
    if let Ok(md) = fs::metadata(&path) {
        let fresh = md.modified().ok().and_then(|m| SystemTime::now().duration_since(m).ok())
            .map_or(false, |d| d < Duration::from_secs(TTL));
        if fresh { if let Ok(t) = fs::read_to_string(&path) { return Ok(t); } }
    }
    let text = ureq::get(url).set("User-Agent", "JW-Video-Downloader/4.0")
        .call().map_err(|e| e.to_string())?.into_string().map_err(|e| e.to_string())?;
    let _ = fs::create_dir_all(cache_dir());
    let _ = fs::write(&path, &text);
    Ok(text)
}

fn parse<T: for<'a> Deserialize<'a>>(t: &str) -> Result<T, String> {
    serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())
}

pub fn languages() -> Result<Vec<Language>, String> {
    #[derive(Deserialize)] struct R { languages: Vec<Language> }
    let r: R = parse(&fetch(&format!("{API}/languages/F/web?clientType=www"))?)?;
    let mut l = r.languages;
    l.sort_by_key(|x| natural_key(&x.name));
    Ok(l)
}

/// Les deux branches de l'arbre : clés de l'API.
pub const VIDEO_ROOT: &str = "VideoOnDemand";
pub const AUDIO_ROOT: &str = "Audio";
/// Les deux groupes d'audios, propres à l'application (l'API ne les a pas) : leurs clés commencent par « @ ».
const MUSIC: &str = "@Musique";
const OTHER_AUDIO: &str = "@Autres";
/// Les sous-catégories de l'API qui sont de la musique ; les autres, même nouvelles, vont dans « Autres audios ».
const MUSIC_KEYS: [&str; 12] = ["AudioInternationalMusic", "AudioOriginalSongs", "SJJMeetings", "SJJChorus", "SJJInstrumental", "Vocal",
    "AudioChildrenSongs", "KingdomMelodies", "GNJST1Soundtrack", "GNJST2Soundtrack", "GNJST3Soundtrack", "AudioCYWSoundtrack"];

/// Une clé qui n'est qu'un niveau de l'arbre : elle ne compte pas dans les dossiers.
pub fn is_level(key: &str) -> bool { key == VIDEO_ROOT || key == AUDIO_ROOT || key.starts_with('@') }

/// Sous-catégories (mediaLimit=0 : sinon l'API en cache certaines).
pub fn subcategories(lang: &str, key: &str, audiodescription: bool) -> Result<Vec<SubCat>, String> {
    if key == AUDIO_ROOT {
        let group = |key: &str, name: &'static str| SubCat { key: key.into(), kind: "container".into(), name: crate::i18n::t(name).into(), tags: Vec::new() };
        let mut out = vec![group(MUSIC, "Musique"), group(OTHER_AUDIO, "Autres audios (émissions, assemblées, drames)")];
        out.extend(publications::roots());
        return Ok(out);
    }
    if publications::is_publication(key) { return publications::subcategories(lang, key); }
    if key == MUSIC || key == OTHER_AUDIO {
        let mut all = fetch_subcategories(lang, AUDIO_ROOT, audiodescription)?;
        all.retain(|s| MUSIC_KEYS.contains(&s.key.as_str()) == (key == MUSIC));
        return Ok(all);
    }
    fetch_subcategories(lang, key, audiodescription)
}

fn fetch_subcategories(lang: &str, key: &str, audiodescription: bool) -> Result<Vec<SubCat>, String> {
    #[derive(Deserialize)] struct C { #[serde(default)] subcategories: Vec<SubCat> }
    #[derive(Deserialize)] struct R { category: C }
    let r: R = parse(&fetch(&format!("{API}/categories/{lang}/{key}?detailed=0&clientType=www&mediaLimit=0"))?)?;
    Ok(r.category.subcategories.into_iter()
        .filter(|s| !s.tags.iter().any(|t| t == "WebFeatured"))
        .filter(|s| audiodescription || s.key != "VODAudioDescriptions")
        .collect())
}

/// Toutes les vidéos d'une sous-catégorie (pages de 100), dans l'ordre de jw.org.
pub fn category_media(lang: &str, key: &str) -> Result<Vec<Media>, String> {
    if publications::is_publication(key) { return publications::media(lang, key); }
    #[derive(Deserialize)] struct C { #[serde(default)] media: Vec<Media> }
    #[derive(Deserialize)] struct P { #[serde(default, rename = "totalCount")] total: usize }
    #[derive(Deserialize)] struct R { category: C, pagination: Option<P> }
    let (mut all, mut offset) = (Vec::new(), 0usize);
    loop {
        let r: R = parse(&fetch(&format!("{API}/categories/{lang}/{key}?detailed=1&clientType=www&limit=100&offset={offset}"))?)?;
        all.extend(r.category.media);
        offset += 100;
        if offset >= r.pagination.map_or(0, |p| p.total) { break; }
    }
    Ok(all)
}

/// Une vidéo par sa clé ; Ok(None) si jw.org ne la connaît plus.
pub fn media_item(lang: &str, key: &str) -> Result<Option<Media>, String> {
    #[derive(Deserialize)] struct R { #[serde(default)] media: Vec<Media> }
    match fetch(&format!("{API}/media-items/{lang}/{key}?clientType=www")) {
        Ok(t) => Ok(parse::<R>(&t)?.media.into_iter().next()),
        Err(e) if e.contains("status code 404") => Ok(None),
        Err(e) => Err(e),
    }
}

/// [Catégorie mère, Catégorie] d'une clé.
pub fn category_path(lang: &str, key: &str) -> Option<Vec<String>> {
    #[derive(Deserialize)] struct P { #[serde(default)] key: String, #[serde(default)] name: String }
    #[derive(Deserialize)] struct C { #[serde(default)] name: String, #[serde(rename = "parentCategory")] parent: Option<P> }
    #[derive(Deserialize)] struct R { category: C }
    if key.is_empty() { return None; }
    let r: R = parse(&fetch(&format!("{API}/categories/{lang}/{key}?detailed=0&clientType=www&mediaLimit=0")).ok()?).ok()?;
    Some(r.category.parent.filter(|p| !is_level(&p.key)).map(|p| p.name).into_iter().chain([r.category.name]).filter(|n| !n.is_empty()).collect())
}

/// (catégorie mère, catégorie) d'une clé, pour les codes d'un modèle de transcription.
pub fn category_names(lang: &str, key: &str) -> Option<(String, String)> {
    #[derive(Deserialize)] struct P { #[serde(default)] name: String }
    #[derive(Deserialize)] struct C { #[serde(default)] name: String, #[serde(rename = "parentCategory")] parent: Option<P> }
    #[derive(Deserialize)] struct R { category: C }
    if key.is_empty() { return None; }
    let r: R = parse(&fetch(&format!("{API}/categories/{lang}/{key}?detailed=0&clientType=www&mediaLimit=0")).ok()?).ok()?;
    Some(match r.category.parent { Some(p) => (p.name, r.category.name), None => (r.category.name, String::new()) })
}

/// Vide le cache de 24 h (pour voir les nouveautés).
pub fn clear_cache() { let _ = fs::remove_dir_all(cache_dir()); }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn natural() { assert!(natural_key("Leçon 2") < natural_key("Leçon 10")); }
    #[test]
    #[ignore = "réseau"]
    fn live() {
        assert!(languages().unwrap().len() > 100);
        let c = subcategories("F", "VideoOnDemand", true).unwrap();
        assert!(c.iter().any(|s| s.key == "VODAudioDescriptions"));
        assert!(!subcategories("F", "VideoOnDemand", false).unwrap().iter().any(|s| s.key == "VODAudioDescriptions"));
        let m = category_media("F", "ChildrenSongs").unwrap();
        assert!(m.len() > 80 && m[0].pick("720p", false).is_some());
    }
}

#[cfg(test)]
mod audio_tests {
    #[test]
    fn audio_without_label() {
        let m: super::Media = serde_json::from_str(r#"{"files":[{"label":null,"mimetype":"audio/mpeg","progressiveDownloadURL":"https://x/a.mp3"}]}"#).unwrap();
        assert!(m.is_audio() && m.pick("720p", false).unwrap().label.is_empty());
    }
}
