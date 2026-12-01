//! Dateiablage: Dateien liegen unverändert in `<daten>/ablage/`.
//!
//! Hochladen strömt (multipart/form-data, wie es jedes Browser-Formular ohne
//! Skript schickt) in eine versteckte Zwischendatei `.hochladen-*.part`; die
//! Größengrenzen gelten schon beim Empfangen. Erst wenn alles da ist, wird die
//! Datei unter dem bereinigten Namen (bei Kollision `Name (2).ext`) sichtbar.

use std::fs;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::time::SystemTime;

use crate::speicher::{frei, richtungszeichen, zufall, Brett, Fehler, ABLAGE, ENTFERNT};

/// Längster Dateiname in Zeichen (die Endung bleibt erhalten).
pub const MAX_NAME: usize = 120;
/// Längster Dateiname in Byte (Dateisysteme erlauben meist 255).
const MAX_NAME_BYTES: usize = 200;
/// Vorsilbe der Zwischendateien.
const TEMP: &str = ".hochladen-";
/// Größe der Kopfzeilen eines Formularteils und anderer Felder.
const MAX_KOPF: usize = 16 * 1024;

/// Eine Datei der Ablage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Datei {
    /// Dateiname.
    pub name: String,
    /// Größe in Byte.
    pub groesse: u64,
    /// Zeitpunkt (Änderung).
    pub zeit: Option<SystemTime>,
}

/// Was beim Hochladen schiefgehen kann.
#[derive(Debug)]
pub enum UploadFehler {
    /// Keine Datei im Formular (oder leerer Name ohne Inhalt).
    KeineDatei,
    /// Datei größer als `max_datei`.
    ZuGross,
    /// Ablage voll (Gesamtgröße oder Anzahl).
    Voll,
    /// Formular kaputt oder Verbindung abgebrochen.
    Kaputt,
    /// Speichern ging nicht.
    Speichern(Fehler),
}

impl From<io::Error> for UploadFehler {
    fn from(e: io::Error) -> Self {
        UploadFehler::Speichern(Fehler::from(e))
    }
}

/// Unsichtbare Zeichen ohne Breite (Formatzeichen, Variantenwähler, „Tags“):
/// Mit ihnen sähen zwei verschiedene Namen gleich aus.
fn unsichtbar(c: char) -> bool {
    matches!(c,
        '\u{00AD}' | '\u{034F}' | '\u{17B4}' | '\u{17B5}' | '\u{180B}'..='\u{180F}'
        | '\u{200B}'..='\u{200D}' | '\u{2060}'..='\u{2065}' | '\u{206A}'..='\u{206F}'
        | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}'
        | '\u{1D173}'..='\u{1D17A}' | '\u{E0000}'..='\u{E0FFF}')
}

/// Zeichen, die wie ein Leerzeichen aussehen, aber als Buchstabe gelten: Mit
/// vielen davon ließe sich die echte Endung aus dem Blick schieben
/// (`Rechnung.pdf            .exe`). Sie zählen hier als Leerraum.
fn leer_aussehend(c: char) -> bool {
    matches!(
        c,
        '\u{115F}' | '\u{1160}' | '\u{2800}' | '\u{3164}' | '\u{FFA0}'
    )
}

/// Gerätenamen, die Windows in jedem Ordner anders behandelt (mit und ohne Endung).
fn reserviert(name: &str) -> bool {
    let stamm = name.split('.').next().unwrap_or("").trim().to_uppercase();
    let nummer = |vor: &str| {
        stamm.strip_prefix(vor).is_some_and(|r| {
            let mut z = r.chars();
            matches!(
                (z.next(), z.next()),
                (Some('0'..='9' | '\u{00B9}' | '\u{00B2}' | '\u{00B3}'), None)
            )
        })
    };
    matches!(
        stamm.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
    ) || nummer("COM")
        || nummer("LPT")
}

/// Macht aus einem mitgeschickten Dateinamen einen sicheren: nur der letzte
/// Pfadteil, ohne Steuer-, Richtungs- und Sonderzeichen, ohne unsichtbare
/// Zeichen, ohne führende Punkte (keine versteckten Dateien), gekürzt mit
/// Endung, Windows-tauglich.
pub fn name_bereinigen(roh: &str) -> String {
    let letzter = roh.rsplit(['/', '\\']).next().unwrap_or("");
    let n: String = letzter
        .chars()
        .filter(|&c| !richtungszeichen(c) && !unsichtbar(c))
        .map(|c| {
            if c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else if leer_aussehend(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut n = n
        .trim_start_matches(['.', ' '])
        .trim_end_matches(['.', ' '])
        .to_string();
    // Kürzen, Endung (bis 16 Zeichen) behalten.
    let zu_lang = |s: &str| s.chars().count() > MAX_NAME || s.len() > MAX_NAME_BYTES;
    if zu_lang(&n) {
        let (stamm, endung) = match n.rfind('.') {
            Some(i) if i > 0 && n[i..].chars().count() <= 16 => {
                (n[..i].to_string(), n[i..].to_string())
            }
            _ => (n.clone(), String::new()),
        };
        let mut stamm: Vec<char> = stamm.chars().collect();
        loop {
            let s: String = stamm.iter().collect::<String>() + &endung;
            if !zu_lang(&s) || stamm.is_empty() {
                n = s.trim_end_matches(['.', ' ']).to_string();
                break;
            }
            stamm.pop();
        }
    }
    if reserviert(&n) {
        n.insert(0, '_');
    }
    if n.is_empty() {
        "Datei".into()
    } else {
        n
    }
}

/// Darf dieser Name aus der Ablage ausgeliefert werden? Genau ein Dateiname,
/// nicht versteckt (auch keine Zwischendateien), ohne Steuerzeichen. Unter
/// Windows auch ohne `:` (`C:name` wäre ein Pfad auf einem Laufwerk,
/// `name:strom` ein zweiter Datenstrom derselben Datei).
pub fn gueltiger_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
        && name != ".."
        && !(cfg!(windows) && name.contains(':'))
}

/// Markiert eine empfangene Datei als „aus dem Netz“, so wie es ein Browser beim
/// Herunterladen tut: unter macOS die Quarantäne-Kennung, unter Windows die
/// Zonen-Kennung (`Zone.Identifier`, Zone 3 = Internet). Öffnet jemand die Datei
/// per Doppelklick im Dateimanager, fragt das System bei Programmen, Skripten und
/// Verknüpfungen erst nach bzw. lässt sie prüfen, statt sie still auszuführen.
/// Geht das nicht (Dateisystem ohne solche Angaben), bleibt die Datei ohne.
#[allow(unused_variables)]
fn als_fremd_markieren(f: &fs::File, pfad: &std::path::Path) {
    #[cfg(target_os = "macos")]
    {
        use std::os::fd::AsRawFd;
        let jetzt = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        // Aufbau wie bei Browsern: Kennzeichen; Zeit (hex); Programm; (leer).
        let wert = format!("0083;{jetzt:08x};funkloch-brett;");
        // SAFETY: gültiger Deskriptor, nullterminierter Name, Zeiger und Länge
        // gehören zu `wert`.
        unsafe {
            libc::fsetxattr(
                f.as_raw_fd(),
                c"com.apple.quarantine".as_ptr(),
                wert.as_ptr().cast(),
                wert.len(),
                0,
                0,
            );
        }
    }
    #[cfg(windows)]
    {
        let mut strom = pfad.as_os_str().to_owned();
        strom.push(":Zone.Identifier");
        let _ = fs::write(strom, b"[ZoneTransfer]\r\nZoneId=3\r\n");
    }
}

impl Brett {
    fn ablage_ordner(&self) -> PathBuf {
        self.ordner().join(ABLAGE)
    }

    /// Löscht übrig gebliebene Zwischendateien (abgebrochene Uploads).
    pub fn aufraeumen(&self) {
        if let Ok(rd) = fs::read_dir(self.ablage_ordner()) {
            for e in rd.filter_map(Result::ok) {
                if e.file_name().to_string_lossy().starts_with(TEMP) {
                    let _ = fs::remove_file(e.path());
                }
            }
        }
    }

    /// Alle Dateien, neueste zuerst.
    pub fn dateien(&self) -> Vec<Datei> {
        let mut v: Vec<Datei> = match fs::read_dir(self.ablage_ordner()) {
            Ok(rd) => rd
                .filter_map(Result::ok)
                .filter_map(|e| {
                    let name = e.file_name().into_string().ok()?;
                    if !gueltiger_name(&name) {
                        return None;
                    }
                    let m = fs::symlink_metadata(e.path()).ok()?;
                    m.is_file().then(|| Datei {
                        name,
                        groesse: m.len(),
                        zeit: m.modified().ok(),
                    })
                })
                .collect(),
            Err(_) => Vec::new(),
        };
        v.sort_by(|a, b| (b.zeit, &a.name).cmp(&(a.zeit, &b.name)));
        v
    }

    /// Steht genau dieser Name als Eintrag in der Ablage? Nur solche Namen
    /// werden geöffnet: Was das Dateisystem sonst noch auf eine Datei abbildet
    /// (andere Groß-/Kleinschreibung, Kurznamen, Punkt oder Leerzeichen am Ende,
    /// Gerätenamen, Laufwerks- und Datenstrom-Schreibweisen unter Windows),
    /// kommt in keiner Verzeichnisliste vor.
    pub fn datei_vorhanden(&self, name: &str) -> bool {
        gueltiger_name(name)
            && fs::read_dir(self.ablage_ordner()).is_ok_and(|rd| {
                rd.filter_map(Result::ok)
                    .any(|e| e.file_name().to_str() == Some(name))
            })
    }

    /// Öffnet eine Datei zum Herunterladen: (Datei, Größe).
    pub fn datei_oeffnen(&self, name: &str) -> Result<(fs::File, u64), Fehler> {
        if !self.datei_vorhanden(name) {
            return Err(Fehler::NichtGefunden);
        }
        let p = self.ablage_ordner().join(name);
        match fs::symlink_metadata(&p) {
            Ok(m) if m.is_file() => {
                let f = fs::File::open(&p)?;
                Ok((f, m.len()))
            }
            _ => Err(Fehler::NichtGefunden),
        }
    }

    /// Verschiebt eine Datei nach `entfernt/`.
    pub fn datei_entfernen(&self, name: &str) -> Result<(), Fehler> {
        let _s = self.sperren();
        if !self.datei_vorhanden(name) {
            return Err(Fehler::NichtGefunden);
        }
        let p = self.ablage_ordner().join(name);
        match fs::symlink_metadata(&p) {
            Ok(m) if m.is_file() => {}
            _ => return Err(Fehler::NichtGefunden),
        }
        fs::rename(&p, frei(&self.ordner().join(ENTFERNT), name))?;
        Ok(())
    }

    /// Nimmt ein Formular (`multipart/form-data` mit `boundary`) entgegen und
    /// legt die erste Datei (Feld `datei`) ab. Gibt den gespeicherten Namen zurück.
    pub fn hochladen(
        &self,
        koerper: &mut dyn Read,
        boundary: &str,
    ) -> Result<String, UploadFehler> {
        let g = *self.grenzen();
        let (belegt, anzahl) = {
            let d = self.dateien();
            (d.iter().map(|d| d.groesse).sum::<u64>(), d.len())
        };
        if anzahl >= g.max_dateien || belegt >= g.max_ablage {
            return Err(UploadFehler::Voll);
        }
        let rest = g.max_ablage - belegt;
        let tmp = self
            .ablage_ordner()
            .join(format!("{TEMP}{}.part", zufall()));
        let ergebnis = (|| {
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)?;
            let (name, n) =
                multipart_datei(koerper, boundary, "datei", &mut f, g.max_datei.min(rest))
                    .map_err(|e| match e {
                        // Grenze erreicht: welche?
                        UploadFehler::ZuGross if rest < g.max_datei => UploadFehler::Voll,
                        e => e,
                    })?;
            if name.trim().is_empty() && n == 0 {
                return Err(UploadFehler::KeineDatei);
            }
            als_fremd_markieren(&f, &tmp);
            f.sync_all()?;
            drop(f);
            let name = name_bereinigen(&name);
            let _s = self.sperren();
            let ziel = frei(&self.ablage_ordner(), &name);
            fs::rename(&tmp, &ziel)?;
            Ok(ziel
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or(name))
        })();
        if ergebnis.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        ergebnis
    }
}

/// Grenze (`boundary`) aus `Content-Type: multipart/form-data; boundary=…`.
pub fn boundary(content_type: &str) -> Option<String> {
    let mut teile = content_type.split(';');
    if !teile
        .next()?
        .trim()
        .eq_ignore_ascii_case("multipart/form-data")
    {
        return None;
    }
    teile.find_map(|t| {
        let (k, v) = t.split_once('=')?;
        if !k.trim().eq_ignore_ascii_case("boundary") {
            return None;
        }
        let v = v.trim().trim_matches('"');
        (!v.is_empty() && v.len() <= 70 && !v.contains(['\r', '\n'])).then(|| v.to_string())
    })
}

/// Liest Stück für Stück mit kleinem Puffer.
struct Leser<'a> {
    r: &'a mut dyn Read,
    buf: Vec<u8>,
    ende: bool,
}

impl Leser<'_> {
    /// Liest nach; `false` = nichts mehr.
    fn fuellen(&mut self) -> Result<bool, UploadFehler> {
        if self.ende {
            return Ok(false);
        }
        let mut b = [0u8; 64 * 1024];
        let n = self.r.read(&mut b).map_err(|_| UploadFehler::Kaputt)?;
        if n == 0 {
            self.ende = true;
            return Ok(false);
        }
        self.buf.extend_from_slice(&b[..n]);
        Ok(true)
    }

    /// Liest bis `muster` (höchstens `max` Byte davor) und gibt das Davor zurück.
    fn bis(&mut self, muster: &[u8], max: usize) -> Result<Vec<u8>, UploadFehler> {
        loop {
            if let Some(i) = finden(&self.buf, muster) {
                let vorher = self.buf[..i].to_vec();
                self.buf.drain(..i + muster.len());
                return Ok(vorher);
            }
            if self.buf.len() > max + muster.len() || !self.fuellen()? {
                return Err(UploadFehler::Kaputt);
            }
        }
    }

    /// Schreibt alles bis `muster` nach `ziel`; Abbruch über `max` Byte.
    fn stroemen(
        &mut self,
        muster: &[u8],
        ziel: &mut dyn Write,
        max: u64,
    ) -> Result<u64, UploadFehler> {
        let mut n: u64 = 0;
        loop {
            let (fertig, stueck) = match finden(&self.buf, muster) {
                Some(i) => (true, i),
                // Das Ende könnte gerade angefangen haben: Rest behalten.
                None => (false, self.buf.len().saturating_sub(muster.len() - 1)),
            };
            n += stueck as u64;
            if n > max {
                return Err(UploadFehler::ZuGross);
            }
            ziel.write_all(&self.buf[..stueck])?;
            if fertig {
                self.buf.drain(..stueck + muster.len());
                return Ok(n);
            }
            self.buf.drain(..stueck);
            if !self.fuellen()? {
                return Err(UploadFehler::Kaputt);
            }
        }
    }
}

fn finden(heu: &[u8], nadel: &[u8]) -> Option<usize> {
    heu.windows(nadel.len()).position(|w| w == nadel)
}

/// Wert eines Parameters in `Content-Disposition` (`name="…"`, `filename="…"`).
fn parameter(kopf: &str, name: &str) -> Option<String> {
    let mut rest = kopf;
    while let Some(i) = rest.find(';') {
        rest = rest[i + 1..].trim_start();
        let Some((k, v)) = rest.split_once('=') else {
            break;
        };
        if k.trim().eq_ignore_ascii_case(name) {
            if let Some(v) = v.strip_prefix('"') {
                let mut out = String::new();
                let mut it = v.chars();
                while let Some(c) = it.next() {
                    match c {
                        '\\' => out.extend(it.next()),
                        '"' => break,
                        c => out.push(c),
                    }
                }
                return Some(out);
            }
            return Some(v.split(';').next().unwrap_or("").trim().to_string());
        }
    }
    None
}

/// Liest ein `multipart/form-data`-Formular und schreibt den Inhalt des ersten
/// Dateifelds `feld` nach `ziel`. Andere Felder werden (begrenzt) übergangen.
/// Ergebnis: (mitgeschickter Dateiname, Größe).
fn multipart_datei(
    r: &mut dyn Read,
    boundary: &str,
    feld: &str,
    ziel: &mut dyn Write,
    max: u64,
) -> Result<(String, u64), UploadFehler> {
    let mut l = Leser {
        r,
        buf: Vec::new(),
        ende: false,
    };
    let start = format!("--{boundary}");
    let trenner = format!("\r\n--{boundary}");
    l.bis(start.as_bytes(), MAX_KOPF)?;
    let mut gefunden: Option<(String, u64)> = None;
    loop {
        // Nach der Grenze: `--` = Ende, sonst Zeilenumbruch und Teil.
        while l.buf.len() < 2 {
            if !l.fuellen()? {
                return Err(UploadFehler::Kaputt);
            }
        }
        if l.buf.starts_with(b"--") {
            break;
        }
        l.bis(b"\r\n", 64)?;
        let kopf = l.bis(b"\r\n\r\n", MAX_KOPF)?;
        let kopf = String::from_utf8_lossy(&kopf).into_owned();
        let disp = kopf
            .split("\r\n")
            .find_map(|z| {
                let (k, v) = z.split_once(':')?;
                k.trim()
                    .eq_ignore_ascii_case("content-disposition")
                    .then(|| v.trim().to_string())
            })
            .unwrap_or_default();
        let name = parameter(&disp, "name").unwrap_or_default();
        let dateiname = parameter(&disp, "filename");
        match dateiname {
            Some(dn) if name == feld && gefunden.is_none() => {
                let n = l.stroemen(trenner.as_bytes(), ziel, max)?;
                gefunden = Some((dn, n));
            }
            _ => {
                l.stroemen(trenner.as_bytes(), &mut io::sink(), MAX_KOPF as u64)?;
            }
        }
    }
    gefunden.ok_or(UploadFehler::KeineDatei)
}

/// Größe lesbar (dezimal, deutsch): `512 Byte`, `12 KB`, `1,4 MB`, `2,1 GB`.
pub fn groesse(n: u64) -> String {
    let f = |wert: f64, einheit: &str| {
        let s = if wert < 10.0 {
            format!("{wert:.1}")
        } else {
            format!("{wert:.0}")
        };
        format!("{} {einheit}", s.replace('.', ","))
    };
    match n {
        0..1000 => format!("{n} Byte"),
        1000..1_000_000 => f(n as f64 / 1e3, "KB"),
        1_000_000..1_000_000_000 => f(n as f64 / 1e6, "MB"),
        _ => f(n as f64 / 1e9, "GB"),
    }
}

/// Pfad zu einer Datei der Ablage (für Tests).
#[cfg(test)]
pub fn pfad(b: &Brett, name: &str) -> PathBuf {
    b.ordner().join(ABLAGE).join(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::Grenzen;

    fn formular(dateiname: &str, inhalt: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(
            b"--XyZ\r\nContent-Disposition: form-data; name=\"vorher\"\r\n\r\nwert\r\n",
        );
        v.extend_from_slice(
            format!("--XyZ\r\nContent-Disposition: form-data; name=\"datei\"; filename=\"{dateiname}\"\r\nContent-Type: text/html\r\n\r\n")
                .as_bytes(),
        );
        v.extend_from_slice(inhalt);
        v.extend_from_slice(b"\r\n--XyZ--\r\n");
        v
    }

    fn brett(g: Grenzen) -> (tempfile::TempDir, Brett) {
        let d = tempfile::tempdir().unwrap();
        let b = Brett::oeffnen(d.path().join("b"), g).unwrap();
        (d, b)
    }

    /// Liest in kleinen Stücken (Grenzen zwischen zwei Lesevorgängen).
    struct Tropfen<'a>(&'a [u8]);
    impl Read for Tropfen<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = buf.len().min(self.0.len()).min(7);
            buf[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }

    #[test]
    fn namen() {
        for (roh, gut) in [
            ("../x", "x"),
            ("..\\..\\boot.ini", "boot.ini"),
            ("C:\\Users\\a\\Bild.jpg", "Bild.jpg"),
            (".htaccess", "htaccess"),
            ("...", "Datei"),
            ("", "Datei"),
            ("a<b>:c?.txt", "a_b__c_.txt"),
            ("  Plan   Mai .pdf. ", "Plan Mai .pdf"),
            ("CON.txt", "_CON.txt"),
            ("com1", "_com1"),
            ("x\u{202E}gpj.exe", "xgpj.exe"),
            ("zeile\nzwei", "zeile_zwei"),
            // Unsichtbares und Leer-Aussehendes: Die Endung bleibt im Blick.
            (
                "Rechnung.pdf\u{3164}\u{3164}\u{2800}\u{3164}.exe",
                "Rechnung.pdf .exe",
            ),
            ("a\u{200B}b\u{FEFF}\u{00AD}.txt", "ab.txt"),
            ("\u{061C}x\u{E0041}.txt", "x.txt"),
            ("\u{3164}.exe", "exe"),
            // Weitere Gerätenamen unter Windows.
            ("CONIN$", "_CONIN$"),
            ("conout$.txt", "_conout$.txt"),
            ("COM\u{00B9}.txt", "_COM\u{00B9}.txt"),
            ("lpt\u{00B3}", "_lpt\u{00B3}"),
            ("COM10.txt", "COM10.txt"),
            ("Computer.txt", "Computer.txt"),
        ] {
            assert_eq!(name_bereinigen(roh), gut, "{roh:?}");
        }
        let lang = format!("{}.tar.gz", "ä".repeat(300));
        let n = name_bereinigen(&lang);
        assert!(n.ends_with(".gz") && n.len() <= MAX_NAME_BYTES && n.chars().count() <= MAX_NAME);
        assert!(
            !gueltiger_name(".hochladen-1.part")
                && !gueltiger_name("a/b")
                && gueltiger_name("a b.txt")
        );
        assert_eq!(
            boundary("multipart/form-data; boundary=\"XyZ\"").as_deref(),
            Some("XyZ")
        );
        assert!(boundary("text/plain; boundary=x").is_none());
        assert_eq!(groesse(999), "999 Byte");
        assert_eq!(groesse(1_450_000), "1,4 MB");
        assert_eq!(groesse(12_345), "12 KB");
    }

    #[test]
    fn hochladen_und_kollisionen() {
        let (_d, b) = brett(Grenzen::default());
        let inhalt = b"<html><script>alert(1)</script>\r\n--Xy nicht die Grenze\r\n";
        let form = formular("../böse.html", inhalt);
        let name = b.hochladen(&mut Tropfen(&form), "XyZ").unwrap();
        assert_eq!(name, "böse.html");
        assert_eq!(fs::read(pfad(&b, &name)).unwrap(), inhalt);
        let name2 = b.hochladen(&mut form.as_slice(), "XyZ").unwrap();
        assert_eq!(name2, "böse (2).html");
        let d = b.dateien();
        assert_eq!(d.len(), 2);
        // Keine Zwischendateien übrig.
        assert_eq!(fs::read_dir(b.ordner().join(ABLAGE)).unwrap().count(), 2);
        b.datei_entfernen(&name).unwrap();
        assert_eq!(b.dateien().len(), 1);
        assert!(matches!(b.datei_oeffnen(&name), Err(Fehler::NichtGefunden)));
        assert!(matches!(
            b.datei_oeffnen("../aushaenge"),
            Err(Fehler::NichtGefunden)
        ));
        // Nur der Name genau wie im Ordner, keine andere Schreibweise.
        assert!(b.datei_oeffnen(&name2).is_ok());
        for anders in [
            "BÖSE (2).HTML".to_string(),
            format!("{name2}."),
            format!("{name2} "),
            format!("C:{name2}"),
            format!("{name2}::$DATA"),
            "NUL".to_string(),
        ] {
            assert!(
                matches!(b.datei_oeffnen(&anders), Err(Fehler::NichtGefunden)),
                "{anders}"
            );
            assert!(matches!(
                b.datei_entfernen(&anders),
                Err(Fehler::NichtGefunden)
            ));
        }
        assert_eq!(b.dateien().len(), 1);
    }

    #[test]
    fn grenzen_beim_empfangen() {
        let g = Grenzen {
            max_datei: 100,
            max_ablage: 150,
            max_dateien: 3,
            ..Grenzen::default()
        };
        let (_d, b) = brett(g);
        let gross = formular("a.bin", &[7u8; 101]);
        assert!(matches!(
            b.hochladen(&mut gross.as_slice(), "XyZ"),
            Err(UploadFehler::ZuGross)
        ));
        let ok = formular("a.bin", &[7u8; 100]);
        b.hochladen(&mut ok.as_slice(), "XyZ").unwrap();
        // Rest 50 Byte: 60 passen nicht mehr in die Ablage.
        let mittel = formular("b.bin", &[7u8; 60]);
        assert!(matches!(
            b.hochladen(&mut mittel.as_slice(), "XyZ"),
            Err(UploadFehler::Voll)
        ));
        assert_eq!(
            fs::read_dir(b.ordner().join(ABLAGE)).unwrap().count(),
            1,
            "keine Reste"
        );
        // Abgebrochen, leer, kaputt
        let klein = formular("c.bin", &[7u8; 10]);
        let halb = &klein[..klein.len() - 12];
        assert!(matches!(
            b.hochladen(&mut &halb[..], "XyZ"),
            Err(UploadFehler::Kaputt)
        ));
        let leer = formular("", b"");
        assert!(matches!(
            b.hochladen(&mut leer.as_slice(), "XyZ"),
            Err(UploadFehler::KeineDatei)
        ));
        assert!(matches!(
            b.hochladen(&mut &b"Unsinn"[..], "XyZ"),
            Err(UploadFehler::Kaputt)
        ));
        assert_eq!(fs::read_dir(b.ordner().join(ABLAGE)).unwrap().count(), 1);
    }
}
