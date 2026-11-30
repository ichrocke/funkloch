//! Suche über Titel und Inhalt, unabhängig von Groß-/Kleinschreibung und
//! umlauttolerant: „Muller“, „Müller“ und „Mueller“ finden einander.
//!
//! Dafür werden Suchwort und Text auf zwei Arten vereinfacht und verglichen:
//! einmal mit `ä → a`, einmal mit `ä → ae` (ebenso ö, ü; `ß → ss`; Akzente
//! fallen weg). Passt eine der beiden, ist es ein Treffer. Mehrere Wörter
//! müssen alle vorkommen (in beliebiger Reihenfolge).

use crate::speicher::{Ablage, Eintrag};

/// Ein Treffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Treffer {
    /// Die Notiz.
    pub eintrag: Eintrag,
    /// Textausschnitt um die erste Fundstelle im Inhalt (leer, wenn nur der Titel passt).
    pub ausschnitt: String,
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
/// des Ursprungszeichens (für Ausschnitte).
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

/// Vereinfachter Text (für Tests und Vergleiche).
pub fn falten(s: &str, lang: bool) -> String {
    falten_mit_positionen(s, lang).0
}

/// Ein vorbereitetes Suchwort.
pub struct Anfrage {
    woerter: Vec<(String, String)>,
}

impl Anfrage {
    /// Zerlegt die Eingabe in Wörter. Leere Eingabe → `None`.
    pub fn neu(q: &str) -> Option<Self> {
        let woerter: Vec<_> = q
            .split_whitespace()
            .take(10)
            .map(|w| (falten(w, false), falten(w, true)))
            .filter(|(a, _)| !a.is_empty())
            .collect();
        (!woerter.is_empty()).then_some(Self { woerter })
    }

    /// Erste Fundstelle eines Wortes im Text (Byte-Position im Original), wenn
    /// **alle** Wörter vorkommen.
    fn fundstelle(&self, text: &str) -> Option<usize> {
        let kurz = falten_mit_positionen(text, false);
        let lang = falten_mit_positionen(text, true);
        let mut erste = None;
        for (k, l) in &self.woerter {
            let p = kurz
                .0
                .find(k.as_str())
                .map(|p| kurz.1[p])
                .or_else(|| lang.0.find(l.as_str()).map(|p| lang.1[p]))?;
            erste = Some(erste.map_or(p, |e: usize| e.min(p)));
        }
        erste
    }

    /// Passt die Anfrage auf Titel + Text?
    pub fn passt(&self, titel: &str, text: &str) -> Option<String> {
        let ganz = format!("{titel}\n{text}");
        self.fundstelle(&ganz)?;
        // Ausschnitt aus dem Inhalt, wenn dort etwas steht.
        let ausschnitt = self
            .woerter
            .iter()
            .filter_map(|(k, l)| {
                let kurz = falten_mit_positionen(text, false);
                let lang = falten_mit_positionen(text, true);
                kurz.0
                    .find(k.as_str())
                    .map(|p| kurz.1[p])
                    .or_else(|| lang.0.find(l.as_str()).map(|p| lang.1[p]))
            })
            .min()
            .map(|p| ausschnitt(text, p))
            .unwrap_or_default();
        Some(ausschnitt)
    }
}

/// Etwa 90 Zeichen Text um die Position, eine Zeile, mit „…“ an Schnitten.
fn ausschnitt(text: &str, pos: usize) -> String {
    const VOR: usize = 30;
    const LAENGE: usize = 90;
    let mut start = pos;
    for _ in 0..VOR {
        match text[..start].char_indices().next_back() {
            Some((i, c)) if c != '\n' => start = i,
            _ => break,
        }
    }
    let rest: String = text[start..].chars().take(LAENGE).collect();
    let zeile: String = rest
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect();
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    out.push_str(&klartext(&zeile));
    if text[start..].chars().count() > LAENGE {
        out.push('…');
    }
    out
}

/// Entfernt die häufigsten Markdown-Zeichen, damit Ausschnitte wie Text aussehen.
fn klartext(s: &str) -> String {
    let s = s
        .replace('*', "")
        .replace("__", "")
        .replace('`', "")
        .replace("[ ] ", "")
        .replace("[x] ", "")
        .replace("[X] ", "");
    s.split_whitespace()
        .filter(|w| !(w.chars().all(|c| c == '#') || matches!(*w, "-" | "*" | "+" | ">")))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Durchsucht alle Notizen (Titel und Inhalt). Reihenfolge wie die Liste.
pub fn suchen(ablage: &Ablage, q: &str, max: usize) -> Vec<Treffer> {
    let Some(a) = Anfrage::neu(q) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in ablage.liste() {
        let text = ablage.lesen(&e.id).map(|n| n.text).unwrap_or_default();
        if let Some(ausschnitt) = a.passt(&e.titel, &text) {
            out.push(Treffer {
                eintrag: e,
                ausschnitt,
            });
            if out.len() >= max {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faltung() {
        assert_eq!(falten("Müller Straße", false), "muller strasse");
        assert_eq!(falten("Müller", true), "mueller");
        assert_eq!(falten("Crème brûlée", false), "creme brulee");
        assert_eq!(falten("ÄRGER", false), "arger");
    }

    #[test]
    fn umlauttolerant() {
        for (q, text, soll) in [
            ("muller", "Herr Müller", true),
            ("mueller", "Herr Müller", true),
            ("müller", "Herr Mueller", true),
            ("müller", "Herr Muller", true),
            ("MÜLLER", "herr müller", true),
            ("strasse", "Hauptstraße 5", true),
            ("straße", "Hauptstrasse 5", true),
            ("cafe", "Café am Markt", true),
            ("feuer wache", "Die Wache ruft bei Feuer", true),
            ("feuer polizei", "Die Wache ruft bei Feuer", false),
            ("fer", "Feuer", false),
        ] {
            let a = Anfrage::neu(q).unwrap();
            assert_eq!(a.passt("", text).is_some(), soll, "{q} in {text}");
        }
        assert!(Anfrage::neu("   ").is_none());
    }

    #[test]
    fn ausschnitte() {
        let a = Anfrage::neu("wasser").unwrap();
        let text = format!(
            "{}Trinkwasser: 3 Liter pro Person und Tag\nzweite Zeile",
            "x".repeat(100)
        );
        let s = a.passt("Vorrat", &text).unwrap();
        assert!(s.starts_with('…'));
        assert!(s.contains("Trinkwasser"));
        assert!(!s.contains('\n'));
        // Markdown-Zeichen fallen im Ausschnitt weg.
        assert_eq!(
            a.passt("", "**Wasser** *holen*\n## Liste\n- [x] `Wasser`")
                .unwrap(),
            "Wasser holen Liste Wasser"
        );
        // Nur im Titel: leerer Ausschnitt.
        assert_eq!(a.passt("Wasser", "nichts").unwrap(), "");
        // Umlaute im Text: Positionen stimmen.
        let a = Anfrage::neu("ol").unwrap();
        assert_eq!(a.passt("", "Öl wechseln").unwrap(), "Öl wechseln");
    }

    #[test]
    fn suche_in_ablage() {
        let d = tempfile::tempdir().unwrap();
        let ab = Ablage::oeffnen(d.path()).unwrap();
        ab.anlegen("Ärztliche Notdienste", "Telefon 116117")
            .unwrap();
        ab.anlegen("Vorrat", "Wasser, Nudeln, Öl").unwrap();
        ab.anlegen("Garten", "Tomaten giessen").unwrap();
        let ids = |q: &str| -> Vec<String> {
            suchen(&ab, q, 50)
                .into_iter()
                .map(|t| t.eintrag.titel)
                .collect()
        };
        assert_eq!(ids("aerztlich"), ["Ärztliche Notdienste"]);
        assert_eq!(ids("116117"), ["Ärztliche Notdienste"]);
        assert_eq!(ids("oel"), ["Vorrat"]);
        assert_eq!(ids("gießen"), ["Garten"]);
        assert!(ids("nirgends").is_empty());
        assert_eq!(suchen(&ab, "e", 2).len(), 2);
    }
}
