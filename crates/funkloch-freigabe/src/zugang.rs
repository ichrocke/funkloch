//! Zugangscode (optional): Anmeldung, Sitzungen, Bremse für Fehlversuche.
//!
//! - Der Code wird in konstanter Zeit verglichen (SHA-256 beider Werte,
//!   Vergleich aller 32 Bytes ohne frühes Abbrechen).
//! - Nach der Anmeldung bekommt der Browser ein Cookie mit einem zufälligen
//!   Sitzungswert (256 Bit, `HttpOnly`, `SameSite=Strict`). Gespeichert wird
//!   nur dessen SHA-256 – nur im Speicher, nach einem Neustart ist man abgemeldet.
//! - Jeder Fehlversuch kostet eine Sekunde; ab dem 5. Fehlversuch einer
//!   Adresse wird sie gesperrt (30 s, dann doppelt so lang, höchstens 16 min).

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

/// Wie lange eine Anmeldung gilt.
pub const SITZUNG_DAUER: Duration = Duration::from_secs(30 * 24 * 3600);
/// So viele Sitzungen werden höchstens gemerkt.
const MAX_SITZUNGEN: usize = 10_000;
/// Ab so vielen Fehlversuchen wird gesperrt.
const FREI_VERSUCHE: u32 = 5;
/// Erste Sperre.
const SPERRE: Duration = Duration::from_secs(30);
/// Wartezeit nach jedem Fehlversuch.
pub const BREMSE: Duration = Duration::from_secs(1);

/// Ergebnis einer Code-Eingabe.
#[derive(Debug, PartialEq, Eq)]
pub enum Pruefung {
    /// Richtig: neuer Sitzungswert für das Cookie.
    Richtig(String),
    /// Falscher Code.
    Falsch,
    /// Zu viele Fehlversuche: noch so viele Sekunden warten.
    Gesperrt(u64),
}

#[derive(Debug, Clone, Copy)]
struct Versuche {
    fehl: u32,
    gesperrt_bis: Option<Instant>,
    zuletzt: Instant,
}

/// Zugangsschutz.
pub struct Zugang {
    code: [u8; 32],
    cookie: &'static str,
    sitzungen: Mutex<HashMap<[u8; 32], Instant>>,
    versuche: Mutex<HashMap<IpAddr, Versuche>>,
}

fn hash(s: &[u8]) -> [u8; 32] {
    Sha256::digest(s).into()
}

/// Vergleich zweier Werte gleicher Länge ohne frühes Abbrechen.
fn gleich(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut d = 0u8;
    for (x, y) in a.iter().zip(b) {
        d |= x ^ y;
    }
    std::hint::black_box(d) == 0
}

impl Zugang {
    /// Neuer Zugangsschutz mit diesem Code und Cookie-Namen.
    pub fn neu(code: &str, cookie: &'static str) -> Self {
        Zugang {
            code: hash(code.as_bytes()),
            cookie,
            sitzungen: Mutex::new(HashMap::new()),
            versuche: Mutex::new(HashMap::new()),
        }
    }

    /// Sitzungswert aus dem `Cookie`-Kopf.
    fn wert<'a>(&self, cookie_kopf: Option<&'a str>) -> Option<&'a str> {
        cookie_kopf?.split(';').find_map(|c| {
            let (n, v) = c.trim().split_once('=')?;
            (n.trim() == self.cookie).then(|| v.trim())
        })
    }

    /// Ist der Browser angemeldet?
    pub fn angemeldet(&self, cookie_kopf: Option<&str>) -> bool {
        let Some(w) = self.wert(cookie_kopf) else {
            return false;
        };
        let h = hash(w.as_bytes());
        let mut s = self.sitzungen.lock().unwrap_or_else(|e| e.into_inner());
        match s.get(&h) {
            Some(bis) if *bis > Instant::now() => true,
            Some(_) => {
                s.remove(&h);
                false
            }
            None => false,
        }
    }

    /// Meldet ab (vergisst die Sitzung).
    pub fn abmelden(&self, cookie_kopf: Option<&str>) {
        if let Some(w) = self.wert(cookie_kopf) {
            let h = hash(w.as_bytes());
            self.sitzungen
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&h);
        }
    }

    /// Prüft eine Code-Eingabe von `quelle`. Bei falschem Code wartet die
    /// Funktion [`BREMSE`] lang (der Aufrufer muss nichts tun).
    pub fn pruefen(&self, quelle: IpAddr, eingabe: &str) -> Pruefung {
        self.pruefen_mit(quelle, eingabe, BREMSE)
    }

    fn pruefen_mit(&self, quelle: IpAddr, eingabe: &str, bremse: Duration) -> Pruefung {
        let jetzt = Instant::now();
        {
            let v = self.versuche.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(bis) = v.get(&quelle).and_then(|x| x.gesperrt_bis) {
                if bis > jetzt {
                    return Pruefung::Gesperrt((bis - jetzt).as_secs().max(1));
                }
            }
        }
        if gleich(&hash(eingabe.as_bytes()), &self.code) {
            self.versuche
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&quelle);
            return Pruefung::Richtig(self.sitzung_anlegen());
        }
        {
            let mut v = self.versuche.lock().unwrap_or_else(|e| e.into_inner());
            if v.len() > 10_000 {
                v.retain(|_, x| jetzt.duration_since(x.zuletzt) < Duration::from_secs(3600));
            }
            let e = v.entry(quelle).or_insert(Versuche {
                fehl: 0,
                gesperrt_bis: None,
                zuletzt: jetzt,
            });
            // Nach einer Stunde Ruhe wird neu gezählt.
            if jetzt.duration_since(e.zuletzt) > Duration::from_secs(3600) {
                e.fehl = 0;
            }
            e.fehl += 1;
            e.zuletzt = jetzt;
            if e.fehl >= FREI_VERSUCHE {
                let stufe = (e.fehl - FREI_VERSUCHE).min(5);
                e.gesperrt_bis = Some(jetzt + SPERRE * 2u32.pow(stufe));
            }
        }
        std::thread::sleep(bremse);
        Pruefung::Falsch
    }

    fn sitzung_anlegen(&self) -> String {
        let mut roh = [0u8; 32];
        if getrandom::fill(&mut roh).is_err() {
            // Ohne Zufall keine Sitzung: lieber abbrechen als einen erratbaren Wert nehmen.
            eprintln!("funkloch-freigabe: kein Zufall vom Betriebssystem – Abbruch");
            std::process::exit(1);
        }
        let wert: String = roh.iter().map(|b| format!("{b:02x}")).collect();
        let jetzt = Instant::now();
        let mut s = self.sitzungen.lock().unwrap_or_else(|e| e.into_inner());
        if s.len() >= MAX_SITZUNGEN {
            s.retain(|_, bis| *bis > jetzt);
            if s.len() >= MAX_SITZUNGEN {
                if let Some(k) = s.iter().min_by_key(|(_, bis)| **bis).map(|(k, _)| *k) {
                    s.remove(&k);
                }
            }
        }
        s.insert(hash(wert.as_bytes()), jetzt + SITZUNG_DAUER);
        wert
    }

    /// `Set-Cookie` für eine neue Sitzung.
    pub fn cookie_setzen(&self, wert: &str) -> String {
        format!(
            "{}={wert}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}",
            self.cookie,
            SITZUNG_DAUER.as_secs()
        )
    }

    /// `Set-Cookie` zum Löschen.
    pub fn cookie_loeschen(&self) -> String {
        format!(
            "{}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0",
            self.cookie
        )
    }
}

/// Liest ein Formular (`application/x-www-form-urlencoded`).
pub fn formular(text: &str) -> Vec<(String, String)> {
    text.split('&')
        .filter(|t| !t.is_empty())
        .map(|t| {
            let (k, v) = t.split_once('=').unwrap_or((t, ""));
            (dekodieren(k), dekodieren(v))
        })
        .collect()
}

fn dekodieren(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' => {
                if let Some(v) = s
                    .get(i + 1..i + 3)
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
                {
                    out.push(v);
                    i += 2;
                } else {
                    out.push(b'%');
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Ziel nach der Anmeldung: nur Pfade dieser Seite (kein `//rechner`).
pub fn weiter_ziel(w: &str) -> String {
    let ok = w.starts_with('/')
        && !w.starts_with("//")
        && !w.contains('\\')
        && !w.chars().any(char::is_control)
        && !w.starts_with("/_freigabe/");
    if ok {
        w.to_string()
    } else {
        "/".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: &str = "funkloch_freigabe";

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn code_and_sessions() {
        let z = Zugang::neu("Sonne 42", C);
        assert!(!z.angemeldet(None));
        assert_eq!(
            z.pruefen_mit(ip("192.168.1.2"), "sonne 42", Duration::ZERO),
            Pruefung::Falsch
        );
        let Pruefung::Richtig(w) = z.pruefen_mit(ip("192.168.1.2"), "Sonne 42", Duration::ZERO)
        else {
            panic!()
        };
        assert_eq!(w.len(), 64);
        let kopf = format!("andere=1; {C}={w}");
        assert!(z.angemeldet(Some(&kopf)));
        assert!(!z.angemeldet(Some(&format!("{C}={w}x"))));
        assert!(!z.angemeldet(Some(&format!("x{C}={w}"))));
        assert!(!z.angemeldet(Some("andere=1")));
        // Zweite Sitzung ist eine andere.
        let Pruefung::Richtig(w2) = z.pruefen_mit(ip("10.0.0.1"), "Sonne 42", Duration::ZERO)
        else {
            panic!()
        };
        assert_ne!(w, w2);
        z.abmelden(Some(&kopf));
        assert!(!z.angemeldet(Some(&kopf)));
        assert!(z.angemeldet(Some(&format!("{C}={w2}"))));
        let c = z.cookie_setzen(&w2);
        assert!(c.contains("HttpOnly") && c.contains("SameSite=Strict") && c.contains("Path=/"));
        assert!(z.cookie_loeschen().contains("Max-Age=0"));
    }

    #[test]
    fn lockout_after_failures() {
        let z = Zugang::neu("richtig", C);
        let a = ip("192.168.1.9");
        for _ in 0..4 {
            assert_eq!(z.pruefen_mit(a, "falsch", Duration::ZERO), Pruefung::Falsch);
        }
        // 5. Fehlversuch sperrt …
        assert_eq!(z.pruefen_mit(a, "falsch", Duration::ZERO), Pruefung::Falsch);
        let Pruefung::Gesperrt(s) = z.pruefen_mit(a, "richtig", Duration::ZERO) else {
            panic!("gesperrt erwartet")
        };
        assert!((25..=30).contains(&s), "{s}");
        // … aber nur diese Adresse.
        assert!(matches!(
            z.pruefen_mit(ip("192.168.1.10"), "richtig", Duration::ZERO),
            Pruefung::Richtig(_)
        ));
    }

    #[test]
    fn brake_waits() {
        let z = Zugang::neu("x", C);
        let t = Instant::now();
        assert_eq!(
            z.pruefen_mit(ip("10.0.0.5"), "y", Duration::from_millis(200)),
            Pruefung::Falsch
        );
        assert!(t.elapsed() >= Duration::from_millis(200));
    }

    #[test]
    fn constant_time_compare() {
        let a = hash(b"a");
        assert!(gleich(&a, &hash(b"a")));
        assert!(!gleich(&a, &hash(b"b")));
    }

    #[test]
    fn forms_and_targets() {
        assert_eq!(
            formular("code=Sonne+42%21&weiter=%2Fwiki%2F%3Fq%3D1"),
            [
                ("code".to_string(), "Sonne 42!".to_string()),
                ("weiter".to_string(), "/wiki/?q=1".to_string())
            ]
        );
        assert_eq!(formular("code=%zz")[0].1, "%zz");
        assert_eq!(weiter_ziel("/wiki/a?b"), "/wiki/a?b");
        for bad in [
            "//evil.example/",
            "https://evil.example/",
            "/\\evil",
            "evil",
            "",
            "/_freigabe/anmelden",
        ] {
            assert_eq!(weiter_ziel(bad), "/", "{bad}");
        }
    }
}
