//! Ortsverzeichnis für die Ortssuche.
//!
//! Die Orte stammen aus der Schicht `places` der Vektorkacheln (Protomaps
//! Basemap v4), die ohnehin in jedem Kartenpaket steckt – die Pakete müssen
//! dafür nicht neu gebaut werden. Gelesen werden alle Zoomstufen bis
//! [`SCAN_MAX_ZOOM`] (Messung in `docs/karte.md`: darüber kommen fast nur
//! Flurnamen hinzu). Derselbe Ort steht in vielen Kacheln und Zoomstufen und
//! oft in mehreren Paketen; [`Builder`] führt ihn zu einem Eintrag zusammen.
//!
//! Der Aufbau läuft im Hintergrund ([`Orte::start`]); mit `--daten` wird das
//! Ergebnis je Paket zwischengespeichert ([`cache`]).

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::mvt;
use crate::packs::{Pack, TileSpan};
use crate::pmtiles::{self, TileType};

/// Höchste Zoomstufe, deren Kacheln gelesen werden.
pub const SCAN_MAX_ZOOM: u8 = 13;
/// Obergrenze für Orte je Paket (Deutschland: gut 200 000).
pub const MAX_PLACES: usize = 4_000_000;
/// Längere Namen werden übergangen (Datenfehler).
const MAX_NAME: usize = 200;
/// Treffer, wenn nichts anderes verlangt wird.
pub const DEFAULT_HITS: usize = 20;
/// Höchstens so viele Treffer je Anfrage.
pub const MAX_HITS: usize = 50;

/// Art eines Ortes (aus `kind` und `kind_detail`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Staat.
    Country,
    /// Bundesland, Provinz.
    Region,
    /// Großstadt (OSM `place=city`).
    City,
    /// Stadt (`place=town`).
    Town,
    /// Dorf.
    Village,
    /// Stadtteil (`place=suburb`).
    Suburb,
    /// Ortsteil, Viertel (`place=quarter`).
    Quarter,
    /// Weiler.
    Hamlet,
    /// Wohnviertel (`place=neighbourhood`).
    Neighbourhood,
    /// Einzelsiedlung.
    IsolatedDwelling,
    /// Hof.
    Farm,
    /// Kleingartenanlage.
    Allotments,
    /// Flurname (benannte Stelle ohne Einwohner).
    Locality,
    /// Sonstiges.
    Other,
}

impl Kind {
    /// Alle Arten (Reihenfolge = Nummer im Zwischenspeicher).
    pub const ALL: [Kind; 14] = [
        Kind::Country,
        Kind::Region,
        Kind::City,
        Kind::Town,
        Kind::Village,
        Kind::Suburb,
        Kind::Quarter,
        Kind::Hamlet,
        Kind::Neighbourhood,
        Kind::IsolatedDwelling,
        Kind::Farm,
        Kind::Allotments,
        Kind::Locality,
        Kind::Other,
    ];

    /// Aus den Eigenschaften der Schicht `places`.
    pub fn from_tags(kind: &str, detail: Option<&str>) -> Option<Self> {
        Some(match (kind, detail.unwrap_or("")) {
            ("country", _) => Kind::Country,
            ("region", _) => Kind::Region,
            ("locality", "city") => Kind::City,
            ("locality", "town") => Kind::Town,
            ("locality", "village") => Kind::Village,
            ("locality", "hamlet") => Kind::Hamlet,
            ("locality", "isolated_dwelling") => Kind::IsolatedDwelling,
            ("locality", "farm") => Kind::Farm,
            ("locality", "allotments") => Kind::Allotments,
            ("locality", "locality") => Kind::Locality,
            ("locality", _) => Kind::Other,
            ("neighbourhood" | "macrohood", "suburb") => Kind::Suburb,
            ("neighbourhood" | "macrohood", "quarter" | "borough") => Kind::Quarter,
            ("neighbourhood" | "macrohood", _) => Kind::Neighbourhood,
            _ => return None,
        })
    }

    fn index(self) -> u8 {
        Self::ALL.iter().position(|k| *k == self).unwrap_or(13) as u8
    }

    fn from_index(i: u8) -> Option<Self> {
        Self::ALL.get(usize::from(i)).copied()
    }

    /// Schlüssel der Bezeichnung in `karte.<sprache>.ftl`.
    pub fn text_key(self) -> &'static str {
        match self {
            Kind::Country => "karte-art-land",
            Kind::Region => "karte-art-region",
            Kind::City => "karte-art-grossstadt",
            Kind::Town => "karte-art-stadt",
            Kind::Village => "karte-art-dorf",
            Kind::Suburb => "karte-art-stadtteil",
            Kind::Quarter => "karte-art-ortsteil",
            Kind::Hamlet => "karte-art-weiler",
            Kind::Neighbourhood => "karte-art-viertel",
            Kind::IsolatedDwelling => "karte-art-einzelsiedlung",
            Kind::Farm => "karte-art-hof",
            Kind::Allotments => "karte-art-kleingaerten",
            Kind::Locality => "karte-art-flurname",
            Kind::Other => "karte-art-ort",
        }
    }

    /// Bedeutung für die Reihenfolge der Treffer (kleiner = wichtiger).
    pub fn tier(self) -> u8 {
        match self {
            Kind::Country | Kind::Region | Kind::City => 0,
            Kind::Town => 1,
            Kind::Village | Kind::Suburb => 2,
            Kind::Quarter | Kind::Hamlet => 3,
            Kind::Neighbourhood | Kind::IsolatedDwelling | Kind::Farm | Kind::Other => 4,
            Kind::Allotments | Kind::Locality => 5,
        }
    }

    /// Zoomstufe, auf die die Karte beim Sprung geht (vor der Begrenzung auf
    /// vorhandene Daten).
    pub fn zoom(self) -> u8 {
        match self {
            Kind::Country => 5,
            Kind::Region => 7,
            Kind::City => 11,
            Kind::Town => 12,
            Kind::Village | Kind::Suburb => 13,
            Kind::Quarter | Kind::Hamlet => 14,
            _ => 15,
        }
    }

    /// Ist das ein Teil einer Stadt (Stadtteil, Viertel)?
    pub fn is_part(self) -> bool {
        matches!(self, Kind::Suburb | Kind::Quarter | Kind::Neighbourhood)
    }

    /// Bis zu welchem Abstand (km) gleichnamige Fundstellen derselbe Ort sind.
    fn merge_km(self) -> f64 {
        match self {
            Kind::City => 25.0,
            Kind::Town => 5.0,
            _ => 1.5,
        }
    }
}

/// Vereinheitlicht Text für den Vergleich: klein, ohne Akzente, ß → ss,
/// Satz- und Trennzeichen → ein Leerzeichen. `umlaut_e`: ä → ae statt a.
pub fn fold(s: &str, umlaut_e: bool) -> String {
    let mut out = String::with_capacity(s.len());
    let mut gap = false;
    for c in s.chars().flat_map(char::to_lowercase) {
        let rep: &str = match c {
            'ä' | 'æ' => {
                if umlaut_e {
                    "ae"
                } else {
                    "a"
                }
            }
            'ö' | 'œ' | 'ø' => {
                if umlaut_e {
                    "oe"
                } else {
                    "o"
                }
            }
            'ü' => {
                if umlaut_e {
                    "ue"
                } else {
                    "u"
                }
            }
            'ß' => "ss",
            'à' | 'á' | 'â' | 'ã' | 'å' | 'ā' | 'ă' | 'ą' => "a",
            'ç' | 'ć' | 'č' | 'ĉ' | 'ċ' => "c",
            'ď' | 'đ' | 'ð' => "d",
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => "e",
            'ğ' | 'ģ' => "g",
            'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => "i",
            'ķ' => "k",
            'ł' | 'ľ' | 'ĺ' | 'ļ' => "l",
            'ñ' | 'ń' | 'ň' | 'ņ' => "n",
            'ò' | 'ó' | 'ô' | 'õ' | 'ō' | 'ő' => "o",
            'ŕ' | 'ř' => "r",
            'ś' | 'š' | 'ş' | 'ș' => "s",
            'ť' | 'ţ' | 'ț' => "t",
            'ù' | 'ú' | 'û' | 'ů' | 'ű' | 'ū' | 'ų' => "u",
            'ý' | 'ÿ' => "y",
            'ź' | 'ž' | 'ż' => "z",
            'þ' => "th",
            c if c.is_alphanumeric() => {
                if gap && !out.is_empty() {
                    out.push(' ');
                }
                gap = false;
                out.push(c);
                continue;
            }
            // Kombinierende Akzente (zerlegte Schreibweise) fallen weg.
            '\u{300}'..='\u{36f}' => continue,
            _ => {
                gap = true;
                continue;
            }
        };
        if gap && !out.is_empty() {
            out.push(' ');
        }
        gap = false;
        out.push_str(rep);
    }
    out
}

/// Passt `q` (ohne Leerzeichen) an einen Wortanfang von `key`? Leerzeichen in
/// `key` werden dabei übersprungen („bad oeyn“ = „badoeyn“ = „Bad Oeynhausen“).
/// Ergebnis: (Nummer des Wortes, ganzer Name getroffen).
pub fn match_key(key: &str, q: &str) -> Option<(u16, bool)> {
    let k = key.as_bytes();
    let q = q.as_bytes();
    let mut word = 0u16;
    for start in 0..k.len() {
        if start > 0 {
            if k[start - 1] != b' ' {
                continue;
            }
            word = word.saturating_add(1);
        }
        let (mut i, mut j) = (start, 0);
        while j < q.len() && i < k.len() {
            if k[i] == b' ' {
                i += 1;
            } else if k[i] == q[j] {
                i += 1;
                j += 1;
            } else {
                break;
            }
        }
        if j == q.len() {
            return Some((word, start == 0 && i == k.len()));
        }
    }
    None
}

/// Ein Ort.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// Anzeigename: deutscher Name, sonst der Hauptname.
    pub name: Box<str>,
    /// Hauptname, falls er vom Anzeigenamen abweicht (z. B. „Bruxelles - Brussel“).
    pub alt: Option<Box<str>>,
    /// Art.
    pub kind: Kind,
    /// Einwohner (0 = unbekannt).
    pub population: u32,
    /// Länge (Grad).
    pub lon: f64,
    /// Breite (Grad).
    pub lat: f64,
    /// Zoomstufe der Kachel, aus der die Koordinate stammt (höher = genauer).
    pub zoom: u8,
    /// Bis zu dieser Zoomstufe gibt es an dieser Stelle Kartendaten.
    pub zmax: u8,
}

impl Place {
    /// Zoomstufe für den Sprung: nach Art, begrenzt auf vorhandene Daten.
    pub fn target_zoom(&self) -> u8 {
        self.kind.zoom().min(self.zmax)
    }
}

/// Abstand in km (Näherung, für kurze Strecken genau genug).
pub fn dist_km(a: (f64, f64), b: (f64, f64)) -> f64 {
    let mid = ((a.1 + b.1) / 2.0).to_radians();
    let dx = (a.0 - b.0) * mid.cos();
    let dy = a.1 - b.1;
    (dx * dx + dy * dy).sqrt() * 111.2
}

/// Ungenauigkeit einer Koordinate aus Zoomstufe `z` (km, eine Rasterzelle bei 4096).
fn quant_km(z: u8) -> f64 {
    40_075.0 / f64::from(1u32 << z.min(24)) / 4096.0
}

/// Liest die Orte einer (entpackten) Kachel.
pub fn places_in_tile(
    tile: &[u8],
    z: u8,
    x: u32,
    y: u32,
    out: &mut Vec<Place>,
) -> Result<(), mvt::Error> {
    let Some(l) = mvt::layer(tile, "places")? else {
        return Ok(());
    };
    let (k_name, k_de, k_kind, k_detail, k_pop) = (
        l.key("name"),
        l.key("name:de"),
        l.key("kind"),
        l.key("kind_detail"),
        l.key("population"),
    );
    let extent = i64::from(l.extent);
    let n = f64::from(1u32 << z.min(30));
    for i in 0..l.len() {
        let f = l.feature(i)?;
        let Some((px, py)) = f.point else { continue };
        // Nur Punkte innerhalb der Kachel; der Rand gehört zur Nachbarkachel.
        if f.geom_type != 1 || px < 0 || py < 0 || px >= extent || py >= extent {
            continue;
        }
        let text = |k| l.get(&f, k).and_then(|v| v.as_str()).map(str::trim);
        let Some(name) = text(k_name).filter(|s| !s.is_empty() && s.len() <= MAX_NAME) else {
            continue;
        };
        let Some(kind) = text(k_kind).and_then(|k| Kind::from_tags(k, text(k_detail))) else {
            continue;
        };
        let de = text(k_de).filter(|s| !s.is_empty() && s.len() <= MAX_NAME);
        let population = l
            .get(&f, k_pop)
            .and_then(|v| v.as_i64())
            .map_or(0, |p| p.clamp(0, i64::from(u32::MAX)) as u32);
        let wx = (f64::from(x) + px as f64 / extent as f64) / n;
        let wy = (f64::from(y) + py as f64 / extent as f64) / n;
        let lon = wx * 360.0 - 180.0;
        let lat = (std::f64::consts::PI * (1.0 - 2.0 * wy))
            .sinh()
            .atan()
            .to_degrees();
        let (display, alt) = match de {
            Some(d) if d != name => (d, Some(name.to_string())),
            _ => (name, None),
        };
        out.push(Place {
            name: display.into(),
            alt: alt.map(String::into_boxed_str),
            kind,
            population,
            lon,
            lat,
            zoom: z,
            zmax: z,
        });
    }
    Ok(())
}

/// Führt Fundstellen zu Orten zusammen (Dubletten aus Kacheln, Zoomstufen, Paketen).
#[derive(Default)]
pub struct Builder {
    places: Vec<Place>,
    /// Hashwert des Namens → zuletzt hinzugefügter Ort dieses Namens; weitere
    /// über `next` (Kollisionen sind harmlos, verglichen wird der Name).
    first: HashMap<u64, u32>,
    next: Vec<u32>,
}

const NONE: u32 = u32::MAX;

fn name_hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

fn same_place(a: &Place, b: &Place) -> bool {
    if a.kind == b.kind && matches!(a.kind, Kind::Country | Kind::Region) {
        return true;
    }
    let limit =
        a.kind.merge_km().max(b.kind.merge_km()) + 2.0 * (quant_km(a.zoom) + quant_km(b.zoom));
    dist_km((a.lon, a.lat), (b.lon, b.lat)) <= limit
}

impl Builder {
    /// Fügt eine Fundstelle hinzu.
    pub fn add(&mut self, p: Place) -> Result<(), String> {
        let hash = name_hash(&p.name);
        let mut cur = self.first.get(&hash).copied().unwrap_or(NONE);
        while cur != NONE {
            let q = &mut self.places[cur as usize];
            cur = self.next[cur as usize];
            if q.name == p.name && same_place(q, &p) {
                if p.zoom > q.zoom {
                    (q.lon, q.lat, q.zoom) = (p.lon, p.lat, p.zoom);
                }
                q.zmax = q.zmax.max(p.zmax);
                q.population = q.population.max(p.population);
                if p.kind.tier() < q.kind.tier() {
                    q.kind = p.kind;
                }
                if q.alt.is_none() {
                    q.alt = p.alt;
                }
                return Ok(());
            }
        }
        if self.places.len() >= MAX_PLACES {
            return Err(format!("mehr als {MAX_PLACES} Orte"));
        }
        let i = self.places.len() as u32;
        self.next.push(self.first.insert(hash, i).unwrap_or(NONE));
        self.places.push(p);
        Ok(())
    }

    /// Die zusammengeführten Orte.
    pub fn finish(self) -> Vec<Place> {
        self.places
    }
}

/// Kennzahlen eines Aufbaus.
#[derive(Debug, Default, Clone)]
pub struct Stats {
    /// Gelesene Kacheln.
    pub tiles: u64,
    /// Kacheln, die nicht gelesen werden konnten.
    pub bad_tiles: u64,
    /// Entpackte Byte.
    pub bytes: u64,
    /// Fundstellen vor dem Zusammenführen.
    pub found: u64,
}

/// Liest alle Orte eines Pakets (mit `workers` Threads).
pub fn extract(pack: &Pack, workers: usize) -> Result<(Vec<Place>, Stats), String> {
    if pack.header.tile_type != TileType::Mvt {
        return Ok((Vec::new(), Stats::default()));
    }
    let h = &pack.header;
    let zooms = h.min_zoom..=h.max_zoom.min(SCAN_MAX_ZOOM);
    let builder = Mutex::new(Builder::default());
    let fatal: Mutex<Option<String>> = Mutex::new(None);
    let (tiles, bad, bytes, found) = (
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
    );
    let workers = workers.max(1);
    // Höchstens 2 Stapel je Thread in der Warteschlange: begrenzt den Speicher.
    let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<TileSpan>>(workers * 2);
    let rx = Mutex::new(rx);
    let walked = std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                let (mut raw, mut tile, mut list) = (Vec::new(), Vec::new(), Vec::new());
                loop {
                    let batch = rx.lock().unwrap_or_else(|e| e.into_inner()).recv();
                    let Ok(batch) = batch else { break };
                    for span in batch {
                        tiles.fetch_add(1, Ordering::Relaxed);
                        let ok = pack.read_tile(&span, &mut raw, &mut tile).is_ok()
                            && pmtiles::tile_zxy(span.tile_id).is_some_and(|(z, x, y)| {
                                places_in_tile(&tile, z, x, y, &mut list).is_ok()
                            });
                        if ok {
                            bytes.fetch_add(tile.len() as u64, Ordering::Relaxed);
                        } else {
                            bad.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    if list.is_empty() {
                        continue;
                    }
                    found.fetch_add(list.len() as u64, Ordering::Relaxed);
                    let mut b = builder.lock().unwrap_or_else(|e| e.into_inner());
                    for p in list.drain(..) {
                        if let Err(e) = b.add(p) {
                            *fatal.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
                            break;
                        }
                    }
                }
            });
        }
        let tx = tx;
        let mut batch = Vec::with_capacity(64);
        let r = pack.tile_spans(zooms, &mut |span| {
            // Wiederholte Kacheln (Meer, leeres Land) nur einmal lesen.
            batch.push(span);
            if batch.len() == 64 {
                if fatal.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                    return false;
                }
                if tx.send(std::mem::take(&mut batch)).is_err() {
                    return false;
                }
            }
            true
        });
        if !batch.is_empty() {
            let _ = tx.send(batch);
        }
        drop(tx);
        r
    });
    walked?;
    if let Some(e) = fatal.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(e);
    }
    let mut places = builder
        .into_inner()
        .unwrap_or_else(|e| e.into_inner())
        .finish();
    // Innerhalb des Paketgebiets reichen die Daten bis zur höchsten Zoomstufe.
    let [w, so, e, n] = h.bounds;
    for p in &mut places {
        if p.lon >= w && p.lon <= e && p.lat >= so && p.lat <= n {
            p.zmax = p.zmax.max(h.max_zoom);
        }
    }
    let stats = Stats {
        tiles: tiles.into_inner(),
        bad_tiles: bad.into_inner(),
        bytes: bytes.into_inner(),
        found: found.into_inner(),
    };
    Ok((places, stats))
}

// ---------------------------------------------------------------------------
// Zwischenspeicher

/// Zwischenspeicher je Paket: `<daten>/orte/<paket>.orte`.
pub mod cache {
    use super::*;

    const MAGIC: &[u8; 16] = b"FUNKLOCH-ORTE-1\n";
    /// Obergrenze für eine Zwischenspeicher-Datei (komprimiert und entpackt).
    const MAX_FILE: u64 = 512 << 20;

    /// Kennung eines Pakets: ändert sich das Paket, ist der Speicher ungültig.
    /// Enthält auch die gelesenen Zoomstufen (ändert sich das Verfahren, wird neu gebaut).
    pub fn identity(pack: &Pack) -> String {
        format!("{} {} z{SCAN_MAX_ZOOM}", pack.name, pack.etag)
    }

    /// Pfad der Datei für ein Paket.
    pub fn path(dir: &Path, pack: &Pack) -> PathBuf {
        dir.join("orte").join(format!("{}.orte", pack.id))
    }

    fn put(out: &mut Vec<u8>, mut v: u64) {
        while v >= 0x80 {
            out.push((v as u8) | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
    }

    fn put_str(out: &mut Vec<u8>, s: &str) {
        put(out, s.len() as u64);
        out.extend_from_slice(s.as_bytes());
    }

    fn zz(v: i64) -> u64 {
        ((v << 1) ^ (v >> 63)) as u64
    }

    /// Kodiert die Orte (unkomprimiert).
    pub fn encode(places: &[Place]) -> Vec<u8> {
        let mut out = Vec::with_capacity(places.len() * 24);
        put(&mut out, places.len() as u64);
        for p in places {
            put_str(&mut out, &p.name);
            put_str(&mut out, p.alt.as_deref().unwrap_or(""));
            out.push(p.kind.index());
            put(&mut out, u64::from(p.population));
            put(&mut out, zz((p.lon * 1e6).round() as i64));
            put(&mut out, zz((p.lat * 1e6).round() as i64));
            out.push(p.zoom);
            out.push(p.zmax);
        }
        out
    }

    /// Dekodiert Orte; jede Unstimmigkeit ergibt `None`.
    pub fn decode(b: &[u8]) -> Option<Vec<Place>> {
        let mut pos = 0;
        let v = |pos: &mut usize| pmtiles::varint(b, pos);
        let s = |pos: &mut usize| -> Option<String> {
            let n = usize::try_from(v(pos)?).ok().filter(|&n| n <= MAX_NAME)?;
            let t = b.get(*pos..pos.checked_add(n)?)?;
            *pos += n;
            String::from_utf8(t.to_vec()).ok()
        };
        let byte = |pos: &mut usize| -> Option<u8> {
            let x = *b.get(*pos)?;
            *pos += 1;
            Some(x)
        };
        let unzz = |x: u64| ((x >> 1) as i64) ^ -((x & 1) as i64);
        let n = usize::try_from(v(&mut pos)?).ok()?;
        // Jeder Ort braucht mindestens 8 Byte.
        if n > MAX_PLACES || n > b.len() / 8 {
            return None;
        }
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            let name = s(&mut pos).filter(|s| !s.is_empty())?;
            let alt = s(&mut pos)?;
            let kind = Kind::from_index(byte(&mut pos)?)?;
            let population = u32::try_from(v(&mut pos)?).ok()?;
            let lon = unzz(v(&mut pos)?) as f64 / 1e6;
            let lat = unzz(v(&mut pos)?) as f64 / 1e6;
            let (zoom, zmax) = (byte(&mut pos)?, byte(&mut pos)?);
            if !(-180.0..=180.0).contains(&lon)
                || !(-90.0..=90.0).contains(&lat)
                || zoom > 30
                || zmax > 30
            {
                return None;
            }
            out.push(Place {
                name: name.into_boxed_str(),
                alt: (!alt.is_empty()).then(|| alt.into_boxed_str()),
                kind,
                population,
                lon,
                lat,
                zoom,
                zmax,
            });
        }
        (pos == b.len()).then_some(out)
    }

    /// Liest den Zwischenspeicher eines Pakets, falls er zu diesem Paket passt.
    pub fn load(dir: &Path, pack: &Pack) -> Option<Vec<Place>> {
        let file = std::fs::File::open(path(dir, pack)).ok()?;
        let mut raw = Vec::new();
        file.take(MAX_FILE + 1).read_to_end(&mut raw).ok()?;
        let rest = raw.strip_prefix(MAGIC.as_slice())?;
        let (id, rest) = rest.split_at(rest.iter().position(|&c| c == b'\n')?);
        if id != identity(pack).as_bytes() {
            return None;
        }
        let mut body = Vec::new();
        pmtiles::decompress(&rest[1..], 2, MAX_FILE, &mut body).ok()?;
        decode(&body)
    }

    /// Schreibt den Zwischenspeicher (erst in eine Hilfsdatei, dann umbenennen).
    pub fn save(dir: &Path, pack: &Pack, places: &[Place]) -> std::io::Result<u64> {
        let target = path(dir, pack);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = target.with_extension("orte.tmp");
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(identity(pack).as_bytes());
        out.push(b'\n');
        let mut enc = flate2::write::GzEncoder::new(out, flate2::Compression::default());
        enc.write_all(&encode(places))?;
        let out = enc.finish()?;
        std::fs::write(&tmp, &out)?;
        std::fs::rename(&tmp, &target)?;
        Ok(out.len() as u64)
    }
}

// ---------------------------------------------------------------------------
// Suchindex

/// Ein Suchschlüssel: vereinheitlichter Name eines Ortes.
struct Key {
    start: u32,
    end: u32,
    place: u32,
}

/// Ein Ort im fertigen Index (kompakt: Namen liegen in einem gemeinsamen Text).
struct Entry {
    name: (u32, u32),
    alt: (u32, u32),
    lon: f32,
    lat: f32,
    population: u32,
    parent: u32,
    kind: Kind,
    zoom: u8,
}

const NO_PARENT: u32 = u32::MAX;

/// Der fertige Suchindex über alle Pakete.
pub struct Index {
    entries: Vec<Entry>,
    /// Anzeige- und Hauptnamen.
    names: String,
    keys: Vec<Key>,
    /// Vereinheitlichte Namen (Suchschlüssel).
    text: String,
}

/// Ein Ort des Index mit Verweis auf die nächste größere Stadt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaceInfo<'a> {
    /// Anzeigename.
    pub name: &'a str,
    /// Art.
    pub kind: Kind,
    /// Einwohner (0 = unbekannt).
    pub population: u32,
    /// Länge (Grad).
    pub lon: f64,
    /// Breite (Grad).
    pub lat: f64,
    /// Nächste größere Stadt (Nummer im Index).
    pub parent: Option<u32>,
}

/// Ein Treffer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit<'a> {
    /// Anzeigename.
    pub name: &'a str,
    /// Hauptname, falls anders.
    pub alt: Option<&'a str>,
    /// Art.
    pub kind: Kind,
    /// Einwohner (0 = unbekannt).
    pub population: u32,
    /// Länge (Grad).
    pub lon: f64,
    /// Breite (Grad).
    pub lat: f64,
    /// Zoomstufe für den Sprung (nach Art, begrenzt auf vorhandene Daten).
    pub zoom: u8,
    /// Nächste größere Stadt (zur Unterscheidung gleichnamiger Orte).
    pub parent: Option<&'a str>,
}

impl Index {
    /// Baut den Index aus zusammengeführten Orten.
    pub fn new(places: Vec<Place>) -> Self {
        let parent = parents(&places);
        let mut names = String::new();
        let put = |names: &mut String, s: &str| {
            let start = names.len() as u32;
            names.push_str(s);
            (start, names.len() as u32)
        };
        let mut keys = Vec::with_capacity(places.len() * 3 / 2);
        let mut text = String::new();
        let mut entries = Vec::with_capacity(places.len());
        for (i, p) in places.iter().enumerate() {
            let mut seen: Vec<String> = Vec::with_capacity(4);
            for name in std::iter::once(&p.name).chain(p.alt.as_ref()) {
                for e in [false, true] {
                    let f = fold(name, e);
                    if f.is_empty() || seen.contains(&f) {
                        continue;
                    }
                    let start = text.len() as u32;
                    text.push_str(&f);
                    keys.push(Key {
                        start,
                        end: text.len() as u32,
                        place: i as u32,
                    });
                    seen.push(f);
                }
            }
            entries.push(Entry {
                name: put(&mut names, &p.name),
                alt: put(&mut names, p.alt.as_deref().unwrap_or("")),
                lon: p.lon as f32,
                lat: p.lat as f32,
                population: p.population,
                parent: parent[i].unwrap_or(NO_PARENT),
                kind: p.kind,
                zoom: p.target_zoom(),
            });
        }
        drop(places);
        names.shrink_to_fit();
        text.shrink_to_fit();
        keys.shrink_to_fit();
        Index {
            entries,
            names,
            keys,
            text,
        }
    }

    /// Anzahl der Orte.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Ort Nummer `i` (für die Ortszuordnung der Straßen).
    pub fn info(&self, i: u32) -> Option<PlaceInfo<'_>> {
        let e = self.entries.get(i as usize)?;
        Some(PlaceInfo {
            name: self.name(e.name),
            kind: e.kind,
            population: e.population,
            lon: f64::from(e.lon),
            lat: f64::from(e.lat),
            parent: (e.parent != NO_PARENT).then_some(e.parent),
        })
    }

    /// Ungefährer Speicherbedarf in Byte.
    pub fn memory(&self) -> usize {
        self.entries.capacity() * std::mem::size_of::<Entry>()
            + self.names.capacity()
            + self.keys.capacity() * std::mem::size_of::<Key>()
            + self.text.capacity()
    }

    fn name(&self, (a, b): (u32, u32)) -> &str {
        &self.names[a as usize..b as usize]
    }

    fn hit(&self, i: u32) -> Hit<'_> {
        let e = &self.entries[i as usize];
        let alt = self.name(e.alt);
        Hit {
            name: self.name(e.name),
            alt: (!alt.is_empty()).then_some(alt),
            kind: e.kind,
            population: e.population,
            lon: f64::from(e.lon),
            lat: f64::from(e.lat),
            zoom: e.zoom,
            parent: (e.parent != NO_PARENT)
                .then(|| self.name(self.entries[e.parent as usize].name)),
        }
    }

    /// Sucht Orte, deren Name (oder ein Wort darin) mit `query` beginnt.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Hit<'_>> {
        let squeeze = |s: String| s.replace(' ', "");
        let qa = squeeze(fold(query, false));
        let qe = squeeze(fold(query, true));
        if qa.is_empty() {
            return Vec::new();
        }
        // Bester Treffer je Ort: (Wortnummer, ganzer Name).
        let mut best: HashMap<u32, (u16, bool)> = HashMap::new();
        for k in &self.keys {
            let key = &self.text[k.start as usize..k.end as usize];
            let m =
                match_key(key, &qa).or_else(|| (qe != qa).then(|| match_key(key, &qe)).flatten());
            if let Some((word, exact)) = m {
                best.entry(k.place)
                    .and_modify(|b| {
                        if (!exact, word) < (!b.1, b.0) {
                            *b = (word, exact);
                        }
                    })
                    .or_insert((word, exact));
            }
        }
        let mut hits: Vec<(u32, (u16, bool))> = best.into_iter().collect();
        // Bedeutung (Art, ganzer Name, Einwohner) vor Alphabet.
        let rank = |(i, (word, exact)): &(u32, (u16, bool))| {
            let e = &self.entries[*i as usize];
            (e.kind.tier(), !*exact, u32::MAX - e.population, *word > 0)
        };
        let cmp = |a: &(u32, (u16, bool)), b: &(u32, (u16, bool))| {
            rank(a).cmp(&rank(b)).then_with(|| {
                let (na, nb) = (
                    self.name(self.entries[a.0 as usize].name),
                    self.name(self.entries[b.0 as usize].name),
                );
                fold(na, false).cmp(&fold(nb, false)).then(a.0.cmp(&b.0))
            })
        };
        if hits.len() > limit {
            hits.select_nth_unstable_by(limit, cmp);
            hits.truncate(limit);
        }
        hits.sort_by(cmp);
        hits.into_iter().map(|(i, _)| self.hit(i)).collect()
    }
}

/// Nächste größere Stadt je Ort (für „Dorf bei Bielefeld“, „Stadtteil von Köln“).
/// Städte bekommen die Angabe nur, wenn es einen gleichnamigen Ort gibt.
fn parents(places: &[Place]) -> Vec<Option<u32>> {
    const CELL: f64 = 0.5;
    let cell = |p: &Place| ((p.lon / CELL).floor() as i32, (p.lat / CELL).floor() as i32);
    let mut grid: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
    let mut same_name: HashMap<u64, u32> = HashMap::new();
    for (i, p) in places.iter().enumerate() {
        if matches!(p.kind, Kind::City | Kind::Town) {
            grid.entry(cell(p)).or_default().push(i as u32);
        }
        *same_name
            .entry(name_hash(&fold(&p.name, false)))
            .or_default() += 1;
    }
    places
        .iter()
        .map(|p| {
            let radius = match p.kind {
                Kind::Country | Kind::Region | Kind::City => return None,
                Kind::Town
                    if same_name.get(&name_hash(&fold(&p.name, false))).copied() < Some(2) =>
                {
                    return None
                }
                Kind::Town => 60.0,
                k if k.is_part() => 15.0,
                _ => 40.0,
            };
            let (cx, cy) = cell(p);
            let mut best: Option<(f64, u32)> = None;
            for dx in -2..=2 {
                for dy in -2..=2 {
                    for &j in grid.get(&(cx + dx, cy + dy)).map_or(&[][..], |v| v) {
                        let q = &places[j as usize];
                        // Nur größere Orte; Städte zählen beim Stadtteil mehr.
                        if q.kind.tier() >= p.kind.tier() || q.name == p.name {
                            continue;
                        }
                        let d = dist_km((p.lon, p.lat), (q.lon, q.lat));
                        if d > radius {
                            continue;
                        }
                        let score = if q.kind == Kind::City { d / 2.0 } else { d };
                        if best.is_none_or(|(s, _)| score < s) {
                            best = Some((score, j));
                        }
                    }
                }
            }
            best.map(|(_, j)| j)
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Aufbau im Hintergrund

/// Das Ortsverzeichnis: erst leer („wird vorbereitet“), dann fertig.
#[derive(Default)]
pub struct Orte {
    index: OnceLock<Index>,
}

impl Orte {
    /// Ein fertiges Verzeichnis (für Tests).
    #[cfg(test)]
    pub fn ready(index: Index) -> Self {
        let o = Self::default();
        let _ = o.index.set(index);
        o
    }

    /// Der Index, sobald er fertig ist.
    pub fn get(&self) -> Option<&Index> {
        self.index.get()
    }

    /// Baut das Verzeichnis für `packs` (im aufrufenden Thread) und meldet über `log`.
    pub fn build(&self, packs: &[Pack], cache_dir: Option<&Path>, log: &mut dyn FnMut(String)) {
        let start = Instant::now();
        let workers = std::thread::available_parallelism()
            .map_or(1, |n| n.get() / 2)
            .clamp(1, 4);
        // Ein Paket: Orte direkt übernehmen; mehrere: über Pakete zusammenführen.
        let mut single: Option<Vec<Place>> = None;
        let mut all: Option<Builder> = None;
        for pack in packs {
            if pack.header.tile_type != TileType::Mvt {
                continue;
            }
            let t = Instant::now();
            let cached = cache_dir.and_then(|d| cache::load(d, pack));
            let places = match cached {
                Some(p) => {
                    log(format!(
                        "Ortsverzeichnis „{}“: {} Orte aus dem Zwischenspeicher ({} ms)",
                        pack.name,
                        p.len(),
                        t.elapsed().as_millis()
                    ));
                    p
                }
                None => match extract(pack, workers) {
                    Ok((p, s)) => {
                        let mut msg = format!(
                            "Ortsverzeichnis „{}“: {} Orte ({} Fundstellen) aus {} Kacheln ({} MB entpackt) in {} ms",
                            pack.name,
                            p.len(),
                            s.found,
                            s.tiles,
                            s.bytes >> 20,
                            t.elapsed().as_millis()
                        );
                        if s.bad_tiles > 0 {
                            msg.push_str(&format!(", {} Kacheln unlesbar", s.bad_tiles));
                        }
                        if let Some(d) = cache_dir {
                            match cache::save(d, pack, &p) {
                                Ok(n) => {
                                    msg.push_str(&format!(", Zwischenspeicher {} KB", n >> 10))
                                }
                                Err(e) => msg.push_str(&format!(
                                    ", Zwischenspeicher nicht geschrieben: {e}"
                                )),
                            }
                        }
                        log(msg);
                        p
                    }
                    Err(e) => {
                        log(format!("Ortsverzeichnis „{}“ übersprungen: {e}", pack.name));
                        continue;
                    }
                },
            };
            if single.is_none() && all.is_none() {
                single = Some(places);
                continue;
            }
            let b = all.get_or_insert_with(Builder::default);
            for p in single.take().into_iter().flatten().chain(places) {
                if let Err(e) = b.add(p) {
                    log(format!("Ortsverzeichnis: {e}, Rest übersprungen"));
                    break;
                }
            }
        }
        let places = match (single, all) {
            (_, Some(b)) => b.finish(),
            (Some(p), None) => p,
            (None, None) => Vec::new(),
        };
        let index = Index::new(places);
        log(format!(
            "Ortsverzeichnis fertig: {} Orte, ca. {} MB im Speicher, {} ms",
            index.len(),
            index.memory() >> 20,
            start.elapsed().as_millis()
        ));
        let _ = self.index.set(index);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mvt::build::{layer, Point};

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

    fn names(idx: &Index, q: &str) -> Vec<String> {
        idx.search(q, 20)
            .iter()
            .map(|h| h.name.to_string())
            .collect()
    }

    #[test]
    fn folding() {
        assert_eq!(fold("Bad Oeynhausen", false), "bad oeynhausen");
        assert_eq!(fold("Köln", false), "koln");
        assert_eq!(fold("Köln", true), "koeln");
        assert_eq!(fold("Gießen", false), "giessen");
        assert_eq!(fold("Halle (Saale)", false), "halle saale");
        assert_eq!(fold("  Rheda-Wiedenbrück ", true), "rheda wiedenbrueck");
        assert_eq!(fold("Kraków", false), "krakow");
        assert_eq!(fold("Ko\u{308}ln", false), "koln", "zerlegte Umlaute");
        assert_eq!(fold("St. Peter-Ording", false), "st peter ording");
        assert_eq!(fold("—", false), "");
    }

    #[test]
    fn word_start_matching() {
        assert_eq!(match_key("bad oeynhausen", "badoeyn"), Some((0, false)));
        assert_eq!(match_key("bad oeynhausen", "oeyn"), Some((1, false)));
        assert_eq!(match_key("bad oeynhausen", "hausen"), None);
        assert_eq!(match_key("bielefeld", "bielefeld"), Some((0, true)));
        assert_eq!(match_key("bielefeld", "bielefelde"), None);
        assert_eq!(match_key("a b", "ab"), Some((0, true)));
    }

    fn sample() -> Index {
        Index::new(vec![
            place("Bielefeld", Kind::City, 334_000, 8.532, 52.021),
            place("Bad Oeynhausen", Kind::Town, 49_000, 8.80, 52.20),
            place("Köln", Kind::City, 1_080_000, 6.96, 50.94),
            place("Kölner Brett", Kind::Locality, 0, 6.9, 50.9),
            place("Brackwede", Kind::Suburb, 40_000, 8.50, 51.99),
            place("Neustadt", Kind::Village, 900, 8.60, 52.05),
            place("Neustadt", Kind::Village, 300, 10.0, 50.0),
            place(
                "Neustadt an der Weinstraße",
                Kind::Town,
                53_000,
                8.14,
                49.35,
            ),
            place("Gießen", Kind::Town, 90_000, 8.68, 50.58),
            place("Neuenkirchen", Kind::Village, 100, 8.0, 52.4),
            place("Neunkirchen", Kind::Town, 46_000, 7.18, 49.35),
        ])
    }

    #[test]
    fn search_variants() {
        let idx = sample();
        assert_eq!(names(&idx, "Biele"), ["Bielefeld"]);
        assert_eq!(names(&idx, "BIELEFELD"), ["Bielefeld"]);
        for q in ["bad oeyn", "Bad-Oeyn", "badoeyn", "oeynh", "Bad Öyn"] {
            assert_eq!(names(&idx, q), ["Bad Oeynhausen"], "{q}");
        }
        for q in ["Köln", "Koeln", "koln", "KÖ"] {
            assert_eq!(names(&idx, q)[0], "Köln", "{q}");
        }
        assert_eq!(names(&idx, "Koelner"), ["Kölner Brett"]);
        assert_eq!(names(&idx, "giessen"), ["Gießen"]);
        assert_eq!(names(&idx, "Gieß"), ["Gießen"]);
        assert_eq!(
            names(&idx, "Neuenk"),
            ["Neuenkirchen"],
            "keine Verwechslung mit Neunkirchen"
        );
        assert!(names(&idx, "hausen").is_empty(), "nur Wortanfänge");
        assert!(names(&idx, "  ").is_empty());
        assert!(names(&idx, "-").is_empty());
        assert_eq!(idx.search("n", 2).len(), 2, "Obergrenze");
    }

    #[test]
    fn ranking_and_parents() {
        let idx = sample();
        // Bedeutung vor Alphabet: Stadt vor Dörfern, größeres Dorf zuerst.
        let hits = idx.search("Neustadt", 20);
        let got: Vec<_> = hits.iter().map(|h| (h.name, h.population)).collect();
        assert_eq!(
            got,
            [
                ("Neustadt an der Weinstraße", 53_000),
                ("Neustadt", 900),
                ("Neustadt", 300)
            ]
        );
        // Unterscheidung gleichnamiger Orte: nächste größere Stadt.
        assert_eq!(hits[1].parent, Some("Bielefeld"));
        assert_eq!(hits[2].parent, None);
        let b = idx.search("Brackwede", 1);
        assert_eq!(b[0].parent, Some("Bielefeld"));
        assert_eq!(b[0].zoom, 13);
        assert!(idx.search("Bielefeld", 1)[0].parent.is_none());
        // Großstadt vor Flurname, auch wenn beide passen.
        assert_eq!(names(&idx, "Köln"), ["Köln", "Kölner Brett"]);
    }

    #[test]
    fn duplicates_are_merged() {
        let mut b = Builder::default();
        // Derselbe Ort aus z7 (ungenau) und z13 (genau), dazu ein Namensvetter weit weg.
        let mut grob = place("Herford", Kind::Town, 66_000, 8.70, 52.13);
        grob.zoom = 7;
        grob.zmax = 7;
        b.add(grob).unwrap();
        let mut fein = place("Herford", Kind::Town, 0, 8.6734, 52.1152);
        fein.zmax = 14;
        b.add(fein).unwrap();
        b.add(place("Herford", Kind::Village, 10, 12.0, 48.0))
            .unwrap();
        // Länder: gleich, egal wo die Beschriftung sitzt.
        b.add(place("Deutschland", Kind::Country, 0, 10.0, 51.0))
            .unwrap();
        b.add(place("Deutschland", Kind::Country, 83_000_000, 9.0, 50.0))
            .unwrap();
        let p = b.finish();
        assert_eq!(p.len(), 3);
        assert_eq!(
            (p[0].lon, p[0].zoom, p[0].zmax, p[0].population),
            (8.6734, 13, 14, 66_000)
        );
        assert_eq!(p[2].population, 83_000_000);
    }

    #[test]
    fn target_zoom_is_limited_by_data() {
        let mut p = place("Paris", Kind::City, 2_000_000, 2.35, 48.85);
        assert_eq!(p.target_zoom(), 11);
        p.zmax = 6;
        assert_eq!(p.target_zoom(), 6);
        p.kind = Kind::Country;
        assert_eq!(p.target_zoom(), 5);
    }

    #[test]
    fn places_from_tile() {
        // Kachel z12/2145/1350 (Bielefeld) mit zwei Orten, einer davon im Puffer.
        let tile = layer(
            "places",
            &[
                Point {
                    x: 2048,
                    y: 2048,
                    text: vec![
                        ("name", "Bielefeld"),
                        ("kind", "locality"),
                        ("kind_detail", "city"),
                    ],
                    int: vec![("population", 334_000)],
                },
                Point {
                    x: 2000,
                    y: 100,
                    text: vec![
                        ("name", "Bruxelles - Brussel"),
                        ("name:de", "Brüssel"),
                        ("kind", "locality"),
                        ("kind_detail", "city"),
                    ],
                    int: vec![],
                },
                Point {
                    x: -5,
                    y: 10,
                    text: vec![("name", "Rand"), ("kind", "locality")],
                    int: vec![],
                },
                Point {
                    x: 5,
                    y: 10,
                    text: vec![("name", "Unbekannt"), ("kind", "earth")],
                    int: vec![],
                },
            ],
        );
        let mut out = Vec::new();
        places_in_tile(&tile, 12, 2145, 1350, &mut out).unwrap();
        assert_eq!(out.len(), 2);
        let b = &out[0];
        assert_eq!(
            (&*b.name, b.kind, b.population, b.zoom),
            ("Bielefeld", Kind::City, 334_000, 12)
        );
        assert!(
            (b.lon - 8.569).abs() < 0.01 && (b.lat - 52.1335).abs() < 0.001,
            "{} {}",
            b.lon,
            b.lat
        );
        assert_eq!(&*out[1].name, "Brüssel");
        assert_eq!(out[1].alt.as_deref(), Some("Bruxelles - Brussel"));
        // Kaputte Kachel: Fehler, keine Panik.
        assert!(places_in_tile(&tile[..tile.len() / 2], 12, 0, 0, &mut out).is_err());
    }

    #[test]
    fn cache_roundtrip_and_corruption() {
        let mut p = vec![place("Bielefeld", Kind::City, 334_000, 8.532_1, 52.021_9)];
        p[0].alt = Some("Builefeld".into());
        p.push(place("Westpol", Kind::Locality, 0, -179.5, -60.25));
        let enc = cache::encode(&p);
        let dec = cache::decode(&enc).unwrap();
        assert_eq!(dec.len(), 2);
        assert_eq!(dec[0].alt.as_deref(), Some("Builefeld"));
        assert!((dec[1].lon + 179.5).abs() < 1e-6 && dec[1].kind == Kind::Locality);
        for cut in 0..enc.len() {
            assert!(cache::decode(&enc[..cut]).is_none(), "{cut}");
        }
        let mut bad = enc.clone();
        bad.push(0);
        assert!(cache::decode(&bad).is_none());
        assert!(cache::decode(&[0xff, 0xff, 0xff, 0xff, 0x7f]).is_none());
    }

    /// Synthetisches Paket: Bielefeld auf z5 (grob) und z12 (genau), ein
    /// Stadtteil auf z12, eine kaputte Kachel.
    fn synthetic_pack(dir: &Path) -> Pack {
        use crate::pmtiles::tile_id;
        let city = |x, y| Point {
            x,
            y,
            text: vec![
                ("name", "Bielefeld"),
                ("kind", "locality"),
                ("kind_detail", "city"),
            ],
            int: vec![("population", 334_000)],
        };
        let mut tiles = vec![
            (tile_id(5, 16, 10), layer("places", &[city(3125, 2250)])),
            (
                tile_id(12, 2145, 1350),
                layer(
                    "places",
                    &[
                        city(2048, 2048),
                        Point {
                            x: 1000,
                            y: 3000,
                            text: vec![
                                ("name", "Gadderbaum"),
                                ("kind", "neighbourhood"),
                                ("kind_detail", "suburb"),
                            ],
                            int: vec![],
                        },
                    ],
                ),
            ),
            (tile_id(12, 2146, 1350), b"\x1a\xff\xff\xff".to_vec()),
        ];
        tiles.sort();
        let p = dir.join("stadt.pmtiles");
        std::fs::write(&p, crate::pmtiles::test_file(&tiles, true)).unwrap();
        crate::packs::open(&p, "stadt".into()).unwrap()
    }

    #[test]
    fn extract_from_synthetic_pack() {
        let dir = tempfile::tempdir().unwrap();
        let pack = synthetic_pack(dir.path());
        for workers in [1, 3] {
            let (places, stats) = extract(&pack, workers).unwrap();
            assert_eq!((stats.tiles, stats.bad_tiles, stats.found), (3, 1, 3));
            assert_eq!(places.len(), 2, "Bielefeld aus z5 und z12 zusammengeführt");
            let b = places.iter().find(|p| &*p.name == "Bielefeld").unwrap();
            assert_eq!(b.zoom, 12, "genaue Koordinate gewinnt");
            // Liegt außerhalb der Paketausdehnung (Kopf: bis 52,08° N): Daten nur
            // bis zur Zoomstufe, auf der der Ort gefunden wurde.
            assert_eq!(b.zmax, 12);
        }
    }

    #[test]
    fn build_with_cache_and_status() {
        let dir = tempfile::tempdir().unwrap();
        let pack = synthetic_pack(dir.path());
        let daten = dir.path().join("daten");
        let mut log = Vec::new();
        let orte = Orte::default();
        assert!(orte.get().is_none(), "vor dem Aufbau: noch nicht bereit");
        orte.build(std::slice::from_ref(&pack), Some(&daten), &mut |m| {
            log.push(m)
        });
        let idx = orte.get().unwrap();
        assert_eq!(idx.len(), 2);
        let hit = idx.search("gadder", 5);
        assert_eq!(hit[0].parent, Some("Bielefeld"));
        assert!(cache::path(&daten, &pack).is_file());
        assert!(
            log[0].contains("2 Orte (3 Fundstellen) aus 3 Kacheln"),
            "{log:?}"
        );
        assert!(log[0].contains("1 Kacheln unlesbar"), "{log:?}");
        // Zweiter Start: aus dem Zwischenspeicher.
        let mut log = Vec::new();
        let again = Orte::default();
        again.build(std::slice::from_ref(&pack), Some(&daten), &mut |m| {
            log.push(m)
        });
        assert!(log[0].contains("Zwischenspeicher"), "{log:?}");
        assert_eq!(again.get().unwrap().len(), 2);
        // Kaputter Zwischenspeicher: wird ignoriert und neu geschrieben.
        std::fs::write(cache::path(&daten, &pack), b"FUNKLOCH-ORTE-1\nfalsch").unwrap();
        assert!(cache::load(&daten, &pack).is_none());
        let mut log = Vec::new();
        Orte::default().build(std::slice::from_ref(&pack), Some(&daten), &mut |m| {
            log.push(m)
        });
        assert!(log[0].contains("aus 3 Kacheln"), "{log:?}");
        assert!(cache::load(&daten, &pack).is_some());
        // Ohne Pakete: leeres, aber fertiges Verzeichnis.
        let leer = Orte::default();
        leer.build(&[], None, &mut |_| {});
        assert_eq!(leer.get().unwrap().len(), 0);
    }
}
