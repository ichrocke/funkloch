//! Bibliotheksteil von Funkloch Karte: alle Module des Programms. Das Programm
//! selbst (`main.rs`) nutzt sie von hier; Werkzeuge wie `tools/funkloch-adressen`
//! nutzen das Adressformat ([`adressen`]) und die Namensvereinheitlichung der
//! Straßensuche ([`strassen::canon`]), ohne sie zu kopieren.

// Die Module waren bisher nur Teil des Programms; ihre `len()`-Methoden
// brauchen kein `is_empty()`.
#![allow(clippy::len_without_is_empty)]

pub mod adressen;
pub mod args;
pub mod assets;
pub mod eigene_orte;
pub mod hausnummern;
pub mod koordinaten;
pub mod messen;
pub mod mvt;
pub mod orte;
pub mod packs;
pub mod pmtiles;
pub mod range;
pub mod server;
pub mod stil;
pub mod strassen;
pub mod texte;
pub mod wache;
