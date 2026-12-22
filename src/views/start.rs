//! Avant l'analyse, la fenêtre est le disque. Pendant, le balai le parcourt pour de vrai.

use std::sync::atomic::Ordering::Relaxed;

use balai_core::human;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Ui, pos2, vec2};
use egui_phosphor::fill as icon;

use super::{FOOT, count, inside};
use crate::app::App;
use crate::motion::{self, glide};
use crate::theme::*;
use crate::widgets::*;

const DARK: Color32 = Color32::from_rgb(0x3b, 0x40, 0x43);
const STEPS: [&str; 4] = ["Je mesure tous les dossiers", "Je cherche les copies exactes", "Je cherche les archives déjà extraites", "Je pèse les caches"];

/// Écrit d'une couleur à gauche de `edge` et d'une autre à droite, même à cheval sur les deux.
pub(super) fn two_tone(ui: &Ui, area: Rect, edge: f32, colors: [Color32; 2], at: Pos2, s: &str, font: FontId) {
    for (clip, color) in halves(area, edge, colors) {
        ui.painter().with_clip_rect(clip).text(at, Align2::LEFT_CENTER, s, font.clone(), color);
    }
}

pub(super) fn halves(area: Rect, edge: f32, colors: [Color32; 2]) -> [(Rect, Color32); 2] {
    let a = Rect::from_min_max(area.min, pos2(edge, area.bottom()));
    let b = Rect::from_min_max(pos2(edge, area.top()), area.max);
    [(a, colors[0]), (b, colors[1])]
}

/// Où se tient le balai : posé près du bord avant l'analyse, puis sur la ligne de front.
fn stand(area: Rect) -> (f32, f32) {
    (area.bottom() - 34.0, (area.height() * 0.5).clamp(120.0, 420.0))
}

/// Le balai, sur la ligne de front, et la poussière qu'il pousse.
fn sweeper(ui: &Ui, area: Rect, edge: f32) {
    let time = if motion::enabled() { ui.input(|i| i.time) as f32 } else { 0.0 };
    let beat = (time * 5.0).sin();
    let p = ui.painter().with_clip_rect(area);
    let (ground, tall) = stand(area);
    for n in 0..46 {
        let r = |k: f32| ((n as f32 + 1.3) * k).sin().abs().fract();
        // Le tas : plus haut près du balai, et il frémit à chaque coup.
        let far = r(12.9) * r(7.1);
        let at = pos2(edge + tall * 0.3 + far * 210.0 + beat * 7.0 * (1.0 - far), ground - r(39.4) * 54.0 * (1.0 - far) - 2.0);
        p.rect_filled(Rect::from_center_size(at, egui::Vec2::splat(3.0 + 6.0 * r(4.7))), 0.0, GREY.lerp_to_gamma(SNOW, r(3.3)));
    }
    // Le manche penche vers l'arrière et suit le mouvement.
    for (clip, color) in halves(area, edge, [ON, SNOW]) {
        broom(&ui.painter().with_clip_rect(clip), pos2(edge + beat * 9.0, ground), tall, -0.16 - beat * 0.09, color);
    }
    ui.ctx().request_repaint();
}

impl App {
    pub(super) fn start_screen(&mut self, ui: &mut Ui, area: Rect) {
        let foot = Rect::from_min_max(pos2(area.left(), area.bottom() - FOOT), area.max);
        let full = glide(ui, "disque", Rect::from_min_max(area.min, pos2(area.right(), foot.top())), 0.5);
        ui.painter().rect_filled(foot, 0.0, pal().side);
        let buttons = |ui: &mut Ui, f: &mut dyn FnMut(&mut Ui)| {
            let zone = Rect::from_min_max(pos2(foot.center().x, foot.center().y - 21.0), pos2(foot.right() - 20.0, foot.bottom()));
            inside(ui, zone, |ui| ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| f(ui)));
        };
        let y = foot.center().y;
        if self.job.is_some() {
            self.sweep(ui, full);
            let n = (self.progress.step.load(Relaxed) as usize).min(3);
            left(ui, pos2(foot.left() + 20.0, y), &format!("{}…", STEPS[n]), strong(16.0), pal().ink);
            let x = foot.left() + 34.0 + width_of(ui, &format!("{}…", STEPS[n]), strong(16.0));
            left(ui, pos2(x, y), &format!("étape {} sur 4", n + 1), text(14.0), pal().muted);
            let progress = self.progress.clone();
            return buttons(ui, &mut |ui| {
                if secondary(ui, "", "Arrêter").clicked() {
                    progress.stop.store(true, Relaxed);
                }
            });
        }
        self.choose(ui, full);
        let ready = self.drives.iter().any(|d| d.1);
        let about = if ready { "Regarder ne supprime rien. Ça prend moins d'une minute." } else { "Coche au moins un disque." };
        left(ui, pos2(foot.left() + 20.0, y), about, text(15.0), pal().ink);
        let mut go = false;
        buttons(ui, &mut |ui| go = ready && primary(ui, icon::MAGNIFYING_GLASS, "Analyser").clicked());
        if go {
            self.analyse(ui.ctx());
        }
    }

    /// Un étage par disque : le plein, le vide.
    fn choose(&mut self, ui: &Ui, area: Rect) {
        let n = self.drives.len().max(1) as f32;
        let several = self.drives.len() > 1;
        for (k, (d, on)) in self.drives.iter_mut().enumerate() {
            let h = area.height() / n;
            let rect = Rect::from_min_size(pos2(area.left(), area.top() + h * k as f32), vec2(area.width(), h - 2.0));
            let letter = d.root.display().to_string();
            let letter = letter.trim_end_matches('\\');
            let edge = rect.left() + rect.width() * (d.used() as f32 / d.total.max(1) as f32);
            let full = Rect::from_min_max(rect.min, pos2(edge, rect.bottom()));
            let mut x = rect.left() + 20.0;
            let r = several.then(|| check(ui, rect, *on, true, &format!("{} ({letter})", if d.label.is_empty() { "Disque" } else { &d.label })));
            let seen = r.as_ref().map_or(1.0, |r| motion::toward(ui, r.id.with("choisi"), *on));
            ui.painter().rect_filled(rect, 0.0, pal().void.lerp_to_gamma(pal().bg, 1.0 - seen));
            ui.painter().rect_filled(full, 0.0, pal().line.lerp_to_gamma(DARK, seen));
            let two = [SNOW.lerp_to_gamma(pal().ink, 1.0 - seen), pal().ink];
            // Ce qui tient dépend de la hauteur de l'étage.
            let big = (h * 0.3).clamp(26.0, 120.0);
            let mid = rect.top() + (h * 0.24).max(big * 0.6).min(h / 2.0 - 10.0);
            if let Some(r) = r {
                let b = pos2(x + 10.0, mid);
                ui.painter().rect_filled(Rect::from_center_size(b, vec2(20.0, 20.0)), 0.0, pal().hover);
                tickbox(ui, b, *on, true, &r);
                x += 40.0;
                if r.clicked() {
                    *on = !*on;
                }
            } else {
                let (ground, tall) = stand(rect);
                broom(&ui.painter().with_clip_rect(rect), pos2(rect.left() + tall * 0.42, ground), tall, -0.16, SNOW);
            }
            let used = human(d.used());
            two_tone(ui, rect, edge, two, pos2(x - 3.0, mid), &used, title(big));
            let label = if d.label.is_empty() { format!("occupés sur {letter}") } else { format!("occupés sur {letter} ({})", d.label) };
            two_tone(ui, rect, edge, two, pos2(x, mid + big * 0.62 + 10.0), &label, text(18.0));
            // Le vide, à droite, si le texte ne l'a pas déjà rempli.
            let free = human(d.free);
            let at = (edge + 10.0).max(x + width_of(ui, &used, title(big)).max(width_of(ui, &label, text(18.0))) + 30.0);
            if rect.right() - at > width_of(ui, &free, strong(17.0)) {
                left(ui, pos2(at, mid), &free, strong(17.0), pal().ink);
                left(ui, pos2(at, mid + 23.0), "libres", text(15.0), pal().ink);
            }
        }
    }

    fn sweep(&self, ui: &Ui, area: Rect) {
        let (files, bytes) = (self.progress.files.load(Relaxed), self.progress.bytes.load(Relaxed));
        let (total, free) = self.space();
        let used = (total - free).max(1);
        // La mesure donne une vraie proportion ; les étapes suivantes sont courtes.
        let part = match self.progress.step.load(Relaxed) {
            0 => (bytes as f32 / used as f32).min(1.0) * 0.86,
            n => 0.86 + 0.04 * n as f32,
        };
        let part = ui.ctx().animate_value_with_time(egui::Id::unique("front"), part, 0.5);
        let right_ = area.left() + area.width() * (used as f32 / total.max(1) as f32);
        let edge = area.left() + (right_ - area.left()) * part;
        ui.painter().rect_filled(area, 0.0, pal().void);
        let full = Rect::from_min_max(area.min, pos2(right_, area.bottom()));
        ui.painter().rect_filled(full, 0.0, DARK);
        ui.painter().rect_filled(Rect::from_min_max(area.min, pos2(edge, area.bottom())), 0.0, YELLOW);
        ui.painter().vline(edge, area.y_range(), Stroke::new(2.0, ON));
        sweeper(ui, full, edge);
        let big = (area.height() * 0.22).clamp(60.0, 120.0);
        let y = area.top() + area.height() * 0.24;
        two_tone(ui, full, edge, [ON, SNOW], pos2(area.left() + 17.0, y), &human(bytes), title(big));
        two_tone(ui, full, edge, [ON, SNOW], pos2(area.left() + 20.0, y + big * 0.72), &format!("{} fichiers vus", count(files)), text(18.0));
    }
}
