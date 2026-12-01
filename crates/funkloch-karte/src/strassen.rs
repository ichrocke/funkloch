//! Straßenverzeichnis für die Straßensuche.
//!
//! Quelle ist die Schicht `roads` der Vektorkacheln (Protomaps Basemap v4) auf
//! der höchsten Zoomstufe des Pakets bis 15 ([`scan_zoom`]); ab Zoom 14
//! ([`SCAN_ZOOM`]) stehen alle benannten Straßen darin (gemessen, siehe
//! `docs/karte.md`), auf Zoom 13 fehlen die Wohnstraßen. Pakete mit kleinerer
//! Höchstzoomstufe (Welt, Europa, DACH) liefern keine Straßen.
//!
//! Ablauf je Paket:
//! 1. Jede Kachel: benannte Linien lesen, gleichnamige Stücke der Kachel
//!    zusammenfassen ([`pieces_in_tile`]), jedem Stück einen Ort zuordnen
//!    ([`Locator`], aus dem fertigen Ortsverzeichnis).
//! 2. Stücke mit gleichem Namen und gleichem Ort, die nahe beieinander liegen,
//!    zu einer Straße zusammenführen ([`Builder`]).
//! 3. Den Index kompakt in eine Datei schreiben ([`write_index`]) und beim
//!    Suchen nur die nötigen Teile positionsbasiert lesen ([`StreetIndex`]).
//!
//! Dateiformat (alle Abschnitte hinter dem Kopf, mit CRC-32 geprüft):
//! - Datensätze: je Straße Ort, Ortsteil, Punkt (relativ zum Ort, 1e-5 Grad)
//!   und Ausdehnung (1e-4 Grad) als Varints, nach Namen gruppiert.
//! - Namen: sortiert, frontkodiert in Blöcken zu 16, je Name die Länge seiner
//!   Datensätze.
//! - Schlüssel: jeder Wortanfang jedes vereinheitlichten Namens (ohne
//!   Leerzeichen), sortiert, frontkodiert in Blöcken zu 64.
//! - Orte (Name, Art, Einwohner, Punkt) und die Blockverzeichnisse; nur diese
//!   kleinen Teile liegen im Arbeitsspeicher.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use crate::mvt;
use crate::orte::{self, dist_km, fold, Kind};
use crate::packs::{read_full_at, Pack, TileSpan};
use crate::pmtiles::{self, TileType};

/// Mindestens nötige Zoomstufe: Ab hier stehen alle Wohnstraßen mit Namen in den
/// Kacheln (auf Zoom 13 nur Hauptstraßen; Messung in `docs/karte.md`).
pub const SCAN_ZOOM: u8 = 14;
/// Höchste gelesene Zoomstufe (Protomaps-Daten enden bei 15; dort kommen
/// gegenüber 14 noch ~0,1 % kleine Straßen dazu).
pub const SCAN_MAX_ZOOM: u8 = 15;

/// Gelesene Zoomstufe eines Pakets: die höchste vorhandene bis 15.
pub fn scan_zoom(pack: &Pack) -> u8 {
    pack.header.max_zoom.min(SCAN_MAX_ZOOM)
}
/// Kennung des Dateiformats (ändert sich das Format, wird neu gebaut).
const MAGIC: &[u8; 20] = b"FUNKLOCH-STRASSEN-2\n";
/// Obergrenzen beim Aufbau.
const MAX_CLUSTERS: usize = 8_000_000;
const MAX_NAMES: usize = 4_000_000;
const MAX_NAME: usize = 200;
/// Ohne Datenordner liegt der Index im Arbeitsspeicher, aber nur bis zu dieser
/// Größe (alle Pakete zusammen; NRW braucht 5,7 MB, Deutschland 31 MB) …
pub const MAX_MEMORY_INDEX: u64 = 16 << 20;
/// … geschätzt vorab über die Zahl der Kacheln, umgerechnet auf Zoom 14 (NRW
/// 15 200, Bayern 28 000, Deutschland 161 000), damit große Pakete gar nicht erst
/// gelesen werden.
const MAX_MEMORY_TILES: u64 = 40_000;
/// Bis zu welchem Abstand (m) gleichnamige Stücke desselben Ortes eine Straße sind.
const MERGE_SAME_PLACE_M: f64 = 1000.0;
/// … und ohne zugeordneten Ort.
const MERGE_NO_PLACE_M: f64 = 250.0;
/// Stücke innerhalb einer Kachel: Abstand für „gehört zusammen“.
const MERGE_IN_TILE_M: f64 = 300.0;
/// Grenzen je Suche (kurze Anfragen wie „am“ träfen sonst Hunderttausende).
const MAX_SCAN_KEYS: usize = 60_000;
const MAX_CANDIDATE_NAMES: usize = 6_000;
const MAX_RECORDS: usize = 120_000;
/// … und bei sehr kurzen Anfragen (bis 3 Zeichen) deutlich weniger.
const MAX_CANDIDATE_NAMES_SHORT: usize = 1_500;
const MAX_RECORDS_SHORT: usize = 20_000;

const NONE: u32 = u32::MAX;

// ---------------------------------------------------------------------------
// Vereinheitlichung

/// Wörter, an denen kein eigener Suchschlüssel beginnt (außer am Namensanfang).
const STOP: &[&str] = &[
    "str", "pl", "am", "an", "auf", "der", "die", "das", "dem", "den", "des", "im", "in", "zum",
    "zur", "von", "vom", "und", "bei", "beim", "unter", "hinter", "vor", "an",
];

fn abbreviate(word: &str, out: &mut String) {
    if let Some(stem) = word.strip_suffix("strasse") {
        out.push_str(stem);
        out.push_str("str");
    } else if let Some(stem) = word.strip_suffix("platz") {
        out.push_str(stem);
        out.push_str("pl");
    } else {
        out.push_str(word);
    }
}

/// Vereinheitlichter Straßenname: wie bei Orten ([`fold`]), dazu am Wortende
/// „straße“/„strasse“/„str.“ → „str“ und „platz“/„pl.“ → „pl“.
pub fn canon(s: &str, umlaut_e: bool) -> String {
    let f = fold(s, umlaut_e);
    let mut out = String::with_capacity(f.len());
    for (i, w) in f.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        abbreviate(w, &mut out);
    }
    out
}

/// Vereinheitlichte Anfrage (ohne Leerzeichen). Endet das letzte Wort mit einem
/// angefangenen „stra…“ oder „pla…“ (mindestens drei Buchstaben), zählt es als
/// Abkürzung: „detmolder stra“ findet „Detmolder Straße“.
pub fn canon_query(q: &str, umlaut_e: bool) -> String {
    let mut s = canon(q, umlaut_e);
    let last = s.rfind(' ').map_or(0, |i| i + 1);
    'outer: for (full, short) in [("strasse", "str"), ("platz", "pl")] {
        for n in (3..full.len()).rev() {
            if s[last..].ends_with(&full[..n]) {
                let cut = s.len() - n;
                s.truncate(cut);
                s.push_str(short);
                break 'outer;
            }
        }
    }
    s.replace(' ', "")
}

/// Suchschlüssel eines Namens: (Schlüssel ohne Leerzeichen, Wortnummer).
pub fn keys_of(name: &str) -> Vec<(String, u16)> {
    let mut out: Vec<(String, u16)> = Vec::new();
    for e in [false, true] {
        let c = canon(name, e);
        let words: Vec<&str> = c.split(' ').filter(|w| !w.is_empty()).collect();
        for i in 0..words.len() {
            if i > 0 && STOP.contains(&words[i]) {
                continue;
            }
            let key: String = words[i..].concat();
            if !out.iter().any(|(k, _)| *k == key) {
                out.push((key, i.min(u16::MAX as usize) as u16));
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Ortszuordnung

/// Ein Ort, dem Straßen zugeordnet werden können.
struct Cand {
    lon: f64,
    lat: f64,
    /// Wirkradius (km): Abstand / Radius = Bewertung, kleiner ist besser.
    r: f64,
    /// Nummer im Ortsverzeichnis.
    idx: u32,
    /// Ort, unter dem die Straße geführt wird (bei Stadtteilen die Stadt).
    settle: u32,
    /// Stadtteil/Viertel einer Stadt?
    part: bool,
}

/// Ab dieser Bewertung (Abstand / Radius) gehört eine Straße zu keinem Ort.
const MAX_SCORE: f64 = 3.0;
const CELL: f64 = 0.05;

/// Ordnet Punkten den passenden Ort zu: nächster Ort, gewichtet nach Größe
/// (eine Großstadt „reicht“ weiter als ein Weiler).
pub struct Locator {
    cands: Vec<Cand>,
    grid: HashMap<(i32, i32), Vec<u32>>,
}

fn radius_km(kind: Kind, pop: u32) -> Option<f64> {
    let s = f64::from(pop).sqrt() / 150.0;
    Some(match kind {
        Kind::City => 3.0 + s,
        Kind::Town => 1.5 + s,
        Kind::Village => 1.0 + s / 2.0,
        Kind::Suburb => 1.2,
        Kind::Quarter => 0.8,
        Kind::Neighbourhood => 0.5,
        Kind::Hamlet => 0.4,
        _ => return None,
    })
}

fn cell(lon: f64, lat: f64) -> (i32, i32) {
    ((lon / CELL).floor() as i32, (lat / CELL).floor() as i32)
}

impl Locator {
    /// Aus dem fertigen Ortsverzeichnis.
    pub fn new(index: &orte::Index) -> Self {
        let mut cands = Vec::new();
        let mut grid: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for i in 0..index.len() as u32 {
            let Some(p) = index.info(i) else { continue };
            let Some(r) = radius_km(p.kind, p.population) else {
                continue;
            };
            let part = p.kind.is_part();
            let settle = match p.parent {
                Some(parent) if part => parent,
                _ => i,
            };
            let c = cands.len() as u32;
            let reach = r * MAX_SCORE;
            let dlat = reach / 111.2;
            let dlon = reach / (111.2 * p.lat.to_radians().cos().max(0.05));
            let (x0, y0) = cell(p.lon - dlon, p.lat - dlat);
            let (x1, y1) = cell(p.lon + dlon, p.lat + dlat);
            for x in x0..=x1 {
                for y in y0..=y1 {
                    grid.entry((x, y)).or_default().push(c);
                }
            }
            cands.push(Cand {
                lon: p.lon,
                lat: p.lat,
                r,
                idx: i,
                settle,
                part,
            });
        }
        Locator { cands, grid }
    }

    /// Orte, die einen Punkt im Rechteck erreichen können (für eine Kachel).
    fn near(&self, w: f64, s: f64, e: f64, n: f64, out: &mut Vec<u32>) {
        out.clear();
        let (x0, y0) = cell(w, s);
        let (x1, y1) = cell(e, n);
        for x in x0..=x1 {
            for y in y0..=y1 {
                if let Some(v) = self.grid.get(&(x, y)) {
                    out.extend_from_slice(v);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
    }

    /// Ort (Nummer im Ortsverzeichnis), unter dem eine Straße bei `lon/lat`
    /// geführt wird; `NONE`, wenn keiner nahe genug ist.
    fn settle(&self, lon: f64, lat: f64, near: &[u32]) -> u32 {
        let mut best = (MAX_SCORE, NONE);
        for &c in near {
            let c = &self.cands[c as usize];
            let score = dist_km((lon, lat), (c.lon, c.lat)) / c.r;
            if score < best.0 {
                best = (score, c.settle);
            }
        }
        best.1
    }

    /// Stadtteil (Nummer im Ortsverzeichnis) eines Ortes bei `lon/lat`.
    fn part(&self, lon: f64, lat: f64, settle: u32) -> u32 {
        if settle == NONE {
            return NONE;
        }
        let mut best = (MAX_SCORE * 0.8, NONE);
        for &c in self.grid.get(&cell(lon, lat)).map_or(&[][..], |v| v) {
            let c = &self.cands[c as usize];
            if !c.part || c.settle != settle || c.idx == settle {
                continue;
            }
            let score = dist_km((lon, lat), (c.lon, c.lat)) / c.r;
            if score < best.0 {
                best = (score, c.idx);
            }
        }
        best.1
    }
}

// ---------------------------------------------------------------------------
// Kacheln lesen

/// Welche Linien der Schicht `roads` sind Straßen, Wege oder Plätze?
fn is_street(kind: &str, detail: &str) -> bool {
    matches!(
        kind,
        "highway" | "major_road" | "minor_road" | "path" | "other"
    ) && !matches!(
        detail,
        "platform"
            | "bus_stop"
            | "corridor"
            | "street_lamp"
            | "elevator"
            | "pier"
            | "raceway"
            | "rest_area"
            | "services"
    )
}

/// Ein Stück einer Straße (alle gleichnamigen Linien einer Kachel, die
/// zusammenhängen), in Mikrograd.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    /// Name: Bereich im Text des Stapels.
    pub name: (u32, u32),
    /// Ort (Nummer im Ortsverzeichnis) oder `NONE`.
    pub settle: u32,
    /// Ausdehnung: West, Süd, Ost, Nord.
    pub bbox: [i32; 4],
    /// Punkt auf der Straße: Mitte des längsten zusammenhängenden Stücks.
    pub pt: [i32; 2],
    /// Länge dieses längsten Stücks (m).
    pub best: f32,
}

/// Stücke vieler Kacheln (ein Stapel für den Builder).
#[derive(Default)]
pub struct Batch {
    text: String,
    pieces: Vec<Piece>,
}

impl Batch {
    fn name(&self, p: &Piece) -> &str {
        &self.text[p.name.0 as usize..p.name.1 as usize]
    }
}

/// Wiederverwendbare Puffer für [`pieces_in_tile`].
#[derive(Default)]
pub struct Scratch {
    geom: Vec<u64>,
    pts: Vec<(i64, i64)>,
    parts: Vec<usize>,
    feats: Vec<Feat>,
    text: String,
    near: Vec<u32>,
}

/// Zusammenfassung einer Linie im Kachelraster.
#[derive(Clone, Copy)]
struct Feat {
    name: (u32, u32),
    bbox: [f64; 4],
    best: f64,
    mid: (f64, f64),
}

fn mvt_lonlat(x0: f64, y0: f64, scale: f64, px: f64, py: f64) -> (f64, f64) {
    let wx = x0 + px * scale;
    let wy = y0 + py * scale;
    let lon = wx * 360.0 - 180.0;
    let lat = (std::f64::consts::PI * (1.0 - 2.0 * wy))
        .sinh()
        .atan()
        .to_degrees();
    (lon, lat)
}

fn micro(v: f64) -> i32 {
    (v * 1e6).round() as i32
}

/// Liest die Straßenstücke einer (entpackten) Kachel `z/x/y` in `out`.
pub fn pieces_in_tile(
    tile: &[u8],
    (z, x, y): (u8, u32, u32),
    loc: &Locator,
    sc: &mut Scratch,
    out: &mut Batch,
) -> Result<(), mvt::Error> {
    sc.feats.clear();
    sc.text.clear();
    let n = f64::from(1u32 << z.min(30));
    let (x0, y0) = (f64::from(x) / n, f64::from(y) / n);
    let mut extent = 4096.0;
    if let Some(l) = mvt::layer(tile, "roads")? {
        extent = f64::from(l.extent);
        let (k_name, k_de, k_kind, k_detail) = (
            l.key("name"),
            l.key("name:de"),
            l.key("kind"),
            l.key("kind_detail"),
        );
        for i in 0..l.len() {
            let f = l.feature_with_geometry(i, &mut sc.geom)?;
            if f.geom_type != 2 {
                continue;
            }
            let text = |k| l.get(&f, k).and_then(|v| v.as_str()).map(str::trim);
            let name = text(k_de)
                .filter(|s| !s.is_empty())
                .or(text(k_name))
                .filter(|s| !s.is_empty() && s.len() <= MAX_NAME);
            let Some(name) = name else { continue };
            if !is_street(text(k_kind).unwrap_or(""), text(k_detail).unwrap_or("")) {
                continue;
            }
            if mvt::lines(&sc.geom, &mut sc.pts, &mut sc.parts).is_err() {
                continue;
            }
            let mut bbox = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
            let (mut best, mut mid) = (-1.0, (0.0, 0.0));
            let mut start = 0;
            for &end in &sc.parts {
                let line = &sc.pts[start..end];
                start = end;
                let mut len = 0.0;
                for w in line.windows(2) {
                    let (dx, dy) = ((w[1].0 - w[0].0) as f64, (w[1].1 - w[0].1) as f64);
                    len += (dx * dx + dy * dy).sqrt();
                }
                for &(px, py) in line {
                    let (px, py) = (px as f64, py as f64);
                    bbox = [
                        bbox[0].min(px),
                        bbox[1].min(py),
                        bbox[2].max(px),
                        bbox[3].max(py),
                    ];
                }
                if len > best {
                    best = len;
                    mid = point_at(line, len / 2.0);
                }
            }
            if best < 0.0 {
                continue;
            }
            let s = sc.text.len() as u32;
            sc.text.push_str(name);
            sc.feats.push(Feat {
                name: (s, sc.text.len() as u32),
                bbox,
                best,
                mid,
            });
        }
    }
    // Plätze, die nur als Fläche eingetragen sind, stehen als Punkt in `pois`.
    if let Some(l) = mvt::layer(tile, "pois")? {
        let (k_name, k_de, k_kind) = (l.key("name"), l.key("name:de"), l.key("kind"));
        let ext = f64::from(l.extent);
        for i in 0..l.len() {
            let f = l.feature(i)?;
            let text = |k| l.get(&f, k).and_then(|v| v.as_str()).map(str::trim);
            if f.geom_type != 1 || text(k_kind) != Some("pedestrian") {
                continue;
            }
            let Some((px, py)) = f.point else { continue };
            if px < 0 || py < 0 || px as f64 >= ext || py as f64 >= ext {
                continue;
            }
            let name = text(k_de)
                .filter(|s| !s.is_empty())
                .or(text(k_name))
                .filter(|s| !s.is_empty() && s.len() <= MAX_NAME);
            let Some(name) = name else { continue };
            let (px, py) = (px as f64 * extent / ext, py as f64 * extent / ext);
            let s = sc.text.len() as u32;
            sc.text.push_str(name);
            sc.feats.push(Feat {
                name: (s, sc.text.len() as u32),
                bbox: [px, py, px, py],
                best: 0.0,
                mid: (px, py),
            });
        }
    }
    if sc.feats.is_empty() {
        return Ok(());
    }
    // Meter je Rastereinheit (in der Kachelmitte).
    let scale = 1.0 / (n * extent);
    let (_, clat) = mvt_lonlat(x0, y0, scale, extent / 2.0, extent / 2.0);
    let m_per_unit = 40_075_016.7 * clat.to_radians().cos() / n / extent;
    let gap = MERGE_IN_TILE_M / m_per_unit.max(1e-6);
    // Orte in Reichweite dieser Kachel.
    let (w, nn) = mvt_lonlat(x0, y0, scale, -extent / 8.0, -extent / 8.0);
    let (e, s) = mvt_lonlat(x0, y0, scale, extent * 1.125, extent * 1.125);
    loc.near(w, s, e, nn, &mut sc.near);
    // Gleichnamige Linien der Kachel zusammenfassen.
    let text = &sc.text;
    let name = |f: &Feat| &text[f.name.0 as usize..f.name.1 as usize];
    sc.feats.sort_by(|a, b| name(a).cmp(name(b)));
    let mut i = 0;
    let mut group: Vec<Feat> = Vec::new();
    while i < sc.feats.len() {
        let mut j = i + 1;
        while j < sc.feats.len() && name(&sc.feats[j]) == name(&sc.feats[i]) {
            j += 1;
        }
        group.clear();
        for f in &sc.feats[i..j] {
            let near = group.iter_mut().find(|g| {
                let dx = (f.bbox[0] - g.bbox[2]).max(g.bbox[0] - f.bbox[2]).max(0.0);
                let dy = (f.bbox[1] - g.bbox[3]).max(g.bbox[1] - f.bbox[3]).max(0.0);
                dx * dx + dy * dy <= gap * gap
            });
            match near {
                Some(g) => {
                    g.bbox = [
                        g.bbox[0].min(f.bbox[0]),
                        g.bbox[1].min(f.bbox[1]),
                        g.bbox[2].max(f.bbox[2]),
                        g.bbox[3].max(f.bbox[3]),
                    ];
                    if f.best > g.best {
                        (g.best, g.mid) = (f.best, f.mid);
                    }
                }
                None => group.push(*f),
            }
        }
        let nm = name(&sc.feats[i]);
        let start = out.text.len() as u32;
        out.text.push_str(nm);
        let range = (start, out.text.len() as u32);
        for g in &group {
            let (lon, lat) = mvt_lonlat(x0, y0, scale, g.mid.0, g.mid.1);
            let (w, nb) = mvt_lonlat(x0, y0, scale, g.bbox[0], g.bbox[1]);
            let (e, sb) = mvt_lonlat(x0, y0, scale, g.bbox[2], g.bbox[3]);
            out.pieces.push(Piece {
                name: range,
                settle: loc.settle(lon, lat, &sc.near),
                bbox: [micro(w), micro(sb), micro(e), micro(nb)],
                pt: [micro(lon), micro(lat)],
                best: (g.best * m_per_unit) as f32,
            });
        }
        i = j;
    }
    Ok(())
}

/// Punkt im Abstand `at` (Rastereinheiten) vom Anfang einer Linie.
fn point_at(line: &[(i64, i64)], at: f64) -> (f64, f64) {
    let mut left = at;
    for w in line.windows(2) {
        let (ax, ay) = (w[0].0 as f64, w[0].1 as f64);
        let (dx, dy) = (w[1].0 as f64 - ax, w[1].1 as f64 - ay);
        let len = (dx * dx + dy * dy).sqrt();
        if len > 0.0 && left <= len {
            let t = left / len;
            return (ax + dx * t, ay + dy * t);
        }
        left -= len;
    }
    let p = line.last().copied().unwrap_or((0, 0));
    (p.0 as f64, p.1 as f64)
}

// ---------------------------------------------------------------------------
// Zusammenführen

/// FNV-1a (schnell, für die Namenstabelle).
fn hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Namen ohne Doppel: ein gemeinsamer Text plus offene Adressierung
/// (4 Byte je Platz statt einer allgemeinen Hashtabelle).
#[derive(Default)]
struct NameTable {
    text: String,
    ends: Vec<u32>,
    slots: Vec<u32>,
}

impl NameTable {
    fn get(&self, i: u32) -> &str {
        let start = if i == 0 { 0 } else { self.ends[i as usize - 1] };
        &self.text[start as usize..self.ends[i as usize] as usize]
    }

    fn len(&self) -> usize {
        self.ends.len()
    }

    fn slot(&self, s: &str) -> usize {
        let mask = self.slots.len() - 1;
        let mut i = hash(s) as usize & mask;
        loop {
            let v = self.slots[i];
            if v == NONE || self.get(v) == s {
                return i;
            }
            i = (i + 1) & mask;
        }
    }

    fn intern(&mut self, s: &str) -> Result<u32, String> {
        if (self.ends.len() + 1) * 2 > self.slots.len() {
            let n = (self.slots.len() * 2).max(1 << 12);
            self.slots = vec![NONE; n];
            for i in 0..self.ends.len() as u32 {
                let at = self.slot(self.get(i));
                self.slots[at] = i;
            }
        }
        let at = self.slot(s);
        if self.slots[at] != NONE {
            return Ok(self.slots[at]);
        }
        if self.ends.len() >= MAX_NAMES || self.text.len() + s.len() > u32::MAX as usize {
            return Err(format!("mehr als {MAX_NAMES} Straßennamen"));
        }
        let i = self.ends.len() as u32;
        self.text.push_str(s);
        self.ends.push(self.text.len() as u32);
        self.slots[at] = i;
        Ok(i)
    }

    /// Nach dem Aufbau: Tabelle freigeben (nur Text und Enden bleiben).
    fn seal(&mut self) {
        self.slots = Vec::new();
        self.text.shrink_to_fit();
        self.ends.shrink_to_fit();
    }
}

/// Eine zusammengeführte Straße (44 Byte; Deutschland hat gut eine Million).
///
/// Der Punkt der Straße steht erst nach dem Zusammenführen fest: Bis dahin
/// sammelt die Straße die Punkte ihrer Stücke (der erste in `pt`, weitere in
/// der Liste `cands` des Builders). So hängt das Ergebnis nicht von der
/// Reihenfolge ab, in der die Stücke eintreffen (die Arbeiter-Threads liefern
/// ihre Stapel in wechselnder Reihenfolge).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Cluster {
    name: u32,
    settle: u32,
    /// Ausdehnung (West, Süd, Ost, Nord) in Mikrograd.
    bbox: [i32; 4],
    /// Punkt auf der Straße; nach `finish` der endgültige.
    pt: [i32; 2],
    /// Länge des Stücks, aus dem `pt` stammt (m).
    ptlen: u16,
    /// Längstes Stück bisher (m).
    maxlen: u16,
    next: u32,
    /// Weitere Punkte (Anfang der Liste im Builder) oder `NONE`.
    cands: u32,
}

/// Punkt eines weiteren Stücks einer Straße.
#[derive(Debug, Clone, Copy)]
struct Extra {
    pt: [i32; 2],
    len: u16,
    next: u32,
}

/// Abstand zweier Rechtecke (Mikrograd) in Metern.
fn gap_m(a: &[i32; 4], b: &[i32; 4]) -> f64 {
    let dx = (i64::from(b[0]) - i64::from(a[2]))
        .max(i64::from(a[0]) - i64::from(b[2]))
        .max(0) as f64;
    let dy = (i64::from(b[1]) - i64::from(a[3]))
        .max(i64::from(a[1]) - i64::from(b[3]))
        .max(0) as f64;
    let cos = ((f64::from(a[1]) + f64::from(a[3])) / 2e6)
        .to_radians()
        .cos();
    ((dx * cos).powi(2) + dy * dy).sqrt() * 0.111_2
}

fn merge_limit(settle: u32) -> f64 {
    if settle == NONE {
        MERGE_NO_PLACE_M
    } else {
        MERGE_SAME_PLACE_M
    }
}

fn meters(m: f32) -> u16 {
    m.clamp(0.0, 65_535.0) as u16
}

impl Cluster {
    fn new(name: u32, p: &Piece, next: u32) -> Self {
        Cluster {
            name,
            settle: p.settle,
            bbox: p.bbox,
            pt: p.pt,
            ptlen: meters(p.best),
            maxlen: meters(p.best),
            next,
            cands: NONE,
        }
    }

    /// Ausdehnung in Mikrograd.
    fn bbox(&self) -> [i32; 4] {
        self.bbox
    }

    /// Vergrößert Ausdehnung und längstes Stück (unabhängig von der Reihenfolge).
    fn grow(&mut self, bbox: &[i32; 4], maxlen: u16) {
        let m = self.bbox;
        self.bbox = [
            m[0].min(bbox[0]),
            m[1].min(bbox[1]),
            m[2].max(bbox[2]),
            m[3].max(bbox[3]),
        ];
        self.maxlen = self.maxlen.max(maxlen);
    }

    /// Wählt den Punkt aus allen gesammelten: unter den ausreichend langen
    /// Stücken das, dessen Mitte der Mitte der ganzen Ausdehnung am nächsten
    /// liegt (bei Gleichstand das längere, dann der kleinere Punkt). Das
    /// Ergebnis hängt nur von der Menge der Stücke ab, nicht von ihrer Reihenfolge.
    fn choose_point(&mut self, cands: &[Extra]) {
        if self.cands == NONE {
            return;
        }
        let need = (self.maxlen / 4).min(100);
        let cx = (i64::from(self.bbox[0]) + i64::from(self.bbox[2])) / 2;
        let cy = (i64::from(self.bbox[1]) + i64::from(self.bbox[3])) / 2;
        let cos = (cy as f64 / 1e6).to_radians().cos();
        let d = |p: [i32; 2]| {
            let dx = (i64::from(p[0]) - cx) as f64 * cos;
            let dy = (i64::from(p[1]) - cy) as f64;
            dx * dx + dy * dy
        };
        let mut best: Option<([i32; 2], u16)> = None;
        let mut consider = |pt: [i32; 2], len: u16| {
            if len < need {
                return;
            }
            let better = match best {
                None => true,
                Some((bp, bl)) => d(pt)
                    .total_cmp(&d(bp))
                    .then(bl.cmp(&len))
                    .then(pt.cmp(&bp))
                    .is_lt(),
            };
            if better {
                best = Some((pt, len));
            }
        };
        consider(self.pt, self.ptlen);
        let mut i = self.cands;
        while i != NONE {
            let c = &cands[i as usize];
            consider(c.pt, c.len);
            i = c.next;
        }
        if let Some((pt, len)) = best {
            (self.pt, self.ptlen) = (pt, len);
        }
        self.cands = NONE;
    }
}

/// Straßen in Blöcken fester Größe: wächst ohne Umkopieren (kein kurzzeitig
/// doppelter Speicher wie bei einem wachsenden `Vec`).
#[derive(Default)]
struct Chunks {
    v: Vec<Vec<Cluster>>,
    len: usize,
}

const CHUNK: usize = 1 << 15;

impl Chunks {
    fn get(&self, i: u32) -> &Cluster {
        &self.v[i as usize / CHUNK][i as usize % CHUNK]
    }

    fn get_mut(&mut self, i: u32) -> &mut Cluster {
        &mut self.v[i as usize / CHUNK][i as usize % CHUNK]
    }

    fn push(&mut self, c: Cluster) {
        if self.len.is_multiple_of(CHUNK) {
            self.v.push(Vec::with_capacity(CHUNK));
        }
        if let Some(last) = self.v.last_mut() {
            last.push(c);
        }
        self.len += 1;
    }
}

/// Führt Straßenstücke zu Straßen zusammen.
#[derive(Default)]
pub struct Builder {
    names: NameTable,
    clusters: Chunks,
    /// Name → zuletzt benutzte Straße dieses Namens (weitere über `next`).
    head: Vec<u32>,
    /// Punkte weiterer Stücke zusammengeführter Straßen (verkettet).
    cands: Vec<Extra>,
}

/// Ergebnis des Zusammenführens.
pub struct Built {
    names: NameTable,
    /// Rang → Namensnummer.
    order: Vec<u32>,
    /// Name → Rang.
    rank: Vec<u32>,
    clusters: Chunks,
    /// Straßen in Schreibreihenfolge (Rang, Ort, Punkt); ohne zusammengeführte.
    perm: Vec<u32>,
}

impl Built {
    /// Anzahl der Straßen.
    pub fn len(&self) -> usize {
        self.perm.len()
    }

    /// Straßen in Schreibreihenfolge: (Rang des Namens, Straße).
    fn iter(&self) -> impl Iterator<Item = (u32, &Cluster)> + '_ {
        self.perm.iter().map(|&i| {
            let c = self.clusters.get(i);
            (self.rank[c.name as usize], c)
        })
    }
}

impl Builder {
    /// Fügt die Stücke eines Stapels hinzu.
    pub fn add_batch(&mut self, b: &Batch) -> Result<(), String> {
        for p in &b.pieces {
            self.add(b.name(p), p)?;
        }
        Ok(())
    }

    fn add(&mut self, name: &str, p: &Piece) -> Result<(), String> {
        let id = self.names.intern(name)?;
        if self.head.len() <= id as usize {
            self.head.resize(id as usize + 1, NONE);
        }
        let limit = merge_limit(p.settle);
        let (mut prev, mut cur) = (NONE, self.head[id as usize]);
        while cur != NONE {
            let c = self.clusters.get_mut(cur);
            let next = c.next;
            if c.settle == p.settle && gap_m(&c.bbox(), &p.bbox) <= limit {
                let len = meters(p.best);
                c.grow(&p.bbox, len);
                self.cands.push(Extra {
                    pt: p.pt,
                    len,
                    next: c.cands,
                });
                c.cands = (self.cands.len() - 1) as u32;
                // Zuletzt benutzte nach vorn: Kacheln kommen räumlich geordnet.
                if prev != NONE {
                    let head = self.head[id as usize];
                    self.clusters.get_mut(prev).next = next;
                    self.clusters.get_mut(cur).next = head;
                    self.head[id as usize] = cur;
                }
                return Ok(());
            }
            (prev, cur) = (cur, next);
        }
        if self.clusters.len >= MAX_CLUSTERS {
            return Err(format!("mehr als {MAX_CLUSTERS} Straßen"));
        }
        let i = self.clusters.len as u32;
        self.clusters
            .push(Cluster::new(id, p, self.head[id as usize]));
        self.head[id as usize] = i;
        Ok(())
    }

    /// Letzter Durchgang: Stücke, die erst über ein später gelesenes Stück
    /// zusammenhängen, werden noch zusammengeführt; dann nach Namen sortiert.
    pub fn finish(self) -> Built {
        let Builder {
            mut names,
            mut clusters,
            head,
            mut cands,
        } = self;
        drop(head);
        names.seal();
        let mut perm: Vec<u32> = (0..clusters.len as u32).collect();
        let key = |c: &Cluster| (c.name, c.settle);
        perm.sort_unstable_by_key(|&i| key(clusters.get(i)));
        let mut alive = vec![true; clusters.len];
        let mut i = 0;
        while i < perm.len() {
            let k = key(clusters.get(perm[i]));
            let mut j = i + 1;
            while j < perm.len() && key(clusters.get(perm[j])) == k {
                j += 1;
            }
            if j - i > 1 {
                let limit = merge_limit(k.1);
                loop {
                    let mut changed = false;
                    for a in i..j {
                        for b in a + 1..j {
                            let (ia, ib) = (perm[a], perm[b]);
                            if !alive[ia as usize] || !alive[ib as usize] {
                                continue;
                            }
                            let o = *clusters.get(ib);
                            if gap_m(&clusters.get(ia).bbox(), &o.bbox()) <= limit {
                                // Punkte von `o` (erster und Liste) an die Liste von `ia`.
                                cands.push(Extra {
                                    pt: o.pt,
                                    len: o.ptlen,
                                    next: o.cands,
                                });
                                let first = (cands.len() - 1) as u32;
                                let mut tail = first;
                                while cands[tail as usize].next != NONE {
                                    tail = cands[tail as usize].next;
                                }
                                let a = clusters.get_mut(ia);
                                cands[tail as usize].next = a.cands;
                                a.cands = first;
                                a.grow(&o.bbox(), o.maxlen);
                                alive[ib as usize] = false;
                                changed = true;
                            }
                        }
                    }
                    if !changed {
                        break;
                    }
                }
            }
            i = j;
        }
        perm.retain(|&i| alive[i as usize]);
        drop(alive);
        for &i in &perm {
            clusters.get_mut(i).choose_point(&cands);
        }
        drop(cands);
        // Namen sortieren: Rang.
        let mut order: Vec<u32> = (0..names.len() as u32).collect();
        order.sort_unstable_by(|&a, &b| names.get(a).cmp(names.get(b)));
        let mut rank = vec![0u32; order.len()];
        for (r, &id) in order.iter().enumerate() {
            rank[id as usize] = r as u32;
        }
        perm.sort_unstable_by_key(|&i| {
            let c = clusters.get(i);
            (rank[c.name as usize], c.settle, c.pt)
        });
        perm.shrink_to_fit();
        Built {
            names,
            order,
            rank,
            clusters,
            perm,
        }
    }
}

// ---------------------------------------------------------------------------
// Datei schreiben

fn put(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn zz(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)) as u64
}

fn unzz(v: u64) -> i64 {
    ((v >> 1) as i64) ^ -((v & 1) as i64)
}

fn shared(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

/// Felder des Kopfes (je u64, little-endian) hinter Kennung und Paketkennung.
const H_FIELDS: usize = 18;
const H_LEN: usize = H_FIELDS * 8;

/// Schreibt mit, zählt und prüfsummiert.
struct Out<W: Write> {
    w: W,
    pos: u64,
    crc: flate2::Crc,
}

impl<W: Write> Out<W> {
    fn put(&mut self, b: &[u8]) -> io::Result<()> {
        self.w.write_all(b)?;
        self.crc.update(b);
        self.pos += b.len() as u64;
        Ok(())
    }
}

/// Prüfsumme: Daten hinter dem Kopf, dann der Kopf ohne das Prüfsummenfeld.
fn head_crc(mut crc: flate2::Crc, head: &[u64; H_FIELDS]) -> u32 {
    for (i, v) in head.iter().enumerate() {
        if i != 16 {
            crc.update(&v.to_le_bytes());
        }
    }
    crc.sum()
}

/// Kennzahlen eines geschriebenen Index.
#[derive(Debug, Default, Clone, Copy)]
pub struct Written {
    /// Straßen.
    pub records: u64,
    /// Verschiedene Namen.
    pub names: u64,
    /// Suchschlüssel.
    pub keys: u64,
    /// Bezogene Orte.
    pub places: u64,
    /// Dateigröße.
    pub bytes: u64,
}

/// Schreibt den Index nach `w` (Datei oder Speicher).
pub fn write_index<W: Write + Seek>(
    w: W,
    identity: &str,
    built: Built,
    orte: &orte::Index,
    loc: &Locator,
) -> io::Result<Written> {
    let mut w = w;
    w.write_all(MAGIC)?;
    w.write_all(identity.as_bytes())?;
    w.write_all(b"\n")?;
    let header_pos = w.stream_position()?;
    w.write_all(&[0u8; H_LEN])?;
    let mut o = Out {
        w,
        pos: header_pos + H_LEN as u64,
        crc: flate2::Crc::new(),
    };
    let mut head = [0u64; H_FIELDS];
    let n_names = built.order.len() as u64;

    // Datensätze, nach Namen gruppiert.
    let mut places: Vec<u32> = Vec::new();
    let mut local: HashMap<u32, u32> = HashMap::new();
    let mut place_of = |i: u32, places: &mut Vec<u32>| -> u64 {
        if i == NONE {
            return 0;
        }
        let n = *local.entry(i).or_insert_with(|| {
            places.push(i);
            places.len() as u32 - 1
        });
        u64::from(n) + 1
    };
    let mut rec_len = vec![0u32; built.order.len()];
    head[0] = o.pos;
    let mut buf = Vec::with_capacity(1 << 16);
    for (rank, c) in built.iter() {
        let start = buf.len();
        let settle = place_of(c.settle, &mut places);
        let (lon, lat) = (f64::from(c.pt[0]) / 1e6, f64::from(c.pt[1]) / 1e6);
        let part = place_of(loc.part(lon, lat, c.settle), &mut places);
        put(&mut buf, settle);
        put(&mut buf, part);
        let (lon5, lat5) = (
            (i64::from(c.pt[0]) + 5).div_euclid(10),
            (i64::from(c.pt[1]) + 5).div_euclid(10),
        );
        let (rlon, rlat) = match orte.info(c.settle).filter(|_| c.settle != NONE) {
            Some(p) => ((p.lon * 1e5).round() as i64, (p.lat * 1e5).round() as i64),
            None => (0, 0),
        };
        put(&mut buf, zz(lon5 - rlon));
        put(&mut buf, zz(lat5 - rlat));
        // Ausdehnung in 1e-4 Grad um den Punkt (aufgerundet).
        let up = |d: i64| ((d.max(0) + 99) / 100) as u64;
        let bbox = c.bbox();
        put(&mut buf, up(i64::from(c.pt[0]) - i64::from(bbox[0])));
        put(&mut buf, up(i64::from(c.pt[1]) - i64::from(bbox[1])));
        put(&mut buf, up(i64::from(bbox[2]) - i64::from(c.pt[0])));
        put(&mut buf, up(i64::from(bbox[3]) - i64::from(c.pt[1])));
        let n = &mut rec_len[rank as usize];
        *n = n.saturating_add((buf.len() - start) as u32);
        if buf.len() > 60_000 {
            o.put(&buf)?;
            buf.clear();
        }
    }
    o.put(&buf)?;
    buf.clear();
    head[1] = o.pos - head[0];
    let n_records = built.len() as u64;
    let Built {
        names,
        order,
        rank,
        clusters,
        perm,
    } = built;
    drop((rank, clusters, perm));

    // Namen: frontkodiert, Blöcke zu 16.
    head[2] = o.pos;
    let mut nidx = Vec::new();
    let (mut last_noff, mut last_roff, mut roff) = (0u64, 0u64, 0u64);
    let mut prev: &[u8] = b"";
    for (r, &id) in order.iter().enumerate() {
        let s = names.get(id).as_bytes();
        if r % 16 == 0 {
            let noff = o.pos - head[2] + buf.len() as u64;
            put(&mut nidx, noff - last_noff);
            put(&mut nidx, roff - last_roff);
            (last_noff, last_roff) = (noff, roff);
            prev = b"";
        }
        let k = shared(prev, s);
        put(&mut buf, k as u64);
        put(&mut buf, (s.len() - k) as u64);
        buf.extend_from_slice(&s[k..]);
        put(&mut buf, u64::from(rec_len[r]));
        roff += u64::from(rec_len[r]);
        prev = s;
        if buf.len() > 60_000 {
            o.put(&buf)?;
            buf.clear();
        }
    }
    o.put(&buf)?;
    buf.clear();
    head[3] = o.pos - head[2];
    drop(rec_len);

    // Schlüssel: jeder Wortanfang, sortiert, frontkodiert, Blöcke zu 64.
    let mut ktext = String::new();
    let mut keys: Vec<(u32, u32, u32, u16)> = Vec::new();
    for (r, &id) in order.iter().enumerate() {
        for (k, word) in keys_of(names.get(id)) {
            let s = ktext.len() as u32;
            ktext.push_str(&k);
            keys.push((s, ktext.len() as u32, r as u32, word));
        }
    }
    drop(names);
    drop(order);
    let kt = |k: &(u32, u32, u32, u16)| &ktext.as_bytes()[k.0 as usize..k.1 as usize];
    keys.sort_unstable_by(|a, b| kt(a).cmp(kt(b)).then(a.2.cmp(&b.2)));
    head[4] = o.pos;
    let mut kidx = Vec::new();
    let mut last_koff = 0u64;
    let mut prev: &[u8] = b"";
    for (i, k) in keys.iter().enumerate() {
        let s = kt(k);
        if i % 64 == 0 {
            let koff = o.pos - head[4] + buf.len() as u64;
            put(&mut kidx, koff - last_koff);
            put(&mut kidx, s.len() as u64);
            kidx.extend_from_slice(s);
            last_koff = koff;
            prev = b"";
        }
        let sh = shared(prev, s);
        put(&mut buf, sh as u64);
        put(&mut buf, (s.len() - sh) as u64);
        buf.extend_from_slice(&s[sh..]);
        put(&mut buf, u64::from(k.2));
        put(&mut buf, u64::from(k.3));
        prev = s;
        if buf.len() > 60_000 {
            o.put(&buf)?;
            buf.clear();
        }
    }
    o.put(&buf)?;
    buf.clear();
    head[5] = o.pos - head[4];
    let n_keys = keys.len() as u64;
    drop(keys);
    drop(ktext);

    // Orte.
    head[6] = o.pos;
    for &i in &places {
        let p = orte.info(i).unwrap_or(orte::PlaceInfo {
            name: "",
            kind: Kind::Other,
            population: 0,
            lon: 0.0,
            lat: 0.0,
            parent: None,
        });
        put(&mut buf, p.name.len() as u64);
        buf.extend_from_slice(p.name.as_bytes());
        put(&mut buf, u64::from(kind_index(p.kind)));
        put(&mut buf, u64::from(p.population));
        put(&mut buf, zz((p.lon * 1e5).round() as i64));
        put(&mut buf, zz((p.lat * 1e5).round() as i64));
    }
    o.put(&buf)?;
    buf.clear();
    head[7] = o.pos - head[6];
    head[8] = o.pos;
    o.put(&nidx)?;
    head[9] = o.pos - head[8];
    head[10] = o.pos;
    o.put(&kidx)?;
    head[11] = o.pos - head[10];
    head[12] = n_records;
    head[13] = n_names;
    head[14] = n_keys;
    head[15] = places.len() as u64;
    head[17] = o.pos;
    head[16] = u64::from(head_crc(o.crc, &head));
    let Out { mut w, pos, .. } = o;
    w.seek(SeekFrom::Start(header_pos))?;
    let mut hb = Vec::with_capacity(H_LEN);
    for v in head {
        hb.extend_from_slice(&v.to_le_bytes());
    }
    w.write_all(&hb)?;
    w.flush()?;
    Ok(Written {
        records: n_records,
        names: head[13],
        keys: n_keys,
        places: places.len() as u64,
        bytes: pos,
    })
}

fn kind_index(k: Kind) -> u8 {
    Kind::ALL.iter().position(|x| *x == k).unwrap_or(13) as u8
}

// ---------------------------------------------------------------------------
// Datei lesen

/// Woher der Index kommt: Datei (positionsbasiert gelesen) oder Speicher
/// (ohne Datenordner).
enum Source {
    File(File),
    Mem(Vec<u8>),
}

impl Source {
    fn read_exact_at(&self, buf: &mut [u8], off: u64) -> io::Result<()> {
        match self {
            Source::File(f) => {
                if read_full_at(f, buf, off)? != buf.len() {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                Ok(())
            }
            Source::Mem(m) => {
                let s = usize::try_from(off)
                    .ok()
                    .and_then(|o| m.get(o..o.checked_add(buf.len())?))
                    .ok_or(io::ErrorKind::UnexpectedEof)?;
                buf.copy_from_slice(s);
                Ok(())
            }
        }
    }

    fn len(&self) -> io::Result<u64> {
        match self {
            Source::File(f) => Ok(f.metadata()?.len()),
            Source::Mem(m) => Ok(m.len() as u64),
        }
    }
}

/// Liest Varints aus einem Puffer (`None` bei Fehlern).
struct Cur<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Cur<'a> {
    fn v(&mut self) -> Option<u64> {
        pmtiles::varint(self.b, &mut self.pos)
    }

    fn bytes(&mut self, n: u64) -> Option<&'a [u8]> {
        let n = usize::try_from(n).ok()?;
        let s = self.b.get(self.pos..self.pos.checked_add(n)?)?;
        self.pos += n;
        Some(s)
    }

    fn done(&self) -> bool {
        self.pos >= self.b.len()
    }
}

/// Ein Ort im Straßenindex.
struct IPlace {
    name: (u32, u32),
    kind: Kind,
    pop: u32,
    lon: f64,
    lat: f64,
}

/// Ein Datensatz (eine Straße).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rec {
    settle: u32,
    part: u32,
    lon: f64,
    lat: f64,
    bbox: [f64; 4],
}

/// Straßenindex eines Pakets; im Arbeitsspeicher liegen nur Orte und
/// Blockverzeichnisse, der Rest wird bei Bedarf gelesen.
pub struct StreetIndex {
    src: Source,
    head: [u64; H_FIELDS],
    text: String,
    places: Vec<IPlace>,
    /// Vereinheitlichte Ortsnamen (eine oder zwei Formen je Ort): (Anfang, Ende, Ort).
    pkeys: Vec<(u32, u32, u32)>,
    ptext: String,
    /// Je Namensblock: Offset im Namensabschnitt, Offset der Datensätze.
    nblocks: Vec<(u64, u64)>,
    /// Je Schlüsselblock: Offset im Schlüsselabschnitt, erster Schlüssel.
    kblocks: Vec<u64>,
    kfirst: Vec<u8>,
    kfirst_ends: Vec<u32>,
    /// Höchste Zoomstufe des Pakets (begrenzt den Sprung).
    pub zmax: u8,
}

/// Höchstens so viel wird für eine Anfrage am Stück gelesen.
const MAX_READ: u64 = 64 << 20;

impl StreetIndex {
    /// Öffnet eine Index-Datei; passt sie nicht zu `identity` oder ist sie
    /// beschädigt (Prüfsumme), gibt es einen Fehler.
    pub fn open_file(path: &Path, identity: &str, zmax: u8) -> Result<Self, String> {
        let f = File::open(path).map_err(|e| e.to_string())?;
        Self::open(Source::File(f), identity, zmax)
    }

    /// Index aus dem Speicher (ohne Datenordner).
    pub fn from_bytes(b: Vec<u8>, identity: &str, zmax: u8) -> Result<Self, String> {
        Self::open(Source::Mem(b), identity, zmax)
    }

    fn open(src: Source, identity: &str, zmax: u8) -> Result<Self, String> {
        let bad = |w: &str| format!("Straßenindex unbrauchbar ({w})");
        let len = src.len().map_err(|e| e.to_string())?;
        let pre = MAGIC.len() + identity.len() + 1;
        let mut start = vec![0u8; pre + H_LEN];
        src.read_exact_at(&mut start, 0)
            .map_err(|_| bad("zu kurz"))?;
        if &start[..MAGIC.len()] != MAGIC {
            return Err(bad("Format"));
        }
        if &start[MAGIC.len()..pre - 1] != identity.as_bytes() || start[pre - 1] != b'\n' {
            return Err(bad("anderes Paket"));
        }
        let mut head = [0u64; H_FIELDS];
        for (i, h) in head.iter_mut().enumerate() {
            let at = pre + i * 8;
            *h = u64::from_le_bytes(start[at..at + 8].try_into().unwrap_or_default());
        }
        let data = (pre + H_LEN) as u64;
        if head[17] != len {
            return Err(bad("Länge"));
        }
        for s in 0..6 {
            let (o, l) = (head[2 * s], head[2 * s + 1]);
            if o < data || o.checked_add(l).is_none_or(|e| e > len) {
                return Err(bad("Abschnitt"));
            }
        }
        // Prüfsumme über alles hinter dem Kopf.
        let mut crc = flate2::Crc::new();
        let mut buf = vec![0u8; 1 << 18];
        let mut pos = data;
        while pos < len {
            let n = (len - pos).min(buf.len() as u64) as usize;
            src.read_exact_at(&mut buf[..n], pos)
                .map_err(|_| bad("Lesefehler"))?;
            crc.update(&buf[..n]);
            pos += n as u64;
        }
        if u64::from(head_crc(crc, &head)) != head[16] {
            return Err(bad("Prüfsumme"));
        }
        drop(buf);
        let read = |o: u64, l: u64| -> Result<Vec<u8>, String> {
            if l > MAX_READ {
                return Err(bad("zu groß"));
            }
            let mut v = vec![0u8; l as usize];
            src.read_exact_at(&mut v, o)
                .map_err(|_| bad("Lesefehler"))?;
            Ok(v)
        };
        // Orte.
        let (n_names, n_keys, n_places) = (head[13], head[14], head[15]);
        let pb = read(head[6], head[7])?;
        if n_places > pb.len() as u64 / 5 + 1 {
            return Err(bad("Orte"));
        }
        let mut c = Cur { b: &pb, pos: 0 };
        let mut text = String::new();
        let mut places = Vec::with_capacity(n_places as usize);
        for _ in 0..n_places {
            let l = c.v().filter(|&l| l <= 1000).ok_or_else(|| bad("Orte"))?;
            let name = std::str::from_utf8(c.bytes(l).ok_or_else(|| bad("Orte"))?)
                .map_err(|_| bad("Orte"))?;
            let s = text.len() as u32;
            text.push_str(name);
            let kind = c
                .v()
                .and_then(|k| Kind::ALL.get(usize::try_from(k).ok()?).copied())
                .ok_or_else(|| bad("Orte"))?;
            let pop = c
                .v()
                .and_then(|p| u32::try_from(p).ok())
                .ok_or_else(|| bad("Orte"))?;
            let lon = unzz(c.v().ok_or_else(|| bad("Orte"))?) as f64 / 1e5;
            let lat = unzz(c.v().ok_or_else(|| bad("Orte"))?) as f64 / 1e5;
            places.push(IPlace {
                name: (s, text.len() as u32),
                kind,
                pop,
                lon,
                lat,
            });
        }
        if !c.done() {
            return Err(bad("Orte"));
        }
        drop(pb);
        let mut ptext = String::new();
        let mut pkeys = Vec::new();
        for (i, p) in places.iter().enumerate() {
            let name = &text[p.name.0 as usize..p.name.1 as usize];
            let a = fold(name, false);
            let e = fold(name, true);
            for k in [a.clone(), e].into_iter().enumerate() {
                if k.0 == 1 && k.1 == a {
                    continue;
                }
                let s = ptext.len() as u32;
                ptext.push_str(&k.1);
                pkeys.push((s, ptext.len() as u32, i as u32));
            }
        }
        ptext.shrink_to_fit();
        // Namensblöcke.
        let nb = read(head[8], head[9])?;
        let n_nblocks = n_names.div_ceil(16);
        if n_nblocks > nb.len() as u64 / 2 + 1 {
            return Err(bad("Namen"));
        }
        let mut c = Cur { b: &nb, pos: 0 };
        let mut nblocks = Vec::with_capacity(n_nblocks as usize);
        let (mut no, mut ro) = (0u64, 0u64);
        for _ in 0..n_nblocks {
            no = no
                .checked_add(c.v().ok_or_else(|| bad("Namen"))?)
                .ok_or_else(|| bad("Namen"))?;
            ro = ro
                .checked_add(c.v().ok_or_else(|| bad("Namen"))?)
                .ok_or_else(|| bad("Namen"))?;
            if no > head[3] || ro > head[1] {
                return Err(bad("Namen"));
            }
            nblocks.push((no, ro));
        }
        if !c.done() {
            return Err(bad("Namen"));
        }
        // Schlüsselblöcke.
        let kb = read(head[10], head[11])?;
        let n_kblocks = n_keys.div_ceil(64);
        if n_kblocks > kb.len() as u64 / 2 + 1 {
            return Err(bad("Schlüssel"));
        }
        let mut c = Cur { b: &kb, pos: 0 };
        let mut kblocks = Vec::with_capacity(n_kblocks as usize);
        let (mut kfirst, mut kfirst_ends) = (Vec::new(), Vec::new());
        let mut ko = 0u64;
        for _ in 0..n_kblocks {
            ko = ko
                .checked_add(c.v().ok_or_else(|| bad("Schlüssel"))?)
                .ok_or_else(|| bad("Schlüssel"))?;
            if ko > head[5] {
                return Err(bad("Schlüssel"));
            }
            let l = c.v().filter(|&l| l <= 4 * MAX_NAME as u64);
            let k = l.and_then(|l| c.bytes(l)).ok_or_else(|| bad("Schlüssel"))?;
            kblocks.push(ko);
            kfirst.extend_from_slice(k);
            kfirst_ends.push(kfirst.len() as u32);
        }
        if !c.done() {
            return Err(bad("Schlüssel"));
        }
        kfirst.shrink_to_fit();
        Ok(StreetIndex {
            src,
            head,
            text,
            places,
            pkeys,
            ptext,
            nblocks,
            kblocks,
            kfirst,
            kfirst_ends,
            zmax,
        })
    }

    /// Anzahl der Straßen.
    pub fn len(&self) -> u64 {
        self.head[12]
    }

    /// Ungefährer Speicherbedarf (ohne Speicherabbild) in Byte.
    pub fn memory(&self) -> usize {
        let own = self.text.capacity()
            + self.places.capacity() * std::mem::size_of::<IPlace>()
            + self.pkeys.capacity() * 12
            + self.ptext.capacity()
            + self.nblocks.capacity() * 16
            + self.kblocks.capacity() * 8
            + self.kfirst.capacity()
            + self.kfirst_ends.capacity() * 4;
        own + match &self.src {
            Source::Mem(m) => m.capacity(),
            Source::File(_) => 0,
        }
    }

    fn read(&self, off: u64, len: u64, buf: &mut Vec<u8>) -> Option<()> {
        if len > MAX_READ {
            return None;
        }
        buf.clear();
        buf.resize(len as usize, 0);
        self.src.read_exact_at(buf, off).ok()
    }

    fn first_key(&self, b: usize) -> &[u8] {
        let s = if b == 0 { 0 } else { self.kfirst_ends[b - 1] };
        &self.kfirst[s as usize..self.kfirst_ends[b] as usize]
    }

    /// Ruft `f(rang, wortnummer, schlüssel == prefix)` für jeden Schlüssel auf,
    /// der mit `prefix` beginnt (bis `f` `false` liefert).
    fn scan_keys(&self, prefix: &[u8], f: &mut dyn FnMut(u32, u16, bool) -> bool) {
        let nb = self.kblocks.len();
        let mut b = {
            // Erster Block, dessen erster Schlüssel ≥ prefix ist; davor kann
            // der Bereich schon beginnen.
            let (mut lo, mut hi) = (0, nb);
            while lo < hi {
                let mid = (lo + hi) / 2;
                if self.first_key(mid) < prefix {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            lo.saturating_sub(1)
        };
        let mut buf = Vec::new();
        let mut key: Vec<u8> = Vec::new();
        while b < nb {
            let start = self.kblocks[b];
            let end = self.kblocks.get(b + 1).copied().unwrap_or(self.head[5]);
            if end < start
                || self
                    .read(self.head[4] + start, end - start, &mut buf)
                    .is_none()
            {
                return;
            }
            let mut c = Cur { b: &buf, pos: 0 };
            key.clear();
            while !c.done() {
                let (Some(sh), Some(l)) = (c.v(), c.v()) else {
                    return;
                };
                let Some(rest) = c.bytes(l) else { return };
                if sh as usize > key.len() {
                    return;
                }
                key.truncate(sh as usize);
                key.extend_from_slice(rest);
                let (Some(rank), Some(word)) = (c.v(), c.v()) else {
                    return;
                };
                if key.as_slice() < prefix {
                    continue;
                }
                if !key.starts_with(prefix) {
                    return;
                }
                let rank = u32::try_from(rank).unwrap_or(NONE);
                let word = u16::try_from(word).unwrap_or(u16::MAX);
                if !f(rank, word, key.len() == prefix.len()) {
                    return;
                }
            }
            b += 1;
        }
    }

    /// Name Nummer `rank` mit Lage und Länge seiner Datensätze.
    fn name_entry(
        &self,
        rank: u32,
        cache: &mut HashMap<usize, Vec<(String, u64, u64)>>,
    ) -> Option<(String, u64, u64)> {
        let b = rank as usize / 16;
        if b >= self.nblocks.len() {
            return None;
        }
        if let std::collections::hash_map::Entry::Vacant(slot) = cache.entry(b) {
            let (start, roff) = self.nblocks[b];
            let end = self.nblocks.get(b + 1).map_or(self.head[3], |n| n.0);
            let mut buf = Vec::new();
            self.read(self.head[2] + start, end.checked_sub(start)?, &mut buf)?;
            let mut c = Cur { b: &buf, pos: 0 };
            let mut out = Vec::with_capacity(16);
            let mut prev: Vec<u8> = Vec::new();
            let mut ro = roff;
            while !c.done() && out.len() < 16 {
                let sh = usize::try_from(c.v()?).ok()?;
                let l = c.v()?;
                if sh > prev.len() {
                    return None;
                }
                prev.truncate(sh);
                prev.extend_from_slice(c.bytes(l)?);
                let rl = c.v()?;
                out.push((String::from_utf8(prev.clone()).ok()?, ro, rl));
                ro = ro.checked_add(rl)?;
            }
            slot.insert(out);
        }
        cache.get(&b)?.get(rank as usize % 16).cloned()
    }

    fn records(&self, off: u64, len: u64, out: &mut Vec<Rec>) -> Option<()> {
        let mut buf = Vec::new();
        if off.checked_add(len)? > self.head[1] {
            return None;
        }
        self.read(self.head[0] + off, len, &mut buf)?;
        let mut c = Cur { b: &buf, pos: 0 };
        while !c.done() {
            let place = |v: u64| -> Option<u32> {
                if v == 0 {
                    Some(NONE)
                } else {
                    let i = u32::try_from(v - 1).ok()?;
                    ((i as usize) < self.places.len()).then_some(i)
                }
            };
            let settle = place(c.v()?)?;
            let part = place(c.v()?)?;
            let (rlon, rlat) = match self.places.get(settle as usize) {
                Some(p) => (p.lon, p.lat),
                None => (0.0, 0.0),
            };
            let lon = rlon + unzz(c.v()?) as f64 / 1e5;
            let lat = rlat + unzz(c.v()?) as f64 / 1e5;
            let mut d = [0.0; 4];
            for x in &mut d {
                *x = c.v()? as f64 / 1e4;
            }
            out.push(Rec {
                settle,
                part,
                lon,
                lat,
                bbox: [lon - d[0], lat - d[1], lon + d[2], lat + d[3]],
            });
        }
        Some(())
    }

    fn place_name(&self, i: u32) -> Option<&str> {
        let p = self.places.get(i as usize)?;
        Some(&self.text[p.name.0 as usize..p.name.1 as usize])
    }

    /// Orte, deren Name (ein Wortanfang) zu `q` passt (`q` ohne Leerzeichen).
    fn matching_places(&self, qs: &[String]) -> Vec<bool> {
        let mut out = vec![false; self.places.len()];
        for &(s, e, i) in &self.pkeys {
            let key = &self.ptext[s as usize..e as usize];
            if qs.iter().any(|q| orte::match_key(key, q).is_some()) {
                out[i as usize] = true;
            }
        }
        out
    }

    /// Sucht Straßen (siehe [`Query`]) und hängt bis zu `limit` Treffer an `out`.
    pub fn search(&self, q: &Query, limit: usize, out: &mut Vec<StreetHit>) {
        if limit == 0 {
            return;
        }
        // Leichte Kandidaten (ohne eigene Zeichenketten); nur die besten
        // `limit` werden am Ende zu Treffern. Speicher: höchstens 4 × `limit`.
        let mut best: Vec<Light> = Vec::new();
        let mut names: Vec<String> = Vec::new();
        let mut decoded = 0usize;
        let mut cache = HashMap::new();
        let cmp = |names: &[String], a: &Light, b: &Light| {
            a.rank
                .cmp(&b.rank)
                .then(a.dist.total_cmp(&b.dist))
                .then_with(|| names[a.name as usize].cmp(&names[b.name as usize]))
                .then_with(|| {
                    self.place_name(a.rec.settle)
                        .cmp(&self.place_name(b.rec.settle))
                })
                .then_with(|| {
                    self.place_name(a.rec.part)
                        .cmp(&self.place_name(b.rec.part))
                })
                .then(a.rec.lon.total_cmp(&b.rec.lon))
        };
        for interp in &q.interps {
            let filter = match &interp.place {
                Some(pq) => {
                    let m = self.matching_places(pq);
                    if !m.contains(&true) {
                        continue;
                    }
                    Some(m)
                }
                None => None,
            };
            // Kandidaten: Rang → (ganzer Name, Wortnummer).
            let mut cand: HashMap<u32, (bool, u16)> = HashMap::new();
            let short = interp.street.iter().all(|v| v.len() <= 3);
            let (max_names, max_records) = if short {
                (MAX_CANDIDATE_NAMES_SHORT, MAX_RECORDS_SHORT)
            } else {
                (MAX_CANDIDATE_NAMES, MAX_RECORDS)
            };
            for v in &interp.street {
                let mut scanned = 0;
                self.scan_keys(v.as_bytes(), &mut |rank, word, whole| {
                    scanned += 1;
                    let exact = whole && word == 0;
                    let e = cand.entry(rank).or_insert((exact, word));
                    if (!exact, word) < (!e.0, e.1) {
                        *e = (exact, word);
                    }
                    scanned < MAX_SCAN_KEYS && cand.len() < max_names
                });
            }
            let mut ranks: Vec<(u32, (bool, u16))> = cand.into_iter().collect();
            ranks.sort_unstable_by_key(|r| r.0);
            let mut recs = Vec::new();
            for (rank, (exact, word)) in ranks {
                let Some((name, off, len)) = self.name_entry(rank, &mut cache) else {
                    continue;
                };
                recs.clear();
                if self.records(off, len, &mut recs).is_none() {
                    continue;
                }
                decoded += recs.len();
                let ni = names.len() as u32;
                names.push(name);
                let mut used = false;
                for r in &recs {
                    if let Some(m) = &filter {
                        let hit = |i: u32| m.get(i as usize).copied().unwrap_or(false);
                        if !hit(r.settle) && !hit(r.part) {
                            continue;
                        }
                    }
                    used = true;
                    best.push(self.light(ni, r, exact, filter.is_some(), word, q.center));
                    if best.len() >= 4 * limit {
                        best.select_nth_unstable_by(limit - 1, |a, b| cmp(&names, a, b));
                        best.truncate(limit);
                    }
                }
                if !used {
                    names.pop();
                }
                if decoded > max_records {
                    break;
                }
            }
            if decoded > MAX_RECORDS {
                break;
            }
        }
        best.sort_by(|a, b| cmp(&names, a, b));
        best.truncate(limit);
        out.extend(best.iter().map(|l| self.hit(&names[l.name as usize], l)));
    }

    fn light(
        &self,
        name: u32,
        r: &Rec,
        exact: bool,
        restricted: bool,
        word: u16,
        center: Option<(f64, f64)>,
    ) -> Light {
        let place = self.places.get(r.settle as usize);
        let (tier, pop) = place.map_or((9, 0), |p| (p.kind.tier(), p.pop));
        let dist = center.map(|c| dist_km(c, (r.lon, r.lat)));
        Light {
            rank: (
                u8::from(!exact),
                u8::from(!restricted),
                u8::from(word > 0),
                dist.map_or(0, |d| (1.0 + d).log2().floor() as u32),
                tier,
                u32::MAX - pop,
            ),
            dist: dist.unwrap_or(0.0),
            name,
            rec: *r,
        }
    }

    fn hit(&self, name: &str, l: &Light) -> StreetHit {
        StreetHit {
            name: name.to_string(),
            place: self.place_name(l.rec.settle).map(str::to_string),
            part: self.place_name(l.rec.part).map(str::to_string),
            lon: l.rec.lon,
            lat: l.rec.lat,
            bbox: l.rec.bbox,
            zmax: self.zmax,
            rank: l.rank,
            dist: l.dist,
        }
    }
}

/// Ein Kandidat während der Suche (Name als Nummer in der Namensliste der Anfrage).
#[derive(Debug, Clone, Copy)]
struct Light {
    rank: (u8, u8, u8, u32, u8, u32),
    dist: f64,
    name: u32,
    rec: Rec,
}

// ---------------------------------------------------------------------------
// Suche

/// Eine Lesart der Anfrage: Straßenteil (vereinheitlicht, ohne Leerzeichen,
/// je Umlautform) und ggf. Ortsteil („hauptstr bielefeld“, „Hauptstraße, Bielefeld“).
#[derive(Debug, Clone, PartialEq)]
pub struct Interp {
    street: Vec<String>,
    place: Option<Vec<String>>,
}

/// Eine aufbereitete Anfrage.
#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    interps: Vec<Interp>,
    /// Mittelpunkt der Kartenansicht (Länge, Breite) für die Reihenfolge.
    center: Option<(f64, f64)>,
}

fn variants(f: impl Fn(bool) -> String) -> Vec<String> {
    let (a, e) = (f(false), f(true));
    if a == e {
        vec![a]
    } else {
        vec![a, e]
    }
}

fn interp(street: &str, place: Option<&str>) -> Option<Interp> {
    let st = variants(|e| canon_query(street, e));
    if st[0].len() < 2 {
        return None;
    }
    let place = match place {
        Some(p) => {
            let pv = variants(|e| fold(p, e).replace(' ', ""));
            if pv[0].len() < 3 {
                return None;
            }
            Some(pv)
        }
        None => None,
    };
    Some(Interp { street: st, place })
}

impl Query {
    /// Zerlegt die Eingabe: ganze Eingabe als Straße, außerdem „Straße Ort“ an
    /// den letzten Leerzeichen bzw. „Straße, Ort“ am Komma.
    pub fn parse(q: &str, center: Option<(f64, f64)>) -> Self {
        let mut interps = Vec::new();
        if let Some((street, place)) = q.split_once(',') {
            if fold(place, false).is_empty() {
                interps.extend(interp(street, None));
            } else {
                interps.extend(interp(street, Some(place)));
            }
        } else {
            interps.extend(interp(q, None));
            let words: Vec<&str> = q.split_whitespace().collect();
            for k in (1..words.len()).rev().take(3) {
                interps.extend(interp(&words[..k].join(" "), Some(&words[k..].join(" "))));
            }
        }
        Query { interps, center }
    }
}

/// Ein Straßentreffer.
#[derive(Debug, Clone, PartialEq)]
pub struct StreetHit {
    /// Name.
    pub name: String,
    /// Ort, zu dem die Straße gehört.
    pub place: Option<String>,
    /// Stadtteil.
    pub part: Option<String>,
    /// Punkt auf der Straße (Länge).
    pub lon: f64,
    /// Punkt auf der Straße (Breite).
    pub lat: f64,
    /// Ausdehnung: West, Süd, Ost, Nord.
    pub bbox: [f64; 4],
    /// Höchste Zoomstufe des Pakets.
    pub zmax: u8,
    /// Reihenfolge: ganzer Name, mit Ort eingegrenzt, Wortanfang, Nähe (Stufe),
    /// Ortsgröße (Art, Einwohner).
    rank: (u8, u8, u8, u32, u8, u32),
    dist: f64,
}

impl StreetHit {
    fn order(a: &Self, b: &Self) -> std::cmp::Ordering {
        a.rank
            .cmp(&b.rank)
            .then(a.dist.total_cmp(&b.dist))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.place.cmp(&b.place))
            .then_with(|| a.part.cmp(&b.part))
            .then(a.lon.total_cmp(&b.lon))
    }

    /// Passt der ganze Name (nicht nur ein Anfang oder ein späteres Wort)?
    pub fn ganzer_name(&self) -> bool {
        self.rank.0 == 0
    }

    /// Passt die Eingabe am Anfang des Namens (nicht erst bei einem späteren
    /// Wort wie „Weg“ in „Van-Randenborgh-Weg“)?
    pub fn am_anfang(&self) -> bool {
        self.rank.2 == 0
    }

    /// Zoomstufe, auf der die ganze Straße zu sehen ist, höchstens die höchste
    /// Zoomstufe des Pakets (darüber würde nur vergrößert). Die Oberfläche passt
    /// selbst an die Ausdehnung an und nimmt dies als Obergrenze.
    pub fn zoom(&self) -> u8 {
        let [w, s, e, n] = self.bbox;
        let merc = |lat: f64| {
            let r = lat.clamp(-85.0, 85.0).to_radians();
            (std::f64::consts::FRAC_PI_4 + r / 2.0).tan().ln() / (2.0 * std::f64::consts::PI)
        };
        let zw = (480.0 * 360.0 / (512.0 * (e - w).max(1e-6))).log2();
        let zh = (320.0 / (512.0 * (merc(n) - merc(s)).max(1e-9))).log2();
        let z = zw.min(zh).floor().clamp(10.0, 17.0) as u8;
        z.min(self.zmax)
    }
}

/// Doppelte Treffer aus mehreren Paketen (gleicher Name, gleicher Ort, nahe)
/// oder Stücke derselben Straße, die in der Liste gleich aussähen (gleicher Ort
/// und Ortsteil, unter 10 km entfernt): nur der erste bleibt.
pub(crate) fn same(a: &StreetHit, b: &StreetHit) -> bool {
    let d = dist_km((a.lon, a.lat), (b.lon, b.lat));
    a.name == b.name
        && a.place == b.place
        && (d < 2.0
            || (a.place.is_some() && a.part == b.part && d < 10.0)
            || (a.bbox[0] <= b.bbox[2]
                && b.bbox[0] <= a.bbox[2]
                && a.bbox[1] <= b.bbox[3]
                && b.bbox[1] <= a.bbox[3]))
}

// ---------------------------------------------------------------------------
// Aufbau im Hintergrund

/// Zustand der Straßensuche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Wird (noch) aufgebaut; Treffer aus fertigen Paketen gibt es schon.
    Building,
    /// Fertig.
    Ready,
    /// Fertig, aber ohne Datenordner waren Pakete zu groß für den Arbeitsspeicher.
    Partial,
}

/// Das Straßenverzeichnis aller Pakete.
#[derive(Default)]
pub struct Strassen {
    /// 0 im Aufbau, 1 fertig, 2 fertig mit ausgelassenen Paketen.
    ready: AtomicU8,
    indexes: std::sync::RwLock<Vec<StreetIndex>>,
}

/// Kennung eines Pakets für den Zwischenspeicher.
pub fn identity(pack: &Pack) -> String {
    format!("{} {} z{}", pack.name, pack.etag, scan_zoom(pack))
}

/// Pfad der Index-Datei eines Pakets.
pub fn cache_path(dir: &Path, pack: &Pack) -> PathBuf {
    dir.join("orte").join(format!("{}.strassen", pack.id))
}

/// Kennzahlen eines Aufbaus.
#[derive(Debug, Default, Clone)]
pub struct Stats {
    /// Gelesene Kacheln.
    pub tiles: u64,
    /// Kacheln, die nicht gelesen werden konnten.
    pub bad_tiles: u64,
    /// Straßenstücke vor dem Zusammenführen.
    pub pieces: u64,
}

/// Liest alle Straßen eines Pakets (mit `workers` Threads).
pub fn extract(pack: &Pack, loc: &Locator, workers: usize) -> Result<(Built, Stats), String> {
    let builder = Mutex::new(Builder::default());
    let fatal: Mutex<Option<String>> = Mutex::new(None);
    let (tiles, bad, pieces) = (AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0));
    let workers = workers.max(1);
    let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<TileSpan>>(workers * 2);
    let rx = Mutex::new(rx);
    let walked = std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                let (mut raw, mut tile) = (Vec::new(), Vec::new());
                let mut sc = Scratch::default();
                let mut batch = Batch::default();
                loop {
                    let spans = rx.lock().unwrap_or_else(|e| e.into_inner()).recv();
                    let Ok(spans) = spans else { break };
                    batch.text.clear();
                    batch.pieces.clear();
                    for span in spans {
                        tiles.fetch_add(1, Ordering::Relaxed);
                        let ok = pack.read_tile(&span, &mut raw, &mut tile).is_ok()
                            && pmtiles::tile_zxy(span.tile_id).is_some_and(|zxy| {
                                pieces_in_tile(&tile, zxy, loc, &mut sc, &mut batch).is_ok()
                            });
                        if !ok {
                            bad.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    if batch.pieces.is_empty() {
                        continue;
                    }
                    pieces.fetch_add(batch.pieces.len() as u64, Ordering::Relaxed);
                    let mut b = builder.lock().unwrap_or_else(|e| e.into_inner());
                    if let Err(e) = b.add_batch(&batch) {
                        *fatal.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
                    }
                }
            });
        }
        let tx = tx;
        let mut spans = Vec::with_capacity(64);
        let z = scan_zoom(pack);
        let r = pack.tile_spans(z..=z, &mut |span| {
            spans.push(span);
            if spans.len() == 64 {
                if fatal.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                    return false;
                }
                if tx.send(std::mem::take(&mut spans)).is_err() {
                    return false;
                }
            }
            true
        });
        if !spans.is_empty() {
            let _ = tx.send(spans);
        }
        drop(tx);
        r
    });
    walked?;
    if let Some(e) = fatal.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(e);
    }
    let b = builder.into_inner().unwrap_or_else(|e| e.into_inner());
    let stats = Stats {
        tiles: tiles.into_inner(),
        bad_tiles: bad.into_inner(),
        pieces: pieces.into_inner(),
    };
    Ok((b.finish(), stats))
}

/// Kann dieses Paket Straßen liefern?
pub fn has_streets(pack: &Pack) -> bool {
    pack.header.tile_type == TileType::Mvt && pack.header.max_zoom >= SCAN_ZOOM
}

impl Strassen {
    /// Ein fertiges Verzeichnis (für Tests).
    #[cfg(test)]
    pub fn ready(v: Vec<StreetIndex>) -> Self {
        let s = Self::default();
        *s.indexes.write().unwrap() = v;
        s.ready.store(1, Ordering::Release);
        s
    }

    /// Zustand.
    pub fn status(&self) -> Status {
        match self.ready.load(Ordering::Acquire) {
            0 => Status::Building,
            1 => Status::Ready,
            _ => Status::Partial,
        }
    }

    /// Sucht in allen fertigen Paketen.
    pub fn search(&self, q: &str, center: Option<(f64, f64)>, limit: usize) -> Vec<StreetHit> {
        let query = Query::parse(q, center);
        if query.interps.is_empty() || limit == 0 {
            return Vec::new();
        }
        let idx = self.indexes.read().unwrap_or_else(|e| e.into_inner());
        let mut all = Vec::new();
        // Etwas mehr je Paket: Doppel fallen beim Zusammenführen weg.
        for i in idx.iter() {
            i.search(&query, limit * 2, &mut all);
        }
        drop(idx);
        all.sort_by(StreetHit::order);
        let mut out: Vec<StreetHit> = Vec::new();
        for h in all {
            if out.len() >= limit {
                break;
            }
            if !out.iter().any(|o| same(o, &h)) {
                out.push(h);
            }
        }
        out
    }

    /// Baut das Verzeichnis für `packs` (im aufrufenden Thread). `orte` ist das
    /// fertige Ortsverzeichnis (für die Zuordnung „Straße in …“).
    pub fn build(
        &self,
        packs: &[Pack],
        orte: &orte::Index,
        cache_dir: Option<&Path>,
        log: &mut dyn FnMut(String),
    ) {
        let start = Instant::now();
        let workers = std::thread::available_parallelism()
            .map_or(1, |n| n.get() / 2)
            .clamp(1, 4);
        let mut loc: Option<Locator> = None;
        let (mut in_memory, mut mem_tiles, mut skipped) = (0u64, 0u64, false);
        // Detailreichste Pakete zuerst: ihre Treffer gewinnen bei Doppeln.
        let mut order: Vec<&Pack> = packs.iter().filter(|p| has_streets(p)).collect();
        order.sort_by_key(|p| p.len);
        for pack in packs.iter().filter(|p| !has_streets(p)) {
            log(format!(
                "Straßenverzeichnis „{}“: keine Straßen (Zoom bis {}, nötig {SCAN_ZOOM})",
                pack.name, pack.header.max_zoom
            ));
        }
        for pack in order {
            let t = Instant::now();
            let id = identity(pack);
            let zmax = pack.header.max_zoom;
            if let Some(dir) = cache_dir {
                if let Ok(ix) = StreetIndex::open_file(&cache_path(dir, pack), &id, zmax) {
                    log(format!(
                        "Straßenverzeichnis „{}“: {} Straßen aus dem Zwischenspeicher ({} ms)",
                        pack.name,
                        ix.len(),
                        t.elapsed().as_millis()
                    ));
                    self.push(ix);
                    continue;
                }
            }
            if cache_dir.is_none() {
                // Ohne Datenordner: nur, was klein genug für den Arbeitsspeicher ist.
                let mut n = 0u64;
                let z = scan_zoom(pack);
                let _ = pack.tile_spans(z..=z, &mut |_| {
                    n += 1;
                    true
                });
                // In z14-Kacheln umgerechnet (eine z14-Kachel = vier z15-Kacheln).
                n >>= 2 * u32::from(z.saturating_sub(SCAN_ZOOM));
                if mem_tiles + n > MAX_MEMORY_TILES {
                    log(format!(
                        "Straßenverzeichnis „{}“ ausgelassen: ohne Datenordner zu groß ({n} Kacheln)",
                        pack.name
                    ));
                    skipped = true;
                    continue;
                }
                mem_tiles += n;
            }
            let loc = loc.get_or_insert_with(|| Locator::new(orte));
            let (built, s) = match extract(pack, loc, workers) {
                Ok(b) => b,
                Err(e) => {
                    log(format!(
                        "Straßenverzeichnis „{}“ übersprungen: {e}",
                        pack.name
                    ));
                    continue;
                }
            };
            let read_ms = t.elapsed().as_millis();
            let result = match cache_dir {
                Some(dir) => write_file(dir, pack, &id, built, orte, loc).and_then(|w| {
                    StreetIndex::open_file(&cache_path(dir, pack), &id, zmax).map(|ix| (w, ix))
                }),
                None => {
                    let mut cur = io::Cursor::new(Vec::new());
                    match write_index(&mut cur, &id, built, orte, loc) {
                        Ok(w) if in_memory + w.bytes > MAX_MEMORY_INDEX => Err(format!(
                            "ohne Datenordner zu groß für den Arbeitsspeicher ({} MB)",
                            w.bytes >> 20
                        )),
                        Ok(w) => {
                            in_memory += w.bytes;
                            let mut v = cur.into_inner();
                            v.shrink_to_fit();
                            StreetIndex::from_bytes(v, &id, zmax).map(|ix| (w, ix))
                        }
                        Err(e) => Err(e.to_string()),
                    }
                }
            };
            match result {
                Ok((w, ix)) => {
                    let mut msg = format!(
                        "Straßenverzeichnis „{}“: {} Straßen, {} Namen, {} Schlüssel, {} Orte ({} Stücke) aus {} Kacheln in {} ms (Lesen {} ms), Index {} KB{}",
                        pack.name,
                        w.records,
                        w.names,
                        w.keys,
                        w.places,
                        s.pieces,
                        s.tiles,
                        t.elapsed().as_millis(),
                        read_ms,
                        w.bytes >> 10,
                        if cache_dir.is_some() { "" } else { " im Arbeitsspeicher" }
                    );
                    if s.bad_tiles > 0 {
                        msg.push_str(&format!(", {} Kacheln unlesbar", s.bad_tiles));
                    }
                    log(msg);
                    self.push(ix);
                }
                Err(e) => {
                    skipped |= cache_dir.is_none();
                    log(format!(
                        "Straßenverzeichnis „{}“ übersprungen: {e}",
                        pack.name
                    ));
                }
            }
        }
        let idx = self.indexes.read().unwrap_or_else(|e| e.into_inner());
        log(format!(
            "Straßenverzeichnis fertig: {} Straßen, ca. {} KB im Speicher, {} ms",
            idx.iter().map(StreetIndex::len).sum::<u64>(),
            idx.iter().map(StreetIndex::memory).sum::<usize>() >> 10,
            start.elapsed().as_millis()
        ));
        drop(idx);
        self.ready
            .store(if skipped { 2 } else { 1 }, Ordering::Release);
    }

    fn push(&self, ix: StreetIndex) {
        self.indexes
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .push(ix);
    }
}

/// Schreibt den Index eines Pakets in den Zwischenspeicher (Hilfsdatei, dann umbenennen).
fn write_file(
    dir: &Path,
    pack: &Pack,
    id: &str,
    built: Built,
    orte: &orte::Index,
    loc: &Locator,
) -> Result<Written, String> {
    let target = cache_path(dir, pack);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = target.with_extension("strassen.tmp");
    let r = (|| {
        let f = File::create(&tmp)?;
        let mut w = io::BufWriter::with_capacity(1 << 16, f);
        let written = write_index(&mut w, id, built, orte, loc)?;
        w.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        std::fs::rename(&tmp, &target)?;
        Ok::<_, io::Error>(written)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r.map_err(|e| format!("Zwischenspeicher nicht geschrieben: {e}"))
}

/// Entfernt Zwischenspeicher-Dateien von Paketen, die nicht mehr geladen sind
/// (nur eigene Dateien: `*.orte`, `*.strassen`, `*.tmp` in `<daten>/orte/`).
pub fn cleanup_cache(dir: &Path, packs: &[Pack], log: &mut dyn FnMut(String)) {
    let Ok(rd) = std::fs::read_dir(dir.join("orte")) else {
        return;
    };
    let ids: std::collections::HashSet<&str> = packs.iter().map(|p| p.id.as_str()).collect();
    for e in rd.flatten() {
        let path = e.path();
        let Some(file) = path.file_name().and_then(|f| f.to_str()) else {
            continue;
        };
        let Some((id, ext)) = file.split_once('.') else {
            continue;
        };
        let ours = matches!(ext, "orte" | "strassen" | "orte.tmp" | "strassen.tmp");
        // Hilfsdateien sind nach dem Aufbau immer verwaist.
        let orphan = !ids.contains(id) || ext.ends_with(".tmp");
        if ours && orphan && path.is_file() && std::fs::remove_file(&path).is_ok() {
            log(format!("Zwischenspeicher entfernt: {file}"));
        }
    }
}

/// Index aus einfachen Linien (Name, Punkte in Länge/Breite), im Speicher;
/// Orte für die Zuordnung aus `orte` (für Tests).
#[cfg(test)]
pub fn test_index(orte: &orte::Index, streets: &[(&str, &[(f64, f64)])], zmax: u8) -> StreetIndex {
    let loc = Locator::new(orte);
    let mut b = Builder::default();
    for (name, pts) in streets {
        let near = (0..loc.cands.len() as u32).collect::<Vec<_>>();
        let mid = pts[pts.len() / 2];
        let mut batch = Batch::default();
        batch.text.push_str(name);
        let bbox = pts
            .iter()
            .fold([i32::MAX, i32::MAX, i32::MIN, i32::MIN], |a, p| {
                [
                    a[0].min(micro(p.0)),
                    a[1].min(micro(p.1)),
                    a[2].max(micro(p.0)),
                    a[3].max(micro(p.1)),
                ]
            });
        batch.pieces.push(Piece {
            name: (0, name.len() as u32),
            settle: loc.settle(mid.0, mid.1, &near),
            bbox,
            pt: [micro(mid.0), micro(mid.1)],
            best: 100.0,
        });
        b.add_batch(&batch).unwrap();
    }
    let mut cur = io::Cursor::new(Vec::new());
    write_index(&mut cur, "test", b.finish(), orte, &loc).unwrap();
    StreetIndex::from_bytes(cur.into_inner(), "test", zmax).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mvt::build::{layer, line_layer, Line, Point};
    use crate::orte::{Orte, Place};
    use crate::pmtiles::tile_id;

    fn place(name: &str, kind: Kind, pop: u32, lon: f64, lat: f64) -> Place {
        Place {
            name: name.into(),
            alt: None,
            kind,
            population: pop,
            lon,
            lat,
            zoom: 13,
            zmax: 15,
        }
    }

    /// Orte rund um Bielefeld (wie im Paket, vereinfacht).
    fn orte() -> orte::Index {
        orte::Index::new(vec![
            place("Bielefeld", Kind::City, 334_000, 8.532, 52.019),
            place("Brackwede", Kind::Suburb, 40_000, 8.505, 51.990),
            place("Sieker", Kind::Suburb, 10_000, 8.565, 52.012),
            place("Oerlinghausen", Kind::Town, 17_000, 8.667, 51.955),
            place("Hillegossen", Kind::Suburb, 3_000, 8.620, 52.000),
            place("Lämershagen", Kind::Village, 900, 8.640, 52.040),
            place("Leopoldshöhe", Kind::Town, 16_000, 8.697, 52.010),
        ])
    }

    fn names(hits: &[StreetHit]) -> Vec<(String, Option<String>)> {
        hits.iter()
            .map(|h| (h.name.clone(), h.place.clone()))
            .collect()
    }

    #[test]
    fn normalization_and_abbreviations() {
        assert_eq!(canon("Detmolder Straße", false), "detmolder str");
        assert_eq!(canon("Hauptstraße", false), "hauptstr");
        assert_eq!(canon("Hauptstr.", false), "hauptstr");
        assert_eq!(canon("Jahnplatz", false), "jahnpl");
        assert_eq!(canon("Platz der Republik", false), "pl der republik");
        assert_eq!(canon("Strassenbahnweg", false), "strassenbahnweg");
        assert_eq!(canon("Mühlenweg", true), "muehlenweg");
        assert_eq!(canon("Mühlenweg", false), "muhlenweg");
        for q in [
            "detmolder str",
            "Detmolder Str.",
            "detmolder strasse",
            "Detmolder Straße",
            "Detmolderstr",
            "DETMOLDER-STRASSE",
            "detmolder stra",
            "detmolder straß",
        ] {
            assert_eq!(canon_query(q, false), "detmolderstr", "{q}");
        }
        assert_eq!(canon_query("Jahnpl.", false), "jahnpl");
        assert_eq!(canon_query("jahnpla", false), "jahnpl");
        assert_eq!(canon_query("Markt Platz", false), "marktpl");
        assert_eq!(
            canon_query("strand", false),
            "strand",
            "kein angefangenes „straße“"
        );
        assert_eq!(canon_query("Bielefelder Weg", false), "bielefelderweg");
        // Schlüssel: jeder Wortanfang (ohne Füllwörter), beide Umlautformen.
        let k = keys_of("Am Alten Mühlenweg");
        let ks: Vec<&str> = k.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            ks,
            [
                "amaltenmuhlenweg",
                "altenmuhlenweg",
                "muhlenweg",
                "amaltenmuehlenweg",
                "altenmuehlenweg",
                "muehlenweg"
            ]
        );
        assert_eq!(k[2].1, 2, "Wortnummer");
        let k = keys_of("Detmolder Straße");
        assert_eq!(
            k,
            [("detmolderstr".to_string(), 0)],
            "„Straße“ ist kein eigener Schlüssel"
        );
    }

    #[test]
    fn places_are_assigned_by_size_and_parts_belong_to_their_city() {
        let o = orte();
        let loc = Locator::new(&o);
        let all: Vec<u32> = (0..loc.cands.len() as u32).collect();
        let name = |i: u32| o.info(i).map(|p| p.name.to_string());
        // Mitten in Bielefeld, nahe Sieker: Ort ist Bielefeld, Ortsteil Sieker.
        let s = loc.settle(8.56, 52.01, &all);
        assert_eq!(name(s).as_deref(), Some("Bielefeld"));
        assert_eq!(name(loc.part(8.56, 52.01, s)).as_deref(), Some("Sieker"));
        // Brackwede gehört zu Bielefeld (Stadtteil).
        let s = loc.settle(8.506, 51.989, &all);
        assert_eq!(name(s).as_deref(), Some("Bielefeld"));
        assert_eq!(
            name(loc.part(8.506, 51.989, s)).as_deref(),
            Some("Brackwede")
        );
        // Dorf am Rand: das Dorf, nicht die Großstadt.
        assert_eq!(
            name(loc.settle(8.641, 52.041, &all)).as_deref(),
            Some("Lämershagen")
        );
        assert_eq!(
            name(loc.settle(8.668, 51.956, &all)).as_deref(),
            Some("Oerlinghausen")
        );
        // Weit weg von allem: kein Ort.
        assert_eq!(loc.settle(9.5, 52.9, &all), NONE);
        assert_eq!(loc.part(9.5, 52.9, NONE), NONE);
    }

    /// Kachel-Rasterposition eines Punktes.
    fn world(lon: f64, lat: f64, z: u8) -> (f64, f64) {
        let n = f64::from(1u32 << z);
        let r = lat.to_radians();
        (
            (lon + 180.0) / 360.0 * n,
            (1.0 - (r.tan() + 1.0 / r.cos()).ln() / std::f64::consts::PI) / 2.0 * n,
        )
    }

    /// Verteilt Linien (Name, Art, Punkte) auf z14-Kacheln: jedes Teilstück
    /// landet in den Kacheln seiner beiden Enden (wie mit Kachelpuffer).
    type Road<'a> = (&'a str, &'a str, &'a [(f64, f64)]);

    fn road_tiles(roads: &[Road<'_>]) -> Vec<(u64, Vec<u8>)> {
        type Parts = Vec<(String, String, Vec<Vec<(i64, i64)>>)>;
        let mut tiles: HashMap<(u32, u32), Parts> = HashMap::new();
        for (name, kind, pts) in roads {
            for w in pts.windows(2) {
                let mut keys: Vec<(u32, u32)> = w
                    .iter()
                    .map(|p| {
                        let (x, y) = world(p.0, p.1, 14);
                        (x as u32, y as u32)
                    })
                    .collect();
                keys.dedup();
                for (tx, ty) in keys {
                    let seg: Vec<(i64, i64)> = w
                        .iter()
                        .map(|p| {
                            let (x, y) = world(p.0, p.1, 14);
                            (
                                ((x - f64::from(tx)) * 4096.0).round() as i64,
                                ((y - f64::from(ty)) * 4096.0).round() as i64,
                            )
                        })
                        .collect();
                    let list = tiles.entry((tx, ty)).or_default();
                    match list.iter_mut().find(|l| l.0 == *name) {
                        Some(l) => l.2.push(seg),
                        None => list.push((name.to_string(), kind.to_string(), vec![seg])),
                    }
                }
            }
        }
        let mut tiles: Vec<_> = tiles.into_iter().collect();
        tiles.sort_by_key(|(k, _)| *k);
        tiles
            .into_iter()
            .map(|((x, y), list)| {
                let lines: Vec<Line> = list
                    .iter()
                    .map(|(n, k, parts)| Line {
                        parts: parts.clone(),
                        text: vec![("name", n.as_str()), ("kind", k.as_str())],
                    })
                    .collect();
                (tile_id(14, x, y), line_layer("roads", &lines))
            })
            .collect()
    }

    /// Strecke von `a` nach `b` in `n` Schritten.
    fn line(a: (f64, f64), b: (f64, f64), n: usize) -> Vec<(f64, f64)> {
        (0..=n)
            .map(|i| {
                let t = i as f64 / n as f64;
                (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
            })
            .collect()
    }

    type Got = (String, Option<String>, [i32; 4], [i32; 2]);

    /// Die Straßen des Beispiels (Detmolder Straße, Hauptstraße, Bahnstrecke)
    /// als Kacheln, in fester Reihenfolge.
    fn many_tiles() -> Vec<(u64, Vec<u8>)> {
        let detmolder = line((8.535, 52.015), (8.630, 51.990), 40);
        let haupt_brackwede = line((8.500, 51.988), (8.510, 51.994), 4);
        // Zweites Stück derselben Hauptstraße 600 m weiter (Lücke): gleiche Straße.
        let haupt_brackwede2 = line((8.515, 51.998), (8.518, 52.000), 2);
        let haupt_oerl = line((8.664, 51.954), (8.670, 51.957), 3);
        let bahn = line((8.53, 52.02), (8.56, 52.02), 3);
        road_tiles(&[
            ("Detmolder Straße", "major_road", &detmolder),
            ("Hauptstraße", "minor_road", &haupt_brackwede),
            ("Hauptstraße", "minor_road", &haupt_brackwede2),
            ("Hauptstraße", "minor_road", &haupt_oerl),
            ("Bahnstrecke", "rail", &bahn),
        ])
    }

    /// Baut die Straßen aus den Kacheln in der gegebenen Reihenfolge.
    fn build_got(tiles: &[(u64, Vec<u8>)]) -> (Vec<Got>, usize) {
        let o = orte();
        let loc = Locator::new(&o);
        let mut b = Builder::default();
        let mut sc = Scratch::default();
        let mut pieces = 0;
        for (id, t) in tiles {
            let mut batch = Batch::default();
            pieces_in_tile(
                t,
                pmtiles::tile_zxy(*id).unwrap(),
                &loc,
                &mut sc,
                &mut batch,
            )
            .unwrap();
            assert!(batch.pieces.iter().all(|p| batch.name(p) != "Bahnstrecke"));
            pieces += batch.pieces.len();
            b.add_batch(&batch).unwrap();
        }
        let built = b.finish();
        let got = built
            .iter()
            .map(|(r, c)| {
                (
                    built.names.get(built.order[r as usize]).to_string(),
                    o.info(c.settle).map(|p| p.name.to_string()),
                    c.bbox(),
                    c.pt,
                )
            })
            .collect();
        (got, pieces)
    }

    /// Der Punkt einer Straße hängt nicht von der Reihenfolge der Kacheln ab
    /// (im Betrieb liefern die Arbeiter-Threads ihre Stapel in wechselnder Folge).
    #[test]
    fn street_point_does_not_depend_on_tile_order() {
        let tiles = many_tiles();
        let (reference, _) = build_got(&tiles);
        let mut orders: Vec<Vec<(u64, Vec<u8>)>> = Vec::new();
        orders.push(tiles.iter().rev().cloned().collect());
        // Gemischt mit festem Startwert (einfacher Kongruenzgenerator).
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        for _ in 0..40 {
            let mut v = tiles.clone();
            for i in (1..v.len()).rev() {
                seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                v.swap(i, (seed >> 33) as usize % (i + 1));
            }
            orders.push(v);
        }
        for v in &orders {
            let ids: Vec<u64> = v.iter().map(|t| t.0).collect();
            assert_eq!(build_got(v).0, reference, "Reihenfolge {ids:?}");
        }
    }

    #[test]
    fn segments_from_many_tiles_become_one_street() {
        let tiles = many_tiles();
        assert!(tiles.len() >= 5, "mehrere Kacheln: {}", tiles.len());
        let (got, pieces) = build_got(&tiles);
        assert!(pieces > 5, "{pieces}");
        assert_eq!(got.len(), 3, "{got:?}");
        let d = &got[0];
        assert_eq!(
            (d.0.as_str(), d.1.as_deref()),
            ("Detmolder Straße", Some("Bielefeld"))
        );
        // Ausdehnung: die ganze Straße.
        assert!(
            d.2[0] <= micro(8.5351) && d.2[2] >= micro(8.6299),
            "{:?}",
            d.2
        );
        assert!(
            d.2[1] <= micro(51.9901) && d.2[3] >= micro(52.0149),
            "{:?}",
            d.2
        );
        // Punkt liegt auf der Straße (Abstand zur Geraden < 15 m) und nicht am Ende.
        let (px, py) = (f64::from(d.3[0]) / 1e6, f64::from(d.3[1]) / 1e6);
        let t = (px - 8.535) / (8.630 - 8.535);
        let on_line = 52.015 + (51.990 - 52.015) * t;
        assert!((py - on_line).abs() * 111_200.0 < 15.0, "{px} {py}");
        assert!(
            (0.2..0.8).contains(&t),
            "Punkt in der Mitte, nicht am Rand: {t}"
        );
        // Hauptstraße: Brackwede (zwei Stücke = eine Straße) und Oerlinghausen.
        let h: Vec<_> = got[1..]
            .iter()
            .map(|g| (g.0.as_str(), g.1.as_deref()))
            .collect();
        assert_eq!(
            h,
            [
                ("Hauptstraße", Some("Bielefeld")),
                ("Hauptstraße", Some("Oerlinghausen"))
            ]
        );
        assert!(
            got[1].2[2] >= micro(8.5179),
            "Lücke überbrückt: {:?}",
            got[1].2
        );
    }

    fn sample_index(zmax: u8) -> StreetIndex {
        let o = orte();
        test_index(
            &o,
            &[
                (
                    "Detmolder Straße",
                    &line((8.535, 52.015), (8.630, 51.990), 4),
                ),
                (
                    "Detmolder Straße",
                    &line((8.660, 51.958), (8.690, 51.950), 2),
                ),
                (
                    "Alte Detmolder Straße",
                    &line((8.613, 51.989), (8.621, 51.992), 2),
                ),
                ("Hauptstraße", &line((8.500, 51.988), (8.510, 51.994), 2)),
                ("Hauptstraße", &line((8.664, 51.954), (8.670, 51.957), 2)),
                ("Hauptstraße", &line((8.695, 52.008), (8.699, 52.012), 2)),
                ("Hauptstraßenweg", &line((8.70, 52.02), (8.71, 52.02), 2)),
                ("Jahnplatz", &[(8.5332, 52.0232)]),
                ("Mühlenweg", &line((8.64, 52.04), (8.645, 52.04), 2)),
                ("Feldweg", &line((9.5, 52.9), (9.51, 52.9), 2)),
            ],
            zmax,
        )
    }

    fn strassen(v: Vec<StreetIndex>) -> Strassen {
        Strassen::ready(v)
    }

    #[test]
    fn search_variants_and_place_filter() {
        let s = strassen(vec![sample_index(15)]);
        let bi = |q: &str| names(&s.search(q, Some((8.53, 52.02)), 20));
        let one = |n: &str, p: &str| (n.to_string(), Some(p.to_string()));
        for q in [
            "Detmolder Straße",
            "detmolder str",
            "Detmolderstr",
            "DETMOLDER-STR.",
            "detmolder stra",
        ] {
            let h = bi(q);
            assert_eq!(h[0], one("Detmolder Straße", "Bielefeld"), "{q}");
            assert_eq!(h[1], one("Detmolder Straße", "Oerlinghausen"), "{q}");
            assert_eq!(h[2].0, "Alte Detmolder Straße", "{q}: Wortanfang später");
        }
        // Umlaut, beide Schreibweisen; Platz mit Abkürzung.
        for q in ["Mühlenweg", "muehlenweg", "Muhlenw"] {
            assert_eq!(bi(q), [one("Mühlenweg", "Lämershagen")], "{q}");
        }
        assert_eq!(bi("jahnpl."), [one("Jahnplatz", "Bielefeld")]);
        assert_eq!(bi("Jahnplatz")[0].0, "Jahnplatz");
        // Ohne Ort (weit weg): Treffer ohne Ort.
        assert_eq!(bi("Feldweg"), [("Feldweg".to_string(), None)]);
        // Mit Ort eingegrenzt.
        assert_eq!(bi("hauptstr bielefeld"), [one("Hauptstraße", "Bielefeld")]);
        assert_eq!(
            bi("Hauptstraße, Oerlinghausen"),
            [one("Hauptstraße", "Oerlinghausen")]
        );
        assert_eq!(
            bi("hauptstr brackwede"),
            [one("Hauptstraße", "Bielefeld")],
            "Ortsteil zählt"
        );
        assert!(bi("hauptstr gibtsnicht").is_empty());
        assert!(bi("x").is_empty() && bi("").is_empty() && bi("  ,  ").is_empty());
        assert!(bi("str").len() <= 20);
    }

    #[test]
    fn ranking_exact_then_nearness_then_size() {
        let s = strassen(vec![sample_index(15)]);
        let hits = |q: &str, c| names(&s.search(q, c, 20));
        let places = |h: Vec<(String, Option<String>)>| -> Vec<String> {
            h.into_iter()
                .map(|(n, p)| format!("{n} · {}", p.unwrap_or_default()))
                .collect()
        };
        // Ganzer Name vor Präfix („Hauptstraßenweg“ zuletzt), dann Nähe zur Kartenmitte.
        assert_eq!(
            places(hits("Hauptstr", Some((8.68, 51.95)))),
            [
                "Hauptstraße · Oerlinghausen",
                "Hauptstraße · Leopoldshöhe",
                "Hauptstraße · Bielefeld",
                "Hauptstraßenweg · Leopoldshöhe"
            ]
        );
        assert_eq!(
            places(hits("Hauptstraße", Some((8.50, 51.99))))[0],
            "Hauptstraße · Bielefeld"
        );
        // Ohne Kartenmitte: größerer Ort zuerst.
        assert_eq!(
            places(hits("Hauptstraße", None))[0],
            "Hauptstraße · Bielefeld"
        );
        assert_eq!(s.search("Hauptstr", None, 2).len(), 2, "Obergrenze");
    }

    #[test]
    fn many_hits_keep_the_best_with_bounded_memory() {
        let o = orte();
        let pts: Vec<Vec<(f64, f64)>> = (0..40)
            .map(|i| vec![(9.0 + f64::from(i) * 0.05, 50.0)])
            .collect();
        let streets: Vec<(&str, &[(f64, f64)])> =
            pts.iter().map(|p| ("Hauptstraße", p.as_slice())).collect();
        let s = strassen(vec![test_index(&o, &streets, 14)]);
        let all = s.search("hauptstr", Some((10.0, 50.0)), 40);
        assert_eq!(all.len(), 40);
        for limit in [1, 3, 7] {
            let few = s.search("hauptstr", Some((10.0, 50.0)), limit);
            assert_eq!(few, all[..limit], "{limit}");
        }
        assert!((all[0].lon - 10.0).abs() < 1e-6, "nächste zuerst");
    }

    #[test]
    fn duplicates_from_several_packs_are_merged() {
        let s = strassen(vec![sample_index(15), sample_index(14)]);
        let h = s.search("Detmolder Straße", None, 20);
        assert_eq!(h.len(), 3, "{:?}", names(&h));
        let z = &h[0];
        assert_eq!(z.place.as_deref(), Some("Bielefeld"), "{h:?}");
        assert!(z.zoom() >= 10 && z.zoom() <= 17, "{}", z.zoom());
        assert!(z.bbox[0] <= 8.5351 && z.bbox[2] >= 8.6299, "{z:?}");
    }

    #[test]
    fn index_file_roundtrip_and_damage() {
        let o = orte();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.strassen");
        let mem = sample_index(15);
        let Source::Mem(bytes) = &mem.src else {
            panic!()
        };
        std::fs::write(&path, bytes).unwrap();
        let ix = StreetIndex::open_file(&path, "test", 15).unwrap();
        assert_eq!(ix.len(), mem.len());
        assert_eq!(ix.len(), 10);
        let q = Query::parse("hauptstr", None);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        ix.search(&q, 20, &mut a);
        mem.search(&q, 20, &mut b);
        a.sort_by(StreetHit::order);
        b.sort_by(StreetHit::order);
        assert_eq!(a, b, "Datei und Speicher gleich");
        assert!(ix.memory() < 10_000);
        // Andere Kennung (anderes Paket): unbrauchbar.
        assert!(StreetIndex::open_file(&path, "anders", 15).is_err());
        // Jede Kürzung und jedes veränderte Byte: Fehler, keine Panik.
        for cut in (0..bytes.len()).step_by(7) {
            assert!(
                StreetIndex::from_bytes(bytes[..cut].to_vec(), "test", 15).is_err(),
                "{cut}"
            );
        }
        for i in 0..bytes.len() {
            let mut b = bytes.clone();
            b[i] ^= 0x41;
            if let Ok(ix) = StreetIndex::from_bytes(b, "test", 15) {
                // Nur Bytes, die der Kopf nicht prüft, dürfen durchgehen (keine).
                panic!(
                    "Byte {i} verändert, trotzdem geöffnet ({} Straßen)",
                    ix.len()
                );
            }
        }
        // Leerer Index ist gültig.
        let empty = test_index(&o, &[], 14);
        assert_eq!(empty.len(), 0);
        let mut out = Vec::new();
        empty.search(&Query::parse("haupt", None), 5, &mut out);
        assert!(out.is_empty());
    }

    /// Synthetisches Paket: Orte auf z12, Straßen auf z14.
    fn synthetic_pack(dir: &Path, name: &str) -> Pack {
        let mut places: HashMap<(u32, u32), Vec<Point>> = HashMap::new();
        for (n, kind, detail, pop, lon, lat) in [
            ("Bielefeld", "locality", "city", 334_000, 8.532, 52.019),
            (
                "Brackwede",
                "neighbourhood",
                "suburb",
                40_000,
                8.505,
                51.990,
            ),
            ("Oerlinghausen", "locality", "town", 17_000, 8.667, 51.955),
        ] {
            let (x, y) = world(lon, lat, 12);
            let (tx, ty) = (x as u32, y as u32);
            places.entry((tx, ty)).or_default().push(Point {
                x: ((x - f64::from(tx)) * 4096.0) as i64,
                y: ((y - f64::from(ty)) * 4096.0) as i64,
                text: vec![("name", n), ("kind", kind), ("kind_detail", detail)],
                int: vec![("population", pop)],
            });
        }
        let mut tiles: Vec<(u64, Vec<u8>)> = places
            .into_iter()
            .map(|((x, y), p)| (tile_id(12, x, y), layer("places", &p)))
            .collect();
        tiles.extend(road_tiles(&[
            (
                "Detmolder Straße",
                "major_road",
                &line((8.535, 52.015), (8.630, 51.990), 20),
            ),
            (
                "Hauptstraße",
                "minor_road",
                &line((8.500, 51.988), (8.510, 51.994), 4),
            ),
            (
                "Hauptstraße",
                "minor_road",
                &line((8.664, 51.954), (8.670, 51.957), 3),
            ),
        ]));
        // Eine kaputte z14-Kachel.
        tiles.push((tile_id(14, 8000, 5000), b"\x1a\xff\xff\xff".to_vec()));
        tiles.sort();
        let p = dir.join(format!("{name}.pmtiles"));
        std::fs::write(&p, crate::pmtiles::test_file(&tiles, true)).unwrap();
        crate::packs::open(&p, name.into()).unwrap()
    }

    #[test]
    fn build_with_cache_rebuild_and_cleanup() {
        let dir = tempfile::tempdir().unwrap();
        let pack = synthetic_pack(dir.path(), "stadt");
        let daten = dir.path().join("daten");
        let orte = Orte::default();
        orte.build(std::slice::from_ref(&pack), Some(&daten), &mut |_| {});
        let o = orte.get().unwrap();
        let run = |log: &mut Vec<String>| {
            let s = Strassen::default();
            assert_eq!(s.status(), Status::Building);
            assert!(s.search("Hauptstr", None, 5).is_empty(), "noch nichts da");
            s.build(std::slice::from_ref(&pack), o, Some(&daten), &mut |m| {
                log.push(m)
            });
            assert_eq!(s.status(), Status::Ready);
            s
        };
        let mut log = Vec::new();
        let s = run(&mut log);
        assert!(log[0].contains("3 Straßen"), "{log:?}");
        assert!(log[0].contains("1 Kacheln unlesbar"), "{log:?}");
        let h = s.search("hauptstr", Some((8.5, 52.0)), 5);
        assert_eq!(
            names(&h),
            [
                ("Hauptstraße".to_string(), Some("Bielefeld".to_string())),
                ("Hauptstraße".to_string(), Some("Oerlinghausen".to_string()))
            ]
        );
        assert_eq!(h[0].part.as_deref(), Some("Brackwede"));
        let file = cache_path(&daten, &pack);
        assert!(file.is_file());
        // Zweiter Start: aus dem Zwischenspeicher.
        let mut log = Vec::new();
        let s = run(&mut log);
        assert!(log[0].contains("aus dem Zwischenspeicher"), "{log:?}");
        assert_eq!(s.search("detmolder str", None, 5).len(), 1);
        // Abgeschnittene, kaputte und alte Dateien: neu bauen, keine Panik.
        let good = std::fs::read(&file).unwrap();
        let mut old = good.clone();
        old[18] = b'0';
        for bad in [
            good[..good.len() / 2].to_vec(),
            good[..10].to_vec(),
            Vec::new(),
            {
                let mut b = good.clone();
                let n = b.len();
                b[n - 3] ^= 0xff;
                b
            },
            old,
        ] {
            std::fs::write(&file, &bad).unwrap();
            let mut log = Vec::new();
            let s = run(&mut log);
            assert!(
                log[0].contains("aus 4 Kacheln") || log[0].contains("Kacheln in"),
                "{log:?}"
            );
            assert_eq!(s.search("detmolder str", None, 5).len(), 1);
            assert_eq!(std::fs::read(&file).unwrap(), good, "neu geschrieben");
        }
        // Ohne Datenordner: im Arbeitsspeicher.
        let s = Strassen::default();
        let mut log = Vec::new();
        s.build(std::slice::from_ref(&pack), o, None, &mut |m| log.push(m));
        assert!(log[0].contains("im Arbeitsspeicher"), "{log:?}");
        assert_eq!(s.search("detmolder", None, 5).len(), 1);
        // Verwaiste Dateien anderer Pakete werden aufgeräumt, eigene bleiben.
        let od = daten.join("orte");
        for f in [
            "alt.orte",
            "alt.strassen",
            "stadt.strassen.tmp",
            "fremd.txt",
        ] {
            std::fs::write(od.join(f), b"x").unwrap();
        }
        let mut log = Vec::new();
        cleanup_cache(&daten, std::slice::from_ref(&pack), &mut |m| log.push(m));
        let mut left: Vec<String> = std::fs::read_dir(&od)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(
            left,
            ["fremd.txt", "stadt.orte", "stadt.strassen"],
            "{log:?}"
        );
    }

    #[test]
    fn packs_without_enough_zoom_give_no_streets() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("welt.pmtiles");
        let mut b = crate::pmtiles::test_file(&[(tile_id(1, 0, 0), layer("places", &[]))], false);
        b[101] = 6; // höchste Zoomstufe
        std::fs::write(&p, b).unwrap();
        let pack = crate::packs::open(&p, "welt".into()).unwrap();
        assert!(!has_streets(&pack));
        let s = Strassen::default();
        let mut log = Vec::new();
        s.build(&[pack], &orte(), None, &mut |m| log.push(m));
        assert!(log[0].contains("keine Straßen"), "{log:?}");
        assert_eq!(s.status(), Status::Ready);
    }
}
