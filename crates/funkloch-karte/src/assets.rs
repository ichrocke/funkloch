//! Eingebettete Dateien (beim Bauen gzip-komprimiert, siehe `build.rs`).

use std::io::Read;

/// Eine eingebettete Datei.
#[derive(Debug)]
pub struct Asset {
    /// Adresse ohne führenden Schrägstrich, z. B. `static/app.js`.
    pub path: &'static str,
    /// Medientyp.
    pub mime: &'static str,
    /// Inhalt, gzip-komprimiert.
    pub gz: &'static [u8],
    /// Länge des unkomprimierten Inhalts.
    pub len: usize,
    /// ETag (Fingerabdruck des Inhalts).
    pub etag: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/assets.rs"));

/// Sucht eine eingebettete Datei.
pub fn find(path: &str) -> Option<&'static Asset> {
    ASSETS.iter().find(|a| a.path == path)
}

impl Asset {
    /// Unkomprimierter Inhalt (für Browser ohne gzip und für Tests).
    pub fn raw(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.len);
        flate2::read::GzDecoder::new(self.gz)
            .read_to_end(&mut out)
            .expect("eingebettete Datei ist gültiges gzip");
        out
    }
}

/// Lizenzhinweise zu allen eingebetteten Fremdbestandteilen.
pub const THIRD_PARTY: &str = include_str!("../assets/THIRD-PARTY.txt");

/// Schriften, die für die Beschriftung mitgeliefert werden.
pub const FONT_REGULAR: &str = "Noto Sans Regular";
/// Halbfette Schrift für wichtige Orte.
pub const FONT_MEDIUM: &str = "Noto Sans Medium";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_assets_decompress_to_their_length() {
        assert!(ASSETS.len() >= 6);
        for a in ASSETS {
            assert_eq!(a.raw().len(), a.len, "{}", a.path);
            // WOFF2 ist schon komprimiert, gzip spart dort nichts.
            assert!(
                a.gz.len() < a.len || a.len < 64 || a.path.ends_with(".woff2"),
                "{} spart Platz",
                a.path
            );
        }
        assert!(find("static/maplibre-gl.mjs").is_some());
        assert!(find("static/maplibre-gl-worker.mjs").is_some());
        assert!(find("static/pmtiles.js").is_some());
        assert!(find("static/oberflaeche/barlow-400.woff2").is_some());
        assert!(find("static/oberflaeche/OFL-Barlow.txt").is_some());
        assert!(find(&format!("schriften/{FONT_REGULAR}/0-255.pbf")).is_some());
        assert!(find(&format!("schriften/{FONT_MEDIUM}/0-255.pbf")).is_some());
    }
}
