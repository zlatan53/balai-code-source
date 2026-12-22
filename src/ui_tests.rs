//! Pilote la vraie interface (sans fenêtre). Les images vont dans target/captures.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use balai_core::advice::{Action, Cat, Node, Verdict};
use balai_core::clean::{Target, targets};
use balai_core::drives::{self, Drive};
use balai_core::scan::BIG;
use eframe::egui::{Key, Modifiers, accesskit::Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use super::{App, Cleaning, Confirm, Done, Sort, Tab};
use crate::views::select;

/// Un faux disque. Pas dans le dossier temporaire : il est protégé, rien n'y serait cochable.
struct Disk(PathBuf);
impl Disk {
    fn new(name: &str) -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(format!("essai-{}-{name}", std::process::id()));
        for (f, size) in [
            (r"projet\target\debug\gros.bin", 4 * BIG),
            (r"projet\target\CACHEDIR.TAG", 0),
            (r"Users\moi\Videos\vacances.mkv", 3 * BIG),
            (r"Users\moi\Videos\copie de vacances.mkv", 3 * BIG),
            (r"Users\moi\Downloads\archive avec un nom vraiment très long, bien trop long pour tenir sur la ligne.7z", 2 * BIG),
            (r"SteamLibrary\steamapps\common\Un jeu\data.pak", 2 * BIG),
            (r"pagefile.sys", BIG),
            (r"Users\moi\Documents\note.txt", 1200),
            (r"cache\vieux", 5000),
        ] {
            let p = root.join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::File::create(p).unwrap().set_len(size).unwrap();
        }
        Self(root)
    }
}
impl Drop for Disk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

type H = Harness<'static, App>;

fn start(drives: Vec<Drive>, targets: Vec<Target>) -> H {
    let mut h = Harness::builder().with_size(vec2(1240.0, 800.0)).with_step_dt(1.0 / 30.0).build_eframe(move |cc| {
        let mut app = App::new(cc, drives, targets);
        app.admin = false;
        app
    });
    h.run_steps(3);
    h
}

fn launch(d: &Disk) -> H {
    let root = d.0.clone();
    let drive = Drive { root: root.clone(), label: "Essai".into(), total: 4 << 30, free: 1 << 30, removable: false };
    let usb = Drive { root: "Z:\\".into(), label: "Clé".into(), total: 32 << 30, free: 20 << 30, removable: true };
    let cache = || vec![root.join("cache")];
    let targets = vec![
        Target { id: "web", name: "Cache d'essai", note: "Une note.", places: cache(), ticked: true, ..Default::default() },
        Target { id: "update", name: "Réservé", note: "Une autre note.", places: cache(), ticked: true, admin: true, ..Default::default() },
    ];
    start(vec![drive, usb], targets)
}

fn settle(h: &mut H) {
    let t = Instant::now();
    loop {
        h.run_steps(2);
        if h.state().job.is_none() {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(120), "bloqué");
        std::thread::sleep(Duration::from_millis(10));
    }
    // Le temps que les animations se terminent.
    h.run_steps(70);
}

fn press(h: &mut H, role: Role, what: &str, fits: impl Fn(&str) -> bool) {
    h.get_all_by_role(role)
        .find(|n| n.accesskit_node().label().is_some_and(|l| fits(&l)))
        .unwrap_or_else(|| panic!("« {what} » absent"))
        .click();
    settle(h);
}

fn click(h: &mut H, label: &str) {
    press(h, Role::Button, label, |l| l == label);
}

fn toggle(h: &mut H, end: &str) {
    press(h, Role::CheckBox, end, |l| l.ends_with(end));
}

fn shot(h: &mut H, name: &str) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/captures");
    fs::create_dir_all(&dir).unwrap();
    h.render().unwrap().save(dir.join(format!("{name}.png"))).unwrap();
}

#[test]
fn analyse_then_clean() {
    let d = Disk::new("nettoyage");
    let mut h = launch(&d);
    settle(&mut h);
    shot(&mut h, "1-accueil");
    click(&mut h, "Analyser");
    assert!(h.state().tab == Tab::Home);
    click(&mut h, "Nettoyage");
    // Sans droits administrateur, ce qui les demande n'est pas coché.
    let ticks: Vec<bool> = h.state().results.as_ref().unwrap().spots.iter().map(|s| s.ticked).collect();
    assert_eq!(ticks, [true, false]);

    // Rien ne part avant la confirmation.
    click(&mut h, "Nettoyer");
    assert!(h.state().confirm == Some(Confirm::Clean) && d.0.join("cache/vieux").exists());
    shot(&mut h, "3-confirmer");
    click(&mut h, "Annuler");
    assert!(d.0.join("cache/vieux").exists());
    toggle(&mut h, "Cache d'essai");
    assert!(!h.state().results.as_ref().unwrap().spots[0].ticked);
    toggle(&mut h, "Cache d'essai");
    click(&mut h, "Nettoyer");
    click(&mut h, "Effacer");
    assert!(!d.0.join("cache/vieux").exists() && d.0.join("cache").exists());
    assert!(h.state().toast.as_ref().unwrap().0.contains("libérés"));
    // Le reste du disque n'a pas bougé.
    assert!(d.0.join("Users/moi/Videos/vacances.mkv").exists() && d.0.join("projet/target/debug/gros.bin").exists());
}

#[test]
fn search_filter_and_sort() {
    let d = Disk::new("tri");
    let mut h = launch(&d);
    click(&mut h, "Analyser");
    click(&mut h, "Gros fichiers");
    let r = h.state().results.as_ref().unwrap();
    let names = |search: &str, v, c, sort| -> Vec<&str> {
        select(&r.items, search, v, c, sort).into_iter().map(|i| r.items[i].name.as_str()).collect()
    };
    let by_size = names("", None, None, (Sort::Size, true));
    assert_eq!((by_size[0], *by_size.last().unwrap()), ("target", "pagefile.sys"));
    assert_eq!(names("", None, None, (Sort::Size, false))[0], "pagefile.sys");
    assert!(names("", None, None, (Sort::Name, false))[0].starts_with("archive"));
    // Tous les mots comptent, dans le nom ou le dossier, sans tenir compte des majuscules.
    assert_eq!(names("VIDEOS copie", None, None, (Sort::Size, true)), ["copie de vacances.mkv"]);
    assert!(names("introuvable", None, None, (Sort::Size, true)).is_empty());
    assert_eq!(names("", None, Some(Cat::Game), (Sort::Size, true)), ["Un jeu"]);
    // Une seule des deux vidéos identiques est proposée.
    assert_eq!(names("vacances", Some(Verdict::Delete), None, (Sort::Size, true)).len(), 1);

    // Ctrl+F mène à la recherche.
    h.key_press_modifiers(Modifiers::CTRL, Key::F);
    h.run_steps(2);
    h.event(eframe::egui::Event::Text("introuvable".into()));
    settle(&mut h);
    assert_eq!(h.state().search, "introuvable");
    shot(&mut h, "4-rien");
    click(&mut h, "Effacer la recherche");
    click(&mut h, "Trier par Nom");
    assert!(h.state().sort == (Sort::Name, false));
    click(&mut h, "Trier par Nom");
    assert!(h.state().sort == (Sort::Name, true));
}

#[test]
fn big_files_and_map() {
    let d = Disk::new("gros");
    let mut h = launch(&d);
    click(&mut h, "Analyser");
    click(&mut h, "Gros fichiers");
    toggle(&mut h, r"\vacances.mkv");
    toggle(&mut h, r"\copie de vacances.mkv");
    // Un jeu n'est pas cochable : on le désinstalle.
    let r = h.state().results.as_ref().unwrap();
    assert!(r.items.iter().find(|i| i.name == "Un jeu").unwrap().advice.action == Action::Uninstall);
    assert_eq!(h.state().picked.len(), 2);
    click(&mut h, "Mettre à la corbeille");
    assert!(h.state().confirm == Some(Confirm::Trash));
    shot(&mut h, "5-corbeille");
    click(&mut h, "Annuler");

    // La corbeille est simulée ici : les tests ne remplissent pas celle de Windows.
    let app = h.state_mut();
    let r = app.results.as_ref().unwrap();
    let (before, n) = (r.tree.dir(0).size, r.items.len());
    let of = |name: &str| r.items.iter().find(|i| i.name == name).unwrap().node;
    let (video, target) = (of("vacances.mkv"), of("target"));
    assert!(matches!(video, Node::File(_)) && matches!(target, Node::Dir(_)));
    app.finished(Done::Trashed { gone: vec![(video, true), (target, false)], bin: 0, error: None, last: 0 });
    let r = app.results.as_ref().unwrap();
    assert_eq!((r.items.len(), r.tree.dir(0).size), (n - 1, before - 3 * BIG));
    assert!(app.toast.as_ref().unwrap().1, "un élément est resté : il faut le dire");

    click(&mut h, "Carte du disque");
    assert_eq!(h.state().at, Some(0));
    click(&mut h, "Ouvrir projet");
    assert_ne!(h.state().at, Some(0));
    shot(&mut h, "6-carte-dossier");
    click(&mut h, "Remonter d'un dossier");
    assert_eq!(h.state().at, Some(0));
}

#[test]
fn progress_never_goes_back() {
    let d = Disk::new("progres");
    let mut h = launch(&d);
    click(&mut h, "Analyser");
    click(&mut h, "Nettoyage");
    // Un nettoyage arrêté en plein milieu : le canal reste ouvert, rien n'est effacé.
    let (tx, rx) = std::sync::mpsc::channel();
    let app = h.state_mut();
    app.job = Some(("Nettoyage…", rx));
    let done = Arc::new(AtomicU64::new(40 << 20));
    let names = vec!["Cache d'essai", "Un autre cache"];
    app.cleaning = Some(Cleaning { names, at: Arc::default(), total: 100 << 20, swept: 0, done: done.clone(), roots: vec![], free: 0 });
    h.run_steps(30);
    assert_eq!(h.state().cleaning.as_ref().unwrap().swept, 40 << 20);
    shot(&mut h, "7-progression");
    done.store(10 << 20, Relaxed);
    h.run_steps(5);
    assert_eq!(h.state().cleaning.as_ref().unwrap().swept, 40 << 20);
    done.store(500 << 20, Relaxed);
    h.run_steps(5);
    assert_eq!(h.state().cleaning.as_ref().unwrap().swept, 100 << 20);
    tx.send(Done::Cleaned { freed: 100 << 20, kept: 0, sizes: vec![0, 0] }).unwrap();
    settle(&mut h);
    assert!(h.state().cleaning.is_none() && h.state().toast.is_some());
}

#[test]
fn dark_mode_switches_both_ways() {
    let d = Disk::new("sombre");
    let mut h = launch(&d);
    click(&mut h, "Mode sombre");
    assert!(h.state().dark && crate::theme::pal().dark == 1.0);
    shot(&mut h, "8-sombre-accueil");
    click(&mut h, "Analyser");
    click(&mut h, "Nettoyage");
    click(&mut h, "Nettoyer");
    shot(&mut h, "8-sombre-confirmer");
    click(&mut h, "Annuler");
    click(&mut h, "Mode clair");
    assert!(!h.state().dark && crate::theme::pal().dark == 0.0);
}

/// Le vrai disque, pour juger le rendu : `cargo test -- --ignored real`. Ne supprime rien.
#[test]
#[ignore]
fn real_disk_screenshots() {
    let mut h = start(drives::list(), targets());
    // Les vrais noms de fichiers peuvent contenir n'importe quel caractère.
    h.ctx.set_missing_glyph_policy(eframe::egui::epaint::text::MissingGlyphPolicy::Tofu);
    settle(&mut h);
    shot(&mut h, "vrai-0-accueil");
    h.get_all_by_role(Role::Button).find(|n| n.accesskit_node().label().as_deref() == Some("Analyser")).unwrap().click();
    h.run_steps(40);
    std::thread::sleep(Duration::from_millis(2500));
    h.run_steps(20);
    shot(&mut h, "vrai-1-analyse");
    while h.state().job.is_some() {
        h.run_steps(1);
        std::thread::sleep(Duration::from_millis(10));
    }
    h.run_steps(5);
    shot(&mut h, "vrai-1b-repli");
    settle(&mut h);
    shot(&mut h, "vrai-2-bilan");
    h.set_size(vec2(1020.0, 660.0));
    h.run_steps(70);
    shot(&mut h, "vrai-6-petit-bilan");
    click(&mut h, "Gros fichiers");
    shot(&mut h, "vrai-7-petit-fichiers");
    h.set_size(vec2(1240.0, 800.0));
    for (tab, name) in [("Nettoyage", "vrai-3-nettoyage"), ("Gros fichiers", "vrai-4-fichiers"), ("Carte du disque", "vrai-5-carte")] {
        click(&mut h, tab);
        shot(&mut h, name);
    }
    click(&mut h, "Mode sombre");
    for (tab, name) in [("Bilan", "nuit-2-bilan"), ("Nettoyage", "nuit-3-nettoyage"), ("Gros fichiers", "nuit-4-fichiers"), ("Carte du disque", "nuit-5-carte")] {
        click(&mut h, tab);
        shot(&mut h, name);
    }
}

/// Un seul gros dossier : Windows l'efface sans rien dire, la barre doit avancer quand même.
/// `cargo test -- --ignored big_folder` (écrit 640 Mo dans target, puis les efface).
#[test]
#[ignore]
fn big_folder_moves_the_bar() {
    let d = Disk::new("barre");
    let big = d.0.join("cache").join("un seul dossier");
    fs::create_dir_all(&big).unwrap();
    let block = vec![7u8; 32 << 10];
    for i in 0..20_000 {
        fs::write(big.join(i.to_string()), &block).unwrap();
    }
    let mut h = launch(&d);
    click(&mut h, "Analyser");
    click(&mut h, "Nettoyage");
    click(&mut h, "Nettoyer");
    h.get_all_by_role(Role::Button).find(|n| n.accesskit_node().label().as_deref() == Some("Effacer")).unwrap().click();
    h.run_steps(2);
    let mut seen = Vec::new();
    while let Some(c) = &h.state().cleaning {
        seen.push((c.swept * 100 / c.total) as u32);
        std::thread::sleep(Duration::from_millis(30));
        h.run_steps(1);
    }
    seen.dedup();
    println!("{seen:?}");
    assert!(!big.exists() && seen.is_sorted());
    assert!(seen.iter().filter(|p| (5..95).contains(*p)).count() >= 3, "la barre a sauté : {seen:?}");
}
