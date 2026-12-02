//! Aussaat- und Erntekalender: die Daten aus `daten/garten.toml` (eingebettet).
//!
//! Der Kalender ist rein lesend: Es wird nichts gespeichert, alles sind
//! GET-Seiten. Jede Phase einer Kultur nennt ihre Quellen.

#[cfg(test)]
use std::collections::HashSet;
use std::sync::OnceLock;

use serde::Deserialize;

/// Die eingebettete Datendatei.
const DATEN: &str = include_str!("../daten/garten.toml");

/// Die vier Phasen, in der Reihenfolge der Anzeige.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Vorziehen (Anzucht vor dem Pflanzen).
    Vorziehen,
    /// Aussaat ins Freiland.
    Aussaat,
    /// Pflanzen (auch Stecken, Legen).
    Pflanzen,
    /// Ernte.
    Ernte,
}

impl Phase {
    /// Alle Phasen.
    pub const ALLE: [Phase; 4] = [
        Phase::Vorziehen,
        Phase::Aussaat,
        Phase::Pflanzen,
        Phase::Ernte,
    ];

    /// Kennung für Texte und CSS (`vorziehen`, `aussaat`, `pflanzen`, `ernte`).
    pub fn kennung(self) -> &'static str {
        match self {
            Phase::Vorziehen => "vorziehen",
            Phase::Aussaat => "aussaat",
            Phase::Pflanzen => "pflanzen",
            Phase::Ernte => "ernte",
        }
    }

    /// Kurzzeichen in der Tabelle (V, A, P, E).
    pub fn zeichen(self) -> char {
        match self {
            Phase::Vorziehen => 'V',
            Phase::Aussaat => 'A',
            Phase::Pflanzen => 'P',
            Phase::Ernte => 'E',
        }
    }
}

/// Eine Phase mit Monaten und Quellen, wie sie in der Datei steht.
#[derive(Debug, Deserialize)]
struct PhaseRoh {
    monate: String,
    quellen: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct KulturRoh {
    name: String,
    vorziehen: Option<PhaseRoh>,
    aussaat: Option<PhaseRoh>,
    pflanzen: Option<PhaseRoh>,
    ernte: Option<PhaseRoh>,
    hinweis: Option<String>,
}

/// Eine Quelle mit Abrufdatum.
#[derive(Debug, Deserialize)]
pub struct Quelle {
    /// Kurzname, auf den die Phasen verweisen.
    pub id: String,
    /// Titel und Herausgeber.
    pub name: String,
    /// Adresse.
    pub url: String,
    /// Abrufdatum (TT.MM.JJJJ).
    pub abruf: String,
}

#[derive(Debug, Deserialize)]
struct Datei {
    quelle: Vec<Quelle>,
    kultur: Vec<KulturRoh>,
}

/// Eine Kultur mit ihren Phasen.
#[derive(Debug)]
pub struct Kultur {
    /// Name.
    pub name: String,
    /// Monate je Phase (Index 0 = Januar) in der Reihenfolge von [`Phase::ALLE`].
    pub monate: [[bool; 12]; 4],
    /// Quellen je Phase.
    pub quellen: [Vec<String>; 4],
    /// Hinweis (Abweichungen der Quellen, Annahmen), falls vorhanden.
    pub hinweis: Option<String>,
}

impl Kultur {
    /// Gilt die Phase im Monat `m` (1–12)?
    pub fn hat(&self, phase: Phase, m: u32) -> bool {
        (1..=12).contains(&m) && self.monate[phase as usize][(m - 1) as usize]
    }

    /// Phasen, die im Monat `m` gelten.
    pub fn phasen_im(&self, m: u32) -> Vec<Phase> {
        Phase::ALLE
            .into_iter()
            .filter(|p| self.hat(*p, m))
            .collect()
    }
}

/// Der ganze Kalender.
#[derive(Debug)]
pub struct Kalender {
    /// Kulturen in der Reihenfolge der Datei.
    pub kulturen: Vec<Kultur>,
    /// Quellen.
    pub quellen: Vec<Quelle>,
}

/// Liest `"3-5,9-10"` oder `"11-12,1-3"` (über den Jahreswechsel) in zwölf Monate.
pub fn monate_lesen(s: &str) -> Result<[bool; 12], String> {
    let mut m = [false; 12];
    for teil in s.split(',') {
        let teil = teil.trim();
        let (a, e) = match teil.split_once('-') {
            Some((a, e)) => (a.trim(), e.trim()),
            None => (teil, teil),
        };
        let a: usize = a.parse().map_err(|_| format!("Monat „{teil}“"))?;
        let e: usize = e.parse().map_err(|_| format!("Monat „{teil}“"))?;
        if !(1..=12).contains(&a) || !(1..=12).contains(&e) {
            return Err(format!("Monat außerhalb 1–12: „{teil}“"));
        }
        let mut i = a;
        loop {
            m[i - 1] = true;
            if i == e {
                break;
            }
            i = i % 12 + 1;
        }
    }
    Ok(m)
}

impl Kalender {
    /// Liest den Kalender aus Text (Datei oder Test).
    pub fn lesen(text: &str) -> Result<Self, String> {
        let d: Datei = toml::from_str(text).map_err(|e| e.to_string())?;
        let mut kulturen = Vec::new();
        for k in d.kultur {
            let mut monate = [[false; 12]; 4];
            let mut quellen: [Vec<String>; 4] = Default::default();
            for (i, p) in [k.vorziehen, k.aussaat, k.pflanzen, k.ernte]
                .into_iter()
                .enumerate()
            {
                if let Some(p) = p {
                    monate[i] = monate_lesen(&p.monate).map_err(|e| format!("{}: {e}", k.name))?;
                    quellen[i] = p.quellen;
                }
            }
            kulturen.push(Kultur {
                name: k.name,
                monate,
                quellen,
                hinweis: k.hinweis,
            });
        }
        Ok(Kalender {
            kulturen,
            quellen: d.quelle,
        })
    }

    /// Kulturen, bei denen die Phase im Monat gilt.
    pub fn im_monat(&self, phase: Phase, m: u32) -> Vec<&Kultur> {
        self.kulturen.iter().filter(|k| k.hat(phase, m)).collect()
    }

    /// Prüft Vollständigkeit und Plausibilität; Meldungen der Fehler.
    #[cfg(test)]
    pub fn pruefen(&self) -> Vec<String> {
        let mut f = Vec::new();
        let ids: HashSet<&str> = self.quellen.iter().map(|q| q.id.as_str()).collect();
        if ids.len() != self.quellen.len() {
            f.push("doppelte Quellen-Kennung".to_string());
        }
        for q in &self.quellen {
            if !q.url.starts_with("https://") || q.name.trim().is_empty() || q.abruf.len() != 10 {
                f.push(format!("Quelle {} unvollständig", q.id));
            }
        }
        let mut namen = HashSet::new();
        for k in &self.kulturen {
            if !namen.insert(k.name.as_str()) {
                f.push(format!("{}: doppelt", k.name));
            }
            if Phase::ALLE.iter().all(|p| !(1..=12).any(|m| k.hat(*p, m))) {
                f.push(format!("{}: keine Phase", k.name));
            }
            if !(1..=12).any(|m| k.hat(Phase::Ernte, m)) {
                f.push(format!("{}: keine Ernte", k.name));
            }
            if !(1..=12).any(|m| k.hat(Phase::Aussaat, m) || k.hat(Phase::Pflanzen, m)) {
                f.push(format!("{}: weder Aussaat noch Pflanzen", k.name));
            }
            for p in Phase::ALLE {
                let hat = (1..=12).any(|m| k.hat(p, m));
                let q = &k.quellen[p as usize];
                if hat && q.is_empty() {
                    f.push(format!("{}: {} ohne Quelle", k.name, p.kennung()));
                }
                if !hat && !q.is_empty() {
                    f.push(format!(
                        "{}: {} hat Quellen, aber keine Monate",
                        k.name,
                        p.kennung()
                    ));
                }
                for id in q {
                    if !ids.contains(id.as_str()) {
                        f.push(format!("{}: unbekannte Quelle {id}", k.name));
                    }
                }
            }
        }
        f
    }
}

/// Der eingebettete Kalender (einmal gelesen).
pub fn kalender() -> &'static Kalender {
    static K: OnceLock<Kalender> = OnceLock::new();
    K.get_or_init(|| Kalender::lesen(DATEN).expect("garten.toml ist gültig (siehe Tests)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monate_lesen_und_jahreswechsel() {
        let m = monate_lesen("3-5,9-10").unwrap();
        let an: Vec<usize> = (0..12).filter(|i| m[*i]).map(|i| i + 1).collect();
        assert_eq!(an, vec![3, 4, 5, 9, 10]);
        let m = monate_lesen("11-12,1-3").unwrap();
        assert_eq!((0..12).filter(|i| m[*i]).count(), 5);
        assert!(monate_lesen("12-2").unwrap()[0]);
        assert!(monate_lesen("4").unwrap()[3]);
        for schlecht in ["0-3", "13", "a-b", "3-", ""] {
            assert!(monate_lesen(schlecht).is_err(), "{schlecht}");
        }
    }

    #[test]
    fn datendatei_ist_vollstaendig_und_plausibel() {
        let k = kalender();
        let fehler = k.pruefen();
        assert!(fehler.is_empty(), "{fehler:?}");
        assert!(
            (20..=30).contains(&k.kulturen.len()),
            "{} Kulturen",
            k.kulturen.len()
        );
        // Die geforderten Kulturen sind da (mit Beleg).
        for name in [
            "Möhren",
            "Kartoffeln",
            "Tomaten",
            "Zucchini",
            "Kürbis",
            "Feldsalat",
            "Knoblauch",
            "Petersilie",
            "Schnittlauch",
            "Grünkohl",
        ] {
            assert!(k.kulturen.iter().any(|c| c.name == name), "{name}");
        }
        // Jede Quelle wird gebraucht und hat ein Abrufdatum.
        for q in &k.quellen {
            assert!(
                k.kulturen
                    .iter()
                    .any(|c| c.quellen.iter().any(|l| l.contains(&q.id))),
                "ungenutzte Quelle {}",
                q.id
            );
            assert_eq!(q.abruf, "02.12.2026");
        }
        // Plausibilität: Frostempfindliches wird nicht vor Mai ins Freie gepflanzt.
        for name in ["Tomaten", "Zucchini", "Kürbis", "Gurken (Salatgurken)"] {
            let c = k.kulturen.iter().find(|c| c.name == name).unwrap();
            for m in 1..=4 {
                assert!(!c.hat(Phase::Pflanzen, m), "{name} im Monat {m}");
            }
        }
        // Im Winter wird nichts gesät, im Hochsommer nichts vorgezogen im Dezember.
        for c in &k.kulturen {
            assert!(
                !c.hat(Phase::Aussaat, 12) && !c.hat(Phase::Aussaat, 1),
                "{}",
                c.name
            );
        }
        // Es gibt in jedem Monat etwas zu tun.
        for m in 1..=12 {
            assert!(
                k.kulturen.iter().any(|c| !c.phasen_im(m).is_empty()),
                "Monat {m} leer"
            );
        }
    }

    #[test]
    fn pruefung_findet_fehler() {
        let text = r#"
[[quelle]]
id = "a"
name = "x"
url = "https://example.org"
abruf = "02.12.2026"

[[kultur]]
name = "Ohne Quelle"
aussaat = { monate = "4-5", quellen = [] }
ernte = { monate = "7", quellen = ["a", "b"] }
"#;
        let f = Kalender::lesen(text).unwrap().pruefen();
        assert!(f.iter().any(|m| m.contains("aussaat ohne Quelle")), "{f:?}");
        assert!(f.iter().any(|m| m.contains("unbekannte Quelle b")), "{f:?}");
    }
}
