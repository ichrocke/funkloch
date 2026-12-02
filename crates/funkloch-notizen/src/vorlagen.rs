//! Vorlagen für neue Notizen: eingebettete Markdown-Texte. Eine Vorlage füllt
//! nur das Formular „Neue Notiz“ vor; danach ist es eine gewöhnliche Notiz.
//! Titel und Kurzbeschreibung stehen in `i18n/notizen.<sprache>.ftl`
//! (`notizen-vorlage-<kennung>-titel` und `-beschreibung`).

/// Eine mitgelieferte Vorlage.
pub struct Vorlage {
    /// Kennung für die Adresse (`/neu?vorlage=<kennung>`).
    pub kennung: &'static str,
    /// Markdown-Text.
    pub text: &'static str,
}

/// Alle Vorlagen in der Reihenfolge der Auswahl.
pub const VORLAGEN: &[Vorlage] = &[
    Vorlage {
        kennung: "notfallkontakte",
        text: include_str!("../vorlagen/notfallkontakte.md"),
    },
    Vorlage {
        kennung: "kommunikationsplan",
        text: include_str!("../vorlagen/kommunikationsplan.md"),
    },
    Vorlage {
        kennung: "lagebuch",
        text: include_str!("../vorlagen/lagebuch.md"),
    },
    Vorlage {
        kennung: "gesundheit",
        text: include_str!("../vorlagen/gesundheit.md"),
    },
    Vorlage {
        kennung: "dokumente",
        text: include_str!("../vorlagen/dokumente.md"),
    },
];

/// Sucht eine Vorlage; unbekannte Kennungen ergeben `None` (leeres Formular).
pub fn finden(kennung: &str) -> Option<&'static Vorlage> {
    VORLAGEN.iter().find(|v| v.kennung == kennung)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown;
    use crate::texte::Texts;

    #[test]
    fn unbekannt_ist_none() {
        assert!(finden("gibt-es-nicht").is_none());
        assert!(finden("").is_none());
        assert!(finden("lagebuch").is_some());
    }

    #[test]
    fn texte_und_schluessel_vorhanden() {
        let (t, _) = Texts::load("de");
        for v in VORLAGEN {
            for s in ["titel", "beschreibung"] {
                let k = format!("notizen-vorlage-{}-{s}", v.kennung);
                let w = t.tr(&k);
                assert!(!w.is_empty() && !w.contains(&k), "Text fehlt: {k}");
            }
            assert!(v.text.len() < 4000);
        }
    }

    #[test]
    fn jede_vorlage_beginnt_mit_wofuer_und_hat_kein_html() {
        for v in VORLAGEN {
            assert!(v.text.starts_with("Wofür:"), "{}", v.kennung);
            assert!(!v.text.contains('<'), "{}", v.kennung);
            // Gerendert kommt nur Markdown-Struktur heraus, nie fremdes HTML.
            let h = markdown::rendern(v.text, &|_| None);
            assert!(!h.contains("<script") && !h.contains("<img") && !h.contains("<a "));
        }
    }

    #[test]
    fn nur_bundesweite_amtliche_nummern_vorausgefuellt() {
        for v in VORLAGEN {
            for z in v
                .text
                .split(|c: char| !c.is_ascii_digit())
                .filter(|s| s.len() >= 3)
            {
                assert!(
                    ["112", "110", "115", "116117"].contains(&z),
                    "{}: {z}",
                    v.kennung
                );
            }
        }
    }
}
