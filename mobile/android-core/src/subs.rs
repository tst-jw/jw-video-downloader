//! Conversion WebVTT -> SubRip.

fn time(t: &str) -> Option<String> {
    let t = t.trim().replace('.', ",");
    let (hms, ms) = t.split_once(',')?;
    let mut p: Vec<&str> = hms.split(':').collect();
    if p.len() == 2 { p.insert(0, "00"); }
    if p.len() != 3 || p.iter().any(|x| x.parse::<u32>().is_err()) { return None; }
    Some(format!("{:0>2}:{:0>2}:{},{ms}", p[0], p[1], p[2]))
}

/// Retire les balises (sauf <i>, <b>, <u>) et décode les entités courantes.
fn clean(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let Some(j) = rest[i..].find('>') else { rest = &rest[i..]; break };
        let tag = &rest[i..=i + j];
        if ["<i>", "</i>", "<b>", "</b>", "<u>", "</u>"].contains(&tag) { out.push_str(tag); }
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", "\u{a0}")
        .replace("&quot;", "\"").replace("&#39;", "'").replace("&lrm;", "").replace("&rlm;", "")
        .replace("&amp;", "&")
}

pub fn vtt_to_srt(vtt: &str) -> String {
    let text = vtt.replace('\r', "");
    let lines: Vec<&str> = text.lines().collect();
    let (mut out, mut n) = (String::new(), 0);
    for block in lines.split(|l| l.trim().is_empty()) {
        let Some(i) = block.iter().position(|l| l.contains("-->")) else { continue };
        let Some((a, b)) = block[i].split_once("-->") else { continue };
        let b = b.split_whitespace().next().unwrap_or(""); // sans les réglages de position
        let (Some(a), Some(b)) = (time(a), time(b)) else { continue };
        n += 1;
        out.push_str(&format!("{n}\r\n{a} --> {b}\r\n"));
        for l in &block[i + 1..] { out.push_str(&clean(l)); out.push_str("\r\n"); }
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn convert() {
        let v = "WEBVTT\n\n00:01.000 --> 00:02.500 line:90%\n<v Bob><i>A &amp; B</i></v>\n";
        assert_eq!(super::vtt_to_srt(v), "1\r\n00:00:01,000 --> 00:00:02,500\r\n<i>A & B</i>\r\n\r\n");
    }
}
