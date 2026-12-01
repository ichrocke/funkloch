//! Datenordner des Bretts: Aushänge als Textdateien, von Hand lesbar.
//!
//! ```text
//! <daten>/aushaenge/20261201-180509-a1b2c3.txt   ein Aushang
//! <daten>/ablage/…                               Dateien (siehe ablage.rs)
//! <daten>/entfernt/…                             vom Rechner aus Entferntes
//! ```
//!
//! Ein Aushang: Kopfzeilen `Von:` (optional) und `Zeit:`, eine Leerzeile, der
//! Text. Dateien ohne Kopf (von Hand angelegt) gelten ganz als Text; die Zeit
//! kommt dann aus dem Dateinamen oder dem Änderungsdatum.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use crate::args::Grenzen;
use crate::zeit;

/// Unterordner der Aushänge.
pub const AUSHAENGE: &str = "aushaenge";
/// Unterordner der Dateiablage.
pub const ABLAGE: &str = "ablage";
/// Unterordner für Entferntes.
pub const ENTFERNT: &str = "entfernt";
/// Längster Name (Zeichen).
pub const MAX_NAME: usize = 60;
/// Größte Aushang-Datei, die noch gelesen wird.
const MAX_DATEI: u64 = 256 * 1024;

/// Ein Aushang.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aushang {
    /// Kennung = Dateiname ohne `.txt`.
    pub id: String,
    /// Name (leer = ohne Namen).
    pub von: String,
    /// Zeitpunkt.
    pub zeit: SystemTime,
    /// Text.
    pub text: String,
}

/// Was beim Schreiben schiefgehen kann.
#[derive(Debug)]
pub enum Fehler {
    /// Kein Text.
    Leer,
    /// Text länger als erlaubt.
    ZuLang,
    /// Obergrenze erreicht (Aushänge, Dateien, Ablage).
    Voll,
    /// Nicht vorhanden.
    NichtGefunden,
    /// Datenträger voll.
    KeinPlatz,
    /// Sonstiger Ein-/Ausgabefehler.
    Io(io::Error),
}

impl From<io::Error> for Fehler {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::StorageFull || e.kind() == io::ErrorKind::QuotaExceeded {
            Fehler::KeinPlatz
        } else {
            Fehler::Io(e)
        }
    }
}

impl std::fmt::Display for Fehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fehler::Leer => f.write_str("leer"),
            Fehler::ZuLang => f.write_str("zu lang"),
            Fehler::Voll => f.write_str("Obergrenze erreicht"),
            Fehler::NichtGefunden => f.write_str("nicht gefunden"),
            Fehler::KeinPlatz => f.write_str("Datenträger voll"),
            Fehler::Io(e) => write!(f, "{e}"),
        }
    }
}

/// Der Datenordner.
pub struct Brett {
    ordner: PathBuf,
    grenzen: Grenzen,
    sperre: Mutex<()>,
}

impl Brett {
    /// Öffnet den Ordner und legt die Unterordner bei Bedarf an.
    pub fn oeffnen(ordner: impl Into<PathBuf>, grenzen: Grenzen) -> io::Result<Self> {
        let ordner = ordner.into();
        for u in [AUSHAENGE, ABLAGE, ENTFERNT] {
            fs::create_dir_all(ordner.join(u))?;
        }
        Ok(Self {
            ordner,
            grenzen,
            sperre: Mutex::new(()),
        })
    }

    /// Der Datenordner.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn ordner(&self) -> &Path {
        &self.ordner
    }

    /// Die Grenzen.
    pub fn grenzen(&self) -> &Grenzen {
        &self.grenzen
    }

    /// Sperre für Änderungen (auch beim Beenden: laufendes Schreiben abwarten).
    pub fn sperren(&self) -> MutexGuard<'_, ()> {
        self.sperre.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Sichtbare Aushänge, neueste zuerst.
    pub fn aushaenge(&self) -> Vec<Aushang> {
        let grenze = (self.grenzen.tage > 0)
            .then(|| SystemTime::now().checked_sub(Duration::from_secs(self.grenzen.tage * 86_400)))
            .flatten();
        let mut alle: Vec<Aushang> = match fs::read_dir(self.ordner.join(AUSHAENGE)) {
            Ok(rd) => rd
                .filter_map(Result::ok)
                .filter_map(|e| {
                    let name = e.file_name().into_string().ok()?;
                    let id = name.strip_suffix(".txt")?;
                    if !gueltige_id(id) {
                        return None;
                    }
                    // Nur echte Dateien (keine Verknüpfungen, keine Ordner).
                    let meta = fs::symlink_metadata(e.path()).ok()?;
                    if !meta.is_file() || meta.len() > MAX_DATEI {
                        return None;
                    }
                    let roh = fs::read(e.path()).ok()?;
                    let text = String::from_utf8_lossy(&roh);
                    let ersatz = zeit::aus_kompakt(id)
                        .or_else(|| meta.modified().ok())
                        .unwrap_or(SystemTime::UNIX_EPOCH);
                    Some(lesen(id, &text, ersatz))
                })
                .filter(|a| grenze.is_none_or(|g| a.zeit >= g))
                .collect(),
            Err(_) => Vec::new(),
        };
        alle.sort_by(|a, b| (b.zeit, &b.id).cmp(&(a.zeit, &a.id)));
        alle
    }

    /// Hängt einen neuen Aushang aus.
    pub fn aushaengen(&self, von: &str, text: &str) -> Result<Aushang, Fehler> {
        let text = text_bereinigen(text);
        if text.trim().is_empty() {
            return Err(Fehler::Leer);
        }
        if text.chars().count() > self.grenzen.max_zeichen {
            return Err(Fehler::ZuLang);
        }
        let von = name_bereinigen(von);
        let _s = self.sperren();
        if self.aushaenge().len() >= self.grenzen.max_aushaenge {
            return Err(Fehler::Voll);
        }
        let jetzt = SystemTime::now();
        let u = zeit::utc(jetzt);
        let id = format!("{}-{}", u.kompakt(), zufall());
        let mut inhalt = String::new();
        if !von.is_empty() {
            inhalt.push_str(&format!("Von: {von}\n"));
        }
        inhalt.push_str(&format!("Zeit: {}\n\n{text}\n", u.iso()));
        let ziel = self.ordner.join(AUSHAENGE).join(format!("{id}.txt"));
        atomar_schreiben(&ziel, inhalt.as_bytes())?;
        Ok(Aushang {
            id,
            von,
            // Gespeichert ist die Zeit auf die Sekunde genau.
            zeit: zeit::aus_kompakt(&u.kompakt()).unwrap_or(jetzt),
            text,
        })
    }

    /// Verschiebt einen Aushang nach `entfernt/`.
    pub fn aushang_entfernen(&self, id: &str) -> Result<(), Fehler> {
        if !gueltige_id(id) {
            return Err(Fehler::NichtGefunden);
        }
        let _s = self.sperren();
        let quelle = self.ordner.join(AUSHAENGE).join(format!("{id}.txt"));
        match fs::symlink_metadata(&quelle) {
            Ok(m) if m.is_file() => {}
            _ => return Err(Fehler::NichtGefunden),
        }
        let ziel = frei(&self.ordner.join(ENTFERNT), &format!("aushang-{id}.txt"));
        fs::rename(&quelle, ziel)?;
        Ok(())
    }
}

/// Liest einen Aushang aus dem Dateiinhalt.
fn lesen(id: &str, inhalt: &str, ersatz: SystemTime) -> Aushang {
    let inhalt = inhalt.replace("\r\n", "\n");
    let mut von = String::new();
    let mut zeit = ersatz;
    let mut text = inhalt.as_str();
    if inhalt.starts_with("Von:") || inhalt.starts_with("Zeit:") {
        if let Some((kopf, rest)) = inhalt.split_once("\n\n") {
            // `Zeit:` ist für Menschen; maßgeblich ist die Kennung (gleiche Sekunde).
            if let Some(v) = kopf.lines().find_map(|z| z.strip_prefix("Von:")) {
                von = name_bereinigen(v);
            }
            text = rest;
        }
    }
    if let Some(t) = zeit::aus_kompakt(id) {
        zeit = t;
    }
    Aushang {
        id: id.to_string(),
        von,
        zeit,
        text: text_bereinigen(text),
    }
}

/// Kennung eines Aushangs: nur `A–Z a–z 0–9 - _`, nicht leer, höchstens 64 Zeichen.
pub fn gueltige_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Unsichtbare Richtungszeichen (könnten Text optisch verdrehen).
pub fn richtungszeichen(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Text: Zeilenenden vereinheitlichen, Steuerzeichen (außer Zeilenumbruch und
/// Tabulator) und Richtungszeichen entfernen, Leerraum am Ende weg.
pub fn text_bereinigen(text: &str) -> String {
    let t: String = text
        .replace("\r\n", "\n")
        .chars()
        .filter(|&c| (c == '\n' || c == '\t' || !c.is_control()) && !richtungszeichen(c))
        .collect();
    t.trim_end().trim_start_matches('\n').to_string()
}

/// Name: eine Zeile, ohne Steuerzeichen, gekürzt.
pub fn name_bereinigen(name: &str) -> String {
    let n: String = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|&c| !richtungszeichen(c))
        .collect();
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    n.chars()
        .take(MAX_NAME)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Kurzer Zufallsteil für Kennungen und Zwischendateien.
pub fn zufall() -> String {
    let mut b = [0u8; 3];
    getrandom::fill(&mut b).expect("Zufallszahlen des Betriebssystems");
    hex::encode(b)
}

/// Freier Name in `ordner`: `name`, sonst `name (2)`, `name (3)` … vor der Endung.
pub fn frei(ordner: &Path, name: &str) -> PathBuf {
    let (stamm, endung) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    let mut n = 1;
    loop {
        let kandidat = if n == 1 {
            name.to_string()
        } else {
            format!("{stamm} ({n}){endung}")
        };
        let p = ordner.join(&kandidat);
        if fs::symlink_metadata(&p).is_err() && !gleich_ohne_gross(ordner, &kandidat) {
            return p;
        }
        n += 1;
    }
}

/// Gibt es im Ordner schon einen Namen, der sich nur in Groß-/Kleinschreibung
/// unterscheidet? (Dateisysteme ohne Unterscheidung, z. B. unter macOS/Windows.)
fn gleich_ohne_gross(ordner: &Path, name: &str) -> bool {
    let klein = name.to_lowercase();
    fs::read_dir(ordner).is_ok_and(|rd| {
        rd.filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().to_lowercase() == klein)
    })
}

/// Schreibt über eine versteckte Zwischendatei und benennt dann um.
fn atomar_schreiben(ziel: &Path, daten: &[u8]) -> Result<(), Fehler> {
    let ordner = ziel.parent().unwrap_or(Path::new("."));
    let tmp = ordner.join(format!(".neu-{}.part", zufall()));
    let r = (|| -> io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(daten)?;
        f.sync_all()?;
        fs::rename(&tmp, ziel)
    })();
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r.map_err(Fehler::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brett(g: Grenzen) -> (tempfile::TempDir, Brett) {
        let d = tempfile::tempdir().unwrap();
        let b = Brett::oeffnen(d.path().join("b"), g).unwrap();
        (d, b)
    }

    #[test]
    fn aushaengen_und_lesen() {
        let (_d, b) = brett(Grenzen::default());
        let a = b
            .aushaengen(
                "  Marc\n  aus Nr. 5 ",
                "Wasser gibt es\r\nam Brunnen.\u{202E}\n\n",
            )
            .unwrap();
        assert_eq!(a.von, "Marc aus Nr. 5");
        assert_eq!(a.text, "Wasser gibt es\nam Brunnen.");
        let roh =
            fs::read_to_string(b.ordner().join(AUSHAENGE).join(format!("{}.txt", a.id))).unwrap();
        assert!(roh.starts_with("Von: Marc aus Nr. 5\nZeit: "));
        assert!(roh.ends_with("\n\nWasser gibt es\nam Brunnen.\n"));
        b.aushaengen("", "Zweiter").unwrap();
        let alle = b.aushaenge();
        assert_eq!(alle.len(), 2);
        assert!(alle.contains(&a));
        // Von Hand angelegt, ohne Kopf: alles ist Text.
        fs::write(b.ordner().join(AUSHAENGE).join("hand.txt"), "Von Hand\n").unwrap();
        fs::write(b.ordner().join(AUSHAENGE).join(".versteckt.txt"), "x").unwrap();
        fs::write(b.ordner().join(AUSHAENGE).join("anders.md"), "x").unwrap();
        let alle = b.aushaenge();
        assert_eq!(alle.len(), 3);
        assert!(alle
            .iter()
            .any(|a| a.id == "hand" && a.text == "Von Hand" && a.von.is_empty()));
    }

    #[test]
    fn grenzen() {
        let g = Grenzen {
            max_zeichen: 5,
            max_aushaenge: 2,
            ..Grenzen::default()
        };
        let (_d, b) = brett(g);
        assert!(matches!(b.aushaengen("", "  \n "), Err(Fehler::Leer)));
        assert!(matches!(b.aushaengen("", "sechss"), Err(Fehler::ZuLang)));
        b.aushaengen("", "äöüßé").unwrap();
        b.aushaengen("", "zwei").unwrap();
        assert!(matches!(b.aushaengen("", "drei"), Err(Fehler::Voll)));
        assert_eq!(b.aushaenge().len(), 2);
    }

    #[test]
    fn alte_werden_ausgeblendet_und_zaehlen_nicht() {
        let g = Grenzen {
            max_aushaenge: 1,
            tage: 30,
            ..Grenzen::default()
        };
        let (_d, b) = brett(g);
        fs::write(
            b.ordner()
                .join(AUSHAENGE)
                .join("20200101-120000-aaaaaa.txt"),
            "Zeit: 2020-01-01T12:00:00Z\n\nAlt",
        )
        .unwrap();
        assert!(b.aushaenge().is_empty());
        b.aushaengen("", "Neu").unwrap();
        assert_eq!(b.aushaenge().len(), 1);
    }

    #[test]
    fn entfernen() {
        let (_d, b) = brett(Grenzen::default());
        let a = b.aushaengen("", "weg damit").unwrap();
        b.aushang_entfernen(&a.id).unwrap();
        assert!(b.aushaenge().is_empty());
        assert!(b
            .ordner()
            .join(ENTFERNT)
            .join(format!("aushang-{}.txt", a.id))
            .is_file());
        assert!(matches!(
            b.aushang_entfernen(&a.id),
            Err(Fehler::NichtGefunden)
        ));
        assert!(matches!(
            b.aushang_entfernen("../x"),
            Err(Fehler::NichtGefunden)
        ));
    }

    #[test]
    fn freie_namen() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("a.txt"), "").unwrap();
        fs::write(d.path().join("A (2).TXT"), "").unwrap();
        assert_eq!(frei(d.path(), "a.txt"), d.path().join("a (3).txt"));
        assert_eq!(frei(d.path(), "b"), d.path().join("b"));
    }
}
