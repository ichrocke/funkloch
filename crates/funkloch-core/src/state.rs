//! `state.json`: Was ist installiert, in welcher Version, welche Quellen gibt es.
//!
//! Die Datei wird immer atomar geschrieben (temporäre Datei → `rename`).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::catalog::LocalizedText;
use crate::error::{Error, Result};
use crate::paths::DataDir;
use crate::platform::GpuChoice;

/// Aktuelle Formatversion von `state.json`.
pub const STATE_FORMAT: u32 = 1;

/// Verhindert, dass zwei Threads gleichzeitig `state.json` lesen-ändern-schreiben.
static STATE_LOCK: Mutex<()> = Mutex::new(());

/// Inhalt von `state.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    /// Formatversion.
    pub format: u32,
    /// Installierte Module nach ID.
    #[serde(default)]
    pub modules: BTreeMap<String, InstalledModule>,
    /// Installierte Pakete nach ID.
    #[serde(default)]
    pub packs: BTreeMap<String, InstalledPack>,
    /// Eingetragene Quellen.
    #[serde(default)]
    pub sources: Vec<Source>,
    /// Einstellungen.
    #[serde(default)]
    pub settings: Settings,
}

impl Default for State {
    fn default() -> Self {
        Self {
            format: STATE_FORMAT,
            modules: BTreeMap::new(),
            packs: BTreeMap::new(),
            sources: Vec::new(),
            settings: Settings::default(),
        }
    }
}

/// Einstellungen des Launchers (in `state.json`). Fehlende Felder – etwa in
/// einer `state.json` einer älteren Version – bekommen die Standardwerte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Beim Start im Hintergrund die Kataloge aus dem Netz laden und nach
    /// einer neuen Launcher-Version schauen.
    #[serde(default = "yes")]
    pub auto_update_check: bool,
    /// Die eingebaute Standardquelle (GitHub Releases) benutzen.
    #[serde(default = "yes")]
    pub default_source: bool,
    /// Aussehen: dem System folgen, hell oder dunkel.
    #[serde(default)]
    pub theme: ThemeChoice,
    /// Freigabe im Heimnetz (Modul `funkloch-freigabe`).
    #[serde(default)]
    pub freigabe: ShareSettings,
    /// Grafikkarte für die KI (Windows/Linux): `auto` nimmt die Vulkan-Variante
    /// von Funkloch KI, wenn der Rechner Vulkan hat, `off` nur den Prozessor.
    /// Die Umgebungsvariable `FUNKLOCH_GRAFIKKARTE` geht vor.
    #[serde(default)]
    pub gpu: GpuChoice,
    /// „Suche über alles“: nicht laufende, suchfähige Programme für die Suche
    /// im Hintergrund starten (ohne Browserfenster). Standard: aus – dann
    /// bietet die Trefferliste „starten und durchsuchen“ an.
    #[serde(default)]
    pub suche_starten: bool,
}

/// Einstellungen der Freigabe im Heimnetz.
///
/// Der Zugangscode steht im Klartext in `state.json` (die Freigabe braucht
/// ihn beim Start). `Debug` gibt ihn nicht aus.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareSettings {
    /// Fester Port (Standard 8080), damit die Adresse auf dem Handy gleich bleibt.
    #[serde(default = "default_share_port")]
    pub port: u16,
    /// Zugangscode; leer oder fehlend = offen für alle im Heimnetz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// Ordner, der zusätzlich nur lesend angeboten wird.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ordner: Option<PathBuf>,
    /// Die Erklärung vor dem ersten Einschalten wurde bestätigt.
    #[serde(default)]
    pub explained: bool,
}

impl ShareSettings {
    /// Der gesetzte Zugangscode (ohne Leerzeichen am Rand), sonst `None`.
    pub fn code(&self) -> Option<&str> {
        self.code
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
    }
}

impl Default for ShareSettings {
    fn default() -> Self {
        Self {
            port: default_share_port(),
            code: None,
            ordner: None,
            explained: false,
        }
    }
}

impl std::fmt::Debug for ShareSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShareSettings")
            .field("port", &self.port)
            .field("code", &self.code().map(|_| "***"))
            .field("ordner", &self.ordner)
            .field("explained", &self.explained)
            .finish()
    }
}

fn default_share_port() -> u16 {
    crate::share::DEFAULT_PORT
}

/// Wahl des Farbmodus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    /// Dem System folgen.
    #[default]
    System,
    /// Immer hell.
    Light,
    /// Immer dunkel.
    Dark,
}

fn yes() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_update_check: true,
            default_source: true,
            theme: ThemeChoice::System,
            freigabe: ShareSettings::default(),
            gpu: GpuChoice::Auto,
            suche_starten: false,
        }
    }
}

/// Ein installiertes Modul.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledModule {
    /// Modul-ID.
    pub id: String,
    /// Installierte Version.
    pub version: String,
    /// Anzeigename (aus dem Katalog).
    #[serde(default)]
    pub name: LocalizedText,
    /// Plattform-Kennung des installierten Programms.
    pub platform: String,
    /// Programmname aus `module.toml` (ohne `.exe`).
    pub executable: String,
    /// Dateitypen, die das Modul verarbeitet.
    #[serde(default)]
    pub accepts_packs: Vec<String>,
    /// Aus `module.toml`: Braucht das Modul ein Inhaltspaket? (Standard: ja.)
    #[serde(default = "yes")]
    pub needs_packs: bool,
    /// Aus `module.toml`: Bekommt das Modul einen Datenordner (`--daten`)?
    #[serde(default)]
    pub data_dir: bool,
    /// Zeitpunkt der Installation (Sekunden seit 1970, UTC).
    #[serde(default)]
    pub installed_at: u64,
}

/// Ein installiertes Inhaltspaket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledPack {
    /// Paket-ID.
    pub id: String,
    /// Installierte Version.
    pub version: String,
    /// Zugehöriges Modul.
    pub module: String,
    /// Anzeigename.
    #[serde(default)]
    pub name: LocalizedText,
    /// Dateinamen im Paketordner.
    #[serde(default)]
    pub files: Vec<String>,
    /// Sprache des Inhalts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Lizenz.
    pub license: String,
    /// Herkunft.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Namensnennung.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribution: Option<String>,
    /// Zeitpunkt der Installation (Sekunden seit 1970, UTC).
    #[serde(default)]
    pub installed_at: u64,
}

/// Eine Katalogquelle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Source {
    /// Lokaler Ordner (z. B. USB-Stick) mit `catalog.json` und `catalog.json.sig`.
    LocalFolder {
        /// Pfad des Ordners.
        path: PathBuf,
    },
    /// Katalog-Adresse im Netz (`https://…/catalog.json`).
    Url {
        /// Adresse von `catalog.json`.
        url: String,
    },
}

impl State {
    /// Lädt `state.json`. Fehlt die Datei, gibt es einen leeren Zustand.
    /// Ist sie beschädigt, wird ein Fehler gemeldet (und nichts überschrieben).
    pub fn load(data: &DataDir) -> Result<Self> {
        let path = data.state_file();
        match std::fs::read(&path) {
            Ok(bytes) => {
                let state: State =
                    serde_json::from_slice(&bytes).map_err(|e| Error::StateInvalid {
                        detail: e.to_string(),
                    })?;
                if state.format > STATE_FORMAT {
                    return Err(Error::StateInvalid {
                        detail: format!("unknown format {}", state.format),
                    });
                }
                Ok(state)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
            Err(e) => Err(Error::io(&path, e)),
        }
    }

    /// Speichert `state.json` atomar.
    pub fn save(&self, data: &DataDir) -> Result<()> {
        let json = serde_json::to_vec_pretty(self).map_err(|e| Error::StateInvalid {
            detail: e.to_string(),
        })?;
        write_atomic(&data.state_file(), &json)
    }

    /// Lesen → ändern → atomar speichern, gegen parallele Zugriffe im selben
    /// Prozess abgesichert. Liefert den neuen Zustand.
    pub fn update<F>(data: &DataDir, change: F) -> Result<State>
    where
        F: FnOnce(&mut State),
    {
        let _guard = STATE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let mut state = State::load(data)?;
        change(&mut state);
        state.save(data)?;
        Ok(state)
    }
}

/// Schreibt eine Datei atomar: erst `<name>.tmp`, dann auf die Platte
/// zwingen, dann umbenennen.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    {
        let mut f = std::fs::File::create(&tmp).map_err(|e| Error::io(&tmp, e))?;
        f.write_all(bytes).map_err(|e| Error::io(&tmp, e))?;
        f.sync_all().map_err(|e| Error::io(&tmp, e))?;
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Error::io(path, e)
    })
}

/// Aktuelle Zeit in Sekunden seit 1970.
pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_state_is_empty_and_roundtrips() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path()).unwrap();
        assert_eq!(State::load(&data).unwrap(), State::default());
        let s = State::update(&data, |s| {
            s.sources.push(Source::LocalFolder {
                path: PathBuf::from("/media/stick"),
            })
        })
        .unwrap();
        assert_eq!(State::load(&data).unwrap(), s);
        assert!(!data.root().join("state.json.tmp").exists());
    }

    #[test]
    fn old_state_without_settings_gets_defaults() {
        let s: State = serde_json::from_str(r#"{"format":1,"sources":[]}"#).unwrap();
        assert!(s.settings.auto_update_check);
        assert!(s.settings.default_source);
        let s: State =
            serde_json::from_str(r#"{"format":1,"settings":{"auto_update_check":false}}"#).unwrap();
        assert!(!s.settings.auto_update_check);
        assert!(s.settings.default_source);
    }

    #[test]
    fn gpu_setting_default_load_and_save() {
        // Alte state.json ohne das Feld: Standard „auto“.
        let s: State = serde_json::from_str(r#"{"format":1,"settings":{"theme":"dark"}}"#).unwrap();
        assert_eq!(s.settings.gpu, GpuChoice::Auto);
        let s: State = serde_json::from_str(r#"{"format":1,"settings":{"gpu":"off"}}"#).unwrap();
        assert_eq!(s.settings.gpu, GpuChoice::Off);
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path()).unwrap();
        State::update(&data, |s| s.settings.gpu = GpuChoice::Off).unwrap();
        assert_eq!(State::load(&data).unwrap().settings.gpu, GpuChoice::Off);
    }

    #[test]
    fn share_settings_default_load_and_save() {
        // Alte state.json ohne Freigabe-Felder lädt weiter.
        let s: State = serde_json::from_str(r#"{"format":1,"settings":{"theme":"dark"}}"#).unwrap();
        assert_eq!(s.settings.freigabe, ShareSettings::default());
        assert_eq!(s.settings.freigabe.port, 8080);
        assert_eq!(s.settings.freigabe.code(), None);
        // Teilweise gesetzt.
        let s: State =
            serde_json::from_str(r#"{"format":1,"settings":{"freigabe":{"code":"abc"}}}"#).unwrap();
        assert_eq!(s.settings.freigabe.port, 8080);
        assert_eq!(s.settings.freigabe.code(), Some("abc"));
        // Speichern und wieder laden.
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path()).unwrap();
        let saved = State::update(&data, |s| {
            s.settings.freigabe = ShareSettings {
                port: 9123,
                code: Some("geheim".into()),
                ordner: Some(PathBuf::from("/srv/x")),
                explained: true,
            }
        })
        .unwrap();
        assert_eq!(State::load(&data).unwrap(), saved);
        // Debug verrät den Code nicht.
        let dbg = format!("{:?}", saved.settings);
        assert!(!dbg.contains("geheim"), "{dbg}");
    }

    #[test]
    fn corrupt_state_is_an_error_and_not_overwritten() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path()).unwrap();
        std::fs::write(data.state_file(), b"{kaputt").unwrap();
        assert!(matches!(
            State::load(&data),
            Err(Error::StateInvalid { .. })
        ));
        assert!(State::update(&data, |_| {}).is_err());
        assert_eq!(std::fs::read(data.state_file()).unwrap(), b"{kaputt");
    }
}
