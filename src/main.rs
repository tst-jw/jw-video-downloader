#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod settings;
use eframe::egui;
use settings::Settings;

pub const APP_NAME: &str = "JW Video Downloader";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

struct App { s: Settings }

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading(format!("{APP_NAME} {VERSION}"));
            ui.label("Étape 1 : base du projet. Fenêtre vide, le catalogue arrive à l'étape 2.");
            ui.label(format!("Dossier : {}  |  Qualité : {}", self.s.dossier, self.s.qualite));
        });
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { let _ = self.s.save(); }
}

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 750.0])
            .with_title(format!("{APP_NAME} {VERSION}")),
        ..Default::default()
    };
    eframe::run_native(APP_NAME, opts, Box::new(|_| Ok(Box::new(App { s: Settings::load() }))))
}
