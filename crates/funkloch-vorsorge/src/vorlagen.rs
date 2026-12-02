//! Mitgelieferte Vorlagen für Checklisten: eigene, kurze Listen im selben
//! Markdown-Format wie die Listen des Nutzers (`vorlagen/de/*.md`).
//!
//! Stand: Notgepäck, Hausvorrat, Stromausfall und Dokumente sind gegen die
//! Ratgeber des BBK geprüft (Abruf 02.12.2026, eigene Formulierungen); „Auto“
//! ist noch ein Entwurf, und die Oberfläche sagt das dazu.

use crate::listen::Checkliste;

/// Eine Vorlage: (Kennung in Adressen, Markdown-Text, gegen amtliche Quellen geprüft).
const VORLAGEN: &[(&str, &str, bool)] = &[
    (
        "notgepaeck",
        include_str!("../vorlagen/de/notgepaeck.md"),
        true,
    ),
    (
        "hausvorrat",
        include_str!("../vorlagen/de/hausvorrat.md"),
        true,
    ),
    ("auto", include_str!("../vorlagen/de/auto.md"), false),
    (
        "stromausfall",
        include_str!("../vorlagen/de/stromausfall.md"),
        true,
    ),
    (
        "dokumente",
        include_str!("../vorlagen/de/dokumente.md"),
        true,
    ),
];

/// Eine gelesene Vorlage.
pub struct Vorlage {
    /// Kennung in Adressen.
    pub kennung: &'static str,
    /// Titel.
    pub titel: String,
    /// Inhalt.
    pub liste: Checkliste,
    /// Noch ein Entwurf (nicht gegen amtliche Quellen geprüft).
    pub entwurf: bool,
}

fn lesen(kennung: &'static str, text: &str, geprueft: bool) -> Vorlage {
    let liste = Checkliste::lesen(text);
    Vorlage {
        kennung,
        titel: liste.titel().unwrap_or(kennung).to_string(),
        liste,
        entwurf: !geprueft,
    }
}

/// Alle Vorlagen in fester Reihenfolge.
pub fn alle() -> Vec<Vorlage> {
    VORLAGEN.iter().map(|(k, t, g)| lesen(k, t, *g)).collect()
}

/// Die Vorlage mit dieser Kennung.
pub fn finden(kennung: &str) -> Option<Vorlage> {
    VORLAGEN
        .iter()
        .find(|(k, _, _)| *k == kennung)
        .map(|(k, t, g)| lesen(k, t, *g))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listen::{Teil, MAX_TEXT};

    #[test]
    fn vorlagen_sind_wohlgeformt() {
        let alle = alle();
        assert_eq!(alle.len(), 5);
        for v in &alle {
            assert!(finden(v.kennung).is_some());
            assert_ne!(v.titel, v.kennung, "{}: Titelzeile fehlt", v.kennung);
            let punkte = v.liste.punkte();
            assert!(
                (8..=15).contains(&punkte.len()),
                "{}: {} Punkte",
                v.kennung,
                punkte.len()
            );
            for p in &punkte {
                assert!(!p.erledigt, "{}: Vorlage mit Haken", v.kennung);
                assert!(!p.text.is_empty() && p.text.chars().count() <= MAX_TEXT);
            }
            // Nur Titel und Punkte, keine verirrten Zeilen.
            assert!(v.liste.teile().iter().all(|t| matches!(t, Teil::Punkt(..))));
        }
        assert!(finden("gibtsnicht").is_none());
    }
}
