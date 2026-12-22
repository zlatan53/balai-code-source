//! Le nettoyage : une case par endroit.

use balai_core::human;
use eframe::egui::{Rect, ScrollArea, Sense, Ui, pos2, vec2};

use super::{FOOT, Weight, inside};
use crate::app::{App, Confirm, Results, plural};
use crate::motion::{self, appear, ease};
use crate::theme::*;
use crate::widgets::*;

impl App {
    /// Le bas de la page : ce qu'on a choisi, et le bouton.
    pub(super) fn footer(&self, ui: &mut Ui, area: Rect, id: &'static str, about: &str, size: u64, button: Option<(&str, &str)>) -> bool {
        let foot = Rect::from_min_max(pos2(area.left(), area.bottom() - FOOT), area.max);
        let (x, y) = (foot.left() + 20.0, foot.center().y);
        ui.painter().rect_filled(foot, 0.0, pal().side);
        let Some((g, label)) = button else {
            left(ui, pos2(x, y), about, text(15.0), pal().ink);
            return false;
        };
        let n = human(count_up(ui, id, size));
        left(ui, pos2(x, y), &n, title(30.0), pal().ink);
        let x = x + width_of(ui, &n, title(30.0)) + 14.0;
        let w = width_of(ui, label, strong(15.0)) + if g.is_empty() { 40.0 } else { 64.0 };
        line(ui, pos2(x, y + 2.0), foot.right() - w - 40.0 - x, about, text(15.0), pal().ink);
        inside(ui, Rect::from_min_size(pos2(foot.right() - w - 20.0, y - 21.0), vec2(w, 42.0)), |ui| primary(ui, g, label).clicked())
    }

    pub(super) fn clean_tab(&mut self, ui: &mut Ui, area: Rect, r: &mut Results) {
        let list = Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - FOOT));
        let mut admin = false;
        // Du plus gros au plus petit ; ce qui demande des droits à la fin.
        let mut order: Vec<usize> = (0..r.spots.len()).collect();
        let locked = |r: &Results, i: usize| r.spots[i].target.admin && !self.admin;
        order.sort_by_key(|&i| (locked(r, i), std::cmp::Reverse(r.spots[i].size)));
        let biggest = r.spots.iter().map(|s| s.size).max().unwrap_or(0).max(1);
        let grow = ease(appear(ui, "endroits", 0, 0.5));
        inside(ui, list, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.add_space(14.0);
                for i in order {
                    let lock = locked(r, i);
                    let s = &mut r.spots[i];
                    let can = !lock && s.size > 0;
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
                    // Toute la ligne se clique.
                    let q = check(ui, rect, s.ticked, can, s.target.name);
                    if q.clicked() {
                        s.ticked = !s.ticked;
                    }
                    let hot = if can { motion::hover(ui, &q) } else { 0.0 };
                    ui.painter().rect_filled(rect, 0.0, if can { pal().row.lerp_to_gamma(pal().hover, hot) } else { pal().bg });
                    let (color, g) = spot(s.target.id);
                    let y = rect.center().y;
                    tickbox(ui, pos2(rect.left() + 30.0, y), s.ticked, can, &q);
                    block(ui, Rect::from_min_size(pos2(rect.left() + 58.0, rect.top()), vec2(58.0, 58.0)), g, if can { color } else { GREY.lerp_to_gamma(pal().bg, 0.4) });
                    let body = Rect::from_min_max(pos2(rect.left() + 132.0, rect.top()), pos2(rect.right() - 20.0, rect.bottom()));
                    let part = if can { s.size as f32 / biggest as f32 * grow } else { 0.0 };
                    let size = if lock { 0 } else { s.size };
                    let bar = Weight { name: s.target.name, note: s.target.note, size, part, color, leaving: s.ticked, can }.paint(ui, body);
                    if lock {
                        let z = Rect::from_min_size(pos2(bar, y - 17.0), vec2(170.0, 34.0));
                        admin |= small(ui, z, "Mode administrateur", ("droits", i), "Windows demande des droits pour toucher à ceci");
                    } else if !can {
                        left(ui, pos2(bar, y), "rien à enlever", text(14.0), pal().faint);
                    }
                }
                ui.add_space(20.0);
            });
        });
        let n = r.spots.iter().filter(|s| s.ticked).count();
        let total: u64 = r.spots.iter().filter(|s| s.ticked).map(|s| s.size).sum();
        let about = match n {
            0 => "Coche ce que tu veux nettoyer.".into(),
            _ => format!("à effacer dans {n} endroit{}. Il te restera {} libres.", plural(n), human(self.space().1 + total)),
        };
        if self.footer(ui, area, "a nettoyer", &about, total, (n > 0).then_some(("", "Nettoyer"))) {
            self.confirm = Some(Confirm::Clean);
        }
        if admin {
            self.go_admin(ui.ctx());
        }
    }
}
