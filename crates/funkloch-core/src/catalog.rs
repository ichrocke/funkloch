//! Katalogformat (FUNKLOCH.md §5): Typen, Prüfung und Auflösung relativer Adressen.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ed25519_dalek::VerifyingKey;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::error::{Error, Result};
use crate::names::{is_sha256_hex, validate_file_name, validate_id, validate_version};
use crate::signature;

/// Höchste Schema-Version, die dieser Kern versteht.
pub const SUPPORTED_SCHEMA: u32 = 1;

/// Dateiname des Katalogs in einer Quelle.
pub const CATALOG_FILE: &str = "catalog.json";
/// Dateiname der Signatur neben dem Katalog.
pub const SIGNATURE_FILE: &str = "catalog.json.sig";

/// Eingebaute Standardquelle: der Katalog des neuesten GitHub-Releases.
/// Die Signatur liegt daneben (`catalog.json.sig`).
pub const DEFAULT_CATALOG_URL: &str =
    "https://github.com/ichrocke/funkloch/releases/latest/download/catalog.json";

/// Text in mehreren Sprachen, z. B. `{ "de": "Karte", "en": "Map" }`.
pub type LocalizedText = BTreeMap<String, String>;

/// Wählt den passenden Text für eine Sprache: gewünschte Sprache → `de` → `en` → erster Eintrag.
pub fn localized<'a>(text: &'a LocalizedText, lang: &str) -> &'a str {
    text.get(lang)
        .or_else(|| text.get("de"))
        .or_else(|| text.get("en"))
        .or_else(|| text.values().next())
        .map(String::as_str)
        .unwrap_or("")
}

/// Der gesamte Katalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catalog {
    /// Schema-Version (derzeit `1`).
    pub schema: u32,
    /// Erstellungszeitpunkt (RFC 3339), nur zur Anzeige.
    #[serde(default)]
    pub generated: String,
    /// Name des Katalogs.
    pub name: String,
    /// Verfügbare Module.
    #[serde(default)]
    pub modules: Vec<ModuleEntry>,
    /// Verfügbare Inhaltspakete.
    #[serde(default)]
    pub packs: Vec<PackEntry>,
    /// Der Launcher selbst (für die Selbstaktualisierung). Optional – ältere
    /// Kataloge ohne dieses Feld bleiben gültig.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launcher: Option<LauncherEntry>,
}

/// Der Launcher (`funkloch`) im Katalog: neueste Version und Archive je Plattform.
///
/// Jedes Archiv (`.tar.gz` oder `.zip`) enthält im Wurzelordner das Programm
/// `funkloch` bzw. `funkloch.exe` – unter macOS stattdessen das Bündel
/// `Funkloch.app`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LauncherEntry {
    /// Version des Launchers.
    pub version: String,
    /// Archive je Plattform-Kennung (siehe [`crate::platform`]).
    pub builds: BTreeMap<String, FileRef>,
}

/// Ein Modul (Programm) im Katalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleEntry {
    /// Eindeutige ID, z. B. `funkloch-wiki`.
    pub id: String,
    /// Anzeigename.
    pub name: LocalizedText,
    /// Beschreibung.
    #[serde(default)]
    pub description: LocalizedText,
    /// Version des Moduls.
    pub version: String,
    /// Mindestens benötigte Launcher-Version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_launcher: Option<String>,
    /// Programme je Plattform-Kennung (siehe [`crate::platform`]).
    pub builds: BTreeMap<String, FileRef>,
}

/// Ein Inhaltspaket im Katalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackEntry {
    /// Eindeutige ID, z. B. `wikipedia-de-mini`.
    pub id: String,
    /// ID des Moduls, das dieses Paket anzeigt.
    pub module: String,
    /// Anzeigename.
    pub name: LocalizedText,
    /// Beschreibung.
    #[serde(default)]
    pub description: LocalizedText,
    /// Version des Pakets (z. B. `2026-11`).
    pub version: String,
    /// Sprache des Inhalts (z. B. `de`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Dateien des Pakets.
    pub files: Vec<FileRef>,
    /// Lizenz des Inhalts (Pflicht, wird angezeigt).
    pub license: String,
    /// Herkunft des Inhalts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Namensnennung (wird angezeigt).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribution: Option<String>,
}

impl PackEntry {
    /// Gesamtgröße aller Dateien in Bytes.
    pub fn total_size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    /// Größe der größten einzelnen Datei in Bytes (0 ohne Dateien).
    pub fn largest_file(&self) -> u64 {
        self.files.iter().map(|f| f.size).max().unwrap_or(0)
    }
}

/// Verweis auf eine herunterladbare Datei.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRef {
    /// Adresse – absolut oder relativ zur Katalogdatei.
    pub url: String,
    /// SHA-256 als Hex-Text (64 Zeichen).
    pub sha256: String,
    /// Größe in Bytes.
    pub size: u64,
}

impl FileRef {
    /// Dateiname (letzter Pfadteil der Adresse, ohne `?…`/`#…`), geprüft.
    pub fn file_name(&self) -> Result<String> {
        let without_query = self
            .url
            .split(['?', '#'])
            .next()
            .unwrap_or_default()
            .trim_end_matches('/');
        let last = without_query.rsplit('/').next().unwrap_or_default();
        let decoded = percent_decode(last);
        validate_file_name(&decoded)?;
        Ok(decoded)
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    (b as char).to_digit(16).map(|v| v as u8)
}

impl Catalog {
    /// Liest einen Katalog aus JSON (ohne Signaturprüfung) und prüft ihn inhaltlich.
    pub fn from_json(bytes: &[u8]) -> Result<Self> {
        let catalog: Catalog =
            serde_json::from_slice(bytes).map_err(|e| Error::CatalogInvalid {
                detail: e.to_string(),
            })?;
        catalog.validate()?;
        Ok(catalog)
    }

    /// Inhaltliche Prüfung: Schema-Version, IDs, Versionen, Prüfsummen, doppelte Einträge.
    pub fn validate(&self) -> Result<()> {
        if self.schema == 0 || self.schema > SUPPORTED_SCHEMA {
            return Err(Error::CatalogSchemaUnsupported {
                found: self.schema,
                supported: SUPPORTED_SCHEMA,
            });
        }
        let invalid = |detail: String| Error::CatalogInvalid { detail };
        let mut seen = BTreeSet::new();
        for m in &self.modules {
            validate_id(&m.id).map_err(|_| invalid(format!("module id {:?}", m.id)))?;
            validate_version(&m.version)
                .map_err(|_| invalid(format!("module {} version {:?}", m.id, m.version)))?;
            if !seen.insert(("module", m.id.as_str())) {
                return Err(invalid(format!("duplicate module {}", m.id)));
            }
            if m.builds.is_empty() {
                return Err(invalid(format!("module {} has no builds", m.id)));
            }
            for (platform, file) in &m.builds {
                check_file_ref(file)
                    .map_err(|d| invalid(format!("module {} {platform}: {d}", m.id)))?;
            }
        }
        if let Some(l) = &self.launcher {
            validate_version(&l.version)
                .map_err(|_| invalid(format!("launcher version {:?}", l.version)))?;
            if l.builds.is_empty() {
                return Err(invalid("launcher has no builds".into()));
            }
            for (platform, file) in &l.builds {
                check_file_ref(file).map_err(|d| invalid(format!("launcher {platform}: {d}")))?;
            }
        }
        for p in &self.packs {
            validate_id(&p.id).map_err(|_| invalid(format!("pack id {:?}", p.id)))?;
            validate_id(&p.module).map_err(|_| invalid(format!("pack {} module", p.id)))?;
            validate_version(&p.version)
                .map_err(|_| invalid(format!("pack {} version {:?}", p.id, p.version)))?;
            if !seen.insert(("pack", p.id.as_str())) {
                return Err(invalid(format!("duplicate pack {}", p.id)));
            }
            if p.files.is_empty() {
                return Err(invalid(format!("pack {} has no files", p.id)));
            }
            let mut names = BTreeSet::new();
            for f in &p.files {
                check_file_ref(f).map_err(|d| invalid(format!("pack {}: {d}", p.id)))?;
                let name = f
                    .file_name()
                    .map_err(|_| invalid(format!("pack {}: file name of {}", p.id, f.url)))?;
                if !names.insert(name.to_ascii_lowercase()) {
                    return Err(invalid(format!("pack {}: duplicate file {name}", p.id)));
                }
            }
        }
        Ok(())
    }

    /// Modul nach ID suchen.
    pub fn module(&self, id: &str) -> Option<&ModuleEntry> {
        self.modules.iter().find(|m| m.id == id)
    }

    /// Paket nach ID suchen.
    pub fn pack(&self, id: &str) -> Option<&PackEntry> {
        self.packs.iter().find(|p| p.id == id)
    }
}

fn check_file_ref(f: &FileRef) -> std::result::Result<(), String> {
    if f.url.trim().is_empty() {
        return Err("empty url".into());
    }
    if !is_sha256_hex(&f.sha256) {
        return Err(format!("sha256 of {} is not 64 hex characters", f.url));
    }
    Ok(())
}

/// Wo eine Datei liegt, nachdem ihre Adresse aufgelöst wurde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved {
    /// Lokale Datei (Ordner, USB-Stick).
    Local(PathBuf),
    /// Datei im Netz (HTTP/HTTPS) – Download folgt in Meilenstein M4.
    Remote(Url),
}

/// Ort eines Katalogs. Relative Adressen werden dagegen aufgelöst.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogLocation {
    /// Basisadresse = Adresse der Katalogdatei.
    base: Url,
}

impl CatalogLocation {
    /// Katalog in einem lokalen Ordner (der Ordner enthält `catalog.json`).
    pub fn local_dir(dir: impl AsRef<Path>) -> Result<Self> {
        let dir = dir.as_ref();
        let abs = std::path::absolute(dir).map_err(|e| Error::io(dir, e))?;
        let base = Url::from_file_path(abs.join(CATALOG_FILE)).map_err(|_| Error::UrlInvalid {
            url: dir.display().to_string(),
        })?;
        Ok(Self { base })
    }

    /// Katalog unter einer Adresse (Adresse der Datei `catalog.json` selbst).
    /// Endet die Adresse auf `/`, wird `catalog.json` angehängt.
    pub fn url(catalog_url: &str) -> Result<Self> {
        let mut base = Url::parse(catalog_url.trim()).map_err(|_| Error::UrlInvalid {
            url: catalog_url.to_string(),
        })?;
        if base.path().ends_with('/') {
            base = base.join(CATALOG_FILE).map_err(|_| Error::UrlInvalid {
                url: catalog_url.to_string(),
            })?;
        }
        match base.scheme() {
            "http" | "https" | "file" => Ok(Self { base }),
            _ => Err(Error::UrlUnsupported {
                url: catalog_url.to_string(),
            }),
        }
    }

    /// Adresse der Katalogdatei.
    pub fn catalog_url(&self) -> &Url {
        &self.base
    }

    /// Adresse der Signatur: Katalogadresse mit angehängtem `.sig`.
    pub fn signature_url(&self) -> Url {
        let mut u = self.base.clone();
        u.set_query(None);
        u.set_fragment(None);
        let path = format!("{}.sig", u.path());
        u.set_path(&path);
        u
    }

    /// Ist das eine lokale Quelle?
    pub fn is_local(&self) -> bool {
        self.base.scheme() == "file"
    }

    /// Ordner, in dem `catalog.json` liegt – nur bei lokalen Quellen.
    pub fn local_folder(&self) -> Option<PathBuf> {
        if !self.is_local() {
            return None;
        }
        self.base
            .to_file_path()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
    }

    /// Löst eine (ggf. relative) Adresse aus dem Katalog auf.
    ///
    /// Ein Katalog aus dem Netz darf nicht auf lokale Dateien (`file:`) zeigen.
    pub fn resolve(&self, reference: &str) -> Result<Resolved> {
        let joined = self.base.join(reference).map_err(|_| Error::UrlInvalid {
            url: reference.to_string(),
        })?;
        match joined.scheme() {
            "file" if self.is_local() => {
                let path = joined.to_file_path().map_err(|_| Error::UrlInvalid {
                    url: reference.to_string(),
                })?;
                Ok(Resolved::Local(path))
            }
            "http" | "https" => Ok(Resolved::Remote(joined)),
            _ => Err(Error::UrlUnsupported {
                url: reference.to_string(),
            }),
        }
    }
}

/// Ein geprüfter Katalog zusammen mit seinem Ort.
#[derive(Debug, Clone)]
pub struct VerifiedCatalog {
    /// Der Katalog.
    pub catalog: Catalog,
    /// Woher er kommt (für relative Adressen).
    pub location: CatalogLocation,
    /// Originalbytes von `catalog.json` (für eine Kopie im Datenverzeichnis).
    pub raw: Vec<u8>,
    /// Originaltext der Signatur.
    pub raw_signature: String,
}

/// Lädt `catalog.json` und `catalog.json.sig` aus einem lokalen Ordner, prüft die
/// Signatur gegen die vertrauenswürdigen Schlüssel und danach den Inhalt.
pub fn load_local_catalog(dir: &Path, trusted: &[VerifyingKey]) -> Result<VerifiedCatalog> {
    let location = CatalogLocation::local_dir(dir)?;
    let catalog_path = dir.join(CATALOG_FILE);
    let sig_path = dir.join(SIGNATURE_FILE);
    let raw = std::fs::read(&catalog_path).map_err(|e| Error::io(&catalog_path, e))?;
    let raw_signature = match std::fs::read_to_string(&sig_path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::SignatureMissing { path: sig_path })
        }
        Err(e) => return Err(Error::io(&sig_path, e)),
    };
    signature::verify(trusted, &raw, &raw_signature)?;
    let catalog = Catalog::from_json(&raw)?;
    Ok(VerifiedCatalog {
        catalog,
        location,
        raw,
        raw_signature,
    })
}

/// Höchstgröße von `catalog.json` aus dem Netz.
pub const MAX_CATALOG_BYTES: u64 = 8 * 1024 * 1024;
/// Höchstgröße von `catalog.json.sig` aus dem Netz.
pub const MAX_SIGNATURE_BYTES: u64 = 4 * 1024;

/// Lädt `catalog.json` und die Signatur daneben (`catalog.json.sig`) von einer
/// HTTPS-Adresse, prüft die Signatur und danach den Inhalt.
///
/// Relative Adressen im Katalog werden gegen die angefragte Katalogadresse
/// aufgelöst (nicht gegen das Ziel einer Weiterleitung).
pub fn load_remote_catalog(
    net: &crate::net::Net,
    catalog_url: &str,
    trusted: &[VerifyingKey],
) -> Result<VerifiedCatalog> {
    let location = CatalogLocation::url(catalog_url)?;
    if location.is_local() {
        return Err(Error::UrlUnsupported {
            url: catalog_url.to_string(),
        });
    }
    let raw = net.fetch_bytes(location.catalog_url(), MAX_CATALOG_BYTES)?;
    let sig_url = location.signature_url();
    let sig = match net.fetch_bytes(&sig_url, MAX_SIGNATURE_BYTES) {
        Ok(b) => b,
        Err(Error::HttpStatus { status: 404, .. }) => {
            return Err(Error::SignatureMissing {
                path: PathBuf::from(sig_url.as_str()),
            })
        }
        Err(e) => return Err(e),
    };
    let raw_signature = String::from_utf8(sig).map_err(|_| Error::SignatureMalformed)?;
    signature::verify(trusted, &raw, &raw_signature)?;
    let catalog = Catalog::from_json(&raw)?;
    Ok(VerifiedCatalog {
        catalog,
        location,
        raw,
        raw_signature,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_fallback() {
        let mut t = LocalizedText::new();
        t.insert("en".into(), "Map".into());
        assert_eq!(localized(&t, "de"), "Map");
        t.insert("de".into(), "Karte".into());
        assert_eq!(localized(&t, "fr"), "Karte");
        assert_eq!(localized(&LocalizedText::new(), "de"), "");
    }

    #[test]
    fn file_name_from_url() {
        let f = FileRef {
            url: "packs/wiki%20de.zim?x=1".into(),
            sha256: "0".repeat(64),
            size: 1,
        };
        assert_eq!(f.file_name().unwrap(), "wiki de.zim");
        let bad = FileRef {
            url: "packs/..".into(),
            ..f.clone()
        };
        assert!(bad.file_name().is_err());
        let enc = FileRef {
            url: "packs/..%2F..%2Fx".into(),
            ..f
        };
        assert!(enc.file_name().is_err());
    }

    #[test]
    fn signature_url_and_directory_urls() {
        let l = CatalogLocation::url(
            "https://github.com/ichrocke/funkloch/releases/latest/download/catalog.json",
        )
        .unwrap();
        assert_eq!(
            l.signature_url().as_str(),
            "https://github.com/ichrocke/funkloch/releases/latest/download/catalog.json.sig"
        );
        let d = CatalogLocation::url("https://example.org/funkloch/").unwrap();
        assert_eq!(
            d.catalog_url().as_str(),
            "https://example.org/funkloch/catalog.json"
        );
    }

    #[test]
    fn percent_decoding_edge_cases() {
        assert_eq!(percent_decode("a%"), "a%");
        assert_eq!(percent_decode("a%2"), "a%2");
        assert_eq!(percent_decode("a%20"), "a ");
        assert_eq!(percent_decode("%zz"), "%zz");
    }
}
