//! Eigene Daten sichern und wiederherstellen (`docs/sicherung.md`).
//!
//! Eigene Daten sind alles unter `<datenverzeichnis>/moduldaten/` (je Modul ein
//! Unterordner: Notizen, Vorsorge, eigene Orte der Karte, Brett-Aushänge, ein
//! künftiger Tresor …) und die unkritischen Einstellungen des Launchers.
//! Programme und Inhaltspakete gehören nicht dazu – sie lassen sich neu laden.
//! Bewusst nicht gesichert werden:
//!
//! - der Zugangscode der Freigabe (ein Geheimnis; die Sicherung ist
//!   unverschlüsselt und landet oft auf einem Stick),
//! - der zusätzlich freigegebene Ordner der Freigabe (ein Pfad dieses Rechners),
//! - Katalogquellen (oft Pfade dieses Rechners, z. B. eines Sticks),
//! - Zwischenspeicher, die ein Modul selbst neu baut ([`AUSGELASSEN`]).
//!
//! Eine Sicherung ist **eine** ZIP-Datei:
//!
//! ```text
//! funkloch-sicherung.toml        Kopf: Format, Zeitpunkt, Launcher, Module, Einstellungen
//! moduldaten/<modul>/…           die Dateien, Ordner auch leer
//! ```
//!
//! Wiederherstellen ([`wiederherstellen`]) prüft erst das ganze Archiv (nur
//! erlaubte Namen, keine Links, Grenzen gegen ZIP-Bomben), legt den jetzigen
//! Stand als `sicherungen/vor-wiederherstellung-<zeit>.zip` ab (höchstens
//! [`VORHER_BEHALTEN`] solche Kopien), entpackt in einen Ordner neben
//! `moduldaten/` und tauscht dann je Modul den Ordner per Umbenennen aus.
//! Module, die nicht in der Sicherung stehen, bleiben unberührt.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::names::validate_id;
use crate::paths::{available_space, DataDir};
use crate::platform::GpuChoice;
use crate::state::{Settings, ThemeChoice};

/// Formatversion, die dieser Launcher schreibt und lesen kann.
pub const FORMAT: u32 = 1;

/// Name der Kopfdatei im Archiv.
pub const KOPF_DATEI: &str = "funkloch-sicherung.toml";

/// Ordner der eigenen Daten im Datenverzeichnis und im Archiv.
pub const DATEN_ORDNER: &str = "moduldaten";

/// Ordner im Datenverzeichnis für die Kopien vor dem Wiederherstellen.
pub const SICHERUNGEN_ORDNER: &str = "sicherungen";

/// Anfang der Dateinamen der Kopien vor dem Wiederherstellen.
pub const VORHER_PRAEFIX: &str = "vor-wiederherstellung-";

/// So viele Kopien vor dem Wiederherstellen bleiben liegen (die neuesten).
pub const VORHER_BEHALTEN: usize = 3;

/// Höchstens so viele Einträge im Archiv. Notizen, Listen und Aushänge sind
/// wenige hundert bis tausend Dateien; 100 000 lässt viel Luft und hält ein
/// Archiv mit Millionen leerer Einträge (Speicher, Zeit) ab.
pub const MAX_EINTRAEGE: usize = 100_000;

/// Höchstens so viele Bytes entpackt. Eigene Daten sind meist wenige MB; ein
/// Tresor mit Scans kann einige GB werden. 16 GiB lassen dafür Luft. Zusätzlich
/// muss alles auf das Laufwerk passen, und es wird beim Entpacken nachgezählt –
/// ein Eintrag darf nie mehr liefern, als er angibt.
pub const MAX_BYTES: u64 = 16 << 30;

/// Höchstgröße der Kopfdatei.
const MAX_KOPF: u64 = 1 << 20;

/// Zwischenspeicher, die nicht in die Sicherung gehören (Modul, Ordner darin):
/// Das Orts- und Straßenverzeichnis der Karte baut sich aus dem Kartenpaket neu,
/// die entpackten Sprachmodelle des Übersetzers aus seinen Sprachpaketen.
pub const AUSGELASSEN: &[(&str, &str)] = &[
    ("funkloch-karte", "orte"),
    ("funkloch-uebersetzer", "modelle"),
];

/// Kopfdatei `funkloch-sicherung.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kopf {
    /// Formatversion ([`FORMAT`]).
    pub format: u32,
    /// Zeitpunkt der Sicherung (Sekunden seit 1970, UTC).
    pub erstellt: u64,
    /// Derselbe Zeitpunkt in Ortszeit des sichernden Rechners, lesbar
    /// (`2026-12-02 14:30`).
    #[serde(default)]
    pub erstellt_ortszeit: String,
    /// Version des Launchers, der gesichert hat.
    #[serde(default)]
    pub launcher: String,
    /// Gesicherte Module.
    #[serde(default, rename = "modul")]
    pub module: Vec<ModulInhalt>,
    /// Einstellungen des Launchers (ohne Geheimnisse und Pfade).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub einstellungen: Option<Einstellungen>,
}

/// Ein Modul in der Sicherung.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModulInhalt {
    /// Modul-ID (Name des Ordners unter `moduldaten/`).
    pub id: String,
    /// Anzahl Dateien.
    pub dateien: u64,
    /// Summe der Dateigrößen in Bytes.
    pub bytes: u64,
}

/// Gesicherte Einstellungen. Alle Felder sind optional: Was fehlt, bleibt beim
/// Wiederherstellen, wie es ist.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Einstellungen {
    /// Beim Start nach Neuem sehen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_update_check: Option<bool>,
    /// Eingebaute Standardquelle benutzen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_source: Option<bool>,
    /// Aussehen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<ThemeChoice>,
    /// Grafikkarte für die KI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu: Option<GpuChoice>,
    /// Port der Freigabe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freigabe_port: Option<u16>,
    /// Für die Suche Programme im Hintergrund starten.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suche_starten: Option<bool>,
}

impl Einstellungen {
    /// Das Unkritische aus den Einstellungen – **ohne** Zugangscode, Ordner und
    /// die Bestätigung der Freigabe-Erklärung.
    pub fn aus(settings: &Settings) -> Self {
        Self {
            auto_update_check: Some(settings.auto_update_check),
            default_source: Some(settings.default_source),
            theme: Some(settings.theme),
            gpu: Some(settings.gpu),
            freigabe_port: Some(settings.freigabe.port),
            suche_starten: Some(settings.suche_starten),
        }
    }

    /// Überträgt die gesicherten Werte; Zugangscode und Ordner bleiben.
    pub fn anwenden(&self, settings: &mut Settings) {
        if let Some(v) = self.auto_update_check {
            settings.auto_update_check = v;
        }
        if let Some(v) = self.default_source {
            settings.default_source = v;
        }
        if let Some(v) = self.theme {
            settings.theme = v;
        }
        if let Some(v) = self.gpu {
            settings.gpu = v;
        }
        if let Some(v) = self.freigabe_port.filter(|p| *p != 0) {
            settings.freigabe.port = v;
        }
        if let Some(v) = self.suche_starten {
            settings.suche_starten = v;
        }
    }
}

/// Ergebnis von [`sichern`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bericht {
    /// Geschriebene ZIP-Datei.
    pub pfad: PathBuf,
    /// Gesicherte Module.
    pub module: Vec<ModulInhalt>,
    /// Nicht gesicherte Einträge (Links, Sonderdateien, nicht darstellbare
    /// Namen), relativ zu `moduldaten/`.
    pub uebersprungen: Vec<String>,
}

impl Bericht {
    /// Anzahl gesicherter Dateien.
    pub fn dateien(&self) -> u64 {
        self.module.iter().map(|m| m.dateien).sum()
    }
}

/// Was in einer Sicherung steckt (nach vollständiger Prüfung).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zusammenfassung {
    /// Kopfdatei.
    pub kopf: Kopf,
    /// Module laut Archivinhalt (nicht laut Kopf), nach ID sortiert.
    pub module: Vec<ModulInhalt>,
}

impl Zusammenfassung {
    /// Anzahl Dateien.
    pub fn dateien(&self) -> u64 {
        self.module.iter().map(|m| m.dateien).sum()
    }

    /// Summe der Dateigrößen.
    pub fn bytes(&self) -> u64 {
        self.module.iter().map(|m| m.bytes).sum()
    }
}

/// Ergebnis von [`wiederherstellen`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wiederhergestellt {
    /// Kopie des Stands davor (`None`: es gab keine eigenen Daten).
    pub vorher: Option<PathBuf>,
    /// Ersetzte Module.
    pub module: Vec<String>,
    /// Einstellungen aus der Sicherung; der Aufrufer überträgt sie mit
    /// [`Einstellungen::anwenden`] in `state.json`.
    pub einstellungen: Option<Einstellungen>,
}

// ---------------------------------------------------------------------------
// Zeit

/// Datum und Uhrzeit (Ortszeit).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zeit {
    /// Jahr.
    pub jahr: i64,
    /// Monat 1–12.
    pub monat: u32,
    /// Tag 1–31.
    pub tag: u32,
    /// Stunde 0–23.
    pub stunde: u32,
    /// Minute 0–59.
    pub minute: u32,
    /// Sekunde 0–59.
    pub sekunde: u32,
}

impl Zeit {
    /// Zeitpunkt (Sekunden seit 1970, UTC) in Ortszeit dieses Rechners.
    pub fn ortszeit(unix: u64) -> Self {
        let unix = i64::try_from(unix).unwrap_or(i64::MAX / 2);
        Self::utc_plus(unix, ortszeit_versatz(unix))
    }

    /// Zeitpunkt mit festem Versatz zu UTC (Sekunden).
    pub fn utc_plus(unix: i64, versatz: i64) -> Self {
        let t = unix + versatz;
        let tage = t.div_euclid(86_400);
        let rest = t.rem_euclid(86_400) as u32;
        // Nach Howard Hinnant, „civil_from_days“.
        let z = tage + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let tag = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let monat = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let jahr = yoe + era * 400 + i64::from(monat <= 2);
        Self {
            jahr,
            monat,
            tag,
            stunde: rest / 3600,
            minute: rest / 60 % 60,
            sekunde: rest % 60,
        }
    }

    /// `2026-12-02 14:30` (für Kopf und Oberfläche).
    pub fn lesbar(&self) -> String {
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            self.jahr, self.monat, self.tag, self.stunde, self.minute
        )
    }

    /// `02.12.2026, 14:30 Uhr` (deutsche Schreibweise für die Oberfläche).
    pub fn deutsch(&self) -> String {
        format!(
            "{:02}.{:02}.{:04}, {:02}:{:02} Uhr",
            self.tag, self.monat, self.jahr, self.stunde, self.minute
        )
    }

    /// Zeitstempel im ZIP (DOS-Zeit, 1980–2107; sonst 1980).
    fn zip(&self) -> zip::DateTime {
        let jahr = u16::try_from(self.jahr).unwrap_or(0);
        zip::DateTime::from_date_and_time(
            jahr,
            self.monat as u8,
            self.tag as u8,
            self.stunde as u8,
            self.minute as u8,
            self.sekunde as u8,
        )
        .unwrap_or_default()
    }
}

/// Name einer Sicherung: `funkloch-sicherung-JJJJ-MM-TT-HHMM.zip`.
pub fn dateiname(zeit: &Zeit) -> String {
    format!(
        "funkloch-sicherung-{:04}-{:02}-{:02}-{:02}{:02}.zip",
        zeit.jahr, zeit.monat, zeit.tag, zeit.stunde, zeit.minute
    )
}

/// Name der Kopie vor dem Wiederherstellen (mit Sekunden, sortierbar).
fn vorher_dateiname(zeit: &Zeit) -> String {
    format!(
        "{VORHER_PRAEFIX}{:04}-{:02}-{:02}-{:02}{:02}{:02}.zip",
        zeit.jahr, zeit.monat, zeit.tag, zeit.stunde, zeit.minute, zeit.sekunde
    )
}

/// Versatz der Ortszeit zu UTC in Sekunden (Sommerzeit eingerechnet);
/// 0, wenn er sich nicht ermitteln lässt.
#[cfg(unix)]
fn ortszeit_versatz(unix: i64) -> i64 {
    let t = unix as libc::time_t;
    // SAFETY: `tm` ist ein reiner Datenpuffer (alle Bitmuster gültig);
    // `localtime_r` ist threadsicher und schreibt nur in ihn.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return 0;
        }
        // `c_long`: auf 32-Bit-Systemen `i32`.
        #[allow(clippy::useless_conversion)]
        i64::from(tm.tm_gmtoff)
    }
}

#[cfg(windows)]
fn ortszeit_versatz(_unix: i64) -> i64 {
    #[repr(C)]
    struct SystemTime {
        felder: [u16; 8],
    }
    #[repr(C)]
    struct TimeZoneInformation {
        bias: i32,
        standard_name: [u16; 32],
        standard_date: SystemTime,
        standard_bias: i32,
        daylight_name: [u16; 32],
        daylight_date: SystemTime,
        daylight_bias: i32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetTimeZoneInformation(info: *mut TimeZoneInformation) -> u32;
    }
    // SAFETY: Die Struktur entspricht TIME_ZONE_INFORMATION (nur Zahlen,
    // alle Bitmuster gültig); die Funktion schreibt nur in sie.
    let (art, info) = unsafe {
        let mut info: TimeZoneInformation = std::mem::zeroed();
        let art = GetTimeZoneInformation(&mut info);
        (art, info)
    };
    // UTC = Ortszeit + Bias (Minuten).
    let bias = match art {
        1 => info.bias + info.standard_bias,
        2 => info.bias + info.daylight_bias,
        0 => info.bias,
        _ => return 0,
    };
    -i64::from(bias) * 60
}

#[cfg(not(any(unix, windows)))]
fn ortszeit_versatz(_unix: i64) -> i64 {
    0
}

// ---------------------------------------------------------------------------
// Sichern

/// Fehler „keine gültige Sicherung“.
fn ungueltig(detail: impl ToString) -> Error {
    Error::BackupInvalid {
        detail: detail.to_string(),
    }
}

/// Eine Datei oder ein Ordner, der ins Archiv kommt.
struct Eintrag {
    /// Name im Archiv ohne `moduldaten/` (Ordner enden mit `/`).
    name: String,
    /// Pfad auf der Platte (`None` bei Ordnern).
    datei: Option<PathBuf>,
}

/// Sammelt die Einträge unter `moduldaten/`, sortiert. Links und Sonderdateien
/// werden nicht verfolgt, sondern als übersprungen gemeldet.
fn sammeln(daten: &Path) -> Result<(Vec<Eintrag>, Vec<String>)> {
    let mut eintraege = Vec::new();
    let mut uebersprungen = Vec::new();
    let mut module: Vec<_> = match std::fs::read_dir(daten) {
        Ok(rd) => rd.flatten().map(|e| e.path()).collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok((eintraege, uebersprungen))
        }
        Err(e) => return Err(Error::io(daten, e)),
    };
    module.sort();
    for pfad in module {
        let name = pfad.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let ist_ordner = std::fs::symlink_metadata(&pfad).is_ok_and(|m| m.is_dir());
        if !ist_ordner || validate_id(name).is_err() {
            uebersprungen.push(
                pfad.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into(),
            );
            continue;
        }
        let name = name.to_string();
        eintraege.push(Eintrag {
            name: format!("{name}/"),
            datei: None,
        });
        sammeln_in(&pfad, &name, &name, &mut eintraege, &mut uebersprungen)?;
    }
    Ok((eintraege, uebersprungen))
}

fn sammeln_in(
    ordner: &Path,
    modul: &str,
    praefix: &str,
    eintraege: &mut Vec<Eintrag>,
    uebersprungen: &mut Vec<String>,
) -> Result<()> {
    let mut kinder: Vec<_> = std::fs::read_dir(ordner)
        .map_err(|e| Error::io(ordner, e))?
        .flatten()
        .map(|e| e.path())
        .collect();
    kinder.sort();
    for pfad in kinder {
        let roh = pfad.file_name().unwrap_or_default();
        let anzeige = format!("{praefix}/{}", roh.to_string_lossy());
        let Some(name) = roh.to_str().filter(|n| name_teil_ok(n)) else {
            uebersprungen.push(anzeige);
            continue;
        };
        let rel = format!("{praefix}/{name}");
        if praefix == modul && AUSGELASSEN.contains(&(modul, name)) {
            continue;
        }
        let meta = std::fs::symlink_metadata(&pfad).map_err(|e| Error::io(&pfad, e))?;
        if meta.is_dir() {
            eintraege.push(Eintrag {
                name: format!("{rel}/"),
                datei: None,
            });
            sammeln_in(&pfad, modul, &rel, eintraege, uebersprungen)?;
        } else if meta.is_file() {
            eintraege.push(Eintrag {
                name: rel,
                datei: Some(pfad),
            });
        } else {
            uebersprungen.push(anzeige);
        }
    }
    Ok(())
}

/// Schreibt eine Sicherung aller eigenen Daten nach `ziel` (Ordner). Der
/// Dateiname ist [`dateiname`]; gibt es ihn schon, kommt `-2`, `-3` … dazu.
/// Geschrieben wird erst `<name>.part`, dann umbenannt.
pub fn sichern(
    data: &DataDir,
    settings: &Settings,
    launcher: &str,
    ziel: &Path,
    jetzt: u64,
) -> Result<Bericht> {
    let zeit = Zeit::ortszeit(jetzt);
    let basis = dateiname(&zeit);
    let stamm = basis.trim_end_matches(".zip");
    let mut pfad = ziel.join(&basis);
    let mut n = 2;
    while pfad.exists() {
        pfad = ziel.join(format!("{stamm}-{n}.zip"));
        n += 1;
    }
    let (module, uebersprungen) = schreiben(
        data,
        Some(Einstellungen::aus(settings)),
        launcher,
        &pfad,
        jetzt,
    )?;
    Ok(Bericht {
        pfad,
        module,
        uebersprungen,
    })
}

/// Schreibt das Archiv nach `pfad` (über `<pfad>.part`).
fn schreiben(
    data: &DataDir,
    einstellungen: Option<Einstellungen>,
    launcher: &str,
    pfad: &Path,
    jetzt: u64,
) -> Result<(Vec<ModulInhalt>, Vec<String>)> {
    let zeit = Zeit::ortszeit(jetzt);
    let daten = data.root().join(DATEN_ORDNER);
    let (eintraege, uebersprungen) = sammeln(&daten)?;
    let mut part_name = pfad.file_name().unwrap_or_default().to_os_string();
    part_name.push(".part");
    let part = pfad.with_file_name(part_name);
    let ergebnis = (|| {
        let f = File::create(&part).map_err(|e| Error::io(&part, e))?;
        let mut zip = zip::ZipWriter::new(BufWriter::new(f));
        let zip_err = |e: zip::result::ZipError| match e {
            zip::result::ZipError::Io(io) => Error::io(&part, io),
            other => ungueltig(other),
        };
        let basis = zip::write::SimpleFileOptions::default()
            .last_modified_time(zeit.zip())
            .unix_permissions(0o644);
        let mut zaehler: BTreeMap<String, ModulInhalt> = BTreeMap::new();
        for e in &eintraege {
            let modul = e.name.split('/').next().unwrap_or_default().to_string();
            let inhalt = zaehler.entry(modul.clone()).or_insert(ModulInhalt {
                id: modul,
                dateien: 0,
                bytes: 0,
            });
            let name = format!("{DATEN_ORDNER}/{}", e.name);
            match &e.datei {
                None => zip
                    .add_directory(name, basis.unix_permissions(0o755))
                    .map_err(zip_err)?,
                Some(datei) => {
                    let mut quelle = File::open(datei).map_err(|e| Error::io(datei, e))?;
                    let groesse = quelle.metadata().map(|m| m.len()).unwrap_or(0);
                    let optionen = basis
                        .compression_method(zip::CompressionMethod::Deflated)
                        .large_file(groesse >= u64::from(u32::MAX) / 2);
                    zip.start_file(name, optionen).map_err(zip_err)?;
                    let n =
                        std::io::copy(&mut quelle, &mut zip).map_err(|e| Error::io(datei, e))?;
                    inhalt.dateien += 1;
                    inhalt.bytes += n;
                }
            }
        }
        let module: Vec<ModulInhalt> = zaehler.into_values().collect();
        let kopf = Kopf {
            format: FORMAT,
            erstellt: jetzt,
            erstellt_ortszeit: zeit.lesbar(),
            launcher: launcher.to_string(),
            module: module.clone(),
            einstellungen,
        };
        let text = toml::to_string(&kopf).map_err(ungueltig)?;
        zip.start_file(
            KOPF_DATEI,
            basis.compression_method(zip::CompressionMethod::Deflated),
        )
        .map_err(zip_err)?;
        zip.write_all(text.as_bytes())
            .map_err(|e| Error::io(&part, e))?;
        let mut w = zip.finish().map_err(zip_err)?;
        w.flush().map_err(|e| Error::io(&part, e))?;
        let f = w
            .into_inner()
            .map_err(|e| Error::io(&part, e.into_error()))?;
        f.sync_all().map_err(|e| Error::io(&part, e))?;
        Ok(module)
    })();
    let module = match ergebnis {
        Ok(m) => m,
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
    };
    std::fs::rename(&part, pfad).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        Error::io(pfad, e)
    })?;
    Ok((module, uebersprungen))
}

// ---------------------------------------------------------------------------
// Prüfen

/// Ist ein Teil eines Pfads (zwischen `/`) unbedenklich? Kein leerer Name,
/// kein `.`/`..`, keine Trenner, kein `:` (Laufwerke, alternative
/// Datenströme unter Windows), keine Steuerzeichen.
fn name_teil_ok(teil: &str) -> bool {
    !teil.is_empty()
        && teil != "."
        && teil != ".."
        && !teil
            .chars()
            .any(|c| matches!(c, '/' | '\\' | ':') || c.is_control())
}

/// Prüft einen Namen im Archiv und liefert (Modul-ID, relativer Pfad unter
/// `moduldaten/`, ist Ordner). `None` für die Kopfdatei.
fn eintrag_pruefen(name: &str) -> Result<Option<(String, String, bool)>> {
    if name == KOPF_DATEI {
        return Ok(None);
    }
    let rest = name
        .strip_prefix(DATEN_ORDNER)
        .and_then(|r| r.strip_prefix('/'))
        .ok_or_else(|| ungueltig(format!("entry outside of {DATEN_ORDNER}/: {name}")))?;
    let (rest, ordner) = match rest.strip_suffix('/') {
        Some(r) => (r, true),
        None => (rest, false),
    };
    if rest.is_empty() {
        // `moduldaten/` selbst
        return Ok(Some((String::new(), String::new(), true)));
    }
    if !rest.split('/').all(name_teil_ok) {
        return Err(ungueltig(format!("unsafe entry name: {name}")));
    }
    let modul = rest.split('/').next().unwrap_or_default();
    validate_id(modul).map_err(|_| ungueltig(format!("invalid module folder: {name}")))?;
    if !ordner && !rest.contains('/') {
        return Err(ungueltig(format!(
            "file directly in {DATEN_ORDNER}/: {name}"
        )));
    }
    Ok(Some((modul.to_string(), rest.to_string(), ordner)))
}

fn zip_lesefehler(e: zip::result::ZipError, pfad: &Path) -> Error {
    match e {
        zip::result::ZipError::Io(io) => Error::io(pfad, io),
        other => ungueltig(other),
    }
}

fn oeffnen(pfad: &Path) -> Result<zip::ZipArchive<BufReader<File>>> {
    let f = File::open(pfad).map_err(|e| Error::io(pfad, e))?;
    zip::ZipArchive::new(BufReader::new(f)).map_err(|e| match e {
        zip::result::ZipError::Io(io) if io.kind() != std::io::ErrorKind::UnexpectedEof => {
            Error::io(pfad, io)
        }
        other => ungueltig(format!("not a ZIP file: {other}")),
    })
}

/// Liest und prüft eine Sicherung vollständig, ohne etwas zu verändern.
pub fn pruefen(pfad: &Path) -> Result<Zusammenfassung> {
    let mut zip = oeffnen(pfad)?;
    pruefen_archiv(&mut zip, pfad)
}

fn pruefen_archiv(
    zip: &mut zip::ZipArchive<BufReader<File>>,
    pfad: &Path,
) -> Result<Zusammenfassung> {
    if zip.len() > MAX_EINTRAEGE {
        return Err(Error::BackupTooLarge {
            limit_files: MAX_EINTRAEGE as u64,
            limit_bytes: MAX_BYTES,
        });
    }
    let kopf = {
        let mut datei = zip
            .by_name(KOPF_DATEI)
            .map_err(|_| ungueltig(format!("{KOPF_DATEI} is missing")))?;
        if datei.size() > MAX_KOPF {
            return Err(ungueltig("header too large"));
        }
        let mut text = String::new();
        (&mut datei)
            .take(MAX_KOPF)
            .read_to_string(&mut text)
            .map_err(|e| ungueltig(format!("header unreadable: {e}")))?;
        kopf_lesen(&text)?
    };
    let mut module: BTreeMap<String, ModulInhalt> = BTreeMap::new();
    let mut summe = 0u64;
    for i in 0..zip.len() {
        let datei = zip.by_index_raw(i).map_err(|e| zip_lesefehler(e, pfad))?;
        let name = datei
            .name()
            .map_err(|e| ungueltig(format!("entry name unreadable: {e}")))?
            .into_owned();
        if datei.is_symlink() {
            return Err(ungueltig(format!("symbolic link: {name}")));
        }
        if datei.encrypted() {
            return Err(ungueltig(format!("encrypted entry: {name}")));
        }
        let Some((modul, _, ordner)) = eintrag_pruefen(&name)? else {
            continue;
        };
        if datei.is_dir() != ordner {
            return Err(ungueltig(format!("entry type mismatch: {name}")));
        }
        if modul.is_empty() {
            continue;
        }
        let inhalt = module.entry(modul.clone()).or_insert(ModulInhalt {
            id: modul,
            dateien: 0,
            bytes: 0,
        });
        if !ordner {
            inhalt.dateien += 1;
            inhalt.bytes = inhalt.bytes.saturating_add(datei.size());
            summe = summe.saturating_add(datei.size());
            if summe > MAX_BYTES {
                return Err(Error::BackupTooLarge {
                    limit_files: MAX_EINTRAEGE as u64,
                    limit_bytes: MAX_BYTES,
                });
            }
        }
    }
    Ok(Zusammenfassung {
        kopf,
        module: module.into_values().collect(),
    })
}

/// Liest die Kopfdatei; eine neuere Formatversion wird eigens gemeldet.
fn kopf_lesen(text: &str) -> Result<Kopf> {
    #[derive(Deserialize)]
    struct NurFormat {
        format: u32,
    }
    let f: NurFormat =
        toml::from_str(text).map_err(|e| ungueltig(format!("header invalid: {e}")))?;
    if f.format > FORMAT {
        return Err(Error::BackupTooNew {
            found: f.format,
            supported: FORMAT,
        });
    }
    if f.format == 0 {
        return Err(ungueltig("header format 0"));
    }
    toml::from_str(text).map_err(|e| ungueltig(format!("header invalid: {e}")))
}

// ---------------------------------------------------------------------------
// Wiederherstellen

/// Stellt eine Sicherung wieder her:
///
/// 1. Archiv vollständig prüfen ([`pruefen`]) und Platz prüfen – bei einem
///    Fehler ist nichts verändert.
/// 2. Den jetzigen Stand als `sicherungen/vor-wiederherstellung-<zeit>.zip`
///    ablegen (nur, wenn es eigene Daten gibt) und ältere solche Kopien bis
///    auf [`VORHER_BEHALTEN`] löschen.
/// 3. In `moduldaten-neu-<zeit>/` neben `moduldaten/` entpacken (nachgezählt:
///    kein Eintrag liefert mehr als angegeben, keine doppelten Namen).
/// 4. Je Modul der Sicherung den alten Ordner beiseite und den neuen an seine
///    Stelle umbenennen; misslingt das, wird zurückgetauscht.
///
/// Module, die nicht in der Sicherung stehen, bleiben unberührt. Laufende
/// Module muss der Aufrufer vorher beenden.
pub fn wiederherstellen(
    data: &DataDir,
    pfad: &Path,
    launcher: &str,
    jetzt: u64,
) -> Result<Wiederhergestellt> {
    let mut zip = oeffnen(pfad)?;
    let inhalt = pruefen_archiv(&mut zip, pfad)?;
    let root = data.root();
    if let Some(frei) = available_space(root) {
        if inhalt.bytes() > frei {
            return Err(Error::NotEnoughSpace {
                needed: inhalt.bytes(),
                free: frei,
            });
        }
    }
    let vorher = vorher_sichern(data, launcher, jetzt)?;

    let zeit = Zeit::ortszeit(jetzt);
    let stempel = format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        zeit.jahr, zeit.monat, zeit.tag, zeit.stunde, zeit.minute, zeit.sekunde
    );
    let neu = root.join(format!("{DATEN_ORDNER}-neu-{stempel}"));
    let alt = root.join(format!("{DATEN_ORDNER}-alt-{stempel}"));
    let _ = std::fs::remove_dir_all(&neu);
    std::fs::create_dir_all(&neu).map_err(|e| Error::io(&neu, e))?;
    if let Err(e) = entpacken(&mut zip, pfad, &neu) {
        let _ = std::fs::remove_dir_all(&neu);
        return Err(e);
    }
    let ids: Vec<String> = inhalt.module.iter().map(|m| m.id.clone()).collect();
    let ergebnis = tauschen(&root.join(DATEN_ORDNER), &neu, &alt, &ids);
    let _ = std::fs::remove_dir_all(&neu);
    ergebnis?;
    let _ = std::fs::remove_dir_all(&alt);
    Ok(Wiederhergestellt {
        vorher,
        module: ids,
        einstellungen: inhalt.kopf.einstellungen,
    })
}

/// Legt den jetzigen Stand in `sicherungen/` ab und räumt alte Kopien auf.
fn vorher_sichern(data: &DataDir, launcher: &str, jetzt: u64) -> Result<Option<PathBuf>> {
    let daten = data.root().join(DATEN_ORDNER);
    let leer = std::fs::read_dir(&daten).map_or(true, |mut rd| rd.next().is_none());
    if leer {
        return Ok(None);
    }
    let ordner = data.root().join(SICHERUNGEN_ORDNER);
    std::fs::create_dir_all(&ordner).map_err(|e| Error::io(&ordner, e))?;
    let zeit = Zeit::ortszeit(jetzt);
    let mut pfad = ordner.join(vorher_dateiname(&zeit));
    let mut n = 2;
    while pfad.exists() {
        let name = vorher_dateiname(&zeit);
        pfad = ordner.join(format!("{}-{n}.zip", name.trim_end_matches(".zip")));
        n += 1;
    }
    schreiben(data, None, launcher, &pfad, jetzt)?;
    vorher_aufraeumen(&ordner, VORHER_BEHALTEN);
    Ok(Some(pfad))
}

/// Kopien vor dem Wiederherstellen, älteste zuerst.
pub fn vorher_kopien(data: &DataDir) -> Vec<PathBuf> {
    kopien_in(&data.root().join(SICHERUNGEN_ORDNER))
}

fn kopien_in(ordner: &Path) -> Vec<PathBuf> {
    let mut v: Vec<(std::time::SystemTime, String, PathBuf)> = std::fs::read_dir(ordner)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_str()?.to_string();
                    let ok = name.starts_with(VORHER_PRAEFIX)
                        && name.ends_with(".zip")
                        && e.file_type().is_ok_and(|t| t.is_file());
                    let zeit = e.metadata().and_then(|m| m.modified()).ok()?;
                    ok.then(|| (zeit, name, e.path()))
                })
                .collect()
        })
        .unwrap_or_default();
    // Der Name trägt die Zeit; bei gleichem Namen-Präfix entscheidet die Änderungszeit.
    v.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    v.into_iter().map(|(_, _, p)| p).collect()
}

fn vorher_aufraeumen(ordner: &Path, behalten: usize) {
    let kopien = kopien_in(ordner);
    let zu_viel = kopien.len().saturating_sub(behalten);
    for p in &kopien[..zu_viel] {
        let _ = std::fs::remove_file(p);
    }
}

/// Entpackt alle Einträge unter `moduldaten/` nach `ziel`.
fn entpacken(zip: &mut zip::ZipArchive<BufReader<File>>, pfad: &Path, ziel: &Path) -> Result<()> {
    let mut summe = 0u64;
    for i in 0..zip.len() {
        let mut datei = zip.by_index(i).map_err(|e| zip_lesefehler(e, pfad))?;
        let name = datei
            .name()
            .map_err(|e| ungueltig(format!("entry name unreadable: {e}")))?
            .into_owned();
        // Schon in `pruefen_archiv` geprüft; hier noch einmal, weil sicher.
        if datei.is_symlink() {
            return Err(ungueltig(format!("symbolic link: {name}")));
        }
        let Some((modul, rel, ordner)) = eintrag_pruefen(&name)? else {
            continue;
        };
        if modul.is_empty() {
            continue;
        }
        let mut aus = ziel.to_path_buf();
        aus.extend(rel.split('/'));
        if ordner {
            std::fs::create_dir_all(&aus).map_err(|e| Error::io(&aus, e))?;
            continue;
        }
        if let Some(eltern) = aus.parent() {
            std::fs::create_dir_all(eltern).map_err(|e| Error::io(eltern, e))?;
        }
        // `create_new`: ein doppelter Name (auch nur in Groß-/Kleinschreibung
        // auf entsprechenden Dateisystemen) ist ein Fehler, kein Überschreiben.
        let out = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&aus)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    ungueltig(format!("duplicate entry: {name}"))
                } else {
                    Error::io(&aus, e)
                }
            })?;
        let angegeben = datei.size();
        let mut w = BufWriter::new(out);
        let n = std::io::copy(&mut (&mut datei).take(angegeben.saturating_add(1)), &mut w)
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::InvalidData | std::io::ErrorKind::UnexpectedEof => {
                    ungueltig(format!("{name}: {e}"))
                }
                _ => Error::io(&aus, e),
            })?;
        if n != angegeben {
            return Err(ungueltig(format!(
                "{name}: size {n} does not match the stated {angegeben}"
            )));
        }
        summe = summe.saturating_add(n);
        if summe > MAX_BYTES {
            return Err(Error::BackupTooLarge {
                limit_files: MAX_EINTRAEGE as u64,
                limit_bytes: MAX_BYTES,
            });
        }
        let f = w
            .into_inner()
            .map_err(|e| Error::io(&aus, e.into_error()))?;
        f.sync_all().map_err(|e| Error::io(&aus, e))?;
    }
    Ok(())
}

/// Tauscht je Modul `daten/<id>` gegen `neu/<id>`; der alte Ordner wandert
/// nach `alt/<id>`. Bei einem Fehler wird alles Getauschte zurückgetauscht.
fn tauschen(daten: &Path, neu: &Path, alt: &Path, ids: &[String]) -> Result<()> {
    std::fs::create_dir_all(daten).map_err(|e| Error::io(daten, e))?;
    std::fs::create_dir_all(alt).map_err(|e| Error::io(alt, e))?;
    // (id, alter Ordner beiseitegelegt)
    let mut erledigt: Vec<(&str, bool)> = Vec::new();
    let mut fehler = None;
    for id in ids {
        let ziel = daten.join(id);
        let quelle = neu.join(id);
        let beiseite = alt.join(id);
        let hatte = std::fs::symlink_metadata(&ziel).is_ok();
        if hatte {
            if let Err(e) = std::fs::rename(&ziel, &beiseite) {
                fehler = Some(Error::io(&ziel, e));
                break;
            }
        }
        if let Err(e) = std::fs::rename(&quelle, &ziel) {
            if hatte {
                let _ = std::fs::rename(&beiseite, &ziel);
            }
            fehler = Some(Error::io(&ziel, e));
            break;
        }
        erledigt.push((id, hatte));
    }
    let Some(fehler) = fehler else {
        return Ok(());
    };
    for (id, hatte) in erledigt.into_iter().rev() {
        let ziel = daten.join(id);
        let _ = std::fs::rename(&ziel, neu.join(id));
        if hatte {
            let _ = std::fs::rename(alt.join(id), &ziel);
        }
    }
    Err(fehler)
}

#[cfg(test)]
mod tests {
    use super::*;

    const JETZT: u64 = 1_796_220_000; // 2026-12-02, 14:00 UTC

    fn daten() -> (tempfile::TempDir, DataDir) {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDir::open(tmp.path().join("daten")).unwrap();
        (tmp, d)
    }

    fn schreib(p: &Path, inhalt: &[u8]) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, inhalt).unwrap();
    }

    fn md(d: &DataDir) -> PathBuf {
        d.root().join(DATEN_ORDNER)
    }

    /// Alle Dateien und Ordner unter `p` mit Inhalt (Ordner: `None`).
    fn baum(p: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
        fn rein(basis: &Path, p: &Path, out: &mut BTreeMap<String, Option<Vec<u8>>>) {
            for e in std::fs::read_dir(p).unwrap().flatten() {
                let rel = e
                    .path()
                    .strip_prefix(basis)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"); // Windows: gleiche Schlüssel wie unter Unix
                if e.file_type().unwrap().is_dir() {
                    out.insert(rel, None);
                    rein(basis, &e.path(), out);
                } else {
                    out.insert(rel, Some(std::fs::read(e.path()).unwrap()));
                }
            }
        }
        let mut out = BTreeMap::new();
        if p.exists() {
            rein(p, p, &mut out);
        }
        out
    }

    /// Archiv mit beliebigen Einträgen bauen (für böse Archive).
    fn archiv(
        pfad: &Path,
        kopf: Option<&str>,
        bau: impl FnOnce(&mut zip::ZipWriter<File>, zip::write::SimpleFileOptions),
    ) {
        let mut z = zip::ZipWriter::new(File::create(pfad).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        if let Some(k) = kopf {
            z.start_file(KOPF_DATEI, o).unwrap();
            z.write_all(k.as_bytes()).unwrap();
        }
        bau(&mut z, o);
        z.finish().unwrap();
    }

    const KOPF: &str = "format = 1\nerstellt = 1\n";

    #[test]
    fn rundlauf_bytegleich() {
        let (tmp, d) = daten();
        let m = md(&d);
        schreib(
            &m.join("funkloch-notizen/Einkaufsliste für Oma.md"),
            b"Mehl\n",
        );
        schreib(
            &m.join("funkloch-notizen/papierkorb/Äpfel & Öl – süß.md"),
            "ß".as_bytes(),
        );
        std::fs::create_dir_all(m.join("funkloch-notizen/leerer Ordner")).unwrap();
        std::fs::create_dir_all(m.join("funkloch-brett")).unwrap();
        // Große Datei (über dem Puffer von BufWriter/copy, nicht komprimierbar).
        let gross: Vec<u8> = (0..3_000_000u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect();
        schreib(&m.join("funkloch-vorsorge/gross.bin"), &gross);
        // Zwischenspeicher der Karte bleibt draußen, eigene Orte nicht.
        schreib(&m.join("funkloch-karte/orte/x.orte"), b"cache");
        schreib(&m.join("funkloch-karte/eigene-orte.geojson"), b"{}");
        // Datei direkt in moduldaten/ und Ordner mit ungültigem Namen: übersprungen.
        schreib(&m.join("lose.txt"), b"x");
        schreib(&m.join("Fremd/x"), b"x");

        let mut settings = Settings {
            theme: ThemeChoice::Dark,
            suche_starten: true,
            ..Settings::default()
        };
        settings.freigabe.code = Some("geheim".into());
        settings.freigabe.port = 8099;
        let ziel = tmp.path().join("stick");
        std::fs::create_dir_all(&ziel).unwrap();
        let b = sichern(&d, &settings, "0.3.6", &ziel, JETZT).unwrap();
        assert!(b
            .pfad
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("funkloch-sicherung-2026-12-0"));
        assert!(b.uebersprungen.contains(&"lose.txt".to_string()));
        assert!(b.uebersprungen.contains(&"Fremd".to_string()));
        assert_eq!(b.dateien(), 4);
        assert!(!std::fs::read_dir(&ziel)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with(".part")));
        // Kein Geheimnis im Archiv.
        let roh = std::fs::read(&b.pfad).unwrap();
        assert!(!roh.windows(6).any(|w| w == b"geheim"));

        // Zweite Sicherung in derselben Minute bekommt einen anderen Namen.
        let b2 = sichern(&d, &settings, "0.3.6", &ziel, JETZT).unwrap();
        assert_ne!(b.pfad, b2.pfad);
        assert!(b2.pfad.to_string_lossy().ends_with("-2.zip"));

        let z = pruefen(&b.pfad).unwrap();
        assert_eq!(z.kopf.format, FORMAT);
        assert_eq!(z.kopf.launcher, "0.3.6");
        assert_eq!(z.dateien(), 4);
        let ids: Vec<_> = z.module.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "funkloch-brett",
                "funkloch-karte",
                "funkloch-notizen",
                "funkloch-vorsorge"
            ]
        );

        let erwartet = {
            let mut b = baum(&m);
            b.retain(|k, _| {
                !k.starts_with("funkloch-karte/orte") && k != "lose.txt" && !k.starts_with("Fremd")
            });
            b
        };
        // Alles verändern, dann wiederherstellen.
        std::fs::remove_dir_all(m.join("funkloch-notizen")).unwrap();
        schreib(&m.join("funkloch-vorsorge/gross.bin"), b"anders");
        schreib(&m.join("funkloch-vorsorge/neu.txt"), b"neu");
        schreib(&m.join("funkloch-tresor/blob"), b"bleibt");

        let mut s2 = Settings::default();
        s2.freigabe.code = Some("anderer".into());
        let w = wiederherstellen(&d, &b.pfad, "0.3.6", JETZT + 60).unwrap();
        assert_eq!(w.module.len(), 4);
        let e = w.einstellungen.unwrap();
        e.anwenden(&mut s2);
        assert_eq!(s2.theme, ThemeChoice::Dark);
        assert!(s2.suche_starten);
        assert_eq!(s2.freigabe.port, 8099);
        assert_eq!(s2.freigabe.code.as_deref(), Some("anderer"));

        let mut jetzt = baum(&m);
        // Modul, das nicht in der Sicherung steht, bleibt.
        assert_eq!(jetzt.remove("funkloch-tresor"), Some(None));
        assert_eq!(
            jetzt.remove("funkloch-tresor/blob"),
            Some(Some(b"bleibt".to_vec()))
        );
        jetzt.retain(|k, _| k != "lose.txt" && !k.starts_with("Fremd"));
        assert_eq!(jetzt, erwartet);
        // Keine Reste der Zwischenordner.
        let reste: Vec<_> = std::fs::read_dir(d.root())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("moduldaten-"))
            .collect();
        assert!(reste.is_empty());

        // Die Kopie davor enthält den veränderten Stand.
        let vorher = w.vorher.unwrap();
        let zv = pruefen(&vorher).unwrap();
        assert!(zv.kopf.einstellungen.is_none());
        assert!(zv.module.iter().any(|m| m.id == "funkloch-tresor"));
        assert!(!zv.module.iter().any(|m| m.id == "funkloch-notizen"));
    }

    #[test]
    fn vorher_kopien_hoechstens_drei() {
        let (tmp, d) = daten();
        schreib(&md(&d).join("funkloch-notizen/a.md"), b"a");
        let ziel = tmp.path();
        let b = sichern(&d, &Settings::default(), "1", ziel, JETZT).unwrap();
        for i in 0..5 {
            wiederherstellen(&d, &b.pfad, "1", JETZT + 1 + i).unwrap();
        }
        let k = vorher_kopien(&d);
        assert_eq!(k.len(), VORHER_BEHALTEN);
        let namen: Vec<_> = k
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        // Die neuesten bleiben (Sekunden 03, 04, 05 nach JETZT).
        assert!(namen.iter().all(|n| n.starts_with(VORHER_PRAEFIX)));
        let mut sortiert = namen.clone();
        sortiert.sort();
        assert_eq!(namen, sortiert);
        assert!(namen[0] > vorher_dateiname(&Zeit::ortszeit(JETZT + 2)));
        // Fremde Dateien im Ordner bleiben.
        schreib(&d.root().join(SICHERUNGEN_ORDNER).join("eigene.zip"), b"x");
        wiederherstellen(&d, &b.pfad, "1", JETZT + 10).unwrap();
        assert!(d
            .root()
            .join(SICHERUNGEN_ORDNER)
            .join("eigene.zip")
            .exists());
        assert_eq!(vorher_kopien(&d).len(), VORHER_BEHALTEN);
    }

    #[test]
    fn ohne_eigene_daten_keine_kopie() {
        let (tmp, d) = daten();
        let pfad = tmp.path().join("s.zip");
        archiv(&pfad, Some(KOPF), |z, o| {
            z.start_file("moduldaten/funkloch-notizen/a.md", o).unwrap();
            z.write_all(b"a").unwrap();
        });
        let w = wiederherstellen(&d, &pfad, "1", JETZT).unwrap();
        assert!(w.vorher.is_none());
        assert_eq!(
            std::fs::read(md(&d).join("funkloch-notizen/a.md")).unwrap(),
            b"a"
        );
    }

    /// Ein böses Archiv wird abgelehnt, und nichts ist verändert.
    fn abgelehnt(
        kopf: Option<&str>,
        bau: impl FnOnce(&mut zip::ZipWriter<File>, zip::write::SimpleFileOptions),
    ) -> Error {
        let (tmp, d) = daten();
        schreib(&md(&d).join("funkloch-notizen/a.md"), b"original");
        let vorher = baum(d.root());
        let pfad = tmp.path().join("boese.zip");
        archiv(&pfad, kopf, bau);
        let e = wiederherstellen(&d, &pfad, "1", JETZT).unwrap_err();
        assert_eq!(baum(d.root()), vorher, "verändert bei {e}");
        assert!(!tmp.path().join("pwned").exists());
        e
    }

    fn ist_ungueltig(e: &Error) -> bool {
        matches!(e, Error::BackupInvalid { .. })
    }

    #[test]
    fn boese_pfade_werden_abgelehnt() {
        for name in [
            "moduldaten/funkloch-notizen/../../../pwned",
            "moduldaten/../pwned",
            "../pwned",
            "/tmp/pwned",
            "moduldaten//etc/pwned",
            "moduldaten/funkloch-notizen/./a",
            "moduldaten/funkloch-notizen\\..\\..\\pwned",
            "moduldaten/funkloch-notizen/C:pwned",
            "moduldaten/funkloch-notizen/a:stream",
            "state.json",
            "moduldaten/Gross/a",
            "moduldaten/lose.txt",
            "anderes/funkloch-notizen/a",
        ] {
            let e = abgelehnt(Some(KOPF), |z, o| {
                z.start_file(name, o).unwrap();
                z.write_all(b"x").unwrap();
            });
            assert!(ist_ungueltig(&e), "{name}: {e}");
        }
    }

    #[test]
    fn symlink_wird_abgelehnt() {
        let e = abgelehnt(Some(KOPF), |z, o| {
            z.add_symlink("moduldaten/funkloch-notizen/link", "/etc/passwd", o)
                .unwrap();
        });
        assert!(ist_ungueltig(&e), "{e}");
    }

    #[test]
    fn falsches_format_und_neuere_version() {
        let e = abgelehnt(None, |z, o| {
            z.start_file("moduldaten/funkloch-notizen/a", o).unwrap();
        });
        assert!(ist_ungueltig(&e));
        let e = abgelehnt(Some("das ist kein toml ["), |_, _| {});
        assert!(ist_ungueltig(&e));
        let e = abgelehnt(Some("format = 2\nerstellt = 1\n"), |_, _| {});
        assert!(
            matches!(
                e,
                Error::BackupTooNew {
                    found: 2,
                    supported: 1
                }
            ),
            "{e}"
        );
        assert_eq!(e.key(), "error-backup-too-new");

        // Gar kein ZIP.
        let (tmp, d) = daten();
        let p = tmp.path().join("kaputt.zip");
        std::fs::write(&p, b"PK\x03\x04 kaputt und kein Archiv").unwrap();
        assert!(ist_ungueltig(&pruefen(&p).unwrap_err()));
        std::fs::write(&p, b"").unwrap();
        assert!(ist_ungueltig(&pruefen(&p).unwrap_err()));
        let e = wiederherstellen(&d, &p, "1", JETZT).unwrap_err();
        assert_eq!(e.key(), "error-backup-invalid");
    }

    #[test]
    fn zu_gross_wird_abgelehnt() {
        // Zu viele Einträge.
        let e = abgelehnt(Some(KOPF), |z, o| {
            for i in 0..=MAX_EINTRAEGE {
                z.add_directory(format!("moduldaten/funkloch-notizen/{i}/"), o)
                    .unwrap();
            }
        });
        assert!(matches!(e, Error::BackupTooLarge { .. }), "{e}");
        assert_eq!(e.key(), "error-backup-too-large");
    }

    #[test]
    fn falsche_groessenangabe_wird_erkannt() {
        // Ein Eintrag, der mehr liefert, als er angibt (ZIP-Bombe mit
        // geschönter Größe): Größe im Archiv nachträglich verkleinern.
        let (tmp, d) = daten();
        schreib(&md(&d).join("funkloch-notizen/a.md"), b"original");
        let p = tmp.path().join("bombe.zip");
        archiv(&p, Some(KOPF), |z, o| {
            z.start_file(
                "moduldaten/funkloch-notizen/b.bin",
                o.compression_method(zip::CompressionMethod::Deflated),
            )
            .unwrap();
            z.write_all(&[7u8; 1000]).unwrap();
        });
        let mut roh = std::fs::read(&p).unwrap();
        // Größe 1000 (0x03E8) im lokalen und zentralen Kopf auf 10 setzen.
        let mut ersetzt = 0;
        for i in 0..roh.len().saturating_sub(4) {
            if roh[i..i + 4] == [0xE8, 0x03, 0, 0] {
                roh[i..i + 4].copy_from_slice(&[10, 0, 0, 0]);
                ersetzt += 1;
            }
        }
        assert!(ersetzt >= 2);
        std::fs::write(&p, &roh).unwrap();
        let vorher = baum(&md(&d));
        let e = wiederherstellen(&d, &p, "1", JETZT).unwrap_err();
        assert!(ist_ungueltig(&e), "{e}");
        assert_eq!(baum(&md(&d)), vorher);
        assert!(!d
            .root()
            .read_dir()
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with("moduldaten-")));
    }

    #[test]
    fn doppelte_eintraege_werden_abgelehnt() {
        let (tmp, d) = daten();
        let p = tmp.path().join("doppelt.zip");
        // Der ZIP-Schreiber lässt keine doppelten Namen zu – Groß/Klein schon.
        archiv(&p, Some(KOPF), |z, o| {
            z.start_file("moduldaten/funkloch-notizen/a", o).unwrap();
            z.start_file("moduldaten/funkloch-notizen/A", o).unwrap();
        });
        // Auf Dateisystemen ohne Unterscheidung von Groß/Klein ein Fehler,
        // sonst zwei Dateien – in beiden Fällen kein stilles Überschreiben.
        match wiederherstellen(&d, &p, "1", JETZT) {
            Ok(_) => assert!(md(&d).join("funkloch-notizen/A").exists()),
            Err(e) => assert!(ist_ungueltig(&e), "{e}"),
        }
    }

    #[test]
    fn zeit_und_namen() {
        let z = Zeit::utc_plus(1_796_220_000, 3600);
        assert_eq!(
            (z.jahr, z.monat, z.tag, z.stunde, z.minute),
            (2026, 12, 2, 15, 0)
        );
        assert_eq!(dateiname(&z), "funkloch-sicherung-2026-12-02-1500.zip");
        assert_eq!(
            vorher_dateiname(&z),
            "vor-wiederherstellung-2026-12-02-150000.zip"
        );
        let z = Zeit::utc_plus(0, 0);
        assert_eq!(z.lesbar(), "1970-01-01 00:00");
        let z = Zeit::utc_plus(951_782_400, 0); // 2000-02-29
        assert_eq!((z.jahr, z.monat, z.tag), (2000, 2, 29));
        assert_eq!(z.deutsch(), "29.02.2000, 00:00 Uhr");
        assert_eq!(Zeit::ortszeit(JETZT).jahr, 2026);
    }
}
