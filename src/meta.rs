//! Titre inscrit dans les propriétés d'une vidéo MP4 (celui que Windows affiche dans « Détails »).
use std::{fs::File, io::{Read, Seek, SeekFrom}, path::Path};

/// Les boîtes d'un bloc MP4 : (nom, contenu).
fn boxes(buf: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let (mut out, mut i) = (Vec::new(), 0usize);
    while i + 8 <= buf.len() {
        let size = u32::from_be_bytes([buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]) as usize;
        let name = [buf[i + 4], buf[i + 5], buf[i + 6], buf[i + 7]];
        let (head, size) = match size {
            0 => (8, buf.len() - i),
            1 if i + 16 <= buf.len() => (16, u64::from_be_bytes(buf[i + 8..i + 16].try_into().unwrap_or([0; 8])) as usize),
            n => (8, n),
        };
        if size < head || i + size > buf.len() { break; }
        out.push((name, &buf[i + head..i + size]));
        i += size;
    }
    out
}

fn child<'a>(buf: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> { boxes(buf).into_iter().find(|b| &b.0 == name).map(|b| b.1) }

/// Texte d'une propriété : « moov/udta/meta/ilst/<tag>/data » (iTunes) ou « moov/udta/<tag> » (QuickTime).
fn text_in(moov: &[u8], nam: [u8; 4]) -> Option<String> {
    let udta = child(moov, b"udta")?;
    let text = if let Some(meta) = child(udta, b"meta") {
        // « meta » commence par 4 octets de version et d'options.
        let data = child(child(child(meta.get(4..)?, b"ilst")?, &nam)?, b"data")?;
        data.get(8..)?.to_vec()
    } else {
        // 2 octets de longueur, 2 de langue, puis le texte.
        child(udta, &nam)?.get(4..)?.to_vec()
    };
    let title = String::from_utf8_lossy(&text).trim().to_string();
    (!title.is_empty()).then_some(title)
}

fn title_in(moov: &[u8]) -> Option<String> { text_in(moov, *b"\xa9nam") }

/// Ce que Windows affiche dans « Détails » d'une vidéo MP4.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Props {
    /// Durée en secondes (0 : inconnue).
    pub duration: f64,
    /// Hauteur de l'image : 720, 480… (0 : inconnue).
    pub height: u32,
    pub album: String,
}

fn be32(b: &[u8], at: usize) -> Option<u32> { b.get(at..at + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]])) }
fn be64(b: &[u8], at: usize) -> Option<u64> { b.get(at..at + 8).map(|x| u64::from_be_bytes(x.try_into().unwrap_or([0; 8]))) }

/// Durée en secondes : boîte « mvhd ».
fn duration_in(moov: &[u8]) -> Option<f64> {
    let mvhd = child(moov, b"mvhd")?;
    let (scale, units) = if *mvhd.first()? == 1 { (be32(mvhd, 20)? as f64, be64(mvhd, 24)? as f64) } else { (be32(mvhd, 12)? as f64, be32(mvhd, 16)? as f64) };
    (scale > 0.0).then_some(units / scale)
}

/// Hauteur de l'image : la plus grande de toutes les pistes (« tkhd », entier à virgule 16.16).
/// Dans « tkhd », la largeur précède la hauteur : version 0 → largeur à 76, hauteur à 80 ; version 1 → 88 et 92.
fn height_in(moov: &[u8]) -> u32 {
    boxes(moov).into_iter().filter(|b| &b.0 == b"trak").filter_map(|(_, trak)| {
        let tkhd = child(trak, b"tkhd")?;
        let at = if *tkhd.first()? == 1 { 92 } else { 80 };
        be32(tkhd, at).map(|h| h >> 16)
    }).max().unwrap_or(0)
}

fn props_in(moov: &[u8]) -> Props {
    Props { duration: duration_in(moov).unwrap_or(0.0), height: height_in(moov), album: text_in(moov, *b"\xa9alb").unwrap_or_default() }
}

/// Durée, hauteur et album de la vidéo ; vides si le fichier n'est pas un MP4 lisible.
pub fn props(path: &Path) -> Props { moov(path).map_or_else(Props::default, |m| props_in(&m)) }

/// Titre des propriétés de la vidéo, s'il y en a un.
pub fn title(path: &Path) -> Option<String> { title_in(&moov(path)?) }

/// Le contenu de la boîte « moov » (les propriétés), sans lire les données vidéo.
fn moov(path: &Path) -> Option<Vec<u8>> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let (mut at, mut head) = (0u64, [0u8; 16]);
    // Les boîtes du niveau supérieur se parcourent sans lire les données vidéo.
    while at + 8 <= len {
        f.seek(SeekFrom::Start(at)).ok()?;
        f.read_exact(&mut head[..8]).ok()?;
        let mut size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as u64;
        let mut header = 8;
        if size == 1 { f.read_exact(&mut head[8..16]).ok()?; size = u64::from_be_bytes(head[8..16].try_into().ok()?); header = 16; }
        if size == 0 { size = len - at; }
        if size < header { return None; }
        if &head[4..8] == b"moov" {
            if size > 64 << 20 { return None; }
            let mut buf = vec![0u8; (size - header) as usize];
            f.seek(SeekFrom::Start(at + header)).ok()?;
            f.read_exact(&mut buf).ok()?;
            return Some(buf);
        }
        at += size;
    }
    None
}

#[cfg(test)]
mod tests {
    fn atom(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend(name);
        v.extend(body);
        v
    }
    /// « tkhd » version 0 : largeur à 76, hauteur à 80 (entiers 16.16).
    fn tkhd_v0(w: u32, h: u32) -> Vec<u8> {
        let mut t = vec![0u8; 84];
        t[76..80].copy_from_slice(&(w << 16).to_be_bytes());
        t[80..84].copy_from_slice(&(h << 16).to_be_bytes());
        t
    }
    /// « tkhd » version 1 : largeur à 88, hauteur à 92.
    fn tkhd_v1(w: u32, h: u32) -> Vec<u8> {
        let mut t = vec![0u8; 96];
        t[0] = 1;
        t[88..92].copy_from_slice(&(w << 16).to_be_bytes());
        t[92..96].copy_from_slice(&(h << 16).to_be_bytes());
        t
    }
    #[test]
    fn height_is_not_width() {
        // 16:9 usuels et formats qui ne sont pas 16:9 : la qualité est la hauteur, jamais la largeur.
        for (w, h) in [(426, 240), (640, 360), (854, 480), (1280, 720), (960, 720), (720, 720)] {
            for tkhd in [tkhd_v0(w, h), tkhd_v1(w, h)] {
                let moov = atom(b"trak", &atom(b"tkhd", &tkhd));
                assert_eq!(super::height_in(&moov), h, "{w}x{h}");
            }
        }
    }
    #[test]
    fn reads_title() {
        let mut data = vec![0, 0, 0, 1, 0, 0, 0, 0];
        data.extend("Jésus : sa vie".as_bytes());
        let nam = atom(b"\xa9nam", &atom(b"data", &data));
        let mut meta = vec![0, 0, 0, 0];
        meta.extend(atom(b"ilst", &nam));
        let moov = atom(b"udta", &atom(b"meta", &meta));
        assert_eq!(super::title_in(&moov).as_deref(), Some("Jésus : sa vie"));
    }
    #[test]
    fn reads_props() {
        // mvhd v0 : échelle 1000, durée 90 500 -> 90,5 s.
        let mut mvhd = vec![0u8; 20];
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mvhd[16..20].copy_from_slice(&90_500u32.to_be_bytes());
        let mut moov = atom(b"mvhd", &mvhd);
        moov.extend(atom(b"trak", &atom(b"tkhd", &tkhd_v0(1280, 720))));
        let mut data = vec![0, 0, 0, 1, 0, 0, 0, 0];
        data.extend("Les chants".as_bytes());
        let mut meta = vec![0, 0, 0, 0];
        meta.extend(atom(b"ilst", &atom(b"\xa9alb", &atom(b"data", &data))));
        moov.extend(atom(b"udta", &atom(b"meta", &meta)));
        let p = super::props_in(&moov);
        assert_eq!((p.duration, p.height, p.album.as_str()), (90.5, 720, "Les chants"));
    }
}
