//! Spiegel neben einem lokalen Katalog (USB-Stick, siehe `docs/stick.md`).
//!
//! Der Launcher kann selbst keinen Katalog signieren, und die veröffentlichten
//! Kataloge enthalten absolute Internet-Adressen. Ein Stick enthält deshalb den
//! **unveränderten, signierten** Katalog und daneben einen Ordner, in dem die
//! Dateien nach ihrer SHA-256 benannt liegen:
//!
//! ```text
//! <stick>/
//! ├── catalog.json, catalog.json.sig    unverändert, wie zuletzt geprüft
//! ├── dateien/<sha256>                  Programme und Inhalte
//! ├── dateien/<sha256>.000, .001, …     große Dateien in Teilen (FAT32, siehe `split`)
//! ├── dateien/UEBERSICHT.txt            nur für Menschen, wird nie gelesen
//! └── Funkloch installieren/            Launcher-Archive (Originalnamen) + LIESMICH.txt
//! ```
//!
//! Installiert der Launcher aus einer lokalen Quelle, sucht er jede Datei
//! zuerst hier ([`Mirror::find`]) – über die SHA-256 aus dem **signierten**
//! Katalog – und kopiert sie mit derselben Größen- und Prüfsummenprüfung wie
//! jede andere Datei; liegt sie in Teilen da, setzt er sie dabei zusammen
//! ([`crate::split::assemble`]). Nur wenn sie fehlt (oder ihre Teile
//! unvollständig sind), nimmt er die Adresse aus dem Katalog.
//! Eine veränderte Datei fällt so an der Prüfsumme auf, ein veränderter Katalog
//! an der Signatur; die Vertrauenskette bleibt dieselbe.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::catalog::{CatalogLocation, FileRef, CATALOG_FILE, SIGNATURE_FILE};
use crate::error::Error;
use crate::names::is_sha256_hex;
use crate::split::{self, check_parts, parse_part_name, Layout, Part};

/// Ordner mit den Dateien (benannt nach SHA-256) neben `catalog.json`.
pub const MIRROR_DIR: &str = "dateien";
/// Gut sichtbarer Ordner mit den Launcher-Archiven (Originalnamen) und der Anleitung.
pub const INSTALL_DIR: &str = "Funkloch installieren";
/// Anleitung im [`INSTALL_DIR`].
pub const README_FILE: &str = "LIESMICH.txt";
/// Übersicht für Menschen im [`MIRROR_DIR`] (wird nie ausgewertet).
pub const OVERVIEW_FILE: &str = "UEBERSICHT.txt";

/// Ein Spiegel: der Ordner, in dem `catalog.json` liegt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mirror {
    root: PathBuf,
}

impl Mirror {
    /// Spiegel in diesem Ordner (ohne Prüfung, ob es ihn gibt).
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Spiegel neben einem lokalen Katalog – nur, wenn der Ordner
    /// [`MIRROR_DIR`] dort existiert. Quellen im Netz haben keinen Spiegel.
    pub fn for_location(location: &CatalogLocation) -> Option<Self> {
        let root = location.local_folder()?;
        root.join(MIRROR_DIR).is_dir().then_some(Self { root })
    }

    /// Ordner mit `catalog.json`.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Ordner mit den Dateien.
    pub fn files_dir(&self) -> PathBuf {
        self.root.join(MIRROR_DIR)
    }

    /// Ordner mit den Launcher-Archiven.
    pub fn install_dir(&self) -> PathBuf {
        self.root.join(INSTALL_DIR)
    }

    /// Pfad, unter dem eine Datei im Spiegel liegt (`dateien/<sha256>`).
    /// `None`, wenn die Prüfsumme im Katalog kein gültiger Hex-Text ist.
    pub fn file_path(&self, file: &FileRef) -> Option<PathBuf> {
        let sha = file.sha256.trim().to_ascii_lowercase();
        is_sha256_hex(&sha).then(|| self.files_dir().join(sha))
    }

    /// Sucht eine Datei im Spiegel: zuerst `dateien/<sha256>` (ganz, sonst in
    /// Teilen `dateien/<sha256>.000` …), dann (für die Launcher-Archive)
    /// `Funkloch installieren/<Dateiname>`.
    ///
    /// Teile gelten nur als gefunden, wenn sie einen vollständigen Satz für die
    /// Größe aus dem Katalog ergeben ([`check_parts`]); sonst [`Found::Missing`]
    /// mit dem Grund. Den Inhalt prüft erst der Aufrufer beim Kopieren bzw.
    /// Zusammensetzen (Größe und SHA-256).
    pub fn find(&self, file: &FileRef) -> Found {
        let mut problem = None;
        if let Some(whole) = self.file_path(file) {
            match split::layout(&whole) {
                Ok(Layout::Whole(_)) => return Found::Whole(whole),
                Ok(Layout::Parts(parts)) => {
                    let label = file.file_name().unwrap_or_else(|_| file.url.clone());
                    match check_parts(&parts, file.size, &label) {
                        Ok(()) => return Found::Parts(whole),
                        Err(e) => problem = Some(e),
                    }
                }
                Ok(Layout::Missing) => {}
                Err(e) => problem = Some(e),
            }
        }
        if let Ok(name) = file.file_name() {
            let p = self.install_dir().join(name);
            if p.is_file() {
                return Found::Whole(p);
            }
        }
        Found::Missing(problem)
    }

    /// Liest einmal, welche Dateien im Spiegel liegen (für die Anzeige
    /// „auf dem Stick“; nur Name und Größe, kein Hashen). Ganze Dateien
    /// (`<sha256>`) und Teile (`<sha256>.000` …) werden erfasst; eine ganze
    /// Datei hat Vorrang vor Teilen daneben (wie [`split::layout`]).
    pub fn scan(&self) -> MirrorIndex {
        let mut files: HashMap<String, Layout> = HashMap::new();
        if let Ok(rd) = std::fs::read_dir(self.files_dir()) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                let part = parse_part_name(&name).filter(|(stem, _)| is_sha256_hex(stem));
                if part.is_none() && !is_sha256_hex(&name) {
                    continue;
                }
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                if !meta.is_file() {
                    continue;
                }
                match part {
                    None => {
                        files.insert(name, Layout::Whole(meta.len()));
                    }
                    Some((stem, index)) => {
                        let slot = files.entry(stem.to_string()).or_insert(Layout::Missing);
                        let p = Part {
                            index,
                            path: entry.path(),
                            len: meta.len(),
                        };
                        match slot {
                            Layout::Whole(_) => {}
                            Layout::Parts(parts) => parts.push(p),
                            Layout::Missing => *slot = Layout::Parts(vec![p]),
                        }
                    }
                }
            }
        }
        for layout in files.values_mut() {
            if let Layout::Parts(parts) = layout {
                parts.sort_by_key(|p| p.index);
            }
        }
        MirrorIndex { files }
    }
}

/// Ergebnis von [`Mirror::find`].
#[derive(Debug)]
pub enum Found {
    /// Als ganze Datei (`dateien/<sha256>` oder Launcher-Archiv).
    Whole(PathBuf),
    /// Als vollständiger Satz Teile; der Pfad ist der der ganzen Datei
    /// (`dateien/<sha256>`), wie ihn [`split::assemble`] erwartet.
    Parts(PathBuf),
    /// Nicht im Spiegel. Liegen dort Teile, die keinen vollständigen Satz
    /// ergeben (oder ließ sich der Ordner nicht lesen), steht hier der Grund.
    Missing(Option<Error>),
}

/// Welche Dateien im Spiegel liegen (SHA-256 → ganz oder in Teilen).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MirrorIndex {
    files: HashMap<String, Layout>,
}

impl MirrorIndex {
    /// Liegt die Datei im Spiegel (ganz in gleicher Größe oder als
    /// vollständiger Satz Teile)? Ob ihr Inhalt stimmt, zeigt erst die
    /// SHA-256-Prüfung beim Installieren.
    pub fn has(&self, file: &FileRef) -> bool {
        let sha = file.sha256.trim().to_ascii_lowercase();
        match self.files.get(&sha) {
            Some(Layout::Whole(len)) => *len == file.size,
            Some(Layout::Parts(parts)) => check_parts(parts, file.size, &sha).is_ok(),
            Some(Layout::Missing) | None => false,
        }
    }

    /// Liegen alle Dateien im Spiegel?
    pub fn has_all<'a>(&self, files: impl IntoIterator<Item = &'a FileRef>) -> bool {
        files.into_iter().all(|f| self.has(f))
    }

    /// Anzahl der Dateien.
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Ist der Spiegel leer?
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

/// Ist dieser Ordner ein Stick-Spiegel (`catalog.json`, Signatur und `dateien/`)?
pub fn is_mirror(dir: &Path) -> bool {
    dir.join(CATALOG_FILE).is_file()
        && dir.join(SIGNATURE_FILE).is_file()
        && dir.join(MIRROR_DIR).is_dir()
}

/// Sucht einen Spiegel in `start` und bis zu `levels` Elternordnern darüber.
///
/// Gedacht für den Start des Launchers: Wer Funkloch auf dem Stick entpackt
/// (`<stick>/Funkloch installieren/<archiv>/funkloch[.exe]` oder
/// `…/Funkloch.app`), findet so den Katalog zwei bis drei Ebenen höher.
pub fn find_near(start: &Path, levels: usize) -> Option<PathBuf> {
    let mut dir = Some(start);
    for _ in 0..=levels {
        let d = dir?;
        if is_mirror(d) {
            return Some(d.to_path_buf());
        }
        dir = d.parent();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(sha: &str, size: u64, url: &str) -> FileRef {
        FileRef {
            url: url.into(),
            sha256: sha.into(),
            size,
        }
    }

    #[test]
    fn find_scan_and_near() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("stick");
        let m = Mirror::at(&root);
        std::fs::create_dir_all(m.files_dir()).unwrap();
        std::fs::create_dir_all(m.install_dir()).unwrap();
        let sha = "AB".repeat(32);
        let f = file(&sha, 3, "https://example.org/x/a.zim");
        assert!(matches!(m.find(&f), Found::Missing(None)));
        std::fs::write(m.files_dir().join(sha.to_ascii_lowercase()), b"abc").unwrap();
        assert!(
            matches!(m.find(&f), Found::Whole(p) if p == m.files_dir().join(sha.to_ascii_lowercase()))
        );
        let idx = m.scan();
        assert!(idx.has(&f));
        assert!(!idx.has(&file(&sha, 4, "x")), "andere Größe");
        assert_eq!(idx.len(), 1);

        // Launcher-Archiv unter seinem Originalnamen.
        let l = file(
            &"cd".repeat(32),
            1,
            "https://example.org/v1/funkloch-linux-x86_64.tar.gz",
        );
        std::fs::write(m.install_dir().join("funkloch-linux-x86_64.tar.gz"), b"x").unwrap();
        assert!(matches!(m.find(&l), Found::Whole(_)));
        // Ungültige Prüfsumme im Katalog → kein Pfad.
        assert!(m.file_path(&file("../x", 1, "a")).is_none());

        // Noch kein Katalog → kein Spiegel.
        let deep = m.install_dir().join("funkloch-macos").join("Funkloch.app");
        std::fs::create_dir_all(&deep).unwrap();
        assert!(find_near(&deep, 3).is_none());
        std::fs::write(root.join(CATALOG_FILE), b"{}").unwrap();
        std::fs::write(root.join(SIGNATURE_FILE), b"x").unwrap();
        assert_eq!(find_near(&deep, 3).unwrap(), root);
        assert!(find_near(&deep, 1).is_none(), "zu tief");
    }
}
