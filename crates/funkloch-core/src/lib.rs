//! # funkloch-core
//!
//! Gemeinsame Bausteine von Funkloch (siehe `FUNKLOCH.md`):
//!
//! - [`aufraeumen`] – was im Datenordner gefahrlos weg kann
//! - [`bereitschaft`] – Bereitschafts-Check: Käme man offline zurecht?
//! - [`catalog`] – Katalogformat, Prüfung, relative Adressen
//! - [`signature`] – Ed25519-Signaturen für `catalog.json`
//! - [`trusted_keys`] – eingebaute öffentliche Schlüssel
//! - [`platform`] – Plattform-Erkennung
//! - [`paths`] – Datenverzeichnis
//! - [`state`] – `state.json`
//! - [`install`] – atomare Installation mit SHA-256-Prüfung
//! - [`net`] – HTTPS: Katalog laden, Downloads mit Fortsetzen
//! - [`selfupdate`] – Selbstaktualisierung des Launchers
//! - [`mirror`] – Spiegel neben einem lokalen Katalog lesen (USB-Stick)
//! - [`sicherung`] – eigene Daten sichern und wiederherstellen
//! - [`stick`] – Spiegel schreiben (Funkloch auf einen USB-Stick)
//! - [`split`] – große Dateien für FAT32-Sticks in Teile aufteilen und zusammensetzen
//! - [`suche`] – gemeinsame Bausteine für `GET /api/search`
//! - [`sammler`] – „Suche über alles“: laufende Module abfragen und Treffer sammeln
//! - [`manifest`] – `module.toml`
//! - [`share`] – Freigabe im Heimnetz (`funkloch-freigabe`)
//! - [`i18n`] – Übersetzungen (Fluent)
//! - [`theme`] – Design aus `design/theme.toml`
//! - [`web`] – gemeinsame Browser-Bausteine der Module (Ton)
//!
//! Der Kern enthält keine Oberflächentexte; Fehler sind typisiert und tragen
//! einen Übersetzungsschlüssel ([`Error::key`]).

#![warn(missing_docs)]

pub mod aufraeumen;
pub mod bereitschaft;
pub mod cache;
pub mod catalog;
pub mod error;
pub mod i18n;
pub mod install;
pub mod instance;
pub mod launch;
pub mod manifest;
pub mod mirror;
pub mod names;
pub mod net;
pub mod paths;
pub mod platform;
pub mod sammler;
pub mod selfupdate;
pub mod share;
pub mod sicherung;
pub mod signature;
pub mod split;
pub mod state;
pub mod stick;
pub mod suche;
pub mod theme;
pub mod trusted_keys;
pub mod web;

pub use error::{Error, Result, StickProblem};

/// Re-Export, damit Programme keine eigene Abhängigkeit brauchen.
pub use ed25519_dalek::{SigningKey, VerifyingKey};

/// Version des aufrufenden Programms: die `version` aus dessen `Cargo.toml`
/// oder, falls beim Bauen die angegebene Umgebungsvariable gesetzt ist, deren
/// Wert (nur für Testbuilds, z. B. `0.2.0.3`; siehe `scripts/test-release-mac.sh`).
///
/// Jedes Programm hat eine eigene Variable, damit ein Testbuild nur das
/// betrifft, was gemeint ist: `FUNKLOCH_VERSION_OVERRIDE` (Launcher),
/// `FUNKLOCH_WIKI_VERSION_OVERRIDE`, `FUNKLOCH_KARTE_VERSION_OVERRIDE`.
///
/// ```
/// const VERSION: &str = funkloch_core::programm_version!("FUNKLOCH_BEISPIEL_OVERRIDE");
/// assert!(!VERSION.is_empty());
/// ```
#[macro_export]
macro_rules! programm_version {
    ($variable:literal) => {
        match option_env!($variable) {
            Some(v) if !v.is_empty() => v,
            _ => env!("CARGO_PKG_VERSION"),
        }
    };
}
