//! # funkloch-core
//!
//! Gemeinsame Bausteine von Funkloch (siehe `FUNKLOCH.md`):
//!
//! - [`catalog`] – Katalogformat, Prüfung, relative Adressen
//! - [`signature`] – Ed25519-Signaturen für `catalog.json`
//! - [`trusted_keys`] – eingebaute öffentliche Schlüssel
//! - [`platform`] – Plattform-Erkennung
//! - [`paths`] – Datenverzeichnis
//! - [`state`] – `state.json`
//! - [`install`] – atomare Installation mit SHA-256-Prüfung
//! - [`net`] – HTTPS: Katalog laden, Downloads mit Fortsetzen
//! - [`selfupdate`] – Selbstaktualisierung des Launchers
//! - [`manifest`] – `module.toml`
//! - [`i18n`] – Übersetzungen (Fluent)
//! - [`theme`] – Design aus `design/theme.toml`
//!
//! Der Kern enthält keine Oberflächentexte; Fehler sind typisiert und tragen
//! einen Übersetzungsschlüssel ([`Error::key`]).

#![warn(missing_docs)]

pub mod cache;
pub mod catalog;
pub mod error;
pub mod i18n;
pub mod install;
pub mod launch;
pub mod manifest;
pub mod names;
pub mod net;
pub mod paths;
pub mod platform;
pub mod selfupdate;
pub mod signature;
pub mod state;
pub mod theme;
pub mod trusted_keys;

pub use error::{Error, Result};

/// Re-Export, damit Programme keine eigene Abhängigkeit brauchen.
pub use ed25519_dalek::{SigningKey, VerifyingKey};
