//! Le Guide (F1) : sections avec icônes à gauche, texte à droite, actions en gras.
use crate::{i18n::t, theme};
use eframe::egui::{self, text::LayoutJob, Color32, FontId, TextFormat};

pub struct Section { pub icon: String, pub title: String, pub lines: Vec<String> }

/// Lit GUIDE.md : « ## icône | Titre », puis paragraphes, puces « - » et sous-titres « ### ».
pub fn sections() -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    for line in include_str!("../GUIDE.md").lines() {
        if let Some(head) = line.strip_prefix("## ") {
            let (icon, title) = head.split_once('|').map_or(("", head), |(a, b)| (a.trim(), b.trim()));
            out.push(Section { icon: icon.into(), title: title.into(), lines: Vec::new() });
        } else if let Some(s) = out.last_mut() {
            if !line.trim().is_empty() { s.lines.push(line.trim_end().to_string()); }
        }
    }
    out
}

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

/// Contenu d'une section.
fn body(ui: &mut egui::Ui, s: &Section) {
    ui.label(theme::bold(ui, format!("{}  {}", s.icon, s.title)).size(19.0));
    ui.add_space(8.0);
    for line in &s.lines {
        if let Some(sub) = line.strip_prefix("### ") {
            ui.add_space(6.0);
            ui.label(theme::bold(ui, sub).size(16.0));
        } else if let Some(item) = line.strip_prefix("- ") {
            ui.horizontal_top(|ui| {
                ui.add_space(6.0);
                ui.label(egui::RichText::new("•").size(15.0).color(ui.visuals().hyperlink_color));
                let job = rich(ui, item, 15.0, 0.0);
                ui.add(egui::Label::new(job).wrap());
            });
        } else {
            let job = rich(ui, line, 15.0, 0.0);
            ui.add(egui::Label::new(job).wrap());
            ui.add_space(4.0);
        }
    }
}

/// La fenêtre du Guide : même taille que toutes les fenêtres, quelle que soit la section affichée.
pub fn window(ctx: &egui::Context, open: &mut bool, page: &mut usize) {
    if !*open { return; }
    let list = ctx.data_mut(|d| d.get_temp_mut_or_insert_with(egui::Id::new("guide_sections"), || std::sync::Arc::new(sections())).clone());
    let mut close = false;
    let blue = theme::NAVY;
    crate::extras::shell(ctx, t("Guide de JW Video Downloader"), "guide", open, false, |ui| {
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            // Sections à gauche : la sélection est en bleu.
            ui.allocate_ui_with_layout(egui::vec2(280.0, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::ScrollArea::vertical().id_salt("guide_list").max_height(height).auto_shrink([false, false]).show(ui, |ui| {
                    for (i, s) in list.iter().enumerate() {
                        let on = *page == i;
                        let text = egui::RichText::new(format!("{}   {}", s.icon, s.title)).size(14.5);
                        let text = if on { text.color(Color32::WHITE) } else { text };
                        let mut b = egui::Button::new(text).wrap_mode(egui::TextWrapMode::Truncate).min_size(egui::vec2(250.0, 32.0)).frame(on);
                        if on { b = b.fill(blue); }
                        if ui.add(b).clicked() { *page = i; }
                    }
                });
            });
            ui.separator();
            ui.allocate_ui_with_layout(egui::vec2((ui.available_width() - 6.0).max(100.0), height), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::ScrollArea::vertical().id_salt(("guide_page", *page)).max_height(height).auto_shrink([false, false]).show(ui, |ui| {
                    if let Some(s) = list.get(*page) { body(ui, s); }
                });
            });
        });
        // Flèches haut/bas : section précédente ou suivante.
        let (up, down) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown)));
        if up && *page > 0 { *page -= 1; }
        if down && *page + 1 < list.len() { *page += 1; }
    }, |ui| { ui.add_space(6.0); theme::right_row(ui, |ui| { close = theme::primary(ui, true, crate::icons::Icon::X, t("Fermer")).clicked(); }); });
    if close { *open = false; }
}

#[cfg(test)]
mod tests {
    #[test]
    fn parsed() {
        let s = super::sections();
        assert!(s.len() >= 10);
        assert!(s.iter().all(|x| !x.icon.is_empty() && !x.title.is_empty() && !x.lines.is_empty()));
        // Chaque « ** » est fermé.
        for x in &s { for l in &x.lines { assert_eq!(l.matches("**").count() % 2, 0, "{l}"); } }
    }
}
