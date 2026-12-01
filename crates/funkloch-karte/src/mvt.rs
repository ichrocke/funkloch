//! Kleiner Leser für Mapbox Vector Tiles (Protobuf), nur was das
//! Ortsverzeichnis braucht: eine Schicht finden, ihre Schlüssel/Werte lesen
//! und von jedem Objekt den ersten Punkt und die Eigenschaften.
//! Spezifikation: <https://github.com/mapbox/vector-tile-spec/tree/master/2.1>
//!
//! Alles arbeitet auf geliehenen Byte-Scheiben; kaputte Eingaben ergeben
//! [`Error`], nie eine Panik.

use crate::pmtiles::varint;

/// Beschädigte Kachel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error(pub &'static str);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Vektorkachel beschädigt ({})", self.0)
    }
}

/// Ein Feld einer Protobuf-Nachricht.
enum Field<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    /// 32- oder 64-Bit-Wert (Rohbytes, little-endian).
    Fixed(&'a [u8]),
}

/// Läuft über die Felder einer Protobuf-Nachricht.
struct Fields<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Fields<'a> {
    fn new(b: &'a [u8]) -> Self {
        Self { b, pos: 0 }
    }

    fn take(&mut self, n: u64) -> Result<&'a [u8], Error> {
        let end = usize::try_from(n)
            .ok()
            .and_then(|n| self.pos.checked_add(n))
            .filter(|&e| e <= self.b.len())
            .ok_or(Error("Länge"))?;
        let s = &self.b[self.pos..end];
        self.pos = end;
        Ok(s)
    }
}

impl<'a> Iterator for Fields<'a> {
    type Item = Result<(u64, Field<'a>), Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.pos >= self.b.len() {
            return None;
        }
        let r = (|| {
            let key = varint(self.b, &mut self.pos).ok_or(Error("Feldkennung"))?;
            let field = match key & 7 {
                0 => Field::Varint(varint(self.b, &mut self.pos).ok_or(Error("Zahl"))?),
                1 => Field::Fixed(self.take(8)?),
                2 => {
                    let n = varint(self.b, &mut self.pos).ok_or(Error("Länge"))?;
                    Field::Bytes(self.take(n)?)
                }
                5 => Field::Fixed(self.take(4)?),
                _ => return Err(Error("Feldtyp")),
            };
            Ok((key >> 3, field))
        })();
        if r.is_err() {
            // Nach einem Fehler nicht weiterlesen.
            self.pos = self.b.len();
        }
        Some(r)
    }
}

/// Ein Eigenschaftswert.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value<'a> {
    /// Text.
    Str(&'a str),
    /// Ganzzahl.
    Int(i64),
    /// Kommazahl.
    Float(f64),
    /// Wahrheitswert.
    Bool(bool),
}

impl<'a> Value<'a> {
    /// Als Text, falls es einer ist.
    pub fn as_str(&self) -> Option<&'a str> {
        match *self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    /// Als Zahl (auch aus Kommazahlen, gerundet).
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Value::Int(i) => Some(i),
            Value::Float(f) if f.is_finite() => Some(f.round() as i64),
            _ => None,
        }
    }
}

fn zigzag(v: u64) -> i64 {
    ((v >> 1) as i64) ^ -((v & 1) as i64)
}

fn parse_value(b: &[u8]) -> Result<Value<'_>, Error> {
    let mut out = None;
    for f in Fields::new(b) {
        out = Some(match f? {
            (1, Field::Bytes(s)) => Value::Str(std::str::from_utf8(s).map_err(|_| Error("UTF-8"))?),
            (2, Field::Fixed(x)) if x.len() == 4 => Value::Float(f64::from(f32::from_le_bytes(
                x.try_into().map_err(|_| Error("Zahl"))?,
            ))),
            (3, Field::Fixed(x)) if x.len() == 8 => {
                Value::Float(f64::from_le_bytes(x.try_into().map_err(|_| Error("Zahl"))?))
            }
            (4, Field::Varint(v)) => Value::Int(v as i64),
            (5, Field::Varint(v)) => Value::Int(i64::try_from(v).unwrap_or(i64::MAX)),
            (6, Field::Varint(v)) => Value::Int(zigzag(v)),
            (7, Field::Varint(v)) => Value::Bool(v != 0),
            _ => continue,
        });
    }
    out.ok_or(Error("leerer Wert"))
}

/// Eine Schicht einer Kachel.
#[derive(Debug)]
pub struct Layer<'a> {
    /// Kantenlänge des Koordinatenrasters (meist 4096).
    pub extent: u32,
    keys: Vec<&'a str>,
    values: Vec<Value<'a>>,
    features: Vec<&'a [u8]>,
}

/// Ein Objekt einer Schicht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feature {
    /// Geometrietyp (1 Punkt, 2 Linie, 3 Fläche).
    pub geom_type: u32,
    /// Erster Punkt der Geometrie (im Raster der Schicht; kann außerhalb liegen).
    pub point: Option<(i64, i64)>,
    /// Eigenschaften als Paare (Schlüssel-Index, Wert-Index).
    tags: Vec<(u32, u32)>,
}

/// Sucht die Schicht `name` in einer (entpackten) Kachel.
pub fn layer<'a>(tile: &'a [u8], name: &str) -> Result<Option<Layer<'a>>, Error> {
    for f in Fields::new(tile) {
        let (3, Field::Bytes(raw)) = f? else { continue };
        // Erst nur den Namen lesen; der Rest wird nur bei Bedarf zerlegt.
        let mut this = None;
        for g in Fields::new(raw) {
            if let (1, Field::Bytes(n)) = g? {
                this = Some(n);
                break;
            }
        }
        if this == Some(name.as_bytes()) {
            return parse_layer(raw).map(Some);
        }
    }
    Ok(None)
}

fn parse_layer(raw: &[u8]) -> Result<Layer<'_>, Error> {
    let mut l = Layer {
        extent: 4096,
        keys: Vec::new(),
        values: Vec::new(),
        features: Vec::new(),
    };
    for f in Fields::new(raw) {
        match f? {
            (2, Field::Bytes(b)) => l.features.push(b),
            (3, Field::Bytes(b)) => l
                .keys
                .push(std::str::from_utf8(b).map_err(|_| Error("UTF-8"))?),
            (4, Field::Bytes(b)) => l.values.push(parse_value(b)?),
            (5, Field::Varint(v)) => {
                l.extent = u32::try_from(v)
                    .ok()
                    .filter(|&e| e > 0)
                    .ok_or(Error("Raster"))?;
            }
            _ => {}
        }
    }
    Ok(l)
}

/// Liest gepackte (oder einzelne) Varints in `out`.
fn packed(f: Field<'_>, out: &mut Vec<u64>) -> Result<(), Error> {
    match f {
        Field::Varint(v) => out.push(v),
        Field::Bytes(b) => {
            let mut pos = 0;
            while pos < b.len() {
                out.push(varint(b, &mut pos).ok_or(Error("gepackte Zahl"))?);
            }
        }
        Field::Fixed(_) => return Err(Error("gepackte Zahl")),
    }
    Ok(())
}

impl<'a> Layer<'a> {
    /// Index eines Schlüssels.
    pub fn key(&self, name: &str) -> Option<u32> {
        self.keys
            .iter()
            .position(|k| *k == name)
            .and_then(|i| u32::try_from(i).ok())
    }

    /// Anzahl der Objekte.
    pub fn len(&self) -> usize {
        self.features.len()
    }

    /// Objekt Nummer `i`.
    pub fn feature(&self, i: usize) -> Result<Feature, Error> {
        self.feature_with_geometry(i, &mut Vec::new())
    }

    /// Objekt Nummer `i`; die ganze Geometrie (Befehle und Parameter, roh)
    /// landet in `geom` (wird wiederverwendet, siehe [`lines`]).
    pub fn feature_with_geometry(&self, i: usize, geom: &mut Vec<u64>) -> Result<Feature, Error> {
        let raw = self.features.get(i).ok_or(Error("Objekt"))?;
        let mut tags = Vec::new();
        geom.clear();
        let mut geom_type = 0;
        for f in Fields::new(raw) {
            match f? {
                (2, f) => packed(f, &mut tags)?,
                (3, Field::Varint(v)) => geom_type = u32::try_from(v).unwrap_or(0),
                (4, f) => packed(f, geom)?,
                _ => {}
            }
        }
        if tags.len() % 2 != 0 {
            return Err(Error("Eigenschaften"));
        }
        let mut pairs = Vec::with_capacity(tags.len() / 2);
        for [k, v] in tags.as_chunks::<2>().0 {
            let k = u32::try_from(*k).map_err(|_| Error("Eigenschaften"))?;
            let v = u32::try_from(*v).map_err(|_| Error("Eigenschaften"))?;
            if k as usize >= self.keys.len() || v as usize >= self.values.len() {
                return Err(Error("Eigenschaften"));
            }
            pairs.push((k, v));
        }
        // Erster Befehl: MoveTo (1) mit mindestens einem Punkt.
        let point = match geom.as_slice() {
            [cmd, dx, dy, ..] if cmd & 7 == 1 && cmd >> 3 >= 1 => Some((zigzag(*dx), zigzag(*dy))),
            _ => None,
        };
        Ok(Feature {
            geom_type,
            point,
            tags: pairs,
        })
    }

    /// Wert einer Eigenschaft (Schlüssel-Index aus [`Layer::key`]).
    pub fn get(&self, f: &Feature, key: Option<u32>) -> Option<Value<'a>> {
        let key = key?;
        let (_, v) = f.tags.iter().find(|(k, _)| *k == key)?;
        self.values.get(*v as usize).copied()
    }
}

/// Höchstzahl Punkte einer Linie, die [`lines`] annimmt (Schutz vor
/// unsinnigen Zählern in kaputten Kacheln).
pub const MAX_POINTS: usize = 1 << 20;

/// Zerlegt eine Liniengeometrie (Typ 2) in Teilstücke: `points` bekommt alle
/// Punkte (absolut im Raster), `parts` das Ende jedes Teilstücks (Index in
/// `points`, ausschließlich). Teilstücke mit weniger als zwei Punkten fallen weg.
pub fn lines(
    geom: &[u64],
    points: &mut Vec<(i64, i64)>,
    parts: &mut Vec<usize>,
) -> Result<(), Error> {
    points.clear();
    parts.clear();
    let (mut x, mut y) = (0i64, 0i64);
    let mut i = 0;
    let mut start = 0;
    while i < geom.len() {
        let cmd = geom[i];
        i += 1;
        let (id, count) = (cmd & 7, (cmd >> 3) as usize);
        match id {
            1 | 2 => {
                let n = count.checked_mul(2).ok_or(Error("Geometrie"))?;
                if n > geom.len() - i || points.len() + count > MAX_POINTS {
                    return Err(Error("Geometrie"));
                }
                if id == 1 {
                    // Neues Teilstück.
                    if points.len() - start >= 2 {
                        parts.push(points.len());
                    } else {
                        points.truncate(start);
                    }
                    start = points.len();
                } else if points.len() == start {
                    return Err(Error("Geometrie"));
                }
                for k in 0..count {
                    x = x.saturating_add(zigzag(geom[i + 2 * k]));
                    y = y.saturating_add(zigzag(geom[i + 2 * k + 1]));
                    points.push((x, y));
                }
                i += n;
            }
            7 => {}
            _ => return Err(Error("Geometrie")),
        }
    }
    if points.len() - start >= 2 {
        parts.push(points.len());
    } else {
        points.truncate(start);
    }
    Ok(())
}

/// Baut eine Kachel (für Tests).
#[cfg(test)]
pub mod build {
    fn put(out: &mut Vec<u8>, mut v: u64) {
        while v >= 0x80 {
            out.push((v as u8) | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
    }

    fn bytes(out: &mut Vec<u8>, field: u64, b: &[u8]) {
        put(out, field << 3 | 2);
        put(out, b.len() as u64);
        out.extend_from_slice(b);
    }

    fn zz(v: i64) -> u64 {
        ((v << 1) ^ (v >> 63)) as u64
    }

    /// Ein Punktobjekt mit Texteigenschaften und Zahlen.
    pub struct Point<'a> {
        /// Koordinate im Raster.
        pub x: i64,
        /// Koordinate im Raster.
        pub y: i64,
        /// Texteigenschaften.
        pub text: Vec<(&'a str, &'a str)>,
        /// Zahleneigenschaften.
        pub int: Vec<(&'a str, i64)>,
    }

    /// Eine Linie (ein oder mehrere Teilstücke) mit Texteigenschaften.
    pub struct Line<'a> {
        /// Teilstücke, Punkte im Raster.
        pub parts: Vec<Vec<(i64, i64)>>,
        /// Texteigenschaften.
        pub text: Vec<(&'a str, &'a str)>,
    }

    /// Schicht `name` mit Punkten, Raster 4096.
    pub fn layer(name: &str, points: &[Point<'_>]) -> Vec<u8> {
        let feats: Vec<_> = points
            .iter()
            .map(|p| {
                let mut geom = Vec::new();
                put(&mut geom, 1 << 3 | 1);
                put(&mut geom, zz(p.x));
                put(&mut geom, zz(p.y));
                (1, geom, p.text.clone(), p.int.clone())
            })
            .collect();
        build_layer(name, &feats)
    }

    /// Schicht `name` mit Linien, Raster 4096.
    pub fn line_layer(name: &str, lines: &[Line<'_>]) -> Vec<u8> {
        let feats: Vec<_> = lines
            .iter()
            .map(|l| {
                let mut geom = Vec::new();
                let (mut x, mut y) = (0, 0);
                for part in &l.parts {
                    for (i, &(px, py)) in part.iter().enumerate() {
                        if i == 0 {
                            put(&mut geom, 1 << 3 | 1);
                        } else if i == 1 {
                            put(&mut geom, ((part.len() - 1) as u64) << 3 | 2);
                        }
                        put(&mut geom, zz(px - x));
                        put(&mut geom, zz(py - y));
                        (x, y) = (px, py);
                    }
                }
                (2, geom, l.text.clone(), Vec::new())
            })
            .collect();
        build_layer(name, &feats)
    }

    type Feat<'a> = (u64, Vec<u8>, Vec<(&'a str, &'a str)>, Vec<(&'a str, i64)>);

    fn build_layer(name: &str, feats_in: &[Feat<'_>]) -> Vec<u8> {
        let mut keys: Vec<&str> = Vec::new();
        let mut values: Vec<Vec<u8>> = Vec::new();
        let mut feats = Vec::new();
        for (geom_type, geom, text, int) in feats_in {
            let mut tags = Vec::new();
            let mut tag = |k: &str, v: Vec<u8>, keys: &mut Vec<&str>| {
                let ki = keys.iter().position(|x| *x == k).unwrap_or_else(|| {
                    keys.push(Box::leak(k.to_string().into_boxed_str()));
                    keys.len() - 1
                });
                let vi = values.iter().position(|x| *x == v).unwrap_or_else(|| {
                    values.push(v);
                    values.len() - 1
                });
                put(&mut tags, ki as u64);
                put(&mut tags, vi as u64);
            };
            for (k, v) in text {
                let mut val = Vec::new();
                bytes(&mut val, 1, v.as_bytes());
                tag(k, val, &mut keys);
            }
            for (k, v) in int {
                let mut val = Vec::new();
                put(&mut val, 6 << 3);
                put(&mut val, zz(*v));
                tag(k, val, &mut keys);
            }
            let mut f = Vec::new();
            bytes(&mut f, 2, &tags);
            put(&mut f, 3 << 3);
            put(&mut f, *geom_type);
            bytes(&mut f, 4, geom);
            feats.push(f);
        }
        let mut l = Vec::new();
        put(&mut l, 15 << 3);
        put(&mut l, 2);
        bytes(&mut l, 1, name.as_bytes());
        for f in &feats {
            bytes(&mut l, 2, f);
        }
        for k in &keys {
            bytes(&mut l, 3, k.as_bytes());
        }
        for v in &values {
            bytes(&mut l, 4, v);
        }
        put(&mut l, 5 << 3);
        put(&mut l, 4096);
        let mut tile = Vec::new();
        bytes(&mut tile, 3, &l);
        tile
    }
}

#[cfg(test)]
mod tests {
    use super::build::{layer as make, Point};
    use super::*;

    fn sample() -> Vec<u8> {
        let mut tile = make("water", &[]);
        tile.extend(make(
            "places",
            &[
                Point {
                    x: 100,
                    y: 4000,
                    text: vec![("name", "Bielefeld"), ("kind", "locality")],
                    int: vec![("population", 334_000), ("min_zoom", 5)],
                },
                Point {
                    x: -20,
                    y: 7,
                    text: vec![("name", "Köln"), ("name:de", "Köln")],
                    int: vec![("population", -1)],
                },
            ],
        ));
        tile
    }

    #[test]
    fn reads_handmade_tile() {
        let tile = sample();
        let l = layer(&tile, "places").unwrap().unwrap();
        assert_eq!(l.extent, 4096);
        assert_eq!(l.len(), 2);
        let (name, pop, kind) = (l.key("name"), l.key("population"), l.key("kind"));
        let f = l.feature(0).unwrap();
        assert_eq!(f.geom_type, 1);
        assert_eq!(f.point, Some((100, 4000)));
        assert_eq!(l.get(&f, name).unwrap().as_str(), Some("Bielefeld"));
        assert_eq!(l.get(&f, pop).unwrap().as_i64(), Some(334_000));
        assert_eq!(l.get(&f, kind).unwrap().as_str(), Some("locality"));
        let g = l.feature(1).unwrap();
        assert_eq!(g.point, Some((-20, 7)));
        assert_eq!(l.get(&g, l.key("name:de")).unwrap().as_str(), Some("Köln"));
        assert_eq!(l.get(&g, pop).unwrap().as_i64(), Some(-1));
        assert_eq!(l.get(&g, kind), None);
        assert_eq!(l.get(&g, None), None);
        assert!(layer(&tile, "roads").unwrap().is_none());
        assert!(layer(&tile, "water").unwrap().unwrap().len() == 0);
    }

    #[test]
    fn broken_input_is_an_error_not_a_panic() {
        let tile = sample();
        // Jede Kürzung und jedes veränderte Byte: Fehler oder Ergebnis, nie Panik.
        for cut in 0..tile.len() {
            let _ = layer(&tile[..cut], "places")
                .map(|l| l.map(|l| (0..l.len()).filter(|&i| l.feature(i).is_ok()).count()));
        }
        for i in 0..tile.len() {
            for flip in [0x01u8, 0x80, 0xff] {
                let mut t = tile.clone();
                t[i] ^= flip;
                if let Ok(Some(l)) = layer(&t, "places") {
                    for j in 0..l.len() {
                        if let Ok(f) = l.feature(j) {
                            let _ = l.get(&f, l.key("name"));
                        }
                    }
                }
            }
        }
        assert!(layer(&[0x1a, 0xff, 0xff, 0xff, 0xff, 0x0f], "places").is_err());
        assert!(layer(&[0x1f], "places").is_err(), "Feldtyp 7");
        assert!(layer(&[0xff; 11], "places").is_err());
        assert!(layer(b"", "places").unwrap().is_none());
        assert!(parse_value(b"").is_err());
    }

    #[test]
    fn reads_lines() {
        use super::build::{line_layer, Line};
        let tile = line_layer(
            "roads",
            &[Line {
                parts: vec![vec![(10, 10), (20, 10), (20, 30)], vec![(-5, 0), (0, 0)]],
                text: vec![("name", "Weg")],
            }],
        );
        let l = layer(&tile, "roads").unwrap().unwrap();
        let mut geom = Vec::new();
        let f = l.feature_with_geometry(0, &mut geom).unwrap();
        assert_eq!(f.geom_type, 2);
        let (mut pts, mut parts) = (Vec::new(), Vec::new());
        lines(&geom, &mut pts, &mut parts).unwrap();
        assert_eq!(pts, [(10, 10), (20, 10), (20, 30), (-5, 0), (0, 0)]);
        assert_eq!(parts, [3, 5]);
        // Kaputte Geometrien: Fehler, keine Panik.
        assert!(
            lines(&[2 << 3 | 2, 1, 1], &mut pts, &mut parts).is_err(),
            "LineTo ohne MoveTo"
        );
        assert!(lines(&[9, 2], &mut pts, &mut parts).is_err(), "zu kurz");
        assert!(
            lines(&[3], &mut pts, &mut parts).is_err(),
            "unbekannter Befehl"
        );
        assert!(lines(&[(u64::MAX >> 3) << 3 | 2], &mut pts, &mut parts).is_err());
        // Einzelner Punkt ohne Linie: kein Teilstück.
        lines(&[9, 2, 2], &mut pts, &mut parts).unwrap();
        assert!(parts.is_empty() && pts.is_empty());
    }
}
