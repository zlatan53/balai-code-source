//! La carte du disque : chaque dossier est un bloc, sa surface est son poids.

use balai_core::human;
use balai_core::scan::NONE;
use eframe::egui::{Align2, Color32, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use egui_phosphor::fill as icon;

use super::{count, inside};
use crate::app::{App, Results, plural};
use crate::motion::{self, appear, ease};
use crate::theme::*;
use crate::widgets::*;
use crate::{system, treemap};

struct Block {
    /// Rien : un fichier, ou le reste. On n'entre pas dedans.
    dir: Option<u32>,
    name: String,
    size: u64,
    files: u64,
    color: Color32,
    icon: &'static str,
}

/// Le contenu d'un dossier (ou la liste des disques), du plus gros au plus petit.
fn blocks(r: &Results, at: Option<u32>) -> Vec<Block> {
    let t = &r.tree;
    let grey = (GREY, icon::DOTS_THREE);
    // Dans un jeu ou une appli, tout prend la couleur du dossier jugé.
    let inherited = std::iter::successors(at, |&d| Some(t.dir(d).parent).filter(|&p| p != NONE)).find_map(|d| r.cats.get(&d));
    let folder = |d: u32, name: String| {
        let color = r.cats.get(&d).or(inherited).map_or(grey.0, |&c| cat(c).0);
        Block { dir: Some(d), name, size: t.dir(d).size, files: t.dir(d).files, color, icon: icon::FOLDER }
    };
    let Some(at) = at else {
        return t.roots.iter().map(|&d| Block { icon: icon::HARD_DRIVE, ..folder(d, t.path(d).display().to_string()) }).collect();
    };
    let mut out: Vec<Block> = t.children(at).map(|c| folder(c, t.dir(c).name.to_string_lossy().into_owned())).collect();
    for f in t.files_in(at) {
        let known = r.items.iter().find(|i| i.node == balai_core::advice::Node::File(f)).map(|i| &i.cat).or(inherited);
        let (color, icon, _) = known.map_or((grey.0, icon::FILE, ""), |&c| cat(c));
        let file = &t.files[f];
        out.push(Block { dir: None, name: file.name.to_string_lossy().into_owned(), size: file.size, files: 1, color, icon });
    }
    let (size, files) = out.iter().fold((0, 0), |a, b| (a.0 + b.size, a.1 + b.files));
    let d = t.dir(at);
    out.push(Block {
        dir: None,
        name: "Petits fichiers d'ici".into(),
        size: d.size.saturating_sub(size),
        files: d.files.saturating_sub(files),
        color: grey.0,
        icon: grey.1,
    });
    out.retain(|b| b.size > 0);
    out.sort_by_key(|b| std::cmp::Reverse(b.size));
    out
}

impl App {
    fn enter_dir(&mut self, at: Option<u32>, from: Option<Rect>) {
        self.at = at;
        self.zoom = from;
    }

    pub(super) fn map_tab(&mut self, ui: &mut Ui, area: Rect, r: &Results) {
        // Un seul disque : on y entre directement.
        if self.at.is_none() && r.tree.roots.len() == 1 {
            self.at = Some(r.tree.roots[0]);
        }
        self.trail(ui, r, Rect::from_min_size(area.min + vec2(20.0, 8.0), vec2(area.width() - 30.0, 34.0)));
        let all = blocks(r, self.at);
        let side = 290.0;
        let map = Rect::from_min_max(pos2(area.left(), area.top() + 50.0), pos2(area.right() - side, area.bottom()));
        let list = Rect::from_min_max(pos2(map.right() + 2.0, map.top()), area.max);
        let mut go = None;
        let over = self.draw_map(ui, r, &all, map, &mut go);
        inside(ui, list, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ScrollArea::vertical().id_salt(self.at).auto_shrink(false).show_rows(ui, 44.0, all.len(), |ui, range| {
                for n in range {
                    let b = &all[n];
                    let (rect, _) = ui.allocate_exact_size(vec2(side - 2.0, 44.0), Sense::hover());
                    let mut hot = if over == Some(n) { 1.0 } else { 0.0 };
                    if let Some(d) = b.dir {
                        let q = hit(ui, rect, ("ouvrir", n), &format!("Ouvrir {}", b.name));
                        hot = motion::hover(ui, &q).max(hot);
                        if q.clicked() {
                            go = Some((d, map.shrink(map.width() * 0.2)));
                        }
                    }
                    ui.painter().rect_filled(rect, 0.0, pal().row.lerp_to_gamma(pal().hover, hot));
                    let y = rect.center().y;
                    ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(44.0, 44.0)), 0.0, b.color);
                    glyph(ui, pos2(rect.left() + 22.0, y), 18.0, b.icon, ON);
                    line(ui, pos2(rect.left() + 56.0, y), side - 150.0, &b.name, text(14.5), pal().ink);
                    right(ui, pos2(rect.right() - 14.0, y), &human(b.size), title(16.0), pal().ink);
                }
            });
        });
        if let Some((d, from)) = go {
            self.enter_dir(Some(d), Some(from));
        }
    }

    /// Le chemin, cliquable à chaque étage.
    fn trail(&mut self, ui: &mut Ui, r: &Results, rect: Rect) {
        let t = &r.tree;
        let mut path: Vec<u32> = std::iter::successors(self.at, |&d| Some(t.dir(d).parent).filter(|&p| p != NONE)).collect();
        path.reverse();
        let mut x = rect.left();
        let y = rect.center().y;
        let up = path.len().checked_sub(2).map(|n| path[n]);
        if path.len() > 1 || (r.tree.roots.len() > 1 && self.at.is_some()) {
            if icon_button(ui, pos2(x + 16.0, y), icon::ARROW_LEFT, "remonter", "Remonter d'un dossier") {
                return self.enter_dir(up, None);
            }
            x += 40.0;
        }
        let mut go = None;
        if r.tree.roots.len() > 1 {
            let w = width_of(ui, "Disques", strong(15.0));
            let q = hit(ui, Rect::from_min_size(pos2(x, rect.top()), vec2(w, 34.0)), "disques", "Disques");
            ui.painter().text(pos2(x, y), Align2::LEFT_CENTER, "Disques", strong(15.0), if q.hovered() { pal().ink } else { pal().faint });
            if q.clicked() {
                go = Some(None);
            }
            x += w + 24.0;
        }
        // Un chemin très profond : on garde la fin.
        let first = path.len().saturating_sub(5);
        for (n, &d) in path.iter().enumerate().skip(first) {
            if n > first || r.tree.roots.len() > 1 {
                glyph(ui, pos2(x - 12.0, y), 11.0, icon::CARET_RIGHT, pal().faint);
            }
            let name: String = t.dir(d).name.to_string_lossy().chars().take(34).collect();
            let w = width_of(ui, &name, strong(15.0));
            let last = Some(d) == self.at;
            let q = hit(ui, Rect::from_min_size(pos2(x, rect.top()), vec2(w, 34.0)), ("chemin", d), &name);
            ui.painter().text(pos2(x, y), Align2::LEFT_CENTER, &name, strong(15.0), if last || q.hovered() { pal().ink } else { pal().faint });
            if q.clicked() && !last {
                go = Some(Some(d));
            }
            x += w + 24.0;
        }
        if let Some(d) = self.at {
            let about = format!("{}, {} fichier{}", human(t.dir(d).size), count(t.dir(d).files), plural(t.dir(d).files as usize));
            ui.painter().text(pos2(rect.right() - 40.0, y), Align2::RIGHT_CENTER, about, text(14.0), pal().ink);
            if icon_button(ui, pos2(rect.right() - 16.0, y), icon::FOLDER_OPEN, "explorateur", "Ouvrir dans l'Explorateur")
                && let Err(e) = system::reveal(&t.path(d))
            {
                self.fail(e.to_string());
            }
        }
        if let Some(at) = go {
            self.enter_dir(at, None);
        }
    }

    /// Dessine les blocs. Renvoie celui qui est sous la souris.
    fn draw_map(&mut self, ui: &mut Ui, r: &Results, all: &[Block], map: Rect, go: &mut Option<(u32, Rect)>) -> Option<usize> {
        let t = ease(appear(ui, "carte", self.at, 0.34));
        // On entre dans un bloc : la carte part de sa place et grandit. On remonte : elle se resserre.
        let from = self.zoom.unwrap_or(map.expand2(map.size() * 0.12));
        let now = motion::between(from, map, t);
        let place = |q: Rect| {
            let k = now.size() / map.size();
            Rect::from_min_size(now.min + (q.min - map.min) * k, q.size() * k)
        };
        // Au-delà, les blocs seraient trop petits pour être vus ou cliqués.
        let n = all.len().min(70);
        let mut sizes: Vec<f64> = all[..n].iter().map(|b| b.size as f64).collect();
        let rest: f64 = all[n..].iter().map(|b| b.size as f64).sum();
        if rest > 0.0 {
            sizes.push(rest.min(*sizes.last().unwrap()));
        }
        let rects = treemap::layout(&sizes, map);
        let p = ui.painter().with_clip_rect(map);
        let mut over = None;
        for (i, (b, q)) in all[..n].iter().zip(&rects).enumerate() {
            let q = place(*q).shrink(1.0);
            if q.width() < 2.0 || q.height() < 2.0 {
                continue;
            }
            let seen = q.intersect(map);
            let mut hot = 0.0;
            if seen.is_positive() {
                let label = format!("{} : {}", b.name, human(b.size));
                let s = match b.dir {
                    Some(d) => {
                        let s = hit(ui, seen, ("bloc", i), &label);
                        if s.clicked() {
                            *go = Some((d, q));
                        }
                        s
                    }
                    None => ui.interact(seen, ui.scope_id().with(("bloc", i)), Sense::hover()),
                };
                hot = motion::hover(ui, &s);
                if s.hovered() {
                    over = Some(i);
                }
                s.on_hover_text(format!("{}\n{}, {} fichier{}", b.name, human(b.size), count(b.files), plural(b.files as usize)));
            }
            p.rect_filled(q, 0.0, b.color.lerp_to_gamma(SNOW, 0.3 * hot));
            // Un aperçu de ce qu'il y a dedans.
            if let Some(d) = b.dir
                && q.width() > 90.0
                && q.height() > 84.0
            {
                let inner = Rect::from_min_max(q.min + vec2(7.0, 46.0), q.max - vec2(7.0, 7.0));
                let subs: Vec<Block> = blocks(r, Some(d)).into_iter().take(24).collect();
                let total: u64 = subs.iter().map(|s| s.size).sum();
                // Ce qui est coupé laisse un vide, pour ne pas mentir sur les proportions.
                let sizes: Vec<f64> = subs.iter().map(|s| s.size as f64).collect();
                let part = (total as f64 / b.size.max(1) as f64) as f32;
                let zone = Rect::from_min_size(inner.min, vec2(inner.width(), inner.height() * part));
                for (s, q) in subs.iter().zip(treemap::layout(&sizes, zone)) {
                    let q = q.shrink(1.0);
                    if q.width() > 2.0 && q.height() > 2.0 {
                        // Un autre ton que le bloc qui les contient : plus clair, ou plus foncé quand tout est sombre ou très clair.
                        let pale = s.color.r() as u16 + s.color.g() as u16 + s.color.b() as u16 > 690;
                        let deep = if pale { 0.1 } else { 0.0 } + 0.2 * pal().dark;
                        p.rect_filled(q, 0.0, if pale || pal().dark > 0.5 { s.color.lerp_to_gamma(ON, deep) } else { s.color.lerp_to_gamma(SNOW, 0.38) });
                        if q.width() > 70.0 && q.height() > 24.0 {
                            line(ui, q.min + vec2(7.0, 13.0), q.width() - 12.0, &s.name, text(13.0), ON);
                        }
                    }
                }
            }
            if hot > 0.0 {
                p.rect_stroke(q, 0.0, Stroke::new(3.0, ON.gamma_multiply(hot)), StrokeKind::Inside);
            }
            if q.width() > 54.0 && q.height() > 26.0 {
                line(ui, q.min + vec2(10.0, 15.0), q.width() - 16.0, &b.name, strong(15.0), ON);
                if q.height() > 44.0 {
                    line(ui, q.min + vec2(10.0, 33.0), q.width() - 16.0, &human(b.size), text(13.5), ON);
                }
            }
        }
        over
    }
}
