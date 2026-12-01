//! Die geladenen Archive („Bücher“) mit Kennung und Angaben für die Startseite.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::zim::{Archive, ZimError};

/// Wikimedia-Projekte: Inhalte stehen unter CC BY-SA 4.0.
const WIKIMEDIA: &[&str] = &[
    "Wikipedia",
    "Wiktionary",
    "Wikibooks",
    "Wikivoyage",
    "Wikiquote",
    "Wikisource",
    "Wikiversity",
    "Wikinews",
    "Wikispecies",
];

/// Ein geöffnetes Archiv mit den Angaben aus seinen Metadaten.
#[derive(Debug)]
pub struct Book {
    /// Kennung in Adressen (`/lesen/<id>/…`), aus `M/Name` oder dem Dateinamen.
    pub id: String,
    /// Das Archiv.
    pub archive: Archive,
    /// Titel (`M/Title`, sonst Dateiname).
    pub title: String,
    /// Beschreibung (`M/Description`).
    pub description: Option<String>,
    /// Sprachcodes (`M/Language`, ISO 639-3, ggf. mehrere).
    pub languages: Vec<String>,
    /// Stand (`M/Date`).
    pub date: Option<String>,
    /// Anzahl der Artikel.
    pub articles: Option<u64>,
    /// Lizenz (`M/License` oder bei Wikimedia-Projekten CC BY-SA 4.0).
    pub license: Option<String>,
    /// Wikimedia-Projekt (für die Namensnennung), z. B. „Wikipedia“.
    pub wikimedia_project: Option<String>,
    /// Ersteller (`M/Creator`), falls kein Wikimedia-Projekt.
    pub creator: Option<String>,
    /// Volltextindex (Xapian), falls vorhanden und lesbar.
    pub fulltext: crate::volltext::State,
}

impl Book {
    fn new(id: String, archive: Archive) -> Self {
        let meta = |k: &str| archive.metadata(k);
        let file_stem = archive
            .path()
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let creator = meta("Creator");
        let wikimedia_project = creator.as_deref().and_then(|c| {
            WIKIMEDIA
                .iter()
                .find(|p| c.to_ascii_lowercase().contains(&p.to_ascii_lowercase()))
                .map(|p| p.to_string())
        });
        let license = meta("License").or_else(|| {
            wikimedia_project
                .is_some()
                .then(|| "CC BY-SA 4.0".to_string())
        });
        Self {
            title: meta("Title").unwrap_or(file_stem),
            description: meta("Description"),
            languages: meta("Language")
                .map(|l| {
                    l.split(',')
                        .map(|s| s.trim().to_ascii_lowercase())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default(),
            date: meta("Date"),
            articles: archive.article_count(),
            creator: if wikimedia_project.is_some() {
                None
            } else {
                creator.filter(|c| !matches!(c.as_str(), "N/A" | "-" | "="))
            },
            license,
            wikimedia_project,
            fulltext: crate::volltext::open(&archive),
            id,
            archive,
        }
    }

    /// Der Volltextindex, wenn er benutzbar ist.
    pub fn fulltext(&self) -> Option<&crate::volltext::Fulltext> {
        match &self.fulltext {
            crate::volltext::State::Ready(f) => Some(f),
            _ => None,
        }
    }

    /// Adresse eines Eintrags im Archiv (relativ zu `/inhalt/<id>/` bzw. `/lesen/<id>/`).
    /// Neue Archive: nur der Pfad; alte: `<Namensraum>/<Pfad>`.
    pub fn entry_url_path(&self, d: &crate::zim::Dirent) -> String {
        if self.archive.header().new_namespaces() && d.namespace == b'C' {
            d.path.clone()
        } else {
            format!("{}/{}", d.namespace as char, d.path)
        }
    }

    /// Umkehrung von [`Book::entry_url_path`]: Namensraum und Pfad.
    pub fn split_url_path<'a>(&self, rest: &'a str) -> Option<(u8, &'a str)> {
        if self.archive.header().new_namespaces() {
            Some((b'C', rest))
        } else {
            let (ns, path) = rest.split_once('/')?;
            (ns.len() == 1).then(|| (ns.as_bytes()[0], path))
        }
    }
}

/// Ein Archiv, das sich nicht öffnen ließ.
#[derive(Debug)]
pub struct Failure {
    /// Datei.
    pub path: PathBuf,
    /// Grund.
    pub error: ZimError,
}

/// Alle Archive.
#[derive(Debug, Default)]
pub struct Library {
    /// Geöffnete Archive in Reihenfolge der Angabe.
    pub books: Vec<Book>,
    /// Nicht lesbare Dateien.
    pub failures: Vec<Failure>,
}

/// Macht aus einem Namen eine Kennung für Adressen.
fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out: String = out.trim_matches('-').chars().take(64).collect();
    if out.is_empty() {
        "archiv".to_string()
    } else {
        out
    }
}

/// Sammelt die ZIM-Dateien aus den `--pack`-Angaben (Datei oder Ordner).
pub fn collect_files(packs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for p in packs {
        if p.is_dir() {
            let mut found: Vec<PathBuf> = std::fs::read_dir(p)
                .map(|rd| {
                    rd.flatten()
                        .map(|e| e.path())
                        .filter(|f| f.is_file() && is_zim(f))
                        .collect()
                })
                .unwrap_or_default();
            found.sort();
            out.extend(found);
        } else {
            out.push(p.clone());
        }
    }
    out
}

fn is_zim(p: &Path) -> bool {
    p.extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("zim"))
}

impl Library {
    /// Öffnet alle Archive. Doppelte Dateien werden übersprungen.
    pub fn open(packs: &[PathBuf]) -> Self {
        let mut lib = Library::default();
        let mut seen_files = BTreeSet::new();
        let mut seen_ids = BTreeSet::new();
        for path in collect_files(packs) {
            let key = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if !seen_files.insert(key) {
                continue;
            }
            match Archive::open(&path) {
                Ok(archive) => {
                    let base = slug(
                        &archive
                            .metadata("Name")
                            .or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned()))
                            .unwrap_or_default(),
                    );
                    let mut id = base.clone();
                    let mut n = 2;
                    while !seen_ids.insert(id.clone()) {
                        id = format!("{base}-{n}");
                        n += 1;
                    }
                    lib.books.push(Book::new(id, archive));
                }
                Err(error) => lib.failures.push(Failure { path, error }),
            }
        }
        // Gleiche Titel (z. B. zwei Wikipedia-Auszüge) mit dem Dateinamen
        // unterscheiden – sonst ist die Herkunft eines Treffers nicht zu erkennen.
        let titles: Vec<String> = lib.books.iter().map(|b| b.title.clone()).collect();
        for b in &mut lib.books {
            if titles.iter().filter(|t| **t == b.title).count() > 1 {
                if let Some(stem) = b.archive.path().file_stem() {
                    b.title = format!("{} ({})", b.title, stem.to_string_lossy());
                }
            }
        }
        lib
    }

    /// Archiv nach Kennung.
    pub fn book(&self, id: &str) -> Option<&Book> {
        self.books.iter().find(|b| b.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slug("wikipedia_de_top"), "wikipedia_de_top");
        assert_eq!(slug("kiwix.wikibooks_be_all"), "kiwix-wikibooks_be_all");
        assert_eq!(slug("Test ZIM file"), "test-zim-file");
        assert_eq!(slug("ÄÖÜ"), "archiv");
    }
}
