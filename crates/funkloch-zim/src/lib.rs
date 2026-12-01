//! Schreibt ZIM-Archive im aktuellen openZIM-Format (v6.1, Namensräume `C`/`M`/`W`/`X`).
//!
//! Gedacht für kleine, selbst erstellte Inhaltspakete (z. B. das Notfall-Paket,
//! siehe `docs/notfall.md`) und für Tests. Das Archiv entsteht vollständig im
//! Speicher – für einige Megabyte genau richtig, für Wikipedia-Größen nicht.
//!
//! Was geschrieben wird (vgl. <https://wiki.openzim.org/wiki/ZIM_file_format>):
//! - Header v6.1 mit Hauptseite, Zeiger auf den Titelindex und MD5-Prüfsumme
//!   am Dateiende (über alle Bytes davor)
//! - Inhalte in `C/…`, Metadaten in `M/…` (`M/Counter` wird selbst ergänzt),
//!   `W/mainPage` als Weiterleitung auf die Hauptseite
//! - Titelindizes `X/listing/titleOrdered/v0` (alle Einträge; darauf zeigt auch
//!   der Header) und `X/listing/titleOrdered/v1` (nur Artikel und ihre
//!   Weiterleitungen – Funkloch Wiki sucht darin)
//! - Text (HTML, CSS, Metadaten) in zstd-komprimierten Clustern, Bilder und
//!   Indizes in unkomprimierten Clustern
//!
//! Die Ausgabe hängt nur von den Eingaben ab (keine Uhrzeit, kein Zufall):
//! gleiche Eingabe → gleiche Bytes. Die UUID im Header wird aus dem Inhalt
//! abgeleitet.
//!
//! Bewusst nicht unterstützt: Volltextindex (Xapian), alte Namensräume
//! (`A`/`I`/`-`), 64-Bit-Cluster, Archive größer als der Arbeitsspeicher.

mod md5;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

pub use md5::{md5, Md5};

/// Kennung am Dateianfang („ZIM\x04“).
const MAGIC: u32 = 0x044D_495A;
/// Länge des Headers.
const HEADER_LEN: usize = 80;
/// MIME-Typ der Titelindizes.
pub const MIME_LISTING: &str = "application/octet-stream+zimlisting";
/// MIME-Typ von Text-Metadaten.
pub const MIME_TEXT: &str = "text/plain;charset=utf-8";
/// Standardgröße eines komprimierten Clusters (unkomprimiert gemessen).
pub const DEFAULT_CLUSTER_BYTES: usize = 1 << 20;

/// Fehler beim Zusammenstellen eines Archivs.
#[derive(Debug)]
pub enum WriteError {
    /// Leerer oder ungültiger Pfad.
    BadPath(String),
    /// Ein Pfad kommt zweimal vor.
    Duplicate(String),
    /// Weiterleitung auf einen Pfad, den es nicht gibt (oder auf eine Weiterleitung).
    BadRedirect {
        /// Pfad der Weiterleitung.
        from: String,
        /// Ziel.
        to: String,
    },
    /// Die Hauptseite fehlt oder ist kein Artikel.
    BadMainPage(String),
    /// Das Archiv wäre zu groß für dieses einfache Format.
    TooLarge,
    /// Schreiben der Datei.
    Io(std::io::Error),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadPath(p) => write!(f, "ungültiger Pfad: {p:?}"),
            Self::Duplicate(p) => write!(f, "Pfad doppelt: {p}"),
            Self::BadRedirect { from, to } => {
                write!(
                    f,
                    "Weiterleitung {from} → {to}: Ziel fehlt oder ist selbst eine Weiterleitung"
                )
            }
            Self::BadMainPage(p) => write!(f, "Hauptseite {p} fehlt oder ist kein Artikel"),
            Self::TooLarge => write!(f, "Archiv zu groß"),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for WriteError {}

/// Inhalt eines Eintrags.
#[derive(Clone, Debug)]
enum Body {
    Data { mime: String, data: Vec<u8> },
    Redirect { target: String },
}

#[derive(Clone, Debug)]
struct Item {
    ns: u8,
    path: String,
    title: String,
    body: Body,
    /// Erscheint im Artikel-Titelindex (`v1`).
    front: bool,
}

impl Item {
    fn title_key(&self) -> &str {
        if self.title.is_empty() {
            &self.path
        } else {
            &self.title
        }
    }
    fn mime(&self) -> Option<&str> {
        match &self.body {
            Body::Data { mime, .. } => Some(mime),
            Body::Redirect { .. } => None,
        }
    }
}

/// Stellt ein ZIM-Archiv zusammen.
///
/// ```
/// let mut z = funkloch_zim::ZimWriter::new();
/// z.add_article("start", "Start", "<!doctype html><title>Start</title><p>Hallo</p>");
/// z.add_redirect("Beginn", "Beginn", "start");
/// z.add_metadata("Title", "Beispiel");
/// z.set_main_page("start");
/// let bytes = z.finish().unwrap();
/// assert_eq!(&bytes[..4], b"ZIM\x04");
/// ```
#[derive(Clone, Debug)]
pub struct ZimWriter {
    items: Vec<Item>,
    main_page: Option<String>,
    cluster_bytes: usize,
    compress: bool,
}

impl Default for ZimWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl ZimWriter {
    /// Leeres Archiv.
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            main_page: None,
            cluster_bytes: DEFAULT_CLUSTER_BYTES,
            compress: true,
        }
    }

    /// Text unkomprimiert ablegen (Standard: zstd).
    pub fn without_compression(mut self) -> Self {
        self.compress = false;
        self
    }

    /// Größe der komprimierten Cluster (unkomprimiert gemessen, mindestens 1 Byte).
    pub fn cluster_bytes(mut self, bytes: usize) -> Self {
        self.cluster_bytes = bytes.max(1);
        self
    }

    /// HTML-Artikel unter `C/<path>` (erscheint in der Titelsuche).
    pub fn add_article(&mut self, path: &str, title: &str, html: impl Into<Vec<u8>>) {
        self.push(b'C', path, title, "text/html", html.into(), true);
    }

    /// Sonstige Datei unter `C/<path>` (CSS, Bilder …; nicht in der Titelsuche).
    pub fn add_file(&mut self, path: &str, mime: &str, data: impl Into<Vec<u8>>) {
        self.push(b'C', path, "", mime, data.into(), false);
    }

    /// Weiterleitung `C/<path>` → `C/<target>` (erscheint in der Titelsuche).
    pub fn add_redirect(&mut self, path: &str, title: &str, target: &str) {
        self.items.push(Item {
            ns: b'C',
            path: path.to_string(),
            title: title.to_string(),
            body: Body::Redirect {
                target: target.to_string(),
            },
            front: true,
        });
    }

    /// Text-Metadatum `M/<name>` (UTF-8).
    pub fn add_metadata(&mut self, name: &str, value: &str) {
        self.push(b'M', name, "", MIME_TEXT, value.as_bytes().to_vec(), false);
    }

    /// Metadatum mit eigenem MIME-Typ (z. B. `Illustration_48x48@1` als PNG).
    pub fn add_metadata_bytes(&mut self, name: &str, mime: &str, data: impl Into<Vec<u8>>) {
        self.push(b'M', name, "", mime, data.into(), false);
    }

    /// Hauptseite (Pfad in `C`).
    pub fn set_main_page(&mut self, path: &str) {
        self.main_page = Some(path.to_string());
    }

    fn push(&mut self, ns: u8, path: &str, title: &str, mime: &str, data: Vec<u8>, front: bool) {
        self.items.push(Item {
            ns,
            path: path.to_string(),
            title: title.to_string(),
            body: Body::Data {
                mime: mime.to_string(),
                data,
            },
            front,
        });
    }

    /// Schreibt das Archiv in eine Datei.
    pub fn write_to(self, path: &Path) -> Result<(), WriteError> {
        let bytes = self.finish()?;
        std::fs::write(path, bytes).map_err(WriteError::Io)
    }

    /// Erzeugt die Bytes des Archivs.
    pub fn finish(self) -> Result<Vec<u8>, WriteError> {
        let ZimWriter {
            mut items,
            main_page,
            cluster_bytes,
            compress,
        } = self;

        // Prüfen: Pfade, Doppelte, Weiterleitungen, Hauptseite.
        let mut seen = BTreeSet::new();
        for it in &items {
            if it.path.is_empty() || it.path.contains('\0') || it.title.contains('\0') {
                return Err(WriteError::BadPath(it.path.clone()));
            }
            if !seen.insert((it.ns, it.path.clone())) {
                return Err(WriteError::Duplicate(format!(
                    "{}/{}",
                    it.ns as char, it.path
                )));
            }
        }
        let is_data = |items: &[Item], ns: u8, p: &str| {
            items
                .iter()
                .any(|i| i.ns == ns && i.path == p && matches!(i.body, Body::Data { .. }))
        };
        for it in &items {
            if let Body::Redirect { target } = &it.body {
                if !is_data(&items, it.ns, target) {
                    return Err(WriteError::BadRedirect {
                        from: it.path.clone(),
                        to: target.clone(),
                    });
                }
            }
        }
        if let Some(m) = &main_page {
            let ok = items.iter().any(|i| {
                i.ns == b'C' && &i.path == m && i.mime().is_some_and(|x| x.starts_with("text/html"))
            });
            if !ok {
                return Err(WriteError::BadMainPage(m.clone()));
            }
            items.push(Item {
                ns: b'W',
                path: "mainPage".into(),
                title: String::new(),
                body: Body::Redirect { target: m.clone() },
                front: false,
            });
        }

        // M/Counter: Anzahl der Inhalte je MIME-Typ (wie libzim).
        if !items.iter().any(|i| i.ns == b'M' && i.path == "Counter") {
            let mut counter: BTreeMap<&str, usize> = BTreeMap::new();
            for it in &items {
                if it.ns == b'C' {
                    if let Some(m) = it.mime() {
                        *counter.entry(m).or_default() += 1;
                    }
                }
            }
            let text = counter
                .iter()
                .map(|(m, n)| format!("{m}={n}"))
                .collect::<Vec<_>>()
                .join(";");
            items.push(Item {
                ns: b'M',
                path: "Counter".into(),
                title: String::new(),
                body: Body::Data {
                    mime: MIME_TEXT.into(),
                    data: text.into_bytes(),
                },
                front: false,
            });
        }

        // Titelindizes als Platzhalter (Größe steht schon fest).
        let front_count = items.iter().filter(|i| i.front).count();
        let total = items.len() + 2;
        for (name, len) in [("v0", total), ("v1", front_count)] {
            items.push(Item {
                ns: b'X',
                path: format!("listing/titleOrdered/{name}"),
                title: String::new(),
                body: Body::Data {
                    mime: MIME_LISTING.into(),
                    data: vec![0; len * 4],
                },
                front: false,
            });
        }
        if items.len() > u32::MAX as usize - 1 {
            return Err(WriteError::TooLarge);
        }

        // Feste Reihenfolge: nach (Namensraum, Pfad).
        items.sort_by(|a, b| (a.ns, a.path.as_bytes()).cmp(&(b.ns, b.path.as_bytes())));

        // Titelreihenfolge (bei gleichem Titel nach Pfad, damit eindeutig).
        let mut by_title: Vec<u32> = (0..items.len() as u32).collect();
        by_title.sort_by(|&a, &b| {
            let (x, y) = (&items[a as usize], &items[b as usize]);
            (x.ns, x.title_key().as_bytes(), x.path.as_bytes()).cmp(&(
                y.ns,
                y.title_key().as_bytes(),
                y.path.as_bytes(),
            ))
        });
        let v0: Vec<u8> = by_title.iter().flat_map(|i| i.to_le_bytes()).collect();
        let v1: Vec<u8> = by_title
            .iter()
            .filter(|&&i| items[i as usize].front)
            .flat_map(|i| i.to_le_bytes())
            .collect();
        for (name, data) in [("v0", v0), ("v1", v1)] {
            let i = index_of(&items, b'X', &format!("listing/titleOrdered/{name}")) as usize;
            if let Body::Data { data: d, .. } = &mut items[i].body {
                *d = data;
            }
        }

        // MIME-Liste (sortiert).
        let mimes: Vec<String> = items
            .iter()
            .filter_map(|i| i.mime().map(str::to_string))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();

        // Cluster: Text komprimiert, Bilder/Indizes roh. Je Eintrag (Cluster, Blob).
        let raw = |it: &Item| {
            it.ns == b'X'
                || it
                    .mime()
                    .is_some_and(|m| m.starts_with("image/") && !m.starts_with("image/svg"))
        };
        let mut clusters: Vec<ClusterBuf> = Vec::new();
        let mut place: Vec<Option<(u32, u32)>> = vec![None; items.len()];
        let mut open_text: Option<usize> = None;
        let mut open_raw: Option<usize> = None;
        for (idx, it) in items.iter().enumerate() {
            let Body::Data { data, .. } = &it.body else {
                continue;
            };
            let is_raw = raw(it);
            let slot = if is_raw {
                &mut open_raw
            } else {
                &mut open_text
            };
            let need_new = match *slot {
                Some(c) => {
                    let cl = &clusters[c];
                    !cl.blobs.is_empty() && cl.bytes + data.len() > cluster_bytes
                }
                None => true,
            };
            if need_new {
                clusters.push(ClusterBuf {
                    compressed: !is_raw && compress,
                    blobs: Vec::new(),
                    bytes: 0,
                });
                *slot = Some(clusters.len() - 1);
            }
            let c = slot.expect("gesetzt");
            let cl = &mut clusters[c];
            place[idx] = Some((c as u32, cl.blobs.len() as u32));
            cl.bytes += data.len();
            cl.blobs.push(idx);
        }
        let encoded: Vec<(Vec<u8>, Vec<u64>)> = clusters
            .iter()
            .map(|c| encode_cluster(c, &items))
            .collect::<Result<_, _>>()?;

        // Verzeichniseinträge.
        let mut dirents: Vec<Vec<u8>> = Vec::with_capacity(items.len());
        for (idx, it) in items.iter().enumerate() {
            let mut d = Vec::with_capacity(16 + it.path.len() + it.title.len());
            match &it.body {
                Body::Data { mime, .. } => {
                    let m = mimes.iter().position(|x| x == mime).expect("in Liste") as u16;
                    d.extend_from_slice(&m.to_le_bytes());
                    d.push(0); // Parameterlänge
                    d.push(it.ns);
                    d.extend_from_slice(&0u32.to_le_bytes()); // Revision
                    let (c, b) = place[idx].expect("Daten haben einen Platz");
                    d.extend_from_slice(&c.to_le_bytes());
                    d.extend_from_slice(&b.to_le_bytes());
                }
                Body::Redirect { target } => {
                    d.extend_from_slice(&0xFFFFu16.to_le_bytes());
                    d.push(0);
                    d.push(it.ns);
                    d.extend_from_slice(&0u32.to_le_bytes());
                    let t_ns = if it.ns == b'W' { b'C' } else { it.ns };
                    d.extend_from_slice(&index_of(&items, t_ns, target).to_le_bytes());
                }
            }
            d.extend_from_slice(it.path.as_bytes());
            d.push(0);
            if it.title != it.path {
                d.extend_from_slice(it.title.as_bytes());
            }
            d.push(0);
            dirents.push(d);
        }

        // Aufteilung der Datei.
        let mut mime_list = Vec::new();
        for m in &mimes {
            mime_list.extend_from_slice(m.as_bytes());
            mime_list.push(0);
        }
        mime_list.push(0);
        let n = items.len() as u64;
        let mime_pos = HEADER_LEN as u64;
        let path_ptr_pos = mime_pos + mime_list.len() as u64;
        let mut pos = path_ptr_pos + 8 * n;
        let mut dirent_offsets = Vec::with_capacity(dirents.len());
        for d in &dirents {
            dirent_offsets.push(pos);
            pos += d.len() as u64;
        }
        let mut cluster_offsets = Vec::with_capacity(encoded.len());
        for (c, _) in &encoded {
            cluster_offsets.push(pos);
            pos += c.len() as u64;
        }
        let cluster_ptr_pos = pos;
        let checksum_pos = cluster_ptr_pos + 8 * encoded.len() as u64;
        if checksum_pos > u32::MAX as u64 {
            // Einfache (32-Bit-)Cluster: Blob-Offsets müssen in 32 Bit passen.
            return Err(WriteError::TooLarge);
        }
        // Der Header zeigt (wie bei libzim) auf die Daten von titleOrdered/v0.
        let v0_idx = index_of(&items, b'X', "listing/titleOrdered/v0") as usize;
        let (v0_cluster, v0_blob) = place[v0_idx].expect("v0 hat Daten");
        let (_, offsets) = &encoded[v0_cluster as usize];
        let title_ptr_pos = cluster_offsets[v0_cluster as usize] + 1 + offsets[v0_blob as usize];
        let main = main_page
            .as_deref()
            .map(|m| index_of(&items, b'C', m))
            .unwrap_or(u32::MAX);

        // UUID aus dem Inhalt: gleiche Eingabe → gleiche Datei.
        let mut h = Md5::new();
        for d in &dirents {
            h.update(d);
        }
        for (c, _) in &encoded {
            h.update(c);
        }
        let uuid = h.finish();

        let mut f = Vec::with_capacity(checksum_pos as usize + 16);
        f.extend_from_slice(&MAGIC.to_le_bytes());
        f.extend_from_slice(&6u16.to_le_bytes()); // Hauptversion
        f.extend_from_slice(&1u16.to_le_bytes()); // Unterversion 1: neue Namensräume
        f.extend_from_slice(&uuid);
        f.extend_from_slice(&(n as u32).to_le_bytes());
        f.extend_from_slice(&(encoded.len() as u32).to_le_bytes());
        f.extend_from_slice(&path_ptr_pos.to_le_bytes());
        f.extend_from_slice(&title_ptr_pos.to_le_bytes());
        f.extend_from_slice(&cluster_ptr_pos.to_le_bytes());
        f.extend_from_slice(&mime_pos.to_le_bytes());
        f.extend_from_slice(&main.to_le_bytes());
        f.extend_from_slice(&u32::MAX.to_le_bytes()); // Layout-Seite (veraltet)
        f.extend_from_slice(&checksum_pos.to_le_bytes());
        debug_assert_eq!(f.len(), HEADER_LEN);
        f.extend_from_slice(&mime_list);
        for p in &dirent_offsets {
            f.extend_from_slice(&p.to_le_bytes());
        }
        for d in &dirents {
            f.extend_from_slice(d);
        }
        for (c, _) in &encoded {
            f.extend_from_slice(c);
        }
        for p in &cluster_offsets {
            f.extend_from_slice(&p.to_le_bytes());
        }
        debug_assert_eq!(f.len() as u64, checksum_pos);
        let sum = md5(&f);
        f.extend_from_slice(&sum);
        Ok(f)
    }
}

/// Index eines (geprüft vorhandenen) Eintrags in der sortierten Liste.
fn index_of(items: &[Item], ns: u8, p: &str) -> u32 {
    items
        .binary_search_by(|i| (i.ns, i.path.as_bytes()).cmp(&(ns, p.as_bytes())))
        .expect("geprüft") as u32
}

struct ClusterBuf {
    compressed: bool,
    /// Indizes der Einträge.
    blobs: Vec<usize>,
    bytes: usize,
}

/// Cluster-Bytes (Info-Byte + Daten) und die Blob-Offsets (relativ zum Datenanfang).
fn encode_cluster(c: &ClusterBuf, items: &[Item]) -> Result<(Vec<u8>, Vec<u64>), WriteError> {
    let blobs: Vec<&[u8]> = c
        .blobs
        .iter()
        .map(|&i| match &items[i].body {
            Body::Data { data, .. } => data.as_slice(),
            Body::Redirect { .. } => unreachable!("nur Daten im Cluster"),
        })
        .collect();
    let mut offsets = Vec::with_capacity(blobs.len() + 1);
    let mut off = (blobs.len() as u64 + 1) * 4;
    offsets.push(off);
    for b in &blobs {
        off += b.len() as u64;
        offsets.push(off);
    }
    if off > u32::MAX as u64 {
        return Err(WriteError::TooLarge);
    }
    let mut data = Vec::with_capacity(off as usize);
    for o in &offsets {
        data.extend_from_slice(&(*o as u32).to_le_bytes());
    }
    for b in &blobs {
        data.extend_from_slice(b);
    }
    let mut out = Vec::with_capacity(data.len() / 2 + 1);
    if c.compressed {
        out.push(0x05); // zstd
        out.extend(ruzstd::encoding::compress_to_vec(
            &data[..],
            ruzstd::encoding::CompressionLevel::Fastest,
        ));
    } else {
        out.push(0x01); // unkomprimiert
        out.extend_from_slice(&data);
    }
    Ok((out, offsets))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pruefsumme_am_ende() {
        let mut z = ZimWriter::new();
        z.add_article("a", "A", "<p>a</p>");
        z.set_main_page("a");
        let b = z.finish().unwrap();
        let pos = u64::from_le_bytes(b[72..80].try_into().unwrap()) as usize;
        assert_eq!(pos + 16, b.len());
        assert_eq!(&b[pos..], &md5(&b[..pos]));
    }

    #[test]
    fn fehler_werden_erkannt() {
        let mut z = ZimWriter::new();
        z.add_article("a", "A", "x");
        z.add_article("a", "B", "y");
        assert!(matches!(z.finish(), Err(WriteError::Duplicate(_))));

        let mut z = ZimWriter::new();
        z.add_redirect("r", "R", "fehlt");
        assert!(matches!(z.finish(), Err(WriteError::BadRedirect { .. })));

        let mut z = ZimWriter::new();
        z.add_article("a", "A", "x");
        z.add_redirect("r", "R", "a");
        z.add_redirect("r2", "R2", "r");
        assert!(matches!(z.finish(), Err(WriteError::BadRedirect { .. })));

        let mut z = ZimWriter::new();
        z.add_file("s.css", "text/css", "x");
        z.set_main_page("s.css");
        assert!(matches!(z.finish(), Err(WriteError::BadMainPage(_))));

        let mut z = ZimWriter::new();
        z.add_article("", "A", "x");
        assert!(matches!(z.finish(), Err(WriteError::BadPath(_))));
    }

    #[test]
    fn gleiche_eingabe_gleiche_bytes() {
        let bau = |reihenfolge: bool| {
            let mut z = ZimWriter::new();
            let mut e = vec![("b", "B"), ("a", "A"), ("c", "C")];
            if reihenfolge {
                e.reverse();
            }
            for (p, t) in e {
                z.add_article(p, t, format!("<p>{t}</p>"));
            }
            z.add_metadata("Title", "T");
            z.set_main_page("a");
            z.finish().unwrap()
        };
        assert_eq!(bau(false), bau(false));
        // Die Reihenfolge des Hinzufügens spielt keine Rolle.
        assert_eq!(bau(false), bau(true));
    }
}
