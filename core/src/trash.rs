//! Mettre à la corbeille, et la vider.

use std::path::PathBuf;

use anyhow::Result;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::UI::Shell::*;
use windows::core::{HSTRING, PCWSTR};

use crate::advice::is_protected;

/// Met ces chemins à la corbeille. Renvoie, dans le même ordre, ceux qui y sont vraiment partis.
///
/// Ce qui est trop gros pour la corbeille serait effacé pour de bon : Windows demande alors
/// confirmation dans sa propre fenêtre (`FOF_WANTNUKEWARNING`).
pub fn trash(paths: &[PathBuf]) -> Result<Vec<bool>> {
    let allowed: Vec<&PathBuf> = paths.iter().filter(|p| !is_protected(p)).collect();
    if !allowed.is_empty() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOperationFlags(FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOFX_RECYCLEONDELETE)?;
            let mut any = false;
            for p in &allowed {
                // Disparu entre-temps : rien à faire.
                if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p.as_os_str()), None) {
                    op.DeleteItem(&item, None)?;
                    any = true;
                }
            }
            if any {
                // Une annulation au milieu est aussi une « erreur » : seul compte ce qui a disparu.
                let _ = op.PerformOperations();
            }
        }
    }
    Ok(paths.iter().map(|p| !is_protected(p) && p.symlink_metadata().is_err()).collect())
}

/// Ce que contient la corbeille, tous disques confondus.
pub fn bin_size() -> u64 {
    let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    match unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) } {
        Ok(()) => info.i64Size.max(0) as u64,
        Err(_) => 0,
    }
}

pub fn empty_bin() -> Result<()> {
    unsafe {
        SHEmptyRecycleBinW(None, PCWSTR::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Touche à la vraie corbeille : à lancer à la main, avec `-- --ignored`.
    #[test]
    #[ignore]
    fn goes_to_the_real_bin() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("target");
        let f = dir.join("balai-essai-corbeille.txt");
        std::fs::write(&f, b"essai").unwrap();
        let safe = PathBuf::from(r"C:\Windows\notepad.exe");
        let before = bin_size();
        assert_eq!(trash(&[f.clone(), safe.clone()]).unwrap(), [true, false]);
        assert!(!f.exists() && safe.exists());
        assert!(bin_size() > before, "effacé au lieu d'être mis à la corbeille");
    }
}
