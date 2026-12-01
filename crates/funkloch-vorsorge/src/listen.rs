//! Checklisten als Markdown-Text: `# Titel`, dann Punkte `- [ ] offen` oder
//! `- [x] erledigt`. Alle anderen Zeilen (Zwischenüberschriften, Anmerkungen,
//! Leerzeilen) bleiben beim Ändern Zeichen für Zeichen erhalten – so darf die
//! Datei jederzeit von Hand bearbeitet werden.

/// Größte Länge eines Punktes oder Titels in Zeichen.
pub const MAX_TEXT: usize = 300;

/// Eine Zeile der Datei.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Zeile {
    /// Ein Punkt zum Abhaken. `kopf` ist alles vor der Klammer (Einzug und
    /// Aufzählungszeichen, z. B. `- `), damit die Schreibweise erhalten bleibt.
    Punkt {
        /// Einzug und Aufzählungszeichen.
        kopf: String,
        /// Abgehakt?
        erledigt: bool,
        /// Text des Punktes.
        text: String,
    },
    /// Alles andere, unverändert.
    Sonst(String),
}

/// Eine Checkliste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkliste {
    /// Zeilen der Datei.
    pub zeilen: Vec<Zeile>,
    /// Zeilenenden `\r\n` (Windows-Editor)?
    crlf: bool,
}

/// Ein Punkt für die Anzeige.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Punkt<'a> {
    /// Abgehakt?
    pub erledigt: bool,
    /// Text.
    pub text: &'a str,
}

/// Was die Anzeige aus einer Zeile macht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Teil<'a> {
    /// Punkt mit seiner Nummer (0, 1, 2 … über alle Punkte der Liste).
    Punkt(usize, Punkt<'a>),
    /// Zwischenüberschrift (`## …`).
    Ueberschrift(&'a str),
    /// Anmerkung (jede andere nicht leere Zeile).
    Text(&'a str),
}

fn punkt_lesen(zeile: &str) -> Option<Zeile> {
    let ohne_einzug = zeile.trim_start_matches([' ', '\t']);
    let einzug = zeile.len() - ohne_einzug.len();
    let mut zeichen = ohne_einzug.chars();
    if !matches!(zeichen.next(), Some('-' | '*' | '+')) {
        return None;
    }
    let rest = zeichen.as_str();
    let nach_leer = rest.trim_start_matches(' ');
    if nach_leer.len() == rest.len() {
        return None;
    }
    let erledigt = match nach_leer.get(..3)? {
        "[ ]" => false,
        "[x]" | "[X]" => true,
        _ => return None,
    };
    let text = &nach_leer[3..];
    if !(text.is_empty() || text.starts_with(' ')) {
        return None;
    }
    let kopf_ende = einzug + 1 + (rest.len() - nach_leer.len());
    Some(Zeile::Punkt {
        kopf: zeile[..kopf_ende].to_string(),
        erledigt,
        text: text.trim().to_string(),
    })
}

/// Säubert einen Punkt oder Titel: eine Zeile, keine Steuerzeichen, begrenzt lang.
pub fn saeubern(text: &str) -> String {
    let s: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    s.chars()
        .take(MAX_TEXT)
        .collect::<String>()
        .trim()
        .to_string()
}

impl Checkliste {
    /// Liest den Text einer Datei. Das gelingt immer: Was kein Punkt ist,
    /// bleibt als Zeile stehen.
    pub fn lesen(inhalt: &str) -> Self {
        let crlf = inhalt.contains("\r\n");
        let zeilen = inhalt
            .split('\n')
            .map(|z| {
                let z = z.strip_suffix('\r').unwrap_or(z);
                punkt_lesen(z).unwrap_or_else(|| Zeile::Sonst(z.to_string()))
            })
            .collect();
        Checkliste { zeilen, crlf }
    }

    /// Neue Liste mit Titel und Punkten.
    pub fn neu<'a>(titel: &str, punkte: impl IntoIterator<Item = &'a str>) -> Self {
        let mut zeilen = vec![
            Zeile::Sonst(format!("# {}", saeubern(titel))),
            Zeile::Sonst(String::new()),
        ];
        for p in punkte {
            let text = saeubern(p);
            if !text.is_empty() {
                zeilen.push(Zeile::Punkt {
                    kopf: "- ".into(),
                    erledigt: false,
                    text,
                });
            }
        }
        zeilen.push(Zeile::Sonst(String::new()));
        Checkliste {
            zeilen,
            crlf: false,
        }
    }

    /// Text für die Datei.
    pub fn schreiben(&self) -> String {
        let ende = if self.crlf { "\r\n" } else { "\n" };
        self.zeilen
            .iter()
            .map(|z| match z {
                Zeile::Punkt {
                    kopf,
                    erledigt,
                    text,
                } => {
                    let haken = if *erledigt { "[x]" } else { "[ ]" };
                    if text.is_empty() {
                        format!("{kopf}{haken}")
                    } else {
                        format!("{kopf}{haken} {text}")
                    }
                }
                Zeile::Sonst(s) => s.clone(),
            })
            .collect::<Vec<_>>()
            .join(ende)
    }

    /// Titel aus der ersten Zeile `# …`, falls vorhanden.
    pub fn titel(&self) -> Option<&str> {
        self.zeilen.iter().find_map(|z| match z {
            Zeile::Sonst(s) => s
                .strip_prefix("# ")
                .map(str::trim)
                .filter(|t| !t.is_empty()),
            Zeile::Punkt { .. } => None,
        })
    }

    /// Alle Punkte in der Reihenfolge der Datei.
    pub fn punkte(&self) -> Vec<Punkt<'_>> {
        self.zeilen
            .iter()
            .filter_map(|z| match z {
                Zeile::Punkt { erledigt, text, .. } => Some(Punkt {
                    erledigt: *erledigt,
                    text,
                }),
                Zeile::Sonst(_) => None,
            })
            .collect()
    }

    /// (erledigt, gesamt).
    pub fn stand(&self) -> (usize, usize) {
        let p = self.punkte();
        (p.iter().filter(|p| p.erledigt).count(), p.len())
    }

    /// Zeilen für die Anzeige (ohne Titelzeile und Leerzeilen).
    pub fn teile(&self) -> Vec<Teil<'_>> {
        let mut nr = 0;
        let mut titel_gesehen = false;
        let mut out = Vec::new();
        for z in &self.zeilen {
            match z {
                Zeile::Punkt { erledigt, text, .. } => {
                    out.push(Teil::Punkt(
                        nr,
                        Punkt {
                            erledigt: *erledigt,
                            text,
                        },
                    ));
                    nr += 1;
                }
                Zeile::Sonst(s) => {
                    let t = s.trim();
                    if t.is_empty() {
                        continue;
                    }
                    if !titel_gesehen && s.starts_with("# ") {
                        titel_gesehen = true;
                    } else if let Some(u) = t.strip_prefix("## ") {
                        out.push(Teil::Ueberschrift(u.trim()));
                    } else {
                        out.push(Teil::Text(t));
                    }
                }
            }
        }
        out
    }

    /// Setzt die Haken: Genau die Punkte mit den Nummern in `erledigt` sind
    /// danach abgehakt.
    pub fn haken_setzen(&mut self, erledigt: &[usize]) {
        let mut nr = 0;
        for z in &mut self.zeilen {
            if let Zeile::Punkt { erledigt: e, .. } = z {
                *e = erledigt.contains(&nr);
                nr += 1;
            }
        }
    }

    /// Entfernt alle Haken.
    pub fn zuruecksetzen(&mut self) {
        self.haken_setzen(&[]);
    }

    /// Entfernt den Punkt mit der Nummer `nr`. Gibt es ihn nicht, passiert nichts.
    pub fn entfernen(&mut self, nr: usize) -> bool {
        let stelle = self
            .zeilen
            .iter()
            .enumerate()
            .filter(|(_, z)| matches!(z, Zeile::Punkt { .. }))
            .nth(nr)
            .map(|(i, _)| i);
        match stelle {
            Some(i) => {
                self.zeilen.remove(i);
                true
            }
            None => false,
        }
    }

    /// Hängt einen offenen Punkt an: hinter den letzten Punkt, sonst ans Ende
    /// (vor abschließende Leerzeilen). Leerer Text → `false`.
    pub fn ergaenzen(&mut self, text: &str) -> bool {
        let text = saeubern(text);
        if text.is_empty() {
            return false;
        }
        let letzter = self
            .zeilen
            .iter()
            .rposition(|z| matches!(z, Zeile::Punkt { .. }));
        let (stelle, kopf) = match letzter {
            Some(i) => {
                let kopf = match &self.zeilen[i] {
                    Zeile::Punkt { kopf, .. } => kopf.clone(),
                    Zeile::Sonst(_) => "- ".into(),
                };
                (i + 1, kopf)
            }
            None => {
                let mut i = self.zeilen.len();
                while i > 0 && matches!(&self.zeilen[i - 1], Zeile::Sonst(s) if s.trim().is_empty())
                {
                    i -= 1;
                }
                (i, "- ".to_string())
            }
        };
        self.zeilen.insert(
            stelle,
            Zeile::Punkt {
                kopf,
                erledigt: false,
                text,
            },
        );
        // Eine Datei ohne Zeilenende am Schluss bekommt eines.
        if stelle + 1 == self.zeilen.len() {
            self.zeilen.push(Zeile::Sonst(String::new()));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEISPIEL: &str = "# Notgepäck\n\nVon Hand ergänzt.\n\n## Papiere\n- [ ] Ausweis\n  * [X] Bargeld  \n\n## Sonst\n- [x] Lampe\n- kein Punkt\n-[ ] auch keiner\n- [y] auch nicht\n- [ ]ohne Abstand\n";

    #[test]
    fn lesen_und_unveraendert_schreiben() {
        for text in [
            BEISPIEL,
            "",
            "ohne Zeilenende",
            "# A\r\n- [ ] eins\r\n- [x] zwei\r\n",
            "\n\n- [ ]\n",
            "- [ ] a\n\n\n",
        ] {
            // Einzige Angleichung: `[X]` wird `[x]`, Leerraum am Ende eines Punktes entfällt.
            assert_eq!(
                Checkliste::lesen(text).schreiben(),
                text.replace("[X] Bargeld  ", "[x] Bargeld")
            );
        }
        let l = Checkliste::lesen(BEISPIEL);
        assert_eq!(l.titel(), Some("Notgepäck"));
        let p = l.punkte();
        assert_eq!(p.len(), 3);
        assert_eq!((p[0].text, p[0].erledigt), ("Ausweis", false));
        assert_eq!((p[1].text, p[1].erledigt), ("Bargeld", true));
        assert_eq!(l.stand(), (2, 3));
        assert_eq!(Checkliste::lesen("- [ ] a").titel(), None);
    }

    #[test]
    fn teile_fuer_die_anzeige() {
        let l = Checkliste::lesen(BEISPIEL);
        let t = l.teile();
        assert_eq!(t[0], Teil::Text("Von Hand ergänzt."));
        assert_eq!(t[1], Teil::Ueberschrift("Papiere"));
        assert!(matches!(t[2], Teil::Punkt(0, p) if p.text == "Ausweis"));
        assert!(matches!(t[3], Teil::Punkt(1, _)));
        assert_eq!(t[4], Teil::Ueberschrift("Sonst"));
        assert!(matches!(t[5], Teil::Punkt(2, _)));
        assert_eq!(t[6], Teil::Text("- kein Punkt"));
        assert_eq!(t.len(), 10);
    }

    #[test]
    fn haken_setzen_und_zuruecksetzen() {
        let mut l = Checkliste::lesen(BEISPIEL);
        l.haken_setzen(&[0, 2, 99]);
        let p = l.punkte();
        assert_eq!(
            p.iter().map(|p| p.erledigt).collect::<Vec<_>>(),
            [true, false, true]
        );
        let text = l.schreiben();
        assert!(text.contains("- [x] Ausweis\n  * [ ] Bargeld\n"), "{text}");
        assert!(text.contains("Von Hand ergänzt.\n\n## Papiere\n"));
        assert!(text.contains("- kein Punkt\n-[ ] auch keiner\n"));
        l.zuruecksetzen();
        assert_eq!(l.stand(), (0, 3));
    }

    #[test]
    fn ergaenzen_und_entfernen() {
        let mut l = Checkliste::lesen(BEISPIEL);
        assert!(l.ergaenzen("  Radio\r\nmit   Kurbel "));
        assert!(!l.ergaenzen("  \n "));
        let text = l.schreiben();
        assert!(
            text.contains("- [x] Lampe\n- [ ] Radio mit Kurbel\n- kein Punkt\n"),
            "{text}"
        );
        assert!(l.entfernen(0));
        assert!(!l.entfernen(3));
        assert!(!l.schreiben().contains("Ausweis"));
        assert_eq!(l.punkte().len(), 3);

        // Liste ohne Punkte: ans Ende, vor die Leerzeilen.
        let mut leer = Checkliste::lesen("# Leer\n\n");
        assert!(leer.ergaenzen("eins"));
        assert_eq!(leer.schreiben(), "# Leer\n- [ ] eins\n\n");
        let mut ohne_ende = Checkliste::lesen("- [ ] a");
        assert!(ohne_ende.ergaenzen("b"));
        assert_eq!(ohne_ende.schreiben(), "- [ ] a\n- [ ] b\n");
        let mut ganz_leer = Checkliste::lesen("");
        assert!(ganz_leer.ergaenzen("a"));
        assert_eq!(ganz_leer.schreiben(), "- [ ] a\n");
    }

    #[test]
    fn neue_liste() {
        let l = Checkliste::neu(" Mein\tAuto ", ["a", "", " b\nc "]);
        assert_eq!(l.schreiben(), "# Mein Auto\n\n- [ ] a\n- [ ] b c\n");
        assert_eq!(saeubern(&"ä".repeat(400)).chars().count(), MAX_TEXT);
    }
}
