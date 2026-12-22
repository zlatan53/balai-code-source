//! Les conseils : pour chaque gros fichier ou dossier, supprimer, vérifier ou garder, et pourquoi.
//!
//! Balai ne conseille de supprimer que sur une preuve : ça se refait tout seul, ça existe
//! ailleurs, ou ça n'a pas servi depuis des mois et ça se réinstalle. Sinon, c'est à toi de voir.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use crate::clues::{Clues, SteamGame, steam};
use crate::scan::{BIG, Tree};
use crate::{ago, days, span};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Delete,
    Check,
    Keep,
}

/// Ce que c'est.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Cat {
    Game,
    App,
    Data,
    Windows,
    Project,
    Archive,
    Installer,
    Video,
    Photo,
    Music,
    Document,
    Other,
}

/// Comment s'en débarrasser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Balai peut le mettre à la corbeille.
    Trash,
    /// Steam propose de désinstaller ce jeu.
    Steam(u32),
    /// Depuis la page des applis installées de Windows.
    Uninstall,
    /// Désactiver la veille prolongée.
    Hibernation,
    None,
}

#[derive(Clone, Debug)]
pub struct Advice {
    pub verdict: Verdict,
    pub reason: String,
    pub action: Action,
    /// Ce qui doit encore exister pour que la suppression soit sans risque : l'original d'une
    /// copie, le dossier où l'archive a été extraite.
    pub proof: Option<PathBuf>,
}

impl Advice {
    fn new(verdict: Verdict, reason: impl Into<String>, action: Action) -> Self {
        Self { verdict, reason: reason.into(), action, proof: None }
    }
}

fn delete(reason: impl Into<String>) -> Advice {
    Advice::new(Verdict::Delete, reason, Action::Trash)
}
fn check(reason: impl Into<String>) -> Advice {
    Advice::new(Verdict::Check, reason, Action::Trash)
}
fn keep(reason: impl Into<String>) -> Advice {
    Advice::new(Verdict::Keep, reason, Action::None)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Node {
    File(usize),
    Dir(u32),
}

pub struct Item {
    pub node: Node,
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub when: u64,
    /// Dernière activité connue : dernière partie, dernière ouverture, sinon dernière modification.
    pub used: u64,
    pub cat: Cat,
    /// Rangé dans Téléchargements.
    pub download: bool,
    pub advice: Advice,
}

/// Comment juger un dossier.
#[derive(Debug, PartialEq)]
enum Rule {
    Game,
    App,
    /// Les données d'une appli.
    Data,
    Whole(Cat, Verdict, &'static str),
    Open,
}

const CLEANED: Rule = Rule::Whole(Cat::Data, Verdict::Keep, "Balai s'en occupe dans l'onglet Nettoyage.");

/// `parts` : le chemin en minuscules, sans la lettre du disque.
fn folder(parts: &[&str], cache: bool, package_beside: bool) -> Rule {
    use Rule::*;
    use Verdict::*;
    match parts {
        ["$recycle.bin"] => Whole(Cat::Windows, Keep, "Ta corbeille : tu peux la vider dans l'onglet Nettoyage."),
        [.., "appdata", "local", "temp" | "d3dscache" | "npm-cache" | "pip" | "crashdumps"] => CLEANED,
        ["users", _, ".cargo"] => CLEANED,
        ["windows"] => Whole(Cat::Windows, Keep, "Windows lui-même. Son ménage se fait dans l'onglet Nettoyage."),
        ["windows.old"] => Whole(
            Cat::Windows,
            Check,
            "L'ancienne version de Windows. À retirer dans Paramètres, Système, Stockage, Fichiers temporaires.",
        ),
        ["system volume information" | "recovery" | "boot" | "efi" | "msocache" | "$winreagent"] => {
            Whole(Cat::Windows, Keep, "Une réserve dont Windows a besoin.")
        }
        ["programdata"] => Open,
        ["programdata", _] => Data,
        [.., "fivem.app"] | ["users", _, "appdata", "local", "fivem" | "fivem for gtav enhanced"] => {
            Whole(Cat::Game, Keep, "FiveM. Son cache, souvent énorme, se vide dans l'onglet Nettoyage.")
        }
        ["users", _, "coffre"] => Whole(Cat::Document, Keep, "Ton Coffre : tes mots de passe et tes fichiers chiffrés."),

        [.., "steamapps", "common"] | [.., "steamapps"] => Open,
        [.., "steamapps", "common", _] => Game,
        [.., "steamapps", "workshop"] => {
            Whole(Cat::Game, Check, "Les mods et fonds d'écran pris sur Steam. Désabonne-toi de ceux que tu n'utilises plus.")
        }
        [.., "steamapps", _] => Whole(Cat::Game, Keep, "Des fichiers de travail de Steam. Il les range tout seul."),
        ["program files" | "program files (x86)"] => Open,
        ["program files" | "program files (x86)", "steam" | "epic games" | "rockstar games" | "gog galaxy"] => Open,
        ["program files" | "program files (x86)", "gog galaxy", "games"] => Open,
        [.., "gog galaxy", "games", _] | [.., "gog games", _] => Game,
        ["program files" | "program files (x86)", "steam" | "gog galaxy", _] => App,
        ["riot games" | "xboxgames" | "epic games" | "rockstar games" | "gog games"] => Open,
        [.., "riot games" | "xboxgames" | "epic games" | "rockstar games", _] => Game,
        ["program files" | "program files (x86)", "overwatch" | "diablo iv" | "world of warcraft" | "call of duty" | "hearthstone"] => Game,
        ["program files" | "program files (x86)", d] if SHARED.contains(d) => {
            Whole(Cat::App, Keep, "Partagé par Windows et plusieurs applis.")
        }
        ["program files" | "program files (x86)", _] => App,

        ["users", _, "appdata", "local", "programs"] => Open,
        ["users", _, "appdata", "local", "programs", _] => App,
        ["users", _, "appdata", _, "spotify"] => Whole(
            Cat::Data,
            Check,
            "Surtout de la musique gardée en cache. Dans Spotify : Paramètres, Stockage, Vider le cache.",
        ),
        ["users", _, "appdata", _, _] => Data,
        ["users", _, tool] if tool.starts_with('.') && !cache => {
            Whole(Cat::Data, Keep, "Les données d'un outil installé sur ce PC.")
        }

        [.., ".git"] => Whole(Cat::Project, Keep, "L'historique d'un projet : le supprimer efface toutes ses anciennes versions."),
        [.., "node_modules"] if package_beside => {
            Whole(Cat::Project, Delete, "Les dépendances d'un projet : « npm install » les remet.")
        }
        [.., "target"] if cache => {
            Whole(Cat::Project, Delete, "La compilation d'un projet : elle se refait. Le programme construit part avec.")
        }
        _ if cache => Whole(Cat::Project, Delete, "Le cache d'un outil : il se refait tout seul."),
        _ => Open,
    }
}

const SHARED: &[&str] = &[
    "common files", "microsoft", "windowsapps", "dotnet", "windows kits", "nvidia corporation", "lenovo", "intel",
    "amd", "realtek", "windows defender", "reference assemblies", "microsoft sdks",
];

fn game(path: &Path, clues: &Clues, on_steam: Option<&SteamGame>, now: u64) -> (Option<String>, u64, Advice) {
    let last = clues.last_run(path).max(on_steam.and_then(|g| g.played));
    let name = on_steam.map(|g| g.name.clone()).or_else(|| clues.app_name(path).map(Into::into));
    let action = on_steam.map_or(Action::Uninstall, |g| Action::Steam(g.id));
    let folder = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let (verdict, reason) = if folder.starts_with("grand theft auto v") {
        let used = clues.fivem_gta.as_deref();
        if used.is_some_and(|p| p.as_os_str().eq_ignore_ascii_case(path)) {
            (Verdict::Keep, "C'est la version dont FiveM se sert : garde-la.".into())
        } else if let Some(other) = used.and_then(Path::file_name).filter(|_| used.unwrap().exists()) {
            let other = other.to_string_lossy().replace("Grand Theft Auto V", "").trim().to_string();
            (Verdict::Check, format!("Ton FiveM utilise l'autre version ({other}). Si tu ne joues pas à GTA Online sur celle-ci, elle est en trop."))
        } else {
            (Verdict::Check, "Tu y joues encore ? FiveM en a besoin aussi.".into())
        }
    } else {
        match last.map(|t| days(t, now)) {
            None => (Verdict::Check, "Windows n'a pas noté ta dernière partie. Tu y joues encore ?".into()),
            Some(0..=20) => (Verdict::Keep, format!("Tu y as joué {}.", ago(last.unwrap(), now))),
            Some(d @ 21..=89) => {
                (Verdict::Check, format!("Pas lancé depuis {}. Il se réinstalle quand tu veux.", span(d)))
            }
            Some(d) => (Verdict::Delete, format!("Pas lancé depuis {}. Tu pourras le réinstaller.", span(d))),
        }
    };
    (name, last.unwrap_or(0), Advice::new(verdict, reason, action))
}

fn app(path: &Path, clues: &Clues, now: u64) -> (Option<String>, u64, Advice) {
    let last = clues.last_run(path);
    let (verdict, reason) = match last.map(|t| days(t, now)) {
        None => (Verdict::Check, "Une appli installée. Tu t'en sers encore ?".into()),
        Some(0..=60) => (Verdict::Keep, format!("Tu l'as ouverte {}.", ago(last.unwrap(), now))),
        Some(d) => (Verdict::Check, format!("Pas ouverte depuis {}. Elle se réinstalle si besoin.", span(d))),
    };
    (clues.app_name(path).map(Into::into), last.unwrap_or(0), Advice::new(verdict, reason, Action::Uninstall))
}

fn cat_of(ext: &str) -> Cat {
    match ext {
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "m4v" | "ts" | "flv" | "mpg" => Cat::Video,
        "jpg" | "jpeg" | "png" | "heic" | "raw" | "cr2" | "cr3" | "nef" | "arw" | "dng" | "tif" | "tiff" => Cat::Photo,
        "mp3" | "wav" | "flac" | "m4a" | "ogg" | "aac" | "aiff" => Cat::Music,
        "pdf" | "docx" | "pptx" | "xlsx" | "odt" | "psd" | "psb" | "ai" | "blend" | "prproj" | "aep" | "pst" | "ost" => Cat::Document,
        "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "zst" => Cat::Archive,
        "iso" | "img" | "msi" | "msix" | "msixbundle" | "appx" => Cat::Installer,
        "rpf" | "pak" | "ucas" | "utoc" | "vpk" | "bsa" | "wad" | "ytd" | "yft" | "ydr" => Cat::Game,
        "exe" | "dll" | "sys" | "pdb" | "lib" | "node" | "so" | "jar" => Cat::App,
        "ibd" | "mdf" | "ldf" | "db" | "sqlite" | "sqlite3" | "vhdx" | "vhd" | "vdi" | "vmdk" | "qcow2" => Cat::Data,
        _ => Cat::Other,
    }
}

/// `idle` : jours sans activité connue. `age` : jours depuis son arrivée ou sa modification.
fn file(parts: &[&str], age: u64, idle: u64, download: bool) -> (Cat, Advice) {
    let name = parts.last().copied().unwrap_or_default();
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
    let cat = cat_of(ext);
    match (parts, ext) {
        (["hiberfil.sys"], _) => {
            let reason = "Sert à la veille prolongée et au démarrage rapide. Garde-la si c'est un portable que tu mets souvent en veille.";
            return (Cat::Windows, Advice::new(Verdict::Check, reason, Action::Hibernation));
        }
        (["pagefile.sys" | "swapfile.sys"], _) => {
            return (Cat::Windows, keep("De la mémoire en plus pour Windows : sans elle, tes jeux peuvent planter."));
        }
        (_, "crdownload" | "part" | "partial" | "opdownload") if age >= 7 => {
            return (Cat::Installer, delete("Un téléchargement jamais terminé : inutilisable."));
        }
        (_, "dmp" | "mdmp" | "hdmp") if age >= 7 => return (Cat::Data, delete("Le rapport d'un vieux plantage.")),
        (_, "exe" | "msi" | "msix" | "msixbundle" | "appx") if download => {
            let a = if age >= 30 {
                delete(format!("Un installateur téléchargé il y a {} : il se retélécharge.", span(age)))
            } else {
                check("Un installateur récent. Si l'appli est installée, il ne sert plus.")
            };
            return (Cat::Installer, a);
        }
        (_, "vhdx" | "vhd" | "vdi" | "vmdk" | "qcow2") => {
            return (cat, keep("Le disque d'une machine virtuelle : le supprimer efface tout ce qu'elle contient."));
        }
        (_, "pst" | "ost") => return (cat, keep("Une boîte mail Outlook.")),
        _ if name.starts_with("ibdata") => return (Cat::Data, keep("Une base de données.")),
        _ => {}
    }
    match cat {
        Cat::Data => return (cat, keep("Une base de données.")),
        Cat::App | Cat::Installer if ext != "iso" && ext != "img" => return (cat, keep("Un morceau de programme.")),
        Cat::Game => return (cat, keep("Un fichier de jeu ou de serveur : supprime plutôt le jeu entier.")),
        _ => {}
    }
    // Ce qui est à toi : l'âge seul ne suffit jamais à conseiller de supprimer.
    let since = if idle >= 30 { format!(", pas ouvert{{e}} depuis {}", span(idle)) } else { String::new() };
    let she = since.replace("{e}", "e");
    let he = since.replace("{e}", "");
    let reason = match cat {
        Cat::Video => format!("Une vidéo{she}. Déjà vue, ou copiée ailleurs ?"),
        Cat::Photo => format!("Une photo{she}. Déjà copiée ailleurs ?"),
        Cat::Music => format!("Un fichier audio{he}. Encore utile ?"),
        Cat::Document => format!("Un document{he}. Terminé ?"),
        Cat::Archive => format!("Une archive{she}. Une fois extraite, elle ne sert plus."),
        Cat::Installer => format!("L'image d'installation d'un système{she}. En général, elle se retélécharge."),
        _ => format!("Un fichier que Balai ne connaît pas{he}. Dans le doute, garde-le."),
    };
    (cat, check(reason))
}

/// Ce qu'on peut mettre à la corbeille ensemble, dans le même ordre. Refuse un élément dont la preuve
/// a disparu, ou part dans le même lot : on garderait sinon zéro exemplaire.
pub fn safe_together(chosen: &[&Item]) -> Vec<bool> {
    let leaves = |p: &Path| chosen.iter().any(|c| c.path.starts_with(p) || p.starts_with(&c.path));
    chosen
        .iter()
        .map(|i| {
            i.advice.action == Action::Trash
                && !is_protected(&i.path)
                && i.advice.proof.as_deref().is_none_or(|p| p.exists() && !leaves(p))
        })
        .collect()
}

/// Dernière barrière, vérifiée au moment de supprimer, quoi qu'aient dit les conseils.
/// Tout ce qui fait marcher Windows ou une appli, et les dossiers personnels eux-mêmes.
pub fn is_protected(path: &Path) -> bool {
    let mut parts = Vec::new();
    let mut absolute = false;
    for c in path.components() {
        match c {
            Component::Prefix(_) => {}
            Component::RootDir => absolute = true,
            Component::Normal(n) => parts.push(n.to_string_lossy().to_lowercase()),
            Component::CurDir | Component::ParentDir => return true,
        }
    }
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    !absolute
        || match parts.as_slice() {
            [] | ["users"] | ["users", _] => true,
            ["windows" | "windows.old" | "program files" | "program files (x86)" | "programdata", ..] => true,
            ["system volume information" | "recovery" | "boot" | "efi" | "msocache" | "$recycle.bin" | "$winreagent", ..] => true,
            ["hiberfil.sys" | "pagefile.sys" | "swapfile.sys" | "bootmgr"] => true,
            ["users", _, "appdata" | "coffre", ..] => true,
            ["users", _, "desktop" | "documents" | "downloads" | "pictures" | "videos" | "music"] => true,
            ["users", _, d] if d.starts_with("onedrive") => true,
            _ => false,
        }
}

/// Tout ce qui pèse, du plus gros au plus petit, avec un conseil.
pub fn items(tree: &Tree, clues: &Clues, now: u64) -> Vec<Item> {
    let mut v = Visit { tree, clues, now, steam: HashMap::new(), out: Vec::new() };
    for &r in &tree.roots {
        v.visit(r, &mut Vec::new());
    }
    v.out.sort_by_key(|i| std::cmp::Reverse(i.size));
    v.out
}

struct Visit<'a> {
    tree: &'a Tree,
    clues: &'a Clues,
    now: u64,
    /// Par dossier `steamapps`.
    steam: HashMap<PathBuf, HashMap<String, SteamGame>>,
    out: Vec<Item>,
}

impl Visit<'_> {
    fn add(&mut self, mut item: Item, parts: &[String]) {
        if item.advice.action == Action::Trash {
            if parts.iter().any(|p| p.starts_with("onedrive")) {
                item.advice = check("Dans OneDrive : le supprimer l'efface aussi du cloud et de tes autres appareils.");
            }
            if is_protected(&item.path) {
                item.advice.action = Action::None;
            }
        }
        self.out.push(item);
    }

    fn visit(&mut self, id: u32, parts: &mut Vec<String>) {
        let (tree, now) = (self.tree, self.now);
        let here = tree.path(id);
        let mut open = Vec::new();
        for c in tree.children(id) {
            let d = tree.dir(c);
            if d.size < BIG {
                continue;
            }
            let path = here.join(&d.name);
            let folder_name = d.name.to_string_lossy().into_owned();
            parts.push(folder_name.to_lowercase());
            let p: Vec<&str> = parts.iter().map(String::as_str).collect();
            let judged = match folder(&p, d.cache, tree.dir(id).package) {
                Rule::Open => {
                    open.push(c);
                    None
                }
                Rule::Game => {
                    let apps = here.parent().filter(|_| p.iter().rev().nth(2) == Some(&"steamapps")).map(Path::to_path_buf);
                    let list = apps.map(|a| &*self.steam.entry(a).or_insert_with_key(|a| steam(a)));
                    let g = game(&path, self.clues, list.and_then(|l| l.get(*p.last().unwrap())), now);
                    Some((Cat::Game, g))
                }
                Rule::App => Some((Cat::App, app(&path, self.clues, now))),
                Rule::Data => {
                    let reason = format!("Les données de {folder_name}. Pour les réduire, passe par l'appli elle-même.");
                    Some((Cat::Data, (None, 0, keep(reason))))
                }
                Rule::Whole(cat, verdict, reason) => {
                    let action = if verdict == Verdict::Delete { Action::Trash } else { Action::None };
                    Some((cat, (None, 0, Advice::new(verdict, reason, action))))
                }
            };
            if let Some((cat, (name, used, advice))) = judged {
                let name = name.unwrap_or(folder_name);
                let used = if used > 0 { used } else { d.when };
                self.add(Item { node: Node::Dir(c), name, path, size: d.size, when: d.when, used, cat, download: false, advice }, parts);
            }
            parts.pop();
        }
        let download = self.clues.downloads.as_ref().is_some_and(|d| here.starts_with(d))
            || matches!(parts.as_slice(), [u, _, d, ..] if u == "users" && d == "downloads");
        for i in tree.files_in(id) {
            let f = &tree.files[i];
            let name = f.name.to_string_lossy().into_owned();
            parts.push(name.to_lowercase());
            let p: Vec<&str> = parts.iter().map(String::as_str).collect();
            let (cat, advice) = file(&p, days(f.when, now), days(f.used, now), download);
            let path = here.join(&f.name);
            self.add(Item { node: Node::File(i), name, path, size: f.size, when: f.when, used: f.used, cat, download, advice }, parts);
            parts.pop();
        }
        for c in open {
            parts.push(tree.dir(c).name.to_string_lossy().to_lowercase());
            self.visit(c, parts);
            parts.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(path: &str, cache: bool, package: bool) -> Rule {
        folder(&path.split('/').collect::<Vec<_>>(), cache, package)
    }

    #[test]
    fn system_and_apps_are_never_offered_for_trash() {
        for p in [
            "windows", "programdata/x", "program files/blender", "users/moi/appdata/local/google", "users/moi/coffre",
            "program files (x86)/steam/steamapps/common/jeu", "steamlibrary/steamapps/common/jeu", "riot games/valorant",
            "projet/.git", "program files/epic games/jeu", "program files/rockstar games/gta", "program files (x86)/microsoft",
        ] {
            // Même marqué « cache » : la règle du lieu passe avant.
            for cache in [false, true] {
                let r = rule(p, cache, false);
                assert!(r != Rule::Open && !matches!(r, Rule::Whole(_, Verdict::Delete, _)), "{p} : {r:?}");
            }
        }
    }

    #[test]
    fn rebuildable_folders_are_offered() {
        assert!(matches!(rule("projet/target", true, false), Rule::Whole(Cat::Project, Verdict::Delete, _)));
        assert!(matches!(rule("site/node_modules", false, true), Rule::Whole(Cat::Project, Verdict::Delete, _)));
        // Un dossier qui porte ce nom par hasard n'est pas jugé.
        assert_eq!(rule("photos/target", false, false), Rule::Open);
        assert_eq!(rule("photos/node_modules", false, false), Rule::Open);
    }

    #[test]
    fn a_game_is_judged_on_its_last_run() {
        let now = 1_800_000_000;
        let at = |d: u64| {
            let clues = Clues { runs: vec![(r"c:\jeux\doom\doom.exe".into(), now - d * 86_400)], ..Default::default() };
            game(Path::new(r"C:\Jeux\Doom"), &clues, None, now).2
        };
        assert_eq!([3, 40, 200].map(|d| at(d).verdict), [Verdict::Keep, Verdict::Check, Verdict::Delete]);
        assert!(at(3).reason.contains("il y a 3 jours") && at(200).reason.contains("6 mois"));
        // Jamais par la corbeille : un jeu se désinstalle.
        assert_eq!(at(200).action, Action::Uninstall);
        let steam = SteamGame { name: "Doom".into(), id: 379720, played: None };
        let (name, _, a) = game(Path::new(r"C:\Jeux\Doom"), &Clues::default(), Some(&steam), now);
        assert_eq!((name.as_deref(), a.action, a.verdict), (Some("Doom"), Action::Steam(379720), Verdict::Check));
    }

    #[test]
    fn age_counts_for_installers_and_partial_downloads() {
        let at = |name, days| file(&["users", "moi", "downloads", name], days, days, true).1.verdict;
        assert_eq!(at("setup.exe", 200), Verdict::Delete);
        assert_eq!(at("setup.exe", 2), Verdict::Check);
        assert_eq!(at("film.mkv.crdownload", 30), Verdict::Delete);
        assert_ne!(at("film.mkv.crdownload", 0), Verdict::Delete);
        // Ce qui est à toi reste « à toi de voir », même très vieux.
        for f in ["film.mkv", "photo.jpg", "vieux.zip", "systeme.iso", "inconnu.xyz"] {
            assert_eq!(at(f, 5000), Verdict::Check);
        }
        // Ailleurs que dans Téléchargements, un .exe est un programme.
        assert_eq!(file(&["outils", "gros.exe"], 900, 900, false).1.verdict, Verdict::Keep);
    }

    #[test]
    fn a_program_is_not_a_download() {
        let root = std::env::temp_dir().join(format!("balai-{}-conseils", std::process::id()));
        std::fs::create_dir_all(root.join("laragon")).unwrap();
        std::fs::create_dir_all(root.join("Users/moi/Downloads")).unwrap();
        for f in ["laragon/mysqld.exe", "Users/moi/Downloads/setup.exe"] {
            std::fs::File::create(root.join(f)).unwrap().set_len(BIG).unwrap();
        }
        let tree = crate::scan::scan(std::slice::from_ref(&root), &Default::default());
        std::fs::remove_dir_all(root).unwrap();
        // Dossier Téléchargements inconnu : rien d'autre ne doit passer pour un téléchargement.
        let all = items(&tree, &Clues::default(), crate::now() + 100 * 86_400);
        let of = |n: &str| all.iter().find(|i| i.name == n).unwrap().advice.verdict;
        assert_eq!((of("mysqld.exe"), of("setup.exe")), (Verdict::Keep, Verdict::Delete));
    }

    #[test]
    fn the_last_copy_always_stays() {
        let here = std::env::current_dir().unwrap();
        let item = |path: PathBuf, proof: Option<PathBuf>| Item {
            node: Node::File(0), name: String::new(), path, size: 1, when: 0, used: 0, cat: Cat::Video, download: false,
            advice: Advice { proof, ..delete("") },
        };
        let (original, there) = (here.join("Cargo.toml"), item(here.join("copie"), Some(here.join("Cargo.toml"))));
        assert_eq!(safe_together(&[&there]), [true]);
        let first = item(original, None);
        assert_eq!(safe_together(&[&there, &first]), [false, true]);
        // L'archive et un morceau du dossier où elle a été extraite.
        let zip = item(here.join("a.zip"), Some(here.join("src")));
        assert_eq!(safe_together(&[&zip, &item(here.join("src").join("lib.rs"), None)]), [false, true]);
        assert_eq!(safe_together(&[&item(here.join("b"), Some(here.join("disparu")))]), [false]);
    }

    #[test]
    fn last_barrier() {
        for p in [
            r"C:\", r"C:\Windows\System32\x.dll", r"c:\WINDOWS", r"C:\Users", r"C:\Users\moi", r"C:\Users\moi\Documents",
            r"C:\Users\moi\AppData\Local\x", r"C:\Users\moi\Coffre\blobs\a", r"C:\Program Files\a\b", r"C:\pagefile.sys",
            r"C:\Users\moi\OneDrive - Ecole", r"C:\Users\moi\Documents\..\..\..\Windows", r"relatif\x", r"C:x",
        ] {
            assert!(is_protected(Path::new(p)), "{p}");
        }
        for p in [r"C:\Users\moi\Videos\film.mkv", r"D:\films\a.mkv", r"C:\projets\x\target"] {
            assert!(!is_protected(Path::new(p)), "{p}");
        }
    }
}
