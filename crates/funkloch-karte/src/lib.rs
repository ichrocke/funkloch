//! Bibliotheksteil von Funkloch Karte: alle Module des Programms. Das Programm
//! selbst (`main.rs`) nutzt sie von hier.

// Die Module waren bisher nur Teil des Programms; ihre `len()`-Methoden
// brauchen kein `is_empty()`.
#![allow(clippy::len_without_is_empty)]

pub mod args;
pub mod assets;
pub mod eigene_orte;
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
