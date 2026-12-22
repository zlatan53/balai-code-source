//! Le nettoyage : des endroits connus, remplis de choses que Windows ou une appli refait seul.
//! Ici on efface pour de bon, donc jamais rien qui soit à toi.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

use crate::scan::weigh;
use crate::trash;

#[derive(Clone, Default)]
pub struct Target {
    /// Pour choisir son icône.
    pub id: &'static str,
    pub name: &'static str,
    pub note: &'static str,
    /// On efface ce que contiennent ces dossiers, jamais les dossiers eux-mêmes.
    pub places: Vec<PathBuf>,
    /// N'efface que ce qui n'a pas bougé depuis ce nombre de jours.
    pub min_days: u64,
    /// Demande les droits administrateur.
    pub admin: bool,
    /// Coché d'avance.
    pub ticked: bool,
    /// La corbeille de Windows, et non des dossiers.
    pub bin: bool,
}

#[derive(Clone, Copy, Default)]
pub struct Report {
    pub freed: u64,
    /// Laissés en place : utilisés en ce moment, ou protégés.
    pub kept: usize,
}

fn env(name: &str) -> PathBuf {
    std::env::var_os(name).map(PathBuf::from).unwrap_or_default()
}

/// Les sous-dossiers `names` de chaque dossier de `parent` (un par profil de navigateur).
fn in_each(parent: &Path, names: &[&str]) -> Vec<PathBuf> {
    let dirs = std::fs::read_dir(parent).into_iter().flatten().flatten().map(|e| e.path());
    dirs.flat_map(|d| names.iter().map(move |n| d.join(n))).collect()
}

pub fn targets() -> Vec<Target> {
    let (local, roaming, home) = (env("LOCALAPPDATA"), env("APPDATA"), env("USERPROFILE"));
    let (win, data) = (env("SystemRoot"), env("ProgramData"));
    // Jamais les cookies, l'historique ni les mots de passe : seulement ces dossiers de cache.
    const WEB: &[&str] = &["Cache", "Code Cache", "GPUCache"];
    let mut browsers = Vec::new();
    for b in [r"Google\Chrome", r"Microsoft\Edge", r"BraveSoftware\Brave-Browser", "Vivaldi"] {
        browsers.extend(in_each(&local.join(b).join("User Data"), WEB));
    }
    browsers.extend(in_each(&local.join(r"Opera Software"), WEB));
    browsers.extend(in_each(&local.join(r"Mozilla\Firefox\Profiles"), &["cache2"]));
    let mut apps = Vec::new();
    for a in ["discord", "Slack", "Code"] {
        apps.extend(WEB.iter().map(|w| roaming.join(a).join(w)));
    }
    apps.extend(["CachedData", "CachedExtensionVSIXs"].map(|d| roaming.join("Code").join(d)));

    // FiveM se range où on veut : il note lui-même son emplacement.
    let mut fivem = vec![local.join(r"FiveM for GTAV Enhanced\servercache")];
    let known = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\CitizenFX\FiveM");
    let known = known.and_then(|k| k.get_value::<String, _>("Last Run Location")).map(PathBuf::from);
    for app in [known.unwrap_or_default(), local.join(r"FiveM\FiveM.app")] {
        fivem.extend(["server-cache", "server-cache-priv"].map(|d| app.join("data").join(d)));
    }

    let all = vec![
        Target {
            id: "temp",
            name: "Fichiers temporaires",
            note: "Laissés par les applis, inchangés depuis plus d'une semaine.",
            places: vec![local.join("Temp")],
            min_days: 7,
            ticked: true,
            ..Default::default()
        },
        Target {
            id: "web",
            name: "Cache des navigateurs",
            note: "Tes mots de passe, ton historique et tes connexions ne bougent pas.",
            places: browsers,
            ticked: true,
            ..Default::default()
        },
        Target {
            id: "chat",
            name: "Cache de Discord, Slack et VS Code",
            note: "Des images et du code déjà affichés. Tes comptes restent connectés.",
            places: apps,
            ticked: true,
            ..Default::default()
        },
        Target {
            id: "crash",
            name: "Rapports de plantage",
            note: "Ils ne servent qu'à enquêter sur une appli qui a planté.",
            places: vec![
                local.join("CrashDumps"),
                local.join(r"Microsoft\Windows\WER\ReportArchive"),
                local.join(r"Microsoft\Windows\WER\ReportQueue"),
            ],
            ticked: true,
            ..Default::default()
        },
        Target {
            id: "bin",
            name: "Corbeille",
            note: "Tout ce qu'elle contient sera perdu : regarde dedans avant.",
            bin: true,
            ..Default::default()
        },
        Target {
            id: "gpu",
            name: "Cache graphique des jeux",
            note: "Se refait tout seul, mais tes jeux peuvent saccader à leur premier lancement.",
            places: vec![
                local.join("D3DSCache"),
                local.join(r"NVIDIA\DXCache"),
                local.join(r"NVIDIA\GLCache"),
                local.join(r"AMD\DxCache"),
                local.join(r"AMD\DxcCache"),
            ],
            ..Default::default()
        },
        Target {
            id: "fivem",
            name: "Cache des serveurs FiveM",
            note: "Se retélécharge à la prochaine connexion, qui sera plus longue.",
            places: fivem,
            ..Default::default()
        },
        Target {
            id: "dev",
            name: "Cache des outils de développement",
            note: "npm, pip et cargo retéléchargeront ce dont tes projets ont besoin.",
            places: vec![
                local.join(r"npm-cache\_cacache"),
                local.join(r"pip\cache"),
                home.join(r".cargo\registry\cache"),
                home.join(r".cargo\registry\src"),
            ],
            ..Default::default()
        },
        Target {
            id: "wintemp",
            name: "Fichiers temporaires de Windows",
            note: "Inchangés depuis plus d'une semaine.",
            places: vec![win.join("Temp")],
            min_days: 7,
            admin: true,
            ticked: true,
            ..Default::default()
        },
        Target {
            id: "update",
            name: "Mises à jour déjà installées",
            note: "Les téléchargements de Windows Update, de plus d'une semaine.",
            places: vec![win.join(r"SoftwareDistribution\Download")],
            min_days: 7,
            admin: true,
            ticked: true,
            ..Default::default()
        },
        Target {
            id: "wincrash",
            name: "Rapports de plantage de Windows",
            note: "Après un écran bleu, garde-les le temps de comprendre.",
            places: vec![
                win.join("Minidump"),
                win.join("MEMORY.DMP"),
                win.join("LiveKernelReports"),
                data.join(r"Microsoft\Windows\WER\ReportArchive"),
                data.join(r"Microsoft\Windows\WER\ReportQueue"),
            ],
            admin: true,
            ..Default::default()
        },
    ];
    all.into_iter()
        .map(|mut t| {
            // Une variable d'environnement manquante donnerait un chemin relatif.
            t.places.retain(|p| p.is_absolute() && p.exists());
            t.places.sort();
            t.places.dedup();
            t
        })
        .filter(|t| t.bin || !t.places.is_empty())
        .collect()
}

/// Ce qu'on effacerait maintenant dans ces dossiers, avec la taille.
fn find(t: &Target, now: u64) -> Vec<(PathBuf, u64)> {
    let limit = now.saturating_sub(t.min_days * 86_400);
    let mut out = Vec::new();
    for place in &t.places {
        let entries: Vec<PathBuf> = match place.is_file() {
            true => vec![place.clone()],
            false => std::fs::read_dir(place).into_iter().flatten().flatten().map(|e| e.path()).collect(),
        };
        for p in entries {
            let Ok(m) = p.symlink_metadata() else { continue };
            if m.is_symlink() {
                continue;
            }
            let (size, when) = weigh(&p, &m);
            if t.min_days == 0 || when <= limit {
                out.push((p, size));
            }
        }
    }
    out
}

pub fn measure(t: &Target) -> u64 {
    if t.bin { trash::bin_size() } else { find(t, crate::now()).iter().map(|e| e.1).sum() }
}

/// `done` avance de la taille de chaque élément traité.
pub fn clean(t: &Target, done: &AtomicU64) -> Report {
    if t.bin {
        let before = trash::bin_size();
        let _ = trash::empty_bin();
        let left = trash::bin_size();
        done.fetch_add(before, Relaxed);
        return Report { freed: before.saturating_sub(left), kept: (left > 0) as usize };
    }
    let mut r = Report::default();
    // On cherche à nouveau : depuis l'analyse, un fichier a pu resservir.
    for (p, size) in find(t, crate::now()) {
        if erase(&p) {
            r.freed += size;
        } else {
            r.kept += 1;
        }
        done.fetch_add(size, Relaxed);
    }
    r
}

/// Tout ou rien : Windows refuse de renommer un dossier dont un fichier est ouvert. Si le
/// renommage passe, personne ne s'en sert et on peut l'effacer sans abîmer une appli en marche.
fn erase(p: &Path) -> bool {
    let Ok(m) = p.symlink_metadata() else { return false };
    if !m.is_dir() {
        return std::fs::remove_file(p).is_ok();
    }
    let mut name = p.file_name().unwrap_or_default().to_owned();
    name.push(".balai");
    let aside = p.with_file_name(name);
    if aside.exists() || std::fs::rename(p, &aside).is_err() {
        return false;
    }
    if std::fs::remove_dir_all(&aside).is_err() {
        let _ = std::fs::rename(&aside, p);
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir().join(format!("balai-{}-{name}", std::process::id()));
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn target(places: Vec<PathBuf>, min_days: u64) -> Target {
        Target { places, min_days, ..Default::default() }
    }

    #[test]
    fn empties_the_place_but_keeps_it() {
        let t = Tmp::new("vide");
        fs::create_dir_all(t.0.join("a/b")).unwrap();
        fs::write(t.0.join("a/b/x"), [0; 1000]).unwrap();
        fs::write(t.0.join("y"), [0; 500]).unwrap();
        let target = target(vec![t.0.clone()], 0);
        assert_eq!(measure(&target), 1500);
        let done = AtomicU64::new(0);
        let r = clean(&target, &done);
        assert_eq!((r.freed, r.kept, done.into_inner()), (1500, 0, 1500));
        assert!(t.0.exists() && fs::read_dir(&t.0).unwrap().next().is_none());
    }

    #[test]
    fn an_open_file_protects_its_whole_folder() {
        let t = Tmp::new("ouvert");
        fs::create_dir_all(t.0.join("appli/sous")).unwrap();
        fs::write(t.0.join("appli/autre"), b"1").unwrap();
        fs::write(t.0.join("appli/sous/ouvert"), b"2").unwrap();
        let held = fs::File::open(t.0.join("appli/sous/ouvert")).unwrap();
        let target = target(vec![t.0.clone()], 0);
        assert_eq!(clean(&target, &AtomicU64::new(0)).kept, 1);
        assert!(t.0.join("appli/autre").exists() && t.0.join("appli/sous/ouvert").exists());
        drop(held);
        assert_eq!(clean(&target, &AtomicU64::new(0)).kept, 0);
        assert!(!t.0.join("appli").exists());
    }

    #[test]
    fn recent_things_stay() {
        let t = Tmp::new("recent");
        fs::create_dir_all(t.0.join("d")).unwrap();
        fs::write(t.0.join("d/x"), b"1").unwrap();
        // Vieux d'après sa date de modification, mais créé à l'instant (sorti d'une archive).
        let f = fs::File::options().write(true).open(t.0.join("d/x")).unwrap();
        f.set_modified(std::time::UNIX_EPOCH).unwrap();
        drop(f);
        let target = target(vec![t.0.clone()], 7);
        assert!(find(&target, crate::now()).is_empty());
        assert_eq!(clean(&target, &AtomicU64::new(0)).freed, 0);
        assert!(t.0.join("d/x").exists());
        // Dix jours plus tard, il partirait.
        assert_eq!(find(&target, crate::now() + 10 * 86_400).len(), 1);
    }

    #[test]
    fn a_link_is_neither_followed_nor_measured() {
        let t = Tmp::new("lien");
        let (place, precious) = (t.0.join("temp"), t.0.join("precieux"));
        fs::create_dir_all(place.join("d")).unwrap();
        fs::create_dir_all(&precious).unwrap();
        fs::write(precious.join("photo"), [0; 4000]).unwrap();
        // Une jonction ne demande pas de droits, contrairement à un lien symbolique.
        for link in [place.join("jonction"), place.join("d").join("jonction")] {
            let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&precious).output().unwrap();
            assert!(ok.status.success());
        }
        let target = target(vec![place.clone()], 0);
        assert_eq!(measure(&target), 0);
        clean(&target, &AtomicU64::new(0));
        assert!(!place.join("d").exists());
        assert!(precious.join("photo").exists());
    }

    #[test]
    fn real_targets_are_only_known_caches() {
        for t in targets() {
            for p in &t.places {
                let s = p.to_string_lossy().to_lowercase();
                let known = ["cache", "temp", "crashdumps", "wer", "registry", "softwaredistribution", "dump", "livekernelreports", "memory.dmp"];
                assert!(p.components().count() >= 3 && known.iter().any(|k| s.contains(k)), "{s}");
            }
        }
    }
}
