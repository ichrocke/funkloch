//! Adresspaket für die Hausnummernsuche (Format `FUNKLOCH-ADRESSEN-1`).
//!
//! Ein Adresspaket je Gebiet entsteht aus einem OpenStreetMap-Auszug
//! (`tools/funkloch-adressen`) und liegt neben den Kartenpaketen. Es verweist
//! nicht auf den Straßenindex ([`crate::strassen`]), der je Kartenpaket neu
//! gebaut wird: Die Suche ordnet über den vereinheitlichten Straßennamen
//! ([`crate::strassen::canon`]) und die Lage zu.
//!
//! Aufbau (Einzelheiten in `docs/karte.md`, Abschnitt „Hausnummern“):
//! - Kennung, Kopf (16 × u64), Kopftext (Gebiet, Datenstand, Quelle, Lizenz).
//! - Orte (`addr:city`), sortiert und frontkodiert – im Arbeitsspeicher.
//! - Blockindex: erster vereinheitlichter Name je Verzeichnisblock – im
//!   Arbeitsspeicher.
//! - Verzeichnisblöcke zu je [`BLOCK`] Gruppen (Straße + PLZ) mit Ausdehnung
//!   und Lage der Adressdaten – auf der Platte, bei Bedarf gelesen.
//! - Adressdaten je Gruppe: Hausnummer und Position als Differenzen – auf der
//!   Platte.
//!
//! Alles hinter dem Kopf ist mit CRC-32 geprüft. Längen und Anzahlen aus der
//! Datei werden vor jeder Speicheranforderung gegen die Größe ihres Abschnitts
//! geprüft; eine beschädigte Datei ergibt einen Fehler, nie einen Absturz.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

use crate::packs::read_full_at;
use crate::pmtiles::varint;
use crate::strassen::canon;

/// Kennung mit Formatversion.
pub const MAGIC: &[u8; 20] = b"FUNKLOCH-ADRESSEN-1\n";
/// Gruppen je Verzeichnisblock.
pub const BLOCK: usize = 32;
/// Adressen mit gleicher Straße, PLZ und Hausnummer, die näher als so viele
/// Meter beieinander liegen, gelten als Dubletten.
pub const DUBLETTE_M: f64 = 300.0;

const H_FIELDS: usize = 16;
const H_LEN: usize = H_FIELDS * 8;
const H_CRC: usize = 14;
const H_LEN_FIELD: usize = 15;
/// Längster Straßen- oder Ortsname (Byte).
const MAX_NAME: usize = 200;
/// Längste PLZ (Byte).
const MAX_PLZ: usize = 16;
/// Längste Hausnummer als Rohtext (Byte).
const MAX_TEXT: usize = 40;
/// Größte Hausnummer als Zahl.
const MAX_ZAHL: u32 = 999_999;
/// Längster Zusatz („a“, „bis“) in Zeichen.
const MAX_ZUSATZ: usize = 3;
/// Obergrenzen beim Schreiben (Deutschland: ~20 Mio. Adressen).
const MAX_ADRESSEN: usize = 200_000_000;
const MAX_GRUPPEN: usize = 32_000_000;
/// Höchstens so viel wird am Stück gelesen.
const MAX_READ: u64 = 64 << 20;
/// Längster Kopftext.
const MAX_META: u64 = 64 << 10;
/// Kleinste Länge einer Adresse (Hausnummer, zwei Differenzen) in Byte.
const MIN_ADRESSE: u64 = 3;
/// Kleinste Länge einer Gruppe im Verzeichnis in Byte.
const MIN_GRUPPE: u64 = 10;
/// Koordinaten in 1e-5 Grad.
const SKALA: f64 = 1e5;

// ---------------------------------------------------------------------------
// Hausnummern

/// Eine Hausnummer in einer der drei gespeicherten Formen.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Hausnummer {
    /// Reine Zahl: „12“.
    Zahl(u32),
    /// Zahl mit Zusatz aus 1–3 Buchstaben: „12a“, „69A“ („12 a“ → „12a“).
    Zusatz(u32, String),
    /// Alles andere unverändert: „61 - 63“, „1;3“, „58/59“, „Anleger 1“.
    Text(String),
}

impl Hausnummer {
    /// Liest eine Hausnummer; `None` bei leerem oder zu langem Text.
    pub fn lesen(s: &str) -> Option<Self> {
        let t = s.trim();
        if t.is_empty() || t.len() > MAX_TEXT {
            return None;
        }
        Some(match zahl_vorn(t) {
            Some((n, "")) => Hausnummer::Zahl(n),
            Some((n, rest)) => {
                let r = rest.strip_prefix(' ').unwrap_or(rest);
                let k = r.chars().count();
                if (1..=MAX_ZUSATZ).contains(&k) && r.chars().all(char::is_alphabetic) {
                    Hausnummer::Zusatz(n, r.to_string())
                } else {
                    Hausnummer::Text(t.to_string())
                }
            }
            None => Hausnummer::Text(t.to_string()),
        })
    }

    /// Zahl vorn (bei Rohtext die führende Zahl, falls vorhanden).
    pub fn zahl(&self) -> Option<u32> {
        match self {
            Hausnummer::Zahl(n) | Hausnummer::Zusatz(n, _) => Some(*n),
            Hausnummer::Text(t) => zahl_vorn(t).map(|(n, _)| n),
        }
    }

    /// Zum Vergleichen: klein, ohne Leerzeichen.
    fn vergleich(&self) -> String {
        norm(&self.to_string())
    }

    /// Reihenfolge in einer Gruppe: Zahl, dann Form, dann Text.
    fn rang(&self) -> (u32, u8, &str) {
        match self {
            Hausnummer::Zahl(n) => (*n, 0, ""),
            Hausnummer::Zusatz(n, z) => (*n, 1, z),
            Hausnummer::Text(t) => (self.zahl().unwrap_or(u32::MAX), 2, t),
        }
    }
}

impl std::fmt::Display for Hausnummer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Hausnummer::Zahl(n) => write!(f, "{n}"),
            Hausnummer::Zusatz(n, z) => write!(f, "{n}{z}"),
            Hausnummer::Text(t) => f.write_str(t),
        }
    }
}

/// Führende Zahl (1–6 Ziffern, höchstens [`MAX_ZAHL`]) und der Rest.
fn zahl_vorn(t: &str) -> Option<(u32, &str)> {
    let e = t.bytes().take_while(u8::is_ascii_digit).count();
    if e == 0 || e > 6 {
        return None;
    }
    let n: u32 = t[..e].parse().ok()?;
    (n <= MAX_ZAHL).then_some((n, &t[e..]))
}

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Enthält ein Rohtext (Bereich, Liste) die Nummer `n` (mit Zusatz `z`)?
/// „10-14“ enthält 12, „1;3“ 3, „58/59“ 59, „50a-c“ 50b, „Anleger 1“ 1.
fn enthaelt(text: &str, n: u32, z: Option<&str>) -> bool {
    for teil in text.split([';', ',', '/', '+']) {
        let teil = teil.trim();
        if let Some((a, b)) = teil.split_once(['-', '–']) {
            let (a, b) = (a.trim(), b.trim());
            if let Some((na, ra)) = zahl_vorn(a) {
                match zahl_vorn(b) {
                    // Zahlbereich „10-14“, „61 - 63“.
                    Some((nb, _)) if na <= n && n <= nb => return true,
                    Some(_) => {}
                    // Buchstabenbereich „50a-c“.
                    None if n == na => {
                        let (lo, hi) = (ra.trim().to_lowercase(), b.to_lowercase());
                        match z {
                            None => return true,
                            Some(z) => {
                                let z = z.to_lowercase();
                                if lo <= z && z <= hi {
                                    return true;
                                }
                            }
                        }
                    }
                    None => {}
                }
                continue;
            }
        }
        // Einzelne Nummern im Teil: „Anleger 1“, „(7)“, „52 53“.
        for tok in teil.split(|c: char| !c.is_alphanumeric()) {
            match Hausnummer::lesen(tok) {
                Some(Hausnummer::Zahl(m)) if m == n => return true,
                Some(Hausnummer::Zusatz(m, ref zz))
                    if m == n && z.is_none_or(|z| z.eq_ignore_ascii_case(zz)) =>
                {
                    return true
                }
                _ => {}
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Varints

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

fn put_str(out: &mut Vec<u8>, s: &str) {
    put(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

fn shared(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

/// Liest Varints und Bytes aus einem Puffer; `None` bei jedem Fehler.
struct Cur<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Cur<'a> {
    fn v(&mut self) -> Option<u64> {
        varint(self.b, &mut self.pos)
    }

    /// Varint, höchstens `max`.
    fn upto(&mut self, max: u64) -> Option<u64> {
        self.v().filter(|&v| v <= max)
    }

    fn bytes(&mut self, n: u64) -> Option<&'a [u8]> {
        let n = usize::try_from(n).ok()?;
        let s = self.b.get(self.pos..self.pos.checked_add(n)?)?;
        self.pos += n;
        Some(s)
    }

    fn text(&mut self, max: usize) -> Option<&'a str> {
        let n = self.upto(max as u64)?;
        std::str::from_utf8(self.bytes(n)?).ok()
    }

    fn done(&self) -> bool {
        self.pos == self.b.len()
    }
}

// ---------------------------------------------------------------------------
// Schreiben

/// Woher eine Adresse stammt; bei Dubletten gewinnt die kleinere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Quelle {
    /// Adresspunkt (OSM-Knoten).
    Punkt = 0,
    /// Gebäude oder sonstiger Weg (Mittelpunkt).
    Weg = 1,
    /// Relation (z. B. Multipolygon-Gebäude).
    Relation = 2,
}

/// Eine Adresse zum Schreiben. Leere PLZ bzw. leerer Ort = unbekannt.
#[derive(Debug, Clone, Copy)]
pub struct Adresse<'a> {
    pub strasse: &'a str,
    pub nummer: &'a str,
    pub plz: &'a str,
    pub ort: &'a str,
    pub lon: f64,
    pub lat: f64,
    pub quelle: Quelle,
}

/// Kopftext: Herkunft der Daten.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kopf {
    /// Gebiet, z. B. „bremen“.
    pub gebiet: String,
    /// Datenstand: Zeitstempel des OSM-Auszugs (ISO 8601).
    pub stand: String,
    /// Quelle, z. B. Dateiname des Auszugs.
    pub quelle: String,
    /// Lizenzhinweis.
    pub lizenz: String,
    /// Erzeugendes Werkzeug mit Version.
    pub werkzeug: String,
}

/// Lizenzhinweis für Daten aus OpenStreetMap.
pub const LIZENZ_OSM: &str =
    "ODbL 1.0, © OpenStreetMap-Mitwirkende (https://www.openstreetmap.org/copyright)";

impl Kopf {
    fn text(&self) -> String {
        let one = |s: &str| s.replace(['\n', '\r'], " ");
        format!(
            "gebiet={}\nstand={}\nquelle={}\nlizenz={}\nwerkzeug={}\n",
            one(&self.gebiet),
            one(&self.stand),
            one(&self.quelle),
            one(&self.lizenz),
            one(&self.werkzeug)
        )
    }

    fn parse(t: &str) -> Self {
        let mut k = Kopf::default();
        for line in t.lines() {
            if let Some((a, b)) = line.split_once('=') {
                let slot = match a {
                    "gebiet" => &mut k.gebiet,
                    "stand" => &mut k.stand,
                    "quelle" => &mut k.quelle,
                    "lizenz" => &mut k.lizenz,
                    "werkzeug" => &mut k.werkzeug,
                    _ => continue,
                };
                *slot = b.to_string();
            }
        }
        k
    }
}

/// Warum eine Adresse nicht aufgenommen wurde.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ablehnung {
    /// Straße leer, zu lang oder ohne Buchstaben/Ziffern.
    Strasse,
    /// Hausnummer leer oder zu lang.
    Nummer,
    /// PLZ oder Ort zu lang.
    PlzOrt,
    /// Koordinaten unbrauchbar.
    Position,
    /// Zu viele Adressen.
    Voll,
}

#[derive(Default)]
struct Intern {
    map: HashMap<String, u32>,
    list: Vec<String>,
}

impl Intern {
    fn id(&mut self, s: &str) -> u32 {
        if let Some(&i) = self.map.get(s) {
            return i;
        }
        let i = self.list.len() as u32;
        self.list.push(s.to_string());
        self.map.insert(s.to_string(), i);
        i
    }
}

#[derive(Clone, Copy)]
struct Roh {
    strasse: u32,
    plz: u32,
    ort: u32,
    nummer: u32,
    lon: i32,
    lat: i32,
    quelle: Quelle,
}

/// Sammelt Adressen speicherschonend (Texte nur einmal je Wert, ~28 Byte je
/// Adresse) für [`schreiben`].
#[derive(Default)]
pub struct Sammler {
    strassen: Intern,
    plz: Intern,
    orte: Intern,
    nummern: Intern,
    roh: Vec<Roh>,
}

fn txt(i: &Intern, k: u32) -> &str {
    i.list[k as usize].as_str()
}

fn grad(v: f64) -> i32 {
    (v * SKALA).round() as i32
}

impl Sammler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Nimmt eine Adresse auf (Texte werden an den Rändern gekürzt).
    pub fn hinzufuegen(&mut self, a: &Adresse) -> Result<(), Ablehnung> {
        let strasse = a.strasse.trim();
        if strasse.is_empty() || strasse.len() > MAX_NAME || canon(strasse, false).is_empty() {
            return Err(Ablehnung::Strasse);
        }
        let nummer = a.nummer.trim();
        if Hausnummer::lesen(nummer).is_none() {
            return Err(Ablehnung::Nummer);
        }
        let (plz, ort) = (a.plz.trim(), a.ort.trim());
        if plz.len() > MAX_PLZ || ort.len() > MAX_NAME {
            return Err(Ablehnung::PlzOrt);
        }
        if !(a.lon.is_finite() && a.lat.is_finite() && a.lon.abs() <= 180.0 && a.lat.abs() <= 90.0)
        {
            return Err(Ablehnung::Position);
        }
        if self.roh.len() >= MAX_ADRESSEN {
            return Err(Ablehnung::Voll);
        }
        let r = Roh {
            strasse: self.strassen.id(strasse),
            plz: self.plz.id(plz),
            ort: self.orte.id(ort),
            nummer: self.nummern.id(nummer),
            lon: grad(a.lon),
            lat: grad(a.lat),
            quelle: a.quelle,
        };
        self.roh.push(r);
        Ok(())
    }

    /// Bisher aufgenommene Adressen (vor dem Ausdünnen der Dubletten).
    pub fn len(&self) -> usize {
        self.roh.len()
    }

    pub fn is_empty(&self) -> bool {
        self.roh.is_empty()
    }
}

/// Kennzahlen einer geschriebenen Datei.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Geschrieben {
    /// Geschriebene Adressen.
    pub adressen: u64,
    /// Als Dubletten verworfene Adressen.
    pub dubletten: u64,
    /// Gruppen (Straße + PLZ).
    pub gruppen: u64,
    /// Verschiedene vereinheitlichte Straßennamen.
    pub namen: u64,
    /// Rohtext-Hausnummern (Bereiche, Listen, Sonstiges).
    pub rohtexte: u64,
    /// Dateigröße in Byte.
    pub bytes: u64,
}

/// Abstand in Metern zweier Punkte (1e-5 Grad), flach genähert.
fn meter(a: (i32, i32), b: (i32, i32)) -> f64 {
    let mid = ((f64::from(a.1) + f64::from(b.1)) / 2.0 / SKALA).to_radians();
    let dx = f64::from(a.0 - b.0) * mid.cos();
    let dy = f64::from(a.1 - b.1);
    (dx * dx + dy * dy).sqrt() / SKALA * 111_320.0
}

struct Gruppe0 {
    canon: String,
    strasse: u32,
    plz: u32,
    /// Ort im Schlüssel (nur ohne PLZ), sonst `u32::MAX`.
    ort_key: u32,
    /// Häufigster Ort der Adressen (`u32::MAX`: keiner).
    ort: u32,
    adr: Vec<Roh>,
}

/// Schreibt die gesammelten Adressen als `FUNKLOCH-ADRESSEN-1` nach `w`.
/// Gleiche Eingabe (in beliebiger Reihenfolge) ergibt byte-gleiche Ausgabe.
pub fn schreiben<W: Write>(mut w: W, kopf: &Kopf, s: Sammler) -> io::Result<Geschrieben> {
    let Sammler {
        strassen,
        plz,
        orte,
        nummern,
        mut roh,
    } = s;
    let nr: Vec<Hausnummer> = nummern
        .list
        .iter()
        .map(|n| Hausnummer::lesen(n).unwrap_or(Hausnummer::Text(n.clone())))
        .collect();
    let mut nr_norm = Intern::default();
    let nr_key: Vec<u32> = nr.iter().map(|h| nr_norm.id(&h.vergleich())).collect();

    // 1. Dubletten: gleiche Straße, PLZ, Hausnummer, nahe beieinander.
    roh.sort_unstable_by(|a, b| {
        txt(&strassen, a.strasse)
            .cmp(txt(&strassen, b.strasse))
            .then_with(|| txt(&plz, a.plz).cmp(txt(&plz, b.plz)))
            .then_with(|| {
                txt(&nr_norm, nr_key[a.nummer as usize])
                    .cmp(txt(&nr_norm, nr_key[b.nummer as usize]))
            })
            .then(a.quelle.cmp(&b.quelle))
            .then(a.lat.cmp(&b.lat))
            .then(a.lon.cmp(&b.lon))
            .then_with(|| txt(&orte, a.ort).cmp(txt(&orte, b.ort)))
            .then_with(|| txt(&nummern, a.nummer).cmp(txt(&nummern, b.nummer)))
    });
    let mut kept: Vec<Roh> = Vec::with_capacity(roh.len());
    let mut run_start = 0;
    let mut dubletten = 0u64;
    for r in roh {
        let same = |k: &Roh| {
            k.strasse == r.strasse
                && k.plz == r.plz
                && nr_key[k.nummer as usize] == nr_key[r.nummer as usize]
        };
        if kept.last().is_none_or(|k| !same(k)) {
            run_start = kept.len();
        }
        if kept[run_start..]
            .iter()
            .any(|k| meter((k.lon, k.lat), (r.lon, r.lat)) < DUBLETTE_M)
        {
            dubletten += 1;
        } else {
            kept.push(r);
        }
    }

    // 2. Gruppen: (Straße, PLZ), ohne PLZ zusätzlich nach Ort.
    let leer_plz = plz.map.get("").copied();
    let leer_ort = orte.map.get("").copied();
    let mut gmap: HashMap<(u32, u32, u32), usize> = HashMap::new();
    let mut gruppen: Vec<Gruppe0> = Vec::new();
    let mut canon_of: HashMap<u32, String> = HashMap::new();
    for r in kept {
        let ort_key = if Some(r.plz) == leer_plz {
            r.ort
        } else {
            u32::MAX
        };
        let i = *gmap.entry((r.strasse, r.plz, ort_key)).or_insert_with(|| {
            let c = canon_of
                .entry(r.strasse)
                .or_insert_with(|| canon(txt(&strassen, r.strasse), false))
                .clone();
            gruppen.push(Gruppe0 {
                canon: c,
                strasse: r.strasse,
                plz: r.plz,
                ort_key,
                ort: u32::MAX,
                adr: Vec::new(),
            });
            gruppen.len() - 1
        });
        gruppen[i].adr.push(r);
    }
    drop(gmap);
    if gruppen.len() > MAX_GRUPPEN {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "zu viele Gruppen",
        ));
    }
    let ort_txt = |k: u32| if k == u32::MAX { "" } else { txt(&orte, k) };
    for g in &mut gruppen {
        let mut count: HashMap<u32, usize> = HashMap::new();
        for a in &g.adr {
            if Some(a.ort) != leer_ort {
                *count.entry(a.ort).or_default() += 1;
            }
        }
        g.ort = count
            .into_iter()
            .max_by(|a, b| {
                a.1.cmp(&b.1)
                    .then_with(|| txt(&orte, b.0).cmp(txt(&orte, a.0)))
            })
            .map_or(u32::MAX, |(k, _)| k);
        g.adr.sort_by(|a, b| {
            let (ha, hb) = (&nr[a.nummer as usize], &nr[b.nummer as usize]);
            ha.rang()
                .cmp(&hb.rang())
                .then(a.lat.cmp(&b.lat))
                .then(a.lon.cmp(&b.lon))
        });
    }
    gruppen.sort_by(|a, b| {
        a.canon
            .cmp(&b.canon)
            .then_with(|| txt(&strassen, a.strasse).cmp(txt(&strassen, b.strasse)))
            .then_with(|| txt(&plz, a.plz).cmp(txt(&plz, b.plz)))
            .then_with(|| ort_txt(a.ort_key).cmp(ort_txt(b.ort_key)))
    });

    // 3. Orte.
    let mut ort_namen: Vec<&str> = gruppen
        .iter()
        .filter(|g| g.ort != u32::MAX)
        .map(|g| txt(&orte, g.ort))
        .collect();
    ort_namen.sort_unstable();
    ort_namen.dedup();
    let ort_nr: HashMap<&str, u64> = ort_namen
        .iter()
        .enumerate()
        .map(|(i, s)| (*s, i as u64 + 1))
        .collect();
    let mut orte_b = Vec::new();
    let mut prev: &[u8] = b"";
    for o in &ort_namen {
        let k = shared(prev, o.as_bytes());
        put(&mut orte_b, k as u64);
        put(&mut orte_b, (o.len() - k) as u64);
        orte_b.extend_from_slice(&o.as_bytes()[k..]);
        prev = o.as_bytes();
    }

    // 4. Adressdaten und Verzeichnisblöcke.
    let mut data = Vec::new();
    let mut blocks = Vec::new();
    let mut bidx = Vec::new();
    let (mut n_adr, mut rohtexte, mut namen) = (0u64, 0u64, 0u64);
    let mut last_canon: Option<&str> = None;
    for chunk in gruppen.chunks(BLOCK) {
        let start = blocks.len();
        put(&mut blocks, chunk.len() as u64);
        put(&mut blocks, data.len() as u64);
        // Der Straßenname steht frontkodiert gegen den der vorigen Gruppe im
        // Block; den vereinheitlichten Namen berechnet der Leser daraus.
        let mut prev: &[u8] = b"";
        for g in chunk {
            if last_canon != Some(g.canon.as_str()) {
                namen += 1;
                last_canon = Some(&g.canon);
            }
            let c = txt(&strassen, g.strasse).as_bytes();
            let k = shared(prev, c);
            put(&mut blocks, k as u64);
            put(&mut blocks, (c.len() - k) as u64);
            blocks.extend_from_slice(&c[k..]);
            prev = c;
            put_str(&mut blocks, txt(&plz, g.plz));
            put(
                &mut blocks,
                if g.ort == u32::MAX {
                    0
                } else {
                    ort_nr[txt(&orte, g.ort)]
                },
            );
            let (mut w0, mut s0, mut e0, mut n0) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
            for a in &g.adr {
                w0 = w0.min(a.lon);
                s0 = s0.min(a.lat);
                e0 = e0.max(a.lon);
                n0 = n0.max(a.lat);
            }
            put(&mut blocks, zz(i64::from(w0)));
            put(&mut blocks, zz(i64::from(s0)));
            put(&mut blocks, (i64::from(e0) - i64::from(w0)) as u64);
            put(&mut blocks, (i64::from(n0) - i64::from(s0)) as u64);
            put(&mut blocks, g.adr.len() as u64);
            let d0 = data.len();
            let (mut pn, mut px, mut py) = (0i64, i64::from(w0), i64::from(s0));
            for a in &g.adr {
                match &nr[a.nummer as usize] {
                    Hausnummer::Zahl(n) => {
                        put(&mut data, zz(i64::from(*n) - pn) << 2);
                        pn = i64::from(*n);
                    }
                    Hausnummer::Zusatz(n, z) => {
                        put(&mut data, (zz(i64::from(*n) - pn) << 2) | 1);
                        put_str(&mut data, z);
                        pn = i64::from(*n);
                    }
                    Hausnummer::Text(t) => {
                        put(&mut data, ((t.len() as u64) << 2) | 2);
                        data.extend_from_slice(t.as_bytes());
                        rohtexte += 1;
                    }
                }
                put(&mut data, zz(i64::from(a.lon) - px));
                put(&mut data, zz(i64::from(a.lat) - py));
                px = i64::from(a.lon);
                py = i64::from(a.lat);
            }
            put(&mut blocks, (data.len() - d0) as u64);
            n_adr += g.adr.len() as u64;
        }
        put_str(&mut bidx, &chunk[0].canon);
        put(&mut bidx, (blocks.len() - start) as u64);
    }

    // 5. Zusammensetzen: Kennung, Kopf, Abschnitte.
    let meta = kopf.text().into_bytes();
    let mut head = [0u64; H_FIELDS];
    let mut pos = (MAGIC.len() + H_LEN) as u64;
    let mut crc = flate2::Crc::new();
    for (i, sec) in [&meta, &orte_b, &bidx, &blocks, &data]
        .into_iter()
        .enumerate()
    {
        head[2 * i] = pos;
        head[2 * i + 1] = sec.len() as u64;
        pos += sec.len() as u64;
        crc.update(sec);
    }
    head[10] = n_adr;
    head[11] = gruppen.len() as u64;
    head[12] = gruppen.len().div_ceil(BLOCK) as u64;
    head[13] = ort_namen.len() as u64;
    head[H_LEN_FIELD] = pos;
    head[H_CRC] = u64::from(head_crc(crc, &head));
    w.write_all(MAGIC)?;
    for v in head {
        w.write_all(&v.to_le_bytes())?;
    }
    for sec in [&meta, &orte_b, &bidx, &blocks, &data] {
        w.write_all(sec)?;
    }
    w.flush()?;
    Ok(Geschrieben {
        adressen: n_adr,
        dubletten,
        gruppen: gruppen.len() as u64,
        namen,
        rohtexte,
        bytes: pos,
    })
}

/// Prüfsumme: Abschnitte hinter dem Kopf, dann der Kopf ohne das Prüfsummenfeld.
fn head_crc(mut crc: flate2::Crc, head: &[u64; H_FIELDS]) -> u32 {
    for (i, v) in head.iter().enumerate() {
        if i != H_CRC {
            crc.update(&v.to_le_bytes());
        }
    }
    crc.sum()
}

// ---------------------------------------------------------------------------
// Lesen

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

/// Eine Gruppe: Adressen einer Straße mit einer PLZ.
#[derive(Debug, Clone, PartialEq)]
pub struct Gruppe {
    /// Straßenname wie in OpenStreetMap.
    pub name: String,
    /// PLZ (leer: unbekannt).
    pub plz: String,
    /// Häufigster Ort der Adressen (leer: unbekannt).
    pub ort: String,
    /// Ausdehnung [West, Süd, Ost, Nord] in Grad.
    pub ausdehnung: [f64; 4],
    /// Zahl der Adressen.
    pub anzahl: u32,
    /// Lage der Adressdaten (relativ zum Datenabschnitt).
    off: u64,
    len: u64,
}

/// Eine Adresse einer Gruppe.
#[derive(Debug, Clone, PartialEq)]
pub struct Eintrag {
    pub nummer: Hausnummer,
    pub lon: f64,
    pub lat: f64,
}

/// Wie gut ein Treffer zur gesuchten Hausnummer passt (bessere zuerst).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Guete {
    /// Genau die gesuchte Nummer („12“ für 12, „12a“ für 12a).
    Genau,
    /// Gleiche Zahl, anderer oder kein Zusatz („12a“ für 12, „12“ für 12a).
    GleicheZahl,
    /// In einem Bereich oder einer Liste enthalten („10-14“, „11;12“ für 12).
    Enthalten,
    /// Ausweichtreffer: nächstliegende vorhandene Nummer der Gruppe (nur,
    /// wenn keine Gruppe einen besseren Treffer hat). Unterschied der Zahlen.
    Naechste(u32),
}

/// Ein Suchtreffer.
#[derive(Debug, Clone, PartialEq)]
pub struct Treffer {
    /// Index in die übergebenen Gruppen.
    pub gruppe: usize,
    pub eintrag: Eintrag,
    pub guete: Guete,
}

/// Geöffnetes Adresspaket. Im Arbeitsspeicher liegen nur Kopf, Orte und der
/// Blockindex (erster Name je [`BLOCK`] Gruppen); Verzeichnisblöcke und
/// Adressdaten werden je Anfrage positionsbasiert gelesen.
pub struct Adressen {
    src: Source,
    head: [u64; H_FIELDS],
    kopf: Kopf,
    orte: Vec<String>,
    /// Erster vereinheitlichter Name je Block (aneinandergehängt) und Enden.
    bkeys: Vec<u8>,
    bkey_ends: Vec<u32>,
    /// Anfang jedes Blocks (relativ zum Blockabschnitt), dazu das Ende.
    boffs: Vec<u64>,
}

fn bad(w: &str) -> String {
    format!("Adresspaket unbrauchbar ({w})")
}

impl Adressen {
    /// Öffnet eine Datei und prüft Kennung, Länge, Abschnitte und Prüfsumme
    /// (liest die Datei dafür einmal ganz).
    pub fn oeffnen(pfad: &Path) -> Result<Self, String> {
        let f = File::open(pfad).map_err(|e| format!("{}: {e}", pfad.display()))?;
        Self::open(Source::File(f))
    }

    /// Adresspaket aus dem Speicher.
    pub fn aus_bytes(b: Vec<u8>) -> Result<Self, String> {
        Self::open(Source::Mem(b))
    }

    fn open(src: Source) -> Result<Self, String> {
        let len = src.len().map_err(|e| e.to_string())?;
        let data_start = (MAGIC.len() + H_LEN) as u64;
        if len < data_start {
            return Err(bad("zu kurz"));
        }
        let mut start = vec![0u8; data_start as usize];
        src.read_exact_at(&mut start, 0)
            .map_err(|_| bad("zu kurz"))?;
        if &start[..MAGIC.len()] != MAGIC {
            return Err(bad("Format"));
        }
        let mut head = [0u64; H_FIELDS];
        for (i, h) in head.iter_mut().enumerate() {
            let at = MAGIC.len() + i * 8;
            let mut b = [0u8; 8];
            b.copy_from_slice(&start[at..at + 8]);
            *h = u64::from_le_bytes(b);
        }
        if head[H_LEN_FIELD] != len {
            return Err(bad("Länge"));
        }
        for s in 0..5 {
            let (o, l) = (head[2 * s], head[2 * s + 1]);
            if o < data_start || o.checked_add(l).is_none_or(|e| e > len) {
                return Err(bad("Abschnitt"));
            }
        }
        let mut crc = flate2::Crc::new();
        let mut buf = vec![0u8; 1 << 18];
        for s in 0..5 {
            let (mut pos, end) = (head[2 * s], head[2 * s] + head[2 * s + 1]);
            while pos < end {
                let n = (end - pos).min(buf.len() as u64) as usize;
                src.read_exact_at(&mut buf[..n], pos)
                    .map_err(|_| bad("Lesefehler"))?;
                crc.update(&buf[..n]);
                pos += n as u64;
            }
        }
        if u64::from(head_crc(crc, &head)) != head[H_CRC] {
            return Err(bad("Prüfsumme"));
        }
        drop(buf);
        // Anzahlen gegen die Abschnittsgrößen prüfen.
        let (n_adr, n_grp, n_blk, n_orte) = (head[10], head[11], head[12], head[13]);
        if n_adr.checked_mul(MIN_ADRESSE).is_none_or(|v| v > head[9])
            || n_grp.checked_mul(MIN_GRUPPE).is_none_or(|v| v > head[7])
            || n_blk != n_grp.div_ceil(BLOCK as u64)
            || n_orte.checked_mul(2).is_none_or(|v| v > head[3])
            || head[1] > MAX_META
        {
            return Err(bad("Kopf"));
        }
        let read = |o: u64, l: u64| -> Result<Vec<u8>, String> {
            if l > MAX_READ {
                return Err(bad("zu groß"));
            }
            let mut v = vec![0u8; l as usize];
            src.read_exact_at(&mut v, o)
                .map_err(|_| bad("Lesefehler"))?;
            Ok(v)
        };
        let kopf = Kopf::parse(
            std::str::from_utf8(&read(head[0], head[1])?).map_err(|_| bad("Kopftext"))?,
        );
        // Orte.
        let ob = read(head[2], head[3])?;
        let mut c = Cur { b: &ob, pos: 0 };
        let mut orte: Vec<String> = Vec::with_capacity(n_orte as usize);
        // Frontkodiert auf Byte-Ebene: Der gemeinsame Anfang kann mitten in
        // einem UTF-8-Zeichen enden („Löhne“/„Lügde“), erst der ganze Name ist
        // gültiges UTF-8.
        let mut prev: Vec<u8> = Vec::new();
        for _ in 0..n_orte {
            let e = || bad("Orte");
            let k = c.upto(prev.len() as u64).ok_or_else(e)? as usize;
            let l = c.upto(MAX_NAME as u64).ok_or_else(e)?;
            prev.truncate(k);
            prev.extend_from_slice(c.bytes(l).ok_or_else(e)?);
            if prev.len() > MAX_NAME {
                return Err(e());
            }
            orte.push(std::str::from_utf8(&prev).map_err(|_| e())?.to_string());
        }
        if !c.done() {
            return Err(bad("Orte"));
        }
        drop(ob);
        // Blockindex.
        let ib = read(head[4], head[5])?;
        let mut c = Cur { b: &ib, pos: 0 };
        let mut bkeys = Vec::new();
        let mut bkey_ends = Vec::with_capacity(n_blk as usize);
        let mut boffs = Vec::with_capacity(n_blk as usize + 1);
        let mut off = 0u64;
        let mut last: &[u8] = b"";
        for _ in 0..n_blk {
            let e = || bad("Blockindex");
            let n = c.upto(MAX_NAME as u64).ok_or_else(e)?;
            let k = c.bytes(n).ok_or_else(e)?;
            if k < last {
                return Err(e());
            }
            last = k;
            bkeys.extend_from_slice(k);
            bkey_ends.push(bkeys.len() as u32);
            boffs.push(off);
            let l = c.v().filter(|&l| l >= 2).ok_or_else(e)?;
            off = off.checked_add(l).ok_or_else(e)?;
        }
        boffs.push(off);
        if !c.done() || off != head[7] {
            return Err(bad("Blockindex"));
        }
        bkeys.shrink_to_fit();
        Ok(Self {
            src,
            head,
            kopf,
            orte,
            bkeys,
            bkey_ends,
            boffs,
        })
    }

    /// Kopftext (Gebiet, Datenstand, Quelle, Lizenz).
    pub fn kopf(&self) -> &Kopf {
        &self.kopf
    }

    /// Zahl der Adressen.
    pub fn anzahl(&self) -> u64 {
        self.head[10]
    }

    /// Zahl der Gruppen.
    pub fn gruppen_anzahl(&self) -> u64 {
        self.head[11]
    }

    /// Ungefährer Arbeitsspeicher des geöffneten Pakets (Byte).
    pub fn speicher(&self) -> usize {
        self.bkeys.capacity()
            + self.bkey_ends.capacity() * 4
            + self.boffs.capacity() * 8
            + self.orte.iter().map(|s| s.capacity() + 24).sum::<usize>()
    }

    /// Erster vereinheitlichter Name jedes Verzeichnisblocks (für Prüf- und
    /// Messwerkzeuge).
    pub fn blockanfaenge(&self) -> impl Iterator<Item = &str> + '_ {
        (0..self.bkey_ends.len()).filter_map(|i| std::str::from_utf8(self.bkey(i)).ok())
    }

    fn bkey(&self, i: usize) -> &[u8] {
        let s = if i == 0 {
            0
        } else {
            self.bkey_ends[i - 1] as usize
        };
        &self.bkeys[s..self.bkey_ends[i] as usize]
    }

    /// Gruppen zum Straßennamen `name` (vereinheitlicht wie in der
    /// Straßensuche); mit `bereich` [West, Süd, Ost, Nord] nur die, deren
    /// Ausdehnung ihn schneidet.
    pub fn gruppen(&self, name: &str, bereich: Option<[f64; 4]>) -> Result<Vec<Gruppe>, String> {
        let key = canon(name, false);
        self.gruppen_canon(&key, bereich)
    }

    /// Wie [`Adressen::gruppen`], aber mit schon vereinheitlichtem Namen.
    pub fn gruppen_canon(
        &self,
        key: &str,
        bereich: Option<[f64; 4]>,
    ) -> Result<Vec<Gruppe>, String> {
        let n = self.bkey_ends.len();
        if key.is_empty() || n == 0 {
            return Ok(Vec::new());
        }
        let k = key.as_bytes();
        // Blöcke, deren erster Name < key ist: der letzte davon kann key noch
        // enthalten; dazu alle, deren erster Name == key ist.
        let lt = partition(n, |i| self.bkey(i) < k);
        let le = partition(n, |i| self.bkey(i) <= k);
        let (from, to) = (lt.saturating_sub(1), le);
        if from >= to {
            return Ok(Vec::new());
        }
        let (o, e) = (self.boffs[from], self.boffs[to]);
        let buf = self.read(self.head[6] + o, e - o)?;
        let mut out = Vec::new();
        let mut c = Cur { b: &buf, pos: 0 };
        for _ in from..to {
            self.block(&mut c, k, bereich, &mut out)
                .ok_or_else(|| bad("Verzeichnis"))?;
        }
        Ok(out)
    }

    /// Liest einen Block und sammelt die Gruppen mit Namen `k`.
    fn block(
        &self,
        c: &mut Cur,
        k: &[u8],
        bereich: Option<[f64; 4]>,
        out: &mut Vec<Gruppe>,
    ) -> Option<()> {
        let n = c.upto(BLOCK as u64).filter(|&n| n > 0)?;
        let mut doff = c.upto(self.head[9])?;
        let mut name: Vec<u8> = Vec::new();
        let mut strasse = String::new();
        let mut key = String::new();
        for _ in 0..n {
            let s = c.upto(name.len() as u64)? as usize;
            let l = c.upto(MAX_NAME as u64)?;
            if s != name.len() || l > 0 || strasse.is_empty() {
                name.truncate(s);
                name.extend_from_slice(c.bytes(l)?);
                if name.is_empty() || name.len() > MAX_NAME {
                    return None;
                }
                strasse = std::str::from_utf8(&name).ok()?.to_string();
                key = canon(&strasse, false);
            }
            let plz = c.text(MAX_PLZ)?;
            let ort = match c.upto(self.orte.len() as u64)? {
                0 => "",
                i => self.orte[i as usize - 1].as_str(),
            };
            let w = unzz(c.v()?);
            let s = unzz(c.v()?);
            let dw = c.upto(360 * SKALA as u64)? as i64;
            let dh = c.upto(180 * SKALA as u64)? as i64;
            let anzahl = c.upto(u64::from(u32::MAX))?;
            let len = c.v()?;
            if anzahl == 0 || anzahl.checked_mul(MIN_ADRESSE)? > len {
                return None;
            }
            let end = doff.checked_add(len).filter(|&e| e <= self.head[9])?;
            let aus = [
                w as f64 / SKALA,
                s as f64 / SKALA,
                (w + dw) as f64 / SKALA,
                (s + dh) as f64 / SKALA,
            ];
            if key.as_bytes() == k && bereich.is_none_or(|b| schneidet(&aus, &b)) {
                out.push(Gruppe {
                    name: strasse.clone(),
                    plz: plz.to_string(),
                    ort: ort.to_string(),
                    ausdehnung: aus,
                    anzahl: anzahl as u32,
                    off: doff,
                    len,
                });
            }
            doff = end;
        }
        Some(())
    }

    fn read(&self, o: u64, l: u64) -> Result<Vec<u8>, String> {
        if l > MAX_READ {
            return Err(bad("zu groß"));
        }
        let mut v = vec![0u8; l as usize];
        self.src
            .read_exact_at(&mut v, o)
            .map_err(|_| bad("Lesefehler"))?;
        Ok(v)
    }

    /// Alle Adressen einer Gruppe, nach Hausnummer sortiert.
    pub fn adressen(&self, g: &Gruppe) -> Result<Vec<Eintrag>, String> {
        if g.off.checked_add(g.len).is_none_or(|e| e > self.head[9]) {
            return Err(bad("Gruppe"));
        }
        let buf = self.read(self.head[8] + g.off, g.len)?;
        decode(&buf, g).ok_or_else(|| bad("Adressdaten"))
    }

    /// Sucht die Hausnummer `nummer` in `gruppen` (optional nur Adressen in
    /// `bereich`). Rangfolge: [`Guete::Genau`], [`Guete::GleicheZahl`],
    /// [`Guete::Enthalten`]; gibt es davon keinen Treffer, je Gruppe die
    /// nächstliegende Nummer als [`Guete::Naechste`].
    pub fn suchen(
        &self,
        gruppen: &[Gruppe],
        nummer: &str,
        bereich: Option<[f64; 4]>,
    ) -> Result<Vec<Treffer>, String> {
        let Some(q) = Hausnummer::lesen(nummer) else {
            return Ok(Vec::new());
        };
        let qv = q.vergleich();
        let qn = q.zahl();
        let qz = match &q {
            Hausnummer::Zusatz(_, z) => Some(z.as_str()),
            _ => None,
        };
        let mut out = Vec::new();
        let mut ausweich: Vec<(u64, Treffer)> = Vec::new();
        for (gi, g) in gruppen.iter().enumerate() {
            let mut best: Option<(u64, Eintrag, u32)> = None;
            for e in self.adressen(g)? {
                if bereich.is_some_and(|b| !drin(&b, e.lon, e.lat)) {
                    continue;
                }
                let guete = if e.nummer.vergleich() == qv {
                    Some(Guete::Genau)
                } else if let Some(n) = qn {
                    match &e.nummer {
                        Hausnummer::Zahl(m) | Hausnummer::Zusatz(m, _) if *m == n => {
                            Some(Guete::GleicheZahl)
                        }
                        Hausnummer::Text(t) if enthaelt(t, n, qz) => Some(Guete::Enthalten),
                        _ => None,
                    }
                } else {
                    None
                };
                if let Some(guete) = guete {
                    out.push(Treffer {
                        gruppe: gi,
                        eintrag: e,
                        guete,
                    });
                    continue;
                }
                // Ausweich: kleinster Abstand, gleiche Straßenseite (Parität)
                // bevorzugt, bei Gleichstand die kleinere Nummer.
                if let (Some(n), Hausnummer::Zahl(m) | Hausnummer::Zusatz(m, _)) = (qn, &e.nummer) {
                    let d = m.abs_diff(n);
                    let p = u64::from(m % 2 != n % 2);
                    let key = ((u64::from(d) + p) << 33) | (p << 32) | u64::from(*m);
                    if best.as_ref().is_none_or(|b| key < b.0) {
                        best = Some((key, e, d));
                    }
                }
            }
            if let Some((key, e, d)) = best {
                ausweich.push((
                    key,
                    Treffer {
                        gruppe: gi,
                        eintrag: e,
                        guete: Guete::Naechste(d),
                    },
                ));
            }
        }
        if out.is_empty() {
            ausweich.sort_by_key(|(k, t)| (*k, t.gruppe));
            out = ausweich.into_iter().map(|(_, t)| t).collect();
        }
        out.sort_by(|a, b| a.guete.cmp(&b.guete).then(a.gruppe.cmp(&b.gruppe)));
        Ok(out)
    }
}

fn partition(n: usize, pred: impl Fn(usize) -> bool) -> usize {
    let (mut lo, mut hi) = (0, n);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if pred(mid) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

fn decode(buf: &[u8], g: &Gruppe) -> Option<Vec<Eintrag>> {
    let mut c = Cur { b: buf, pos: 0 };
    let mut out = Vec::with_capacity(g.anzahl as usize);
    let mut pn = 0i64;
    let mut px = (g.ausdehnung[0] * SKALA).round() as i64;
    let mut py = (g.ausdehnung[1] * SKALA).round() as i64;
    for _ in 0..g.anzahl {
        let h = c.v()?;
        let nummer = match h & 3 {
            0 | 1 => {
                let n = pn.checked_add(unzz(h >> 2))?;
                let n = u32::try_from(n).ok().filter(|&n| n <= MAX_ZAHL)?;
                pn = i64::from(n);
                if h & 3 == 0 {
                    Hausnummer::Zahl(n)
                } else {
                    Hausnummer::Zusatz(n, c.text(4 * MAX_ZUSATZ)?.to_string())
                }
            }
            2 => {
                let l = h >> 2;
                if l > MAX_TEXT as u64 {
                    return None;
                }
                Hausnummer::Text(std::str::from_utf8(c.bytes(l)?).ok()?.to_string())
            }
            _ => return None,
        };
        px = px.checked_add(unzz(c.v()?))?;
        py = py.checked_add(unzz(c.v()?))?;
        if px.abs() > 180 * SKALA as i64 || py.abs() > 90 * SKALA as i64 {
            return None;
        }
        out.push(Eintrag {
            nummer,
            lon: px as f64 / SKALA,
            lat: py as f64 / SKALA,
        });
    }
    c.done().then_some(out)
}

fn schneidet(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

fn drin(b: &[f64; 4], lon: f64, lat: f64) -> bool {
    b[0] <= lon && lon <= b[2] && b[1] <= lat && lat <= b[3]
}

/// Erweitert eine Ausdehnung [West, Süd, Ost, Nord] um `m` Meter nach allen
/// Seiten (für die Zuordnung zur gefundenen Straße: ~100 m).
pub fn erweitert(b: [f64; 4], m: f64) -> [f64; 4] {
    let dy = m / 111_320.0;
    let lat = ((b[1] + b[3]) / 2.0).to_radians();
    let dx = m / (111_320.0 * lat.cos().max(0.01));
    [b[0] - dx, b[1] - dy, b[2] + dx, b[3] + dy]
}

#[cfg(test)]
mod tests;
