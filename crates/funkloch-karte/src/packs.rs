//! Kartenpakete: `.pmtiles`-Dateien finden, prüfen und positionsbasiert lesen.

use std::collections::HashSet;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use crate::pmtiles::{self, Header, HEADER_LEN};

/// Ein geladenes Kartenpaket.
#[derive(Debug)]
pub struct Pack {
    /// Kurzname für Adressen (`/karten/<id>.pmtiles`).
    pub id: String,
    /// Anzeigename.
    pub name: String,
    /// Geöffnete Datei (nur lesen).
    pub file: Arc<File>,
    /// Dateigröße in Byte.
    pub len: u64,
    /// ETag aus Größe und Änderungszeit.
    pub etag: String,
    /// Kopf der PMTiles-Datei.
    pub header: Header,
    /// Namensnennung aus den Metadaten (ohne HTML).
    pub attribution: Option<String>,
}

/// Liest ab `offset` in `buf`, ohne einen gemeinsamen Dateizeiger zu verändern.
/// So können mehrere Anfragen gleichzeitig dieselbe Datei lesen.
pub fn read_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<usize> {
    #[cfg(unix)]
    {
        std::os::unix::fs::FileExt::read_at(file, buf, offset)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::FileExt::seek_read(file, buf, offset)
    }
}

/// Liest genau `buf.len()` Byte ab `offset` (oder weniger am Dateiende).
pub fn read_full_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<usize> {
    let mut done = 0;
    while done < buf.len() {
        match read_at(file, &mut buf[done..], offset + done as u64) {
            Ok(0) => break,
            Ok(n) => done += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(done)
}

/// Liest einen Bereich `[pos, end)` einer Datei als `Read`.
pub struct RangeReader {
    file: Arc<File>,
    pos: u64,
    end: u64,
}

impl RangeReader {
    /// Neuer Leser für die Bytes `start..end`.
    pub fn new(file: Arc<File>, start: u64, end: u64) -> Self {
        Self {
            file,
            pos: start,
            end,
        }
    }
}

impl io::Read for RangeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.end.saturating_sub(self.pos);
        if left == 0 {
            return Ok(0);
        }
        let want = buf.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        let n = read_at(&self.file, &mut buf[..want], self.pos)?;
        if n == 0 {
            // Datei ist während des Lesens kürzer geworden.
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "Datei wurde gekürzt",
            ));
        }
        self.pos += n as u64;
        Ok(n)
    }
}

/// Findet alle `.pmtiles`-Dateien: Dateien direkt, Ordner ohne Unterordner.
pub fn expand(paths: &[PathBuf]) -> (Vec<PathBuf>, Vec<String>) {
    let mut files = Vec::new();
    let mut warnings = Vec::new();
    for p in paths {
        if p.is_dir() {
            match std::fs::read_dir(p) {
                Ok(rd) => {
                    let mut found: Vec<PathBuf> = rd
                        .filter_map(|e| e.ok().map(|e| e.path()))
                        .filter(|f| f.is_file() && has_pmtiles_ext(f))
                        .collect();
                    found.sort();
                    if found.is_empty() {
                        warnings.push(format!("{}: keine .pmtiles-Datei im Ordner", p.display()));
                    }
                    files.extend(found);
                }
                Err(e) => warnings.push(format!("{}: {e}", p.display())),
            }
        } else if p.is_file() {
            files.push(p.clone());
        } else {
            warnings.push(format!("{}: nicht gefunden", p.display()));
        }
    }
    (files, warnings)
}

fn has_pmtiles_ext(p: &Path) -> bool {
    p.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pmtiles"))
}

/// Kurzname aus dem Dateinamen: Kleinbuchstaben, Ziffern und `-`.
pub fn slug(stem: &str) -> String {
    let mut out = String::new();
    for c in stem.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'ä' => "ae",
            'ö' => "oe",
            'ü' => "ue",
            'ß' => "ss",
            c if c.is_ascii_alphanumeric() => {
                out.push(c);
                continue;
            }
            _ => "-",
        };
        if c == "-" && (out.is_empty() || out.ends_with('-')) {
            continue;
        }
        out.push_str(c);
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() {
        "karte".into()
    } else {
        out
    }
}

/// Öffnet und prüft ein Paket.
pub fn open(path: &Path, id: String) -> Result<Pack, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    let len = meta.len();
    let mut head = [0u8; HEADER_LEN];
    let n = read_full_at(&file, &mut head, 0).map_err(|e| e.to_string())?;
    let header = Header::parse(&head[..n], len).map_err(|e| e.to_string())?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let etag = format!("\"{len:x}-{mtime:x}\"");

    let attribution = read_metadata(&file, &header)
        .and_then(|m| {
            m.get("attribution")?
                .as_str()
                .map(pmtiles::plain_attribution)
        })
        .filter(|a| !a.is_empty());

    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| id.clone());
    Ok(Pack {
        id,
        name,
        file: Arc::new(file),
        len,
        etag,
        header,
        attribution,
    })
}

fn read_metadata(file: &File, h: &Header) -> Option<serde_json::Value> {
    let (off, len) = h.metadata;
    if len == 0 || len > 1 << 20 {
        return None;
    }
    let mut raw = vec![0u8; len as usize];
    let n = read_full_at(file, &mut raw, off).ok()?;
    pmtiles::decode_metadata(&raw[..n], h.internal_compression)
}

/// Lädt alle Pakete; unbrauchbare werden mit Warnung übersprungen.
pub fn load(paths: &[PathBuf]) -> (Vec<Pack>, Vec<String>) {
    let (files, mut warnings) = expand(paths);
    let mut packs: Vec<Pack> = Vec::new();
    // „alle“ und „leer“ sind in den Stil-Adressen vergeben.
    let mut ids: HashSet<String> = ["alle", "leer"].map(String::from).into();
    let mut seen = HashSet::new();
    for f in files {
        let canon = std::fs::canonicalize(&f).unwrap_or_else(|_| f.clone());
        if !seen.insert(canon) {
            continue;
        }
        let base = slug(&f.file_stem().unwrap_or_default().to_string_lossy());
        let mut id = base.clone();
        let mut i = 2;
        while ids.contains(&id) {
            id = format!("{base}-{i}");
            i += 1;
        }
        match open(&f, id.clone()) {
            Ok(p) => {
                ids.insert(id);
                packs.push(p);
            }
            Err(e) => warnings.push(format!("{}: {e}", f.display())),
        }
    }
    (packs, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn slugs() {
        assert_eq!(slug("deutschland-2026-11"), "deutschland-2026-11");
        assert_eq!(slug("Köln Süd"), "koeln-sued");
        assert_eq!(slug("__"), "karte");
        assert_eq!(slug("A  B."), "a-b");
    }

    #[test]
    fn loads_files_and_folders_and_skips_bad_ones() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("Stadt.pmtiles");
        let mut f = File::create(&good).unwrap();
        f.write_all(&crate::pmtiles::test_header(1, 1000)).unwrap();
        f.write_all(&[0u8; 1000 - HEADER_LEN]).unwrap();
        drop(f);
        std::fs::write(dir.path().join("kaputt.pmtiles"), b"kein pmtiles").unwrap();
        std::fs::write(dir.path().join("notiz.txt"), b"x").unwrap();

        let (packs, warnings) = load(&[
            dir.path().to_path_buf(),
            good.clone(),
            dir.path().join("fehlt.pmtiles"),
        ]);
        assert_eq!(packs.len(), 1, "gleiche Datei nur einmal");
        assert_eq!(packs[0].id, "stadt");
        assert_eq!(packs[0].name, "Stadt");
        assert_eq!(packs[0].len, 1000);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
    }

    #[test]
    fn range_reader_reads_exact_window() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.bin");
        std::fs::write(&p, (0u8..=99).collect::<Vec<_>>()).unwrap();
        let file = Arc::new(File::open(&p).unwrap());
        let mut out = Vec::new();
        RangeReader::new(file.clone(), 10, 20)
            .read_to_end(&mut out)
            .unwrap();
        assert_eq!(out, (10u8..20).collect::<Vec<_>>());
        // Datei kürzer als erwartet → Fehler statt stiller Kürzung.
        let mut out = Vec::new();
        assert!(RangeReader::new(file, 90, 110)
            .read_to_end(&mut out)
            .is_err());
    }
}
