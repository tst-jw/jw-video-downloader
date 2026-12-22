//! Icônes des boutons : de simples traits bleu clair dans une pastille ronde, dessinés à la main
//! (pas d'image, pas de police). Même style pour les boutons, les onglets et les menus.
use crate::theme::{NAVY, SKY};
use eframe::egui::{self, Color32, Pos2, Shape, Stroke};
use std::f32::consts::PI;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Download, Search, Check, Star, Stop, Log, Globe, BoxCheck, BoxX, Expand, Collapse, SearchAll, Back,
    Cabinet, Cc, Pencil, Power, Doc, Theme, X, Undo, Save, Reset, Folder, Trash, Bin, Bell, CancelOp, Broom,
    Clip, Applied, Restart, Ext, Swap, Eye, Upload, Play, Book, Link, Copy, CopyBook, Mail, Mic, ShowFolder,
    Exit, Refresh, Filter, Info, Bug, History, Gear, Screen, Sun, Moon,
}

/// Couleur de la pastille.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Pastille bleu foncé sur un bouton clair.
    Normal,
    /// Bouton principal : fond bleu foncé, pastille plus claire.
    Main,
    /// Suppression définitive : pastille rouge.
    Danger,
    /// Sous-titres générés par Whisper : pastille violette.
    Violet,
}

impl Kind {
    pub fn disc(self, dark: bool) -> Color32 {
        match self {
            // Plus clair la nuit : la pastille se détache du fond.
            Kind::Normal => if dark { Color32::from_rgb(52, 96, 143) } else { NAVY },
            Kind::Main if dark => Color32::from_rgb(74, 124, 180),
            Kind::Main => Color32::from_rgb(52, 92, 142),
            Kind::Danger => Color32::from_rgb(190, 20, 20),
            Kind::Violet => Color32::from_rgb(109, 40, 217),
        }
    }
}

fn pt(c: Pos2, s: f32, x: f32, y: f32) -> Pos2 { c + egui::vec2(x * s, y * s) }

/// Points d'un arc de cercle (angles en degrés, y vers le bas) ; `a1` peut être plus petit que `a0`.
fn arc(c: Pos2, s: f32, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Vec<Pos2> {
    let n = 24;
    (0..=n).map(|i| {
        let a = (a0 + (a1 - a0) * i as f32 / n as f32) * PI / 180.0;
        pt(c, s, cx + r * a.cos(), cy + r * a.sin())
    }).collect()
}

/// Courbe quadratique (comme « Q » en SVG).
fn quad(c: Pos2, s: f32, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32)) -> Vec<Pos2> {
    (0..=12).map(|i| {
        let t = i as f32 / 12.0;
        let u = 1.0 - t;
        pt(c, s, u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0, u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1)
    }).collect()
}

/// Contour d'une capsule (maillon) centrée en (cx, cy), tournée de -45°.
fn capsule(c: Pos2, s: f32, cx: f32, cy: f32) -> Vec<Pos2> {
    let (half, r) = (2.8_f32, 2.4_f32);
    let mut pts = Vec::new();
    for i in 0..=8 { let a = -PI / 2.0 + PI * i as f32 / 8.0; pts.push((half + r * a.cos(), r * a.sin())); }
    for i in 0..=8 { let a = PI / 2.0 + PI * i as f32 / 8.0; pts.push((-half + r * a.cos(), r * a.sin())); }
    pts.push(pts[0]);
    let (sin, cos) = (-PI / 4.0).sin_cos();
    pts.into_iter().map(|(x, y)| pt(c, s, cx + x * cos - y * sin, cy + x * sin + y * cos)).collect()
}

/// Dessine le trait de l'icône, centré en `c`, à l'échelle `s` (1.0 pour une pastille de 24 px).
pub fn draw(p: &egui::Painter, c: Pos2, s: f32, icon: Icon, col: Color32) {
    let st = Stroke::new((2.0 * s).max(1.3), col);
    let q = |x: f32, y: f32| pt(c, s, x, y);
    let line = |v: &[(f32, f32)]| { p.add(Shape::line(v.iter().map(|&(x, y)| q(x, y)).collect(), st)); };
    let poly = |v: &[(f32, f32)]| {
        let mut pts: Vec<Pos2> = v.iter().map(|&(x, y)| q(x, y)).collect();
        if let Some(f) = pts.first().copied() { pts.push(f); }
        p.add(Shape::line(pts, st));
    };
    let path = |pts: Vec<Pos2>| { p.add(Shape::line(pts, st)); };
    let ring = |x: f32, y: f32, r: f32| { p.circle_stroke(q(x, y), r * s, st); };
    let dot = |x: f32, y: f32, r: f32| { p.circle_filled(q(x, y), r * s, col); };
    let rect = |x: f32, y: f32, w: f32, h: f32, r: f32| {
        p.rect_stroke(egui::Rect::from_min_max(q(x, y), q(x + w, y + h)), r * s, st);
    };
    let block = |x: f32, y: f32, w: f32, h: f32, r: f32| {
        p.rect_filled(egui::Rect::from_min_max(q(x, y), q(x + w, y + h)), r * s, col);
    };
    match icon {
        Icon::Download => { line(&[(0.0, -6.0), (0.0, 3.0)]); line(&[(-4.0, -1.0), (0.0, 3.0), (4.0, -1.0)]); line(&[(-5.0, 6.0), (5.0, 6.0)]); }
        Icon::Search => { ring(-1.5, -1.5, 4.5); line(&[(2.0, 2.0), (6.0, 6.0)]); }
        Icon::Check => line(&[(-5.0, 0.0), (-1.5, 4.0), (6.0, -4.0)]),
        Icon::Star => path((0..=10).map(|i| {
            let (a, r) = (i as f32 * PI / 5.0, if i % 2 == 0 { 7.0_f32 } else { 3.0 });
            q(r * a.sin(), -r * a.cos())
        }).collect()),
        Icon::Log => for y in [-4.0, 0.0, 4.0] { line(&[(-5.0, y), (5.0, y)]); },
        Icon::Stop => block(-4.5, -4.5, 9.0, 9.0, 1.0),
        Icon::Globe => {
            ring(0.0, 0.0, 6.5);
            path((0..=24).map(|i| { let a = i as f32 * 2.0 * PI / 24.0; q(3.0 * a.cos(), 6.5 * a.sin()) }).collect());
            line(&[(-6.5, 0.0), (6.5, 0.0)]);
        }
        Icon::BoxCheck => { rect(-5.5, -5.5, 11.0, 11.0, 1.5); line(&[(-2.5, 0.0), (-0.5, 2.5), (3.0, -2.5)]); }
        Icon::BoxX => { rect(-5.5, -5.5, 11.0, 11.0, 1.5); line(&[(-2.5, -2.5), (2.5, 2.5)]); line(&[(2.5, -2.5), (-2.5, 2.5)]); }
        Icon::Expand => { line(&[(-4.0, -6.0), (0.0, -2.0), (4.0, -6.0)]); line(&[(-4.0, 0.0), (0.0, 4.0), (4.0, 0.0)]); }
        Icon::Collapse => { line(&[(-4.0, -2.0), (0.0, -6.0), (4.0, -2.0)]); line(&[(-4.0, 4.0), (0.0, 0.0), (4.0, 4.0)]); }
        Icon::SearchAll => { ring(-1.5, -1.5, 5.0); line(&[(2.2, 2.2), (6.5, 6.5)]); poly(&[(-3.0, -4.0), (1.0, -1.5), (-3.0, 1.0)]); }
        Icon::Back => { line(&[(5.0, 0.0), (-5.0, 0.0)]); line(&[(-1.0, -4.0), (-5.0, 0.0), (-1.0, 4.0)]); }
        Icon::Cabinet => {
            rect(-5.0, -6.5, 10.0, 13.0, 1.5); line(&[(-5.0, 0.0), (5.0, 0.0)]);
            line(&[(-1.5, -3.2), (1.5, -3.2)]); line(&[(-1.5, 3.2), (1.5, 3.2)]);
        }
        Icon::Cc => {
            rect(-6.5, -4.5, 13.0, 9.0, 2.0);
            line(&[(-3.5, -0.8), (-0.5, -0.8)]); line(&[(1.0, -0.8), (3.5, -0.8)]);
            line(&[(-3.5, 2.0), (-1.0, 2.0)]); line(&[(0.5, 2.0), (3.5, 2.0)]);
        }
        Icon::Pencil => { poly(&[(-5.0, 5.0), (-4.5, 1.5), (3.0, -6.0), (6.0, -3.0), (-1.5, 4.5)]); line(&[(1.0, -4.0), (4.0, -1.0)]); }
        Icon::Power => { path(arc(c, s, 0.0, 0.0, 6.0, -43.6, 223.6)); line(&[(0.0, -7.0), (0.0, -1.0)]); }
        Icon::Doc => { poly(&[(-4.0, -6.0), (1.0, -6.0), (5.0, -2.0), (5.0, 6.0), (-4.0, 6.0)]); line(&[(1.0, -6.0), (1.0, -2.0), (5.0, -2.0)]); line(&[(-1.5, 2.0), (2.5, 2.0)]); }
        Icon::Theme => {
            ring(0.0, 0.0, 6.0);
            let half: Vec<Pos2> = arc(c, s, 0.0, 0.0, 6.0, -90.0, 90.0);
            p.add(Shape::convex_polygon(half, col, Stroke::NONE));
        }
        Icon::X => { line(&[(-4.5, -4.5), (4.5, 4.5)]); line(&[(4.5, -4.5), (-4.5, 4.5)]); }
        Icon::Undo => {
            line(&[(-5.0, -3.0), (-1.0, -6.5)]); line(&[(-5.0, -3.0), (-1.0, 0.5)]);
            line(&[(-5.0, -3.0), (2.0, -3.0)]); path(arc(c, s, 2.0, 1.5, 4.5, -90.0, 90.0)); line(&[(2.0, 6.0), (-2.0, 6.0)]);
        }
        Icon::Save => {
            rect(-6.0, -6.0, 12.0, 12.0, 1.5); line(&[(-3.0, -6.0), (-3.0, -2.5), (3.0, -2.5), (3.0, -6.0)]); rect(-3.5, 1.0, 7.0, 5.0, 0.0);
        }
        Icon::Reset => { path(arc(c, s, 0.0, 0.0, 6.0, -37.9, -350.5)); line(&[(1.5, -6.5), (4.8, -3.7), (1.2, -1.5)]); }
        Icon::Folder => poly(&[(-6.5, -4.0), (-2.0, -4.0), (0.0, -2.0), (6.5, -2.0), (6.5, 5.0), (-6.5, 5.0)]),
        Icon::Trash => {
            line(&[(-5.5, -4.0), (5.5, -4.0)]); line(&[(-2.0, -4.0), (-2.0, -6.5), (2.0, -6.5), (2.0, -4.0)]);
            line(&[(-4.0, -4.0), (-3.5, 6.5), (3.5, 6.5), (4.0, -4.0)]); line(&[(-1.3, -1.0), (-1.3, 3.5)]); line(&[(1.3, -1.0), (1.3, 3.5)]);
        }
        Icon::Bin => {
            line(&[(-5.5, -4.0), (5.5, -4.0)]); line(&[(-2.0, -4.0), (-2.0, -6.5), (2.0, -6.5), (2.0, -4.0)]);
            line(&[(-4.0, -4.0), (-3.5, 6.5), (3.5, 6.5), (4.0, -4.0)]); line(&[(-2.0, -0.5), (0.0, 2.5), (2.0, -0.5)]);
        }
        Icon::Bell => {
            let mut b = quad(c, s, (-4.5, 3.5), (-4.5, -5.5), (0.0, -5.5));
            b.extend(quad(c, s, (0.0, -5.5), (4.5, -5.5), (4.5, 3.5)));
            b.push(q(-4.5, 3.5));
            path(b);
            line(&[(-1.5, 6.0), (1.5, 6.0)]); line(&[(-6.5, -6.5), (6.5, 6.5)]);
        }
        Icon::CancelOp => { ring(0.0, 0.0, 6.5); block(-2.5, -2.5, 5.0, 5.0, 0.5); }
        Icon::Broom => { line(&[(5.0, -6.5), (0.5, -0.5)]); poly(&[(-0.5, -0.5), (4.0, 2.0), (1.5, 6.0), (-6.0, 5.0), (-4.5, 0.5)]); }
        Icon::Clip => {
            rect(-5.0, -5.0, 10.0, 11.5, 1.5); line(&[(-2.0, -5.0), (-2.0, -6.5), (2.0, -6.5), (2.0, -5.0)]);
            line(&[(-2.5, -1.0), (2.5, -1.0)]); line(&[(-2.5, 2.0), (2.5, 2.0)]);
        }
        Icon::Applied => { line(&[(-6.5, 0.5), (-3.5, 3.5), (1.5, -3.0)]); line(&[(-0.5, 2.5), (1.5, 4.5), (6.8, -3.0)]); }
        Icon::Restart => { path(arc(c, s, 0.0, 0.0, 6.2, 31.0, 335.6)); line(&[(6.5, -6.5), (5.5, -2.5), (1.5, -3.8)]); }
        Icon::Ext => { line(&[(-2.0, -5.5), (-6.0, -5.5), (-6.0, 6.0), (5.0, 6.0), (5.0, 2.0)]); line(&[(0.0, -6.0), (6.0, -6.0), (6.0, 0.0)]); line(&[(6.0, -6.0), (-1.0, 1.0)]); }
        Icon::Swap => { line(&[(-5.0, -3.0), (5.0, -3.0)]); line(&[(2.0, -6.0), (5.0, -3.0), (2.0, 0.0)]); line(&[(5.0, 3.0), (-5.0, 3.0)]); line(&[(-2.0, 0.0), (-5.0, 3.0), (-2.0, 6.0)]); }
        Icon::Eye => {
            let mut e = quad(c, s, (-7.0, 0.0), (0.0, -7.0), (7.0, 0.0));
            e.extend(quad(c, s, (7.0, 0.0), (0.0, 7.0), (-7.0, 0.0)));
            path(e); ring(0.0, 0.0, 2.0);
        }
        Icon::Upload => { line(&[(0.0, 3.0), (0.0, -6.0)]); line(&[(-4.0, -2.0), (0.0, -6.0), (4.0, -2.0)]); line(&[(-6.0, 2.0), (-6.0, 6.0), (6.0, 6.0), (6.0, 2.0)]); }
        Icon::Play => poly(&[(-3.0, -5.5), (5.5, 0.0), (-3.0, 5.5)]),
        Icon::Book => { poly(&[(-6.5, -4.5), (0.0, -3.0), (6.5, -4.5), (6.5, 5.0), (0.0, 3.5), (-6.5, 5.0)]); line(&[(0.0, -3.0), (0.0, 3.5)]); }
        Icon::Link => { path(capsule(c, s, -2.2, 2.2)); path(capsule(c, s, 2.2, -2.2)); }
        Icon::Copy => { rect(-6.0, -3.0, 8.5, 9.5, 1.5); line(&[(-2.5, -6.5), (6.0, -6.5), (6.0, 3.0)]); }
        Icon::CopyBook => { rect(-6.0, -3.0, 8.5, 9.5, 1.5); line(&[(-2.5, -6.5), (6.0, -6.5), (6.0, 3.0)]); line(&[(-1.7, -0.5), (-1.7, 4.0)]); }
        Icon::Mail => { rect(-6.5, -4.5, 13.0, 9.5, 1.5); line(&[(-6.5, -4.0), (0.0, 1.2), (6.5, -4.0)]); }
        Icon::Mic => { rect(-2.5, -6.5, 5.0, 8.5, 2.5); path(arc(c, s, 0.0, 0.0, 5.0, 180.0, 0.0)); line(&[(0.0, 5.0), (0.0, 7.0)]); }
        Icon::ShowFolder => { poly(&[(-6.5, -4.0), (-2.0, -4.0), (0.0, -2.0), (6.5, -2.0), (6.5, 5.0), (-6.5, 5.0)]); dot(0.0, 1.5, 1.5); }
        Icon::Exit => { line(&[(-1.0, -6.0), (-6.0, -6.0), (-6.0, 6.0), (-1.0, 6.0)]); line(&[(-2.0, 0.0), (6.0, 0.0)]); line(&[(3.0, -3.0), (6.0, 0.0), (3.0, 3.0)]); }
        Icon::Refresh => { path(arc(c, s, 0.0, 0.0, 6.2, 32.5, 346.0)); line(&[(6.5, -6.0), (6.0, -1.5), (1.8, -2.5)]); }
        Icon::Filter => poly(&[(-6.0, -5.0), (6.0, -5.0), (1.5, 0.0), (1.5, 6.0), (-1.5, 4.0), (-1.5, 0.0)]),
        Icon::Info => { ring(0.0, 0.0, 6.5); dot(0.0, -3.0, 1.0); line(&[(0.0, -0.5), (0.0, 4.0)]); }
        Icon::Bug => { poly(&[(-3.0, -2.0), (3.0, -2.0), (3.0, 3.0), (0.0, 6.0), (-3.0, 3.0)]); line(&[(-6.0, 0.0), (-3.0, 0.5)]); line(&[(6.0, 0.0), (3.0, 0.5)]); line(&[(-1.5, -2.0), (-3.0, -5.0)]); line(&[(1.5, -2.0), (3.0, -5.0)]); }
        Icon::Gear => {
            ring(0.0, 0.0, 2.2); ring(0.0, 0.0, 5.0);
            for k in 0..8 { let a = k as f32 * PI / 4.0; line(&[(5.0 * a.cos(), 5.0 * a.sin()), (7.2 * a.cos(), 7.2 * a.sin())]); }
        }
        Icon::Screen => { rect(-6.5, -5.0, 13.0, 9.0, 1.5); line(&[(0.0, 4.0), (0.0, 7.0)]); line(&[(-3.0, 7.0), (3.0, 7.0)]); }
        Icon::Sun => {
            ring(0.0, 0.0, 3.0);
            for k in 0..8 { let a = k as f32 * PI / 4.0; line(&[(4.8 * a.cos(), 4.8 * a.sin()), (6.8 * a.cos(), 6.8 * a.sin())]); }
        }
        Icon::Moon => {
            let mut m = arc(c, s, 0.0, 0.0, 6.0, 50.0, 310.0);
            m.extend(quad(c, s, (3.9, -4.6), (0.5, 0.0), (3.9, 4.6)));
            path(m);
        }
        Icon::History => { path(arc(c, s, 0.0, 0.0, 6.2, 20.0, 330.0)); line(&[(0.0, -3.0), (0.0, 0.0), (2.5, 1.5)]); }
    }
}

/// Pastille ronde avec son icône ; `disabled` l'éclaircit.
pub fn disc(p: &egui::Painter, c: Pos2, r: f32, icon: Icon, kind: Kind, enabled: bool) {
    let (mut back, mut line) = (kind.disc(p.ctx().style().visuals.dark_mode), SKY);
    if !enabled { back = back.gamma_multiply(0.45); line = line.gamma_multiply(0.6); }
    p.circle_filled(c, r, back);
    draw(p, c, r / 12.0, icon, line);
}

/// Espaces laissés devant le texte d'un bouton pour y loger la pastille.
pub const LEAD_MENU: &str = "      ";
