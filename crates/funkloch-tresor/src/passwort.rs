//! Grobe, ehrliche Einschätzung eines Passworts – ohne Wörterbuch-Bibliothek.
//!
//! Das ist eine **Schätzung nach Faustregeln**, keine Messung: Sie erkennt
//! kurze, eintönige und sehr gängige Passwörter, aber nicht jedes schwache.
//! Die Oberfläche soll das Ergebnis deshalb als Hinweis zeigen, nicht als
//! Gütesiegel. Hart abgelehnt werden nur [`Staerke::ZuKurz`] und
//! [`Staerke::Schwach`].

/// Mindestlänge in Zeichen. Darunter wird kein Tresor angelegt.
pub const MIN_ZEICHEN: usize = 12;

/// Höchstlänge in Zeichen (Schutz vor versehentlich eingefügten Riesentexten).
pub const MAX_ZEICHEN: usize = 1024;

/// Ergebnis der Einschätzung, von schlecht nach gut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Staerke {
    /// Weniger als [`MIN_ZEICHEN`] Zeichen (oder leer/zu lang): abgelehnt.
    ZuKurz,
    /// Lang genug, aber eintönig oder sehr gängig: abgelehnt.
    Schwach,
    /// Brauchbar; ein längerer Satz aus mehreren Wörtern wäre besser.
    Mittel,
    /// Nach den Faustregeln gut.
    Stark,
}

/// Was am Passwort auffällt (für Hinweistexte der Oberfläche).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hinweis {
    /// Kürzer als die Mindestlänge.
    ZuKurz,
    /// Länger als die Höchstlänge.
    ZuLang,
    /// Enthält ein sehr gängiges Wort oder Muster („passwort“, „123456“ …).
    GaengigesMuster,
    /// Viele Wiederholungen oder Folgen („aaaa“, „abcd“, „1234“).
    Wiederholungen,
    /// Nur eine Zeichenart (z. B. nur Ziffern oder nur Kleinbuchstaben in einem Wort).
    Eintoenig,
    /// Empfehlung: mehrere zufällige Wörter.
    LieberMehrereWoerter,
}

/// Einschätzung eines Passworts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bewertung {
    pub staerke: Staerke,
    /// Geschätzte Ratearbeit in Bit (grob!).
    pub bits: u32,
    pub hinweise: Vec<Hinweis>,
}

impl Bewertung {
    /// Darf mit diesem Passwort ein Tresor angelegt werden?
    pub fn annehmbar(&self) -> bool {
        self.staerke >= Staerke::Mittel
    }
}

/// Sehr gängige Bestandteile (klein geschrieben). Bewusst kurz: Die Liste
/// fängt nur das Offensichtliche ab.
const GAENGIG: &[&str] = &[
    "passwort",
    "password",
    "kennwort",
    "geheim",
    "qwertz",
    "qwerty",
    "asdfgh",
    "yxcvbn",
    "123456",
    "654321",
    "111111",
    "000000",
    "hallo",
    "schatz",
    "sommer",
    "winter",
    "tresor",
    "funkloch",
    "admin",
    "letmein",
    "iloveyou",
    "ichliebedich",
    "fussball",
    "dragon",
    "monkey",
];

/// Schätzt die Stärke eines Passworts.
pub fn bewerten(passwort: &str) -> Bewertung {
    let zeichen: Vec<char> = passwort.chars().collect();
    let mut hinweise = Vec::new();
    if zeichen.len() < MIN_ZEICHEN {
        return Bewertung {
            staerke: Staerke::ZuKurz,
            bits: 0,
            hinweise: vec![Hinweis::ZuKurz, Hinweis::LieberMehrereWoerter],
        };
    }
    if zeichen.len() > MAX_ZEICHEN {
        return Bewertung {
            staerke: Staerke::ZuKurz,
            bits: 0,
            hinweise: vec![Hinweis::ZuLang],
        };
    }

    // Zeichenvorrat nach verwendeten Zeichenarten.
    let (mut klein, mut gross, mut ziffer, mut sonder, mut fremd) =
        (false, false, false, false, false);
    for &c in &zeichen {
        match c {
            'a'..='z' => klein = true,
            'A'..='Z' => gross = true,
            '0'..='9' => ziffer = true,
            c if c.is_ascii() => sonder = true,
            _ => fremd = true,
        }
    }
    let vorrat = 26.0 * f64::from(u8::from(klein))
        + 26.0 * f64::from(u8::from(gross))
        + 10.0 * f64::from(u8::from(ziffer))
        + 33.0 * f64::from(u8::from(sonder))
        + 60.0 * f64::from(u8::from(fremd));
    let arten = [klein, gross, ziffer, sonder, fremd]
        .iter()
        .filter(|a| **a)
        .count();

    // Wirksame Länge: Wiederholungen und Folgen zählen kaum.
    let mut wirksam = 0.0_f64;
    let mut schwache = 0usize;
    for (i, &c) in zeichen.iter().enumerate() {
        let vor = i.checked_sub(1).map(|j| zeichen[j]);
        let folge = vor.is_some_and(|v| {
            let (a, b) = (v as i64, c as i64);
            a == b || (b - a).abs() == 1
        });
        if folge {
            wirksam += 0.25;
            schwache += 1;
        } else {
            wirksam += 1.0;
        }
    }
    if schwache * 3 >= zeichen.len() {
        hinweise.push(Hinweis::Wiederholungen);
    }

    // Gängige Bestandteile zählen wie ein einzelnes Zeichen.
    let unten = passwort.to_lowercase();
    let mut gaengig = false;
    for w in GAENGIG {
        let treffer = unten.matches(w).count();
        if treffer > 0 {
            gaengig = true;
            wirksam -= (treffer * (w.chars().count() - 1)) as f64;
        }
    }
    if gaengig {
        hinweise.push(Hinweis::GaengigesMuster);
    }
    let wirksam = wirksam.max(1.0);
    let mut bits = wirksam * vorrat.max(2.0).log2();

    // Wortfolgen („korrekt pferd batterie klammer“): Der Zeichenvorrat
    // überschätzt sie stark. Vorsichtig mit rund 11 Bit je Wort rechnen
    // (zufällig gewählte Wörter aus einem Alltagswortschatz von ~2000).
    let woerter: Vec<&str> = passwort
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| w.chars().count() >= 3)
        .collect();
    let buchstaben = zeichen.iter().filter(|c| c.is_alphabetic()).count();
    if woerter.len() >= 2 && buchstaben * 10 >= zeichen.len() * 8 {
        let rest = (zeichen.len() - buchstaben) as f64;
        bits = bits.min(woerter.len() as f64 * 11.0 + rest * 2.0);
    } else if arten == 1 {
        hinweise.push(Hinweis::Eintoenig);
        // Ein einzelnes Wort oder eine reine Ziffernfolge: stark abwerten.
        bits *= if ziffer { 1.0 } else { 0.5 };
    }

    let bits = bits.clamp(0.0, 512.0) as u32;
    let staerke = if bits < 40 {
        Staerke::Schwach
    } else if bits < 60 {
        Staerke::Mittel
    } else {
        Staerke::Stark
    };
    if staerke < Staerke::Stark {
        hinweise.push(Hinweis::LieberMehrereWoerter);
    }
    Bewertung {
        staerke,
        bits,
        hinweise,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zu_kurz_und_gaengig_werden_abgelehnt() {
        for p in [
            "",
            "kurz",
            "elfzeichen!",
            "passwort1234",
            "Passwort123456",
            "aaaaaaaaaaaaaaaa",
            "123456789012",
            "abcdefghijklmnop",
            "qwertzqwertz",
            "tresortresor1",
            "Sommer2024Sommer",
        ] {
            let b = bewerten(p);
            assert!(!b.annehmbar(), "{p:?} wurde angenommen: {b:?}");
        }
        assert_eq!(bewerten("kurz").staerke, Staerke::ZuKurz);
        assert_eq!(bewerten("passwort1234").staerke, Staerke::Schwach);
        assert!(bewerten(&"x".repeat(MAX_ZEICHEN + 1))
            .hinweise
            .contains(&Hinweis::ZuLang));
    }

    #[test]
    fn brauchbare_werden_angenommen() {
        for p in [
            "korrekt pferd batterie klammer",
            "Zwiebel-Laterne-Moos-Kachel-Wolke",
            "v9#Tq2!mZr7$Lp",
            "Mein Hund frisst 3 gelbe Socken!",
        ] {
            let b = bewerten(p);
            assert!(b.annehmbar(), "{p:?} wurde abgelehnt: {b:?}");
        }
        // Mehr Wörter sind besser als wenige.
        assert!(
            bewerten("korrekt pferd batterie klammer wolke moos").bits
                > bewerten("korrekt pferd batterie klammer").bits
        );
        assert_eq!(
            bewerten("Zwiebel-Laterne-Moos-Kachel-Wolke-Dachs").staerke,
            Staerke::Stark
        );
    }

    #[test]
    fn umlaute_und_lange_eingaben_bringen_nichts_durcheinander() {
        assert!(bewerten("äöüßäöüßäöüß").bits > 0);
        let _ = bewerten(&"é漢🙂".repeat(100));
    }
}
