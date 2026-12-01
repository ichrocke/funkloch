//! Kartenpakete: `.pmtiles`-Dateien finden, prüfen und positionsbasiert lesen.

use std::collections::HashSet;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use crate::pmtiles::{self, DataError, Entry, Header, HEADER_LEN};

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

/// Wie tief Blattverzeichnisse verschachtelt sein dürfen (die Spezifikation
/// sieht eine Ebene vor; mehr deutet auf eine kaputte oder bösartige Datei).
const MAX_DIR_DEPTH: u8 = 3;

/// Eine Kachel (oder eine Folge gleicher Kacheln) aus dem Verzeichnis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileSpan {
    /// Erste Kachelnummer.
    pub tile_id: u64,
    /// Anzahl gleicher Kacheln ab `tile_id` (mindestens 1).
    pub run_length: u32,
    /// Absoluter Offset in der Datei.
    pub offset: u64,
    /// Länge in Byte (komprimiert).
    pub length: u32,
}

impl Pack {
    /// Liest `len` Byte ab `off` (mit Obergrenze `limit`) in `buf`.
    fn read_into(&self, off: u64, len: u64, limit: u64, buf: &mut Vec<u8>) -> Result<(), String> {
        if len > limit {
            return Err(DataError::TooLarge.to_string());
        }
        if off.checked_add(len).is_none_or(|e| e > self.len) {
            return Err(DataError::Corrupt("Bereich hinter Dateiende").to_string());
        }
        buf.clear();
        buf.resize(len as usize, 0);
        let n = read_full_at(&self.file, buf, off).map_err(|e| e.to_string())?;
        if n as u64 != len {
            return Err("Datei wurde gekürzt".into());
        }
        Ok(())
    }

    fn directory(&self, off: u64, len: u64, scratch: &mut Vec<u8>) -> Result<Vec<Entry>, String> {
        let mut raw = Vec::new();
        self.read_into(off, len, pmtiles::MAX_DIRECTORY, &mut raw)?;
        pmtiles::decompress(
            &raw,
            self.header.internal_compression,
            pmtiles::MAX_DIRECTORY,
            scratch,
        )
        .map_err(|e| e.to_string())?;
        pmtiles::parse_directory(scratch).map_err(|e| e.to_string())
    }

    /// Ruft `f` für jeden Verzeichniseintrag mit Kacheln der Zoomstufen `zooms`
    /// auf (in Dateireihenfolge). Speicherbedarf: höchstens ein Verzeichnis je
    /// Ebene. Gibt `f` `false` zurück, endet der Lauf.
    pub fn tile_spans(
        &self,
        zooms: std::ops::RangeInclusive<u8>,
        f: &mut dyn FnMut(TileSpan) -> bool,
    ) -> Result<(), String> {
        let first = pmtiles::zoom_start(*zooms.start());
        let last = pmtiles::zoom_start(zooms.end().saturating_add(1).min(31));
        let (off, len) = self.header.root_dir;
        let mut scratch = Vec::new();
        let root = self.directory(off, len, &mut scratch)?;
        let mut stop = false;
        self.walk(
            &root,
            u64::MAX,
            0,
            (first, last),
            &mut scratch,
            &mut stop,
            f,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn walk(
        &self,
        dir: &[Entry],
        end: u64,
        depth: u8,
        (first, last): (u64, u64),
        scratch: &mut Vec<u8>,
        stop: &mut bool,
        f: &mut dyn FnMut(TileSpan) -> bool,
    ) -> Result<(), String> {
        let h = &self.header;
        let corrupt = |what| DataError::Corrupt(what).to_string();
        for (i, e) in dir.iter().enumerate() {
            if *stop {
                break;
            }
            // Ein Eintrag reicht bis zum Anfang des nächsten.
            let next = dir.get(i + 1).map_or(end, |n| n.tile_id);
            if e.run_length == 0 {
                if next <= first || e.tile_id >= last {
                    continue;
                }
                if depth >= MAX_DIR_DEPTH {
                    return Err(corrupt("Verzeichnisse zu tief verschachtelt"));
                }
                let off = h
                    .leaf_dirs
                    .0
                    .checked_add(e.offset)
                    .ok_or_else(|| corrupt("Offset"))?;
                let leaf = self.directory(off, u64::from(e.length), scratch)?;
                self.walk(&leaf, next, depth + 1, (first, last), scratch, stop, f)?;
                continue;
            }
            let run_end = e.tile_id.saturating_add(u64::from(e.run_length));
            if run_end <= first || e.tile_id >= last {
                continue;
            }
            let offset = h
                .tile_data
                .0
                .checked_add(e.offset)
                .ok_or_else(|| corrupt("Offset"))?;
            let tile_id = e.tile_id.max(first);
            let span = TileSpan {
                tile_id,
                run_length: u32::try_from(run_end.min(last) - tile_id).unwrap_or(u32::MAX),
                offset,
                length: e.length,
            };
            if !f(span) {
                *stop = true;
            }
        }
        Ok(())
    }

    /// Liest und entpackt eine Kachel (`raw` und `out` werden wiederverwendet).
    pub fn read_tile(
        &self,
        span: &TileSpan,
        raw: &mut Vec<u8>,
        out: &mut Vec<u8>,
    ) -> Result<(), String> {
        self.read_into(span.offset, u64::from(span.length), pmtiles::MAX_TILE, raw)?;
        pmtiles::decompress(raw, self.header.tile_compression, pmtiles::MAX_TILE, out)
            .map_err(|e| e.to_string())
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

    /// Paket aus Bytes (Datei im temporären Ordner).
    fn pack_from(dir: &Path, bytes: &[u8]) -> Pack {
        let p = dir.join("t.pmtiles");
        std::fs::write(&p, bytes).unwrap();
        open(&p, "t".into()).unwrap()
    }

    #[test]
    fn tile_spans_and_tiles_from_synthetic_file() {
        use crate::pmtiles::{tile_id, tile_zxy};
        let dir = tempfile::tempdir().unwrap();
        let mut tiles: Vec<(u64, Vec<u8>)> = vec![
            (tile_id(0, 0, 0), b"null".to_vec()),
            (tile_id(1, 1, 0), b"eins".to_vec()),
            (tile_id(2, 2, 1), b"zwei".to_vec()),
            (tile_id(2, 3, 3), b"drei".to_vec()),
        ];
        tiles.sort();
        for leaf in [false, true] {
            let pack = pack_from(dir.path(), &crate::pmtiles::test_file(&tiles, leaf));
            let mut seen = Vec::new();
            let (mut raw, mut out) = (Vec::new(), Vec::new());
            pack.tile_spans(1..=2, &mut |s| {
                pack.read_tile(&s, &mut raw, &mut out).unwrap();
                seen.push((tile_zxy(s.tile_id).unwrap(), out.clone()));
                true
            })
            .unwrap();
            seen.sort();
            assert_eq!(
                seen,
                vec![
                    ((1, 1, 0), b"eins".to_vec()),
                    ((2, 2, 1), b"zwei".to_vec()),
                    ((2, 3, 3), b"drei".to_vec()),
                ],
                "Blattverzeichnis: {leaf}"
            );
            // Abbruch durch den Aufrufer.
            let mut n = 0;
            pack.tile_spans(0..=30, &mut |_| {
                n += 1;
                false
            })
            .unwrap();
            assert_eq!(n, 1);
        }
    }

    #[test]
    fn broken_directories_and_tiles_are_errors() {
        use crate::pmtiles::tile_id;
        let dir = tempfile::tempdir().unwrap();
        let tiles = vec![(tile_id(1, 0, 0), b"x".to_vec())];
        let good = crate::pmtiles::test_file(&tiles, true);
        let root = u64::from_le_bytes(good[8..16].try_into().unwrap()) as usize;
        let root_len = u64::from_le_bytes(good[16..24].try_into().unwrap()) as usize;

        // Wurzelverzeichnis zerstört (gzip kaputt).
        let mut b = good.clone();
        for x in &mut b[root + 10..root + root_len] {
            *x ^= 0x55;
        }
        let pack = pack_from(dir.path(), &b);
        assert!(pack.tile_spans(0..=5, &mut |_| true).is_err());

        // Kachel zeigt hinter das Dateiende: Fehler beim Lesen, keine Panik.
        let pack = pack_from(dir.path(), &good);
        let span = TileSpan {
            tile_id: 1,
            run_length: 1,
            offset: pack.len - 2,
            length: 100,
        };
        let (mut raw, mut out) = (Vec::new(), Vec::new());
        assert!(pack.read_tile(&span, &mut raw, &mut out).is_err());
        let huge = TileSpan {
            length: u32::MAX,
            offset: 0,
            ..span
        };
        assert!(
            pack.read_tile(&huge, &mut raw, &mut out).is_err(),
            "Obergrenze"
        );
        let bad = TileSpan {
            offset: 0,
            length: 10,
            ..span
        };
        assert!(
            pack.read_tile(&bad, &mut raw, &mut out).is_err(),
            "kein gzip"
        );

        // Blattverzeichnis verweist auf sich selbst (Endlosschleife) → Tiefenfehler.
        let lr = write_self_loop();
        let pack = pack_from(dir.path(), &lr);
        let err = pack.tile_spans(0..=5, &mut |_| true).unwrap_err();
        assert!(err.contains("verschachtelt"), "{err}");
    }

    /// Datei, deren Wurzel- und Blattverzeichnis auf dasselbe Blatt zeigen.
    fn write_self_loop() -> Vec<u8> {
        use crate::pmtiles::{write_directory, Entry};
        let leaf = write_directory(&[Entry {
            tile_id: 0,
            offset: 0,
            length: 0,
            run_length: 0,
        }]);
        let mut leaf = leaf;
        // Länge des Blattes in seinem eigenen Eintrag nachtragen (1 Byte reicht).
        let n = leaf.len() as u8;
        leaf = write_directory(&[Entry {
            tile_id: 0,
            offset: 0,
            length: u32::from(n),
            run_length: 0,
        }]);
        assert_eq!(leaf.len() as u8, n);
        let mut b = crate::pmtiles::test_header(1, 1 << 20);
        let off = HEADER_LEN as u64;
        let len = leaf.len() as u64;
        for (at, v) in [
            (8, off),
            (16, len),
            (24, off),
            (32, 0),
            (40, off),
            (48, len),
            (56, off + len),
            (64, 0),
        ] {
            b[at..at + 8].copy_from_slice(&v.to_le_bytes());
        }
        b[97] = 1;
        b.extend(leaf);
        b
    }
}
