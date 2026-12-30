//! Le son seul d'une vidéo : MP3 (encodé par LAME, compilé dans le programme) ou M4A
//! (la piste son de la vidéo, recopiée telle quelle). Aucun programme externe.
use crate::{api, m4a};
use mp3lame_encoder::{Bitrate, Builder, FlushNoGap, InterleavedPcm, Mode, MonoPcm, Quality};
use std::{fs::{self, File}, io::{Read, Write}, path::{Path, PathBuf}, sync::atomic::{AtomicBool, Ordering}, time::Duration};

/// Extensions d'un fichier son reconnu à côté d'une vidéo.
pub const EXTENSIONS: [&str; 2] = ["mp3", "m4a"];
/// Inscrit en tête des MP3 faits par l'application : « Généré » plutôt que « Téléchargé ».
const MARK: &str = "JW Video Downloader";
const UA: &str = "JW-Video-Downloader/4.0";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format {
    /// Débit en kbit/s ; 64 : en mono.
    Mp3(u32),
    M4a,
}

impl Format {
    pub fn ext(self) -> &'static str { match self { Format::Mp3(_) => "mp3", Format::M4a => "m4a" } }
}

/// Ce qui est inscrit dans le fichier son.
#[derive(Clone, Default, Debug)]
pub struct Tags {
    pub title: String,
    pub album: String,
    /// Adresse de l'image de la vidéo sur jw.org (vide : aucune).
    pub image: String,
}

/// Les fichiers son à côté d'une vidéo (même nom).
pub fn siblings(video: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    EXTENSIONS.iter().map(move |x| video.with_extension(x)).filter(|p| p.is_file())
}

pub fn is_sound(path: &Path) -> bool {
    path.extension().is_some_and(|x| EXTENSIONS.iter().any(|y| x.eq_ignore_ascii_case(y)))
}

/// Fichier son fait par l'application (et non pris tel quel sur jw.org) : un M4A, ou un MP3 marqué.
pub fn generated(path: &Path) -> bool {
    if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("m4a")) { return true; }
    let mut head = [0u8; 64];
    let Ok(n) = File::open(path).and_then(|mut f| f.read(&mut head)) else { return false };
    head[..n].starts_with(b"ID3") && head[..n].windows(MARK.len()).any(|w| w == MARK.as_bytes())
}

fn temporary(dest: &Path) -> PathBuf {
    let mut s = dest.as_os_str().to_owned();
    // Pas « .part » : ce n'est pas un téléchargement à reprendre.
    s.push(".conversion");
    s.into()
}

/// Fabrique `dest` à partir de la vidéo `source`. Le fichier n'apparaît qu'une fois complet.
pub fn extract(source: &Path, dest: &Path, format: Format, tags: &Tags, cancel: &AtomicBool) -> Result<(), String> {
    let tmp = temporary(dest);
    let image = picture(&tags.image);
    let result = match format {
        Format::Mp3(kbps) => mp3(source, &tmp, kbps, tags, image.as_deref(), cancel),
        Format::M4a => m4a::copy_audio(source, &tmp, &tags.title, &tags.album, image.as_deref(), cancel),
    };
    match result {
        Ok(()) => fs::rename(&tmp, dest).map_err(|e| e.to_string()),
        Err(e) => { let _ = fs::remove_file(&tmp); Err(e) }
    }
}

/// L'image de la vidéo (JPEG) ; sans elle, le son est quand même fait.
fn picture(url: &str) -> Option<Vec<u8>> {
    if url.is_empty() { return None; }
    let resp = ureq::get(url).set("User-Agent", UA).timeout(Duration::from_secs(30)).call().ok()?;
    let mut data = Vec::new();
    resp.into_reader().take(2 << 20).read_to_end(&mut data).ok()?;
    data.starts_with(&[0xFF, 0xD8]).then_some(data)
}

/// Étiquettes ID3v2.3 : logiciel (la marque), titre, album (la catégorie), image de pochette.
fn id3(tags: &Tags, image: Option<&[u8]>) -> Vec<u8> {
    let mut frames = Vec::new();
    let mut frame = |id: &[u8; 4], body: Vec<u8>| {
        frames.extend_from_slice(id);
        frames.extend_from_slice(&(body.len() as u32).to_be_bytes());
        frames.extend_from_slice(&[0, 0]);
        frames.extend(body);
    };
    // Texte en UTF-16 avec sa marque d'ordre des octets : lu par tous les lecteurs.
    let text = |t: &str| {
        let mut body = vec![1, 0xFF, 0xFE];
        body.extend(t.encode_utf16().flat_map(u16::to_le_bytes));
        body
    };
    let mut software = vec![0];
    software.extend_from_slice(MARK.as_bytes());
    frame(b"TSSE", software);
    if !tags.title.is_empty() { frame(b"TIT2", text(&tags.title)); }
    if !tags.album.is_empty() { frame(b"TALB", text(&tags.album)); }
    if let Some(data) = image {
        // Codage, type MIME, « pochette avant », description vide.
        let mut body = b"\0image/jpeg\0\x03\0".to_vec();
        body.extend_from_slice(data);
        frame(b"APIC", body);
    }
    let n = frames.len() as u32;
    let mut out = vec![b'I', b'D', b'3', 3, 0, 0];
    out.extend([(n >> 21) as u8 & 127, (n >> 14) as u8 & 127, (n >> 7) as u8 & 127, n as u8 & 127]);
    out.extend(frames);
    out
}

/// Décode la piste son et l'encode au fil de la lecture.
fn mp3(source: &Path, dest: &Path, kbps: u32, tags: &Tags, image: Option<&[u8]>, cancel: &AtomicBool) -> Result<(), String> {
    use symphonia::core::{audio::SampleBuffer, codecs::{DecoderOptions, CODEC_TYPE_NULL}, errors::Error, formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, probe::Hint};
    let file = File::open(source).map_err(|e| e.to_string())?;
    let mut hint = Hint::new();
    if let Some(x) = source.extension().and_then(|x| x.to_str()) { hint.with_extension(x); }
    let mut format = symphonia::default::get_probe()
        .format(&hint, MediaSourceStream::new(Box::new(file), Default::default()), &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| format!("Vidéo illisible : {e}"))?.format;
    let (id, mut decoder) = format.tracks().iter().filter(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .find_map(|t| symphonia::default::get_codecs().make(&t.codec_params, &DecoderOptions::default()).ok().map(|d| (t.id, d)))
        .ok_or("Pas de piste son lisible dans ce fichier")?;
    let mut out = File::create(dest).map_err(|e| e.to_string())?;
    out.write_all(&id3(tags, image)).map_err(|e| e.to_string())?;
    let mono = kbps <= 64;
    let mut encoder = None;
    let mut buffer: Option<SampleBuffer<i16>> = None;
    let (mut frames, mut channels) = (Vec::<i16>::new(), 0usize);
    let mut mp3 = Vec::new();
    loop {
        if cancel.load(Ordering::Relaxed) { return Err("Arrêté".into()); }
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(format!("Lecture du son : {e}")),
        };
        if packet.track_id() != id { continue; }
        let data = match decoder.decode(&packet) {
            Ok(d) => d,
            // Un paquet abîmé : le suivant est lu.
            Err(Error::DecodeError(_)) => continue,
            Err(e) => return Err(format!("Son impossible à décoder : {e}")),
        };
        let spec = *data.spec();
        if encoder.is_none() {
            channels = spec.channels.count().max(1);
            let out_channels = if mono || channels == 1 { 1 } else { 2 };
            let mut b = Builder::new().ok_or("Encodeur MP3 indisponible")?;
            let err = |e: mp3lame_encoder::BuildError| format!("Encodeur MP3 : {e}");
            b.set_sample_rate(spec.rate).map_err(err)?;
            b.set_num_channels(out_channels).map_err(err)?;
            b.set_mode(if out_channels == 1 { Mode::Mono } else { Mode::JointStereo }).map_err(err)?;
            b.set_brate(match kbps { 0..=64 => Bitrate::Kbps64, 65..=128 => Bitrate::Kbps128, _ => Bitrate::Kbps192 }).map_err(err)?;
            b.set_quality(Quality::Good).map_err(err)?;
            encoder = Some((b.build().map_err(err)?, out_channels));
        }
        if buffer.as_ref().map_or(true, |b| b.capacity() < data.frames() * spec.channels.count()) { buffer = Some(SampleBuffer::new(data.capacity() as u64, spec)); }
        let Some(b) = buffer.as_mut() else { continue };
        b.copy_interleaved_ref(data);
        let Some((encoder, out_channels)) = encoder.as_mut() else { continue };
        // Mono : moyenne des voies ; stéréo : les deux premières.
        frames.clear();
        for f in b.samples().chunks_exact(channels) {
            if *out_channels == 1 { frames.push((f.iter().map(|&x| x as i32).sum::<i32>() / channels as i32) as i16); }
            else { frames.extend_from_slice(&f[..2]); }
        }
        mp3.clear();
        mp3.reserve(mp3lame_encoder::max_required_buffer_size(frames.len()));
        let done = if *out_channels == 1 { encoder.encode_to_vec(MonoPcm(&frames), &mut mp3) } else { encoder.encode_to_vec(InterleavedPcm(&frames), &mut mp3) };
        done.map_err(|e| format!("Encodage MP3 : {e}"))?;
        out.write_all(&mp3).map_err(|e| e.to_string())?;
    }
    let Some((mut encoder, _)) = encoder else { return Err("Pas de son dans ce fichier".into()) };
    mp3.clear();
    mp3.reserve(mp3lame_encoder::max_required_buffer_size(1152));
    encoder.flush_to_vec::<FlushNoGap>(&mut mp3).map_err(|e| format!("Encodage MP3 : {e}"))?;
    out.write_all(&mp3).map_err(|e| e.to_string())
}

/// Le MP3 que jw.org publie lui-même pour cette vidéo : (adresse, taille).
/// Constaté pour les cantiques et les émissions mensuelles seulement ; la durée doit être la même.
pub fn official(lang: &str, video_url: &str, duration: f64) -> Option<(String, u64)> {
    let code = video_url.rsplit('/').next()?.rsplit_once('.')?.0;
    let key = crate::analyse::key_from_code(code)?.1;
    let (publication, track) = key.strip_prefix("pub-")?.strip_suffix("_VIDEO")?.rsplit_once('_')?;
    if publication != "osg" && !publication.starts_with("jwb-") { return None; }
    let url = format!("{}?output=json&pub={publication}&track={track}&fileformat=MP3&langwritten={lang}", api::PUB_MEDIA);
    let text = ureq::get(&url).set("User-Agent", UA).timeout(Duration::from_secs(30)).call().ok()?.into_string().ok()?;
    official_in(&text, lang, duration)
}

fn official_in(json: &str, lang: &str, duration: f64) -> Option<(String, u64)> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let f = v["files"][lang]["MP3"].as_array()?.first()?;
    if duration > 0.0 && (f["duration"].as_f64()? - duration).abs() > 3.0 { return None; }
    Some((f["file"]["url"].as_str()?.to_string(), f["filesize"].as_u64()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_json() {
        let j = r#"{"files":{"F":{"MP3":[{"duration":264.3,"filesize":10,"file":{"url":"https://x/osg_F_119.mp3"}}]}}}"#;
        assert_eq!(official_in(j, "F", 264.0), Some(("https://x/osg_F_119.mp3".into(), 10)));
        assert_eq!(official_in(j, "F", 200.0), None);
        assert_eq!(official_in(j, "E", 264.0), None);
    }

    #[test]
    fn mark() {
        let dir = std::env::temp_dir().join(format!("jw-son-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.mp3");
        fs::write(&p, id3(&Tags { title: "Été".into(), album: "Chants".into(), image: String::new() }, Some(&[0xFF, 0xD8, 1]))).unwrap();
        assert!(generated(&p));
        fs::write(&p, b"ID3\x03\0\0\0\0\0\0officiel").unwrap();
        assert!(!generated(&p));
        fs::remove_dir_all(dir).unwrap();
    }

    /// Essai sur une vraie vidéo : `JW_VIDEO=/chemin.mp4 cargo test real -- --ignored`.
    #[test]
    #[ignore = "vidéo à fournir"]
    fn real() {
        let video = PathBuf::from(std::env::var("JW_VIDEO").unwrap());
        let tags = Tags { title: "Essai « été »".into(), album: "Catégorie".into(), image: std::env::var("JW_IMAGE").unwrap_or_default() };
        let out = std::env::temp_dir().join("jw-essai-son");
        fs::create_dir_all(&out).unwrap();
        for format in [Format::Mp3(64), Format::Mp3(128), Format::Mp3(192), Format::M4a] {
            let name = match format { Format::Mp3(k) => format!("son{k}.mp3"), Format::M4a => "son.m4a".into() };
            let start = std::time::Instant::now();
            extract(&video, &out.join(&name), format, &tags, &AtomicBool::new(false)).unwrap();
            println!("{name} : {:?}, {} octets", start.elapsed(), fs::metadata(out.join(&name)).unwrap().len());
        }
    }
}
