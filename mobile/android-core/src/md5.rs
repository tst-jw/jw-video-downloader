//! MD5 (RFC 1321), pour comparer avec les empreintes de jw.org.
use std::io::Read;

fn block(h: &mut [u32; 4], b: &[u8]) {
    const S: [[u32; 4]; 4] = [[7, 12, 17, 22], [5, 9, 14, 20], [4, 11, 16, 23], [6, 10, 15, 21]];
    let m: Vec<u32> = b.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    let [mut a, mut b, mut c, mut d] = *h;
    for i in 0..64 {
        let (f, g) = match i / 16 {
            0 => ((b & c) | (!b & d), i),
            1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
            2 => (b ^ c ^ d, (3 * i + 5) % 16),
            _ => (c ^ (b | !d), (7 * i) % 16),
        };
        let k = (((i as f64 + 1.0).sin().abs()) * 4294967296.0) as u32;
        let x = a.wrapping_add(f).wrapping_add(k).wrapping_add(m[g]).rotate_left(S[i / 16][i % 4]);
        a = d; d = c; c = b; b = b.wrapping_add(x);
    }
    for (h, v) in h.iter_mut().zip([a, b, c, d]) { *h = h.wrapping_add(v); }
}

pub fn hex(mut r: impl Read) -> std::io::Result<String> {
    let mut h = [0x67452301u32, 0xefcdab89, 0x98badcfe, 0x10325476];
    let mut buf = vec![0u8; 65536];
    let (mut have, mut total) = (0usize, 0u64);
    loop {
        let n = r.read(&mut buf[have..])?;
        if n == 0 { break; }
        total += n as u64;
        have += n;
        let full = have - have % 64;
        for b in buf[..full].chunks_exact(64) { block(&mut h, b); }
        buf.copy_within(full..have, 0);
        have -= full;
    }
    let mut tail = buf[..have].to_vec();
    tail.push(0x80);
    while tail.len() % 64 != 56 { tail.push(0); }
    tail.extend((total * 8).to_le_bytes());
    for b in tail.chunks_exact(64) { block(&mut h, b); }
    Ok(h.iter().flat_map(|w| w.to_le_bytes()).map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn vectors() {
        assert_eq!(super::hex(&b""[..]).unwrap(), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(super::hex(&b"abc"[..]).unwrap(), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(super::hex(&[b'a'; 1000][..]).unwrap(), "cabe45dcc9ae5b66ba86600cca6b8ba8");
    }
}
