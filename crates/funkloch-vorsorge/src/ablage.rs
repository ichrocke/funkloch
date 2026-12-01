//! Der Datenordner: einfache Dateien, die dem Nutzer gehören.
//!
//! ```text
//! <ordner>/listen/<Name>.md   eine Checkliste je Datei (siehe `listen.rs`)
//! <ordner>/vorrat.toml        Vorräte
//! <ordner>/energie.toml       Geräteliste des Energie-Rechners
//! <ordner>/papierkorb/        gelöschte Checklisten
//! ```
//!
//! Regeln:
//! - Schreiben immer atomar: Temp-Datei im selben Ordner, `sync_all`, dann
//!   umbenennen.
//! - Jede Änderung nennt die Fassung (Prüfsumme), die der Nutzer gesehen hat.
//!   Hat sich die Datei inzwischen geändert, wird nichts geschrieben
//!   ([`Fehler::Konflikt`]).
//! - Was sich nicht lesen lässt (kein UTF-8, zu groß, kein gültiges TOML),
//!   wird nie überschrieben.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use sha2::{Digest, Sha256};

use crate::listen::Checkliste;

/// Größte Datei, die gelesen oder geschrieben wird.
pub const MAX_GROESSE: usize = 512 * 1024;
/// Endung der Checklisten.
pub const ENDUNG: &str = ".md";
const TEMP_PREFIX: &str = ".funkloch-vorsorge-";
const MAX_NAME_ZEICHEN: usize = 80;
const MAX_NAME_BYTE: usize = 200;

/// Was schiefgehen kann.
#[derive(Debug)]
pub enum Fehler {
    /// Datei gibt es nicht (oder der Name ist nicht zulässig).
    NichtGefunden,
    /// Datei ist größer als [`MAX_GROESSE`].
    ZuGross,
    /// Datei ist kein UTF-8-Text.
    KeinUtf8,
    /// Datei wurde seit dem Lesen geändert.
    Konflikt,
    /// Datei ist da, lässt sich aber nicht verstehen (mit Grund).
    Unlesbar(String),
    /// Fehler des Dateisystems.
    Io(io::Error),
}

impl From<io::Error> for Fehler {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::NotFound {
            Fehler::NichtGefunden
        } else {
            Fehler::Io(e)
        }
    }
}

impl std::fmt::Display for Fehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fehler::NichtGefunden => write!(f, "nicht gefunden"),
            Fehler::ZuGross => write!(f, "Datei zu groß"),
            Fehler::KeinUtf8 => write!(f, "kein UTF-8-Text"),
            Fehler::Konflikt => write!(f, "inzwischen geändert"),
            Fehler::Unlesbar(g) => write!(f, "nicht lesbar: {g}"),
            Fehler::Io(e) => write!(f, "{e}"),
        }
    }
}

/// Ergebnis mit [`Fehler`].
pub type Ergebnis<T> = Result<T, Fehler>;

/// Eine Checkliste in der Übersicht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListenEintrag {
    /// Dateiname (zugleich Kennung in Adressen).
    pub id: String,
    /// Titel.
    pub titel: String,
    /// (erledigt, gesamt); `None`, wenn die Datei nicht lesbar ist.
    pub stand: Option<(usize, usize)>,
}

/// Eine gelesene Checkliste.
#[derive(Debug, Clone)]
pub struct Liste {
    /// Dateiname.
    pub id: String,
    /// Titel (aus `# …`, sonst der Dateiname ohne Endung).
    pub titel: String,
    /// Inhalt.
    pub liste: Checkliste,
    /// Prüfsumme des gelesenen Dateiinhalts.
    pub fassung: String,
}

/// Der geöffnete Datenordner.
pub struct Ablage {
    ordner: PathBuf,
    listen: PathBuf,
    korb: PathBuf,
    sperre: Mutex<()>,
}

impl Ablage {
    /// Öffnet (und erzeugt) den Ordner und räumt liegen gebliebene Temp-Dateien weg.
    pub fn oeffnen(ordner: impl Into<PathBuf>) -> io::Result<Self> {
        let ordner = ordner.into();
        let listen = ordner.join("listen");
        let korb = ordner.join("papierkorb");
        fs::create_dir_all(&listen)?;
        fs::create_dir_all(&korb)?;
        for o in [&ordner, &listen] {
            for e in fs::read_dir(o)?.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with(TEMP_PREFIX) && name.ends_with(".tmp") {
                    let _ = fs::remove_file(e.path());
                }
            }
        }
        Ok(Self {
            ordner,
            listen,
            korb,
            sperre: Mutex::new(()),
        })
    }

    /// Der Ordner.
    pub fn ordner(&self) -> &Path {
        &self.ordner
    }

    /// Sperre für Änderungen (auch zum Warten beim Beenden).
    pub fn sperren(&self) -> MutexGuard<'_, ()> {
        self.sperre.lock().unwrap_or_else(|e| e.into_inner())
    }

    // -- Checklisten --------------------------------------------------------

    /// Alle Checklisten, nach Titel sortiert.
    pub fn listen(&self) -> Vec<ListenEintrag> {
        let mut out: Vec<ListenEintrag> = fs::read_dir(&self.listen)
            .map(|rd| {
                rd.flatten()
                    .filter_map(|e| {
                        let id = e.file_name().to_str()?.to_string();
                        if !gueltige_id(&id) || !e.file_type().ok()?.is_file() {
                            return None;
                        }
                        Some(match self.liste_lesen(&id) {
                            Ok(l) => ListenEintrag {
                                id,
                                titel: l.titel,
                                stand: Some(l.liste.stand()),
                            },
                            Err(_) => ListenEintrag {
                                titel: stamm(&id).to_string(),
                                id,
                                stand: None,
                            },
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.sort_by(|a, b| {
            a.titel
                .to_lowercase()
                .cmp(&b.titel.to_lowercase())
                .then_with(|| a.id.cmp(&b.id))
        });
        out
    }

    /// Liest eine Checkliste.
    pub fn liste_lesen(&self, id: &str) -> Ergebnis<Liste> {
        let pfad = pfad_in(&self.listen, id)?;
        let roh = roh_lesen(&pfad)?;
        let fassung = fassung_von(&roh);
        let text = String::from_utf8(roh).map_err(|_| Fehler::KeinUtf8)?;
        let liste = Checkliste::lesen(&text);
        Ok(Liste {
            titel: liste
                .titel()
                .map_or_else(|| stamm(id).to_string(), str::to_string),
            id: id.to_string(),
            liste,
            fassung,
        })
    }

    /// Legt eine neue Checkliste an; der Dateiname entsteht aus dem Titel.
    /// Vorhandene Dateien werden nie überschrieben.
    pub fn liste_anlegen(&self, titel: &str, liste: &Checkliste) -> Ergebnis<String> {
        let inhalt = liste.schreiben();
        if inhalt.len() > MAX_GROESSE {
            return Err(Fehler::ZuGross);
        }
        let _g = self.sperren();
        let id = eindeutig(&self.listen, &name_fuer(titel));
        let tmp = temp_schreiben(&self.listen, inhalt.as_bytes())?;
        // `hard_link` schlägt fehl, wenn es das Ziel schon gibt (kein Überschreiben).
        let ziel = self.listen.join(&id);
        let ergebnis = fs::hard_link(&tmp, &ziel).or_else(|_| {
            if ziel.exists() {
                Err(io::Error::from(io::ErrorKind::AlreadyExists))
            } else {
                umbenennen(&tmp, &ziel)
            }
        });
        let _ = fs::remove_file(&tmp);
        ergebnis?;
        ordner_sync(&self.listen);
        Ok(id)
    }

    /// Ändert eine Checkliste: liest sie, prüft die Fassung, wendet `aendern`
    /// an und schreibt atomar. `aendern` gibt `false` zurück, wenn nichts zu
    /// schreiben ist.
    pub fn liste_aendern(
        &self,
        id: &str,
        fassung: &str,
        aendern: impl FnOnce(&mut Checkliste) -> bool,
    ) -> Ergebnis<()> {
        let _g = self.sperren();
        let mut l = self.liste_lesen(id)?;
        if l.fassung != fassung {
            return Err(Fehler::Konflikt);
        }
        if !aendern(&mut l.liste) {
            return Ok(());
        }
        let inhalt = l.liste.schreiben();
        if inhalt.len() > MAX_GROESSE {
            return Err(Fehler::ZuGross);
        }
        atomar_schreiben(&self.listen.join(id), inhalt.as_bytes())?;
        Ok(())
    }

    /// Verschiebt eine Checkliste in den Papierkorb (auch eine nicht lesbare).
    pub fn liste_loeschen(&self, id: &str) -> Ergebnis<()> {
        let _g = self.sperren();
        let von = pfad_in(&self.listen, id)?;
        let ziel = self.korb.join(eindeutig(&self.korb, stamm(id)));
        umbenennen(&von, &ziel)?;
        ordner_sync(&self.listen);
        ordner_sync(&self.korb);
        Ok(())
    }

    // -- Einzeldateien (TOML) -----------------------------------------------

    /// Liest eine Datei direkt im Datenordner. Fehlt sie, kommt `None`.
    /// Rückgabe: (Text, Fassung).
    pub fn datei_lesen(&self, name: &str) -> Ergebnis<Option<(String, String)>> {
        let pfad = self.ordner.join(name);
        match fs::symlink_metadata(&pfad) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Fehler::Io(e)),
            Ok(m) if !m.is_file() => {
                return Err(Fehler::Unlesbar("keine normale Datei".into()));
            }
            Ok(_) => {}
        }
        let roh = roh_lesen(&pfad)?;
        let fassung = fassung_von(&roh);
        let text = String::from_utf8(roh).map_err(|_| Fehler::KeinUtf8)?;
        Ok(Some((text, fassung)))
    }

    /// Ersetzt eine Datei direkt im Datenordner – nur, wenn ihre Fassung noch
    /// `fassung` ist (`""` = es gab sie nicht). Die Sperre muss der Aufrufer
    /// halten ([`Self::sperren`]), damit Lesen, Ändern und Schreiben ein
    /// Schritt bleiben.
    pub fn datei_schreiben(&self, name: &str, fassung: &str, inhalt: &str) -> Ergebnis<()> {
        if inhalt.len() > MAX_GROESSE {
            return Err(Fehler::ZuGross);
        }
        let aktuell = match self.datei_lesen(name) {
            Ok(Some((_, f))) => f,
            Ok(None) => String::new(),
            // Nicht lesbar heißt: nicht anfassen.
            Err(e) => return Err(e),
        };
        if aktuell != fassung {
            return Err(Fehler::Konflikt);
        }
        atomar_schreiben(&self.ordner.join(name), inhalt.as_bytes())?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Dateinamen

/// Ist `id` ein zulässiger Dateiname einer Checkliste? Genau eine
/// Pfadkomponente, Endung `.md`, keine versteckte Datei, keine Pfadtrenner,
/// kein `:` (Windows: alternative Datenströme), keine Steuerzeichen.
pub fn gueltige_id(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    if !lower.ends_with(ENDUNG) || id.len() <= ENDUNG.len() || id.len() > 255 {
        return false;
    }
    if id.starts_with('.') || id.starts_with(' ') {
        return false;
    }
    if id
        .chars()
        .any(|c| matches!(c, '/' | '\\' | ':' | '\0') || c.is_control())
    {
        return false;
    }
    let mut comps = Path::new(id).components();
    matches!(comps.next(), Some(Component::Normal(_))) && comps.next().is_none()
}

/// Dateiname ohne Endung.
pub fn stamm(id: &str) -> &str {
    &id[..id.len().saturating_sub(ENDUNG.len())]
}

/// Unter Windows reservierte Gerätenamen (gelten auch mit Endung).
fn reserviert(basis: &str) -> bool {
    let b = basis.trim_end().to_ascii_uppercase();
    if matches!(
        b.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    for p in ["COM", "LPT"] {
        if let Some(rest) = b.strip_prefix(p) {
            let mut cs = rest.chars();
            if let (Some(c), None) = (cs.next(), cs.next()) {
                if c.is_ascii_digit() || matches!(c, '¹' | '²' | '³') {
                    return true;
                }
            }
        }
    }
    false
}

/// Zeichen, die in Dateinamen unsichtbar oder irreführend wären.
fn unsichtbar(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
}

/// Leitet aus einem Titel einen sicheren Dateinamen (ohne Endung) ab:
/// keine Pfadtrenner und unter Windows verbotenen Zeichen, keine versteckten
/// Dateien, keine reservierten Gerätenamen, Länge begrenzt. Umlaute bleiben.
pub fn name_fuer(titel: &str) -> String {
    let mut s = String::with_capacity(titel.len());
    for c in titel.chars() {
        match c {
            '/' | '\\' | ':' | '|' => s.push('-'),
            '*' | '?' | '"' | '<' | '>' => {}
            c if c.is_control() || c.is_whitespace() => s.push(' '),
            c if unsichtbar(c) => {}
            c => s.push(c),
        }
    }
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut s = kuerzen(
        s.trim_start_matches(['.', ' ', '-']),
        MAX_NAME_ZEICHEN,
        MAX_NAME_BYTE,
    );
    if s.is_empty() {
        s = "Liste".into();
    }
    let basis_ende = s.find('.').unwrap_or(s.len());
    if reserviert(&s[..basis_ende]) {
        s.insert(basis_ende, '_');
    }
    s
}

/// Kürzt auf höchstens `zeichen` Zeichen und `bytes` Byte und entfernt Punkte
/// und Leerzeichen am Ende (unter Windows nicht erlaubt).
fn kuerzen(s: &str, zeichen: usize, bytes: usize) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i >= zeichen || out.len() + c.len_utf8() > bytes {
            break;
        }
        out.push(c);
    }
    out.trim_end_matches(['.', ' ']).to_string()
}

/// Findet einen freien Dateinamen `Name.md`, `Name (2).md`, … im Ordner.
fn eindeutig(ordner: &Path, wunsch: &str) -> String {
    let erst = format!("{wunsch}{ENDUNG}");
    if !ordner.join(&erst).exists() {
        return erst;
    }
    let basis = kuerzen(wunsch, MAX_NAME_ZEICHEN - 6, MAX_NAME_BYTE - 8);
    for n in 2u32.. {
        let name = format!("{basis} ({n}){ENDUNG}");
        if !ordner.join(&name).exists() {
            return name;
        }
    }
    unreachable!("unendlich viele Nummern")
}

/// Pfad einer vorhandenen, regulären Datei (keine Verknüpfung) im Ordner.
fn pfad_in(ordner: &Path, id: &str) -> Ergebnis<PathBuf> {
    if !gueltige_id(id) {
        return Err(Fehler::NichtGefunden);
    }
    let p = ordner.join(id);
    let meta = fs::symlink_metadata(&p)?;
    if !meta.is_file() {
        return Err(Fehler::NichtGefunden);
    }
    Ok(p)
}

// ---------------------------------------------------------------------------
// Lesen und atomares Schreiben

/// Prüfsumme eines Dateiinhalts (zum Erkennen von Änderungen).
pub fn fassung_von(bytes: &[u8]) -> String {
    hex::encode(&Sha256::digest(bytes)[..12])
}

fn roh_lesen(pfad: &Path) -> Ergebnis<Vec<u8>> {
    let meta = fs::metadata(pfad)?;
    if meta.len() > MAX_GROESSE as u64 {
        return Err(Fehler::ZuGross);
    }
    Ok(fs::read(pfad)?)
}

static ZAEHLER: AtomicU64 = AtomicU64::new(0);

/// Schreibt Daten in eine neue Temp-Datei im Ordner und sorgt dafür, dass sie
/// auf dem Datenträger ist.
fn temp_schreiben(ordner: &Path, daten: &[u8]) -> io::Result<PathBuf> {
    let n = ZAEHLER.fetch_add(1, Ordering::Relaxed);
    let tmp = ordner.join(format!("{TEMP_PREFIX}{}-{n}.tmp", std::process::id()));
    let ergebnis = (|| {
        // Schreibend öffnen: unter Windows braucht `sync_all` ein Handle mit Schreibrecht.
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(daten)?;
        f.sync_all()
    })();
    match ergebnis {
        Ok(()) => Ok(tmp),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Ersetzt `ziel` atomar durch `daten` (Temp-Datei + Umbenennen).
fn atomar_schreiben(ziel: &Path, daten: &[u8]) -> io::Result<()> {
    let ordner = ziel.parent().unwrap_or(Path::new("."));
    let tmp = temp_schreiben(ordner, daten)?;
    if let Err(e) = umbenennen(&tmp, ziel) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    ordner_sync(ordner);
    Ok(())
}

/// Umbenennen mit kurzen Wiederholungen: Unter Windows halten Virenscanner
/// oder Editoren eine Datei manchmal kurz fest.
fn umbenennen(von: &Path, nach: &Path) -> io::Result<()> {
    let mut versuch = 0;
    loop {
        match fs::rename(von, nach) {
            Ok(()) => return Ok(()),
            Err(e) if versuch < 4 && e.kind() == io::ErrorKind::PermissionDenied => {
                versuch += 1;
                std::thread::sleep(std::time::Duration::from_millis(50 * versuch));
            }
            Err(e) => return Err(e),
        }
    }
}

/// Schreibt den Ordnereintrag fest (Unix; unter Windows nicht nötig/möglich).
fn ordner_sync(ordner: &Path) {
    #[cfg(unix)]
    if let Ok(d) = fs::File::open(ordner) {
        let _ = d.sync_all();
    }
    #[cfg(not(unix))]
    let _ = ordner;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ablage() -> (tempfile::TempDir, Ablage) {
        let d = tempfile::tempdir().unwrap();
        let a = Ablage::oeffnen(d.path().join("vorsorge")).unwrap();
        (d, a)
    }

    #[test]
    fn listen_anlegen_aendern_loeschen() {
        let (_d, a) = ablage();
        assert!(a.listen().is_empty());
        let l = Checkliste::neu("Not/gepäck: 1", ["Lampe", "Radio"]);
        let id = a.liste_anlegen("Not/gepäck: 1", &l).unwrap();
        assert_eq!(id, "Not-gepäck- 1.md");
        // Gleicher Titel noch einmal: neue Datei, nichts überschrieben.
        let id2 = a.liste_anlegen("Not/gepäck: 1", &l).unwrap();
        assert_eq!(id2, "Not-gepäck- 1 (2).md");

        let gelesen = a.liste_lesen(&id).unwrap();
        assert_eq!(gelesen.titel, "Not/gepäck: 1");
        a.liste_aendern(&id, &gelesen.fassung, |l| {
            l.haken_setzen(&[1]);
            true
        })
        .unwrap();
        let datei = a.ordner().join("listen").join(&id);
        assert_eq!(
            fs::read_to_string(&datei).unwrap(),
            "# Not/gepäck: 1\n\n- [ ] Lampe\n- [x] Radio\n"
        );
        // Alte Fassung: Konflikt, Datei bleibt.
        let r = a.liste_aendern(&id, &gelesen.fassung, |l| {
            l.zuruecksetzen();
            true
        });
        assert!(matches!(r, Err(Fehler::Konflikt)));
        assert!(fs::read_to_string(&datei).unwrap().contains("[x] Radio"));

        let uebersicht = a.listen();
        assert_eq!(uebersicht.len(), 2);
        let erste = uebersicht.iter().find(|e| e.id == id).unwrap();
        assert_eq!(erste.stand, Some((1, 2)));

        a.liste_loeschen(&id).unwrap();
        assert!(!datei.exists());
        assert!(a.ordner().join("papierkorb").join(&id).exists());
        assert!(matches!(a.liste_lesen(&id), Err(Fehler::NichtGefunden)));
        // Kein Temp-Rest.
        for e in fs::read_dir(a.ordner().join("listen")).unwrap().flatten() {
            assert!(!e.file_name().to_string_lossy().starts_with('.'));
        }
    }

    #[test]
    fn kaputte_liste_bleibt_unberuehrt() {
        let (_d, a) = ablage();
        let datei = a.ordner().join("listen").join("Kaputt.md");
        fs::write(&datei, b"# Kaputt\n- [ ] \xff\xfe\n").unwrap();
        assert!(matches!(a.liste_lesen("Kaputt.md"), Err(Fehler::KeinUtf8)));
        let r = a.liste_aendern("Kaputt.md", "egal", |_| true);
        assert!(matches!(r, Err(Fehler::KeinUtf8)));
        assert_eq!(fs::read(&datei).unwrap(), b"# Kaputt\n- [ ] \xff\xfe\n");
        let u = a.listen();
        assert_eq!(u.len(), 1);
        assert_eq!((u[0].titel.as_str(), u[0].stand), ("Kaputt", None));
    }

    #[test]
    fn ids_und_namen() {
        for ok in ["a.md", "Mein Auto (2).md", "Ärger.MD"] {
            assert!(gueltige_id(ok), "{ok}");
        }
        for bad in [
            "",
            ".md",
            "a.txt",
            ".versteckt.md",
            "../a.md",
            "a/b.md",
            "a\\b.md",
            "a:b.md",
            "a\n.md",
        ] {
            assert!(!gueltige_id(bad), "{bad}");
        }
        assert_eq!(name_fuer("  ..Hallo  Welt.. "), "Hallo Welt");
        assert_eq!(name_fuer("<>"), "Liste");
        assert_eq!(name_fuer("con"), "con_");
        assert!(name_fuer(&"ä".repeat(500)).len() <= MAX_NAME_BYTE);
    }

    #[test]
    fn einzeldatei_mit_fassung() {
        let (_d, a) = ablage();
        assert!(a.datei_lesen("vorrat.toml").unwrap().is_none());
        a.datei_schreiben("vorrat.toml", "", "a = 1\n").unwrap();
        let (text, fassung) = a.datei_lesen("vorrat.toml").unwrap().unwrap();
        assert_eq!(text, "a = 1\n");
        // Ohne passende Fassung wird nicht geschrieben.
        assert!(matches!(
            a.datei_schreiben("vorrat.toml", "", "a = 2\n"),
            Err(Fehler::Konflikt)
        ));
        a.datei_schreiben("vorrat.toml", &fassung, "a = 3\n")
            .unwrap();
        // Nicht lesbar: nicht anfassen.
        let pfad = a.ordner().join("vorrat.toml");
        fs::write(&pfad, b"\xff").unwrap();
        assert!(matches!(
            a.datei_lesen("vorrat.toml"),
            Err(Fehler::KeinUtf8)
        ));
        assert!(matches!(
            a.datei_schreiben("vorrat.toml", "", "a = 4\n"),
            Err(Fehler::KeinUtf8)
        ));
        assert_eq!(fs::read(&pfad).unwrap(), b"\xff");
    }
}
