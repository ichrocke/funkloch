//! Kopie zuletzt geprüfter Kataloge im Datenverzeichnis (`catalog/`).
//!
//! So kann der Launcher den Katalog einer Quelle auch anzeigen, wenn z. B.
//! der USB-Stick gerade nicht eingesteckt ist. Die Kopie wird beim Laden
//! erneut gegen die Signatur geprüft.

use std::path::PathBuf;

use ed25519_dalek::VerifyingKey;
use sha2::{Digest, Sha256};

use crate::catalog::{Catalog, CatalogLocation, VerifiedCatalog, CATALOG_FILE, SIGNATURE_FILE};
use crate::error::{Error, Result};
use crate::paths::DataDir;
use crate::signature;
use crate::state::write_atomic;

/// Ordnername für eine Quelle: Kurz-Hash der Quellenadresse.
fn cache_dir(data: &DataDir, location: &CatalogLocation) -> PathBuf {
    let digest = Sha256::digest(location.catalog_url().as_str().as_bytes());
    data.catalog_dir().join(&hex::encode(digest)[..16])
}

/// Legt eine Kopie des geprüften Katalogs (inkl. Signatur) ab.
pub fn store(data: &DataDir, verified: &VerifiedCatalog) -> Result<()> {
    let dir = cache_dir(data, &verified.location);
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    // Erst die Signatur, dann den Katalog: passt beides nicht zusammen,
    // schlägt das spätere Laden fehl – es wird nie Ungeprüftes benutzt.
    write_atomic(&dir.join(SIGNATURE_FILE), verified.raw_signature.as_bytes())?;
    write_atomic(&dir.join(CATALOG_FILE), &verified.raw)
}

/// Lädt die Kopie zu einer Quelle und prüft sie erneut.
/// Relative Adressen zeigen weiterhin auf die ursprüngliche Quelle.
pub fn load(
    data: &DataDir,
    location: &CatalogLocation,
    trusted: &[VerifyingKey],
) -> Result<VerifiedCatalog> {
    let dir = cache_dir(data, location);
    let cat_path = dir.join(CATALOG_FILE);
    let sig_path = dir.join(SIGNATURE_FILE);
    let raw = std::fs::read(&cat_path).map_err(|e| Error::io(&cat_path, e))?;
    let raw_signature = std::fs::read_to_string(&sig_path).map_err(|e| Error::io(&sig_path, e))?;
    signature::verify(trusted, &raw, &raw_signature)?;
    let catalog = Catalog::from_json(&raw)?;
    Ok(VerifiedCatalog {
        catalog,
        location: location.clone(),
        raw,
        raw_signature,
    })
}
