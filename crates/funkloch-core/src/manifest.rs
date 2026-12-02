//! `module.toml` – Beschreibung eines Moduls (FUNKLOCH.md §6).
//!
//! ```toml
//! id = "funkloch-wiki"
//! version = "0.1.0"
//! executable = "funkloch-wiki"   # unter Windows automatisch .exe
//! accepts_packs = ["zim"]
//!
//! needs_packs = true             # optional: false = startet ohne Inhaltspaket
//! data_dir = false               # optional: true = bekommt `--daten <ordner>`
//! suche = false                  # optional: true = bietet `GET /api/search` (Format 1, docs/suche.md)
//!
//! [freigabe]                     # optional: im Heimnetz freigebbar (docs/freigabe.md)
//! pfad = "wiki"                  # Pfadsegment unter der Freigabe (a–z, 0–9, -)
//! name = "Funkloch Wiki"         # Anzeigename
//! schreibt = false               # true: Modul ändert Daten (ohne Zugangscode nur lesend freigegeben)
//!
//! uses = [{ module = "funkloch-wiki", arg = "--wiki-url" }]   # optional: Helfer-Modul
//! ```

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::names::{validate_file_name, validate_id, validate_version};
use crate::share::{validate_share_name, validate_share_path};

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
    /// Braucht das Modul ein Inhaltspaket zum Starten? (Standard: ja.)
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub needs_packs: bool,
    /// Speichert das Modul eigene Daten? Dann übergibt der Launcher
    /// `--daten <datenverzeichnis>/moduldaten/<id>` (Standard: nein).
    #[serde(default, skip_serializing_if = "is_false")]
    pub data_dir: bool,
    /// Bietet das Modul die einheitliche Suche `GET /api/search` (Format 1,
    /// docs/suche.md)? Dann lohnt es sich für den Launcher, es dafür zu
    /// starten (Standard: nein; alte Manifeste bleiben gültig).
    #[serde(default, skip_serializing_if = "is_false")]
    pub suche: bool,
    /// Abschnitt `[freigabe]`: Das Modul kann über `funkloch-freigabe` im
    /// Heimnetz erscheinen. Fehlt er, gilt ggf. eine eingebaute Vorgabe
    /// ([`crate::share::share_spec`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freigabe: Option<ShareSpec>,
    /// Andere Module, die dieses Modul als Helfer nutzen kann (`uses`). Läuft
    /// der Helfer beim Start, hängt der Launcher `<arg> <ready-Adresse>` an.
    /// Fehlt das Feld, gilt ggf. eine eingebaute Vorgabe
    /// ([`crate::launch::helpers`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uses: Vec<Helper>,
}

/// Eintrag in `uses`: Ein anderes Modul, das dieses als Helfer nutzen kann.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Helper {
    /// ID des Helfer-Moduls, z. B. `funkloch-wiki`.
    pub module: String,
    /// Befehlszeilen-Option, der der Launcher die Adresse des laufenden
    /// Helfers übergibt, z. B. `--wiki-url`.
    pub arg: String,
}

/// Optionen, die der Launcher selbst setzt und die `uses` nicht belegen darf.
const RESERVED_ARGS: &[&str] = &[
    "--bind",
    "--port",
    "--pack",
    "--lang",
    "--daten",
    "--base-path",
];

impl Helper {
    /// Prüft Modul-ID und Option (`--` und a–z, 0–9, `-`; keine vom Launcher belegte).
    pub fn validate(&self) -> Result<()> {
        validate_id(&self.module)?;
        let ok = self.arg.len() <= 40
            && self.arg.strip_prefix("--").is_some_and(|name| {
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            })
            && !RESERVED_ARGS.contains(&self.arg.as_str());
        if ok {
            Ok(())
        } else {
            Err(Error::InvalidName {
                value: self.arg.clone(),
            })
        }
    }
}

fn yes() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// Abschnitt `[freigabe]` in `module.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareSpec {
    /// Pfadsegment unter der Freigabe, z. B. `wiki` (→ `/wiki/`).
    pub pfad: String,
    /// Anzeigename, z. B. `Funkloch Wiki`.
    pub name: String,
    /// Das Modul ändert Daten (z. B. Notizen) – ohne Zugangscode nur lesend freigeben.
    #[serde(default)]
    pub schreibt: bool,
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
        if let Some(f) = &m.freigabe {
            validate_share_path(&f.pfad).map_err(|_| invalid("freigabe.pfad"))?;
            validate_share_name(&f.name).map_err(|_| invalid("freigabe.name"))?;
        }
        for h in &m.uses {
            h.validate().map_err(|_| invalid("uses"))?;
        }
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
    fn old_manifest_without_share_section_is_valid() {
        let m = ModuleManifest::parse(
            "id = \"funkloch-karte\"\nversion = \"0.2.0\"\nexecutable = \"funkloch-karte\"\n",
        )
        .unwrap();
        assert_eq!(m.freigabe, None);
        // Standard: braucht Pakete, keine eigenen Daten.
        assert!(m.needs_packs);
        assert!(!m.data_dir);
    }

    #[test]
    fn parses_needs_packs_and_data_dir() {
        let m = ModuleManifest::parse(
            "id = \"funkloch-notizen\"\nversion = \"0.1.0\"\nexecutable = \"funkloch-notizen\"\naccepts_packs = []\nneeds_packs = false\ndata_dir = true\n",
        )
        .unwrap();
        assert!(!m.needs_packs);
        assert!(m.data_dir);
    }

    #[test]
    fn parses_suche_with_and_without() {
        let ohne = ModuleManifest::parse(
            "id = \"funkloch-wiki\"\nversion = \"0.1.0\"\nexecutable = \"funkloch-wiki\"\n",
        )
        .unwrap();
        assert!(!ohne.suche, "alte Manifeste ohne suche bleiben gültig");
        let mit = ModuleManifest::parse(
            "id = \"funkloch-wiki\"\nversion = \"0.1.0\"\nexecutable = \"funkloch-wiki\"\nsuche = true\n",
        )
        .unwrap();
        assert!(mit.suche);
        // false wird nicht mit ausgeschrieben, true schon.
        assert!(!toml::to_string(&ohne).unwrap().contains("suche"));
        assert!(toml::to_string(&mit).unwrap().contains("suche = true"));
        assert!(ModuleManifest::parse(
            "id = \"funkloch-wiki\"\nversion = \"0.1.0\"\nexecutable = \"funkloch-wiki\"\nsuche = \"ja\"\n"
        )
        .is_err());
    }

    #[test]
    fn parses_share_section() {
        let m = ModuleManifest::parse(
            r#"
id = "funkloch-notizen"
version = "0.1.0"
executable = "funkloch-notizen"

[freigabe]
pfad = "notizen"
name = "Funkloch Notizen"
schreibt = true
"#,
        )
        .unwrap();
        let f = m.freigabe.unwrap();
        assert_eq!(f.pfad, "notizen");
        assert_eq!(f.name, "Funkloch Notizen");
        assert!(f.schreibt);
        // `schreibt` ist optional (Standard: false).
        let m = ModuleManifest::parse(
            "id = \"a\"\nversion = \"1\"\nexecutable = \"a\"\n[freigabe]\npfad = \"wiki\"\nname = \"Wiki\"\n",
        )
        .unwrap();
        assert!(!m.freigabe.unwrap().schreibt);
    }

    #[test]
    fn rejects_invalid_share_section() {
        for (pfad, name) in [
            ("Wiki", "W"),
            ("wiki/x", "W"),
            ("../x", "W"),
            ("", "W"),
            ("-wiki", "W"),
            ("dateien", "W"),
            ("health", "W"),
            ("anmelden", "W"),
            ("wiki", ""),
            ("wiki", "a\nb"),
        ] {
            let text = format!(
                "id = \"a\"\nversion = \"1\"\nexecutable = \"a\"\n[freigabe]\npfad = {pfad:?}\nname = {name:?}\n"
            );
            let r = ModuleManifest::parse(&text);
            assert!(
                matches!(r, Err(Error::ManifestInvalid { .. })),
                "{pfad:?} {name:?}"
            );
        }
        // Pfad fehlt.
        let r = ModuleManifest::parse(
            "id = \"a\"\nversion = \"1\"\nexecutable = \"a\"\n[freigabe]\nname = \"W\"\n",
        );
        assert!(matches!(r, Err(Error::ManifestInvalid { .. })));
    }

    #[test]
    fn parses_uses() {
        let m = ModuleManifest::parse(
            "id = \"funkloch-ki\"\nversion = \"0.1.0\"\nexecutable = \"funkloch-ki\"\nuses = [{ module = \"funkloch-wiki\", arg = \"--wiki-url\" }]\n",
        )
        .unwrap();
        assert_eq!(
            m.uses,
            vec![Helper {
                module: "funkloch-wiki".into(),
                arg: "--wiki-url".into()
            }]
        );
        // Fehlt das Feld: leer.
        let m = ModuleManifest::parse("id = \"a\"\nversion = \"1\"\nexecutable = \"a\"\n").unwrap();
        assert!(m.uses.is_empty());
        for (module, arg) in [
            ("funkloch-wiki", "wiki-url"),
            ("funkloch-wiki", "--"),
            ("funkloch-wiki", "--Wiki"),
            ("funkloch-wiki", "--port"),
            ("funkloch-wiki", "--base-path"),
            ("Wiki", "--wiki-url"),
            ("", "--wiki-url"),
        ] {
            let text = format!(
                "id = \"a\"\nversion = \"1\"\nexecutable = \"a\"\nuses = [{{ module = {module:?}, arg = {arg:?} }}]\n"
            );
            assert!(
                matches!(
                    ModuleManifest::parse(&text),
                    Err(Error::ManifestInvalid { .. })
                ),
                "{module:?} {arg:?}"
            );
        }
    }

    #[test]
    fn rejects_path_in_executable() {
        let r =
            ModuleManifest::parse("id = \"a\"\nversion = \"1\"\nexecutable = \"../../bin/sh\"\n");
        assert!(matches!(r, Err(Error::ManifestInvalid { .. })));
    }
}
