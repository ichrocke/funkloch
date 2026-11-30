//! Fehler beim Lesen von ZIM-Archiven.

use std::fmt;
use std::io;

/// Ergebnis-Typ des ZIM-Lesers.
pub type Result<T> = std::result::Result<T, ZimError>;

/// Was beim Lesen eines Archivs schiefgehen kann.
///
/// Die `Display`-Ausgabe ist für Protokolle gedacht; die Oberfläche nutzt
/// [`ZimError::key`] für einen verständlichen deutschen Text.
#[derive(Debug)]
pub enum ZimError {
    /// Lesefehler der Datei.
    Io(io::Error),
    /// Die Datei ist kein ZIM-Archiv (falsche Kennung).
    NotZim,
    /// Unbekannte Hauptversion des Formats.
    UnsupportedVersion(u16),
    /// Ein Merkmal sehr alter Archive, das Funkloch nicht liest (z. B. bzip2).
    TooOld(&'static str),
    /// Die Datei ist beschädigt oder unvollständig.
    Corrupt(String),
    /// Eintrag nicht gefunden.
    NotFound,
}

impl ZimError {
    pub(crate) fn corrupt(detail: impl Into<String>) -> Self {
        ZimError::Corrupt(detail.into())
    }

    /// Übersetzungsschlüssel in `i18n/wiki.de.ftl`.
    pub fn key(&self) -> &'static str {
        match self {
            ZimError::Io(_) => "zim-error-io",
            ZimError::NotZim => "zim-error-not-zim",
            ZimError::UnsupportedVersion(_) | ZimError::TooOld(_) => "zim-error-too-old",
            ZimError::Corrupt(_) => "zim-error-corrupt",
            ZimError::NotFound => "zim-error-not-found",
        }
    }
}

impl fmt::Display for ZimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ZimError::Io(e) => write!(f, "I/O error: {e}"),
            ZimError::NotZim => write!(f, "not a ZIM file (wrong magic number)"),
            ZimError::UnsupportedVersion(v) => write!(f, "unsupported ZIM major version {v}"),
            ZimError::TooOld(what) => write!(f, "unsupported legacy feature: {what}"),
            ZimError::Corrupt(d) => write!(f, "damaged ZIM file: {d}"),
            ZimError::NotFound => write!(f, "entry not found"),
        }
    }
}

impl std::error::Error for ZimError {}

impl From<io::Error> for ZimError {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            ZimError::Corrupt(format!("unexpected end of file ({e})"))
        } else {
            ZimError::Io(e)
        }
    }
}
