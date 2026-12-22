//! Le bilan : ce qu'on peut enlever, à l'échelle. Une barre deux fois plus longue pèse deux fois plus.

use balai_core::human;
use eframe::egui::{Rect, ScrollArea, Sense, Ui, pos2, vec2};
use egui_phosphor::fill as icon;

use super::{Weight, inside};
use crate::app::{App, Results};
use crate::motion::{self, appear, ease};
use crate::theme::*;
use crate::tips::{Go, tips};
use crate::widgets::*;

impl App {
    pub(super) fn home_tab(&mut self, ui: &mut Ui, area: Rect, r: &mut Results) {
        let all = tips(r, self.admin);
        let biggest = all.iter().map(|t| t.size).max().unwrap_or(1).max(1);
        let grow = ease(appear(ui, "barres", 0, 0.6));
        let mut go = None;
        inside(ui, area, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                for safe in [true, false] {
                    let mine: Vec<_> = all.iter().filter(|t| t.safe == safe).collect();
                    let sum = human(mine.iter().map(|t| t.size).sum());
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 66.0), Sense::hover());
                    let y = rect.bottom() - 25.0;
                    left(ui, pos2(rect.left() + 20.0, y), &sum, title(30.0), pal().ink);
                    let x = rect.left() + 32.0 + width_of(ui, &sum, title(30.0));
                    let about = match (safe, mine.is_empty()) {
                        (true, false) => "peuvent partir sans que tu perdes rien",
                        (true, true) => "à nettoyer : c'est déjà propre",
                        (false, _) => "à regarder toi-même, je ne peux pas décider à ta place",
                    };
                    left(ui, pos2(x, y + 2.0), about, text(17.0), pal().ink);
                    for t in mine {
                        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
                        let q = hit(ui, rect, ("conseil", &t.title), &t.title);
                        let hot = motion::hover(ui, &q);
                        ui.painter().rect_filled(rect, 0.0, pal().row.lerp_to_gamma(pal().hover, hot));
                        block(ui, Rect::from_min_size(rect.min, vec2(58.0, 58.0)), t.icon, t.color);
                        let leaving = matches!(t.go, Go::Spot(i) if r.spots[i].ticked);
                        Weight { name: &t.title, note: &t.why, size: t.size, part: t.size as f32 / biggest as f32 * grow, color: t.color, leaving, can: true }
                            .paint(ui, Rect::from_min_max(pos2(rect.left() + 74.0, rect.top()), pos2(rect.right() - 44.0, rect.bottom())));
                        glyph(ui, pos2(rect.right() - 24.0 + 4.0 * hot, rect.center().y), 15.0, icon::CARET_RIGHT, pal().faint.lerp_to_gamma(pal().ink, hot));
                        if q.on_hover_text(&t.why).clicked() {
                            go = Some(t.go);
                        }
                    }
                }
                ui.add_space(30.0);
            });
        });
        if let Some(go) = go {
            self.follow(go, r);
        }
    }
}
