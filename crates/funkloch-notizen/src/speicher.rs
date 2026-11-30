//! Ablage der Notizen: eine Markdown-Datei (UTF-8, `.md`) je Notiz in einem
//! Ordner, gelöschte Notizen im Unterordner `papierkorb`. Keine Datenbank.
//!
//! Dateiformat (für Menschen lesbar, ohne Funkloch nutzbar):
//!
//! ```text
//! # Titel der Notiz
//!
//! Text der Notiz …
//! ```
//!
//! Eine Datei ohne Überschrift `# …` in der ersten Zeile (z. B. selbst im
//! Editor angelegt) bekommt ihren Dateinamen als Titel.
//!
//! Sicherheit gegen Datenverlust:
//! - Schreiben immer atomar: Temp-Datei im selben Ordner, `sync_all`, dann
//!   Umbenennen. Ein Absturz hinterlässt die alte oder die neue Fassung, nie
//!   eine halbe.
//! - Jede Fassung hat eine Kennung (SHA-256 des Dateiinhalts). Gespeichert
//!   wird nur, wenn die mitgeschickte Kennung zur Datei passt; sonst
//!   [`Fehler::Konflikt`] – auch wenn ein anderes Programm die Datei geändert hat.
//! - Alle Änderungen laufen in diesem Prozess nacheinander (eine Sperre).
//! - Löschen verschiebt in den Papierkorb.
//!
//! Sicherheit gegen Pfadausbruch: Eine Notiz-Kennung ist genau ein
//! Dateiname (`Name.md`) ohne Pfadtrenner; Verknüpfungen (Symlinks) werden
//! nie gelesen.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::SystemTime;

use sha2::{Digest, Sha256};

/// Name des Unterordners für gelöschte Notizen.
pub const PAPIERKORB: &str = "papierkorb";
/// Dateiendung der Notizen.
pub const ENDUNG: &str = ".md";
/// Größte Notiz in Byte (gelesen und geschrieben).
pub const MAX_GROESSE: usize = 2 * 1024 * 1024;
/// Höchstlänge eines Dateinamens ohne Endung, in Zeichen.
pub const MAX_NAME_ZEICHEN: usize = 60;
/// Höchstlänge eines Dateinamens ohne Endung, in Byte (Dateisysteme erlauben 255).
pub const MAX_NAME_BYTE: usize = 160;
/// Höchstlänge eines Titels in Zeichen.
pub const MAX_TITEL: usize = 200;
/// Anfang der Namen von Temp-Dateien (werden beim Start aufgeräumt).
const TEMP_PREFIX: &str = ".~notiz-";

/// Fehler beim Zugriff auf Notizen.
#[derive(Debug)]
pub enum Fehler {
    /// Keine solche Notiz (oder ungültige Kennung).
    NichtGefunden,
    /// Die Notiz wurde inzwischen geändert.
    Konflikt,
    /// Datei ist größer als [`MAX_GROESSE`].
    ZuGross,
    /// Datei ist nicht in UTF-8 gespeichert und kann hier nicht bearbeitet werden.
    KeinUtf8,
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
            Fehler::Konflikt => write!(f, "inzwischen geändert"),
            Fehler::ZuGross => write!(f, "zu groß"),
            Fehler::KeinUtf8 => write!(f, "kein UTF-8"),
            Fehler::Io(e) => write!(f, "{e}"),
        }
    }
}

/// Ergebnis mit [`Fehler`].
pub type Ergebnis<T> = Result<T, Fehler>;

/// Kurzinfo für Listen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Eintrag {
    /// Kennung = Dateiname (mit `.md`).
    pub id: String,
    /// Titel.
    pub titel: String,
    /// Letzte Änderung.
    pub geaendert: Option<SystemTime>,
}

/// Eine ganze Notiz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notiz {
    /// Kennung = Dateiname (mit `.md`).
    pub id: String,
    /// Titel.
    pub titel: String,
    /// Text ohne Titelzeile.
    pub text: String,
    /// Kennung dieser Fassung (für die Konflikterkennung).
    pub fassung: String,
    /// Letzte Änderung.
    pub geaendert: Option<SystemTime>,
    /// Steht der Titel als `# …` in der Datei?
    pub mit_ueberschrift: bool,
    /// Ist die Datei gültiges UTF-8? Sonst nur lesbar.
    pub utf8: bool,
}

/// Der Notizordner.
#[derive(Debug)]
pub struct Ablage {
    ordner: PathBuf,
    korb: PathBuf,
    sperre: Mutex<()>,
}

impl Ablage {
    /// Öffnet (und legt bei Bedarf an) den Notizordner samt Papierkorb und
    /// räumt Temp-Dateien eines früheren Absturzes weg.
    pub fn oeffnen(ordner: impl Into<PathBuf>) -> io::Result<Self> {
        let ordner = ordner.into();
        let korb = ordner.join(PAPIERKORB);
        fs::create_dir_all(&korb)?;
        for d in [&ordner, &korb] {
            for e in fs::read_dir(d)?.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with(TEMP_PREFIX) && name.ends_with(".tmp") {
                    let _ = fs::remove_file(e.path());
                }
            }
        }
        Ok(Self {
            ordner,
            korb,
            sperre: Mutex::new(()),
        })
    }

    /// Der Notizordner.
    pub fn ordner(&self) -> &Path {
        &self.ordner
    }

    /// Sperre für Änderungen (auch beim Beenden: wartet auf laufendes Speichern).
    pub fn sperren(&self) -> MutexGuard<'_, ()> {
        self.sperre.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Alle Notizen, zuletzt geänderte zuerst.
    pub fn liste(&self) -> Vec<Eintrag> {
        liste_in(&self.ordner)
    }

    /// Alle Notizen im Papierkorb, zuletzt gelöschte zuerst.
    pub fn papierkorb(&self) -> Vec<Eintrag> {
        liste_in(&self.korb)
    }

    /// Liest eine Notiz.
    pub fn lesen(&self, id: &str) -> Ergebnis<Notiz> {
        lesen_in(&self.ordner, id)
    }

    /// Liest eine Notiz im Papierkorb.
    pub fn lesen_im_korb(&self, id: &str) -> Ergebnis<Notiz> {
        lesen_in(&self.korb, id)
    }

    /// Die Datei einer Notiz unverändert (zum Herunterladen).
    pub fn roh(&self, id: &str) -> Ergebnis<Vec<u8>> {
        let pfad = pfad_in(&self.ordner, id)?;
        roh_lesen(&pfad)
    }

    /// Legt eine neue Notiz an. Der Dateiname wird aus dem Titel abgeleitet
    /// und ist eindeutig.
    pub fn anlegen(&self, titel: &str, text: &str) -> Ergebnis<Notiz> {
        let titel = titel_saeubern(titel);
        let inhalt = zusammensetzen(&titel, text, true);
        if inhalt.len() > MAX_GROESSE {
            return Err(Fehler::ZuGross);
        }
        let _g = self.sperren();
        let name = eindeutig(&self.ordner, &name_fuer(&titel), None);
        let ziel = self.ordner.join(&name);
        let tmp = temp_schreiben(&self.ordner, inhalt.as_bytes())?;
        // Unter der Sperre und mit frisch geprüftem Namen: Ziel ist frei.
        if ziel.exists() {
            let _ = fs::remove_file(&tmp);
            return Err(Fehler::Io(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Dateiname ist gerade vergeben worden",
            )));
        }
        umbenennen(&tmp, &ziel).inspect_err(|_| {
            let _ = fs::remove_file(&tmp);
        })?;
        ordner_sync(&self.ordner);
        lesen_in(&self.ordner, &name)
    }

    /// Speichert Titel und Text einer Notiz, wenn `fassung` noch aktuell ist.
    /// Ein geänderter Titel benennt die Datei passend um.
    pub fn speichern(&self, id: &str, fassung: &str, titel: &str, text: &str) -> Ergebnis<Notiz> {
        let _g = self.sperren();
        let alt = lesen_in(&self.ordner, id)?;
        if alt.fassung != fassung {
            return Err(Fehler::Konflikt);
        }
        if !alt.utf8 {
            return Err(Fehler::KeinUtf8);
        }
        let titel = titel_saeubern(titel);
        self.schreiben_unter_sperre(&alt, &titel, text)
    }

    /// Ändert nur den Titel (und damit den Dateinamen). `fassung = None`
    /// prüft nicht auf Änderungen (der Text bleibt ja, wie er in der Datei steht).
    pub fn umbenennen(&self, id: &str, fassung: Option<&str>, titel: &str) -> Ergebnis<Notiz> {
        let _g = self.sperren();
        let alt = lesen_in(&self.ordner, id)?;
        if fassung.is_some_and(|f| f != alt.fassung) {
            return Err(Fehler::Konflikt);
        }
        if !alt.utf8 {
            return Err(Fehler::KeinUtf8);
        }
        let titel = titel_saeubern(titel);
        let text = alt.text.clone();
        self.schreiben_unter_sperre(&alt, &titel, &text)
    }

    fn schreiben_unter_sperre(&self, alt: &Notiz, titel: &str, text: &str) -> Ergebnis<Notiz> {
        let titel_neu = titel != alt.titel;
        // Dateien ohne Überschrift bleiben so, solange der Titel gleich bleibt.
        let ueberschrift = alt.mit_ueberschrift || titel_neu;
        let inhalt = zusammensetzen(titel, text, ueberschrift);
        if inhalt.len() > MAX_GROESSE {
            return Err(Fehler::ZuGross);
        }
        let alt_pfad = self.ordner.join(&alt.id);
        atomar_schreiben(&alt_pfad, inhalt.as_bytes())?;
        let mut id = alt.id.clone();
        if titel_neu {
            let wunsch = name_fuer(titel);
            if wunsch != stamm(&alt.id) {
                let neu = eindeutig(&self.ordner, &wunsch, Some(&alt.id));
                if neu != alt.id {
                    // Erst der Inhalt (oben), dann der Name: Ein Absturz dazwischen
                    // hinterlässt die neue Fassung unter dem alten Namen.
                    umbenennen(&alt_pfad, &self.ordner.join(&neu))?;
                    ordner_sync(&self.ordner);
                    id = neu;
                }
            }
        }
        lesen_in(&self.ordner, &id)
    }

    /// Verschiebt eine Notiz in den Papierkorb. Gibt die Kennung im Papierkorb zurück.
    pub fn loeschen(&self, id: &str) -> Ergebnis<String> {
        let _g = self.sperren();
        let von = pfad_in(&self.ordner, id)?;
        let name = eindeutig(&self.korb, stamm(id), None);
        umbenennen(&von, &self.korb.join(&name))?;
        ordner_sync(&self.ordner);
        ordner_sync(&self.korb);
        Ok(name)
    }

    /// Holt eine Notiz aus dem Papierkorb zurück. Gibt die neue Kennung zurück.
    pub fn wiederherstellen(&self, id: &str) -> Ergebnis<String> {
        let _g = self.sperren();
        let von = pfad_in(&self.korb, id)?;
        let name = eindeutig(&self.ordner, stamm(id), None);
        umbenennen(&von, &self.ordner.join(&name))?;
        ordner_sync(&self.ordner);
        ordner_sync(&self.korb);
        Ok(name)
    }

    /// Löscht alle Notizen im Papierkorb endgültig. Gibt die Anzahl zurück.
    pub fn papierkorb_leeren(&self) -> Ergebnis<usize> {
        let _g = self.sperren();
        let mut n = 0;
        for e in liste_in(&self.korb) {
            if let Ok(p) = pfad_in(&self.korb, &e.id) {
                fs::remove_file(p)?;
                n += 1;
            }
        }
        ordner_sync(&self.korb);
        Ok(n)
    }
}

// ---------------------------------------------------------------------------
// Dateinamen

/// Ist `id` ein zulässiger Notiz-Dateiname? Genau eine Pfadkomponente,
/// Endung `.md`, keine versteckte Datei, keine Pfadtrenner, kein `:`
/// (Windows: alternative Datenströme), keine Steuerzeichen.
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

/// Zeichen, die in Dateinamen unsichtbar oder irreführend wären (Richtungs-
/// steuerung, Nullbreite).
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
        s = "Notiz".into();
    }
    let basis_ende = s.find('.').unwrap_or(s.len());
    if reserviert(&s[..basis_ende]) {
        s.insert(basis_ende, '_');
    }
    s
}

/// Kürzt auf höchstens `zeichen` Zeichen und `bytes` Byte (an Zeichengrenzen)
/// und entfernt Punkte und Leerzeichen am Ende (unter Windows nicht erlaubt).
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
/// `eigen` ist die eigene Datei (beim Umbenennen): Ein Name, der sich nur in
/// Groß-/Kleinschreibung von ihr unterscheidet, gilt als frei, solange es
/// keine andere Datei genau dieses Namens gibt.
fn eindeutig(ordner: &Path, wunsch: &str, eigen: Option<&str>) -> String {
    let frei = |name: &str| -> bool {
        if !ordner.join(name).exists() {
            return true;
        }
        let Some(eigen) = eigen else { return false };
        if name == eigen {
            return true;
        }
        if name.to_lowercase() != eigen.to_lowercase() {
            return false;
        }
        // Nur die eigene Datei, anders geschrieben (Dateisystem ohne
        // Unterscheidung von Groß/Klein)? Dann gibt es keinen Eintrag genau
        // dieses Namens.
        !fs::read_dir(ordner)
            .map(|rd| rd.flatten().any(|e| e.file_name().to_str() == Some(name)))
            .unwrap_or(true)
    };
    let erst = format!("{wunsch}{ENDUNG}");
    if frei(&erst) {
        return erst;
    }
    let basis = kuerzen(wunsch, MAX_NAME_ZEICHEN - 6, MAX_NAME_BYTE - 8);
    for n in 2u32.. {
        let name = format!("{basis} ({n}){ENDUNG}");
        if frei(&name) {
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
// Inhalt

/// Titel: eine Zeile, ohne Steuerzeichen, begrenzt lang, nicht leer.
pub fn titel_saeubern(titel: &str) -> String {
    let t: String = titel
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !unsichtbar(*c))
        .collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let t: String = t.chars().take(MAX_TITEL).collect();
    let t = t.trim().to_string();
    if t.is_empty() {
        "Notiz".into()
    } else {
        t
    }
}

/// Setzt den Dateiinhalt zusammen. Zeilenenden werden zu `\n`.
fn zusammensetzen(titel: &str, text: &str, ueberschrift: bool) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.trim_end_matches('\n');
    let mut out = String::with_capacity(titel.len() + text.len() + 8);
    if ueberschrift {
        out.push_str("# ");
        out.push_str(titel);
        out.push('\n');
        if !text.is_empty() {
            out.push('\n');
        }
    }
    if !text.is_empty() {
        out.push_str(text);
        out.push('\n');
    }
    out
}

/// Zerlegt Dateitext in (Titel, Text, mit Überschrift?).
fn zerlegen(inhalt: &str, id: &str) -> (String, String, bool) {
    let inhalt = inhalt.strip_prefix('\u{FEFF}').unwrap_or(inhalt);
    let (erste, rest) = match inhalt.split_once('\n') {
        Some((a, b)) => (a, b),
        None => (inhalt, ""),
    };
    let erste = erste.trim_end_matches('\r');
    if let Some(t) = erste.strip_prefix("# ") {
        let t = t.trim().trim_end_matches('#').trim();
        if !t.is_empty() {
            // Eine Leerzeile nach der Überschrift gehört zum Format.
            let rest = rest
                .strip_prefix("\r\n")
                .or_else(|| rest.strip_prefix('\n'))
                .unwrap_or(rest);
            return (titel_saeubern(t), rest.to_string(), true);
        }
    }
    (titel_saeubern(stamm(id)), inhalt.to_string(), false)
}

/// Kennung einer Fassung: Anfang des SHA-256 des Dateiinhalts.
pub fn fassung_von(bytes: &[u8]) -> String {
    hex::encode(&Sha256::digest(bytes)[..12])
}

fn roh_lesen(pfad: &Path) -> Ergebnis<Vec<u8>> {
    let f = fs::File::open(pfad)?;
    let mut buf = Vec::new();
    f.take(MAX_GROESSE as u64 + 1).read_to_end(&mut buf)?;
    if buf.len() > MAX_GROESSE {
        return Err(Fehler::ZuGross);
    }
    Ok(buf)
}

fn lesen_in(ordner: &Path, id: &str) -> Ergebnis<Notiz> {
    let pfad = pfad_in(ordner, id)?;
    let geaendert = fs::metadata(&pfad).and_then(|m| m.modified()).ok();
    let roh = roh_lesen(&pfad)?;
    let fassung = fassung_von(&roh);
    let (inhalt, utf8) = match String::from_utf8(roh) {
        Ok(s) => (s, true),
        Err(e) => (String::from_utf8_lossy(e.as_bytes()).into_owned(), false),
    };
    let (titel, text, mit_ueberschrift) = zerlegen(&inhalt, id);
    Ok(Notiz {
        id: id.to_string(),
        titel,
        text,
        fassung,
        geaendert,
        mit_ueberschrift,
        utf8,
    })
}

/// Titel aus dem Anfang einer Datei (für Listen genügen die ersten Byte).
fn titel_aus_datei(pfad: &Path, id: &str) -> String {
    let mut buf = Vec::new();
    if let Ok(f) = fs::File::open(pfad) {
        let _ = f.take(1024).read_to_end(&mut buf);
    }
    let text = String::from_utf8_lossy(&buf);
    let erste = text.split('\n').next().unwrap_or("");
    // Nur eine vollständige erste Zeile zählt (sonst wäre der Titel abgeschnitten).
    if text.contains('\n') || buf.len() < 1024 {
        zerlegen(erste, id).0
    } else {
        titel_saeubern(stamm(id))
    }
}

fn liste_in(ordner: &Path) -> Vec<Eintrag> {
    let Ok(rd) = fs::read_dir(ordner) else {
        return Vec::new();
    };
    let mut out: Vec<Eintrag> = rd
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_str()?.to_string();
            if !gueltige_id(&id) {
                return None;
            }
            // file_type() folgt keinen Verknüpfungen.
            if !e.file_type().ok()?.is_file() {
                return None;
            }
            let geaendert = e.metadata().and_then(|m| m.modified()).ok();
            Some(Eintrag {
                titel: titel_aus_datei(&e.path(), &id),
                id,
                geaendert,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        b.geaendert
            .cmp(&a.geaendert)
            .then_with(|| a.titel.to_lowercase().cmp(&b.titel.to_lowercase()))
    });
    out
}

// ---------------------------------------------------------------------------
// Atomares Schreiben

static ZAEHLER: AtomicU64 = AtomicU64::new(0);

/// Schreibt Daten in eine neue Temp-Datei im Ordner und sorgt dafür, dass sie
/// auf dem Datenträger ist. Gibt den Pfad zurück.
fn temp_schreiben(ordner: &Path, daten: &[u8]) -> io::Result<PathBuf> {
    let n = ZAEHLER.fetch_add(1, Ordering::Relaxed);
    let tmp = ordner.join(format!("{TEMP_PREFIX}{}-{n}.tmp", std::process::id()));
    let ergebnis = (|| {
        // Schreibend öffnen: unter Windows braucht `sync_all` (FlushFileBuffers)
        // ein Handle mit Schreibrecht.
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
pub fn atomar_schreiben(ziel: &Path, daten: &[u8]) -> io::Result<()> {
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
        let a = Ablage::oeffnen(d.path().join("notizen")).unwrap();
        (d, a)
    }

    #[test]
    fn dateinamen() {
        assert_eq!(name_fuer("Einkaufsliste"), "Einkaufsliste");
        assert_eq!(
            name_fuer("Ärzte & Öffnungszeiten"),
            "Ärzte & Öffnungszeiten"
        );
        assert_eq!(name_fuer("a/b\\c:d|e"), "a-b-c-d-e");
        assert_eq!(name_fuer("Was? \"Wo\" <hier> *jetzt*"), "Was Wo hier jetzt");
        assert_eq!(name_fuer("../../etc/passwd"), "etc-passwd");
        assert_eq!(name_fuer("..."), "Notiz");
        assert_eq!(name_fuer("   "), "Notiz");
        assert_eq!(name_fuer(".versteckt"), "versteckt");
        assert_eq!(name_fuer("Ende. "), "Ende");
        assert_eq!(name_fuer("Zeile1\nZeile2\t x"), "Zeile1 Zeile2 x");
        assert_eq!(name_fuer("a\u{202E}b\u{200B}c"), "abc");
        for r in [
            "CON", "con", "Nul", "COM1", "lpt9", "AUX", "PRN", "COM¹", "CONIN$",
        ] {
            let n = name_fuer(r);
            assert_ne!(n.to_ascii_uppercase(), r.to_ascii_uppercase(), "{r}");
            assert!(n.ends_with('_'), "{r} → {n}");
        }
        assert_eq!(name_fuer("con.txt"), "con_.txt");
        assert_eq!(name_fuer("Konto"), "Konto");
        assert_eq!(name_fuer("COM10"), "COM10");
        let lang = "Sehr ".repeat(40);
        let n = name_fuer(&lang);
        assert!(n.chars().count() <= MAX_NAME_ZEICHEN);
        assert!(!n.ends_with(' '));
        let breit = "語".repeat(100);
        let n = name_fuer(&breit);
        assert!(n.len() <= MAX_NAME_BYTE);
        for t in ["a", "Ärger", "x/y", "CON", &lang, &breit, "..", "a:b"] {
            assert!(gueltige_id(&format!("{}{ENDUNG}", name_fuer(t))), "{t}");
        }
    }

    #[test]
    fn kennungen_ohne_pfadausbruch() {
        for bad in [
            "../x.md",
            "..\\x.md",
            "a/b.md",
            "/etc/passwd.md",
            "C:\\x.md",
            "c:x.md",
            ".md",
            ".versteckt.md",
            "x.txt",
            "x.md\0",
            "x\n.md",
            "..",
            "",
            "notiz.md:strom",
        ] {
            assert!(!gueltige_id(bad), "{bad:?}");
        }
        assert!(gueltige_id("Einkauf.md"));
        assert!(gueltige_id("Notiz (2).MD"));

        let (d, a) = ablage();
        std::fs::write(d.path().join("geheim.md"), "# Geheim\n").unwrap();
        for id in [
            "../geheim.md",
            "..%2Fgeheim.md",
            "papierkorb/../../geheim.md",
        ] {
            assert!(matches!(a.lesen(id), Err(Fehler::NichtGefunden)), "{id}");
            assert!(a.loeschen(id).is_err());
            assert!(a.speichern(id, "x", "t", "t").is_err());
        }
        // Ordner mit .md-Namen ist keine Notiz.
        std::fs::create_dir(a.ordner().join("ordner.md")).unwrap();
        assert!(a.lesen("ordner.md").is_err());
        assert!(a.liste().is_empty());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(d.path().join("geheim.md"), a.ordner().join("link.md"))
                .unwrap();
            assert!(
                a.lesen("link.md").is_err(),
                "Verknüpfungen werden nicht gelesen"
            );
            assert!(a.liste().is_empty());
        }
    }

    #[test]
    fn anlegen_lesen_dateiformat() {
        let (_d, a) = ablage();
        let n = a
            .anlegen("Einkauf: Wochenende", "- [ ] Brot\r\n- [x] Milch\r\n")
            .unwrap();
        assert_eq!(n.id, "Einkauf- Wochenende.md");
        assert_eq!(n.titel, "Einkauf: Wochenende");
        let roh = std::fs::read_to_string(a.ordner().join(&n.id)).unwrap();
        assert_eq!(roh, "# Einkauf: Wochenende\n\n- [ ] Brot\n- [x] Milch\n");
        assert_eq!(n.text, "- [ ] Brot\n- [x] Milch\n");
        assert_eq!(a.lesen(&n.id).unwrap(), n);
        // Leerer Text
        let leer = a.anlegen("Leer", "").unwrap();
        assert_eq!(
            std::fs::read_to_string(a.ordner().join(&leer.id)).unwrap(),
            "# Leer\n"
        );
        assert_eq!(leer.text, "");
        assert_eq!(a.liste().len(), 2);
    }

    #[test]
    fn duplikate_bekommen_nummern() {
        let (_d, a) = ablage();
        let ids: Vec<String> = (0..4).map(|_| a.anlegen("Idee", "x").unwrap().id).collect();
        assert_eq!(
            ids,
            ["Idee.md", "Idee (2).md", "Idee (3).md", "Idee (4).md"]
        );
        // Auch bei anderer Schreibweise und reservierten Namen.
        let n = a.anlegen("CON", "").unwrap();
        assert_eq!(n.id, "CON_.md");
        assert_eq!(n.titel, "CON");
        let lang = "x".repeat(300);
        let l1 = a.anlegen(&lang, "").unwrap();
        let l2 = a.anlegen(&lang, "").unwrap();
        assert_ne!(l1.id, l2.id);
        assert!(l2.id.ends_with(" (2).md"));
        assert!(l2.id.len() <= MAX_NAME_BYTE + ENDUNG.len());
    }

    #[test]
    fn speichern_mit_konflikterkennung() {
        let (_d, a) = ablage();
        let n = a.anlegen("Plan", "eins").unwrap();
        // Tab 1 speichert …
        let n2 = a.speichern(&n.id, &n.fassung, "Plan", "zwei").unwrap();
        assert_ne!(n2.fassung, n.fassung);
        // … Tab 2 hat noch die alte Fassung: Konflikt statt Überschreiben.
        assert!(matches!(
            a.speichern(&n.id, &n.fassung, "Plan", "drei"),
            Err(Fehler::Konflikt)
        ));
        assert_eq!(a.lesen(&n.id).unwrap().text, "zwei\n");
        // Änderung von außen (Editor) wird erkannt und übernommen.
        std::fs::write(a.ordner().join(&n.id), "# Plan\n\nvon außen\n").unwrap();
        assert!(matches!(
            a.speichern(&n.id, &n2.fassung, "Plan", "vier"),
            Err(Fehler::Konflikt)
        ));
        let n3 = a.lesen(&n.id).unwrap();
        assert_eq!(n3.text, "von außen\n");
        let n4 = a.speichern(&n.id, &n3.fassung, "Plan", "fünf").unwrap();
        assert_eq!(n4.text, "fünf\n");
        // Gelöscht: nicht gefunden.
        a.loeschen(&n.id).unwrap();
        assert!(matches!(
            a.speichern(&n.id, &n4.fassung, "Plan", "x"),
            Err(Fehler::NichtGefunden)
        ));
    }

    #[test]
    fn gleichzeitiges_speichern_genau_einer_gewinnt() {
        let (_d, a) = ablage();
        let a = std::sync::Arc::new(a);
        let n = a.anlegen("Wettlauf", "start").unwrap();
        let threads: Vec<_> = (0..8)
            .map(|i| {
                let (a, n) = (a.clone(), n.clone());
                std::thread::spawn(move || {
                    a.speichern(&n.id, &n.fassung, "Wettlauf", &format!("tab {i}"))
                        .is_ok()
                })
            })
            .collect();
        let ok = threads
            .into_iter()
            .map(|t| t.join().unwrap())
            .filter(|x| *x)
            .count();
        assert_eq!(ok, 1);
    }

    #[test]
    fn titel_aendern_benennt_um() {
        let (_d, a) = ablage();
        let n = a.anlegen("Alt", "Inhalt").unwrap();
        let _andere = a.anlegen("Neu", "anderes").unwrap();
        let m = a.speichern(&n.id, &n.fassung, "Neu", "Inhalt").unwrap();
        assert_eq!(m.id, "Neu (2).md", "vorhandene Datei bleibt unangetastet");
        assert_eq!(a.lesen("Neu.md").unwrap().text, "anderes\n");
        assert!(a.lesen("Alt.md").is_err());
        // Nur Groß-/Kleinschreibung ändern.
        let k = a.umbenennen(&m.id, None, "neu (2)").unwrap();
        assert_eq!(k.id, "neu (2).md");
        assert_eq!(k.titel, "neu (2)");
        assert_eq!(a.liste().len(), 2);
        // Titel mit gleichem Dateinamen: Datei bleibt.
        let k2 = a.umbenennen(&k.id, Some(&k.fassung), "neu (2)?").unwrap();
        assert_eq!(k2.id, "neu (2).md");
        assert_eq!(k2.titel, "neu (2)?");
        // Veraltete Fassung beim Umbenennen
        assert!(matches!(
            a.umbenennen(&k2.id, Some(&k.fassung), "x"),
            Err(Fehler::Konflikt)
        ));
    }

    #[test]
    fn fremde_dateien() {
        let (_d, a) = ablage();
        // Ohne Überschrift: Titel = Dateiname, Datei bleibt so.
        std::fs::write(
            a.ordner().join("Telefon.md"),
            "\u{FEFF}Oma: 0123\r\nOpa: 0456\r\n",
        )
        .unwrap();
        let n = a.lesen("Telefon.md").unwrap();
        assert_eq!(n.titel, "Telefon");
        assert!(!n.mit_ueberschrift);
        let n2 = a
            .speichern(
                "Telefon.md",
                &n.fassung,
                "Telefon",
                "Oma: 0123\nOpa: 0456\nTante: 0789",
            )
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(a.ordner().join(&n2.id)).unwrap(),
            "Oma: 0123\nOpa: 0456\nTante: 0789\n"
        );
        // Kein UTF-8: lesbar, aber nicht speicherbar.
        std::fs::write(a.ordner().join("alt.md"), b"# Gr\xfc\xdfe\n").unwrap();
        let n = a.lesen("alt.md").unwrap();
        assert!(!n.utf8);
        assert!(matches!(
            a.speichern("alt.md", &n.fassung, "x", "y"),
            Err(Fehler::KeinUtf8)
        ));
        // Andere Dateien und Temp-Reste werden nicht gelistet bzw. aufgeräumt.
        std::fs::write(a.ordner().join("bild.png"), b"x").unwrap();
        std::fs::write(a.ordner().join(".~notiz-1-1.tmp"), b"x").unwrap();
        let titel: Vec<_> = a.liste().into_iter().map(|e| e.titel).collect();
        assert_eq!(titel.len(), 2);
        let a2 = Ablage::oeffnen(a.ordner()).unwrap();
        assert!(!a2.ordner().join(".~notiz-1-1.tmp").exists());
    }

    #[test]
    fn papierkorb() {
        let (_d, a) = ablage();
        let n = a.anlegen("Weg damit", "x").unwrap();
        let n2 = a.anlegen("Weg damit", "y").unwrap();
        let k1 = a.loeschen(&n.id).unwrap();
        assert_eq!(k1, "Weg damit.md");
        assert!(a.liste().iter().all(|e| e.id != n.id));
        assert_eq!(a.papierkorb().len(), 1);
        assert_eq!(a.lesen_im_korb(&k1).unwrap().text, "x\n");
        // Gleichnamige Notiz löschen: Nummer im Papierkorb, nichts überschrieben.
        let n3 = a.anlegen("Weg damit", "z").unwrap();
        assert_eq!(n3.id, "Weg damit.md");
        let k2 = a.loeschen(&n3.id).unwrap();
        assert_eq!(k2, "Weg damit (2).md");
        // Wiederherstellen, auch wenn der Name inzwischen vergeben ist.
        let _neu = a.anlegen("Weg damit", "neu").unwrap();
        let w = a.wiederherstellen(&k1).unwrap();
        assert_eq!(w, "Weg damit (3).md");
        assert_eq!(a.lesen(&w).unwrap().text, "x\n");
        assert_eq!(a.lesen(&n2.id).unwrap().text, "y\n");
        assert!(a.wiederherstellen("../Weg damit.md").is_err());
        assert_eq!(a.papierkorb_leeren().unwrap(), 1);
        assert!(a.papierkorb().is_empty());
        assert_eq!(a.liste().len(), 3);
    }

    #[test]
    fn atomar_schreiben_ersetzt_ganz_oder_gar_nicht() {
        let d = tempfile::tempdir().unwrap();
        let ziel = d.path().join("a.md");
        std::fs::write(&ziel, "alt").unwrap();
        atomar_schreiben(&ziel, b"neu").unwrap();
        assert_eq!(std::fs::read(&ziel).unwrap(), b"neu");
        // Keine Temp-Reste.
        let namen: Vec<_> = std::fs::read_dir(d.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(namen.len(), 1);
        // Schlägt das Schreiben fehl (Ordner fehlt), bleibt nichts zurück.
        assert!(atomar_schreiben(&d.path().join("fehlt/x.md"), b"x").is_err());
        // Ziel ist ein Ordner: Umbenennen schlägt fehl, Temp-Datei wird entfernt.
        let ordner = d.path().join("ordner.md");
        std::fs::create_dir(&ordner).unwrap();
        std::fs::write(ordner.join("drin"), "x").unwrap();
        assert!(atomar_schreiben(&ordner, b"x").is_err());
        let reste = std::fs::read_dir(d.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(TEMP_PREFIX))
            .count();
        assert_eq!(reste, 0);
    }

    #[test]
    fn zu_gross() {
        let (_d, a) = ablage();
        let gross = "x".repeat(MAX_GROESSE + 1);
        assert!(matches!(a.anlegen("Groß", &gross), Err(Fehler::ZuGross)));
        std::fs::write(a.ordner().join("riesig.md"), gross.as_bytes()).unwrap();
        assert!(matches!(a.lesen("riesig.md"), Err(Fehler::ZuGross)));
        // In der Liste erscheint sie trotzdem (Titel aus dem Dateinamen).
        assert_eq!(a.liste()[0].titel, "riesig");
    }
}
