//! Ce qu'on demande à Windows : montrer un fichier, relancer en administrateur.

use std::os::windows::process::CommandExt;
use std::path::Path;

use windows::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};
use windows::core::{HSTRING, PCWSTR, w};
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

/// Ouvre l'Explorateur sur ce fichier ou ce dossier, sélectionné.
pub fn reveal(path: &Path) -> std::io::Result<()> {
    // `raw_arg` : l'Explorateur veut les guillemets après la virgule. Un chemin n'en contient jamais.
    std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", path.display())).spawn().map(|_| ())
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin().as_bool() }
}

/// Faux si la demande de Windows a été refusée.
pub fn restart_as_admin() -> bool {
    let Ok(me) = std::env::current_exe() else { return false };
    let r = unsafe {
        ShellExecuteW(None, w!("runas"), &HSTRING::from(me.as_os_str()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL)
    };
    r.0 as isize > 32
}

/// Ouvre une adresse (`steam://…`, `ms-settings:…`) avec l'appli prévue pour.
pub fn open(address: &str) -> bool {
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(address), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    r.0 as isize > 32
}

/// Désactive la veille prolongée : Windows demande l'accord, puis efface son fichier.
/// Renvoie vrai quand le fichier a vraiment disparu.
pub fn hibernation_off(file: &Path) -> bool {
    let r = unsafe { ShellExecuteW(None, w!("runas"), w!("powercfg.exe"), w!("/hibernate off"), PCWSTR::null(), SW_HIDE) };
    if r.0 as isize <= 32 {
        return false;
    }
    for _ in 0..60 {
        if file.symlink_metadata().is_err() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    false
}

pub const SETTINGS: &str = r"Software\Balai";

/// Le mode choisi dans Balai, sinon celui de Windows.
pub fn dark() -> bool {
    let read = |key: &str, name: &str| RegKey::predef(HKEY_CURRENT_USER).open_subkey(key)?.get_value::<u32, _>(name);
    match read(SETTINGS, "Sombre") {
        Ok(v) => v == 1,
        Err(_) => read(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme").is_ok_and(|v| v == 0),
    }
}

#[cfg_attr(test, allow(dead_code))]
pub fn remember_dark(dark: bool) {
    if let Ok((key, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(SETTINGS) {
        let _ = key.set_value("Sombre", &(dark as u32));
    }
}
