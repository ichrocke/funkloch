//! Buchstabiertafeln (Bereich „Funk“): das internationale Buchstabieralphabet
//! (ICAO/NATO) und zwei deutsche Fassungen. Hier steht nur Fachinhalt und
//! reine Umsetzung; HTML kommt aus `seiten_funk.rs`.
//!
//! Stand: ENTWURF, fachlich noch nicht geprüft. Quellen (geprüft am 01.12.2026):
//! de.wikipedia.org/wiki/Buchstabiertafel (DIN 5009:2022-06 „Deutsche
//! Buchstabiertafel für Wirtschaft und Verwaltung“; ältere „Postalische
//! Buchstabiertafel“ nach DIN 5009:1983/1996, Stand 1950) und
//! de.wikipedia.org/wiki/ICAO-Alphabet (Schreibweisen „Alfa“, „Juliett“).

/// Internationales Buchstabieralphabet (ICAO/NATO).
pub const ICAO: [(char, &str); 26] = [
    ('A', "Alfa"),
    ('B', "Bravo"),
    ('C', "Charlie"),
    ('D', "Delta"),
    ('E', "Echo"),
    ('F', "Foxtrot"),
    ('G', "Golf"),
    ('H', "Hotel"),
    ('I', "India"),
    ('J', "Juliett"),
    ('K', "Kilo"),
    ('L', "Lima"),
    ('M', "Mike"),
    ('N', "November"),
    ('O', "Oscar"),
    ('P', "Papa"),
    ('Q', "Quebec"),
    ('R', "Romeo"),
    ('S', "Sierra"),
    ('T', "Tango"),
    ('U', "Uniform"),
    ('V', "Victor"),
    ('W', "Whiskey"),
    ('X', "X-ray"),
    ('Y', "Yankee"),
    ('Z', "Zulu"),
];

/// Ziffernwörter des ICAO-Alphabets.
pub const ICAO_ZIFFERN: [(char, &str); 10] = [
    ('0', "Zero"),
    ('1', "One"),
    ('2', "Two"),
    ('3', "Three"),
    ('4', "Four"),
    ('5', "Five"),
    ('6', "Six"),
    ('7', "Seven"),
    ('8', "Eight"),
    ('9', "Nine"),
];

/// Deutsche Buchstabiertafel nach DIN 5009:2022-06 (Städtenamen).
/// Reihenfolge wie in der Norm: Umlaute und ß an ihrer Stelle im Alphabet.
pub const DIN_2022: [(char, &str); 30] = [
    ('A', "Aachen"),
    ('Ä', "Umlaut Aachen"),
    ('B', "Berlin"),
    ('C', "Chemnitz"),
    ('D', "Düsseldorf"),
    ('E', "Essen"),
    ('F', "Frankfurt"),
    ('G', "Goslar"),
    ('H', "Hamburg"),
    ('I', "Ingelheim"),
    ('J', "Jena"),
    ('K', "Köln"),
    ('L', "Leipzig"),
    ('M', "München"),
    ('N', "Nürnberg"),
    ('O', "Offenbach"),
    ('Ö', "Umlaut Offenbach"),
    ('P', "Potsdam"),
    ('Q', "Quickborn"),
    ('R', "Regensburg"),
    ('S', "Salzwedel"),
    ('ß', "Eszett"),
    ('T', "Tübingen"),
    ('U', "Unna"),
    ('Ü', "Umlaut Unna"),
    ('V', "Völklingen"),
    ('W', "Wuppertal"),
    ('X', "Xanten"),
    ('Y', "Ypsilon"),
    ('Z', "Zwickau"),
];

/// Ältere deutsche („postalische“) Buchstabiertafel „Anton, Berta, Cäsar“
/// (Stand 1950, in DIN 5009:1983/1996 übernommen).
pub const POSTALISCH: [(char, &str); 30] = [
    ('A', "Anton"),
    ('Ä', "Ärger"),
    ('B', "Berta"),
    ('C', "Cäsar"),
    ('D', "Dora"),
    ('E', "Emil"),
    ('F', "Friedrich"),
    ('G', "Gustav"),
    ('H', "Heinrich"),
    ('I', "Ida"),
    ('J', "Julius"),
    ('K', "Kaufmann"),
    ('L', "Ludwig"),
    ('M', "Martha"),
    ('N', "Nordpol"),
    ('O', "Otto"),
    ('Ö', "Ökonom"),
    ('P', "Paula"),
    ('Q', "Quelle"),
    ('R', "Richard"),
    ('S', "Samuel"),
    ('ß', "Eszett"),
    ('T', "Theodor"),
    ('U', "Ulrich"),
    ('Ü', "Übermut"),
    ('V', "Viktor"),
    ('W', "Wilhelm"),
    ('X', "Xanthippe"),
    ('Y', "Ypsilon"),
    ('Z', "Zacharias"),
];

/// Buchstabenfolgen mit eigenem Wort: (Folge, DIN 5009:2022, postalisch).
/// Das Werkzeug buchstabiert jeden Buchstaben einzeln; diese Zeilen sind nur
/// zum Nachschlagen.
pub const FOLGEN: [(&str, &str, &str); 3] = [
    ("Ch", "Chemnitz Hamburg", "Charlotte"),
    ("Qu", "Quickborn Unna", "Quelle Ulrich"),
    ("Sch", "Salzwedel Chemnitz Hamburg", "Schule"),
];

/// Größte Länge der Eingabe (Zeichen); mehr wird abgeschnitten.
pub const MAX_ZEICHEN: usize = 120;

fn suche(tafel: &[(char, &'static str)], z: char) -> Option<&'static str> {
    tafel.iter().find(|(c, _)| *c == z).map(|(_, w)| *w)
}

/// Ein Zeichen der Eingabe mit seinen Wörtern in den drei Tafeln.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zeile {
    /// Das (großgeschriebene) Zeichen.
    pub zeichen: char,
    /// ICAO; Umlaute und ß werden zu AE, OE, UE, SS umschrieben.
    pub icao: Option<String>,
    /// DIN 5009:2022.
    pub din: Option<String>,
    /// Postalische Tafel.
    pub post: Option<String>,
}

/// Ergebnis des Buchstabierens.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Buchstabiert {
    /// Alle Zeichen außer Leerraum, in der Reihenfolge der Eingabe.
    /// `None` steht für eine Wortgrenze (ein oder mehrere Leerzeichen).
    pub zeilen: Vec<Option<Zeile>>,
    /// Zeichen, die in keiner Tafel vorkommen (ohne Wiederholungen).
    pub unbekannt: Vec<char>,
    /// War die Eingabe länger als [`MAX_ZEICHEN`]?
    pub gekuerzt: bool,
}

/// Großbuchstabe; ß bleibt ß (nicht „SS“).
fn gross(c: char) -> char {
    if c == 'ß' {
        return c;
    }
    let mut it = c.to_uppercase();
    match (it.next(), it.next()) {
        (Some(g), None) => g,
        _ => c,
    }
}

fn icao_wort(z: char) -> Option<String> {
    let aus = |s: &str| {
        s.chars()
            .map(|c| suche(&ICAO, c).unwrap_or("?"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    match z {
        'Ä' => Some(aus("AE")),
        'Ö' => Some(aus("OE")),
        'Ü' => Some(aus("UE")),
        'ß' => Some(aus("SS")),
        _ => suche(&ICAO, z)
            .or_else(|| suche(&ICAO_ZIFFERN, z))
            .map(str::to_string),
    }
}

/// Buchstabiert `text` in allen drei Tafeln. Groß- und Kleinschreibung gilt
/// gleich, mehrere Leerzeichen sind eine Wortgrenze, Unbekanntes wird gemeldet.
pub fn buchstabieren(text: &str) -> Buchstabiert {
    let mut r = Buchstabiert::default();
    let mut zeichen = text.chars();
    for c in zeichen.by_ref().take(MAX_ZEICHEN) {
        if c.is_whitespace() {
            if matches!(r.zeilen.last(), Some(Some(_))) {
                r.zeilen.push(None);
            }
            continue;
        }
        let z = gross(c);
        let zeile = Zeile {
            zeichen: z,
            icao: icao_wort(z),
            din: suche(&DIN_2022, z).map(str::to_string),
            post: suche(&POSTALISCH, z).map(str::to_string),
        };
        let ohne_wort = zeile.icao.is_none() && zeile.din.is_none() && zeile.post.is_none();
        if ohne_wort && !r.unbekannt.contains(&z) {
            r.unbekannt.push(z);
        }
        r.zeilen.push(Some(zeile));
    }
    r.gekuerzt = zeichen.next().is_some();
    while matches!(r.zeilen.last(), Some(None)) {
        r.zeilen.pop();
    }
    r
}

/// Welche Tafel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tafel {
    /// ICAO.
    Icao,
    /// DIN 5009:2022.
    Din,
    /// Postalisch.
    Post,
}

impl Buchstabiert {
    /// Zum Vorlesen: die Wörter einer Tafel hintereinander, Wortgrenzen als „/“.
    /// Zeichen ohne Wort in dieser Tafel fehlen.
    pub fn vorlesen(&self, tafel: Tafel) -> String {
        let mut teile: Vec<&str> = Vec::new();
        for z in &self.zeilen {
            match z {
                None => teile.push("/"),
                Some(z) => {
                    let w = match tafel {
                        Tafel::Icao => &z.icao,
                        Tafel::Din => &z.din,
                        Tafel::Post => &z.post,
                    };
                    if let Some(w) = w {
                        teile.push(w);
                    }
                }
            }
        }
        // Keine Pause am Rand oder doppelt (wenn Wörter dieser Tafel fehlen).
        let mut sauber: Vec<&str> = Vec::new();
        for t in teile {
            if t == "/" && sauber.last().is_none_or(|l| *l == "/") {
                continue;
            }
            sauber.push(t);
        }
        if sauber.last() == Some(&"/") {
            sauber.pop();
        }
        sauber.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tafeln_sind_vollstaendig() {
        for (name, t) in [("DIN", &DIN_2022), ("postalisch", &POSTALISCH)] {
            for c in 'A'..='Z' {
                assert!(suche(t, c).is_some(), "{name}: {c}");
            }
            for c in ['Ä', 'Ö', 'Ü', 'ß'] {
                assert!(suche(t, c).is_some(), "{name}: {c}");
            }
        }
        assert_eq!(ICAO.len(), 26);
        assert_eq!(ICAO_ZIFFERN.len(), 10);
        for (i, (c, _)) in ICAO.iter().enumerate() {
            assert_eq!(*c, (b'A' + i as u8) as char);
        }
        for (i, (c, _)) in ICAO_ZIFFERN.iter().enumerate() {
            assert_eq!(*c, (b'0' + i as u8) as char);
        }
        // Jedes Wort beginnt (bei den Buchstaben) mit seinem Buchstaben.
        for t in [&ICAO[..], &DIN_2022[..], &POSTALISCH[..]] {
            for (c, w) in t.iter().filter(|(c, _)| c.is_ascii_alphabetic()) {
                assert!(
                    w.to_uppercase().starts_with(*c),
                    "{c} → {w} (außer Ypsilon/X-ray/Xanten …)"
                );
            }
        }
    }

    #[test]
    fn wortlaut_stichproben() {
        assert_eq!(suche(&DIN_2022, 'A'), Some("Aachen"));
        assert_eq!(suche(&DIN_2022, 'Z'), Some("Zwickau"));
        assert_eq!(suche(&DIN_2022, 'Ä'), Some("Umlaut Aachen"));
        assert_eq!(suche(&POSTALISCH, 'K'), Some("Kaufmann"));
        assert_eq!(suche(&POSTALISCH, 'N'), Some("Nordpol"));
        assert_eq!(suche(&ICAO, 'J'), Some("Juliett"));
        assert_eq!(suche(&ICAO, 'A'), Some("Alfa"));
    }

    #[test]
    fn buchstabieren_gross_klein_und_leerraum() {
        let r = buchstabieren("  Ab   c ");
        let worte: Vec<_> = r
            .zeilen
            .iter()
            .map(|z| z.as_ref().map(|z| z.zeichen))
            .collect();
        assert_eq!(worte, [Some('A'), Some('B'), None, Some('C')]);
        assert_eq!(r.vorlesen(Tafel::Icao), "Alfa Bravo / Charlie");
        assert_eq!(r.vorlesen(Tafel::Din), "Aachen Berlin / Chemnitz");
        assert_eq!(r.vorlesen(Tafel::Post), "Anton Berta / Cäsar");
        assert_eq!(buchstabieren("abc"), buchstabieren("ABC"));
        assert!(buchstabieren("   ").zeilen.is_empty());
        assert!(buchstabieren("").zeilen.is_empty());
    }

    #[test]
    fn umlaute_eszett_ziffern() {
        let r = buchstabieren("äöüß");
        assert_eq!(
            r.vorlesen(Tafel::Din),
            "Umlaut Aachen Umlaut Offenbach Umlaut Unna Eszett"
        );
        assert_eq!(r.vorlesen(Tafel::Post), "Ärger Ökonom Übermut Eszett");
        assert_eq!(
            r.vorlesen(Tafel::Icao),
            "Alfa Echo Oscar Echo Uniform Echo Sierra Sierra"
        );
        assert!(r.unbekannt.is_empty());
        // ß bleibt ß und wird nicht zu „SS“.
        assert_eq!(buchstabieren("ß").zeilen[0].as_ref().unwrap().zeichen, 'ß');
        // Ziffern: nur die internationale Tafel hat Wörter.
        let r = buchstabieren("07");
        assert_eq!(r.vorlesen(Tafel::Icao), "Zero Seven");
        assert_eq!(r.vorlesen(Tafel::Din), "");
        assert_eq!(
            buchstabieren("a 7 b").vorlesen(Tafel::Din),
            "Aachen / Berlin"
        );
        assert_eq!(buchstabieren("a 7").vorlesen(Tafel::Din), "Aachen");
        assert!(r.unbekannt.is_empty());
    }

    #[test]
    fn unbekanntes_und_laenge() {
        let r = buchstabieren("a-é?-");
        // é wird zu É großgeschrieben und ist ebenfalls unbekannt.
        assert_eq!(r.unbekannt, ['-', 'É', '?']);
        let lang = "a".repeat(MAX_ZEICHEN + 5);
        let r = buchstabieren(&lang);
        assert_eq!(r.zeilen.len(), MAX_ZEICHEN);
        assert!(r.gekuerzt);
        assert!(!buchstabieren(&"a".repeat(MAX_ZEICHEN)).gekuerzt);
    }
}
