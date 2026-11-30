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
}
