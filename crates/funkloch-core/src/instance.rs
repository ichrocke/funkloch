//! Einzelinstanz: Zwei Launcher auf demselben Datenverzeichnis würden sich
//! gegenseitig `state.json`, Downloads und Module durcheinanderbringen.
//!
//! Der Launcher hält deshalb für die Dauer seines Laufs eine Sperre auf
//! `funkloch.lock` im Datenverzeichnis (Dateisperre des Betriebssystems, `flock`
//! bzw. `LockFileEx`). Sie löst sich beim Beenden – auch bei einem Absturz oder
//! `kill -9` – von selbst; eine übrig gebliebene Datei sperrt nichts.
//! Kindprozesse erben die Sperre nicht (Dateien werden mit „close on exec“
//! geöffnet), ein weiterlaufendes Modul hält sie also nicht fest.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

use crate::error::{Error, Result};

/// Dateiname der Sperrdatei im Datenverzeichnis.
pub const LOCK_FILE: &str = "funkloch.lock";

/// Die gehaltene Sperre; sie endet mit dem Verwerfen (oder dem Prozessende).
#[derive(Debug)]
pub struct InstanceLock {
    _file: File,
}

/// Ergebnis von [`InstanceLock::acquire`].
#[derive(Debug)]
pub enum Acquired {
    /// Die Sperre gehört jetzt uns.
    Locked(InstanceLock),
    /// Ein anderer Launcher läuft schon auf diesem Datenverzeichnis.
    Busy,
}

impl InstanceLock {
    /// Versucht, die Sperre im Datenverzeichnis `root` zu bekommen (legt den
    /// Ordner bei Bedarf an). Wartet nicht.
    pub fn acquire(root: &Path) -> Result<Acquired> {
        std::fs::create_dir_all(root).map_err(|e| Error::io(root, e))?;
        let path = root.join(LOCK_FILE);
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(|e| Error::io(&path, e))?;
        match file.try_lock() {
            Ok(()) => Ok(Acquired::Locked(InstanceLock { _file: file })),
            Err(TryLockError::WouldBlock) => Ok(Acquired::Busy),
            Err(TryLockError::Error(e)) => Err(Error::io(&path, e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_instance_is_refused_until_the_first_ends() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("daten");
        let Acquired::Locked(first) = InstanceLock::acquire(&root).unwrap() else {
            panic!("erste Instanz muss die Sperre bekommen");
        };
        assert!(matches!(
            InstanceLock::acquire(&root).unwrap(),
            Acquired::Busy
        ));
        // Ein anderes Datenverzeichnis ist unabhängig.
        assert!(matches!(
            InstanceLock::acquire(&tmp.path().join("andere")).unwrap(),
            Acquired::Locked(_)
        ));
        drop(first);
        // Die Datei bleibt liegen, sperrt aber nichts mehr.
        assert!(root.join(LOCK_FILE).is_file());
        assert!(matches!(
            InstanceLock::acquire(&root).unwrap(),
            Acquired::Locked(_)
        ));
    }
}
