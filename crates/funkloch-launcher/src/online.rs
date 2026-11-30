//! Netz: Kataloge aus dem Internet im Hintergrund laden.
//!
//! Die Oberfläche blockiert nie: Jeder Abruf läuft in einem eigenen Thread,
//! Ergebnisse kommen über einen Kanal zurück. Es gibt keine weiteren
//! Netzwerkzugriffe (keine Telemetrie) – nur Katalog, Downloads und Updates.

use std::sync::mpsc::Sender;

use eframe::egui;
use funkloch_core::cache;
use funkloch_core::catalog::{load_remote_catalog, CatalogLocation, VerifiedCatalog};
use funkloch_core::net::{Net, NetOptions};
use funkloch_core::paths::DataDir;
use funkloch_core::{trusted_keys, Error, VerifyingKey};

/// Nur in Debug-Builds: andere Katalogadresse für die Standardquelle
/// (z. B. ein lokaler Test-Server).
#[cfg(debug_assertions)]
pub const CATALOG_URL_ENV: &str = "FUNKLOCH_CATALOG_URL";
/// Nur in Debug-Builds: zusätzlicher vertrauenswürdiger öffentlicher Schlüssel.
#[cfg(debug_assertions)]
pub const EXTRA_KEY_ENV: &str = "FUNKLOCH_DEV_PUBLIC_KEY";

/// Netz-Einstellungen des Launchers.
#[derive(Clone)]
pub struct NetConfig {
    pub net: Net,
    pub default_url: String,
    pub trusted: Vec<VerifyingKey>,
}

impl NetConfig {
    /// Release-Build: fest eingebaute Adresse und Schlüssel, nur `https://`.
    /// Debug-Build: zusätzlich Umgebungsvariablen für lokale Tests und
    /// `http://127.0.0.1`.
    pub fn from_env() -> Self {
        let mut trusted = trusted_keys::builtin_keys();
        let mut default_url = funkloch_core::catalog::DEFAULT_CATALOG_URL.to_string();
        let mut opts = NetOptions::default();
        #[cfg(debug_assertions)]
        {
            opts.allow_loopback_http = true;
            if let Some(url) = std::env::var(CATALOG_URL_ENV)
                .ok()
                .filter(|u| !u.is_empty())
            {
                default_url = url;
            }
            if let Some(k) = std::env::var(EXTRA_KEY_ENV)
                .ok()
                .and_then(|k| funkloch_core::signature::decode_public_key(&k).ok())
            {
                trusted.push(k);
            }
        }
        #[cfg(not(debug_assertions))]
        let _ = (&mut default_url, &mut opts, &mut trusted);
        Self {
            net: Net::new(opts),
            default_url,
            trusted,
        }
    }
}

/// Ergebnis eines Abrufs.
pub struct Fetched {
    pub generation: u64,
    pub url: String,
    /// Frisch geladen oder Fehler.
    pub result: Result<VerifiedCatalog, Error>,
    /// Zuletzt geprüfte Kopie (falls der Abruf scheiterte).
    pub cached: Option<VerifiedCatalog>,
}

/// Lädt die Kataloge unter `urls` in einem Hintergrund-Thread.
pub fn spawn_fetch(
    cfg: NetConfig,
    data: DataDir,
    urls: Vec<String>,
    generation: u64,
    tx: Sender<Fetched>,
    ctx: egui::Context,
) {
    let spawned = std::thread::Builder::new()
        .name("funkloch-catalog".into())
        .spawn(move || {
            for url in urls {
                let result = load_remote_catalog(&cfg.net, &url, &cfg.trusted);
                let cached = match &result {
                    Ok(vc) => {
                        // Kopie für später (offline). Fehler hier sind nicht schlimm.
                        let _ = cache::store(&data, vc);
                        None
                    }
                    Err(_) => load_cached(&data, &url, &cfg.trusted),
                };
                let _ = tx.send(Fetched {
                    generation,
                    url,
                    result,
                    cached,
                });
                ctx.request_repaint();
            }
        });
    if let Err(e) = spawned {
        eprintln!("funkloch: Hintergrund-Thread konnte nicht starten: {e}");
    }
}

/// Zuletzt geprüfte Kopie eines Katalogs aus dem Netz (ohne Netzzugriff).
pub fn load_cached(data: &DataDir, url: &str, trusted: &[VerifyingKey]) -> Option<VerifiedCatalog> {
    let loc = CatalogLocation::url(url).ok()?;
    cache::load(data, &loc, trusted).ok()
}
