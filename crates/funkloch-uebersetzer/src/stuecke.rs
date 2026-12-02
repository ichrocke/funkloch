//! Lange Texte in Stücke teilen: Jedes Stück ist eine eigene Anfrage an den
//! Worker, dazwischen lässt sich abbrechen, und andere Anfragen kommen dran.
//!
//! Geschnitten wird bevorzugt an einer Leerzeile, sonst an einem Zeilenende,
//! am Satzende, an Leerraum – und nur im Notfall mitten im Wort. Der Leerraum
//! am Rand eines Stücks wird nicht übersetzt, sondern unverändert wieder
//! eingesetzt, damit Absätze und Zeilen erhalten bleiben.

/// Ein Stück Text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stueck<'a> {
    /// Leerraum davor (bleibt unverändert).
    pub vor: &'a str,
    /// Zu übersetzender Inhalt (ohne Leerraum am Rand, kann leer sein).
    pub kern: &'a str,
    /// Leerraum danach (bleibt unverändert).
    pub nach: &'a str,
}

/// Satzenden (auch Arabisch und Chinesisch/Japanisch).
const SATZENDE: &[&str] = &[". ", "! ", "? ", "; ", "؟ ", "。", "！", "？"];

/// Teilt `text` in Stücke mit höchstens `max` Zeichen (Unicode-Zeichen).
pub fn zerlege(text: &str, max: usize) -> Vec<Stueck<'_>> {
    let max = max.max(1);
    let mut grenzen = Vec::new();
    let mut pos = 0;
    while pos < text.len() {
        let rest = &text[pos..];
        let Some((kappe, _)) = rest.char_indices().nth(max) else {
            grenzen.push((pos, text.len()));
            break;
        };
        let fenster = &rest[..kappe];
        // Schnitt nur in der hinteren Hälfte suchen, sonst werden Stücke winzig.
        let mitte = fenster.char_indices().nth(max / 2).map_or(0, |(i, _)| i);
        let hinten = |muster: &[&str]| -> Option<usize> {
            muster
                .iter()
                .filter_map(|m| fenster.rfind(m).map(|i| i + m.len()))
                .filter(|&i| i > mitte)
                .max()
        };
        let schnitt = hinten(&["\n\n"])
            .or_else(|| hinten(&["\n"]))
            .or_else(|| hinten(SATZENDE))
            .or_else(|| {
                fenster
                    .char_indices()
                    .rev()
                    .find(|(i, c)| c.is_whitespace() && *i > 0)
                    .map(|(i, c)| i + c.len_utf8())
            })
            .unwrap_or(kappe);
        grenzen.push((pos, pos + schnitt));
        pos += schnitt;
    }
    grenzen
        .into_iter()
        .map(|(a, b)| {
            let s = &text[a..b];
            let kern_anfang = s.len() - s.trim_start().len();
            let kern = s.trim();
            let kern_ende = kern_anfang + kern.len();
            Stueck {
                vor: &s[..kern_anfang],
                kern,
                nach: &s[kern_ende..],
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zusammen(st: &[Stueck]) -> String {
        st.iter()
            .map(|s| format!("{}{}{}", s.vor, s.kern, s.nach))
            .collect()
    }

    #[test]
    fn kurzer_text_ein_stueck() {
        let st = zerlege("  Hallo Welt.\n", 100);
        assert_eq!(
            st,
            [Stueck {
                vor: "  ",
                kern: "Hallo Welt.",
                nach: "\n"
            }]
        );
        assert!(zerlege("", 10).is_empty());
        assert_eq!(zerlege("\n\n", 10)[0].kern, "");
    }

    #[test]
    fn absaetze_vor_saetzen_vor_woertern() {
        let a = "Erster Absatz mit einigen Wörtern.";
        let b = "Zweiter Absatz. Noch ein Satz hier.";
        let text = format!("{a}\n\n{b}");
        let st = zerlege(&text, 50);
        assert_eq!(st.len(), 2);
        assert_eq!(st[0].kern, a);
        assert_eq!(st[0].nach, "\n\n");
        assert_eq!(st[1].kern, b);
        assert_eq!(zusammen(&st), text);

        let lang = "Satz eins ist hier. Satz zwei ist hier. Satz drei ist hier.";
        let st = zerlege(lang, 45);
        assert_eq!(st[0].kern, "Satz eins ist hier. Satz zwei ist hier.");
        assert_eq!(zusammen(&st), lang);

        let woerter = "aaaa bbbb cccc dddd eeee ffff";
        let st = zerlege(woerter, 12);
        assert!(st.iter().all(|s| s.kern.chars().count() <= 12));
        assert_eq!(zusammen(&st), woerter);
    }

    #[test]
    fn grenzen_in_zeichen_und_ohne_leerraum() {
        let text = "ä".repeat(25);
        let st = zerlege(&text, 10);
        assert_eq!(st.len(), 3);
        assert!(st.iter().all(|s| s.kern.chars().count() <= 10));
        assert_eq!(zusammen(&st), text);
        let zh = "这是一个句子。".repeat(10);
        let st = zerlege(&zh, 20);
        assert!(st.iter().all(|s| s.kern.ends_with('。')));
        assert_eq!(zusammen(&st), zh);
    }

    #[test]
    fn langer_text_bleibt_vollstaendig() {
        let absatz = "Für drei Tage braucht jede Person mindestens 6 Liter Wasser. ".repeat(20);
        let text = format!("{absatz}\n{absatz}\n\n{absatz}");
        let st = zerlege(&text, 1500);
        assert!(st.len() >= 2);
        assert!(st.iter().all(|s| s.kern.chars().count() <= 1500));
        assert_eq!(zusammen(&st), text);
    }
}
