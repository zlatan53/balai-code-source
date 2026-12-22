//! Les gros fichiers : chercher, filtrer, trier, cocher.

use balai_core::advice::{Action, Cat, Item, Verdict};
use balai_core::{ago, human, now};
use eframe::egui::{Key, Modifiers, Popup, Rect, ScrollArea, Sense, Ui, pos2, vec2};
use egui_phosphor::fill as icon;

use super::{FOOT, inside};
use crate::app::{App, Confirm, Results, Sort, plural};
use crate::motion::{self, toward};
use crate::system;
use crate::theme::*;
use crate::widgets::*;

const TALL: f32 = 58.0;

/// Les éléments à montrer, dans l'ordre.
pub fn select(items: &[Item], search: &str, verdict: Option<Verdict>, cat: Option<Cat>, sort: (Sort, bool)) -> Vec<usize> {
    let words: Vec<String> = search.to_lowercase().split_whitespace().map(Into::into).collect();
    let mut out: Vec<usize> = (0..items.len())
        .filter(|&i| {
            let it = &items[i];
            let hay = || format!("{} {}", it.name, it.path.display()).to_lowercase();
            verdict.is_none_or(|v| it.advice.verdict == v)
                && cat.is_none_or(|c| it.cat == c)
                && (words.is_empty() || words.iter().all(|w| hay().contains(w)))
        })
        .collect();
    out.sort_by(|&a, &b| {
        let (a, b) = (&items[a], &items[b]);
        let o = match sort.0 {
            Sort::Size => a.size.cmp(&b.size),
            Sort::Used => a.used.cmp(&b.used),
            Sort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            Sort::Advice => (a.advice.verdict as u8).cmp(&(b.advice.verdict as u8)),
        };
        // À égalité, le plus gros d'abord, dans les deux sens.
        (if sort.1 { o.reverse() } else { o }).then(b.size.cmp(&a.size))
    });
    out
}

impl App {
    fn filters(&mut self, ui: &mut Ui, r: &Results) {
        let find = ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::F));
        // Le champ se resserre pour laisser leur place aux filtres.
        let width = (ui.available_width() - 550.0).clamp(180.0, 290.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            let s = search_box(ui, &mut self.search, "Rechercher un nom, un dossier", width);
            if find {
                s.request_focus();
            }
            ui.add_space(14.0);
            if choice(ui, "Tout", self.filter.is_none(), false).clicked() {
                self.filter = None;
            }
            for v in [Verdict::Delete, Verdict::Check, Verdict::Keep] {
                if choice(ui, verdict(v), self.filter == Some(v), false).clicked() {
                    self.filter = if self.filter == Some(v) { None } else { Some(v) };
                }
            }
            ui.add_space(14.0);
            let q = choice(ui, self.cat.map_or("Tous les types", |c| cat(c).2), self.cat.is_some(), true);
            Popup::menu(&q).show(|ui| {
                ui.set_width(240.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut sums: Vec<(Cat, u64)> = Vec::new();
                for i in &r.items {
                    match sums.iter_mut().find(|s| s.0 == i.cat) {
                        Some(s) => s.1 += i.size,
                        None => sums.push((i.cat, i.size)),
                    }
                }
                sums.sort_by_key(|s| std::cmp::Reverse(s.1));
                let all = (None, r.items.iter().map(|i| i.size).sum());
                for (c, size) in std::iter::once(all).chain(sums.into_iter().map(|s| (Some(s.0), s.1))) {
                    let (color, g, name) = c.map_or((GREY, icon::FILES, "Tous les types"), cat);
                    let (rect, _) = ui.allocate_exact_size(vec2(240.0, 32.0), Sense::hover());
                    let q = hit(ui, rect, ("type", name), name);
                    ui.painter().rect_filled(rect, 0.0, pal().hover.gamma_multiply(motion::hover(ui, &q)));
                    ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(32.0, 32.0)), 0.0, color);
                    let y = rect.center().y;
                    glyph(ui, pos2(rect.left() + 16.0, y), 17.0, g, ON);
                    left(ui, pos2(rect.left() + 42.0, y), name, text(14.0), pal().ink);
                    right(ui, pos2(rect.right() - 10.0, y), &human(size), text(13.0), pal().muted);
                    if q.clicked() {
                        self.cat = c;
                        ui.close();
                    }
                }
            });
        });
    }

    /// Les titres de colonnes : un clic trie, un second inverse.
    fn titles(&mut self, ui: &mut Ui, cols: &Columns) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
        for (s, name, x, ends) in [
            (Sort::Name, "Nom", cols.name, false),
            (Sort::Advice, "Conseil", cols.advice, false),
            (Sort::Used, "Dernière activité", cols.used, false),
            (Sort::Size, "Taille", cols.size, true),
        ] {
            let on = self.sort.0 == s;
            let w = width_of(ui, name, strong(13.0)) + 20.0;
            let from = if ends { x - w } else { x };
            let zone = Rect::from_min_size(pos2(from, rect.top()), vec2(w, rect.height()));
            let q = hit(ui, zone, ("tri", name), &format!("Trier par {name}"));
            let c = pal().faint.lerp_to_gamma(pal().ink, motion::hover(ui, &q).max(on as u8 as f32));
            left(ui, pos2(from, zone.center().y), name, strong(13.0), c);
            if on {
                let g = if self.sort.1 { icon::CARET_DOWN } else { icon::CARET_UP };
                glyph(ui, pos2(zone.right() - 8.0, zone.center().y), 11.0, g, c);
            }
            if q.clicked() {
                // La taille commence par le plus gros, l'activité par le plus ancien.
                self.sort = if on { (s, !self.sort.1) } else { (s, s == Sort::Size) };
            }
        }
    }

    pub(super) fn files_tab(&mut self, ui: &mut Ui, area: Rect, r: &Results) {
        let cols = Columns::new(area);
        let tools = Rect::from_min_max(area.min + vec2(20.0, 16.0), pos2(area.right() - 20.0, area.top() + 52.0));
        inside(ui, tools, |ui| self.filters(ui, r));
        let list = Rect::from_min_max(area.min + vec2(0.0, 56.0), pos2(area.right(), area.bottom() - FOOT));
        inside(ui, list, |ui| {
            self.titles(ui, &cols);
            let shown = select(&r.items, &self.search, self.filter, self.cat, self.sort);
            if shown.is_empty() {
                let c = ui.available_rect_before_wrap().center() - vec2(0.0, 40.0);
                let at = pos2(area.left() + 20.0, c.y);
                left(ui, at, "Rien ne correspond.", title(30.0), pal().ink);
                left(ui, at + vec2(0.0, 30.0), "Essaie un autre mot, ou enlève un filtre.", text(15.0), pal().ink);
                return;
            }
            ui.spacing_mut().item_spacing.y = 2.0;
            let view = (self.filter.map(|v| v as u8), self.cat, self.sort.0 as u8, self.sort.1);
            ScrollArea::vertical().id_salt(view).auto_shrink(false).show_rows(ui, TALL, shown.len(), |ui, range| {
                for n in range {
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), TALL), Sense::hover());
                    self.item_row(ui, r, shown[n], rect, &cols);
                }
            });
        });
        let size: u64 = self.picked.iter().map(|&i| r.items[i].size).sum();
        let n = self.picked.len();
        let about = match n {
            0 => "Coche ce que tu veux supprimer.".to_string(),
            _ => format!("dans {n} élément{} coché{}, vers la corbeille", plural(n), plural(n)),
        };
        if self.footer(ui, area, "a jeter", &about, size, (n > 0).then_some((icon::TRASH, "Mettre à la corbeille"))) {
            self.confirm = Some(Confirm::Trash);
        }
        // Tout prendre d'un coup, seulement ce qui est sans risque.
        let safe: Vec<usize> = (0..r.items.len())
            .filter(|&i| r.items[i].advice.verdict == Verdict::Delete && r.items[i].advice.action == Action::Trash)
            .collect();
        if n == 0 && !safe.is_empty() {
            let label = "Cocher tout ce qui est sans risque";
            let w = width_of(ui, label, strong(15.0)) + 40.0;
            let at = Rect::from_min_size(pos2(area.right() - w - 20.0, area.bottom() - FOOT / 2.0 - 21.0), vec2(w, 42.0));
            if inside(ui, at, |ui| secondary(ui, "", label).clicked()) {
                self.picked.extend(safe);
                self.filter = Some(Verdict::Delete);
                (self.cat, self.search) = (None, String::new());
            }
        }
    }

    fn item_row(&mut self, ui: &mut Ui, r: &Results, i: usize, rect: Rect, cols: &Columns) {
        let item = &r.items[i];
        let picked = self.picked.contains(&i);
        let can = item.advice.action == Action::Trash;
        let hot = toward(ui, ui.scope_id().with(("survol", i)), ui.rect_contains_pointer(rect));
        ui.painter().rect_filled(rect, 0.0, pal().row.lerp_to_gamma(pal().hover, hot));
        let y = rect.center().y;
        if can {
            // La case et le nom se cliquent.
            let zone = Rect::from_min_max(rect.min, pos2(cols.advice - 10.0, rect.bottom()));
            let q = check(ui, zone, picked, true, &item.path.display().to_string());
            tickbox(ui, pos2(rect.left() + 30.0, y), picked, true, &q);
            if q.clicked() && !self.picked.remove(&i) {
                self.picked.insert(i);
            }
        }
        let (color, g, kind) = cat(item.cat);
        let square = Rect::from_min_size(pos2(rect.left() + 58.0, rect.top()), vec2(TALL, TALL));
        if picked {
            hatch(ui, square);
        } else {
            block(ui, square, g, color);
        }
        ui.interact(square, ui.scope_id().with(("type", i)), Sense::hover()).on_hover_text(kind);
        let room = cols.advice - cols.name - 18.0;
        line(ui, pos2(cols.name, y - 10.0), room, &item.name, strong(15.0), pal().ink);
        let folder = item.path.parent().map(|p| p.display().to_string()).unwrap_or_default();
        line(ui, pos2(cols.name, y + 11.0), room, &folder, text(12.5), pal().faint);
        if !can {
            let names = Rect::from_min_max(pos2(cols.name, rect.top()), pos2(cols.advice - 10.0, rect.bottom()));
            ui.interact(names, ui.scope_id().with(("nom", i)), Sense::hover()).on_hover_text(item.path.display().to_string());
        }

        let room = cols.used - cols.advice - 18.0;
        let ink = if item.advice.verdict == Verdict::Keep { pal().faint } else { pal().ink };
        let two = width_of(ui, &item.advice.reason, text(13.0)) > room;
        line(ui, pos2(cols.advice, y - if two { 17.0 } else { 10.0 }), room, verdict(item.advice.verdict), strong(13.5), ink);
        lines(ui, pos2(cols.advice, y + if two { 9.0 } else { 11.0 }), room, 2, &item.advice.reason, text(13.0), ink);
        let zone = Rect::from_min_max(pos2(cols.advice, rect.top()), pos2(cols.used - 10.0, rect.bottom()));
        ui.interact(zone, ui.scope_id().with(("raison", i)), Sense::hover())
            .on_hover_text(format!("{} : {}", verdict(item.advice.verdict), item.advice.reason));

        line(ui, pos2(cols.used, y), 116.0, &ago(item.used, now()), text(13.5), pal().muted);
        right(ui, pos2(cols.size, y), &human(item.size), title(19.0), pal().ink);

        if icon_button(ui, pos2(rect.right() - 26.0, y), icon::FOLDER_OPEN, ("voir", i), "Montrer dans l'Explorateur")
            && let Err(e) = system::reveal(&item.path)
        {
            self.fail(e.to_string());
        }
        // Sur ce qu'on conseille de garder, le bouton n'apparaît qu'au survol.
        if item.advice.verdict == Verdict::Keep && hot == 0.0 {
            return;
        }
        let button = |g, short, label| match cols.wide {
            true => small(ui, Rect::from_min_max(pos2(rect.right() - 154.0, y - 16.0), pos2(rect.right() - 50.0, y + 16.0)), short, ("agir", i), label),
            false => icon_button(ui, pos2(rect.right() - 62.0, y), g, ("agir", i), label),
        };
        match item.advice.action {
            Action::Steam(id) if button(icon::X_CIRCLE, "Désinstaller", "Désinstaller avec Steam") => {
                match system::open(&format!("steam://uninstall/{id}")) {
                    true => self.say(format!("Steam va te demander si tu veux désinstaller {}.", item.name)),
                    false => self.fail("Steam ne répond pas."),
                }
            }
            Action::Uninstall if button(icon::X_CIRCLE, "Désinstaller", "Ouvrir la liste des applis de Windows") => {
                match system::open("ms-settings:appsfeatures") {
                    true => self.say(format!("Dans la fenêtre qui s'ouvre, cherche « {} », puis Désinstaller.", item.name)),
                    false => self.fail("Les Paramètres de Windows ne s'ouvrent pas."),
                }
            }
            Action::Hibernation if button(icon::MOON, "Désactiver", "Désactiver la veille prolongée") => {
                self.confirm = Some(Confirm::Hibernation);
            }
            _ => {}
        }
    }
}

/// Où commence chaque colonne.
struct Columns {
    name: f32,
    advice: f32,
    used: f32,
    size: f32,
    /// Assez de place pour écrire les boutons.
    wide: bool,
}

impl Columns {
    fn new(area: Rect) -> Self {
        let name = area.left() + 132.0;
        let wide = area.width() > 1100.0;
        let size = area.right() - if wide { 176.0 } else { 94.0 };
        let used = size - 190.0;
        Self { name, advice: name + (used - name) * 0.46, used, size, wide }
    }
}
