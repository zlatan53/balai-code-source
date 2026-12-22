//! Les disques branchés à ce PC (pas les lecteurs réseau).

use std::path::{Path, PathBuf};

use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows::core::HSTRING;

#[derive(Clone)]
pub struct Drive {
    /// « C:\ »
    pub root: PathBuf,
    pub label: String,
    pub total: u64,
    pub free: u64,
    pub removable: bool,
}

impl Drive {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.free)
    }
}

/// La place libre, à l'instant, du disque où est ce dossier.
pub fn free(path: &Path) -> Option<u64> {
    let mut free = 0;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(path.as_os_str()), None, None, Some(&mut free)) }.ok()?;
    Some(free)
}

pub fn list() -> Vec<Drive> {
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .filter_map(|i| {
            let root = format!("{}:\\", (b'A' + i) as char);
            let w = HSTRING::from(&root);
            let kind = unsafe { GetDriveTypeW(&w) };
            if kind != FIXED && kind != REMOVABLE {
                return None;
            }
            let (mut total, mut free) = (0, 0);
            // Échoue pour un lecteur de cartes vide : on l'ignore.
            unsafe { GetDiskFreeSpaceExW(&w, None, Some(&mut total), Some(&mut free)) }.ok()?;
            let mut name = [0u16; 261];
            let named = unsafe { GetVolumeInformationW(&w, Some(&mut name), None, None, None, None) };
            let len = name.iter().position(|&c| c == 0).unwrap_or(0);
            Some(Drive {
                root: root.into(),
                label: if named.is_ok() { String::from_utf16_lossy(&name[..len]) } else { String::new() },
                total,
                free,
                removable: kind == REMOVABLE,
            })
        })
        .collect()
}

/// Le dossier Téléchargements, même déplacé sur un autre disque.
pub fn downloads() -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    let path = unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string();
        CoTaskMemFree(Some(p.0 as _));
        PathBuf::from(s.ok()?)
    };
    // La racine d'un disque ferait passer tout ce disque pour des téléchargements.
    path.parent().is_some().then_some(path)
}
