//! `module.toml` – Beschreibung eines Moduls (FUNKLOCH.md §6).
//!
//! ```toml
//! id = "funkloch-wiki"
//! version = "0.1.0"
//! executable = "funkloch-wiki"   # unter Windows automatisch .exe
//! accepts_packs = ["zim"]
//! ```

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::names::{validate_file_name, validate_id, validate_version};

/// Dateiname der Modulbeschreibung.
pub const MANIFEST_FILE: &str = "module.toml";

/// Inhalt von `module.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleManifest {
    /// Modul-ID.
    pub id: String,
    /// Version.
    pub version: String,
    /// Programmname ohne `.exe`.
    pub executable: String,
    /// Dateitypen, die das Modul verarbeitet (z. B. `zim`).
    #[serde(default)]
    pub accepts_packs: Vec<String>,
}

impl ModuleManifest {
    /// Liest und prüft `module.toml` aus Text.
    pub fn parse(text: &str) -> Result<Self> {
        let m: ModuleManifest = toml::from_str(text).map_err(|e| Error::ManifestInvalid {
            detail: e.to_string(),
        })?;
        let invalid = |what: &str| Error::ManifestInvalid {
            detail: what.to_string(),
        };
        validate_id(&m.id).map_err(|_| invalid("id"))?;
        validate_version(&m.version).map_err(|_| invalid("version"))?;
        validate_file_name(&m.executable).map_err(|_| invalid("executable"))?;
        Ok(m)
    }

    /// Liest `module.toml` aus einem Modulordner.
    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join(MANIFEST_FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(Error::ManifestMissing)
            }
            Err(e) => return Err(Error::io(&path, e)),
        };
        Self::parse(&text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_spec_example() {
        let m = ModuleManifest::parse(
            r#"
id = "funkloch-wiki"
version = "0.1.0"
executable = "funkloch-wiki"
accepts_packs = ["zim"]
"#,
        )
        .unwrap();
        assert_eq!(m.id, "funkloch-wiki");
        assert_eq!(m.accepts_packs, vec!["zim"]);
    }

    #[test]
    fn rejects_path_in_executable() {
        let r =
            ModuleManifest::parse("id = \"a\"\nversion = \"1\"\nexecutable = \"../../bin/sh\"\n");
        assert!(matches!(r, Err(Error::ManifestInvalid { .. })));
    }
}
