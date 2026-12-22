//! Ce que Windows et Steam savent déjà : la dernière partie d'un jeu, le nom des applis,
//! la dernière fois qu'on les a ouvertes. Tout est lu dans le registre de ton compte.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

pub struct SteamGame {
    pub name: String,
    pub id: u32,
    pub played: Option<u64>,
}

#[derive(Default)]
pub struct Clues {
    /// Programme (en minuscules) et dernier lancement.
    pub runs: Vec<(String, u64)>,
    /// Dossier d'installation (en minuscules) et nom de l'appli.
    pub apps: Vec<(String, String)>,
    pub downloads: Option<PathBuf>,
    /// Le GTA V dont se sert FiveM, d'après sa configuration.
    pub fivem_gta: Option<PathBuf>,
}

/// Date Windows (dixièmes de microseconde depuis 1601) vers secondes depuis 1970.
fn filetime(b: &[u8]) -> Option<u64> {
    let t = u64::from_le_bytes(b.get(..8)?.try_into().ok()?);
    (t / 10_000_000).checked_sub(11_644_473_600).filter(|&s| s > 0)
}

fn rot13(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char,
            'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char,
            _ => c,
        })
        .collect()
}

fn lower(p: &str) -> String {
    p.trim().trim_matches('"').trim_end_matches('\\').to_lowercase()
}

impl Clues {
    pub fn load() -> Self {
        let mut c = Self { downloads: crate::drives::downloads(), ..Default::default() };
        let user = RegKey::predef(HKEY_CURRENT_USER);
        // Les jeux que Windows a reconnus, quel que soit leur lanceur.
        if let Ok(games) = user.open_subkey(r"System\GameConfigStore\Children") {
            for k in games.enum_keys().flatten().filter_map(|k| games.open_subkey(k).ok()) {
                let when = k.get_raw_value("LastAccessed").ok().and_then(|v| filetime(&v.bytes));
                if let (Ok(exe), Some(when)) = (k.get_value::<String, _>("MatchedExeFullPath"), when) {
                    c.runs.push((lower(&exe), when));
                }
            }
        }
        // Ce qu'on a ouvert depuis le menu Démarrer, le Bureau ou l'Explorateur.
        let env = |n: &str| std::env::var(n).unwrap_or_default();
        let folders = [
            ("{6D809377-6AF0-444B-8957-A3773F02200E}", env("ProgramFiles")),
            ("{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}", env("ProgramFiles(x86)")),
        ];
        let assist = r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist\{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}\Count";
        if let Ok(k) = user.open_subkey(assist) {
            for (name, value) in k.enum_values().flatten() {
                let mut path = rot13(&name);
                for (id, real) in &folders {
                    path = path.replace(id, real);
                }
                if let Some(when) = value.bytes.get(60..).and_then(filetime) {
                    c.runs.push((lower(&path), when));
                }
            }
        }
        if let Ok(at) = user.open_subkey(r"Software\CitizenFX\FiveM").and_then(|k| k.get_value::<String, _>("Last Run Location")) {
            let ini = std::fs::read_to_string(Path::new(&at).join("CitizenFX.ini")).unwrap_or_default();
            c.fivem_gta = ini.lines().find_map(|l| l.strip_prefix("IVPath=")).map(|p| p.trim().into());
        }
        for (root, key) in [
            (HKEY_LOCAL_MACHINE, r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
            (HKEY_LOCAL_MACHINE, r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
            (HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
        ] {
            let Ok(all) = RegKey::predef(root).open_subkey(key) else { continue };
            for k in all.enum_keys().flatten().filter_map(|k| all.open_subkey(k).ok()) {
                let get = |v: &str| k.get_value::<String, _>(v).unwrap_or_default();
                let (name, at) = (get("DisplayName"), lower(&get("InstallLocation")));
                if !name.is_empty() && at.len() > 3 {
                    c.apps.push((at, name));
                }
            }
        }
        // Le nom le plus court d'abord : « Cyberpunk 2077 » avant ses extensions.
        c.apps.sort_by_key(|a| a.1.len());
        c
    }

    /// Le dernier lancement d'un programme rangé dans ce dossier.
    pub fn last_run(&self, folder: &Path) -> Option<u64> {
        let f = lower(&folder.to_string_lossy()) + "\\";
        self.runs.iter().filter(|r| r.0.starts_with(&f)).map(|r| r.1).max()
    }

    pub fn app_name(&self, folder: &Path) -> Option<&str> {
        let f = lower(&folder.to_string_lossy());
        self.apps.iter().find(|a| a.0 == f).map(|a| a.1.as_str())
    }
}

/// Les jeux d'une bibliothèque Steam, par dossier d'installation (en minuscules).
pub fn steam(steamapps: &Path) -> HashMap<String, SteamGame> {
    let files = std::fs::read_dir(steamapps).into_iter().flatten().flatten().map(|e| e.path());
    files
        .filter(|p| p.extension().is_some_and(|e| e == "acf"))
        .filter_map(|p| manifest(&std::fs::read_to_string(p).ok()?))
        .collect()
}

fn manifest(text: &str) -> Option<(String, SteamGame)> {
    let get = |key: &str| {
        text.lines().find_map(|l| {
            let mut q = l.split('"');
            (q.nth(1)?.eq_ignore_ascii_case(key)).then(|| q.nth(1).unwrap_or_default().to_string())
        })
    };
    let played = get("LastPlayed").and_then(|s| s.parse().ok()).filter(|&t| t > 0);
    Some((get("installdir")?.to_lowercase(), SteamGame { name: get("name")?, id: get("appid")?.parse().ok()?, played }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_steam_manifest() {
        let text = "\"AppState\"\n{\n\t\"appid\"\t\t\"221100\"\n\t\"name\"\t\t\"DayZ\"\n\t\"installdir\"\t\t\"DayZ\"\n\t\"LastPlayed\"\t\t\"1764072000\"\n}\n";
        let (dir, g) = manifest(text).unwrap();
        assert_eq!((dir.as_str(), g.name.as_str(), g.id, g.played), ("dayz", "DayZ", 221100, Some(1764072000)));
        assert!(manifest("n'importe quoi").is_none());
        // Jamais lancé : Steam écrit 0, ce n'est pas 1970.
        assert_eq!(manifest(&text.replace("1764072000", "0")).unwrap().1.played, None);
    }

    #[test]
    fn last_run_does_not_mix_neighbours() {
        let c = Clues {
            runs: vec![(r"c:\jeux\doom 2\doom.exe".into(), 50), (r"c:\jeux\doom\a.exe".into(), 10), (r"c:\jeux\doom\b.exe".into(), 20)],
            ..Default::default()
        };
        assert_eq!(c.last_run(Path::new(r"C:\Jeux\Doom")), Some(20));
        assert_eq!(c.last_run(Path::new(r"C:\Jeux\Quake")), None);
    }

    #[test]
    fn dates_and_letters() {
        // 1er janvier 2020 à minuit (temps universel).
        assert_eq!(filetime(&132_223_104_000_000_000u64.to_le_bytes()), Some(1_577_836_800));
        assert_eq!(filetime(&[0; 8]), None);
        assert_eq!(rot13(r"P:\Wrhk\n.rkr"), r"C:\Jeux\a.exe");
    }
}
