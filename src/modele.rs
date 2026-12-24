//! ÉTUDE : remplir un modèle Word (.docx ou .dotx) de l'utilisateur avec des codes
//! {TITRE}, {DUREE}, {REFERENCE}, {LIEN}, {COPYRIGHT} et {TEXTE}. Pas encore relié à l'interface.
use crate::export::{self, esc};

/// Valeurs des codes. `paragraphs` : (minutage éventuel, texte), un par paragraphe du script.
pub struct Fill<'a> { pub codes: &'a [(&'a str, String)], pub link: &'a str, pub paragraphs: &'a [(String, String)] }

/// Fichiers d'une archive ZIP (stockés ou compressés), dans l'ordre.
fn unzip(data: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let u16_at = |i: usize| data.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
    let u32_at = |i: usize| data.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let end = (0..data.len().checked_sub(21)?).rev().find(|&i| data[i..].starts_with(b"PK\x05\x06"))?;
    let (count, mut at) = (u16_at(end + 10)?, u32_at(end + 16)?);
    let (mut out, mut total) = (Vec::new(), 0usize);
    for _ in 0..count {
        let (method, size, name_len) = (u16_at(at + 10)?, u32_at(at + 20)?, u16_at(at + 28)?);
        let local = u32_at(at + 42)?;
        let name = String::from_utf8_lossy(data.get(at + 46..at + 46 + name_len)?).into_owned();
        let start = local + 30 + u16_at(local + 26)? + u16_at(local + 28)?;
        let raw = data.get(start..start.checked_add(size)?)?;
        let bytes = match method {
            0 => raw.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, 50_000_000).ok()?,
            _ => return None,
        };
        total += bytes.len();
        if total > 100_000_000 { return None; }
        out.push((name, bytes));
        at += 46 + name_len + u16_at(at + 30)? + u16_at(at + 32)?;
    }
    Some(out)
}

/// Position et contenu de chaque <w:t>, regroupés par paragraphe.
fn texts(xml: &str) -> Vec<Vec<(usize, usize)>> {
    let (mut groups, mut group, mut i) = (Vec::new(), Vec::new(), 0);
    while let Some(p) = xml[i..].find('<') {
        let at = i + p;
        let rest = &xml[at..];
        let Some(close) = rest.find('>') else { break };
        let tag = &rest[..=close];
        i = at + close + 1;
        if tag == "<w:p>" || tag.starts_with("<w:p ") || tag == "</w:p>" {
            if !group.is_empty() { groups.push(std::mem::take(&mut group)); }
        } else if (tag == "<w:t>" || tag.starts_with("<w:t ")) && !tag.ends_with("/>") {
            let Some(len) = xml[i..].find("</w:t>") else { break };
            group.push((i, i + len));
            i += len;
        }
    }
    if !group.is_empty() { groups.push(group); }
    groups
}

/// Remplace les codes d'un paragraphe, même coupés en plusieurs morceaux par Word :
/// la valeur prend la mise en forme du premier caractère du code.
fn replace(parts: &mut [String], code: &str, value: &str) {
    let mut from = 0;
    while let Some(p) = parts.concat()[from..].find(code) {
        let (a, b) = (from + p, from + p + code.len());
        let mut offset = 0;
        for part in parts.iter_mut() {
            let (start, end) = (offset, offset + part.len());
            offset = end;
            if end <= a || start >= b { continue; }
            let (x, y) = (a.max(start) - start, b.min(end) - start);
            part.replace_range(x..y, if start <= a { value } else { "" });
        }
        from = a + value.len();
    }
}

/// Le paragraphe XML qui contient la position donnée.
fn around(xml: &str, at: usize) -> Option<(usize, usize)> {
    let head = &xml[..at];
    let start = head.rfind("<w:p>").into_iter().chain(head.rfind("<w:p ")).max()?;
    Some((start, at + xml[at..].find("</w:p>")? + 6))
}

fn preserve(xml: &str) -> String { xml.replace("<w:t>", "<w:t xml:space=\"preserve\">") }

fn part(xml: &str, fill: &Fill) -> String {
    let xml = preserve(xml);
    let mut out = xml.clone();
    // De la fin vers le début : les positions précédentes restent valables.
    for group in texts(&xml).iter().rev() {
        let mut parts: Vec<String> = group.iter().map(|&(a, b)| xml[a..b].to_string()).collect();
        let joined = parts.concat();
        if !joined.contains('{') { continue; }
        for (code, value) in fill.codes { replace(&mut parts, code, &esc(value)); }
        let span = around(&xml, group[0].0);
        if joined.contains("{TEXTE}") {
            let Some((a, b)) = span else { continue };
            let mut all = String::new();
            for (time, text) in fill.paragraphs {
                let mut one = parts.clone();
                let time = if time.is_empty() { String::new() } else { format!("[{time}] ") };
                replace(&mut one, "{TEXTE}", &esc(&(time + text)));
                all += &splice(&xml, a, b, group, &one);
            }
            out.replace_range(a..b, &all);
        } else if joined.trim() == "{LIEN}" && !fill.link.is_empty() {
            let Some((a, b)) = span else { continue };
            replace(&mut parts, "{LIEN}", &esc(fill.link));
            let mut p = splice(&xml, a, b, group, &parts);
            // Lien cliquable : les morceaux de texte deviennent le résultat d'un champ HYPERLINK.
            if let (Some(x), Some(y)) = (p.find("<w:r>").into_iter().chain(p.find("<w:r ")).min(), p.rfind("</w:r>")) {
                p.insert_str(y + 6, "</w:fldSimple>");
                p.insert_str(x, &format!("<w:fldSimple w:instr=\" HYPERLINK &quot;{}&quot; \">", esc(fill.link)));
            }
            out.replace_range(a..b, &p);
        } else {
            replace(&mut parts, "{LIEN}", &esc(fill.link));
            for (&(a, b), text) in group.iter().zip(&parts).rev() { out.replace_range(a..b, text); }
        }
    }
    out
}

/// Le paragraphe [a, b] avec ses textes remplacés.
fn splice(xml: &str, a: usize, b: usize, group: &[(usize, usize)], parts: &[String]) -> String {
    let mut p = xml[a..b].to_string();
    for (&(x, y), text) in group.iter().zip(parts).rev() {
        if x >= a && y <= b { p.replace_range(x - a..y - a, text); }
    }
    p
}

/// Nouveau document à partir du modèle. Le modèle doit contenir {TEXTE}.
pub fn fill(template: &[u8], fill: &Fill) -> Result<Vec<u8>, String> {
    let bad = || "Ce fichier n'est pas un modèle Word lisible.".to_string();
    let files = unzip(template).ok_or_else(bad)?;
    let document = files.iter().find(|f| f.0 == "word/document.xml").ok_or_else(bad)?;
    let found = String::from_utf8_lossy(&document.1);
    if !texts(&found).iter().any(|g| g.iter().map(|&(a, b)| &found[a..b]).collect::<String>().contains("{TEXTE}")) {
        return Err("Le modèle ne contient pas le code {TEXTE}.".into());
    }
    let out: Vec<(&str, Vec<u8>)> = files.iter().map(|(name, data)| {
        let text_part = name == "word/document.xml" || name.starts_with("word/header") || name.starts_with("word/footer");
        let data = if text_part && name.ends_with(".xml") {
            part(&String::from_utf8_lossy(data), fill).into_bytes()
        } else if name == "[Content_Types].xml" {
            // Un .dotx devient un document ordinaire.
            String::from_utf8_lossy(data).replace("wordprocessingml.template.main", "wordprocessingml.document.main").into_bytes()
        } else { data.clone() };
        (name.as_str(), data)
    }).collect();
    Ok(export::zip_bytes(&out))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "<w:body><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>{TI</w:t></w:r><w:r><w:t>TRE} !</w:t></w:r></w:p>\
<w:p><w:r><w:t>{LIEN}</w:t></w:r></w:p><w:p w:rsidR=\"1\"><w:pPr/><w:r><w:t>{TEXTE}</w:t></w:r></w:p></w:body>";

    #[test]
    fn split_codes_and_paragraphs() {
        let zip = export::zip(&[("word/document.xml", DOC.to_string())]);
        let paragraphs = [("0:01".to_string(), "Un & deux".to_string()), (String::new(), "{TITRE} dit".to_string())];
        let out = fill(&zip, &Fill { codes: &[("{TITRE}", "Bonjour".into())], link: "https://a/?x=1&y=2", paragraphs: &paragraphs }).unwrap();
        let xml = String::from_utf8(unzip(&out).unwrap().remove(0).1).unwrap();
        assert!(xml.contains(">Bonjour</w:t>") && xml.contains("> !</w:t>"));
        assert!(xml.contains("[0:01] Un &amp; deux") && xml.contains(">{TITRE} dit<"));
        assert!(xml.contains("HYPERLINK &quot;https://a/?x=1&amp;y=2&quot;"));
        assert_eq!(xml.matches("w:rsidR").count(), 2);
    }

    #[test]
    fn missing_text_code_is_an_error() {
        let zip = export::zip(&[("word/document.xml", "<w:p><w:r><w:t>Rien</w:t></w:r></w:p>".to_string())]);
        assert!(fill(&zip, &Fill { codes: &[], link: "", paragraphs: &[] }).is_err());
    }

    /// Essai manuel : JW_MODELE=modele.docx JW_SORTIE=sortie.docx cargo test essai_modele -- --ignored
    #[test]
    #[ignore]
    fn essai_modele() {
        let template = std::fs::read(std::env::var("JW_MODELE").unwrap()).unwrap();
        let codes = [("{TITRE}", "Geoffrey Jackson : Anciens, donnez l’exemple ! (Luc 8:1)".to_string()), ("{DUREE}", "7:39".into()),
            ("{REFERENCE}", "jwb.201710-8.v".into()),
            ("{CATEGORIE}", "JW Télédiffusion".into()), ("{SOUSCATEGORIE}", "Discours".into()), ("{DATE}", "12/10/2017".into()), ("{LANGUE}", "Français".into()), ("{COPYRIGHT}", "www.jw.org © 2026 Watch Tower Bible and Tract Society of Pennsylvania".into())];
        let paragraphs: Vec<(String, String)> = (0..4).map(|i| (String::new(), format!("Paragraphe d’essai numéro {}. Il sert à vérifier que la mise en page du modèle est reprise sur chaque paragraphe du script, avec la même police, le même espacement et les mêmes marges.", i + 1))).collect();
        let out = fill(&template, &Fill { codes: &codes, link: "https://www.jw.org/finder?srcid=jwlshare&wtlocale=F&lank=pub-jwb_201710_8_VIDEO", paragraphs: &paragraphs }).unwrap();
        std::fs::write(std::env::var("JW_SORTIE").unwrap(), out).unwrap();
    }
}
