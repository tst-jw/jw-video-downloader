//! La piste son d'une vidéo MP4, recopiée dans un fichier M4A sans conversion :
//! mêmes échantillons, seules les positions des blocs sont récrites.
use std::{fs::File, io::{Read, Seek, SeekFrom, Write}, path::Path, sync::atomic::{AtomicBool, Ordering}};

type Name = [u8; 4];

/// Les boîtes d'un bloc MP4 : (nom, contenu).
fn boxes(buf: &[u8]) -> Vec<(Name, &[u8])> {
    let (mut out, mut i) = (Vec::new(), 0usize);
    while i + 8 <= buf.len() {
        let size = u32::from_be_bytes([buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]) as usize;
        let name = [buf[i + 4], buf[i + 5], buf[i + 6], buf[i + 7]];
        let (head, size) = match size {
            0 => (8, buf.len() - i),
            1 if i + 16 <= buf.len() => (16, u64::from_be_bytes(buf[i + 8..i + 16].try_into().unwrap_or([0; 8])) as usize),
            n => (8, n),
        };
        if size < head || size > buf.len() - i { break; }
        out.push((name, &buf[i + head..i + size]));
        i += size;
    }
    out
}

fn child<'a>(buf: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> { boxes(buf).into_iter().find(|b| &b.0 == name).map(|b| b.1) }

fn boxed(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    v.extend_from_slice(name);
    v.extend_from_slice(body);
    v
}

fn be32(b: &[u8], at: usize) -> Option<u32> { b.get(at..at + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]])) }

/// Positions (dans le fichier) et tailles des blocs d'une piste, d'après « stco », « stsc » et « stsz ».
fn chunks(stbl: &[u8]) -> Option<Vec<(u64, u64)>> {
    let offsets: Vec<u64> = if let Some(b) = child(stbl, b"stco") {
        (0..be32(b, 4)? as usize).map(|i| be32(b, 8 + 4 * i).map(u64::from)).collect::<Option<_>>()?
    } else {
        let b = child(stbl, b"co64")?;
        (0..be32(b, 4)? as usize).map(|i| b.get(8 + 8 * i..16 + 8 * i).map(|x| u64::from_be_bytes(x.try_into().unwrap_or([0; 8])))).collect::<Option<_>>()?
    };
    let stsz = child(stbl, b"stsz")?;
    let (fixed, count) = (be32(stsz, 4)?, be32(stsz, 8)? as usize);
    let size = |i: usize| if fixed > 0 { Some(u64::from(fixed)) } else { be32(stsz, 12 + 4 * i).map(u64::from) };
    let stsc = child(stbl, b"stsc")?;
    let runs: Vec<(u32, u32)> = (0..be32(stsc, 4)? as usize).map(|i| Some((be32(stsc, 8 + 12 * i)?, be32(stsc, 12 + 12 * i)?))).collect::<Option<_>>()?;
    let (mut out, mut sample) = (Vec::with_capacity(offsets.len()), 0usize);
    for (i, &offset) in offsets.iter().enumerate() {
        let per = runs.iter().take_while(|r| r.0 as usize <= i + 1).last()?.1 as usize;
        let mut len = 0;
        for _ in 0..per {
            if sample >= count { break; }
            len += size(sample)?;
            sample += 1;
        }
        out.push((offset, len));
    }
    Some(out)
}

/// La piste son : la boîte « trak » dont le « hdlr » dit « soun ».
fn sound_track(moov: &[u8]) -> Option<&[u8]> {
    boxes(moov).into_iter().filter(|b| &b.0 == b"trak").map(|b| b.1)
        .find(|trak| child(trak, b"mdia").and_then(|m| child(m, b"hdlr")).and_then(|h| h.get(8..12)) == Some(b"soun"))
}

/// Recopie la piste en remplaçant la table des positions par `stco`.
fn rebuild(buf: &[u8], stco: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, body) in boxes(buf) {
        match &name {
            b"mdia" | b"minf" | b"stbl" => out.extend(boxed(&name, &rebuild(body, stco))),
            b"stco" | b"co64" => out.extend(boxed(b"stco", stco)),
            // Références vers d'autres pistes, absentes du M4A.
            b"tref" => {}
            _ => out.extend(boxed(&name, body)),
        }
    }
    out
}

/// Titre, album et image, comme iTunes les inscrit (« udta/meta/ilst »).
fn properties(title: &str, album: &str, image: Option<&[u8]>) -> Vec<u8> {
    let item = |name: &[u8; 4], kind: u32, value: &[u8]| {
        let mut data = kind.to_be_bytes().to_vec();
        data.extend([0; 4]);
        data.extend_from_slice(value);
        boxed(name, &boxed(b"data", &data))
    };
    let mut ilst = Vec::new();
    if !title.is_empty() { ilst.extend(item(b"\xa9nam", 1, title.as_bytes())); }
    if !album.is_empty() { ilst.extend(item(b"\xa9alb", 1, album.as_bytes())); }
    if let Some(data) = image { ilst.extend(item(b"covr", 13, data)); }
    let mut hdlr = vec![0; 8];
    hdlr.extend_from_slice(b"mdirappl");
    hdlr.extend([0; 9]);
    let mut meta = vec![0; 4];
    meta.extend(boxed(b"hdlr", &hdlr));
    meta.extend(boxed(b"ilst", &ilst));
    boxed(b"udta", &boxed(b"meta", &meta))
}

/// Le contenu de « moov », sans lire les données vidéo.
fn read_moov(f: &mut File) -> Option<Vec<u8>> {
    let len = f.metadata().ok()?.len();
    let (mut at, mut head) = (0u64, [0u8; 16]);
    while at + 8 <= len {
        f.seek(SeekFrom::Start(at)).ok()?;
        f.read_exact(&mut head[..8]).ok()?;
        let mut size = u64::from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]));
        let mut header = 8;
        if size == 1 { f.read_exact(&mut head[8..16]).ok()?; size = u64::from_be_bytes(head[8..16].try_into().ok()?); header = 16; }
        if size == 0 { size = len - at; }
        if size < header || size > len - at { return None; }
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

pub fn copy_audio(source: &Path, dest: &Path, title: &str, album: &str, image: Option<&[u8]>, cancel: &AtomicBool) -> Result<(), String> {
    let io = |e: std::io::Error| e.to_string();
    let unreadable = || "Piste son illisible dans cette vidéo".to_string();
    let mut input = File::open(source).map_err(io)?;
    let moov = read_moov(&mut input).ok_or_else(unreadable)?;
    let trak = sound_track(&moov).ok_or("Pas de piste son dans cette vidéo")?;
    let stbl = child(trak, b"mdia").and_then(|m| child(m, b"minf")).and_then(|m| child(m, b"stbl")).ok_or_else(unreadable)?;
    let chunks = chunks(stbl).ok_or_else(unreadable)?;
    let data: u64 = chunks.iter().map(|c| c.1).sum();
    if data == 0 || data > u64::from(u32::MAX) - (80 << 20) { return Err(unreadable()); }
    let mvhd = child(&moov, b"mvhd").ok_or_else(unreadable)?;
    let ftyp = boxed(b"ftyp", b"M4A \0\0\x02\0M4A mp42isom");
    let udta = properties(title, album, image);
    // La table des positions garde la même taille : « moov » est mesurée avant de connaître les positions.
    let table = |offsets: &[u32]| {
        let mut b = vec![0; 4];
        b.extend((offsets.len() as u32).to_be_bytes());
        for o in offsets { b.extend(o.to_be_bytes()); }
        b
    };
    let movie = |offsets: &[u32]| {
        let mut body = boxed(b"mvhd", mvhd);
        body.extend(boxed(b"trak", &rebuild(trak, &table(offsets))));
        body.extend_from_slice(&udta);
        boxed(b"moov", &body)
    };
    let mut offsets = vec![0u32; chunks.len()];
    let mut at = (ftyp.len() + movie(&offsets).len() + 8) as u32;
    for (o, c) in offsets.iter_mut().zip(&chunks) { *o = at; at += c.1 as u32; }
    let mut out = std::io::BufWriter::new(File::create(dest).map_err(io)?);
    out.write_all(&ftyp).map_err(io)?;
    out.write_all(&movie(&offsets)).map_err(io)?;
    out.write_all(&(data as u32 + 8).to_be_bytes()).map_err(io)?;
    out.write_all(b"mdat").map_err(io)?;
    let mut buf = Vec::new();
    for (offset, len) in chunks {
        if cancel.load(Ordering::Relaxed) { return Err("Arrêté".into()); }
        buf.resize(len as usize, 0);
        input.seek(SeekFrom::Start(offset)).map_err(io)?;
        input.read_exact(&mut buf).map_err(io)?;
        out.write_all(&buf).map_err(io)?;
    }
    out.flush().map_err(io)
}
