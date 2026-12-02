//! Typisierte Fehler des Kerns.
//!
//! Der Kern enthält bewusst **keine** deutschen (oder anderen) Oberflächentexte.
//! Jeder Fehler liefert einen Übersetzungsschlüssel ([`Error::key`]) und
//! Argumente ([`Error::args`]); die Oberfläche schlägt den Text in der
//! Sprachdatei (`i18n/*.ftl`) nach. Die `Display`-Ausgabe ist nur für
//! Entwickler-Logs gedacht.

use std::io;
use std::path::{Path, PathBuf};

/// Ergebnis-Typ des Kerns.
pub type Result<T> = std::result::Result<T, Error>;

/// Alle Fehler, die der Kern melden kann.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Ein-/Ausgabefehler an einer bestimmten Datei oder einem Ordner.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Betroffener Pfad.
        path: PathBuf,
        /// Ursprünglicher Fehler.
        source: io::Error,
    },
    /// Es konnte kein Datenverzeichnis ermittelt werden.
    #[error("no data directory could be determined")]
    DataDirUnavailable,
    /// `catalog.json` ist kein gültiger Katalog.
    #[error("catalog is invalid: {detail}")]
    CatalogInvalid {
        /// Technische Einzelheiten.
        detail: String,
    },
    /// Der Katalog nutzt eine neuere Schema-Version, als dieser Launcher kennt.
    #[error("catalog schema {found} is not supported (supported: {supported})")]
    CatalogSchemaUnsupported {
        /// Gefundene Version.
        found: u32,
        /// Unterstützte Version.
        supported: u32,
    },
    /// Die Signaturdatei fehlt.
    #[error("signature file missing: {path}")]
    SignatureMissing {
        /// Erwarteter Pfad der Signaturdatei.
        path: PathBuf,
    },
    /// Die Signaturdatei hat ein unbekanntes Format.
    #[error("signature file has an invalid format")]
    SignatureMalformed,
    /// Die Signatur passt nicht (Katalog verändert oder falscher Schlüssel).
    #[error("signature does not match any trusted key")]
    SignatureInvalid,
    /// Ein Schlüssel konnte nicht gelesen werden.
    #[error("key is invalid: {detail}")]
    KeyInvalid {
        /// Technische Einzelheiten.
        detail: String,
    },
    /// Eine Adresse im Katalog ist ungültig.
    #[error("invalid URL: {url}")]
    UrlInvalid {
        /// Die Adresse.
        url: String,
    },
    /// Die Adresse nutzt ein nicht unterstütztes Schema (z. B. `ftp:`).
    #[error("unsupported URL scheme: {url}")]
    UrlUnsupported {
        /// Die Adresse.
        url: String,
    },
    /// Download aus dem Internet ist (noch) nicht möglich.
    #[error("remote downloads are not supported yet: {url}")]
    RemoteNotSupported {
        /// Die Adresse.
        url: String,
    },
    /// Für die eigene Plattform gibt es kein Programm im Katalog.
    #[error("module {module} has no build for platform {platform}")]
    NoBuildForPlatform {
        /// Modul-ID.
        module: String,
        /// Eigene Plattform.
        platform: String,
    },
    /// Das Modul verlangt einen neueren Launcher.
    #[error("module {module} needs launcher {required} or newer")]
    LauncherTooOld {
        /// Modul-ID.
        module: String,
        /// Mindestens benötigte Version.
        required: String,
    },
    /// Die Datei hat nicht die erwartete Größe.
    #[error("size mismatch for {file}: expected {expected}, got {actual}")]
    SizeMismatch {
        /// Dateiname.
        file: String,
        /// Erwartete Größe in Bytes.
        expected: u64,
        /// Tatsächliche Größe in Bytes.
        actual: u64,
    },
    /// Die SHA-256-Prüfsumme stimmt nicht.
    #[error("SHA-256 mismatch for {file}")]
    HashMismatch {
        /// Dateiname.
        file: String,
    },
    /// Unbekanntes Archivformat.
    #[error("unsupported archive format: {file}")]
    ArchiveUnsupported {
        /// Dateiname.
        file: String,
    },
    /// Archiv ist beschädigt oder enthält unzulässige Einträge.
    #[error("archive is invalid: {detail}")]
    ArchiveInvalid {
        /// Technische Einzelheiten.
        detail: String,
    },
    /// Im Modul fehlt `module.toml`.
    #[error("module.toml is missing")]
    ManifestMissing,
    /// `module.toml` ist ungültig.
    #[error("module.toml is invalid: {detail}")]
    ManifestInvalid {
        /// Technische Einzelheiten.
        detail: String,
    },
    /// `module.toml` passt nicht zum Katalogeintrag.
    #[error("module.toml field {field}: expected {expected}, found {found}")]
    ManifestMismatch {
        /// Feldname.
        field: String,
        /// Erwarteter Wert (aus dem Katalog).
        expected: String,
        /// Gefundener Wert (aus `module.toml`).
        found: String,
    },
    /// Das Programm des Moduls fehlt im Archiv.
    #[error("executable {name} is missing")]
    ExecutableMissing {
        /// Dateiname des Programms.
        name: String,
    },
    /// Eine ID, Version oder ein Dateiname ist unzulässig.
    #[error("invalid name: {value}")]
    InvalidName {
        /// Der unzulässige Wert.
        value: String,
    },
    /// `state.json` ist beschädigt.
    #[error("state.json is invalid: {detail}")]
    StateInvalid {
        /// Technische Einzelheiten.
        detail: String,
    },
    /// Etwas ist nicht installiert.
    #[error("{id} is not installed")]
    NotInstalled {
        /// ID des Moduls oder Pakets.
        id: String,
    },
    /// Der Vorgang wurde abgebrochen.
    #[error("cancelled")]
    Cancelled,
    /// Keine Verbindung (Name nicht auflösbar, Verbindung abgelehnt, Zeitlimit …).
    #[error("offline: {url}: {detail}")]
    Offline {
        /// Angefragte Adresse.
        url: String,
        /// Technische Einzelheiten.
        detail: String,
    },
    /// Sonstiger Netzwerkfehler (TLS, Protokoll, zu viele Weiterleitungen …).
    #[error("network error: {url}: {detail}")]
    Network {
        /// Angefragte Adresse.
        url: String,
        /// Technische Einzelheiten.
        detail: String,
    },
    /// Der Server hat mit einem Fehlerstatus geantwortet.
    #[error("HTTP status {status} for {url}")]
    HttpStatus {
        /// Angefragte Adresse.
        url: String,
        /// HTTP-Statuscode.
        status: u16,
    },
    /// Unverschlüsselte Adresse (nur `https://` ist erlaubt).
    #[error("insecure URL (https required): {url}")]
    UrlInsecure {
        /// Die Adresse.
        url: String,
    },
    /// Die Antwort ist größer als erlaubt.
    #[error("response too large: {url} (limit {limit} bytes)")]
    TooLarge {
        /// Angefragte Adresse.
        url: String,
        /// Erlaubte Größe in Bytes.
        limit: u64,
    },
    /// Die angebotene Launcher-Version ist nicht neuer als die laufende.
    #[error("version {offered} is not newer than {current}")]
    NotNewer {
        /// Laufende Version.
        current: String,
        /// Angebotene Version.
        offered: String,
    },
    /// In den Programmordner darf nicht geschrieben werden.
    #[error("program folder is not writable: {path}")]
    ProgramDirNotWritable {
        /// Ordner.
        path: PathBuf,
    },
    /// macOS hat das Programm an einen schreibgeschützten Ort verschoben
    /// (App Translocation), weil es noch nicht in „Programme“ liegt.
    #[error("program runs from a translocated location: {path}")]
    AppTranslocated {
        /// Pfad, unter dem das Programm läuft.
        path: PathBuf,
    },
    /// Das neue Programm ließ sich zur Probe nicht starten.
    #[error("new program failed its start test: {detail}")]
    UpdateTestFailed {
        /// Technische Einzelheiten.
        detail: String,
    },
    /// Ein Modul ließ sich nicht starten (Programm fehlt, keine Rechte …).
    #[error("module {module} could not be started: {detail}")]
    ModuleStartFailed {
        /// Modul-ID.
        module: String,
        /// Technische Einzelheiten.
        detail: String,
    },
    /// Ein Modul hat sich nicht rechtzeitig mit seiner `ready`-Zeile gemeldet.
    #[error("module {module} did not report ready within {seconds} s; output: {log}")]
    ModuleNotReady {
        /// Modul-ID.
        module: String,
        /// Zeitlimit in Sekunden.
        seconds: u64,
        /// Letzte Zeilen der Fehlerausgabe.
        log: String,
    },
    /// Ein Modul hat sich beendet, bevor es bereit war.
    #[error("module {module} exited ({status}) before it was ready; output: {log}")]
    ModuleExited {
        /// Modul-ID.
        module: String,
        /// Exit-Status als Text.
        status: String,
        /// Letzte Zeilen der Fehlerausgabe.
        log: String,
    },
    /// Die Datei liegt nicht im Spiegel des USB-Sticks, und aus dem Netz ließ
    /// sie sich nicht laden (keine Verbindung).
    #[error("{file} is not on the stick and could not be downloaded: {detail}")]
    NotOnStick {
        /// Dateiname.
        file: String,
        /// Technische Einzelheiten (Netzfehler); nur fürs Protokoll, nicht für die Oberfläche.
        detail: String,
        /// Genauer Grund, wenn auf dem Stick Teile der Datei fehlen.
        problem: StickProblem,
    },
    /// Auf dem Ziel ist nicht genug Platz frei.
    #[error("not enough space: {needed} bytes needed, {free} bytes free")]
    NotEnoughSpace {
        /// Benötigte Bytes.
        needed: u64,
        /// Freie Bytes.
        free: u64,
    },
    /// Die Datei ist zu groß für das Dateisystem des Ziels (FAT32: höchstens 4 GiB − 1 Byte).
    #[error("{file} is too large for a FAT file system")]
    TooLargeForFat {
        /// Dateiname.
        file: String,
    },
    /// Eine Datei soll in Teilen auf einen FAT-Stick und muss dafür erst ganz
    /// auf diesen Rechner geladen werden – dort ist aber nicht genug Platz.
    #[error(
        "not enough space for {file} on this computer: {needed} bytes needed, {free} bytes free"
    )]
    NoSpaceForSplit {
        /// Dateiname.
        file: String,
        /// Benötigte Bytes (ohne schon geladenen Anfang).
        needed: u64,
        /// Freie Bytes.
        free: u64,
    },
    /// Im Zielordner liegt eine `catalog.json`, die kein Funkloch-Katalog ist.
    #[error("{path} contains a catalog.json that is not a Funkloch catalog")]
    StickTargetForeign {
        /// Zielordner.
        path: PathBuf,
    },
    /// Ein Modul oder Paket steht nicht im Katalog.
    #[error("{id} is not in the catalog")]
    NotInCatalog {
        /// ID.
        id: String,
    },
    /// Die Datei ist keine (gültige) Funkloch-Sicherung oder enthält
    /// unzulässige Einträge.
    #[error("backup is invalid: {detail}")]
    BackupInvalid {
        /// Technische Einzelheiten.
        detail: String,
    },
    /// Die Sicherung stammt von einem neueren Launcher.
    #[error("backup format {found} is not supported (supported: {supported})")]
    BackupTooNew {
        /// Gefundene Formatversion.
        found: u32,
        /// Unterstützte Formatversion.
        supported: u32,
    },
    /// Die Sicherung überschreitet die Grenzen (Anzahl Einträge oder Größe).
    #[error("backup exceeds the limits ({limit_files} entries, {limit_bytes} bytes)")]
    BackupTooLarge {
        /// Höchstzahl Einträge.
        limit_files: u64,
        /// Höchstgröße entpackt in Bytes.
        limit_bytes: u64,
    },
}

/// Warum eine aufgeteilte Datei nicht vollständig auf dem Stick liegt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StickProblem {
    /// Kein bekannter Grund auf dem Stick (nur: aus dem Netz nicht ladbar).
    Unknown,
    /// Ein Teil fehlt; trägt den Teilnamen (`datei.001`).
    MissingPart(String),
    /// Es liegt ein überzähliger Teil dort; trägt den Teilnamen.
    ExtraPart(String),
}

impl Error {
    /// Alle Übersetzungsschlüssel, die [`Error::key`] liefern kann.
    /// Wird in Tests genutzt, um die Sprachdateien auf Vollständigkeit zu prüfen.
    pub const ALL_KEYS: &'static [&'static str] = &[
        "error-io",
        "error-file-not-found",
        "error-permission-denied",
        "error-disk-full",
        "error-data-dir-unavailable",
        "error-catalog-invalid",
        "error-catalog-schema-unsupported",
        "error-signature-missing",
        "error-signature-malformed",
        "error-signature-invalid",
        "error-key-invalid",
        "error-url-invalid",
        "error-url-unsupported",
        "error-remote-not-supported",
        "error-no-build-for-platform",
        "error-launcher-too-old",
        "error-size-mismatch",
        "error-hash-mismatch",
        "error-archive-unsupported",
        "error-archive-invalid",
        "error-manifest-missing",
        "error-manifest-invalid",
        "error-manifest-mismatch",
        "error-executable-missing",
        "error-invalid-name",
        "error-state-invalid",
        "error-not-installed",
        "error-cancelled",
        "error-offline",
        "error-network",
        "error-http-status",
        "error-http-not-found",
        "error-url-insecure",
        "error-too-large",
        "error-not-newer",
        "error-program-dir-not-writable",
        "error-app-translocated",
        "error-update-test-failed",
        "error-module-start-failed",
        "error-module-not-ready",
        "error-module-exited",
        "error-not-on-stick",
        "error-not-on-stick-missing-part",
        "error-not-on-stick-extra-part",
        "error-not-enough-space",
        "error-too-large-for-fat",
        "error-stick-target-foreign",
        "error-not-in-catalog",
        "error-backup-invalid",
        "error-backup-too-new",
        "error-backup-too-large",
    ];

    /// Hilfsfunktion: I/O-Fehler mit Pfad versehen.
    pub fn io(path: impl AsRef<Path>, source: io::Error) -> Self {
        Error::Io {
            path: path.as_ref().to_path_buf(),
            source,
        }
    }

    /// Liegt es nur daran, dass gerade keine Verbindung besteht?
    /// (Dann zeigt die Oberfläche still „offline“ statt einer Fehlermeldung.)
    pub fn is_offline(&self) -> bool {
        matches!(self, Error::Offline { .. })
    }

    /// Übersetzungsschlüssel (Fluent-Nachrichten-ID) für diesen Fehler.
    pub fn key(&self) -> &'static str {
        match self {
            Error::Io { source, .. } => match source.kind() {
                io::ErrorKind::NotFound => "error-file-not-found",
                io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
                    "error-permission-denied"
                }
                io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => "error-disk-full",
                _ => "error-io",
            },
            Error::DataDirUnavailable => "error-data-dir-unavailable",
            Error::CatalogInvalid { .. } => "error-catalog-invalid",
            Error::CatalogSchemaUnsupported { .. } => "error-catalog-schema-unsupported",
            Error::SignatureMissing { .. } => "error-signature-missing",
            Error::SignatureMalformed => "error-signature-malformed",
            Error::SignatureInvalid => "error-signature-invalid",
            Error::KeyInvalid { .. } => "error-key-invalid",
            Error::UrlInvalid { .. } => "error-url-invalid",
            Error::UrlUnsupported { .. } => "error-url-unsupported",
            Error::RemoteNotSupported { .. } => "error-remote-not-supported",
            Error::NoBuildForPlatform { .. } => "error-no-build-for-platform",
            Error::LauncherTooOld { .. } => "error-launcher-too-old",
            Error::SizeMismatch { .. } => "error-size-mismatch",
            Error::HashMismatch { .. } => "error-hash-mismatch",
            Error::ArchiveUnsupported { .. } => "error-archive-unsupported",
            Error::ArchiveInvalid { .. } => "error-archive-invalid",
            Error::ManifestMissing => "error-manifest-missing",
            Error::ManifestInvalid { .. } => "error-manifest-invalid",
            Error::ManifestMismatch { .. } => "error-manifest-mismatch",
            Error::ExecutableMissing { .. } => "error-executable-missing",
            Error::InvalidName { .. } => "error-invalid-name",
            Error::StateInvalid { .. } => "error-state-invalid",
            Error::NotInstalled { .. } => "error-not-installed",
            Error::Cancelled => "error-cancelled",
            Error::Offline { .. } => "error-offline",
            Error::Network { .. } => "error-network",
            Error::HttpStatus { status: 404, .. } => "error-http-not-found",
            Error::HttpStatus { .. } => "error-http-status",
            Error::UrlInsecure { .. } => "error-url-insecure",
            Error::TooLarge { .. } => "error-too-large",
            Error::NotNewer { .. } => "error-not-newer",
            Error::ProgramDirNotWritable { .. } => "error-program-dir-not-writable",
            Error::AppTranslocated { .. } => "error-app-translocated",
            Error::UpdateTestFailed { .. } => "error-update-test-failed",
            Error::ModuleStartFailed { .. } => "error-module-start-failed",
            Error::ModuleNotReady { .. } => "error-module-not-ready",
            Error::ModuleExited { .. } => "error-module-exited",
            Error::NotOnStick { problem, .. } => match problem {
                StickProblem::Unknown => "error-not-on-stick",
                StickProblem::MissingPart(_) => "error-not-on-stick-missing-part",
                StickProblem::ExtraPart(_) => "error-not-on-stick-extra-part",
            },
            Error::NotEnoughSpace { .. } => "error-not-enough-space",
            Error::TooLargeForFat { .. } => "error-too-large-for-fat",
            Error::NoSpaceForSplit { .. } => "error-no-space-for-split",
            Error::StickTargetForeign { .. } => "error-stick-target-foreign",
            Error::NotInCatalog { .. } => "error-not-in-catalog",
            Error::BackupInvalid { .. } => "error-backup-invalid",
            Error::BackupTooNew { .. } => "error-backup-too-new",
            Error::BackupTooLarge { .. } => "error-backup-too-large",
        }
    }

    /// Argumente für die Übersetzung. Alle Schlüssel erhalten zusätzlich
    /// `detail` (technische Beschreibung), damit Fachleute mehr erfahren können.
    pub fn args(&self) -> Vec<(&'static str, String)> {
        let mut args = match self {
            Error::Io { path, .. } => vec![("path", path.display().to_string())],
            Error::SignatureMissing { path } => vec![("path", path.display().to_string())],
            Error::CatalogSchemaUnsupported { found, supported } => vec![
                ("found", found.to_string()),
                ("supported", supported.to_string()),
            ],
            Error::UrlInvalid { url }
            | Error::UrlUnsupported { url }
            | Error::RemoteNotSupported { url } => vec![("url", url.clone())],
            Error::NoBuildForPlatform { module, platform } => {
                vec![("module", module.clone()), ("platform", platform.clone())]
            }
            Error::LauncherTooOld { module, required } => {
                vec![("module", module.clone()), ("required", required.clone())]
            }
            Error::SizeMismatch {
                file,
                expected,
                actual,
            } => vec![
                ("file", file.clone()),
                ("expected", expected.to_string()),
                ("actual", actual.to_string()),
            ],
            Error::HashMismatch { file }
            | Error::ArchiveUnsupported { file }
            | Error::TooLargeForFat { file } => {
                vec![("file", file.clone())]
            }
            Error::NotOnStick { file, problem, .. } => {
                let mut args = vec![("file", file.clone())];
                if let StickProblem::MissingPart(part) | StickProblem::ExtraPart(part) = problem {
                    args.push(("part", part.clone()));
                }
                args
            }
            Error::NotEnoughSpace { needed, free } => {
                vec![("needed", needed.to_string()), ("free", free.to_string())]
            }
            Error::NoSpaceForSplit { file, needed, free } => vec![
                ("file", file.clone()),
                ("needed", needed.to_string()),
                ("free", free.to_string()),
            ],
            Error::StickTargetForeign { path } => vec![("path", path.display().to_string())],
            Error::NotInCatalog { id } => vec![("id", id.clone())],
            Error::BackupTooNew { found, supported } => vec![
                ("found", found.to_string()),
                ("supported", supported.to_string()),
            ],
            Error::BackupTooLarge {
                limit_files,
                limit_bytes,
            } => vec![
                ("files", limit_files.to_string()),
                ("gib", (limit_bytes >> 30).to_string()),
            ],
            Error::ManifestMismatch {
                field,
                expected,
                found,
            } => vec![
                ("field", field.clone()),
                ("expected", expected.clone()),
                ("found", found.clone()),
            ],
            Error::ExecutableMissing { name } => vec![("name", name.clone())],
            Error::InvalidName { value } => vec![("value", value.clone())],
            Error::NotInstalled { id } => vec![("id", id.clone())],
            Error::Offline { url, .. }
            | Error::Network { url, .. }
            | Error::UrlInsecure { url }
            | Error::TooLarge { url, .. } => vec![("url", url.clone())],
            Error::HttpStatus { url, status } => {
                vec![("url", url.clone()), ("status", status.to_string())]
            }
            Error::NotNewer { current, offered } => {
                vec![("current", current.clone()), ("offered", offered.clone())]
            }
            Error::ProgramDirNotWritable { path } | Error::AppTranslocated { path } => {
                vec![("path", path.display().to_string())]
            }
            Error::ModuleStartFailed { module, .. } => vec![("module", module.clone())],
            Error::ModuleNotReady {
                module,
                seconds,
                log,
            } => vec![
                ("module", module.clone()),
                ("seconds", seconds.to_string()),
                ("log", log.clone()),
            ],
            Error::ModuleExited {
                module,
                status,
                log,
            } => vec![
                ("module", module.clone()),
                ("status", status.clone()),
                ("log", log.clone()),
            ],
            _ => Vec::new(),
        };
        args.push(("detail", self.to_string()));
        args
    }
}
