//! Le bilan : les meilleures façons de gagner de la place, regroupées et triées par gain.

use balai_core::advice::{Action, Cat, Item, Verdict};
use eframe::egui::Color32;
use egui_phosphor::fill as icon;

use crate::app::{Results, plural};
use crate::theme::{cat, spot};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Go {
    /// L'onglet Nettoyage, avec cet endroit coché.
    Spot(usize),
    Files(Verdict, Option<Cat>),
    Hibernation,
}

pub struct Tip {
    pub icon: &'static str,
    pub color: Color32,
    pub title: String,
    pub why: String,
    pub size: u64,
    /// Aucun fichier à toi n'est perdu.
    pub safe: bool,
    pub go: Go,
}

/// « Cyberpunk 2077, DayZ et 2 autres »
fn names(items: &[&Item]) -> String {
    let first: Vec<&str> = items.iter().take(3).map(|i| i.name.as_str()).collect();
    match items.len().saturating_sub(3) {
        0 => first.join(", "),
        n => format!("{} et {n} autre{}", first.join(", "), plural(n)),
    }
}

pub fn tips(r: &Results, admin: bool) -> Vec<Tip> {
    let mut out = Vec::new();
    for (i, s) in r.spots.iter().enumerate() {
        if s.size < 100 << 20 || (s.target.admin && !admin) {
            continue;
        }
        let (color, icon) = spot(s.target.id);
        out.push(Tip {
            icon,
            color,
            title: s.target.name.into(),
            why: s.target.note.into(),
            size: s.size,
            safe: !s.target.bin,
            go: Go::Spot(i),
        });
    }
    let mut group = |verdict: Verdict, only: Cat, title: &dyn Fn(usize) -> String, why: &dyn Fn(&[&Item]) -> String| {
        let of: Vec<&Item> = r
            .items
            .iter()
            .filter(|i| i.advice.verdict == verdict && i.cat == only && i.advice.action != Action::None && i.advice.action != Action::Hibernation)
            .collect();
        if of.is_empty() {
            return;
        }
        let (color, icon, _) = cat(only);
        out.push(Tip {
            icon,
            color,
            title: title(of.len()),
            why: why(&of),
            size: of.iter().map(|i| i.size).sum(),
            safe: verdict == Verdict::Delete,
            go: Go::Files(verdict, Some(only)),
        });
    };
    use Verdict::{Check, Delete};
    let n = |one: &'static str, many: &'static str| move |n: usize| if n == 1 { one.to_string() } else { format!("{n} {many}") };
    group(Delete, Cat::Archive, &n("Une archive en trop", "archives en trop"), &|_| "Déjà extraites ailleurs, ou copies exactes d'une autre.".into());
    group(Delete, Cat::Installer, &n("Un installateur en trop", "installateurs en trop"), &|_| "Vieux téléchargements ou copies exactes : rien d'unique.".into());
    group(Delete, Cat::Project, &n("Un dossier de projet à refaire", "dossiers de projets à refaire"), &|_| "Compilation et dépendances : tes outils les recréent.".into());
    group(Delete, Cat::Game, &n("Un jeu abandonné", "jeux abandonnés"), &|i| format!("Pas lancés depuis plus de 3 mois : {}.", names(i)));
    for c in [Cat::Video, Cat::Photo, Cat::Music, Cat::Document] {
        let what = cat(c).2.to_lowercase();
        group(Delete, c, &|_| format!("{} en double", cat(c).2), &|_| format!("Des {what} dont tu as une copie exacte ailleurs."));
    }
    group(Check, Cat::Game, &n("Un jeu à trier", "jeux à trier"), &names_only);
    group(Check, Cat::Archive, &n("Une archive à trier", "archives à trier"), &|_| "Si tu les as déjà extraites, elles ne servent plus.".into());
    group(Check, Cat::Video, &n("Une vidéo à trier", "vidéos à trier"), &|_| "Clips et films : garde ceux que tu regardes encore.".into());
    group(Check, Cat::Installer, &n("Une image système à trier", "images système à trier"), &|_| "Windows, Linux… En général, elles se retéléchargent.".into());
    group(Check, Cat::App, &n("Une appli à trier", "applis à trier"), &names_only);
    for i in r.items.iter().filter(|i| i.advice.verdict == Check) {
        let (color, tile, _) = cat(i.cat);
        match i.advice.action {
            Action::Hibernation => out.push(Tip {
                icon: icon::MOON,
                color,
                title: "Veille prolongée".into(),
                why: i.advice.reason.clone(),
                size: i.size,
                safe: false,
                go: Go::Hibernation,
            }),
            Action::None if i.size >= 1 << 30 => out.push(Tip {
                icon: tile,
                color,
                title: i.name.clone(),
                why: i.advice.reason.clone(),
                size: i.size,
                safe: false,
                go: Go::Files(Check, Some(i.cat)),
            }),
            _ => {}
        }
    }
    out.sort_by_key(|t| std::cmp::Reverse(t.size));
    out
}

fn names_only(i: &[&Item]) -> String {
    names(i) + "."
}
