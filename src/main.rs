#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod install;
mod logo;
mod motion;
mod system;
mod theme;
mod tips;
mod titlebar;
mod treemap;
mod views;
mod widgets;

use std::sync::Arc;

use balai_core::{clean, drives};
use eframe::egui;

fn window(title: &str) -> egui::ViewportBuilder {
    let icon = egui::IconData { rgba: logo::logo_rgba(64), width: 64, height: 64 };
    egui::ViewportBuilder::default().with_title(title).with_icon(Arc::new(icon))
}

fn main() -> eframe::Result {
    let mode = install::mode();
    if mode != install::Mode::App {
        let removing = mode == install::Mode::Uninstall;
        let options = eframe::NativeOptions {
            viewport: window(if removing { "Désinstaller Balai" } else { "Installer Balai" })
                .with_inner_size(views::setup::SIZE)
                .with_resizable(false)
                .with_maximize_button(false),
            centered: true,
            ..Default::default()
        };
        return eframe::run_native(
            "Installation de Balai",
            options,
            Box::new(move |cc| Ok(Box::new(views::setup::Setup::new(cc, install::Places::real()?, removing)))),
        );
    }
    let options = eframe::NativeOptions {
        viewport: window("Balai").with_inner_size([1240.0, 800.0]).with_min_inner_size([1020.0, 660.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Balai",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc, drives::list(), clean::targets())))),
    )
}
