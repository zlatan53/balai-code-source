//! Les briques de l'interface : boutons, cases, blocs d'icônes, hachures.

use std::fmt::Debug;
use std::hash::Hash;

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Frame, Margin, Pos2, Rect, Response, RichText, Role, Sense, Stroke,
    StrokeKind, TextEdit, Ui, epaint::text::LayoutJob, pos2, vec2,
};
use egui_phosphor::fill as icon;

use crate::motion::{self, appear, ease, toward};
use crate::theme::*;

fn focus_ring(ui: &Ui, r: &Response, rect: Rect) {
    if r.has_focus() {
        ui.painter().rect_stroke(rect, 0.0, Stroke::new(2.0, pal().ink), StrokeKind::Inside);
    }
}

/// Une zone cliquable, nommée pour les lecteurs d'écran et utilisable au clavier.
pub fn hit(ui: &Ui, rect: Rect, key: impl Hash + Debug, label: &str) -> Response {
    let r = ui.interact(rect, ui.scope_id().with(key), Sense::click());
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::labeled(Role::Button, enabled, label));
    focus_ring(ui, &r, rect);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn width_of(ui: &Ui, s: &str, font: FontId) -> f32 {
    ui.painter().layout_no_wrap(s.into(), font, ON).size().x
}

/// Texte sur une ligne, centré en hauteur sur `at`, coupé par « … » s'il dépasse.
pub fn line(ui: &Ui, at: Pos2, max: f32, s: &str, font: FontId, color: Color32) {
    lines(ui, at, max, 1, s, font, color);
}

/// Pareil, sur plusieurs lignes au plus.
pub fn lines(ui: &Ui, at: Pos2, max: f32, rows: usize, s: &str, font: FontId, color: Color32) {
    let mut job = LayoutJob::simple(s.into(), font, color, max.max(0.0));
    job.wrap.max_rows = rows;
    job.wrap.break_anywhere = rows == 1;
    let g = ui.painter().layout_job(job);
    ui.painter().galley(pos2(at.x, at.y - g.size().y / 2.0), g, color);
}

pub fn left(ui: &Ui, at: Pos2, s: &str, font: FontId, color: Color32) {
    ui.painter().text(at, Align2::LEFT_CENTER, s, font, color);
}

pub fn right(ui: &Ui, at: Pos2, s: &str, font: FontId, color: Color32) {
    ui.painter().text(at, Align2::RIGHT_CENTER, s, font, color);
}

pub fn glyph(ui: &Ui, center: Pos2, size: f32, glyph: &str, color: Color32) {
    let g = ui.painter().layout_no_wrap(glyph.into(), icons(size), color);
    // Centré sur le dessin lui-même : la ligne de texte, elle, dépend de la police.
    ui.painter().galley(center - g.mesh_bounds.center().to_vec2(), g, color);
}

/// Le balai du logo : manche, collier, brosse évasée. `foot` : le milieu du bas de la brosse.
pub fn broom(p: &egui::Painter, foot: Pos2, height: f32, angle: f32, color: Color32) {
    let turn = egui::emath::Rot2::from_angle(angle);
    let at = |x: f32, y: f32| foot + turn * (vec2(x, y) * height);
    let shape = |points: [(f32, f32); 4]| {
        p.add(egui::Shape::convex_polygon(points.map(|(x, y)| at(x, y)).to_vec(), color, Stroke::NONE));
    };
    shape([(-0.028, -1.0), (0.028, -1.0), (0.028, -0.38), (-0.028, -0.38)]);
    shape([(-0.10, -0.39), (0.10, -0.39), (0.10, -0.325), (-0.10, -0.325)]);
    // Cinq touffes, séparées par un jour.
    for n in 0..5 {
        let (a, b) = (n as f32 / 5.0 - 0.5, (n + 1) as f32 / 5.0 - 0.5);
        shape([(a * 0.22 + 0.004, -0.30), (b * 0.22 - 0.004, -0.30), (b * 0.44 - 0.007, 0.0), (a * 0.44 + 0.007, 0.0)]);
    }
}

/// Un aplat de la couleur du type, avec son icône.
pub fn block(ui: &Ui, rect: Rect, g: &str, color: Color32) {
    ui.painter().rect_filled(rect, 0.0, color);
    glyph(ui, rect.center(), 22.0, g, ON);
}

/// Les hachures de chantier : ce qui va partir.
pub fn hatch(ui: &Ui, rect: Rect) {
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, 0.0, YELLOW);
    let h = rect.height();
    let mut x = rect.left() - h;
    while x < rect.right() {
        p.line_segment([pos2(x, rect.bottom() + 2.0), pos2(x + h + 4.0, rect.top() - 2.0)], Stroke::new(4.0, ON));
        x += 13.0;
    }
}

fn button(ui: &mut Ui, g: &str, label: &str, main: bool) -> Response {
    let w = width_of(ui, label, strong(15.0)) + if g.is_empty() { 40.0 } else { 64.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(w, 42.0), Sense::hover());
    let r = hit(ui, rect, ("bouton", label), label);
    let t = motion::hover(ui, &r);
    let (fill, fg) = if main { (pal().ink.lerp_to_gamma(YELLOW, t), pal().paper.lerp_to_gamma(ON, t)) } else { (pal().hover.gamma_multiply(t), pal().ink) };
    ui.painter().rect_filled(rect, 0.0, fill);
    ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.5, pal().ink), StrokeKind::Inside);
    let mut x = rect.left() + 20.0;
    if !g.is_empty() {
        glyph(ui, pos2(x + 8.0, rect.center().y), 18.0, g, fg);
        x += 25.0;
    }
    left(ui, pos2(x, rect.center().y), label, strong(15.0), fg);
    r
}

/// L'action principale d'un écran.
pub fn primary(ui: &mut Ui, g: &str, label: &str) -> Response {
    button(ui, g, label, true)
}

pub fn secondary(ui: &mut Ui, g: &str, label: &str) -> Response {
    button(ui, g, label, false)
}

/// Une icône seule. `label` s'affiche au survol.
pub fn icon_button(ui: &Ui, center: Pos2, g: &str, key: impl Hash + Debug, label: &str) -> bool {
    let rect = Rect::from_center_size(center, vec2(34.0, 34.0));
    let r = hit(ui, rect, key, label);
    let t = motion::hover(ui, &r);
    ui.painter().rect_filled(rect, 0.0, pal().ink.gamma_multiply(t));
    glyph(ui, center, 18.0, g, pal().muted.lerp_to_gamma(pal().paper, t));
    r.on_hover_text(label).clicked()
}

/// Un petit bouton écrit, au bout d'une ligne.
pub fn small(ui: &Ui, rect: Rect, text_: &str, key: impl Hash + Debug, label: &str) -> bool {
    let r = hit(ui, rect, key, label);
    let t = motion::hover(ui, &r);
    ui.painter().rect_filled(rect, 0.0, pal().ink.gamma_multiply(t));
    ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, pal().ink), StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text_, text(13.0), pal().ink.lerp_to_gamma(pal().paper, t));
    r.on_hover_text(label).clicked()
}

/// Un filtre. Collés les uns aux autres, ils forment une seule barre.
pub fn choice(ui: &mut Ui, label: &str, on: bool, menu: bool) -> Response {
    let w = width_of(ui, label, text(14.0)) + if menu { 44.0 } else { 26.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(w, 36.0), Sense::hover());
    let r = hit(ui, rect, ("choix", label), label);
    let (sel, hot) = (toward(ui, r.id.with("choisi"), on), motion::hover(ui, &r));
    ui.painter().rect_filled(rect, 0.0, pal().row.lerp_to_gamma(pal().hover, hot).lerp_to_gamma(pal().ink, sel));
    let c = pal().ink.lerp_to_gamma(pal().paper, sel);
    left(ui, pos2(rect.left() + 13.0, rect.center().y), label, text(14.0), c);
    if menu {
        glyph(ui, pos2(rect.right() - 17.0, rect.center().y), 12.0, icon::CARET_DOWN, c);
    }
    r
}

/// La zone cliquable d'une case. `tickbox` la dessine, une fois le fond posé.
pub fn check(ui: &Ui, rect: Rect, on: bool, can: bool, label: &str) -> Response {
    let r = ui.interact(rect, ui.scope_id().with(("case", label)), if can { Sense::click() } else { Sense::hover() });
    r.widget_info(|| egui::WidgetInfo::selected(Role::CheckBox, can, on, label));
    if can { r.on_hover_cursor(CursorIcon::PointingHand) } else { r }
}

pub fn tickbox(ui: &Ui, c: Pos2, on: bool, can: bool, r: &Response) {
    let t = toward(ui, r.id.with("coche"), on);
    let b = Rect::from_center_size(c, vec2(20.0, 20.0));
    let edge = if can { pal().ink } else { pal().line };
    ui.painter().rect_filled(b, 0.0, YELLOW.gamma_multiply(t));
    ui.painter().rect_stroke(b, 0.0, Stroke::new(if r.has_focus() { 3.0 } else { 1.5 }, edge), StrokeKind::Inside);
    if t > 0.0 {
        let mark = vec![c + vec2(-5.0, 0.2), c + vec2(-1.4, 4.0), c + vec2(5.4, -4.2)];
        ui.painter().line(mark, Stroke::new(2.6, ON.gamma_multiply(t)));
    }
}

/// Un nombre qui défile jusqu'à sa valeur.
pub fn count_up(ui: &Ui, id: &'static str, target: u64) -> u64 {
    if !motion::enabled() {
        return target;
    }
    // En Mo : un f32 n'est pas assez précis pour des octets.
    let mb = ui.ctx().animate_value_with_time(egui::Id::unique(id), (target >> 20) as f32, 0.35);
    if (mb - (target >> 20) as f32).abs() < 1.0 { target } else { (mb.max(0.0) as u64) << 20 }
}

pub fn search_box(ui: &mut Ui, value: &mut String, hint: &str, width: f32) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
    let edit = Rect::from_min_max(pos2(rect.left() + 36.0, rect.top()), pos2(rect.right() - 36.0, rect.bottom()));
    ui.painter().rect_filled(rect, 0.0, pal().hover);
    // Dans un enfant à part : la suite de la ligne part du bord du champ, pas du texte.
    let r = ui.new_child(egui::UiBuilder::new().max_rect(edit)).add_sized(
        edit.size(),
        TextEdit::singleline(value)
            .hint_text(RichText::new(hint).color(pal().faint))
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .align(Align2::LEFT_CENTER)
            .desired_width(edit.width()),
    );
    let hint = hint.to_string();
    r.widget_info(|| egui::WidgetInfo::labeled(Role::TextInput, true, &hint));
    glyph(ui, pos2(rect.left() + 19.0, rect.center().y), 17.0, icon::MAGNIFYING_GLASS, pal().ink);
    focus_ring(ui, &r, rect);
    if !value.is_empty() && icon_button(ui, pos2(rect.right() - 18.0, rect.center().y), icon::X, "effacer la recherche", "Effacer la recherche") {
        value.clear();
    }
    r
}

pub fn modal(ui: &Ui, id: &'static str, width: f32, f: impl FnOnce(&mut Ui)) {
    let t = ease(appear(ui, id, 0, 0.15));
    egui::Modal::new(egui::Id::unique(id))
        .backdrop_color(Color32::from_black_alpha((120.0 * t) as u8))
        .frame(Frame::new().fill(pal().row).stroke(Stroke::new(2.0, pal().ink)).inner_margin(26).multiply_with_opacity(t))
        .show(ui.ctx(), |ui| {
            ui.set_width(width);
            ui.set_opacity(t);
            f(ui);
        });
}
