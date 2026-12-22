//! L'état de l'appli et les travaux en arrière-plan.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Instant;

use balai_core::advice::{self, Action, Cat, Item, Node, Verdict};
use balai_core::clean::{self, Target};
use balai_core::drives::{self, Drive};
use balai_core::scan::{self, NONE, Progress, Tree};
use balai_core::{clues::Clues, human, trash, twins};
use eframe::egui::{self, Ui};

use crate::{system, theme, tips};

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Home,
    Clean,
    Files,
    Map,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Confirm {
    Clean,
    Trash,
    Hibernation,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Sort {
    Name,
    Advice,
    Used,
    Size,
}

pub struct Spot {
    pub target: Target,
    pub size: u64,
    pub ticked: bool,
}

pub struct Results {
    pub tree: Tree,
    pub items: Vec<Item>,
    pub spots: Vec<Spot>,
    pub denied: u64,
    /// Le type qui domine dans chaque dossier, pour colorer la carte.
    pub cats: HashMap<u32, Cat>,
}

pub enum Done {
    /// `None` : arrêtée en route.
    Scanned(Option<Box<Results>>),
    Cleaned { freed: u64, kept: usize, sizes: Vec<u64> },
    Trashed { gone: Vec<(Node, bool)>, bin: u64, error: Option<String>, last: usize },
    Hibernation(bool),
}

/// Un nettoyage en cours.
pub struct Cleaning {
    pub names: Vec<&'static str>,
    /// L'endroit en cours, dans `names`.
    pub at: Arc<AtomicUsize>,
    pub total: u64,
    /// Octets déjà partis, pour l'affichage.
    pub swept: u64,
    done: Arc<AtomicU64>,
    roots: Vec<PathBuf>,
    free: u64,
}

fn free_on(roots: &[PathBuf]) -> u64 {
    roots.iter().filter_map(|r| drives::free(r)).sum()
}

impl Cleaning {
    /// Windows efface un gros dossier sans dire où il en est : entre deux éléments, c'est la
    /// place libre qui le dit. Elle peut baisser si une autre appli écrit, la barre jamais.
    pub fn look(&mut self) {
        let gained = free_on(&self.roots).saturating_sub(self.free);
        self.swept = self.swept.max(self.done.load(Relaxed)).max(gained).min(self.total);
    }
}

pub struct App {
    pub dark: bool,
    pub cleaning: Option<Cleaning>,
    pub drives: Vec<(Drive, bool)>,
    targets: Vec<Target>,
    pub admin: bool,
    pub progress: Arc<Progress>,
    pub job: Option<(&'static str, Receiver<Done>)>,
    pub results: Option<Box<Results>>,
    pub tab: Tab,
    pub filter: Option<Verdict>,
    pub cat: Option<Cat>,
    pub search: String,
    /// La colonne, et du plus grand au plus petit.
    pub sort: (Sort, bool),
    /// Numéros dans `Results::items`.
    pub picked: HashSet<usize>,
    /// Dossier ouvert dans l'onglet Dossiers. `None` : la liste des disques.
    pub at: Option<u32>,
    /// D'où la carte zoome.
    pub zoom: Option<egui::Rect>,
    pub confirm: Option<Confirm>,
    pub toast: Option<(String, bool, Instant)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, drives: Vec<Drive>, targets: Vec<Target>) -> Self {
        theme::install(&cc.egui_ctx);
        #[cfg(not(test))]
        crate::titlebar::install_on(cc);
        let dark = !cfg!(test) && system::dark();
        Self {
            dark,
            cleaning: None,
            // Une clé USB n'est analysée que si on la coche.
            drives: drives.into_iter().map(|d| (d.clone(), !d.removable)).collect(),
            targets,
            admin: system::is_admin(),
            progress: Arc::default(),
            job: None,
            results: None,
            tab: Tab::Home,
            filter: None,
            cat: None,
            search: String::new(),
            sort: (Sort::Size, true),
            picked: HashSet::new(),
            at: None,
            zoom: None,
            confirm: None,
            toast: None,
        }
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), false, Instant::now()));
    }

    pub fn fail(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), true, Instant::now()));
    }

    fn start(&mut self, ctx: &egui::Context, label: &'static str, work: impl FnOnce() -> Done + Send + 'static) {
        if self.job.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
        self.toast = None;
        self.job = Some((label, rx));
    }

    pub fn analyse(&mut self, ctx: &egui::Context) {
        let roots: Vec<PathBuf> = self.drives.iter().filter(|d| d.1).map(|d| d.0.root.clone()).collect();
        if roots.is_empty() || self.job.is_some() {
            return;
        }
        self.results = None;
        self.picked.clear();
        self.at = None;
        self.zoom = None;
        (self.tab, self.filter, self.cat) = (Tab::Home, None, None);
        self.search.clear();
        self.progress = Arc::default();
        let (progress, targets, admin) = (self.progress.clone(), self.targets.clone(), self.admin);
        self.start(ctx, "Analyse…", move || {
            let tree = scan::scan(&roots, &progress);
            if progress.stop.load(Relaxed) {
                return Done::Scanned(None);
            }
            let mut items = advice::items(&tree, &Clues::load(), balai_core::now());
            progress.step.store(1, Relaxed);
            twins::duplicates(&mut items, &progress.stop);
            progress.step.store(2, Relaxed);
            twins::extracted(&tree, &mut items);
            if progress.stop.load(Relaxed) {
                return Done::Scanned(None);
            }
            progress.step.store(3, Relaxed);
            let spots = targets
                .into_iter()
                .map(|target| {
                    let size = clean::measure(&target);
                    Spot { size, ticked: target.ticked && size > 0 && (admin || !target.admin), target }
                })
                .collect();
            let denied = progress.denied.load(Relaxed);
            Done::Scanned(Some(Box::new(Results { cats: dominant(&tree, &items), tree, items, spots, denied })))
        });
    }

    pub fn clean_ticked(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.results else { return };
        let spots: Vec<(Target, bool)> = r.spots.iter().map(|s| (s.target.clone(), s.ticked)).collect();
        let ticked = || r.spots.iter().filter(|s| s.ticked);
        let roots: Vec<PathBuf> = self.drives.iter().map(|d| d.0.root.clone()).collect();
        let c = Cleaning {
            names: ticked().map(|s| s.target.name).collect(),
            total: ticked().map(|s| s.size).sum(),
            free: free_on(&roots),
            roots,
            at: Arc::default(),
            swept: 0,
            done: Arc::default(),
        };
        let (at, done) = (c.at.clone(), c.done.clone());
        self.start(ctx, "Nettoyage…", move || {
            let (mut freed, mut kept) = (0, 0);
            for (t, _) in spots.iter().filter(|s| s.1) {
                let r = clean::clean(t, &done);
                at.fetch_add(1, Relaxed);
                freed += r.freed;
                kept += r.kept;
            }
            Done::Cleaned { freed, kept, sizes: spots.iter().map(|s| clean::measure(&s.0)).collect() }
        });
        self.cleaning = Some(c);
    }

    pub fn trash_picked(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.results else { return };
        let picked: Vec<&Item> = self.picked.iter().map(|&i| &r.items[i]).collect();
        let safe = advice::safe_together(&picked);
        let last = safe.iter().filter(|s| !**s).count();
        let going = picked.iter().zip(safe).filter(|p| p.1);
        let (nodes, paths): (Vec<Node>, Vec<PathBuf>) = going.map(|(i, _)| (i.node, i.path.clone())).unzip();
        self.start(ctx, "Mise à la corbeille…", move || {
            let (gone, error) = match trash::trash(&paths) {
                Ok(g) => (g, None),
                Err(e) => (vec![false; paths.len()], Some(format!("{e:#}"))),
            };
            Done::Trashed { gone: nodes.into_iter().zip(gone).collect(), bin: trash::bin_size(), error, last }
        });
    }

    pub fn hibernation_off(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.results else { return };
        let Some(i) = r.items.iter().find(|i| i.advice.action == Action::Hibernation) else { return };
        let file = i.path.clone();
        self.start(ctx, "J'attends l'accord de Windows…", move || Done::Hibernation(system::hibernation_off(&file)));
    }

    /// Suit un conseil du bilan.
    pub fn follow(&mut self, go: tips::Go, r: &mut Results) {
        match go {
            tips::Go::Spot(i) => {
                r.spots[i].ticked = r.spots[i].size > 0;
                self.tab = Tab::Clean;
            }
            tips::Go::Files(v, c) => {
                (self.tab, self.filter, self.cat) = (Tab::Files, Some(v), c);
                self.search.clear();
            }
            tips::Go::Hibernation => self.confirm = Some(Confirm::Hibernation),
        }
    }

    fn finished(&mut self, done: Done) {
        match done {
            Done::Scanned(None) => self.say("Analyse arrêtée."),
            Done::Scanned(Some(r)) => self.results = Some(r),
            Done::Hibernation(false) => self.fail("La veille prolongée est toujours active : Windows n'a pas donné son accord."),
            Done::Hibernation(true) => {
                let Some(r) = &mut self.results else { return };
                self.picked.clear();
                if let Some(i) = r.items.iter().position(|i| i.advice.action == Action::Hibernation) {
                    let item = r.items.remove(i);
                    if let Node::File(f) = item.node {
                        r.tree.forget_file(f);
                    }
                    self.say(format!("{} libérés. Pour la remettre : « powercfg /hibernate on ».", human(item.size)));
                }
            }
            Done::Cleaned { freed, kept, sizes } => {
                if let Some(r) = &mut self.results {
                    for (s, size) in r.spots.iter_mut().zip(sizes) {
                        s.size = size;
                        s.ticked = false;
                    }
                }
                let mut text = format!("{} libérés.", human(freed));
                if kept > 0 {
                    text += &format!(
                        " {kept} élément{} en cours d'utilisation laissé{} en place : ferme tes applis et recommence.",
                        plural(kept),
                        plural(kept)
                    );
                }
                self.say(text);
            }
            Done::Trashed { gone, bin, error, last } => {
                self.picked.clear();
                let Some(r) = &mut self.results else { return };
                let (mut size, mut kept) = (0, 0);
                for (node, ok) in gone {
                    if !ok {
                        kept += 1;
                        continue;
                    }
                    if let Some(i) = r.items.iter().position(|i| i.node == node) {
                        size += r.items.remove(i).size;
                    }
                    match node {
                        Node::File(i) => r.tree.forget_file(i),
                        Node::Dir(d) => r.tree.forget_dir(d),
                    }
                }
                for s in r.spots.iter_mut().filter(|s| s.target.bin) {
                    s.size = bin;
                }
                // La preuve d'un conseil a pu partir : il ne tient plus.
                for i in &mut r.items {
                    if i.advice.proof.as_deref().is_some_and(|p| !p.exists()) {
                        i.advice.proof = None;
                        i.advice.verdict = Verdict::Check;
                        i.advice.reason = "C'est maintenant ton seul exemplaire.".into();
                    }
                }
                if let Some(e) = error {
                    self.fail(format!("Windows a refusé : {e}"));
                } else if last > 0 {
                    self.say(format!(
                        "{} mis à la corbeille. {last} élément{} gardé{} : c'était ton dernier exemplaire.",
                        human(size), plural(last), plural(last)
                    ));
                } else if kept > 0 {
                    self.fail(format!(
                        "{} mis à la corbeille. {kept} élément{} resté{} en place (ouvert, ou refusé par Windows).",
                        human(size), plural(kept), plural(kept)
                    ));
                } else {
                    self.say(format!("{} mis à la corbeille. Vide-la dans Nettoyage pour récupérer la place.", human(size)));
                }
            }
        }
        for new in drives::list() {
            if let Some(d) = self.drives.iter_mut().find(|d| d.0.root == new.root) {
                d.0 = new;
            }
        }
    }
}

/// Remonte la taille de chaque élément vers ses dossiers, et garde le type le plus lourd.
fn dominant(tree: &Tree, items: &[Item]) -> HashMap<u32, Cat> {
    let mut sums: HashMap<u32, HashMap<Cat, u64>> = HashMap::new();
    for i in items {
        let mut d = match i.node {
            Node::Dir(d) => d,
            Node::File(f) => tree.files[f].dir,
        };
        while d != NONE {
            *sums.entry(d).or_default().entry(i.cat).or_default() += i.size;
            d = tree.dir(d).parent;
        }
    }
    sums.into_iter().filter_map(|(d, s)| Some((d, s.into_iter().max_by_key(|x| (x.1, x.0))?.0))).collect()
}

pub fn plural(n: usize) -> &'static str {
    if n > 1 { "s" } else { "" }
}

impl eframe::App for App {
    fn logic(&mut self, _: &egui::Context, _: &mut eframe::Frame) {
        if let Some((_, rx)) = &self.job {
            match rx.try_recv() {
                Ok(done) => {
                    self.job = None;
                    self.cleaning = None;
                    self.finished(done);
                }
                Err(TryRecvError::Disconnected) => {
                    self.job = None;
                    self.cleaning = None;
                    self.fail("L'opération s'est interrompue.");
                }
                Err(TryRecvError::Empty) => {}
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.show(ui);
    }
}

#[cfg(test)]
#[path = "ui_tests.rs"]
mod ui_tests;
