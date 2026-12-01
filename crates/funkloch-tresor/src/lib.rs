//! Funkloch Tresor – Kern des verschlüsselten Dokumententresors.
//!
//! Bisher nur eine Bibliothek mit Tests: **kein Server, keine Oberfläche**,
//! für Endnutzer noch nicht benutzbar. Entwurf, Bedrohungsbild und alle
//! Entscheidungen stehen in `docs/tresor.md`.
//!
//! Kurzfassung: Alle Dateien des Tresors haben das offene Format
//! [age](https://age-encryption.org/v1). Die Schlüsseldatei ist mit dem
//! Passwort verschlüsselt (scrypt + ChaCha20-Poly1305) und enthält den
//! eigentlichen Tresorschlüssel; Verzeichnis und Dokumente sind an diesen
//! Schlüssel verschlüsselt. Eigene Kryptografie gibt es nicht – nur die
//! Prüfsumme des Verzeichnisses (HMAC-SHA-256) kommt hinzu.

#![forbid(unsafe_code)]

mod ablage;
pub mod fehler;
pub mod herkunft;
pub mod passwort;
mod tresor;

pub use fehler::{Ergebnis, Fehler};
pub use tresor::{
    Befund, Eintrag, Tresor, ARBEITSFAKTOR, FORMAT, MAX_ARBEITSFAKTOR, MAX_NAME, MAX_NOTIZ,
};
