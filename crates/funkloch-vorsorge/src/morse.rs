//! Morsezeichen (Bereich „Funk“): Tabellen und Umsetzung Text ⇄ Morse.
//!
//! Stand: ENTWURF, fachlich noch nicht geprüft. Die Zeichen für Buchstaben,
//! Ziffern, Satz- und Betriebszeichen stammen aus ITU-R M.1677-1 (10/2009),
//! https://www.itu.int/dms_pubrec/itu-r/rec/m/R-REC-M.1677-1-200910-I!!PDF-E.pdf
//! (geprüft am 01.12.2026). Ä, Ö, Ü, ß, CH und das Notzeichen SOS stehen
//! dort nicht; sie stammen aus https://de.wikipedia.org/wiki/Morsecode
//! (Standard-Codetabelle, geprüft am 01.12.2026). Codes sind Texte aus
//! `.` (kurz) und `-` (lang).

/// Buchstaben A–Z.
pub const BUCHSTABEN: [(char, &str); 26] = [
    ('A', ".-"),
    ('B', "-..."),
    ('C', "-.-."),
    ('D', "-.."),
    ('E', "."),
    ('F', "..-."),
    ('G', "--."),
    ('H', "...."),
    ('I', ".."),
    ('J', ".---"),
    ('K', "-.-"),
    ('L', ".-.."),
    ('M', "--"),
    ('N', "-."),
    ('O', "---"),
    ('P', ".--."),
    ('Q', "--.-"),
    ('R', ".-."),
    ('S', "..."),
    ('T', "-"),
    ('U', "..-"),
    ('V', "...-"),
    ('W', ".--"),
    ('X', "-..-"),
    ('Y', "-.--"),
    ('Z', "--.."),
];

/// Ziffern 0–9.
pub const ZIFFERN: [(char, &str); 10] = [
    ('0', "-----"),
    ('1', ".----"),
    ('2', "..---"),
    ('3', "...--"),
    ('4', "....-"),
    ('5', "....."),
    ('6', "-...."),
    ('7', "--..."),
    ('8', "---.."),
    ('9', "----."),
];

/// Umlaute und ß (nicht in ITU-R M.1677-1, siehe Kopf), dazu é (dort als
/// „accented e“).
pub const UMLAUTE: [(char, &str); 5] = [
    ('Ä', ".-.-"),
    ('Ö', "---."),
    ('Ü', "..--"),
    ('ß', "...--.."),
    ('É', "..-.."),
];

/// Satzzeichen und Sonderzeichen: (Zeichen, Code, Name).
pub const SATZZEICHEN: [(char, &str, &str); 13] = [
    ('.', ".-.-.-", "Punkt"),
    (',', "--..--", "Komma"),
    (':', "---...", "Doppelpunkt"),
    ('?', "..--..", "Fragezeichen"),
    ('\'', ".----.", "Apostroph"),
    ('-', "-....-", "Bindestrich"),
    ('/', "-..-.", "Schrägstrich"),
    ('(', "-.--.", "Klammer auf"),
    (')', "-.--.-", "Klammer zu"),
    ('"', ".-..-.", "Anführungszeichen"),
    ('=', "-...-", "Gleichheitszeichen (Doppelstrich)"),
    ('+', ".-.-.", "Pluszeichen"),
    ('@', ".--.-.", "At-Zeichen"),
];

/// Betriebszeichen: (Schreibweise für Eingabe `<…>`, Code, Bedeutung).
/// Sie werden ohne Pause zwischen den Buchstaben gegeben.
pub const BETRIEBSZEICHEN: [(&str, &str, &str); 7] = [
    ("KA", "-.-.-", "Startzeichen (vor jeder Aussendung)"),
    ("AR", ".-.-.", "Ende der Nachricht (gleicher Code wie +)"),
    ("BT", "-...-", "Trennzeichen, Pause (gleicher Code wie =)"),
    ("VE", "...-.", "Verstanden"),
    ("SK", "...-.-", "Ende des Verkehrs („Ende der Arbeit“)"),
    ("HH", "........", "Irrung, Fehler (acht Punkte)"),
    ("SOS", "...---...", "Notzeichen (internationaler Seenotruf)"),
];

/// Weitere Zeichen der ITU-Liste ohne eigenes Schriftzeichen (nur Tabelle).
pub const WEITERE: [(&str, &str); 2] = [
    ("-.-", "Aufforderung zum Senden (gleicher Code wie K)"),
    (".-...", "Warten"),
];

/// Zeichenfolge „CH“ als ein Zeichen (nicht in ITU-R M.1677-1).
pub const CH: &str = "----";

/// Größte Länge der Eingabe (Zeichen); mehr wird abgeschnitten.
pub const MAX_ZEICHEN: usize = 400;

/// Code eines einzelnen Zeichens (Groß/Klein egal).
pub fn code_von(c: char) -> Option<&'static str> {
    let g = if c == 'ß' {
        c
    } else {
        let mut it = c.to_uppercase();
        match (it.next(), it.next()) {
            (Some(g), None) => g,
            _ => c,
        }
    };
    let c = match c {
        '’' | '‘' | '´' | '`' => '\'',
        '“' | '”' | '„' | '«' | '»' => '"',
        '–' | '—' | '‐' | '−' => '-',
        _ => g,
    };
    BUCHSTABEN
        .iter()
        .map(|(z, k)| (*z, *k))
        .chain(ZIFFERN.iter().map(|(z, k)| (*z, *k)))
        .chain(UMLAUTE.iter().map(|(z, k)| (*z, *k)))
        .chain(SATZZEICHEN.iter().map(|(z, k, _)| (*z, *k)))
        .find(|(z, _)| *z == c)
        .map(|(_, k)| k)
}

/// Ergebnis von Text → Morse.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Kodiert {
    /// Je Wort die Codes seiner Zeichen (Betriebszeichen zählen als ein Zeichen).
    pub woerter: Vec<Vec<&'static str>>,
    /// Zeichen ohne Morsezeichen (ohne Wiederholungen); sie fehlen in `woerter`.
    pub unbekannt: Vec<char>,
    /// War die Eingabe länger als [`MAX_ZEICHEN`]?
    pub gekuerzt: bool,
}

impl Kodiert {
    /// Als Text: Zeichen durch Leerzeichen, Wörter durch „ / “.
    pub fn text(&self) -> String {
        self.woerter
            .iter()
            .map(|w| w.join(" "))
            .collect::<Vec<_>>()
            .join(" / ")
    }
}

/// Setzt Text in Morse um. Leerraum trennt Wörter (mehrere zählen einmal);
/// `<SOS>`, `<KA>`, `<AR>`, `<BT>`, `<VE>`, `<SK>`, `<HH>` ergeben das
/// jeweilige Betriebszeichen.
pub fn zu_morse(text: &str) -> Kodiert {
    let mut r = Kodiert::default();
    let zeichen: Vec<char> = text.chars().collect();
    r.gekuerzt = zeichen.len() > MAX_ZEICHEN;
    let zeichen = &zeichen[..zeichen.len().min(MAX_ZEICHEN)];
    let mut wort: Vec<&'static str> = Vec::new();
    let mut i = 0;
    while i < zeichen.len() {
        let c = zeichen[i];
        if c.is_whitespace() {
            if !wort.is_empty() {
                r.woerter.push(std::mem::take(&mut wort));
            }
            i += 1;
            continue;
        }
        if c == '<' {
            // Betriebszeichen in spitzen Klammern?
            if let Some(ende) = zeichen[i..].iter().position(|z| *z == '>') {
                let name: String = zeichen[i + 1..i + ende].iter().collect();
                if let Some((_, code, _)) = BETRIEBSZEICHEN
                    .iter()
                    .find(|(n, _, _)| n.eq_ignore_ascii_case(&name))
                {
                    wort.push(code);
                    i += ende + 1;
                    continue;
                }
            }
        }
        match code_von(c) {
            Some(code) => wort.push(code),
            None => {
                if !r.unbekannt.contains(&c) {
                    r.unbekannt.push(c);
                }
            }
        }
        i += 1;
    }
    if !wort.is_empty() {
        r.woerter.push(wort);
    }
    r
}

/// Ergebnis von Morse → Text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Dekodiert {
    /// Der Text; nicht lesbare Zeichen stehen als „?“.
    pub text: String,
    /// Nicht lesbare Zeichenfolgen (ohne Wiederholungen).
    pub unbekannt: Vec<String>,
    /// War die Eingabe länger als [`MAX_ZEICHEN`]?
    pub gekuerzt: bool,
}

fn bereinigt(c: char) -> Option<char> {
    match c {
        '.' | '·' | '•' | '∙' => Some('.'),
        '-' | '−' | '–' | '—' | '_' => Some('-'),
        _ => None,
    }
}

/// Liest einen Code als Zeichen: `Some(text)` oder `None` (unbekannt).
fn zeichen_von(code: &str) -> Option<String> {
    for (n, k, _) in BETRIEBSZEICHEN {
        // AR und BT haben dieselben Codes wie + und =; dafür gelten + und =.
        if k == code && !matches!(n, "AR" | "BT") {
            return Some(format!("<{n}>"));
        }
    }
    if code == CH {
        return Some("CH".into());
    }
    BUCHSTABEN
        .iter()
        .map(|(z, k)| (*z, *k))
        .chain(ZIFFERN.iter().map(|(z, k)| (*z, *k)))
        .chain(UMLAUTE.iter().map(|(z, k)| (*z, *k)))
        .chain(SATZZEICHEN.iter().map(|(z, k, _)| (*z, *k)))
        .find(|(_, k)| *k == code)
        .map(|(z, _)| z.to_string())
}

/// Setzt Morse in Text um. Punkt/Mittelpunkt = kurz, Strich/Minus/Unterstrich
/// = lang. Zeichen trennt Leerraum, Wörter trennen „/“ oder „|“.
pub fn zu_text(morse: &str) -> Dekodiert {
    let mut r = Dekodiert::default();
    let zeichen: Vec<char> = morse.chars().collect();
    r.gekuerzt = zeichen.len() > MAX_ZEICHEN;
    let kurz: String = zeichen[..zeichen.len().min(MAX_ZEICHEN)].iter().collect();
    let mut woerter = Vec::new();
    for wort in kurz.split(['/', '|']) {
        let mut s = String::new();
        for teil in wort.split_whitespace() {
            let code: Option<String> = teil.chars().map(bereinigt).collect();
            match code.and_then(|c| zeichen_von(&c)) {
                Some(z) => s.push_str(&z),
                None => {
                    s.push('?');
                    let teil = teil.to_string();
                    if !r.unbekannt.contains(&teil) {
                        r.unbekannt.push(teil);
                    }
                }
            }
        }
        if !s.is_empty() {
            woerter.push(s);
        }
    }
    r.text = woerter.join(" ");
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabellen_vollstaendig_und_eindeutig() {
        assert_eq!(BUCHSTABEN.len(), 26);
        assert_eq!(ZIFFERN.len(), 10);
        for (i, (c, _)) in BUCHSTABEN.iter().enumerate() {
            assert_eq!(*c, (b'A' + i as u8) as char);
        }
        for (i, (c, _)) in ZIFFERN.iter().enumerate() {
            assert_eq!(*c, (b'0' + i as u8) as char);
        }
        // Nur Punkte und Striche; Ziffern haben fünf Zeichen.
        let alle: Vec<&str> = BUCHSTABEN
            .iter()
            .map(|(_, k)| *k)
            .chain(ZIFFERN.iter().map(|(_, k)| *k))
            .chain(UMLAUTE.iter().map(|(_, k)| *k))
            .chain(SATZZEICHEN.iter().map(|(_, k, _)| *k))
            .chain(BETRIEBSZEICHEN.iter().map(|(_, k, _)| *k))
            .chain(WEITERE.iter().map(|(k, _)| *k))
            .chain([CH])
            .collect();
        for k in &alle {
            assert!(
                !k.is_empty() && k.chars().all(|c| c == '.' || c == '-'),
                "{k}"
            );
        }
        for (_, k) in ZIFFERN {
            assert_eq!(k.len(), 5);
        }
        // Gleiche Codes nur dort, wo es so gewollt ist (+/AR, =/BT, K).
        for (i, a) in alle.iter().enumerate() {
            for b in &alle[i + 1..] {
                if a == b {
                    assert!(
                        matches!(*a, ".-.-." | "-...-" | "-.-"),
                        "doppelter Code {a}"
                    );
                }
            }
        }
    }

    #[test]
    fn stichproben_nach_itu() {
        assert_eq!(code_von('a'), Some(".-"));
        assert_eq!(code_von('S'), Some("..."));
        assert_eq!(code_von('O'), Some("---"));
        assert_eq!(code_von('0'), Some("-----"));
        assert_eq!(code_von('?'), Some("..--.."));
        assert_eq!(code_von('@'), Some(".--.-."));
        assert_eq!(code_von('Ä'), Some(".-.-"));
        assert_eq!(code_von('ä'), Some(".-.-"));
        assert_eq!(code_von('ß'), Some("...--.."));
        assert_eq!(code_von('é'), Some("..-.."));
        assert_eq!(code_von('“'), Some(".-..-."));
        assert_eq!(code_von('#'), None);
        assert_eq!(code_von('€'), None);
    }

    #[test]
    fn text_zu_morse() {
        assert_eq!(zu_morse("SOS").text(), "... --- ...");
        assert_eq!(zu_morse("sos").text(), "... --- ...");
        // Das Notzeichen läuft ohne Pausen zusammen.
        assert_eq!(zu_morse("<SOS>").text(), "...---...");
        assert_eq!(zu_morse("<sos>").text(), "...---...");
        // Mehrere Leerzeichen und Ränder.
        assert_eq!(zu_morse("  a   e  ").text(), ".- / .");
        assert_eq!(zu_morse("").text(), "");
        assert_eq!(zu_morse("   ").text(), "");
        // Umlaute, ß, Ziffern.
        assert_eq!(
            zu_morse("äöüß 12").text(),
            ".-.- ---. ..-- ...--.. / .---- ..---"
        );
        // Unbekanntes wird gemeldet und übersprungen.
        let r = zu_morse("a#b#€");
        assert_eq!(r.text(), ".- -...");
        assert_eq!(r.unbekannt, ['#', '€']);
        // Offene oder unbekannte Klammer ist ein gewöhnliches Zeichen.
        let r = zu_morse("<x> a");
        assert_eq!(r.unbekannt, ['<', '>']);
        assert_eq!(r.text(), "-..- / .-");
        // Zu lang.
        let r = zu_morse(&"e".repeat(MAX_ZEICHEN + 1));
        assert!(r.gekuerzt);
        assert_eq!(r.woerter[0].len(), MAX_ZEICHEN);
    }

    #[test]
    fn morse_zu_text() {
        assert_eq!(zu_text("... --- ...").text, "SOS");
        assert_eq!(zu_text("...---...").text, "<SOS>");
        assert_eq!(zu_text(".... .-  /  ..").text, "HA I");
        assert_eq!(zu_text("···  −−−  ···").text, "SOS");
        assert_eq!(zu_text("._ _...|.").text, "AB E");
        assert_eq!(zu_text(".-.- ---. ..-- ...--..").text, "ÄÖÜß");
        assert_eq!(zu_text(".-.-.").text, "+");
        assert_eq!(zu_text("-...-").text, "=");
        assert_eq!(zu_text("----").text, "CH");
        assert_eq!(zu_text("...-.").text, "<VE>");
        assert_eq!(zu_text("").text, "");
        assert_eq!(zu_text(" / / ").text, "");
        // Unlesbares wird „?“ und gemeldet.
        let r = zu_text(".- ......... x -");
        assert_eq!(r.text, "A??T");
        assert_eq!(r.unbekannt, [".........", "x"]);
        assert!(!r.gekuerzt);
        assert!(zu_text(&".".repeat(MAX_ZEICHEN + 1)).gekuerzt);
    }

    #[test]
    fn hin_und_zurueck() {
        let text = "Hilfe Ärzte, 112 Ø?";
        let k = zu_morse(text);
        assert_eq!(k.unbekannt, ['Ø']);
        let zurueck = zu_text(&k.text()).text;
        assert_eq!(zurueck, "HILFE ÄRZTE, 112 ?");
        for (c, _) in BUCHSTABEN
            .iter()
            .chain(ZIFFERN.iter())
            .chain(UMLAUTE.iter())
        {
            let s = c.to_string();
            assert_eq!(zu_text(&zu_morse(&s).text()).text, s);
        }
        for (c, _, _) in SATZZEICHEN {
            let s = c.to_string();
            assert_eq!(zu_text(&zu_morse(&s).text()).text, s);
        }
    }
}
