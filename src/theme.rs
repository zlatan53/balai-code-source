//! L'identité de Balai : gris d'atelier, aplats francs, angles droits.
//! Une couleur désigne un type de fichier, jamais autre chose. Le jaune hachuré : ce qui va partir.

use std::cell::Cell;
use std::sync::Arc;

use balai_core::advice::{Cat, Verdict};
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Margin, Shadow, Stroke,
    TextStyle, Visuals, epaint::text::VariationCoords, vec2,
};
use egui_phosphor::fill as icon;

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Les couleurs qui changent entre le clair et le sombre.
#[derive(Clone, Copy)]
pub struct Palette {
    /// 0 en clair, 1 en sombre, entre les deux pendant le fondu.
    pub dark: f32,
    pub bg: Color32,
    /// Le bas de la fenêtre, où sont les actions.
    pub side: Color32,
    pub row: Color32,
    pub hover: Color32,
    pub line: Color32,
    /// La place libre du disque.
    pub void: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub faint: Color32,
    /// Le texte posé sur `ink`.
    pub paper: Color32,
}

const LIGHT: Palette = Palette {
    dark: 0.0,
    bg: rgb(0xc9ccce),
    side: rgb(0xb3b8bb),
    row: rgb(0xd9dbdc),
    hover: rgb(0xeeefef),
    line: rgb(0xa3a8ab),
    void: rgb(0xeeefef),
    ink: rgb(0x16181a),
    muted: rgb(0x43484b),
    faint: rgb(0x565b5e),
    paper: rgb(0xf4f5f5),
};

const NIGHT: Palette = Palette {
    dark: 1.0,
    bg: rgb(0x222527),
    side: rgb(0x17191a),
    row: rgb(0x2d3133),
    hover: rgb(0x3d4245),
    line: rgb(0x596064),
    void: rgb(0x111314),
    ink: rgb(0xeef0f0),
    muted: rgb(0xbfc4c7),
    faint: rgb(0x9da4a8),
    paper: rgb(0x16181a),
};

thread_local!(static NOW: Cell<Palette> = const { Cell::new(LIGHT) });

pub fn pal() -> Palette {
    NOW.get()
}

fn mix(t: f32) -> Palette {
    let c = |f: fn(&Palette) -> Color32| f(&LIGHT).lerp_to_gamma(f(&NIGHT), t);
    Palette {
        dark: t,
        bg: c(|p| p.bg),
        side: c(|p| p.side),
        row: c(|p| p.row),
        hover: c(|p| p.hover),
        line: c(|p| p.line),
        void: c(|p| p.void),
        ink: c(|p| p.ink),
        muted: c(|p| p.muted),
        faint: c(|p| p.faint),
        paper: c(|p| p.paper),
    }
}

/// À chaque image : passe d'un mode à l'autre en fondu.
pub fn follow(ctx: &egui::Context, dark: bool) {
    let secs = if crate::motion::enabled() { 0.25 } else { 0.0 };
    let t = ctx.animate_bool_with_time(egui::Id::unique("sombre"), dark, secs);
    if t != pal().dark {
        NOW.set(mix(t));
        ctx.all_styles_mut(|s| s.visuals = visuals());
        ctx.request_repaint();
    }
}

/// Posés sur une couleur vive : les mêmes dans les deux modes.
pub const ON: Color32 = rgb(0x16181a);
pub const SNOW: Color32 = rgb(0xf4f5f5);
pub const GREY: Color32 = rgb(0xa3a8ab);
pub const YELLOW: Color32 = rgb(0xffd400);
pub const RED: Color32 = rgb(0xc8281c);

pub fn text(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}
/// Titres et chiffres, en plus serré.
pub fn title(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("title".into()))
}
pub fn icons(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

pub fn verdict(v: Verdict) -> &'static str {
    match v {
        Verdict::Delete => "Sans risque",
        Verdict::Check => "À toi de voir",
        Verdict::Keep => "À garder",
    }
}

/// Couleur, icône et nom de chaque type.
pub fn cat(c: Cat) -> (Color32, &'static str, &'static str) {
    match c {
        Cat::Game => (rgb(0xff6a55), icon::GAME_CONTROLLER, "Jeux"),
        Cat::App => (rgb(0x55a6ff), icon::APP_WINDOW, "Applis"),
        Cat::Data => (rgb(0xa897ff), icon::DATABASE, "Données d'applis"),
        Cat::Windows => (rgb(0xf1f2f2), icon::WINDOWS_LOGO, "Windows"),
        Cat::Project => (rgb(0x2fc7a4), icon::CODE, "Projets"),
        Cat::Archive => (rgb(0xd79a52), icon::FILE_ZIP, "Archives"),
        Cat::Installer => (rgb(0x98c93a), icon::DISC, "Installateurs"),
        Cat::Video => (rgb(0xff78b4), icon::FILM_STRIP, "Vidéos"),
        Cat::Photo => (rgb(0xf2a7e0), icon::IMAGE, "Photos"),
        Cat::Music => (rgb(0x4fcfe3), icon::MUSIC_NOTES, "Musique"),
        Cat::Document => (rgb(0xbccbff), icon::FILE_TEXT, "Documents"),
        Cat::Other => (rgb(0x8f9598), icon::FILE, "Divers"),
    }
}

/// L'icône d'un endroit à nettoyer.
pub fn spot(id: &str) -> (Color32, &'static str) {
    match id {
        "temp" | "wintemp" => (rgb(0x98c93a), icon::HOURGLASS),
        "web" => (rgb(0x55a6ff), icon::GLOBE),
        "chat" => (rgb(0xa897ff), icon::CHATS_CIRCLE),
        "crash" | "wincrash" => (rgb(0xd79a52), icon::BUG),
        "bin" => (rgb(0xf1f2f2), icon::TRASH),
        "gpu" => (rgb(0x4fcfe3), icon::GRAPHICS_CARD),
        "fivem" => (rgb(0xff6a55), icon::GAME_CONTROLLER),
        "dev" => (rgb(0x2fc7a4), icon::TERMINAL_WINDOW),
        _ => (rgb(0xf1f2f2), icon::WINDOWS_LOGO),
    }
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let load = |file: &str| std::fs::read(format!("{dir}\\Fonts\\{file}")).ok();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let named = |n: &str| FontFamily::Name(n.into());
    // Bahnschrift, la police des panneaux routiers, dans trois réglages. Sans elle, Segoe.
    for (key, family, axes, old) in [
        ("texte", FontFamily::Proportional, [(b"wght", 400.0), (b"wdth", 100.0)], "segoeui.ttf"),
        ("fort", named("strong"), [(b"wght", 600.0), (b"wdth", 100.0)], "seguisb.ttf"),
        ("titre", named("title"), [(b"wght", 700.0), (b"wdth", 84.0)], "seguisb.ttf"),
    ] {
        let mut chain = fallback.clone();
        let data = match load("bahnschrift.ttf") {
            Some(bytes) => {
                let mut d = FontData::from_owned(bytes);
                // Elle est dessinée haut dans sa ligne.
                let y_offset_factor = 0.09;
                d.tweak = FontTweak { coords: VariationCoords::new(axes), y_offset_factor, ..Default::default() };
                Some(d)
            }
            None => load(old).map(FontData::from_owned),
        };
        if let Some(d) = data {
            fonts.font_data.insert(key.into(), Arc::new(d));
            chain.insert(0, key.into());
        }
        fonts.families.insert(family, chain);
    }
    egui_phosphor::add_font_bytes_as_family(&mut fonts, "icons", egui_phosphor::Variant::Fill.font_bytes());
    fonts
}

pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, title(20.0)),
            (TextStyle::Body, text(14.0)),
            (TextStyle::Button, text(14.0)),
            (TextStyle::Small, text(12.5)),
            (TextStyle::Monospace, FontId::monospace(12.5)),
        ]
        .into();
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.menu_margin = Margin::ZERO;
        style.spacing.scroll.fade.strength = 0.0;
        style.animation_time = 0.12;

        style.visuals = visuals();
    });
}

fn visuals() -> Visuals {
    let p = pal();
    let mut v = if p.dark > 0.5 { Visuals::dark() } else { Visuals::light() };
    v.panel_fill = p.bg;
    v.window_fill = p.row;
    v.extreme_bg_color = p.hover;
    v.window_stroke = Stroke::new(1.5, p.ink);
    v.window_corner_radius = CornerRadius::ZERO;
    v.menu_corner_radius = CornerRadius::ZERO;
    v.popup_shadow = Shadow::NONE;
    v.window_shadow = v.popup_shadow;
    v.selection.bg_fill = YELLOW;
    v.selection.stroke = Stroke::new(1.0, ON);
    v.text_cursor.stroke = Stroke::new(2.0, p.ink);
    v.disabled_alpha = 1.0;
    let w = &mut v.widgets;
    for (s, fill) in [
        (&mut w.noninteractive, p.bg),
        (&mut w.inactive, p.row),
        (&mut w.hovered, p.hover),
        (&mut w.active, p.hover),
        (&mut w.open, p.hover),
    ] {
        s.bg_fill = fill;
        s.weak_bg_fill = fill;
        s.bg_stroke = Stroke::NONE;
        s.fg_stroke = Stroke::new(1.0, p.ink);
        s.corner_radius = CornerRadius::ZERO;
        s.expansion = 0.0;
    }
    v
}
