//! Datenverzeichnis (FUNKLOCH.md §4.3).
//!
//! ```text
//! <datenverzeichnis>/
//! ├── state.json
//! ├── catalog/
//! ├── modules/<modul-id>/<version>/
//! ├── packs/<paket-id>/<version>/
//! └── downloads/
//! ```

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::names::{validate_id, validate_version};

/// Umgebungsvariable, mit der sich das Datenverzeichnis überschreiben lässt.
pub const DATA_DIR_ENV: &str = "FUNKLOCH_DATA_DIR";

/// Plattformgerechtes Standard-Datenverzeichnis.
///
/// Es wird bewusst das *lokale* (nicht servergespiegelte) Verzeichnis genutzt,
/// da Inhalte sehr groß werden können – unter Windows also `%LOCALAPPDATA%`.
pub fn default_data_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("de", "Chaosinstitut", "Funkloch")
        .map(|d| d.data_local_dir().to_path_buf())
}

/// Ermittelt das Datenverzeichnis: ausdrückliche Angabe → Umgebungsvariable
/// [`DATA_DIR_ENV`] → Standard.
pub fn resolve_data_dir(explicit: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(p) = explicit.filter(|p| !p.as_os_str().is_empty()) {
        return Ok(p);
    }
    if let Some(p) = std::env::var_os(DATA_DIR_ENV).filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(p));
    }
    default_data_dir().ok_or(Error::DataDirUnavailable)
}

/// Zugriff auf die Unterordner des Datenverzeichnisses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDir {
    root: PathBuf,
}

impl DataDir {
    /// Öffnet (und legt bei Bedarf an) ein Datenverzeichnis.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let dir = Self { root: root.into() };
        for sub in [
            dir.root.clone(),
            dir.catalog_dir(),
            dir.modules_dir(),
            dir.packs_dir(),
            dir.downloads_dir(),
        ] {
            std::fs::create_dir_all(&sub).map_err(|e| Error::io(&sub, e))?;
        }
        Ok(dir)
    }

    /// Wurzel des Datenverzeichnisses.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Pfad von `state.json`.
    pub fn state_file(&self) -> PathBuf {
        self.root.join("state.json")
    }

    /// Ordner für zuletzt geprüfte Kataloge.
    pub fn catalog_dir(&self) -> PathBuf {
        self.root.join("catalog")
    }

    /// Ordner aller Module.
    pub fn modules_dir(&self) -> PathBuf {
        self.root.join("modules")
    }

    /// Ordner aller Pakete.
    pub fn packs_dir(&self) -> PathBuf {
        self.root.join("packs")
    }

    /// Ordner für temporäre Downloads.
    pub fn downloads_dir(&self) -> PathBuf {
        self.root.join("downloads")
    }

    /// `modules/<id>/<version>` (ID und Version werden geprüft).
    pub fn module_dir(&self, id: &str, version: &str) -> Result<PathBuf> {
        validate_id(id)?;
        validate_version(version)?;
        Ok(self.modules_dir().join(id).join(version))
    }

    /// `moduldaten/<id>`: Daten, die ein Modul speichert (z. B. Notizen). Liegt
    /// bewusst nicht unter `modules/`, damit Aktualisieren und Entfernen des
    /// Moduls die Daten nicht löschen.
    pub fn module_data_dir(&self, id: &str) -> Result<PathBuf> {
        validate_id(id)?;
        Ok(self.root.join("moduldaten").join(id))
    }

    /// `packs/<id>/<version>` (ID und Version werden geprüft).
    pub fn pack_dir(&self, id: &str, version: &str) -> Result<PathBuf> {
        validate_id(id)?;
        validate_version(version)?;
        Ok(self.packs_dir().join(id).join(version))
    }
}

/// Belegter Speicher eines Ordners in Bytes (rekursiv, Symlinks werden nicht verfolgt).
pub fn dir_size(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    std::fs::read_dir(path)
        .map(|rd| rd.flatten().map(|e| dir_size(&e.path())).sum())
        .unwrap_or(0)
}

/// Freier Speicher (für normale Benutzer verfügbar) auf dem Laufwerk von `path`.
pub fn available_space(path: &Path) -> Option<u64> {
    // Zum nächsten existierenden Elternordner gehen.
    let mut p = Some(path);
    while let Some(cur) = p {
        if cur.exists() {
            return fs4::available_space(cur).ok();
        }
        p = cur.parent();
    }
    None
}

/// Größte Datei, die FAT/FAT32 aufnimmt: 4 GiB − 1 Byte.
pub const FAT_MAX_FILE: u64 = u32::MAX as u64;

/// Kann ein Dateisystem mit diesem Namen (Groß-/Kleinschreibung egal, wie
/// [`filesystem_name`] ihn liefert) eine Datei dieser Größe speichern?
/// Nur FAT-Varianten sind bekannt begrenzt ([`FAT_MAX_FILE`]); ein
/// unbekanntes oder nicht ermitteltes Dateisystem gilt als geeignet –
/// die Prüfung soll nie grundlos blockieren.
pub fn filesystem_holds_file(name: Option<&str>, size: u64) -> bool {
    let fat = name.is_some_and(|n| {
        ["fat", "fat12", "fat16", "fat32", "vfat", "msdos", "umsdos"]
            .iter()
            .any(|f| n.eq_ignore_ascii_case(f))
    });
    !fat || size <= FAT_MAX_FILE
}

/// Name des Dateisystems, auf dem `path` liegt (z. B. `apfs`, `msdos`, `vfat`,
/// `FAT32`, `NTFS`), oder `None`, wenn er sich nicht ermitteln lässt oder die
/// Plattform nicht unterstützt wird. Nicht vorhandene Pfade: nächster
/// vorhandener Elternordner.
pub fn filesystem_name(path: &Path) -> Option<String> {
    let mut p = Some(path);
    while let Some(cur) = p {
        if cur.exists() {
            return filesystem_name_of(cur);
        }
        p = cur.parent();
    }
    None
}

#[cfg(target_os = "macos")]
fn filesystem_name_of(path: &Path) -> Option<String> {
    let st = rustix::fs::statfs(path).ok()?;
    let bytes: Vec<u8> = st
        .f_fstypename
        .iter()
        .map(|c| c.cast_unsigned())
        .take_while(|b| *b != 0)
        .collect();
    String::from_utf8(bytes).ok()
}

/// Linux liefert nur die Kennzahl des Dateisystems; wir erkennen FAT.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn filesystem_name_of(path: &Path) -> Option<String> {
    let st = rustix::fs::statfs(path).ok()?;
    // MSDOS_SUPER_MAGIC (FAT12/16/32, vfat); der Literal passt sich dem Feldtyp an.
    (st.f_type == 0x4d44).then(|| "vfat".to_string())
}

#[cfg(windows)]
fn filesystem_name_of(path: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetVolumePathNameW(file: *const u16, buffer: *mut u16, len: u32) -> i32;
        fn GetVolumeInformationW(
            root: *const u16,
            volume_name: *mut u16,
            volume_name_len: u32,
            serial: *mut u32,
            max_component: *mut u32,
            flags: *mut u32,
            fs_name: *mut u16,
            fs_name_len: u32,
        ) -> i32;
    }

    const ROOT_LEN: u32 = 1024;
    const FS_LEN: u32 = 64;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut root = vec![0u16; ROOT_LEN as usize];
    let mut fs = vec![0u16; FS_LEN as usize];
    // SAFETY: Alle Zeiger zeigen auf lebende, ausreichend große Puffer
    // (Längen wie angegeben); der Pfad ist nullterminiert. Nicht benötigte
    // Ausgaben sind null.
    let ok = unsafe {
        GetVolumePathNameW(wide.as_ptr(), root.as_mut_ptr(), ROOT_LEN) != 0
            && GetVolumeInformationW(
                root.as_ptr(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs.as_mut_ptr(),
                FS_LEN,
            ) != 0
    };
    if !ok {
        return None;
    }
    let len = fs.iter().position(|c| *c == 0).unwrap_or(fs.len());
    Some(String::from_utf16_lossy(&fs[..len]))
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    windows
)))]
fn filesystem_name_of(_path: &Path) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_wins() {
        let p = resolve_data_dir(Some(PathBuf::from("/x/y"))).unwrap();
        assert_eq!(p, PathBuf::from("/x/y"));
    }

    #[test]
    fn creates_layout() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDir::open(tmp.path().join("data")).unwrap();
        assert!(d.modules_dir().is_dir());
        assert!(d.packs_dir().is_dir());
        assert!(d.downloads_dir().is_dir());
        assert!(d.catalog_dir().is_dir());
        assert!(d.module_dir("../x", "1").is_err());
        assert!(d.pack_dir("x", "..").is_err());
        std::fs::write(d.packs_dir().join("f"), b"12345").unwrap();
        assert_eq!(dir_size(&d.packs_dir()), 5);
        assert!(available_space(&d.root().join("nicht-da")).is_some());
    }

    #[test]
    fn fat_cannot_hold_files_over_4_gib() {
        const GIB: u64 = 1 << 30;
        for fat in ["FAT32", "fat32", "FAT", "vfat", "msdos", "MSDOS"] {
            assert!(filesystem_holds_file(Some(fat), 4 * GIB - 1), "{fat}");
            assert!(!filesystem_holds_file(Some(fat), 4 * GIB), "{fat}");
            assert!(filesystem_holds_file(Some(fat), 0), "{fat}");
        }
        for ok in ["NTFS", "exFAT", "apfs", "ext4", "btrfs", "hfs", ""] {
            assert!(filesystem_holds_file(Some(ok), 40 * GIB), "{ok}");
        }
        // Nicht ermittelt: nie blockieren.
        assert!(filesystem_holds_file(None, 40 * GIB));
    }

    #[test]
    fn filesystem_name_of_a_real_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let name = filesystem_name(&tmp.path().join("noch/nicht/da"));
        // Plattformabhängig; wo es unterstützt wird, ist der Name nicht leer.
        if cfg!(any(target_os = "macos", windows)) {
            assert!(name.is_some_and(|n| !n.is_empty()));
        }
    }
}
