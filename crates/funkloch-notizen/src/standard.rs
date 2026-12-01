//! Standard-Datenordner der Notizen und einmalige Übernahme des alten Ordners.
//!
//! Der Launcher übergibt `--daten <datenverzeichnis>/moduldaten/funkloch-notizen`.
//! Ohne `--daten` nimmt das Modul denselben Ort. Frühere Fassungen legten die
//! Notizen in `<datenverzeichnis>/notizen` ab; dieser Ordner wird beim ersten
//! Start einmal an den neuen Ort verschoben – nie über vorhandene Daten.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Name des Papierkorbs (leer angelegt beim Öffnen der Ablage).
const PAPIERKORB: &str = "papierkorb";

/// Der Standardordner `<wurzel>/moduldaten/funkloch-notizen`.
pub fn neuer_ordner(wurzel: &Path) -> PathBuf {
    wurzel.join("moduldaten").join("funkloch-notizen")
}

/// Der frühere Standardordner `<wurzel>/notizen`.
pub fn alter_ordner(wurzel: &Path) -> PathBuf {
    wurzel.join("notizen")
}

/// Ist der Ordner leer (oder enthält nur einen leeren Papierkorb)?
fn ist_leer(ordner: &Path) -> io::Result<bool> {
    for e in fs::read_dir(ordner)? {
        let e = e?;
        let leerer_korb = e.file_name() == PAPIERKORB
            && e.file_type()?.is_dir()
            && fs::read_dir(e.path())?.next().is_none();
        if !leerer_korb {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Bestimmt den Standardordner unter `wurzel` und übernimmt dabei einmalig den
/// alten Ordner `<wurzel>/notizen`, falls er ein echter Ordner (kein Symlink) ist
/// und der neue nicht existiert oder leer ist. Es wird nur umbenannt, nie
/// kopiert oder überschrieben; in `meldung` landen Hinweise für stderr.
pub fn standardordner(wurzel: &Path, meldung: &mut Vec<String>) -> PathBuf {
    let neu = neuer_ordner(wurzel);
    let alt = alter_ordner(wurzel);
    let alt_echt = fs::symlink_metadata(&alt).is_ok_and(|m| m.file_type().is_dir());
    if !alt_echt {
        return neu;
    }
    let neu_belegt = match fs::symlink_metadata(&neu) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Ok(m) if m.file_type().is_dir() => !ist_leer(&neu).unwrap_or(false),
        _ => true,
    };
    if neu_belegt {
        meldung.push(format!(
            "alter Notizordner {} bleibt unberührt, weil {} schon Daten enthält",
            alt.display(),
            neu.display()
        ));
        return neu;
    }
    // Leeren neuen Ordner (samt leerem Papierkorb) entfernen; `remove_dir` löscht
    // nur leere Ordner, nie Inhalt.
    let _ = fs::remove_dir(neu.join(PAPIERKORB));
    let _ = fs::remove_dir(&neu);
    let ergebnis = fs::create_dir_all(neu.parent().unwrap_or(wurzel)).and_then(|()| {
        // `rename` auf ein nicht vorhandenes Ziel; existiert es doch (Wettlauf
        // mit einem zweiten Start), schlägt es fehl oder ersetzt nur Leeres.
        if neu.exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Ziel existiert",
            ));
        }
        fs::rename(&alt, &neu)
    });
    match ergebnis {
        Ok(()) => meldung.push(format!(
            "Notizen von {} nach {} verschoben",
            alt.display(),
            neu.display()
        )),
        Err(e) => meldung.push(format!(
            "alter Notizordner {} konnte nicht nach {} verschoben werden: {e}",
            alt.display(),
            neu.display()
        )),
    }
    neu
}

#[cfg(test)]
mod tests {
    use super::*;

    fn datei(p: &Path, text: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    #[test]
    fn default_is_moduldaten() {
        let t = tempfile::tempdir().unwrap();
        let mut m = Vec::new();
        let o = standardordner(t.path(), &mut m);
        assert_eq!(o, t.path().join("moduldaten").join("funkloch-notizen"));
        assert!(m.is_empty());
        assert!(!alter_ordner(t.path()).exists());
    }

    #[test]
    fn old_folder_is_moved_once() {
        let t = tempfile::tempdir().unwrap();
        datei(&t.path().join("notizen/Eins.md"), "# Eins\n");
        datei(&t.path().join("notizen/papierkorb/Weg.md"), "# Weg\n");
        let mut m = Vec::new();
        let o = standardordner(t.path(), &mut m);
        assert_eq!(fs::read_to_string(o.join("Eins.md")).unwrap(), "# Eins\n");
        assert_eq!(
            fs::read_to_string(o.join("papierkorb/Weg.md")).unwrap(),
            "# Weg\n"
        );
        assert!(!alter_ordner(t.path()).exists());
        assert_eq!(m.len(), 1);
        // Zweiter Start: nichts mehr zu tun.
        let mut m2 = Vec::new();
        assert_eq!(standardordner(t.path(), &mut m2), o);
        assert!(m2.is_empty());
        assert!(o.join("Eins.md").exists());
    }

    #[test]
    fn empty_new_folder_with_empty_trash_is_replaced() {
        let t = tempfile::tempdir().unwrap();
        datei(&t.path().join("notizen/Alt.md"), "alt");
        fs::create_dir_all(neuer_ordner(t.path()).join("papierkorb")).unwrap();
        let mut m = Vec::new();
        let o = standardordner(t.path(), &mut m);
        assert_eq!(fs::read_to_string(o.join("Alt.md")).unwrap(), "alt");
        assert!(!alter_ordner(t.path()).exists());
    }

    #[test]
    fn existing_data_is_never_overwritten() {
        let t = tempfile::tempdir().unwrap();
        datei(&t.path().join("notizen/Alt.md"), "alt");
        datei(&neuer_ordner(t.path()).join("Neu.md"), "neu");
        let mut m = Vec::new();
        let o = standardordner(t.path(), &mut m);
        assert_eq!(fs::read_to_string(o.join("Neu.md")).unwrap(), "neu");
        assert!(!o.join("Alt.md").exists());
        assert_eq!(
            fs::read_to_string(t.path().join("notizen/Alt.md")).unwrap(),
            "alt"
        );
        assert_eq!(m.len(), 1);

        // Auch ein nur im Papierkorb belegter neuer Ordner zählt als belegt.
        let t = tempfile::tempdir().unwrap();
        datei(&t.path().join("notizen/Alt.md"), "alt");
        datei(&neuer_ordner(t.path()).join("papierkorb/Weg.md"), "weg");
        let mut m = Vec::new();
        standardordner(t.path(), &mut m);
        assert!(t.path().join("notizen/Alt.md").exists());
        assert!(neuer_ordner(t.path()).join("papierkorb/Weg.md").exists());
    }

    #[cfg(unix)]
    #[test]
    fn symlink_is_not_followed() {
        let t = tempfile::tempdir().unwrap();
        let fremd = tempfile::tempdir().unwrap();
        datei(&fremd.path().join("X.md"), "x");
        std::os::unix::fs::symlink(fremd.path(), t.path().join("notizen")).unwrap();
        let mut m = Vec::new();
        let o = standardordner(t.path(), &mut m);
        assert!(!o.exists(), "nichts verschoben");
        assert!(fremd.path().join("X.md").exists());
    }
}
