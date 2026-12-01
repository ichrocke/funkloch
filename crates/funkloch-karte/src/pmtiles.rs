//! Kopf einer PMTiles-Datei (Version 3) lesen.
//!
//! Zum Anzeigen muss der Server die Kacheln nicht verstehen – das erledigt
//! pmtiles.js im Browser. Er liest den 127 Byte langen Kopf, um Ausdehnung,
//! Zoomstufen und Kacheltyp anzuzeigen und kaputte Dateien früh zu erkennen.
//! Für das Ortsverzeichnis ([`crate::orte`]) liest er außerdem Verzeichnisse
//! ([`parse_directory`]) und einzelne Kacheln.
//! Spezifikation: <https://github.com/protomaps/PMTiles/blob/main/spec/v3/spec.md>

use std::io::Read;

/// Länge des Kopfes in Byte.
pub const HEADER_LEN: usize = 127;

/// Art der Kacheln.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileType {
    /// Vektorkacheln (Mapbox Vector Tiles).
    Mvt,
    /// Rasterbilder.
    Png,
    /// Rasterbilder.
    Jpeg,
    /// Rasterbilder.
    Webp,
    /// Rasterbilder.
    Avif,
    /// Unbekannt.
    Unknown,
}

impl TileType {
    fn from_byte(b: u8) -> Self {
        match b {
            1 => Self::Mvt,
            2 => Self::Png,
            3 => Self::Jpeg,
            4 => Self::Webp,
            5 => Self::Avif,
            _ => Self::Unknown,
        }
    }

    /// Name für die Oberfläche und das JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mvt => "mvt",
            Self::Png => "png",
            Self::Jpeg => "jpeg",
            Self::Webp => "webp",
            Self::Avif => "avif",
            Self::Unknown => "unknown",
        }
    }

    /// Rasterkacheln (Bilder)?
    pub fn is_raster(self) -> bool {
        matches!(self, Self::Png | Self::Jpeg | Self::Webp | Self::Avif)
    }
}

/// Der Kopf einer PMTiles-Datei.
#[derive(Debug, Clone, PartialEq)]
pub struct Header {
    /// Wurzelverzeichnis (Offset, Länge).
    pub root_dir: (u64, u64),
    /// JSON-Metadaten (Offset, Länge).
    pub metadata: (u64, u64),
    /// Blattverzeichnisse (Offset, Länge).
    pub leaf_dirs: (u64, u64),
    /// Kacheldaten (Offset, Länge).
    pub tile_data: (u64, u64),
    /// Komprimierung von Verzeichnissen und Metadaten (0 unbekannt, 1 keine, 2 gzip …).
    pub internal_compression: u8,
    /// Komprimierung der Kacheln (Werte wie oben).
    pub tile_compression: u8,
    /// Art der Kacheln.
    pub tile_type: TileType,
    /// Kleinste Zoomstufe.
    pub min_zoom: u8,
    /// Größte Zoomstufe.
    pub max_zoom: u8,
    /// Ausdehnung: West, Süd, Ost, Nord (Grad).
    pub bounds: [f64; 4],
    /// Mittelpunkt: Länge, Breite (Grad).
    pub center: [f64; 2],
    /// Zoomstufe für den Mittelpunkt.
    pub center_zoom: u8,
}

/// Warum ein Kopf nicht gelesen werden konnte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeaderError {
    /// Datei kürzer als der Kopf.
    TooShort,
    /// Keine PMTiles-Datei.
    NotPmtiles,
    /// Andere Version als 3.
    Version(u8),
    /// Ein Bereich zeigt hinter das Dateiende (Datei unvollständig).
    Truncated,
    /// Unsinnige Werte (Zoomstufen, Koordinaten).
    Invalid,
}

impl std::fmt::Display for HeaderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooShort => write!(f, "Datei ist zu kurz"),
            Self::NotPmtiles => write!(f, "keine PMTiles-Datei"),
            Self::Version(v) => write!(f, "PMTiles-Version {v} wird nicht unterstützt (nur 3)"),
            Self::Truncated => write!(f, "Datei ist unvollständig"),
            Self::Invalid => write!(f, "Kopf enthält ungültige Werte"),
        }
    }
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

fn deg_at(b: &[u8], at: usize) -> f64 {
    f64::from(i32::from_le_bytes(b[at..at + 4].try_into().unwrap())) / 10_000_000.0
}

impl Header {
    /// Liest den Kopf aus den ersten Bytes der Datei und prüft ihn gegen die Dateilänge.
    pub fn parse(b: &[u8], file_len: u64) -> Result<Self, HeaderError> {
        if b.len() < 8 || &b[..7] != b"PMTiles" {
            return Err(if b.len() < 7 {
                HeaderError::TooShort
            } else {
                HeaderError::NotPmtiles
            });
        }
        if b[7] != 3 {
            return Err(HeaderError::Version(b[7]));
        }
        if b.len() < HEADER_LEN {
            return Err(HeaderError::TooShort);
        }
        let pair = |at: usize| (u64_at(b, at), u64_at(b, at + 8));
        let h = Header {
            root_dir: pair(8),
            metadata: pair(24),
            leaf_dirs: pair(40),
            tile_data: pair(56),
            internal_compression: b[97],
            tile_compression: b[98],
            tile_type: TileType::from_byte(b[99]),
            min_zoom: b[100],
            max_zoom: b[101],
            bounds: [
                deg_at(b, 102),
                deg_at(b, 106),
                deg_at(b, 110),
                deg_at(b, 114),
            ],
            center_zoom: b[118],
            center: [deg_at(b, 119), deg_at(b, 123)],
        };
        for (off, len) in [h.root_dir, h.metadata, h.leaf_dirs, h.tile_data] {
            match off.checked_add(len) {
                Some(end) if end <= file_len => {}
                _ => return Err(HeaderError::Truncated),
            }
        }
        let [w, s, e, n] = h.bounds;
        let lon_ok = |v: f64| (-180.0..=180.0).contains(&v);
        let lat_ok = |v: f64| (-90.0..=90.0).contains(&v);
        if h.min_zoom > h.max_zoom
            || h.max_zoom > 30
            || !(lon_ok(w) && lon_ok(e) && lat_ok(s) && lat_ok(n))
            || s > n
        {
            return Err(HeaderError::Invalid);
        }
        Ok(h)
    }

    /// Liegt die Ausdehnung praktisch über der ganzen Welt?
    pub fn is_world(&self) -> bool {
        let [w, s, e, n] = self.bounds;
        e - w >= 359.0 && n - s >= 160.0
    }
}

/// Entpackt die JSON-Metadaten (höchstens 1 MiB).
pub fn decode_metadata(raw: &[u8], compression: u8) -> Option<serde_json::Value> {
    const LIMIT: u64 = 1 << 20;
    let mut text = Vec::new();
    match compression {
        // 0 = unbekannt: wie unkomprimiert versuchen.
        0 | 1 => text.extend_from_slice(raw),
        2 => {
            flate2::read::GzDecoder::new(raw)
                .take(LIMIT)
                .read_to_end(&mut text)
                .ok()?;
        }
        _ => return None,
    }
    serde_json::from_slice(&text).ok()
}

/// Entfernt HTML-Auszeichnung aus einer Namensnennung (`<a href=…>&copy; OSM</a>` → `© OSM`).
pub fn plain_attribution(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&copy;", "©")
        .replace("&amp;", "&")
        .replace("&nbsp;", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Obergrenze für ein entpacktes Verzeichnis (Wurzel oder Blatt). Echte
/// Verzeichnisse sind wenige hundert KiB groß.
pub const MAX_DIRECTORY: u64 = 32 << 20;
/// Obergrenze für eine (komprimierte oder entpackte) Kachel. Protomaps-Kacheln
/// sind höchstens wenige MiB groß.
pub const MAX_TILE: u64 = 16 << 20;

/// Ein Eintrag eines Verzeichnisses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// Erste Kachelnummer (Hilbert-Nummer über alle Zoomstufen).
    pub tile_id: u64,
    /// Offset (relativ zu Kacheldaten bzw. Blattverzeichnissen).
    pub offset: u64,
    /// Länge in Byte.
    pub length: u32,
    /// Anzahl gleicher Kacheln ab `tile_id`; 0 = Verweis auf ein Blattverzeichnis.
    pub run_length: u32,
}

/// Fehler beim Lesen von Verzeichnissen und Kacheln.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataError {
    /// Komprimierung wird nicht unterstützt.
    Compression(u8),
    /// Entpacken fehlgeschlagen.
    Inflate,
    /// Größer als erlaubt.
    TooLarge,
    /// Unsinnige oder abgeschnittene Daten.
    Corrupt(&'static str),
}

impl std::fmt::Display for DataError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Compression(c) => write!(f, "Komprimierung {c} wird nicht unterstützt"),
            Self::Inflate => write!(f, "Daten lassen sich nicht entpacken"),
            Self::TooLarge => write!(f, "Daten sind unplausibel groß"),
            Self::Corrupt(what) => write!(f, "Daten sind beschädigt ({what})"),
        }
    }
}

/// Entpackt Verzeichnis- oder Kacheldaten (1 = keine, 2 = gzip; 0 = unbekannt
/// wird wie unkomprimiert behandelt), höchstens `limit` Byte.
pub fn decompress(
    raw: &[u8],
    compression: u8,
    limit: u64,
    out: &mut Vec<u8>,
) -> Result<(), DataError> {
    out.clear();
    match compression {
        0 | 1 => {
            if raw.len() as u64 > limit {
                return Err(DataError::TooLarge);
            }
            out.extend_from_slice(raw);
        }
        2 => {
            let mut dec = flate2::read::GzDecoder::new(raw).take(limit + 1);
            dec.read_to_end(out).map_err(|_| DataError::Inflate)?;
            if out.len() as u64 > limit {
                return Err(DataError::TooLarge);
            }
        }
        c => return Err(DataError::Compression(c)),
    }
    Ok(())
}

/// Liest eine Varint (LEB128, höchstens 64 Bit).
pub fn varint(b: &[u8], pos: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *b.get(*pos)?;
        *pos += 1;
        v |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Zerlegt ein entpacktes Verzeichnis.
pub fn parse_directory(b: &[u8]) -> Result<Vec<Entry>, DataError> {
    let bad = DataError::Corrupt;
    let mut pos = 0;
    let n = varint(b, &mut pos).ok_or(bad("Anzahl"))?;
    // Jeder Eintrag braucht mindestens 4 Byte: Anzahl gegen die Länge prüfen,
    // bevor Speicher reserviert wird.
    if n > (b.len() as u64) / 4 + 1 {
        return Err(bad("Anzahl"));
    }
    let n = n as usize;
    let mut e = vec![
        Entry {
            tile_id: 0,
            offset: 0,
            length: 0,
            run_length: 0
        };
        n
    ];
    let mut id = 0u64;
    for x in &mut e {
        id = id
            .checked_add(varint(b, &mut pos).ok_or(bad("Kachelnummer"))?)
            .ok_or(bad("Kachelnummer"))?;
        x.tile_id = id;
    }
    for x in &mut e {
        x.run_length = u32::try_from(varint(b, &mut pos).ok_or(bad("Wiederholung"))?)
            .map_err(|_| bad("Wiederholung"))?;
    }
    for x in &mut e {
        x.length =
            u32::try_from(varint(b, &mut pos).ok_or(bad("Länge"))?).map_err(|_| bad("Länge"))?;
    }
    for i in 0..n {
        let v = varint(b, &mut pos).ok_or(bad("Offset"))?;
        e[i].offset = if v == 0 && i > 0 {
            e[i - 1]
                .offset
                .checked_add(u64::from(e[i - 1].length))
                .ok_or(bad("Offset"))?
        } else {
            v.checked_sub(1).ok_or(bad("Offset"))?
        };
    }
    if pos != b.len() {
        return Err(bad("Restbytes"));
    }
    Ok(e)
}

/// Erste Kachelnummer der Zoomstufe `z` (= Anzahl Kacheln aller kleineren Stufen).
pub fn zoom_start(z: u8) -> u64 {
    ((1u64 << (2 * u32::from(z))) - 1) / 3
}

/// Kachelnummer → (z, x, y). `None` jenseits von Zoomstufe 31.
pub fn tile_zxy(id: u64) -> Option<(u8, u32, u32)> {
    let mut z = 0u8;
    while z < 31 && zoom_start(z + 1) <= id {
        z += 1;
    }
    if z >= 31 {
        return None;
    }
    let mut t = id - zoom_start(z);
    let (mut x, mut y) = (0u32, 0u32);
    let mut s = 1u32;
    while s < (1u32 << z) {
        let rx = 1 & (t / 2) as u32;
        let ry = 1 & (t ^ u64::from(rx)) as u32;
        if ry == 0 {
            if rx == 1 {
                x = s - 1 - x;
                y = s - 1 - y;
            }
            std::mem::swap(&mut x, &mut y);
        }
        x += s * rx;
        y += s * ry;
        t /= 4;
        s *= 2;
    }
    Some((z, x, y))
}

/// (z, x, y) → Kachelnummer (Umkehrung von [`tile_zxy`]).
#[cfg(test)]
pub fn tile_id(z: u8, x: u32, y: u32) -> u64 {
    let n = 1u32 << z;
    let (mut x, mut y) = (x, y);
    let mut d = 0u64;
    let mut s = n / 2;
    while s > 0 {
        let rx = u32::from(x & s > 0);
        let ry = u32::from(y & s > 0);
        d += u64::from(s) * u64::from(s) * u64::from((3 * rx) ^ ry);
        if ry == 0 {
            if rx == 1 {
                x = n - 1 - x;
                y = n - 1 - y;
            }
            std::mem::swap(&mut x, &mut y);
        }
        s /= 2;
    }
    zoom_start(z) + d
}

/// Schreibt ein Verzeichnis (für Tests und synthetische Dateien).
#[cfg(test)]
pub fn write_directory(e: &[Entry]) -> Vec<u8> {
    fn put(out: &mut Vec<u8>, mut v: u64) {
        while v >= 0x80 {
            out.push((v as u8) | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
    }
    let mut out = Vec::new();
    put(&mut out, e.len() as u64);
    let mut last = 0;
    for x in e {
        put(&mut out, x.tile_id - last);
        last = x.tile_id;
    }
    for x in e {
        put(&mut out, u64::from(x.run_length));
    }
    for x in e {
        put(&mut out, u64::from(x.length));
    }
    for (i, x) in e.iter().enumerate() {
        let follows = i > 0 && x.offset == e[i - 1].offset + u64::from(e[i - 1].length);
        put(&mut out, if follows { 0 } else { x.offset + 1 });
    }
    out
}

/// Baut eine vollständige PMTiles-Datei mit gzip-komprimierten Vektorkacheln
/// (für Tests). `tiles`: (Kachelnummer, entpackter Inhalt), aufsteigend.
/// Mit `leaf` stehen die Einträge in einem Blattverzeichnis.
#[cfg(test)]
pub fn test_file(tiles: &[(u64, Vec<u8>)], leaf: bool) -> Vec<u8> {
    use std::io::Write;
    let gz = |b: &[u8]| {
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        e.write_all(b).unwrap();
        e.finish().unwrap()
    };
    let mut data = Vec::new();
    let mut entries = Vec::new();
    for (id, t) in tiles {
        let c = gz(t);
        entries.push(Entry {
            tile_id: *id,
            offset: data.len() as u64,
            length: c.len() as u32,
            run_length: 1,
        });
        data.extend(c);
    }
    let (root, leaves) = if leaf {
        let l = gz(&write_directory(&entries));
        let r = vec![Entry {
            tile_id: entries.first().map_or(0, |e| e.tile_id),
            offset: 0,
            length: l.len() as u32,
            run_length: 0,
        }];
        (gz(&write_directory(&r)), l)
    } else {
        (gz(&write_directory(&entries)), Vec::new())
    };
    let meta = gz(b"{}");
    let mut b = test_header(1, 1 << 20);
    let root_off = HEADER_LEN as u64;
    let meta_off = root_off + root.len() as u64;
    let leaf_off = meta_off + meta.len() as u64;
    let data_off = leaf_off + leaves.len() as u64;
    for (at, v) in [
        (8, root_off),
        (16, root.len() as u64),
        (24, meta_off),
        (32, meta.len() as u64),
        (40, leaf_off),
        (48, leaves.len() as u64),
        (56, data_off),
        (64, data.len() as u64),
    ] {
        b[at..at + 8].copy_from_slice(&v.to_le_bytes());
    }
    b[97] = 2;
    b[98] = 2;
    b.extend(root);
    b.extend(meta);
    b.extend(leaves);
    b.extend(data);
    b
}

/// Baut einen gültigen Kopf (für Tests und Testdateien).
#[cfg(test)]
pub fn test_header(tile_type: u8, file_len: u64) -> Vec<u8> {
    let mut b = Vec::with_capacity(HEADER_LEN);
    b.extend_from_slice(b"PMTiles");
    b.push(3);
    let used = HEADER_LEN as u64;
    for v in [used, 0, used, 0, used, 0, used, file_len - used, 0, 0, 0] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(&[1, 1, 2, tile_type, 0, 14]);
    for v in [84_000_000i32, 519_500_000, 86_200_000, 520_800_000] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.push(12);
    for v in [85_100_000i32, 520_150_000] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    assert_eq!(b.len(), HEADER_LEN);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_header() {
        let b = test_header(1, 1000);
        let h = Header::parse(&b, 1000).unwrap();
        assert_eq!(h.tile_type, TileType::Mvt);
        assert_eq!((h.min_zoom, h.max_zoom, h.center_zoom), (0, 14, 12));
        assert!((h.bounds[0] - 8.4).abs() < 1e-9);
        assert!((h.bounds[3] - 52.08).abs() < 1e-9);
        assert!((h.center[1] - 52.015).abs() < 1e-9);
        assert!(!h.is_world());
    }

    #[test]
    fn rejects_bad_files() {
        assert_eq!(Header::parse(b"PMT", 3), Err(HeaderError::TooShort));
        assert_eq!(
            Header::parse(b"<html>hallo</html>", 18),
            Err(HeaderError::NotPmtiles)
        );
        let mut b = test_header(1, 1000);
        b[7] = 2;
        assert_eq!(Header::parse(&b, 1000), Err(HeaderError::Version(2)));
        // Kacheldaten zeigen hinter das Dateiende.
        let b = test_header(1, 1000);
        assert_eq!(Header::parse(&b, 999), Err(HeaderError::Truncated));
        // Überlauf bei Offset + Länge.
        let mut b = test_header(1, 1000);
        b[56..64].copy_from_slice(&u64::MAX.to_le_bytes());
        assert_eq!(Header::parse(&b, 1000), Err(HeaderError::Truncated));
        let mut b = test_header(1, 1000);
        b[100] = 20; // min_zoom > max_zoom
        assert_eq!(Header::parse(&b, 1000), Err(HeaderError::Invalid));
    }

    #[test]
    fn large_offsets_beyond_4_gib() {
        // Kacheldaten zwischen 5 GiB und 6 GiB: muss mit u64 gerechnet werden.
        let len = 6u64 << 30;
        let mut b = test_header(1, len);
        b[56..64].copy_from_slice(&(5u64 << 30).to_le_bytes());
        b[64..72].copy_from_slice(&(1u64 << 30).to_le_bytes());
        let h = Header::parse(&b, len).unwrap();
        assert_eq!(h.tile_data, (5 << 30, 1 << 30));
        assert_eq!(Header::parse(&b, len - 1), Err(HeaderError::Truncated));
    }

    #[test]
    fn metadata_and_attribution() {
        use std::io::Write;
        let json = br#"{"attribution":"<a href=\"https://www.openstreetmap.org/copyright\" target=\"_blank\">&copy; OpenStreetMap</a>"}"#;
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        enc.write_all(json).unwrap();
        let gz = enc.finish().unwrap();
        let v = decode_metadata(&gz, 2).unwrap();
        let a = plain_attribution(v["attribution"].as_str().unwrap());
        assert_eq!(a, "© OpenStreetMap");
        assert!(decode_metadata(json, 1).is_some());
        assert!(decode_metadata(b"kaputt", 2).is_none());
    }

    #[test]
    fn hilbert_ids_roundtrip() {
        assert_eq!(tile_id(0, 0, 0), 0);
        assert_eq!(tile_id(1, 0, 0), 1);
        assert_eq!(tile_id(1, 0, 1), 2);
        assert_eq!(tile_id(1, 1, 1), 3);
        assert_eq!(tile_id(1, 1, 0), 4);
        assert_eq!(tile_id(2, 0, 0), 5);
        for z in 0..8u8 {
            for x in 0..(1u32 << z) {
                for y in 0..(1u32 << z) {
                    assert_eq!(tile_zxy(tile_id(z, x, y)), Some((z, x, y)));
                }
            }
        }
        let big = tile_id(20, 549_000, 345_000);
        assert_eq!(tile_zxy(big), Some((20, 549_000, 345_000)));
        assert_eq!(tile_zxy(u64::MAX), None);
    }

    #[test]
    fn directory_roundtrip_and_errors() {
        let e = vec![
            Entry {
                tile_id: 0,
                offset: 0,
                length: 10,
                run_length: 1,
            },
            Entry {
                tile_id: 1,
                offset: 10,
                length: 5,
                run_length: 3,
            },
            Entry {
                tile_id: 7,
                offset: 100,
                length: 7,
                run_length: 0,
            },
        ];
        let raw = write_directory(&e);
        assert_eq!(parse_directory(&raw).unwrap(), e);
        // Abgeschnitten, angehängter Müll, unsinnige Anzahl, leere Eingabe.
        for cut in 0..raw.len() {
            assert!(parse_directory(&raw[..cut]).is_err(), "{cut}");
        }
        let mut long = raw.clone();
        long.push(0);
        assert!(parse_directory(&long).is_err());
        assert!(parse_directory(&[0xff, 0xff, 0xff, 0xff, 0x0f]).is_err());
        assert!(parse_directory(&[0xff; 20]).is_err());
        // gzip mit Obergrenze.
        use std::io::Write;
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        enc.write_all(&raw).unwrap();
        let gz = enc.finish().unwrap();
        let mut out = Vec::new();
        decompress(&gz, 2, 1000, &mut out).unwrap();
        assert_eq!(out, raw);
        assert_eq!(decompress(&gz, 2, 3, &mut out), Err(DataError::TooLarge));
        assert_eq!(
            decompress(b"kaputt", 2, 1000, &mut out),
            Err(DataError::Inflate)
        );
        assert_eq!(
            decompress(&gz, 3, 1000, &mut out),
            Err(DataError::Compression(3))
        );
    }
}
