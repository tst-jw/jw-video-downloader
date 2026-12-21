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

/// « moov/udta/meta/ilst/©nam/data » (iTunes) ou « moov/udta/©nam » (QuickTime).
fn title_in(moov: &[u8]) -> Option<String> {
    let udta = child(moov, b"udta")?;
    let nam = *b"\xa9nam";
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

/// Titre des propriétés de la vidéo, s'il y en a un.
pub fn title(path: &Path) -> Option<String> {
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
            return title_in(&buf);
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
}
