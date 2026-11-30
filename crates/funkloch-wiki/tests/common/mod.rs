//! Erzeugt kleine ZIM-Archive für Tests (eigener Inhalt, kein Fremdmaterial).
//!
//! Deckt nur das ab, was dieser Schreiber selbst erzeugt; echte Kiwix-Dateien
//! werden zusätzlich von Hand geprüft (siehe docs/zim.md).

#![allow(dead_code)]

use std::path::Path;

/// Kompression des Text-Clusters.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Comp {
    None,
    Zstd,
    Xz,
}

/// Ein Eintrag.
#[derive(Clone, Debug)]
pub struct Entry {
    pub ns: u8,
    pub path: String,
    pub title: String,
    pub kind: Kind,
}

#[derive(Clone, Debug)]
pub enum Kind {
    Content {
        mime: String,
        data: Vec<u8>,
    },
    /// Weiterleitung auf (Namensraum, Pfad).
    Redirect(u8, String),
}

/// Einstellungen.
#[derive(Clone, Debug)]
pub struct Options {
    /// v6.1 mit Namensraum `C` (sonst v5 mit `A`/`I`/`-`).
    pub new_ns: bool,
    pub comp: Comp,
    /// 64-Bit-Offsets in den Clustern.
    pub extended: bool,
    /// Titelindex im Header.
    pub header_titles: bool,
    /// `X/listing/titleOrdered/v1` (nur Artikel).
    pub v1_listing: bool,
    /// Pfad (im Artikel-Namensraum) der Hauptseite.
    pub main: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            new_ns: true,
            comp: Comp::Zstd,
            extended: false,
            header_titles: true,
            v1_listing: true,
            main: Some("Start".into()),
        }
    }
}

pub fn article(ns: u8, path: &str, title: &str, html: &str) -> Entry {
    Entry {
        ns,
        path: path.into(),
        title: title.into(),
        kind: Kind::Content {
            mime: "text/html".into(),
            data: html.as_bytes().to_vec(),
        },
    }
}

pub fn redirect(ns: u8, path: &str, title: &str, to: &str) -> Entry {
    Entry {
        ns,
        path: path.into(),
        title: title.into(),
        kind: Kind::Redirect(ns, to.into()),
    }
}

pub fn file(ns: u8, path: &str, mime: &str, data: &[u8]) -> Entry {
    Entry {
        ns,
        path: path.into(),
        title: String::new(),
        kind: Kind::Content {
            mime: mime.into(),
            data: data.to_vec(),
        },
    }
}

/// Standard-Inhalt: ein paar deutsche Artikel, Weiterleitungen, ein Bild, Metadaten.
pub fn sample_entries(new_ns: bool) -> Vec<Entry> {
    let a = if new_ns { b'C' } else { b'A' };
    let img = if new_ns { b'C' } else { b'I' };
    let img_path = if new_ns { "_res_/bild.png" } else { "bild.png" };
    let img_link = if new_ns {
        "_res_/bild.png"
    } else {
        "../I/bild.png"
    };
    let mut e = vec![
        article(a, "Start", "Startseite", &format!("<html><head><title>Startseite</title></head><body><h1>Willkommen</h1><a href=\"Berlin\">Berlin</a><img src=\"{img_link}\"></body></html>")),
        article(a, "Berlin", "Berlin", "<html><head><title>Berlin</title></head><body><p>Berlin ist die Hauptstadt.</p><p id=\"geschichte\">Geschichte</p></body></html>"),
        article(a, "Berliner_Mauer", "Berliner Mauer", "<html><body>Mauer</body></html>"),
        article(a, "Bern", "Bern", "<html><body>Bern</body></html>"),
        article(a, "Ärzte", "Ärzte", "<html><body>Ärzte</body></html>"),
        article(a, "Äpfel", "Äpfel", "<html><body>Äpfel</body></html>"),
        article(a, "München", "München", "<html><body>München</body></html>"),
        article(a, "Zebra", "Zebra", "<html><body>Zebra</body></html>"),
        redirect(a, "BRD", "BRD", "Deutschland"),
        article(a, "Deutschland", "Deutschland", "<html><body>Deutschland</body></html>"),
        redirect(a, "Hauptstadt_Deutschlands", "Hauptstadt Deutschlands", "Berlin"),
        file(img, img_path, "image/png", &[0x89, b'P', b'N', b'G', 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]),
        file(b'M', "Title", "text/plain", "Testlexikon".as_bytes()),
        file(b'M', "Name", "text/plain", b"testlexikon_de"),
        file(b'M', "Language", "text/plain", b"deu"),
        file(b'M', "Date", "text/plain", b"2026-11-01"),
        file(b'M', "Creator", "text/plain", b"Wikipedia"),
        file(b'M', "Description", "text/plain", "Kleines Testarchiv".as_bytes()),
    ];
    if !new_ns {
        e.push(file(b'-', "s/style.css", "text/css", b"body{color:black}"));
    }
    e
}

fn put_u16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn put_u32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn put_u64(v: &mut Vec<u8>, x: u64) {
    v.extend_from_slice(&x.to_le_bytes());
}

fn title_of(e: &Entry) -> &str {
    if e.title.is_empty() {
        &e.path
    } else {
        &e.title
    }
}

fn build_cluster(blobs: &[Vec<u8>], comp: Comp, extended: bool) -> Vec<u8> {
    let size = if extended { 8 } else { 4 };
    let mut data = Vec::new();
    let mut off = (blobs.len() as u64 + 1) * size;
    let mut offsets = vec![off];
    for b in blobs {
        off += b.len() as u64;
        offsets.push(off);
    }
    for o in offsets {
        if extended {
            put_u64(&mut data, o);
        } else {
            put_u32(&mut data, o as u32);
        }
    }
    for b in blobs {
        data.extend_from_slice(b);
    }
    let ext = if extended { 0x10 } else { 0 };
    let mut out = Vec::new();
    match comp {
        Comp::None => {
            out.push(0x01 | ext);
            out.extend_from_slice(&data);
        }
        Comp::Zstd => {
            out.push(0x05 | ext);
            out.extend(ruzstd::encoding::compress_to_vec(
                &data[..],
                ruzstd::encoding::CompressionLevel::Fastest,
            ));
        }
        Comp::Xz => {
            out.push(0x04 | ext);
            let mut packed = Vec::new();
            lzma_rs::xz_compress(&mut &data[..], &mut packed).unwrap();
            out.extend(packed);
        }
    }
    out
}

/// Schreibt ein ZIM-Archiv.
pub fn write_zim(path: &Path, entries: &[Entry], o: &Options) {
    let mut entries: Vec<Entry> = entries.to_vec();
    let content_ns = if o.new_ns { b'C' } else { b'A' };
    if o.v1_listing {
        entries.push(file(
            b'X',
            "listing/titleOrdered/v1",
            "application/octet-stream+zimlisting",
            &[],
        ));
    }
    entries.sort_by(|a, b| (a.ns, a.path.as_bytes()).cmp(&(b.ns, b.path.as_bytes())));
    fn find(entries: &[Entry], ns: u8, p: &str) -> u32 {
        entries
            .iter()
            .position(|e| e.ns == ns && e.path == p)
            .unwrap_or_else(|| panic!("redirect target {p} missing")) as u32
    }
    // Titelreihenfolge.
    let mut by_title: Vec<u32> = (0..entries.len() as u32).collect();
    by_title.sort_by(|&a, &b| {
        let (ea, eb) = (&entries[a as usize], &entries[b as usize]);
        (ea.ns, title_of(ea).as_bytes()).cmp(&(eb.ns, title_of(eb).as_bytes()))
    });
    if o.v1_listing {
        let mut listing = Vec::new();
        for &i in &by_title {
            let e = &entries[i as usize];
            let html = matches!(&e.kind, Kind::Content { mime, .. } if mime == "text/html");
            if e.ns == content_ns && (html || matches!(e.kind, Kind::Redirect(..))) {
                put_u32(&mut listing, i);
            }
        }
        let i = find(&entries, b'X', "listing/titleOrdered/v1") as usize;
        entries[i].kind = Kind::Content {
            mime: "application/octet-stream+zimlisting".into(),
            data: listing,
        };
    }
    // MIME-Liste.
    let mut mimes: Vec<String> = Vec::new();
    for e in &entries {
        if let Kind::Content { mime, .. } = &e.kind {
            if !mimes.contains(mime) {
                mimes.push(mime.clone());
            }
        }
    }
    // Cluster 0: Texte (komprimiert nach Wahl), Cluster 1: Bilder und Listen (unkomprimiert).
    let mut text_blobs = Vec::new();
    let mut raw_blobs = Vec::new();
    let mut place = Vec::new(); // (cluster, blob) je Eintrag
    for e in &entries {
        match &e.kind {
            Kind::Content { mime, data } => {
                if mime.starts_with("image/") || e.ns == b'X' {
                    place.push(Some((1u32, raw_blobs.len() as u32)));
                    raw_blobs.push(data.clone());
                } else {
                    place.push(Some((0u32, text_blobs.len() as u32)));
                    text_blobs.push(data.clone());
                }
            }
            Kind::Redirect(..) => place.push(None),
        }
    }
    if raw_blobs.is_empty() {
        raw_blobs.push(Vec::new());
    }
    let clusters = [
        build_cluster(&text_blobs, o.comp, o.extended),
        build_cluster(&raw_blobs, Comp::None, o.extended),
    ];

    // Verzeichniseinträge.
    let mut dirents = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        let mut d = Vec::new();
        match &e.kind {
            Kind::Content { mime, .. } => {
                put_u16(&mut d, mimes.iter().position(|m| m == mime).unwrap() as u16);
                d.push(0);
                d.push(e.ns);
                put_u32(&mut d, 0);
                let (c, b) = place[i].unwrap();
                put_u32(&mut d, c);
                put_u32(&mut d, b);
            }
            Kind::Redirect(ns, to) => {
                put_u16(&mut d, 0xFFFF);
                d.push(0);
                d.push(e.ns);
                put_u32(&mut d, 0);
                put_u32(&mut d, find(&entries, *ns, to));
            }
        }
        d.extend_from_slice(e.path.as_bytes());
        d.push(0);
        if e.title != e.path {
            d.extend_from_slice(e.title.as_bytes());
        }
        d.push(0);
        dirents.push(d);
    }

    // Layout.
    let n = entries.len() as u64;
    let mut mime_list = Vec::new();
    for m in &mimes {
        mime_list.extend_from_slice(m.as_bytes());
        mime_list.push(0);
    }
    mime_list.push(0);
    let mime_pos = 80u64;
    let path_ptr_pos = mime_pos + mime_list.len() as u64;
    let title_ptr_pos = path_ptr_pos + 8 * n;
    let dirent_pos = title_ptr_pos + if o.header_titles { 4 * n } else { 0 };
    let mut dirent_offsets = Vec::new();
    let mut pos = dirent_pos;
    for d in &dirents {
        dirent_offsets.push(pos);
        pos += d.len() as u64;
    }
    let mut cluster_offsets = Vec::new();
    for c in &clusters {
        cluster_offsets.push(pos);
        pos += c.len() as u64;
    }
    let cluster_ptr_pos = pos;
    let checksum_pos = cluster_ptr_pos + 8 * clusters.len() as u64;
    let main = o
        .main
        .as_ref()
        .map(|m| find(&entries, content_ns, m))
        .unwrap_or(u32::MAX);

    let mut f = Vec::new();
    put_u32(&mut f, 0x044D_495A);
    put_u16(&mut f, if o.new_ns { 6 } else { 5 });
    put_u16(&mut f, if o.new_ns { 1 } else { 0 });
    f.extend_from_slice(&[7u8; 16]);
    put_u32(&mut f, n as u32);
    put_u32(&mut f, clusters.len() as u32);
    put_u64(&mut f, path_ptr_pos);
    put_u64(
        &mut f,
        if o.header_titles {
            title_ptr_pos
        } else {
            u64::MAX
        },
    );
    put_u64(&mut f, cluster_ptr_pos);
    put_u64(&mut f, mime_pos);
    put_u32(&mut f, main);
    put_u32(&mut f, u32::MAX);
    put_u64(&mut f, checksum_pos);
    assert_eq!(f.len(), 80);
    f.extend_from_slice(&mime_list);
    for p in &dirent_offsets {
        put_u64(&mut f, *p);
    }
    if o.header_titles {
        for t in &by_title {
            put_u32(&mut f, *t);
        }
    }
    for d in &dirents {
        f.extend_from_slice(d);
    }
    for c in &clusters {
        f.extend_from_slice(c);
    }
    for p in &cluster_offsets {
        put_u64(&mut f, *p);
    }
    f.extend_from_slice(&[0u8; 16]); // MD5 (wird nicht geprüft)
    std::fs::write(path, f).unwrap();
}

/// Schreibt das Standard-Archiv.
pub fn sample_zim(path: &Path, o: &Options) {
    write_zim(path, &sample_entries(o.new_ns), o);
}
