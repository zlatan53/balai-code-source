//! Les preuves : deux fichiers identiques octet par octet, une archive dont le contenu est
//! déjà extrait quelque part.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle, SetFileTime};

use crate::advice::{Action, Cat, Item, Node, Verdict};
use crate::scan::Tree;

/// Ouvre sans marquer le fichier comme « utilisé aujourd'hui ».
fn open(p: &Path) -> std::io::Result<File> {
    const READ: u32 = 0x8000_0000;
    const WRITE_ATTRIBUTES: u32 = 0x100;
    let Ok(f) = File::options().access_mode(READ | WRITE_ATTRIBUTES).open(p) else { return File::open(p) };
    // Cette date spéciale veut dire « ne touche pas à la date d'accès ».
    let keep = FILETIME { dwLowDateTime: u32::MAX, dwHighDateTime: u32::MAX };
    let _ = unsafe { SetFileTime(HANDLE(f.as_raw_handle()), None, Some(&keep), None) };
    Ok(f)
}

/// Deux noms pour un seul fichier (lien physique) : en supprimer un ne libère rien.
fn identity(f: &File) -> Option<(u32, u32, u32)> {
    let mut i = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut i) }.ok()?;
    Some((i.dwVolumeSerialNumber, i.nFileIndexHigh, i.nFileIndexLow))
}

fn same(a: &Path, b: &Path, stop: &AtomicBool) -> std::io::Result<bool> {
    let (mut a, mut b) = (open(a)?, open(b)?);
    let len = a.metadata()?.len();
    if len != b.metadata()?.len() || identity(&a) == identity(&b) {
        return Ok(false);
    }
    let (mut x, mut y) = (vec![0; 1 << 20], vec![0; 1 << 20]);
    let mut chunk = |a: &mut File, b: &mut File, n: usize| -> std::io::Result<bool> {
        a.read_exact(&mut x[..n])?;
        b.read_exact(&mut y[..n])?;
        Ok(x[..n] == y[..n])
    };
    // Le milieu et la fin d'abord : deux fichiers différents se trahissent presque toujours là.
    let n = len.min(1 << 16);
    for at in [len / 2, len - n] {
        a.seek(SeekFrom::Start(at.min(len - n)))?;
        b.seek(SeekFrom::Start(at.min(len - n)))?;
        if !chunk(&mut a, &mut b, n as usize)? {
            return Ok(false);
        }
    }
    a.rewind()?;
    b.rewind()?;
    let mut left = len;
    while left > 0 {
        let n = left.min(1 << 20);
        if stop.load(Relaxed) || !chunk(&mut a, &mut b, n as usize)? {
            return Ok(false);
        }
        left -= n;
    }
    Ok(true)
}

/// Repère les copies exactes parmi les fichiers qu'on peut supprimer.
pub fn duplicates(items: &mut [Item], stop: &AtomicBool) {
    let mut by_size: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, it) in items.iter().enumerate() {
        // Pas les fichiers inconnus : une appli range parfois exprès deux copies chez elle.
        let yours = matches!(it.cat, Cat::Video | Cat::Photo | Cat::Music | Cat::Document | Cat::Archive | Cat::Installer);
        if yours && matches!(it.node, Node::File(_)) && it.advice.action == Action::Trash {
            by_size.entry(it.size).or_default().push(i);
        }
    }
    for mut group in by_size.into_values().filter(|g| g.len() > 1) {
        // L'original : celui qui est rangé, puis le plus ancien.
        group.sort_by_key(|&i| (items[i].download, items[i].when));
        let mut originals: Vec<usize> = Vec::new();
        for i in group {
            match originals.iter().find(|&&o| same(&items[o].path, &items[i].path, stop).unwrap_or(false)) {
                Some(&o) => {
                    let original = items[o].path.clone();
                    let a = &mut items[i].advice;
                    a.verdict = Verdict::Delete;
                    a.reason = format!("Copie exacte de {}.", original.display());
                    a.proof = Some(original);
                }
                None => originals.push(i),
            }
        }
    }
}

struct Content {
    size: u64,
    files: u64,
    /// Le seul dossier à la racine de l'archive, s'il n'y a que lui.
    top: Option<String>,
}

fn content(zip: &Path) -> Option<Content> {
    let z = zip::ZipArchive::new(std::io::BufReader::new(open(zip).ok()?)).ok()?;
    let size = z.decompressed_size()?.try_into().ok()?;
    let (mut files, mut tops, mut loose) = (0, HashSet::new(), false);
    for n in z.file_names() {
        let Ok(n) = n else { continue };
        files += !n.ends_with(['/', '\\']) as u64;
        match n.split_once(['/', '\\']) {
            Some((top, _)) => drop(tops.insert(top.to_lowercase())),
            None => loose = true,
        }
    }
    let top = (tops.len() == 1 && !loose).then(|| tops.into_iter().next().unwrap());
    Some(Content { size, files, top })
}

/// Dans la corbeille ou les fichiers temporaires : ce contenu-là ne va pas rester.
fn fleeting(tree: &Tree, mut d: u32) -> bool {
    while d != crate::scan::NONE {
        let n = &tree.dir(d).name;
        if n.eq_ignore_ascii_case("temp") || n.eq_ignore_ascii_case("$recycle.bin") {
            return true;
        }
        d = tree.dir(d).parent;
    }
    false
}

fn close(a: u64, b: u64) -> bool {
    a.abs_diff(b) <= a.max(b) / 20
}

/// Cherche, partout sur les disques analysés, le contenu de chaque archive.
pub fn extracted(tree: &Tree, items: &mut [Item]) {
    let archives: Vec<usize> = (0..items.len())
        .filter(|&i| items[i].cat == Cat::Archive && items[i].advice.action == Action::Trash && items[i].advice.proof.is_none())
        .collect();
    let contents: Vec<Option<Content>> = archives
        .iter()
        .map(|&i| (items[i].path.extension()?.eq_ignore_ascii_case("zip")).then(|| content(&items[i].path))?)
        .collect();
    let stem = |i: usize| items[i].path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let stems: Vec<String> = archives.iter().map(|&i| stem(i)).collect();
    let mut wanted: HashMap<&str, Vec<u32>> = HashMap::new();
    for s in stems.iter().map(String::as_str).chain(contents.iter().flatten().filter_map(|c| c.top.as_deref())) {
        wanted.insert(s, Vec::new());
    }
    for (id, d) in tree.dirs.iter().enumerate() {
        if let Some(found) = wanted.get_mut(d.name.to_string_lossy().to_lowercase().as_str())
            && !fleeting(tree, id as u32)
        {
            found.push(id as u32);
        }
    }
    for ((&i, content), stem) in archives.iter().zip(&contents).zip(&stems) {
        let named = wanted[stem.as_str()].iter();
        let Some(c) = content else {
            // Format illisible ici (.rar, .7z) : un dossier du même nom à côté est un indice, pas une preuve.
            let beside = named.copied().find(|&d| {
                tree.path(d).parent() == items[i].path.parent() && tree.dir(d).size >= items[i].size
            });
            if beside.is_some() {
                items[i].advice.reason = "Un dossier du même nom, plus gros, est juste à côté : elle a l'air déjà extraite.".into();
            }
            continue;
        };
        let inside = c.top.as_deref().map(|t| wanted[t].as_slice()).unwrap_or_default();
        let found = named.chain(inside).copied().find(|&d| {
            let d = tree.dir(d);
            c.files > 0 && close(d.size, c.size) && close(d.files, c.files)
        });
        let a = &mut items[i].advice;
        match found.map(|d| tree.path(d)) {
            Some(at) => {
                a.verdict = Verdict::Delete;
                a.reason = format!("Déjà extraite dans {}.", at.display());
                a.proof = Some(at);
            }
            None => a.reason += " Mais je n'ai trouvé son contenu extrait nulle part : c'est peut-être ta seule copie.",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{advice, clues::Clues, scan};
    use std::fs;
    use std::io::Write;

    fn analyse(root: &Path) -> Vec<Item> {
        let tree = scan::scan(&[root.to_path_buf()], &Default::default());
        let mut items = advice::items(&tree, &Clues::default(), crate::now());
        for i in &mut items {
            // Le dossier temporaire est protégé : on fait comme si on était ailleurs.
            if matches!(i.cat, Cat::Archive | Cat::Video) {
                i.advice.action = Action::Trash;
            }
        }
        duplicates(&mut items, &Default::default());
        extracted(&tree, &mut items);
        items
    }

    fn big(p: &Path, last: u8) {
        let mut f = File::create(p).unwrap();
        f.set_len(scan::BIG).unwrap();
        f.seek(SeekFrom::Start(scan::BIG / 3)).unwrap();
        f.write_all(&[last]).unwrap();
    }

    #[test]
    fn only_exact_copies_are_duplicates() {
        let root = std::env::temp_dir().join(format!("balai-{}-jumeaux", std::process::id()));
        fs::create_dir_all(root.join("Users/moi/Downloads")).unwrap();
        // La copie des Téléchargements est la plus vieille, mais c'est elle qu'on propose.
        big(&root.join("Users/moi/Downloads/film.mkv"), 1);
        big(&root.join("range.mkv"), 1);
        big(&root.join("autre.mkv"), 2);
        fs::hard_link(root.join("autre.mkv"), root.join("lien.mkv")).unwrap();
        let items = analyse(&root);
        let of = |n: &str| &items.iter().find(|i| i.name == n).unwrap().advice;
        assert_eq!(of("film.mkv").proof.as_deref(), Some(root.join("range.mkv").as_path()));
        assert_eq!(of("film.mkv").verdict, Verdict::Delete);
        for n in ["range.mkv", "autre.mkv", "lien.mkv"] {
            assert!(of(n).proof.is_none() && of(n).verdict == Verdict::Check, "{n}");
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn finds_where_an_archive_was_extracted() {
        let root = std::env::temp_dir().join(format!("balai-{}-extrait", std::process::id()));
        fs::create_dir_all(root.join("ailleurs/Pack/sous")).unwrap();
        let data = vec![7u8; scan::BIG as usize + 1000];
        for (name, top) in [("pack.zip", "Pack"), ("perdu.zip", "Perdu")] {
            let mut z = zip::ZipWriter::new(File::create(root.join(name)).unwrap());
            let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            z.start_file(format!("{top}/sous/gros"), o).unwrap();
            z.write_all(&data).unwrap();
            z.finish().unwrap();
        }
        fs::write(root.join("ailleurs/Pack/sous/gros"), &data).unwrap();
        let items = analyse(&root);
        let of = |n: &str| &items.iter().find(|i| i.name == n).unwrap().advice;
        assert_eq!(of("pack.zip").proof, Some(root.join("ailleurs").join("Pack")));
        assert_eq!(of("pack.zip").verdict, Verdict::Delete);
        assert!(of("perdu.zip").verdict == Verdict::Check && of("perdu.zip").reason.contains("seule copie"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn comparing_does_not_look_like_using() {
        let p = std::env::temp_dir().join(format!("balai-{}-acces", std::process::id()));
        fs::write(&p, b"abc").unwrap();
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
        File::options().write(true).open(&p).unwrap().set_times(fs::FileTimes::new().set_accessed(old)).unwrap();
        let mut s = String::new();
        open(&p).unwrap().read_to_string(&mut s).unwrap();
        assert_eq!(fs::metadata(&p).unwrap().accessed().unwrap(), old);
        fs::remove_file(p).unwrap();
    }
}
