//! La petite fenêtre qui installe ou retire l'appli.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

use anyhow::Result;
use eframe::egui::{self, CentralPanel, Frame, Rect, Ui, ViewportCommand, pos2, vec2};

use super::{BAR, FOOT, captions, inside};
use crate::install::{self, Places};
use crate::motion::{appear, ease};
use crate::theme::{self, *};
use crate::widgets::*;

pub const SIZE: [f32; 2] = [520.0, 300.0];

enum Step {
    Ask,
    Working(Receiver<Result<PathBuf>>),
    Done(PathBuf),
    Failed(String),
}

pub struct Setup {
    at: Places,
    removing: bool,
    desktop: bool,
    dark: bool,
    step: Step,
}

impl Setup {
    pub fn new(cc: &eframe::CreationContext<'_>, at: Places, removing: bool) -> Self {
        theme::install(&cc.egui_ctx);
        #[cfg(not(test))]
        crate::titlebar::install_on(cc);
        // Mise à jour : on respecte le choix d'avant.
        let desktop = !at.installed() || at.has_desktop_link();
        Self { at, removing, desktop, dark: !cfg!(test) && crate::system::dark(), step: Step::Ask }
    }

    fn start(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let (at, desktop, removing, ctx) = (self.at.clone(), self.desktop, self.removing, ctx.clone());
        std::thread::spawn(move || {
            let r = if removing {
                install::uninstall(&at).map(|_| at.exe())
            } else {
                std::env::current_exe().map_err(Into::into).and_then(|me| install::install(&at, &me, desktop))
            };
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        self.step = Step::Working(rx);
    }

    fn body(&mut self, ui: &mut Ui, area: Rect) {
        let update = !self.removing && self.at.installed();
        let (head, about) = match (&self.step, self.removing) {
            (Step::Failed(e), _) => ("Ça n'a pas marché", e.as_str()),
            (Step::Done(_), true) => ("Balai est désinstallé", "Tes fichiers n'ont pas bougé."),
            (Step::Done(_), false) => ("Balai est installé", "Tu le trouveras dans le menu Démarrer."),
            (_, true) => ("Désinstaller Balai", "L'appli s'en va, tes fichiers ne bougent pas."),
            (_, false) if update => ("Mettre à jour Balai", "Le raccourci et tes réglages restent."),
            _ => ("Installer Balai", "Pour ton compte Windows, sans droits administrateur."),
        };
        let foot = Rect::from_min_max(pos2(area.left(), area.bottom() - FOOT), area.max);
        let (x, y) = (area.left() + 20.0, area.top() + BAR);
        ui.painter().rect_filled(foot, 0.0, pal().side);
        left(ui, pos2(x, y + 42.0), head, title(32.0), pal().ink);
        lines(ui, pos2(x, y + 82.0), area.width() - 40.0, 3, about, text(15.0), pal().ink);

        let asking = matches!(self.step, Step::Ask | Step::Failed(_));
        if asking && !self.removing {
            let zone = Rect::from_min_size(pos2(x, y + 112.0), vec2(260.0, 32.0));
            let r = check(ui, zone, self.desktop, true, "Raccourci sur le Bureau");
            tickbox(ui, pos2(x + 10.0, zone.center().y), self.desktop, true, &r);
            left(ui, pos2(x + 32.0, zone.center().y), "Raccourci sur le Bureau", text(15.0), pal().ink);
            if r.clicked() {
                self.desktop = !self.desktop;
            }
        }
        let ctx = ui.ctx().clone();
        let close = || ctx.send_viewport_cmd(ViewportCommand::Close);
        let (main, other) = match (&self.step, self.removing) {
            (Step::Working(_), _) => {
                ui.painter().rect_filled(foot, 0.0, YELLOW);
                left(ui, pos2(x, foot.center().y), "Un instant…", strong(16.0), ON);
                return;
            }
            (Step::Done(_), true) => ("Fermer", None),
            (Step::Done(_), false) => ("Ouvrir Balai", None),
            (_, true) => ("Désinstaller", Some("Garder")),
            (_, false) => (if update { "Mettre à jour" } else { "Installer" }, None),
        };
        let zone = Rect::from_min_max(pos2(foot.left(), foot.center().y - 21.0), pos2(foot.right() - 20.0, foot.bottom()));
        let (go, keep) = inside(ui, zone, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                (primary(ui, "", main).clicked(), other.is_some_and(|o| secondary(ui, "", o).clicked()))
            })
            .inner
        });
        if keep {
            close();
        }
        if go {
            match &self.step {
                Step::Done(_) if self.removing => close(),
                Step::Done(exe) => match std::process::Command::new(exe).spawn() {
                    Ok(_) => close(),
                    Err(e) => self.step = Step::Failed(e.to_string()),
                },
                _ => self.start(&ctx),
            }
        }
    }
}

impl eframe::App for Setup {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        theme::follow(ui.ctx(), self.dark);
        if let Step::Working(rx) = &self.step
            && let Ok(r) = rx.try_recv()
        {
            self.step = match r {
                Ok(exe) => Step::Done(exe),
                Err(e) => Step::Failed(format!("{e:#}")),
            };
        }
        CentralPanel::default().frame(Frame::new().fill(pal().bg)).show(ui, |ui| {
            let area = ui.max_rect();
            broom(ui.painter(), pos2(area.left() + 27.0, area.top() + BAR / 2.0 + 14.0), 29.0, 0.3, pal().ink);
            let step = std::mem::discriminant(&self.step);
            ui.set_opacity(ease(appear(ui, "etape", step, 0.2)));
            self.body(ui, area);
        });
        captions(ui, Vec::new());
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.removing && matches!(self.step, Step::Done(_)) {
            let _ = install::erase_after_exit(&self.at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::accesskit::Role;
    use egui_kittest::{Harness, kittest::Queryable};

    #[test]
    fn window_installs_then_removes() {
        let root = std::env::temp_dir().join(format!("balai-fenetre-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/captures");
        std::fs::create_dir_all(&out).unwrap();
        for (removing, button, done) in [(false, "Installer", "Ouvrir Balai"), (true, "Désinstaller", "Fermer")] {
            let at = Places::trial_for_tests(&root);
            let place = at.clone();
            let mut h = Harness::builder().with_size(SIZE).build_eframe(move |cc| Setup::new(cc, place, removing));
            h.run_steps(5);
            h.render().unwrap().save(out.join(format!("s-{}.png", if removing { 3 } else { 1 }))).unwrap();
            h.get_by_role_and_label(Role::Button, button).click();
            let t = std::time::Instant::now();
            while h.query_by_role_and_label(Role::Button, done).is_none() {
                h.run_steps(1);
                if let Step::Failed(e) = &h.state().step {
                    panic!("{e}");
                }
                assert!(t.elapsed().as_secs() < 20);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            h.run_steps(5);
            h.render().unwrap().save(out.join(format!("s-{}.png", if removing { 4 } else { 2 }))).unwrap();
            assert!(at.installed());
        }
        let _ = std::fs::remove_dir_all(root);
        let _ = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).delete_subkey(r"Software\Balai-essai");
    }
}
