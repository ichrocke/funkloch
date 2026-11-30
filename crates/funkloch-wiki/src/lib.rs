//! # funkloch-wiki
//!
//! Liest ZIM-Archive (Kiwix/openZIM, z. B. Wikipedia) und liefert sie über
//! einen lokalen HTTP-Server an den Browser aus (FUNKLOCH.md §6, §7.1).
//!
//! - [`zim`] – eigener ZIM-Leser (reines Rust, siehe `docs/zim.md`)
//! - [`library`] – die geladenen Archive
//! - [`server`] – HTTP-Server, Adressen, Sicherheit
//! - [`pages`] – HTML der eigenen Seiten
//! - [`cli`] – Befehlszeile nach §6 und Start

#![warn(missing_docs)]

pub mod cli;
pub mod library;
pub mod pages;
pub mod server;
pub mod web;
pub mod zim;

/// Deutsche Sprachdatei der Weboberfläche (eingebettet).
pub const FTL_DE: &str = include_str!("../../../i18n/wiki.de.ftl");

/// Lädt die Texte. Bisher gibt es nur Deutsch; andere Sprachen fallen darauf zurück.
pub fn localizer(_lang: &str) -> funkloch_core::i18n::Localizer {
    funkloch_core::i18n::Localizer::new("de", FTL_DE)
        .expect("i18n/wiki.de.ftl ist gültig (siehe Tests)")
}
