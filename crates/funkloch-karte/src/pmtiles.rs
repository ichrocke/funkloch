//! Kopf einer PMTiles-Datei (Version 3) lesen.
//!
//! Der Server muss die Kacheln selbst nicht verstehen – das erledigt
//! pmtiles.js im Browser. Er liest nur den 127 Byte langen Kopf, um Ausdehnung,
//! Zoomstufen und Kacheltyp anzuzeigen und kaputte Dateien früh zu erkennen.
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
}
