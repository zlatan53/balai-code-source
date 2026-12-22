//! La progression du nettoyage : le balai traverse le bas de la fenêtre.

use std::sync::atomic::Ordering::Relaxed;

use balai_core::human;
use eframe::egui::{self, Align2, Rect, Stroke, Ui, pos2, vec2};

use super::FOOT;
use super::start::{halves, two_tone};
use crate::app::App;
use crate::motion::{self, appear, ease};
use crate::theme::*;
use crate::widgets::*;

impl App {
    pub(super) fn sweeping(&self, ui: &mut Ui) {
        let Some(c) = &self.cleaning else { return };
        let area = ui.ctx().content_rect();
        let up = ease(appear(ui, "progression", 0, 0.22));
        let foot = Rect::from_min_size(pos2(area.left(), area.bottom() - FOOT * up), vec2(area.width(), FOOT));
        // Au-dessus de la page, qui a parfois son propre bas.
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("progression"));
        ui.scope_builder(egui::UiBuilder::new().layer_id(layer).max_rect(foot), |ui| {
            let part = c.swept as f32 / c.total.max(1) as f32;
            let part = ui.ctx().animate_value_with_time(egui::Id::unique("balayé"), part, 0.3);
            let edge = foot.left() + foot.width() * part;
            let colors = [ON, pal().ink];
            ui.painter().rect_filled(foot, 0.0, pal().side);
            ui.painter().rect_filled(Rect::from_min_max(foot.min, pos2(edge, foot.bottom())), 0.0, YELLOW);
            ui.painter().hline(foot.x_range(), foot.top(), Stroke::new(2.0, pal().ink));

            let y = foot.center().y;
            let percent = format!("{} %", (part * 100.0) as u32);
            two_tone(ui, foot, edge, colors, pos2(foot.left() + 20.0, y), &percent, title(34.0));
            let x = foot.left() + 118.0;
            // Tout est effacé : Balai remesure avant d'annoncer le résultat.
            let name = c.names.get(c.at.load(Relaxed)).copied().unwrap_or("Je vérifie le résultat");
            two_tone(ui, foot, edge, colors, pos2(x, y - 11.0), name, strong(16.0));
            two_tone(ui, foot, edge, colors, pos2(x, y + 12.0), &format!("{} sur {}", human(c.swept), human(c.total)), text(14.0));
            let step = format!("{} sur {}", (c.at.load(Relaxed) + 1).min(c.names.len()), c.names.len());
            if c.names.len() > 1 {
                for (clip, color) in halves(foot, edge, colors) {
                    ui.painter().with_clip_rect(clip).text(pos2(foot.right() - 20.0, y), Align2::RIGHT_CENTER, &step, text(14.0), color);
                }
            }
            let beat = if motion::enabled() { (ui.input(|i| i.time) as f32 * 6.0).sin() } else { 0.0 };
            for (clip, color) in halves(foot, edge, colors) {
                broom(&ui.painter().with_clip_rect(clip), pos2(edge + beat * 4.0, foot.bottom() - 8.0), 58.0, -0.16 - beat * 0.14, color);
            }
        });
        ui.ctx().request_repaint();
    }
}
