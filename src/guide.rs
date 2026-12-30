//! Le Guide (F1) : sections avec icônes à gauche, texte à droite, actions en gras.
use crate::{i18n::t, icons::Icon, panel::{self, card, Look}, theme};
use eframe::egui::{self, text::LayoutJob, FontId, TextFormat};

pub struct Section { pub icon: String, pub title: String, pub lines: Vec<String> }

/// Lit GUIDE.md : « ## icône | Titre », puis paragraphes, puces « - », sous-titres « ### » et captures « ![texte](fichier) ».
pub fn sections() -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    for line in include_str!("../GUIDE.md").lines() {
        #[cfg(not(windows))]
        let Some(adapted) = crate::unix::guide_line(line) else { continue };
        #[cfg(not(windows))]
        let line = adapted.as_str();
        if let Some(head) = line.strip_prefix("## ") {
            let (icon, title) = head.split_once('|').map_or(("", head), |(a, b)| (a.trim(), b.trim()));
            out.push(Section { icon: icon.into(), title: title.into(), lines: Vec::new() });
        } else if let Some(s) = out.last_mut() {
            if !line.trim().is_empty() { s.lines.push(line.trim_end().to_string()); }
        }
    }
    out
}

/// Numéro de la section « Avec JW Library ».
pub fn library_page() -> usize { sections().iter().position(|s| s.icon == "📘").unwrap_or(0) }

/// Une ligne avec ses passages **en gras**.
fn rich(ui: &egui::Ui, text: &str, size: f32, indent: f32) -> LayoutJob {
    let color = ui.visuals().text_color();
    let strong = ui.visuals().strong_text_color();
    let bold = theme::bold_family(ui.ctx());
    let mut job = LayoutJob::default();
    job.wrap.max_width = (ui.available_width() - indent - 14.0).max(60.0);
    for (i, part) in text.split("**").enumerate() {
        if part.is_empty() { continue; }
        let font = if i % 2 == 1 { FontId::new(size, bold.clone()) } else { FontId::proportional(size) };
        job.append(part, 0.0, TextFormat { font_id: font, color: if i % 2 == 1 { strong } else { color }, line_height: Some(size * 1.45), ..Default::default() });
    }
    job
}

/// « avant [texte](adresse) après » -> les quatre morceaux.
fn link(line: &str) -> Option<(&str, &str, &str, &str)> {
    let (before, rest) = line.split_once('[')?;
    let (label, rest) = rest.split_once("](")?;
    let (url, after) = rest.split_once(')')?;
    Some((before, label, url, after))
}

/// Un paragraphe, avec son lien cliquable s'il en a un.
fn paragraph(ui: &mut egui::Ui, line: &str) {
    let Some((before, label, url, after)) = link(line) else {
        let job = rich(ui, line, 15.0, 0.0);
        ui.add(egui::Label::new(job).wrap());
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let job = rich(ui, before, 15.0, 0.0);
        ui.add(egui::Label::new(job).wrap());
        let text = theme::bold(ui, label).size(15.0).line_height(Some(15.0 * 1.45)).color(ui.visuals().hyperlink_color).underline();
        if ui.link(text).on_hover_text(url).clicked() { crate::win::open_url(url); }
        let job = rich(ui, after, 15.0, 0.0);
        ui.add(egui::Label::new(job).wrap());
    });
}

/// Les captures du Guide, incluses dans le programme.
const PICTURES: [(&str, &[u8]); 7] = [
    ("assets/smartscreen-1.png", include_bytes!("../assets/smartscreen-1.png")),
    ("assets/smartscreen-2.png", include_bytes!("../assets/smartscreen-2.png")),
    ("assets/macos-1-bloque.png", include_bytes!("../assets/macos-1-bloque.png")),
    ("assets/macos-2-reglages.png", include_bytes!("../assets/macos-2-reglages.png")),
    ("assets/macos-3-confirmer.png", include_bytes!("../assets/macos-3-confirmer.png")),
    ("assets/macos-4-mot-de-passe.png", include_bytes!("../assets/macos-4-mot-de-passe.png")),
    ("assets/macos-gestion-des-apps.png", include_bytes!("../assets/macos-gestion-des-apps.png")),
];

/// « ![texte](fichier) » -> (texte, fichier).
fn picture(line: &str) -> Option<(&str, &str)> { line.strip_prefix("![")?.strip_suffix(')')?.split_once("](") }

/// Une capture, lue une seule fois, à sa taille ou réduite à la largeur de la carte.
fn show_picture(ui: &mut egui::Ui, alt: &str, file: &str) {
    let id = egui::Id::new(("guide_picture", file));
    let texture = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id)).or_else(|| {
        let png = PICTURES.iter().find(|p| p.0 == file)?.1;
        let i = image::load_from_memory(png).ok()?.into_rgba8();
        let size = [i.width() as usize, i.height() as usize];
        let t = ui.ctx().load_texture(file, egui::ColorImage::from_rgba_unmultiplied(size, &i), egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        Some(t)
    });
    let Some(texture) = texture else { paragraph(ui, alt); return };
    let size = texture.size_vec2();
    let scale = (ui.available_width() / size.x).min(1.0);
    ui.add_space(4.0);
    ui.add(egui::Image::new(&texture).fit_to_exact_size(size * scale).rounding(8.0)).on_hover_text(alt);
    ui.add_space(6.0);
}

/// Icône ronde et groupe d'une section, d'après l'icône de GUIDE.md. Le groupe est donné par sa première section.
fn look(icon: &str) -> (Icon, &'static str) {
    match icon {
        "🚀" => (Icon::Play, "Commencer"), "🖱" => (Icon::Screen, ""), "☑" => (Icon::BoxCheck, ""), "🔍" => (Icon::Search, ""), "🎨" => (Icon::Theme, ""),
        "⬇" => (Icon::Download, "Télécharger"), "🌐" => (Icon::SearchAll, ""), "🎵" => (Icon::Play, ""), "⭐" => (Icon::Star, ""), "💾" => (Icon::Save, ""),
        "📂" => (Icon::Folder, "Vérifier et ranger"), "✔" => (Icon::Check, ""), "📜" => (Icon::Log, ""), "🗂" => (Icon::ShowFolder, ""),
        "📝" => (Icon::Cc, "Sous-titres"), "🎙" => (Icon::Mic, ""),
        "🗑" => (Icon::Trash, "Supprimer, exporter"), "📤" => (Icon::Upload, ""),
        "⚙" => (Icon::Gear, "Aide"), "⌨" => (Icon::Log, ""), "⚖" => (Icon::Doc, ""), "🍎" => (Icon::Screen, ""), _ => (Icon::Info, ""),
    }
}

/// « 1. Texte » -> (1, Texte).
fn numbered(line: &str) -> Option<(usize, &str)> {
    let (n, text) = line.split_once(". ")?;
    Some((n.parse().ok()?, text))
}

/// Une carte : le début de la section, ou un sous-titre et son texte.
fn part(ui: &mut egui::Ui, lines: &[String]) {
    let (title, lines) = match lines.first().and_then(|l| l.strip_prefix("### ")) { Some(t) => (t, &lines[1..]), None => ("", lines) };
    card(ui, title, |ui| for line in lines {
        if let Some((alt, file)) = picture(line) { show_picture(ui, alt, file); continue; }
        let mark = numbered(line);
        if let Some(text) = line.strip_prefix("- ").or(mark.map(|m| m.1)) {
            ui.horizontal_top(|ui| {
                if let Some((n, _)) = mark { theme::pill(ui, &n.to_string(), theme::Tone::Link, false); }
                else { ui.add_space(4.0); ui.label(egui::RichText::new("•").size(15.0).color(ui.visuals().hyperlink_color)); }
                paragraph(ui, text);
            });
        } else {
            paragraph(ui, line);
        }
    });
}

/// La fenêtre du Guide : le sommaire groupé sur le panneau bleu, la section en cartes.
pub fn window(ctx: &egui::Context, open: &mut bool, page: &mut usize) {
    if !*open { return; }
    let list = ctx.data_mut(|d| d.get_temp_mut_or_insert_with(egui::Id::new("guide_sections"), || std::sync::Arc::new(sections())).clone());
    let mut close = false;
    let shown = (*page).min(list.len() - 1);
    let section = &list[shown];
    let look_of = Look { id: "guide", icon: Icon::Book, title: t("Guide"), head: &section.title, size: [912.0, 606.0], scroll: false };
    panel::window(ctx, look_of, open, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (i, s) in list.iter().enumerate() {
            let (icon, group) = look(&s.icon);
            if !group.is_empty() { panel::group(ui, t(group)); }
            let r = panel::entry(ui, Some(icon), &s.title, "", shown == i);
            if r.clicked() { *page = i; }
        }
        // Flèches haut/bas : section précédente ou suivante.
        let (up, down) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown)));
        if up && *page > 0 { *page -= 1; }
        if down && *page + 1 < list.len() { *page += 1; }
    }, |ui| {
        egui::ScrollArea::vertical().id_salt(("guide_page", shown)).auto_shrink([false, false]).show(ui, |ui| {
            let starts: Vec<usize> = (0..section.lines.len()).filter(|&i| i == 0 || section.lines[i].starts_with("### ")).chain([section.lines.len()]).collect();
            for w in starts.windows(2) { part(ui, &section.lines[w[0]..w[1]]); }
        });
    }, |ui| close = crate::extras::close_button(ui));
    if close { *open = false; }
}

#[cfg(test)]
mod tests {
    #[test]
    fn links() {
        assert_eq!(super::link("a [b](https://c) d"), Some(("a ", "b", "https://c", " d")));
        assert_eq!(super::link("Fichier [F] seul"), None);
    }

    #[test]
    fn parsed() {
        let s = super::sections();
        assert!(s.len() >= 10);
        assert!(s.iter().all(|x| !x.icon.is_empty() && !x.title.is_empty() && !x.lines.is_empty()));
        // Chaque « ** » est fermé.
        for x in &s { for l in &x.lines { assert_eq!(l.matches("**").count() % 2, 0, "{l}"); } }
        // Chaque capture est incluse et lisible.
        let shown: Vec<_> = s.iter().flat_map(|x| &x.lines).filter_map(|l| super::picture(l)).collect();
        // Hors de Windows, les deux captures de SmartScreen ne sont pas montrées.
        assert_eq!(shown.len(), super::PICTURES.len() - if cfg!(windows) { 0 } else { 2 });
        for (_, file) in shown { assert!(image::load_from_memory(super::PICTURES.iter().find(|p| p.0 == file).unwrap().1).is_ok()); }
    }
}
