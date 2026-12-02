//! Gemeinsame Bausteine für `GET /api/search` der Module (Format Version 1,
//! siehe `docs/suche.md`): umlauttolerante Anfrage, Grenzen für `limit`,
//! Auszüge in Klartext.
//!
//! Suchwort und Text werden auf zwei Arten vereinfacht und verglichen: einmal
//! mit `ä → a`, einmal mit `ä → ae` (ebenso ö, ü; `ß → ss`; Akzente fallen
//! weg). Passt eine der beiden, ist es ein Treffer. Mehrere Wörter müssen alle
//! vorkommen (in beliebiger Reihenfolge).

/// Längste Suchanfrage in Zeichen (länger wird gekürzt).
pub const MAX_Q_ZEICHEN: usize = 200;
/// Standard für `limit`.
pub const LIMIT_STANDARD: usize = 20;
/// Größtes erlaubtes `limit`.
pub const LIMIT_MAX: usize = 50;
/// Längster `title` in Zeichen.
pub const MAX_TITEL: usize = 200;
/// Längster `snippet` in Zeichen.
pub const MAX_AUSZUG: usize = 300;

/// `limit` aus dem Parameter: fehlt oder unlesbar → 20, sonst auf 1 bis 50 begrenzt.
pub fn limit(roh: Option<&str>) -> usize {
    roh.and_then(|l| l.trim().parse::<usize>().ok())
        .unwrap_or(LIMIT_STANDARD)
        .clamp(1, LIMIT_MAX)
}

/// Kürzt auf höchstens `max` Zeichen (mit „…“ am Ende, wenn gekürzt wurde).
pub fn kuerzen(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Vereinfacht ein Zeichen. `lang`: Umlaute als zwei Buchstaben (ä → ae).
fn falten_zeichen(c: char, lang: bool, out: &mut String) {
    let kurz = match c {
        'ä' | 'Ä' => Some(('a', "ae")),
        'ö' | 'Ö' => Some(('o', "oe")),
        'ü' | 'Ü' => Some(('u', "ue")),
        _ => None,
    };
    if let Some((k, l)) = kurz {
        if lang {
            out.push_str(l);
        } else {
            out.push(k);
        }
        return;
    }
    let ersatz = match c {
        'ß' | 'ẞ' => "ss",
        'à' | 'á' | 'â' | 'ã' | 'å' | 'ā' | 'À' | 'Á' | 'Â' | 'Ã' | 'Å' => "a",
        'æ' | 'Æ' => "ae",
        'ç' | 'Ç' | 'č' | 'Č' | 'ć' => "c",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'È' | 'É' | 'Ê' | 'Ë' => "e",
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => "i",
        'ñ' | 'Ñ' | 'ń' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ø' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ø' => "o",
        'œ' | 'Œ' => "oe",
        'ù' | 'ú' | 'û' | 'Ù' | 'Ú' | 'Û' => "u",
        'ý' | 'ÿ' | 'Ý' => "y",
        'š' | 'Š' | 'ś' => "s",
        'ž' | 'Ž' | 'ź' | 'ż' => "z",
        'ł' | 'Ł' => "l",
        _ => {
            for l in c.to_lowercase() {
                out.push(l);
            }
            return;
        }
    };
    out.push_str(ersatz);
}

/// Vereinfachter Text plus für jedes Byte des Ergebnisses die Byte-Position
/// des Ursprungszeichens (für Auszüge).
fn falten_mit_positionen(s: &str, lang: bool) -> (String, Vec<usize>) {
    let mut out = String::with_capacity(s.len());
    let mut pos = Vec::with_capacity(s.len());
    for (i, c) in s.char_indices() {
        let vorher = out.len();
        falten_zeichen(c, lang, &mut out);
        pos.extend(std::iter::repeat_n(i, out.len() - vorher));
    }
    (out, pos)
}

/// Vereinfachter Text (kleingeschrieben, ohne Umlaute und Akzente).
pub fn falten(s: &str, lang: bool) -> String {
    falten_mit_positionen(s, lang).0
}

/// Eine vorbereitete Suchanfrage.
#[derive(Debug, Clone)]
pub struct Anfrage {
    woerter: Vec<(String, String)>,
}

impl Anfrage {
    /// Zerlegt die Eingabe (auf [`MAX_Q_ZEICHEN`] gekürzt, höchstens 10 Wörter).
    /// Leere Eingabe → `None`.
    pub fn neu(q: &str) -> Option<Self> {
        let q: String = q.chars().take(MAX_Q_ZEICHEN).collect();
        let woerter: Vec<_> = q
            .split_whitespace()
            .take(10)
            .map(|w| (falten(w, false), falten(w, true)))
            .filter(|(a, _)| !a.is_empty())
            .collect();
        (!woerter.is_empty()).then_some(Self { woerter })
    }

    /// Kommen **alle** Wörter im Text vor?
    pub fn passt(&self, text: &str) -> bool {
        let kurz = falten(text, false);
        let lang = falten(text, true);
        self.woerter
            .iter()
            .all(|(k, l)| kurz.contains(k.as_str()) || lang.contains(l.as_str()))
    }

    /// Byte-Position der ersten Fundstelle irgendeines Wortes im Text.
    pub fn stelle(&self, text: &str) -> Option<usize> {
        let kurz = falten_mit_positionen(text, false);
        let lang = falten_mit_positionen(text, true);
        self.woerter
            .iter()
            .filter_map(|(k, l)| {
                kurz.0
                    .find(k.as_str())
                    .map(|p| kurz.1[p])
                    .or_else(|| lang.0.find(l.as_str()).map(|p| lang.1[p]))
            })
            .min()
    }

    /// Klartext-Auszug (eine Zeile, höchstens [`MAX_AUSZUG`] Zeichen) um die
    /// erste Fundstelle im Text; ohne Fundstelle der Anfang des Textes.
    pub fn auszug(&self, text: &str) -> String {
        auszug(text, self.stelle(text).unwrap_or(0))
    }
}

/// Etwa 90 Zeichen Text um die Byte-Position, eine Zeile, mit „…“ an Schnitten.
pub fn auszug(text: &str, pos: usize) -> String {
    const VOR: usize = 30;
    const LAENGE: usize = 90;
    let mut pos = pos.min(text.len());
    while !text.is_char_boundary(pos) {
        pos -= 1;
    }
    let mut start = pos;
    // Mitten in einer Zeile abgeschnitten (nicht am Zeilenanfang) → „…“ davor.
    let mut mitten = false;
    for n in 0..=VOR {
        match text[..start].char_indices().next_back() {
            Some((i, c)) if c != '\n' => {
                if n == VOR {
                    mitten = true;
                    break;
                }
                start = i;
            }
            _ => break,
        }
    }
    let zeile: String = text[start..]
        .chars()
        .take(LAENGE)
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect();
    let mut out = String::new();
    if mitten {
        out.push('…');
    }
    out.push_str(&zeile.split_whitespace().collect::<Vec<_>>().join(" "));
    if text[start..].chars().count() > LAENGE {
        out.push('…');
    }
    kuerzen(&out, MAX_AUSZUG)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grenzen() {
        assert_eq!(limit(None), 20);
        assert_eq!(limit(Some("x")), 20);
        assert_eq!(limit(Some("0")), 1);
        assert_eq!(limit(Some("7")), 7);
        assert_eq!(limit(Some("5000")), 50);
        assert_eq!(kuerzen("abc", 5), "abc");
        assert_eq!(kuerzen("abcdef", 4), "abc…");
        let lang = "a".repeat(500);
        assert_eq!(Anfrage::neu(&lang).unwrap().woerter[0].0.len(), 200);
    }

    #[test]
    fn umlauttolerant_und_alle_woerter() {
        for (q, text, soll) in [
            ("muller", "Herr Müller", true),
            ("mueller", "Herr Müller", true),
            ("müller", "Herr Mueller", true),
            ("strasse", "Hauptstraße 5", true),
            ("feuer wache", "Die Wache ruft bei Feuer", true),
            ("feuer polizei", "Die Wache ruft bei Feuer", false),
            ("fer", "Feuer", false),
        ] {
            assert_eq!(Anfrage::neu(q).unwrap().passt(text), soll, "{q} in {text}");
        }
        assert!(Anfrage::neu("   ").is_none());
    }

    #[test]
    fn auszuege() {
        let a = Anfrage::neu("wasser").unwrap();
        let text = format!("{}Trinkwasser: 3 Liter\nzweite Zeile", "x".repeat(100));
        let s = a.auszug(&text);
        assert!(s.starts_with('…') && s.contains("Trinkwasser") && !s.contains('\n'));
        assert_eq!(
            Anfrage::neu("ol").unwrap().auszug("Öl wechseln"),
            "Öl wechseln"
        );
        assert_eq!(a.auszug("ganz anderer Text"), "ganz anderer Text");
        // Zeilenanfang: kein „…“ davor.
        assert_eq!(a.auszug("Eins\nWasser holen"), "Wasser holen");
        assert!(auszug(&"ä".repeat(1000), 301).chars().count() <= MAX_AUSZUG);
    }
}
