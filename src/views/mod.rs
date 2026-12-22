//! Les écrans, et ce qui les entoure : l'en-tête, le disque, les messages.

mod clean;
mod disk;
mod files;
mod home;
mod map;
pub mod setup;
mod start;
mod sweep;
#[cfg(test)]
pub use files::select;

use std::time::Duration;

use balai_core::human;
use eframe::egui::{self, Align2, CentralPanel, Color32, Frame, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use egui_phosphor::fill as icon;

use crate::app::{App, Confirm, Results, Tab, plural};
use crate::motion::{self, appear, ease, glide, toward};
use crate::theme::*;
use crate::widgets::*;
use crate::{system, titlebar};

const BAR: f32 = 46.0;
/// Hauteur du disque, une fois replié.
const BAND: f32 = 58.0;
/// Hauteur du bas de page.
const FOOT: f32 = 74.0;

pub fn count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out
}

/// Un nom, une explication, et une barre dont la longueur est le poids.
struct Weight<'a> {
    name: &'a str,
    note: &'a str,
    size: u64,
    /// De 0 à 1, par rapport au plus lourd de la page.
    part: f32,
    color: Color32,
    leaving: bool,
    can: bool,
}

impl Weight<'_> {
    /// Renvoie où commencent les barres.
    fn paint(self, ui: &Ui, rect: Rect) -> f32 {
        let y = rect.center().y;
        let ink = if self.can { pal().ink } else { pal().faint };
        let room = (rect.width() * 0.45).min(480.0);
        line(ui, pos2(rect.left(), y - 10.0), room, self.name, strong(16.0), ink);
        line(ui, pos2(rect.left(), y + 11.0), room, self.note, text(13.0), if self.can { pal().muted } else { pal().faint });
        let x = rect.left() + room + 24.0;
        if self.size > 0 {
            let w = ((rect.right() - 84.0 - x) * self.part).max(3.0);
            let bar = Rect::from_min_size(pos2(x, y - 13.0), vec2(w, 26.0));
            match self.leaving {
                true => hatch(ui, bar),
                false => drop(ui.painter().rect_filled(bar, 0.0, self.color)),
            }
            left(ui, pos2(bar.right() + 10.0, y), &human(self.size), title(19.0), ink);
        }
        x
    }
}

/// Les trois boutons de fenêtre, comme ceux de Windows 11.
fn captions(ui: &mut Ui, mut zones: Vec<Rect>) {
    if !titlebar::active() {
        return;
    }
    let area = ui.ctx().content_rect();
    let p = ui.painter().clone();
    for (n, label) in ["Fermer la fenêtre", "Agrandir", "Réduire"].into_iter().enumerate() {
        // L'installateur ne s'agrandit pas.
        if n > 0 && titlebar::fixed_size() {
            continue;
        }
        let min = pos2(area.right() - 46.0 * (n + 1) as f32, area.top());
        let rect = Rect::from_min_size(min, vec2(46.0, BAR));
        let r = ui.interact(rect, ui.scope_id().with(label), Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        zones.push(rect);
        let hot = r.hovered();
        if hot {
            p.rect_filled(rect, 0.0, if n == 0 { Color32::from_rgb(0xc4, 0x2b, 0x1c) } else { pal().hover });
        }
        // Alignés sur les pixels pour rester nets.
        let k = ui.ctx().pixels_per_point();
        let snap = |v: f32| (v * k).round() / k + 0.5 / k;
        let c = pos2(snap(rect.center().x), snap(rect.center().y));
        let (s, h) = (Stroke::new(1.0, if hot && n == 0 { SNOW } else { pal().ink }), 5.0);
        match n {
            0 => {
                p.line_segment([c - vec2(h, h), c + vec2(h, h)], s);
                p.line_segment([c + vec2(-h, h), c + vec2(h, -h)], s);
            }
            1 if titlebar::is_maximized() => {
                p.rect_stroke(Rect::from_min_size(c + vec2(-h, 2.0 - h), vec2(8.0, 8.0)), 1.0, s, StrokeKind::Middle);
                p.line(vec![c + vec2(2.0 - h, -h), c + vec2(h, -h), c + vec2(h, h - 2.0)], s);
            }
            1 => drop(p.rect_stroke(Rect::from_center_size(c, vec2(2.0 * h, 2.0 * h)), 1.0, s, StrokeKind::Middle)),
            _ => drop(p.line_segment([c - vec2(h, 0.0), c + vec2(h, 0.0)], s)),
        }
        if r.clicked() {
            match n {
                0 => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                1 => titlebar::toggle_maximize(),
                _ => titlebar::minimize(),
            }
        }
    }
    let k = ui.ctx().pixels_per_point();
    let zones = zones.iter().map(|r| [r.min.x * k, r.min.y * k, r.max.x * k, r.max.y * k].map(|v| v.round() as i32));
    titlebar::set_zones((BAR * k) as i32, zones.collect());
}

/// Un enfant de `ui` limité à `rect`.
fn inside<R>(ui: &mut Ui, rect: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().max_rect(rect), f).inner
}

impl App {
    pub fn show(&mut self, ui: &mut Ui) {
        crate::theme::follow(ui.ctx(), self.dark);
        if let Some(c) = &mut self.cleaning {
            c.look();
        }
        if self.job.is_some() && self.results.is_some() {
            ui.disable();
        }
        // Sortis de `self` le temps de dessiner, pour emprunter les deux séparément.
        let mut results = self.results.take();
        let mut zones = Vec::new();
        let mut again = false;
        CentralPanel::default().frame(Frame::new().fill(pal().bg)).show(ui, |ui| {
            let area = ui.max_rect();
            again = self.header(ui, results.as_deref(), &mut zones);
            let below = Rect::from_min_max(pos2(area.left(), area.top() + BAR), area.max);
            let Some(r) = &mut results else { return self.start_screen(ui, below) };
            let band = Rect::from_min_size(below.min, vec2(below.width(), BAND));
            let page = Rect::from_min_max(band.left_bottom(), below.max);
            match self.tab {
                Tab::Home => self.home_tab(ui, page, r),
                Tab::Clean => self.clean_tab(ui, page, r),
                Tab::Files => self.files_tab(ui, page, r),
                Tab::Map => self.map_tab(ui, page, r),
            }
            // Par-dessus la page : il s'y replie à la fin de l'analyse.
            self.band(ui, r, band);
        });
        let sure = results.as_ref().and_then(|r| self.confirm_window(ui, r));
        self.toast(ui, results.is_some());
        self.sweeping(ui);
        captions(ui, zones);
        if !again {
            self.results = results;
        }
        match sure {
            Some(Confirm::Clean) => self.clean_ticked(ui.ctx()),
            Some(Confirm::Trash) => self.trash_picked(ui.ctx()),
            Some(Confirm::Hibernation) => self.hibernation_off(ui.ctx()),
            None => {}
        }
    }

    /// Le nom, les pages, et de quoi recommencer. Vrai si on demande une nouvelle analyse.
    fn header(&mut self, ui: &mut Ui, r: Option<&Results>, zones: &mut Vec<Rect>) -> bool {
        let area = Rect::from_min_size(ui.max_rect().min, vec2(ui.max_rect().width(), BAR));
        let y = area.center().y;
        broom(ui.painter(), pos2(area.left() + 27.0, y + 14.0), 29.0, 0.3, pal().ink);
        left(ui, pos2(area.left() + 48.0, y), "Balai", title(22.0), pal().ink);
        let mut end = area.right() - if titlebar::active() { 3.0 * 46.0 + 24.0 } else { 24.0 };
        let mut button = |ui: &Ui, g, label: &str| {
            zones.push(Rect::from_center_size(pos2(end, y), vec2(34.0, 34.0)));
            end -= 38.0;
            icon_button(ui, pos2(end + 38.0, y), g, label, label)
        };
        let (g, label) = if self.dark { (icon::SUN, "Mode clair") } else { (icon::MOON, "Mode sombre") };
        if button(ui, g, label) {
            self.dark = !self.dark;
            #[cfg(not(test))]
            system::remember_dark(self.dark);
        }
        let Some(r) = r else { return false };
        let again = button(ui, icon::ARROW_CLOCKWISE, "Nouvelle analyse");
        if !self.admin && r.denied > 0 {
            let label = format!("Passer en administrateur : Windows cache {} dossiers à Balai", count(r.denied));
            if button(ui, icon::SHIELD_CHECK, &label) {
                self.go_admin(ui.ctx());
            }
        }
        let mut x = area.left() + 128.0;
        let tabs = [(Tab::Home, "Bilan"), (Tab::Clean, "Nettoyage"), (Tab::Files, "Gros fichiers"), (Tab::Map, "Carte du disque")].map(|(t, name)| {
            let rect = Rect::from_min_size(pos2(x, area.top()), vec2(width_of(ui, name, strong(15.0)) + 32.0, BAR));
            x = rect.right();
            (t, name, rect)
        });
        let here = tabs.iter().find(|t| t.0 == self.tab).map_or(area, |t| t.2);
        ui.painter().rect_filled(glide(ui, "page", here, 0.2), 0.0, pal().ink);
        for (t, name, rect) in tabs {
            let q = hit(ui, rect, name, name);
            let sel = toward(ui, q.id.with("ici"), t == self.tab);
            let hot = motion::hover(ui, &q) * (1.0 - sel);
            ui.painter().rect_filled(rect, 0.0, pal().hover.gamma_multiply(hot));
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, name, strong(15.0), pal().ink.lerp_to_gamma(pal().paper, sel));
            zones.push(rect);
            if q.clicked() {
                self.tab = t;
                self.zoom = None;
            }
        }
        again
    }

    fn go_admin(&mut self, ctx: &egui::Context) {
        if system::restart_as_admin() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            self.fail("Balai n'a pas pu être relancé en administrateur.");
        }
    }

    /// Le message du moment, qui monte du bas de la fenêtre.
    fn toast(&mut self, ui: &Ui, results: bool) {
        let area = ui.ctx().content_rect();
        let working = self.job.as_ref().filter(|_| results && self.cleaning.is_none()).map(|j| j.0);
        let (text_, g, fill, key) = match (&working, &self.toast) {
            (Some(w), _) => (w.to_string(), icon::HOURGLASS, YELLOW, None),
            (None, Some((t, true, at))) => (t.clone(), icon::WARNING, RED, Some(*at)),
            (None, Some((t, false, at))) => (t.clone(), icon::CHECK, YELLOW, Some(*at)),
            _ => return,
        };
        let on = if fill == RED { SNOW } else { ON };
        let t = ease(appear(ui, "message", key, 0.22));
        let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("message")));
        let words = p.layout(text_, text(15.0), on, area.width() - 90.0);
        // Une bande sur toute la largeur, qui monte de derrière le bas de page quand il y en a un.
        let h = words.size().y + 26.0;
        let floor = area.bottom() - if results && matches!(self.tab, Tab::Home | Tab::Map) { 0.0 } else { FOOT };
        let rect = Rect::from_min_max(pos2(area.left(), floor - h * t), pos2(area.right(), floor));
        let p = p.with_clip_rect(rect);
        p.rect_filled(rect, 0.0, fill);
        p.text(pos2(rect.left() + 30.0, rect.top() + h / 2.0), Align2::CENTER_CENTER, g, icons(19.0), on);
        p.galley(pos2(rect.left() + 50.0, rect.top() + (h - words.size().y) / 2.0), words, on);
        if working.is_some() {
            ui.ctx().request_repaint();
            return;
        }
        let Some((_, error, at)) = &self.toast else { return };
        let clicked = ui.input(|i| i.pointer.primary_clicked() && i.pointer.interact_pos().is_some_and(|q| rect.contains(q)));
        if clicked || (!error && at.elapsed() > Duration::from_secs(9)) {
            self.toast = None;
        }
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    }

    /// « Sûr ? » Renvoie l'action quand la réponse est oui.
    fn confirm_window(&mut self, ui: &Ui, r: &Results) -> Option<Confirm> {
        let kind = self.confirm?;
        let (mut yes, mut no) = (false, ui.input(|i| i.key_pressed(egui::Key::Escape)));
        modal(ui, "confirmer", 460.0, |ui| {
            let (heading, about, label) = match kind {
                Confirm::Clean => {
                    let ticked = || r.spots.iter().filter(|s| s.ticked);
                    let about = if ticked().any(|s| s.target.bin) {
                        "C'est définitif, y compris pour tout ce qui est dans ta corbeille."
                    } else {
                        "C'est définitif, mais ces fichiers se refont tout seuls. Ferme d'abord ton navigateur, Discord et \
                         tes jeux : ce qui est ouvert restera en place."
                    };
                    (format!("Effacer {} ?", human(ticked().map(|s| s.size).sum())), about, "Effacer")
                }
                Confirm::Trash => {
                    let (n, size) = (self.picked.len(), self.picked.iter().map(|&i| r.items[i].size).sum());
                    (
                        format!("{n} élément{} à la corbeille, {}", plural(n), human(size)),
                        "Tu pourras les récupérer tant que la corbeille n'est pas vidée. Si l'un est trop gros pour elle, \
                         Windows te demandera avant de l'effacer pour de bon.",
                        "Mettre à la corbeille",
                    )
                }
                Confirm::Hibernation => (
                    "Désactiver la veille prolongée ?".to_string(),
                    "Ton PC pourra toujours se mettre en veille normale. Tu perds la veille prolongée (qui survit à une \
                     batterie vide) et le démarrage rapide. Windows va te demander ton accord.",
                    "Désactiver",
                ),
            };
            ui.label(egui::RichText::new(heading).font(title(26.0)).color(pal().ink));
            ui.add_space(4.0);
            ui.add(egui::Label::new(egui::RichText::new(about).color(pal().muted)).wrap());
            if kind == Confirm::Trash {
                ui.add_space(4.0);
                let mut picked: Vec<_> = self.picked.iter().map(|&i| &r.items[i]).collect();
                picked.sort_by_key(|i| std::cmp::Reverse(i.size));
                for i in picked.iter().take(6) {
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
                    let (c, g, _) = cat(i.cat);
                    ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(24.0, 24.0)), 0.0, c);
                    glyph(ui, rect.left_center() + vec2(12.0, 0.0), 15.0, g, ON);
                    line(ui, rect.left_center() + vec2(34.0, 0.0), rect.width() - 116.0, &i.name, text(14.0), pal().ink);
                    ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, human(i.size), text(13.0), pal().muted);
                }
                if picked.len() > 6 {
                    let n = picked.len() - 6;
                    ui.label(egui::RichText::new(format!("et {n} autre{}", plural(n))).color(pal().faint));
                }
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                yes = primary(ui, "", label).clicked();
                no |= secondary(ui, "", "Annuler").clicked();
            });
        });
        if yes || no {
            self.confirm = None;
        }
        yes.then_some(kind)
    }
}
