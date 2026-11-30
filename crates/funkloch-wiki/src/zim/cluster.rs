//! Cluster: Blöcke mit mehreren Einträgen (Blobs), meist komprimiert.
//!
//! Aufbau (openZIM): ein Info-Byte (untere 4 Bit = Kompression, Bit 4 =
//! „extended“ mit 64-Bit-Offsets), danach – bei Kompression im entpackten
//! Teil – eine Offset-Liste und die Blobs. Der erste Offset gibt die Länge
//! der Offset-Liste an.
//!
//! - unkomprimiert (0/1): Blobs werden direkt aus der Datei gelesen, ohne den
//!   Cluster zu laden (wichtig für große Medien und Range-Anfragen)
//! - zlib (2): sehr alte Archive (flate2, reines Rust)
//! - bzip2 (3): nicht unterstützt → [`ZimError::TooOld`]
//! - xz/LZMA2 (4): ältere Archive (lzma-rs, reines Rust)
//! - zstd (5): aktuelle Archive (ruzstd, reines Rust)
//!
//! Entpackte Cluster landen in einem kleinen Zwischenspeicher mit fester
//! Obergrenze ([`CACHE_BYTES`], [`CACHE_ENTRIES`]).

use std::io::{self, BufReader, Read, Write};
use std::sync::Arc;

use super::error::{Result, ZimError};

/// Größte erlaubte Größe eines entpackten Clusters. Archive von libzim
/// nutzen etwa 1–8 MB; größere Werte deuten auf eine beschädigte Datei hin.
pub const MAX_CLUSTER_BYTES: usize = 128 * 1024 * 1024;
/// Obergrenze des Zwischenspeichers in Bytes.
pub const CACHE_BYTES: usize = 64 * 1024 * 1024;
/// Obergrenze des Zwischenspeichers in Clustern.
pub const CACHE_ENTRIES: usize = 24;

/// Kompressionsart eines Clusters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    /// Unkomprimiert.
    None,
    /// zlib (sehr alt).
    Zlib,
    /// xz/LZMA2.
    Xz,
    /// Zstandard.
    Zstd,
}

/// Info-Byte auswerten: (Kompression, extended).
pub fn parse_info(info: u8) -> Result<(Compression, bool)> {
    let extended = info & 0x10 != 0;
    let comp = match info & 0x0F {
        0 | 1 => Compression::None,
        2 => Compression::Zlib,
        3 => return Err(ZimError::TooOld("bzip2 compressed cluster")),
        4 => Compression::Xz,
        5 => Compression::Zstd,
        other => return Err(ZimError::corrupt(format!("unknown compression {other}"))),
    };
    Ok((comp, extended))
}

/// Schreibt höchstens `limit` Bytes in einen Vec; mehr ist ein Fehler.
struct Limited {
    out: Vec<u8>,
    limit: usize,
    exceeded: bool,
}

impl Write for Limited {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.out.len() + buf.len() > self.limit {
            self.exceeded = true;
            return Err(io::Error::other("cluster too large"));
        }
        self.out.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Entpackt die Daten eines Clusters (ohne Info-Byte).
pub fn decompress(comp: Compression, input: impl Read) -> Result<Vec<u8>> {
    let limit = MAX_CLUSTER_BYTES;
    let too_large = || ZimError::corrupt("decompressed cluster is too large");
    let mut out = Vec::new();
    match comp {
        Compression::None => {
            input.take(limit as u64 + 1).read_to_end(&mut out)?;
        }
        Compression::Zlib => {
            flate2::read::ZlibDecoder::new(input)
                .take(limit as u64 + 1)
                .read_to_end(&mut out)
                .map_err(|e| ZimError::corrupt(format!("zlib: {e}")))?;
        }
        Compression::Zstd => {
            let dec = ruzstd::decoding::StreamingDecoder::new(BufReader::new(input))
                .map_err(|e| ZimError::corrupt(format!("zstd: {e}")))?;
            dec.take(limit as u64 + 1)
                .read_to_end(&mut out)
                .map_err(|e| ZimError::corrupt(format!("zstd: {e}")))?;
        }
        Compression::Xz => {
            let mut sink = Limited {
                out: Vec::new(),
                limit,
                exceeded: false,
            };
            let mut reader = BufReader::new(input);
            if let Err(e) = lzma_rs::xz_decompress(&mut reader, &mut sink) {
                if sink.exceeded {
                    return Err(too_large());
                }
                return Err(ZimError::corrupt(format!("xz: {e}")));
            }
            out = sink.out;
        }
    }
    if out.len() > limit {
        return Err(too_large());
    }
    Ok(out)
}

/// Lage eines Blobs innerhalb der entpackten Cluster-Daten.
pub fn blob_range(data: &[u8], extended: bool, blob: u32) -> Result<(usize, usize)> {
    let size = if extended { 8 } else { 4 };
    let read = |i: usize| -> Result<u64> {
        let at = i
            .checked_mul(size)
            .ok_or_else(|| ZimError::corrupt("blob index overflow"))?;
        let b = data
            .get(at..at + size)
            .ok_or_else(|| ZimError::corrupt("blob offset outside of cluster"))?;
        Ok(if extended {
            u64::from_le_bytes(b.try_into().unwrap_or_default())
        } else {
            u64::from(u32::from_le_bytes(b.try_into().unwrap_or_default()))
        })
    };
    let first = read(0)?;
    if first < size as u64 * 2 || first % size as u64 != 0 || first > data.len() as u64 {
        return Err(ZimError::corrupt("invalid first blob offset"));
    }
    let count = first / size as u64 - 1;
    if u64::from(blob) >= count {
        return Err(ZimError::corrupt(format!(
            "blob {blob} not in cluster ({count} blobs)"
        )));
    }
    let start = read(blob as usize)?;
    let end = read(blob as usize + 1)?;
    if start < first || end < start || end > data.len() as u64 {
        return Err(ZimError::corrupt("blob offsets out of range"));
    }
    Ok((start as usize, end as usize))
}

/// Kleiner LRU-Zwischenspeicher für entpackte Cluster.
#[derive(Default)]
pub struct Cache {
    entries: Vec<(u32, Arc<Vec<u8>>, u64)>,
    bytes: usize,
    clock: u64,
}

impl Cache {
    /// Cluster holen (und als zuletzt benutzt markieren).
    pub fn get(&mut self, cluster: u32) -> Option<Arc<Vec<u8>>> {
        self.clock += 1;
        let clock = self.clock;
        self.entries
            .iter_mut()
            .find(|(n, _, _)| *n == cluster)
            .map(|e| {
                e.2 = clock;
                e.1.clone()
            })
    }

    /// Cluster ablegen; älteste Einträge fallen heraus, bis die Grenzen passen.
    pub fn put(&mut self, cluster: u32, data: Arc<Vec<u8>>) {
        if data.len() > CACHE_BYTES / 2 || self.entries.iter().any(|(n, _, _)| *n == cluster) {
            return;
        }
        while !self.entries.is_empty()
            && (self.entries.len() >= CACHE_ENTRIES || self.bytes + data.len() > CACHE_BYTES)
        {
            let oldest = self
                .entries
                .iter()
                .enumerate()
                .min_by_key(|(_, e)| e.2)
                .map(|(i, _)| i)
                .unwrap_or(0);
            let (_, d, _) = self.entries.swap_remove(oldest);
            self.bytes -= d.len();
        }
        self.clock += 1;
        self.bytes += data.len();
        self.entries.push((cluster, data, self.clock));
    }

    /// Belegter Speicher in Bytes.
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_byte() {
        assert_eq!(parse_info(0x01).unwrap(), (Compression::None, false));
        assert_eq!(parse_info(0x15).unwrap(), (Compression::Zstd, true));
        assert_eq!(parse_info(0x04).unwrap(), (Compression::Xz, false));
        assert!(matches!(parse_info(0x03), Err(ZimError::TooOld(_))));
        assert!(matches!(parse_info(0x09), Err(ZimError::Corrupt(_))));
    }

    #[test]
    fn blob_ranges_are_checked() {
        // Zwei Blobs: "ab" und "c"; Offsets 12, 14, 15.
        let mut d = Vec::new();
        for o in [12u32, 14, 15] {
            d.extend_from_slice(&o.to_le_bytes());
        }
        d.extend_from_slice(b"abc");
        assert_eq!(blob_range(&d, false, 0).unwrap(), (12, 14));
        assert_eq!(blob_range(&d, false, 1).unwrap(), (14, 15));
        assert!(blob_range(&d, false, 2).is_err());
        // Kaputter erster Offset.
        let mut bad = d.clone();
        bad[0] = 13;
        assert!(blob_range(&bad, false, 0).is_err());
        // Offset zeigt hinter das Ende.
        let mut bad = d.clone();
        bad[8] = 200;
        assert!(blob_range(&bad, false, 1).is_err());
        assert!(blob_range(&[], true, 0).is_err());
    }

    #[test]
    fn cache_is_bounded() {
        let mut c = Cache::default();
        for i in 0..(CACHE_ENTRIES as u32 + 5) {
            c.put(i, Arc::new(vec![0u8; 1024]));
        }
        assert!(c.get(0).is_none());
        assert!(c.get(CACHE_ENTRIES as u32 + 4).is_some());
        assert!(c.bytes() <= CACHE_BYTES);
        c.put(999, Arc::new(vec![0u8; CACHE_BYTES]));
        assert!(c.get(999).is_none());
    }

    #[test]
    fn decompress_limits_and_errors() {
        assert!(matches!(
            decompress(Compression::Zstd, &b"not zstd"[..]),
            Err(ZimError::Corrupt(_))
        ));
        assert!(matches!(
            decompress(Compression::Xz, &b"not xz"[..]),
            Err(ZimError::Corrupt(_))
        ));
        let packed = ruzstd::encoding::compress_to_vec(
            &b"hallo welt"[..],
            ruzstd::encoding::CompressionLevel::Fastest,
        );
        assert_eq!(
            decompress(Compression::Zstd, &packed[..]).unwrap(),
            b"hallo welt"
        );
    }
}
