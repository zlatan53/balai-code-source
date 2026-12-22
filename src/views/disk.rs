//! Le disque, dessiné sur toute la largeur. Il remplit la fenêtre avant l'analyse, puis se replie
//! en une bande qui reste en haut : un aplat par type, le vide, et en hachuré ce qui va partir.

use balai_core::advice::Cat;
use balai_core::human;
use eframe::egui::{Rect, Sense, Ui, pos2, vec2};
use egui_phosphor::fill as icon;

use super::count;
use crate::app::{App, Results, Tab};
use crate::motion::{self, glide};
use crate::theme::*;
use crate::widgets::*;

impl App {
    /// Octets au total et libres, sur les disques choisis.
    pub(super) fn space(&self) -> (u64, u64) {
        self.drives.iter().filter(|d| d.1).fold((0, 0), |a, d| (a.0 + d.0.total, a.1 + d.0.free))
    }

    /// Tout ce qui est coché, dans Nettoyage et dans Gros fichiers.
    pub(super) fn leaving(&self, r: &Results) -> u64 {
        let spots: u64 = r.spots.iter().filter(|s| s.ticked).map(|s| s.size).sum();
        spots + self.picked.iter().map(|&i| r.items[i].size).sum::<u64>()
    }

    pub(super) fn band(&mut self, ui: &Ui, r: &Results, target: Rect) {
        let area = glide(ui, "disque", target, 0.5);
        let (total, free) = self.space();
        let mut sums: Vec<(Option<Cat>, u64, usize)> = Vec::new();
        for i in &r.items {
            match sums.iter_mut().find(|s| s.0 == Some(i.cat)) {
                Some(s) => (s.1, s.2) = (s.1 + i.size, s.2 + 1),
                None => sums.push((Some(i.cat), i.size, 1)),
            }
        }
        sums.sort_by_key(|s| std::cmp::Reverse(s.1));
        let listed: u64 = sums.iter().map(|s| s.1).sum();
        sums.push((None, (total - free).saturating_sub(listed), 0));

        ui.painter().rect_filled(area, 0.0, pal().void);
        let wide = |size: u64| area.width() * (size as f64 / total.max(1) as f64) as f32;
        let y = area.center().y;
        let mut x = area.left();
        for (n, (c, size, items)) in sums.into_iter().enumerate() {
            let w = wide(size);
            let seg = Rect::from_min_size(pos2(x, area.top()), vec2((w - 1.0).max(0.0), area.height()));
            x += w;
            if w < 2.0 {
                continue;
            }
            let (color, g, name) = c.map_or((GREY, icon::DOTS_THREE, "Petits fichiers"), cat);
            let other = self.tab == Tab::Files && self.cat.is_some() && self.cat != c;
            let label = format!("{name} : {}", human(size));
            let q = ui.interact(seg, ui.scope_id().with(("bande", n)), if c.is_some() { Sense::click() } else { Sense::hover() });
            let dim = motion::toward(ui, q.id.with("eteint"), other);
            let hot = if c.is_some() { motion::hover(ui, &q) } else { 0.0 };
            ui.painter().rect_filled(seg, 0.0, color.lerp_to_gamma(pal().bg, 0.65 * dim).lerp_to_gamma(SNOW, 0.35 * hot));
            let ink = ON.lerp_to_gamma(pal().ink, dim).gamma_multiply(1.0 - 0.45 * dim);
            let weight = human(size);
            let fits = |s: &str, f| w > 46.0 + width_of(ui, s, f);
            if fits(name, strong(14.0)) && fits(&weight, text(13.0)) {
                glyph(ui, pos2(seg.left() + 20.0, y), 20.0, g, ink);
                left(ui, pos2(seg.left() + 38.0, y - 9.0), name, strong(14.0), ink);
                left(ui, pos2(seg.left() + 38.0, y + 9.0), &weight, text(13.0), ink);
            } else if fits(&weight, text(13.0)) {
                glyph(ui, pos2(seg.left() + 20.0, y), 20.0, g, ink);
                left(ui, pos2(seg.left() + 38.0, y), &weight, text(13.0), ink);
            } else if w > 24.0 {
                glyph(ui, seg.center(), 18.0, g, ink);
            }
            let about = if items > 0 { format!("{label}\n{} éléments de plus de 50 Mo. Clique pour les voir.", count(items as u64)) } else { label };
            if q.on_hover_text(about).clicked() {
                // Un second clic rend tous les types.
                self.cat = if self.tab == Tab::Files && self.cat == c { None } else { c };
                (self.tab, self.filter) = (Tab::Files, None);
                self.search.clear();
            }
        }
        // Ce qui va partir rejoint le vide.
        let leaving = wide(count_up(ui, "part", self.leaving(r)));
        let swept = self.cleaning.as_ref().map_or(0.0, |c| wide(c.swept).min(leaving));
        let from = (x - leaving).max(area.left());
        if leaving > 0.5 {
            hatch(ui, Rect::from_min_max(pos2(from, area.top()), pos2(x - swept, area.bottom())));
            ui.painter().rect_filled(Rect::from_min_max(pos2(x - swept, area.top()), pos2(x, area.bottom())), 0.0, pal().void);
        }
        if area.right() - x > 62.0 {
            left(ui, pos2(x + 10.0, y - 9.0), &human(free), strong(14.0), pal().ink);
            left(ui, pos2(x + 10.0, y + 9.0), "libres", text(13.0), pal().ink);
        }
        ui.painter().hline(area.x_range(), area.bottom(), eframe::egui::Stroke::new(2.0, pal().ink));
    }
}
