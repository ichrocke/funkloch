//! Kalenderrechnung ohne fremde Crates: Tagesdatum (UTC) aus der Systemuhr,
//! Monatsangaben („haltbar bis“) und der Zustand eines Vorrats dazu.
//!
//! Gerechnet wird mit Tagen seit dem 1.1.1970 (Algorithmen von H. Hinnant,
//! wie in den Notizen). Zeitzonen gibt es hier nicht: Bei einer Angabe auf den
//! Monat genau spielt die Abweichung von wenigen Stunden keine Rolle.

use std::time::{SystemTime, UNIX_EPOCH};

/// Ein Kalendertag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Datum {
    /// Jahr.
    pub jahr: i32,
    /// Monat 1–12.
    pub monat: u32,
    /// Tag 1–31.
    pub tag: u32,
}

impl Datum {
    /// Das heutige Datum laut Systemuhr (UTC).
    pub fn heute() -> Self {
        let s = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self::aus_tagen(i64::try_from(s / 86_400).unwrap_or(0))
    }

    /// Datum aus Tagen seit dem 1.1.1970.
    pub fn aus_tagen(z: i64) -> Self {
        let z = z + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let j = yoe + era * 400 + i64::from(m <= 2);
        Datum {
            jahr: i32::try_from(j).unwrap_or(1970),
            monat: u32::try_from(m).unwrap_or(1),
            tag: u32::try_from(d).unwrap_or(1),
        }
    }

    /// Tage seit dem 1.1.1970.
    pub fn tage(self) -> i64 {
        let j = i64::from(self.jahr) - i64::from(self.monat <= 2);
        let era = j.div_euclid(400);
        let yoe = j.rem_euclid(400);
        let m = i64::from(self.monat);
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(self.tag) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// Schreibweise `TT.MM.JJJJ`.
    pub fn text(self) -> String {
        format!("{:02}.{:02}.{:04}", self.tag, self.monat, self.jahr)
    }
}

/// Eine Angabe auf den Monat genau („haltbar bis 03/2027“). Sie gilt bis zum
/// letzten Tag des Monats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Monat {
    /// Jahr.
    pub jahr: i32,
    /// Monat 1–12.
    pub monat: u32,
}

impl Monat {
    /// Liest `JJJJ-MM` (Dateiformat, Monatsfeld des Browsers), `MM/JJJJ`,
    /// `MM.JJJJ` oder `M/JJ` (zweistellige Jahre gelten als 20JJ).
    pub fn lesen(s: &str) -> Option<Self> {
        let s = s.trim();
        let (a, b) = s.split_once(['-', '/', '.'])?;
        let (a, b) = (a.trim(), b.trim());
        if a.is_empty()
            || b.is_empty()
            || !a.bytes().all(|c| c.is_ascii_digit())
            || !b.bytes().all(|c| c.is_ascii_digit())
        {
            return None;
        }
        let (jahr, monat) = if a.len() == 4 { (a, b) } else { (b, a) };
        if monat.len() > 2 || !(jahr.len() == 4 || jahr.len() == 2) {
            return None;
        }
        let mut j: i32 = jahr.parse().ok()?;
        if jahr.len() == 2 {
            j += 2000;
        }
        let m: u32 = monat.parse().ok()?;
        ((1..=12).contains(&m) && (1900..=9999).contains(&j)).then_some(Monat { jahr: j, monat: m })
    }

    /// Dateiformat `JJJJ-MM`.
    pub fn iso(self) -> String {
        format!("{:04}-{:02}", self.jahr, self.monat)
    }

    /// Anzeige `MM/JJJJ`.
    pub fn text(self) -> String {
        format!("{:02}/{:04}", self.monat, self.jahr)
    }

    /// Letzter Tag des Monats.
    pub fn letzter_tag(self) -> Datum {
        let (j, m) = if self.monat == 12 {
            (self.jahr + 1, 1)
        } else {
            (self.jahr, self.monat + 1)
        };
        let erster_danach = Datum {
            jahr: j,
            monat: m,
            tag: 1,
        };
        Datum::aus_tagen(erster_danach.tage() - 1)
    }
}

/// Zustand eines Vorrats im Blick auf seine Haltbarkeit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zustand {
    /// Der letzte Tag des Monats liegt hinter uns.
    Abgelaufen,
    /// Läuft innerhalb der Vorwarnzeit ab (heute eingeschlossen).
    Bald,
    /// Noch länger haltbar.
    Haltbar,
    /// Keine Angabe.
    Ohne,
}

/// Bestimmt den Zustand: abgelaufen ab dem ersten Tag des Folgemonats; „bald“,
/// wenn der letzte Tag des Monats höchstens `wochen` × 7 Tage entfernt ist.
pub fn zustand(haltbar: Option<Monat>, heute: Datum, wochen: u32) -> Zustand {
    let Some(m) = haltbar else {
        return Zustand::Ohne;
    };
    let rest = m.letzter_tag().tage() - heute.tage();
    if rest < 0 {
        Zustand::Abgelaufen
    } else if rest <= i64::from(wochen) * 7 {
        Zustand::Bald
    } else {
        Zustand::Haltbar
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(jahr: i32, monat: u32, tag: u32) -> Datum {
        Datum { jahr, monat, tag }
    }

    #[test]
    fn tage_hin_und_zurueck() {
        assert_eq!(Datum::aus_tagen(0), d(1970, 1, 1));
        assert_eq!(d(1970, 1, 1).tage(), 0);
        assert_eq!(d(2000, 3, 1).tage(), 11_017);
        assert_eq!(Datum::aus_tagen(19_782), d(2024, 2, 29));
        for z in (-800..60_000).step_by(37) {
            assert_eq!(Datum::aus_tagen(z).tage(), z);
        }
        assert_eq!(d(2026, 12, 1).text(), "01.12.2026");
    }

    #[test]
    fn monat_lesen_und_schreiben() {
        let m = Monat {
            jahr: 2027,
            monat: 3,
        };
        for s in [
            "2027-03", "03/2027", "3/2027", "03.2027", " 3/27 ", "2027-3",
        ] {
            assert_eq!(Monat::lesen(s), Some(m), "{s}");
        }
        for s in [
            "",
            "2027",
            "13/2027",
            "0/2027",
            "2027-00",
            "03/207",
            "a/2027",
            "2027-03-01",
            "+3/2027",
            "123/2027",
        ] {
            assert_eq!(Monat::lesen(s), None, "{s}");
        }
        assert_eq!(m.iso(), "2027-03");
        assert_eq!(m.text(), "03/2027");
        assert_eq!(Monat::lesen(&m.iso()), Some(m));
    }

    #[test]
    fn letzter_tag_des_monats() {
        let l = |jahr, monat| Monat { jahr, monat }.letzter_tag();
        assert_eq!(l(2026, 1), d(2026, 1, 31));
        assert_eq!(l(2026, 4), d(2026, 4, 30));
        assert_eq!(l(2026, 2), d(2026, 2, 28));
        assert_eq!(l(2028, 2), d(2028, 2, 29), "Schaltjahr");
        assert_eq!(l(2100, 2), d(2100, 2, 28), "kein Schaltjahr");
        assert_eq!(l(2000, 2), d(2000, 2, 29), "Schaltjahr");
        assert_eq!(l(2026, 12), d(2026, 12, 31), "Jahreswechsel");
    }

    #[test]
    fn zustand_an_den_grenzen() {
        let m = Some(Monat {
            jahr: 2027,
            monat: 2,
        });
        // Am letzten Tag des Monats noch nicht abgelaufen, am Tag danach schon.
        assert_eq!(zustand(m, d(2027, 2, 28), 8), Zustand::Bald);
        assert_eq!(zustand(m, d(2027, 3, 1), 8), Zustand::Abgelaufen);
        assert_eq!(zustand(m, d(2028, 1, 1), 8), Zustand::Abgelaufen);
        // Genau 8 Wochen (56 Tage) vor dem 28.02.2027 ist der 03.01.2027.
        assert_eq!(zustand(m, d(2027, 1, 3), 8), Zustand::Bald);
        assert_eq!(zustand(m, d(2027, 1, 2), 8), Zustand::Haltbar);
        // Vorwarnzeit 0: nur am letzten Tag selbst „bald“.
        assert_eq!(zustand(m, d(2027, 2, 27), 0), Zustand::Haltbar);
        assert_eq!(zustand(m, d(2027, 2, 28), 0), Zustand::Bald);
        // Jahreswechsel: Dezember gilt bis zum 31.12.
        let dez = Some(Monat {
            jahr: 2026,
            monat: 12,
        });
        assert_eq!(zustand(dez, d(2026, 12, 31), 4), Zustand::Bald);
        assert_eq!(zustand(dez, d(2027, 1, 1), 4), Zustand::Abgelaufen);
        assert_eq!(zustand(dez, d(2026, 12, 3), 4), Zustand::Bald);
        assert_eq!(zustand(dez, d(2026, 12, 2), 4), Zustand::Haltbar);
        // Schaltjahr: Februar 2028 gilt bis zum 29.
        let feb = Some(Monat {
            jahr: 2028,
            monat: 2,
        });
        assert_eq!(zustand(feb, d(2028, 2, 29), 1), Zustand::Bald);
        assert_eq!(zustand(feb, d(2028, 3, 1), 1), Zustand::Abgelaufen);
        assert_eq!(zustand(None, d(2028, 3, 1), 1), Zustand::Ohne);
    }
}
