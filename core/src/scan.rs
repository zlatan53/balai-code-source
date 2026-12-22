//! Mesurer un disque : tous les dossiers, et les fichiers assez gros pour compter.
//!
//! Plusieurs fils se partagent une pile de dossiers à lire. Un dossier reçoit son numéro après
//! celui de son parent : une passe à l'envers suffit donc pour additionner les tailles.

use std::ffi::OsString;
use std::fs::Metadata;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex};

use windows::Win32::Storage::FileSystem::GetCompressedFileSizeW;
use windows::core::HSTRING;

/// En dessous, un fichier compte dans son dossier mais n'est pas listé.
pub const BIG: u64 = 50 * 1024 * 1024;
pub const NONE: u32 = u32::MAX;

pub struct Dir {
    pub name: OsString,
    pub parent: u32,
    first: u32,
    next: u32,
    /// Avec tout ce qu'il contient.
    pub size: u64,
    pub files: u64,
    pub when: u64,
    /// Contient `CACHEDIR.TAG`, le marqueur standard des dossiers qu'un outil sait refaire.
    pub cache: bool,
    /// Contient `package.json`.
    pub package: bool,
}

pub struct Big {
    pub name: OsString,
    pub dir: u32,
    pub size: u64,
    pub when: u64,
    /// Dernière ouverture connue. Un simple listage peut la rajeunir : seule une date ancienne
    /// prouve quelque chose.
    pub used: u64,
}

#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    /// Dossiers que Windows ne nous laisse pas lire.
    pub denied: AtomicU64,
    pub stop: AtomicBool,
    /// Où on en est, pour l'affichage.
    pub step: AtomicU8,
}

pub struct Tree {
    pub dirs: Vec<Dir>,
    /// Triés par dossier.
    pub files: Vec<Big>,
    pub roots: Vec<u32>,
}

struct Work {
    dirs: Vec<Dir>,
    files: Vec<Big>,
    todo: Vec<(u32, PathBuf)>,
    /// Dossiers en cours de lecture : ils peuvent encore en ajouter à la pile.
    busy: usize,
}

fn dir(name: OsString, parent: u32) -> Dir {
    Dir { name, parent, first: NONE, next: NONE, size: 0, files: 0, when: 0, cache: false, package: false }
}

/// La place vraiment prise sur le disque.
fn on_disk(path: impl FnOnce() -> PathBuf, m: &Metadata) -> u64 {
    // Fichiers OneDrive restés en ligne : une taille affichée, mais rien sur le disque.
    const ONLINE: u32 = 0x1000 | 0x4_0000 | 0x40_0000;
    const COMPRESSED_OR_SPARSE: u32 = 0x800 | 0x200;
    let a = m.file_attributes();
    if a & ONLINE != 0 {
        return 0;
    }
    if a & COMPRESSED_OR_SPARSE != 0 {
        let mut high = 0u32;
        let low = unsafe { GetCompressedFileSizeW(&HSTRING::from(path().as_os_str()), Some(&mut high)) };
        let size = (high as u64) << 32 | low as u64;
        if low != u32::MAX && size <= m.len() {
            return size;
        }
    }
    m.len()
}

pub fn scan(roots: &[PathBuf], progress: &Progress) -> Tree {
    let mut w = Work { dirs: Vec::new(), files: Vec::new(), todo: Vec::new(), busy: 0 };
    for r in roots {
        w.todo.push((w.dirs.len() as u32, r.clone()));
        w.dirs.push(dir(r.clone().into(), NONE));
    }
    let shared = (Mutex::new(w), Condvar::new());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(4, 24);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| worker(&shared, progress));
        }
    });
    let Work { dirs, files, .. } = shared.0.into_inner().unwrap();
    Tree::build(dirs, files, roots.len() as u32)
}

fn worker((lock, wake): &(Mutex<Work>, Condvar), progress: &Progress) {
    loop {
        let (id, path) = {
            let mut w = lock.lock().unwrap();
            loop {
                if progress.stop.load(Relaxed) {
                    wake.notify_all();
                    return;
                }
                if let Some(next) = w.todo.pop() {
                    w.busy += 1;
                    break next;
                }
                if w.busy == 0 {
                    wake.notify_all();
                    return;
                }
                w = wake.wait(w).unwrap();
            }
        };
        let mut me = dir(OsString::new(), NONE);
        let (mut subs, mut bigs) = (Vec::new(), Vec::new());
        match std::fs::read_dir(&path) {
            Err(_) => {
                progress.denied.fetch_add(1, Relaxed);
            }
            Ok(entries) => {
                for e in entries.flatten() {
                    // Sous Windows, ces deux appels ne relisent pas le disque.
                    let (Ok(kind), Ok(m)) = (e.file_type(), e.metadata()) else { continue };
                    // Un lien mène ailleurs : le suivre compterait deux fois, ou tournerait en rond.
                    if kind.is_symlink() {
                        continue;
                    }
                    let name = e.file_name();
                    if kind.is_dir() {
                        subs.push(name);
                        continue;
                    }
                    me.cache |= name == "CACHEDIR.TAG";
                    me.package |= name == "package.json";
                    let (size, when) = (on_disk(|| e.path(), &m), crate::when(&m));
                    me.size += size;
                    me.files += 1;
                    me.when = me.when.max(when);
                    if size >= BIG {
                        let used = m.accessed().map_or(0, crate::secs).max(when);
                        bigs.push(Big { name, dir: id, size, when, used });
                    }
                }
            }
        }
        progress.files.fetch_add(me.files, Relaxed);
        progress.bytes.fetch_add(me.size, Relaxed);

        let mut w = lock.lock().unwrap();
        let d = &mut w.dirs[id as usize];
        (d.size, d.files, d.when, d.cache, d.package) = (me.size, me.files, me.when, me.cache, me.package);
        w.files.append(&mut bigs);
        for name in subs {
            let child = w.dirs.len() as u32;
            w.todo.push((child, path.join(&name)));
            w.dirs.push(dir(name, id));
        }
        w.busy -= 1;
        // Réveiller les autres seulement s'il y a du nouveau : à lire, ou plus rien du tout.
        let news = !w.todo.is_empty() || w.busy == 0;
        drop(w);
        if news {
            wake.notify_all();
        }
    }
}

impl Tree {
    fn build(mut dirs: Vec<Dir>, mut files: Vec<Big>, roots: u32) -> Self {
        for i in (roots as usize..dirs.len()).rev() {
            let (size, count, when, parent) = (dirs[i].size, dirs[i].files, dirs[i].when, dirs[i].parent);
            let p = &mut dirs[parent as usize];
            p.size += size;
            p.files += count;
            p.when = p.when.max(when);
            let first = std::mem::replace(&mut p.first, i as u32);
            dirs[i].next = first;
        }
        files.sort_unstable_by_key(|f| f.dir);
        Self { dirs, files, roots: (0..roots).collect() }
    }

    pub fn dir(&self, id: u32) -> &Dir {
        &self.dirs[id as usize]
    }

    pub fn children(&self, id: u32) -> impl Iterator<Item = u32> + '_ {
        let some = |i: u32| (i != NONE).then_some(i);
        std::iter::successors(some(self.dir(id).first), move |&i| some(self.dir(i).next))
    }

    /// Les gros fichiers posés directement dans ce dossier (numéros dans `files`).
    pub fn files_in(&self, id: u32) -> std::ops::Range<usize> {
        self.files.partition_point(|f| f.dir < id)..self.files.partition_point(|f| f.dir <= id)
    }

    pub fn path(&self, id: u32) -> PathBuf {
        let d = self.dir(id);
        if d.parent == NONE { PathBuf::from(&d.name) } else { self.path(d.parent).join(&d.name) }
    }

    pub fn file_path(&self, i: usize) -> PathBuf {
        self.path(self.files[i].dir).join(&self.files[i].name)
    }

    fn subtract(&mut self, mut id: u32, size: u64, count: u64) {
        while id != NONE {
            let d = &mut self.dirs[id as usize];
            d.size = d.size.saturating_sub(size);
            d.files = d.files.saturating_sub(count);
            id = d.parent;
        }
    }

    /// Il vient d'être supprimé : les totaux suivent, sans tout remesurer.
    pub fn forget_file(&mut self, i: usize) {
        let size = std::mem::take(&mut self.files[i].size);
        self.subtract(self.files[i].dir, size, 1);
    }

    pub fn forget_dir(&mut self, id: u32) {
        let (size, count) = (self.dir(id).size, self.dir(id).files);
        self.subtract(id, size, count);
    }
}

/// Taille et date la plus récente d'un fichier ou d'un dossier, sans suivre les liens.
pub(crate) fn weigh(path: &Path, m: &Metadata) -> (u64, u64) {
    if !m.is_dir() {
        return (on_disk(|| path.into(), m), crate::when(m));
    }
    let (mut size, mut when) = (0, crate::when(m));
    for e in std::fs::read_dir(path).into_iter().flatten().flatten() {
        let Ok(m) = e.metadata() else { continue };
        if m.is_symlink() {
            continue;
        }
        let (s, w) = weigh(&e.path(), &m);
        size += s;
        when = when.max(w);
    }
    (size, when)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn totals_add_up_and_follow_deletions() {
        let root = std::env::temp_dir().join(format!("balai-{}-arbre", std::process::id()));
        for i in 0..40 {
            fs::create_dir_all(root.join(format!("d{i}/e/f"))).unwrap();
            fs::write(root.join(format!("d{i}/e/f/x")), vec![0; 100]).unwrap();
            fs::write(root.join(format!("d{i}/y")), vec![0; 10]).unwrap();
        }
        // Un gros fichier : la place est réservée sans rien écrire.
        fs::File::create(root.join("d3/e/gros.mkv")).unwrap().set_len(BIG + 5).unwrap();
        fs::write(root.join("d4/CACHEDIR.TAG"), b"").unwrap();

        let progress = Progress::default();
        let mut t = scan(std::slice::from_ref(&root), &progress);
        let all = 40 * 110 + BIG + 5;
        assert_eq!((t.dir(0).size, t.dir(0).files), (all, 82));
        assert_eq!(progress.bytes.load(Relaxed), all);
        assert_eq!(t.children(0).count(), 40);
        assert_eq!(t.children(0).map(|c| t.dir(c).size).sum::<u64>(), all);
        assert_eq!(t.children(0).filter(|&c| t.dir(c).cache).count(), 1);
        assert_eq!(t.file_path(0), root.join("d3/e/gros.mkv"));
        assert_eq!(t.files_in(t.files[0].dir), 0..1);
        assert!(t.files_in(0).is_empty());

        t.forget_file(0);
        assert_eq!((t.dir(0).size, t.dir(0).files), (40 * 110, 81));
        let d = t.children(0).next().unwrap();
        t.forget_dir(d);
        assert_eq!((t.dir(0).size, t.dir(d).size), (39 * 110, 0));

        progress.stop.store(true, Relaxed);
        assert_eq!(scan(std::slice::from_ref(&root), &progress).dir(0).size, 0);
        fs::remove_dir_all(root).unwrap();
    }
}
