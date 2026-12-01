//! funkloch-adressen – baut ein Adresspaket (`FUNKLOCH-ADRESSEN-1`) für die
//! Hausnummernsuche von Funkloch Karte aus einem OpenStreetMap-Auszug.
//!
//! ```text
//! funkloch-adressen bauen bremen-latest.osm.pbf bremen.adressen
//! funkloch-adressen pruefen bremen.adressen --anzahl 1000
//! ```
//!
//! Ablauf von `bauen` (zwei Durchgänge über die PBF-Datei, parallel je Block):
//! 1. Punkte, Wege und Relationen mit `addr:housenumber` sammeln, Straße aus
//!    `addr:street`, sonst `addr:place`, sonst später aus einer
//!    `associatedStreet`-Relation; von Wegen höchstens [`MAX_KNOTEN`]
//!    gleichmäßig verteilte Knotennummern behalten.
//! 2. Die Positionen genau dieser Knoten lesen (sortierte Liste, Binärsuche)
//!    und je Weg den Mittelwert bilden.
//! 3. Alles an [`adressen::Sammler`] geben; [`adressen::schreiben`] dünnt
//!    Dubletten aus und schreibt die Datei (gleiche Eingabe → gleiche Datei).
//!
//! Der Bericht (gezählt, verworfen und warum) geht nach stderr.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use clap::{Parser, Subcommand};
use funkloch_karte::adressen::{self, Ablehnung, Adresse, Adressen, Kopf, Quelle, Sammler};
use osmpbf::{BlobDecode, BlobReader, Element, ElementReader, RelMemberType};

/// Höchstens so viele Knoten eines Weges gehen in seinen Mittelpunkt ein.
const MAX_KNOTEN: usize = 8;

#[derive(Parser)]
#[command(
    name = "funkloch-adressen",
    about = "Adresspakete für Funkloch Karte bauen und prüfen"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Adresspaket aus einem OSM-Auszug (.osm.pbf) bauen.
    Bauen {
        /// OSM-Auszug (.osm.pbf).
        eingabe: PathBuf,
        /// Zieldatei (.adressen).
        ausgabe: PathBuf,
        /// Gebietsname im Kopf (Standard: Dateiname ohne „-latest.osm.pbf“).
        #[arg(long)]
        gebiet: Option<String>,
        /// Datenstand im Kopf (Standard: Zeitstempel aus dem PBF-Kopf).
        #[arg(long)]
        stand: Option<String>,
    },
    /// Adresspaket öffnen und zufällige Abfragen messen.
    Pruefen {
        datei: PathBuf,
        /// Zahl der Abfragen.
        #[arg(long, default_value_t = 1000)]
        anzahl: usize,
        /// Statt zufälliger Abfragen: diese Adresse suchen, z. B.
        /// `--suche "Detmolder Straße" 12`.
        #[arg(long, num_args = 2, value_names = ["STRASSE", "NUMMER"])]
        suche: Option<Vec<String>>,
    },
}

fn main() {
    let cli = Cli::parse();
    let r = match cli.cmd {
        Cmd::Bauen {
            eingabe,
            ausgabe,
            gebiet,
            stand,
        } => bauen(&eingabe, &ausgabe, gebiet, stand),
        Cmd::Pruefen {
            datei,
            anzahl,
            suche,
        } => pruefen(&datei, anzahl, suche.as_deref()),
    };
    if let Err(e) = r {
        eprintln!("funkloch-adressen: {e}");
        std::process::exit(1);
    }
}

// ---------------------------------------------------------------------------
// Sammeln

/// Trennzeichen der Felder in [`Kand::text`].
const TRENN: char = '\x1f';

/// Eine Adresse aus Durchgang 1, knapp gehalten (Deutschland: ~20 Mio.).
struct Kand {
    kind: u8, // 0 Punkt, 1 Weg
    /// Straße aus `addr:place`.
    aus_place: bool,
    /// Straße bekannt (sonst über associatedStreet suchen).
    hat_strasse: bool,
    id: i64,
    /// Punkt in 1e-7 Grad (Wege: nach Durchgang 2).
    pos: Option<(i32, i32)>,
    /// Straße, Hausnummer, PLZ, Ort, getrennt durch [`TRENN`] (eine Allokation).
    text: Box<str>,
    /// Ausgewählte Knoten (nur Wege).
    refs: Box<[i64]>,
}

impl Kand {
    /// Straße, Hausnummer, PLZ, Ort.
    fn felder(&self) -> [&str; 4] {
        let mut it = self.text.split(TRENN);
        std::array::from_fn(|_| it.next().unwrap_or(""))
    }
}

fn feld(s: &str) -> String {
    s.replace(TRENN, " ")
}

/// Teilergebnis eines Blocks (wird zusammengeführt).
#[derive(Default)]
struct Teil {
    kand: Vec<Kand>,
    /// associatedStreet: (Art, Id) → Straßenname.
    assoc: Vec<((u8, i64), String)>,
    assoc_ohne_name: u64,
    relationen: u64,
    interpolation: u64,
    ohne_strasse_mit_nummer: u64,
}

impl Teil {
    fn plus(mut self, o: Teil) -> Teil {
        if self.kand.len() < o.kand.len() {
            return o.plus(self);
        }
        self.kand.extend(o.kand);
        self.assoc.extend(o.assoc);
        self.assoc_ohne_name += o.assoc_ohne_name;
        self.relationen += o.relationen;
        self.interpolation += o.interpolation;
        self.ohne_strasse_mit_nummer += o.ohne_strasse_mit_nummer;
        self
    }
}

/// Höchstens `MAX_KNOTEN` gleichmäßig verteilte Knoten; ein geschlossener Umriss
/// zählt seinen ersten Knoten nur einmal.
fn auswahl(refs: &[i64]) -> Box<[i64]> {
    let mut r = refs;
    if r.len() > 1 && r.first() == r.last() {
        r = &r[..r.len() - 1];
    }
    if r.len() <= MAX_KNOTEN {
        return r.into();
    }
    (0..MAX_KNOTEN)
        .map(|i| r[i * r.len() / MAX_KNOTEN])
        .collect()
}

fn tag<'a>(tags: &[(&'a str, &'a str)], k: &str) -> Option<&'a str> {
    tags.iter()
        .find(|(a, _)| *a == k)
        .map(|(_, v)| *v)
        .map(str::trim)
        .filter(|v| !v.is_empty())
}

fn kand(
    kind: u8,
    id: i64,
    tags: &[(&str, &str)],
    pos: Option<(i32, i32)>,
    refs: Box<[i64]>,
) -> Option<Kand> {
    let nummer = tag(tags, "addr:housenumber")?;
    let (strasse, aus_place) = match (tag(tags, "addr:street"), tag(tags, "addr:place")) {
        (Some(s), _) => (Some(s), false),
        (None, Some(p)) => (Some(p), true),
        _ => (None, false),
    };
    let text = [
        strasse.unwrap_or(""),
        nummer,
        tag(tags, "addr:postcode").unwrap_or(""),
        tag(tags, "addr:city").unwrap_or(""),
    ]
    .map(feld)
    .join(&TRENN.to_string());
    Some(Kand {
        kind,
        aus_place,
        hat_strasse: strasse.is_some(),
        id,
        pos,
        text: text.into(),
        refs,
    })
}

fn durchgang1(el: Element) -> Teil {
    let mut t = Teil::default();
    match el {
        Element::Node(n) => {
            let tags: Vec<_> = n.tags().collect();
            if let Some(k) = kand(
                0,
                n.id(),
                &tags,
                Some((n.decimicro_lon(), n.decimicro_lat())),
                Box::new([]),
            ) {
                t.kand.push(k);
            }
        }
        Element::DenseNode(n) => {
            // Die meisten Knoten haben keine Merkmale: erst prüfen, dann sammeln.
            if n.tags().any(|(k, _)| k == "addr:housenumber") {
                let tags: Vec<_> = n.tags().collect();
                if let Some(k) = kand(
                    0,
                    n.id(),
                    &tags,
                    Some((n.decimicro_lon(), n.decimicro_lat())),
                    Box::new([]),
                ) {
                    t.kand.push(k);
                }
            }
        }
        Element::Way(w) => {
            let tags: Vec<_> = w.tags().collect();
            if tag(&tags, "addr:interpolation").is_some() {
                t.interpolation += 1;
            }
            if tag(&tags, "addr:housenumber").is_some() {
                let refs = auswahl(w.raw_refs());
                if let Some(k) = kand(1, w.id(), &tags, None, refs) {
                    t.kand.push(k);
                }
            }
        }
        Element::Relation(r) => {
            let tags: Vec<_> = r.tags().collect();
            if tag(&tags, "addr:housenumber").is_some() {
                // Position bräuchte die Umrisse der Mitgliedswege: noch nicht.
                t.relationen += 1;
            }
            if tag(&tags, "type") == Some("associatedStreet") {
                match tag(&tags, "name") {
                    Some(name) => {
                        for m in r.members() {
                            let role = m.role().unwrap_or("");
                            if !matches!(role, "house" | "address" | "addr" | "") {
                                continue;
                            }
                            let kind = match m.member_type {
                                RelMemberType::Node => 0,
                                RelMemberType::Way => 1,
                                RelMemberType::Relation => continue,
                            };
                            t.assoc.push(((kind, m.member_id), name.to_string()));
                        }
                    }
                    None => t.assoc_ohne_name += 1,
                }
            }
        }
    }
    t
}

/// Zähler für den Bericht (geordnet ausgegeben).
#[derive(Default)]
struct Bericht(BTreeMap<&'static str, u64>);

impl Bericht {
    fn add(&mut self, k: &'static str, n: u64) {
        *self.0.entry(k).or_default() += n;
    }
}

fn sammeln(pfad: &Path, b: &mut Bericht) -> Result<Sammler, String> {
    let t0 = Instant::now();
    let r = ElementReader::from_path(pfad).map_err(|e| format!("{}: {e}", pfad.display()))?;
    let teil = r
        .par_map_reduce(durchgang1, Teil::default, Teil::plus)
        .map_err(|e| format!("{}: {e}", pfad.display()))?;
    let Teil {
        mut kand,
        assoc,
        assoc_ohne_name,
        relationen,
        interpolation,
        ..
    } = teil;
    eprintln!(
        "funkloch-adressen: Durchgang 1 ({:.1} s): {} Adressen an Punkten und Wegen",
        t0.elapsed().as_secs_f64(),
        kand.len()
    );
    b.add(
        "gelesen: Punkte mit Hausnummer",
        kand.iter().filter(|k| k.kind == 0).count() as u64,
    );
    b.add(
        "gelesen: Wege mit Hausnummer",
        kand.iter().filter(|k| k.kind == 1).count() as u64,
    );
    b.add(
        "verworfen: Relation mit Hausnummer (Position noch nicht unterstützt)",
        relationen,
    );
    b.add("übergangen: addr:interpolation-Linien", interpolation);
    b.add("übergangen: associatedStreet ohne name", assoc_ohne_name);

    // associatedStreet nur für Adressen ohne eigene Straße.
    if kand.iter().any(|k| !k.hat_strasse) {
        let mut m: HashMap<(u8, i64), String> = HashMap::new();
        for (k, v) in assoc {
            // Mehrere Relationen: der kleinste Name gewinnt (unabhängig von der Reihenfolge).
            let e = m.entry(k).or_insert_with(|| v.clone());
            if v < *e {
                *e = v;
            }
        }
        for k in kand.iter_mut().filter(|k| !k.hat_strasse) {
            if let Some(s) = m.get(&(k.kind, k.id)) {
                k.text = format!("{}{}", feld(s), k.text).into();
                k.hat_strasse = true;
                b.add("Straße aus associatedStreet", 1);
            }
        }
    }
    let vorher = kand.len();
    kand.retain(|k| k.hat_strasse);
    kand.shrink_to_fit();
    b.add(
        "verworfen: ohne addr:street, addr:place und associatedStreet",
        (vorher - kand.len()) as u64,
    );
    b.add(
        "Straße aus addr:place",
        kand.iter().filter(|k| k.aus_place).count() as u64,
    );

    // Durchgang 2: Knotenpositionen der Wege.
    let t1 = Instant::now();
    let mut need: Vec<i64> = kand.iter().flat_map(|k| k.refs.iter().copied()).collect();
    need.sort_unstable();
    need.dedup();
    need.shrink_to_fit();
    let r = ElementReader::from_path(pfad).map_err(|e| format!("{}: {e}", pfad.display()))?;
    let found: Vec<(u32, i32, i32)> = r
        .par_map_reduce(
            |el| match el {
                Element::DenseNode(n) => hit(&need, n.id(), n.decimicro_lon(), n.decimicro_lat()),
                Element::Node(n) => hit(&need, n.id(), n.decimicro_lon(), n.decimicro_lat()),
                _ => Vec::new(),
            },
            Vec::new,
            |mut a, b| {
                if a.len() < b.len() {
                    return [b, a].concat();
                }
                a.extend(b);
                a
            },
        )
        .map_err(|e| format!("{}: {e}", pfad.display()))?;
    let mut pos = vec![(i32::MIN, i32::MIN); need.len()];
    for (i, x, y) in found {
        pos[i as usize] = (x, y);
    }
    let mut ohne = 0u64;
    for k in kand.iter_mut().filter(|k| k.kind == 1) {
        let (mut sx, mut sy, mut n) = (0i64, 0i64, 0i64);
        for r in &k.refs {
            if let Ok(i) = need.binary_search(r) {
                let (x, y) = pos[i];
                if x != i32::MIN {
                    sx += i64::from(x);
                    sy += i64::from(y);
                    n += 1;
                }
            }
        }
        if n > 0 {
            k.pos = Some(((sx / n) as i32, (sy / n) as i32));
        } else {
            ohne += 1;
        }
        k.refs = Box::new([]);
    }
    drop((need, pos));
    b.add("verworfen: Weg ohne Knoten im Auszug", ohne);
    eprintln!(
        "funkloch-adressen: Durchgang 2 ({:.1} s): Positionen der Wege",
        t1.elapsed().as_secs_f64()
    );

    let mut s = Sammler::new();
    for k in &kand {
        let Some((x, y)) = k.pos else {
            continue;
        };
        let [strasse, nummer, plz, ort] = k.felder();
        let a = Adresse {
            strasse,
            nummer,
            plz,
            ort,
            lon: f64::from(x) / 1e7,
            lat: f64::from(y) / 1e7,
            quelle: if k.kind == 0 {
                Quelle::Punkt
            } else {
                Quelle::Weg
            },
        };
        if let Err(e) = s.hinzufuegen(&a) {
            b.add(
                match e {
                    Ablehnung::Strasse => "verworfen: Straßenname unbrauchbar",
                    Ablehnung::Nummer => "verworfen: Hausnummer leer oder länger als 40 Byte",
                    Ablehnung::PlzOrt => "verworfen: PLZ oder Ort zu lang",
                    Ablehnung::Position => "verworfen: Position unbrauchbar",
                    Ablehnung::Voll => "verworfen: zu viele Adressen",
                },
                1,
            );
        }
    }
    Ok(s)
}

fn hit(need: &[i64], id: i64, x: i32, y: i32) -> Vec<(u32, i32, i32)> {
    match need.binary_search(&id) {
        Ok(i) => vec![(i as u32, x, y)],
        Err(_) => Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Kopf

/// Zeitstempel aus dem PBF-Kopf (`osmosis_replication_timestamp`) als ISO 8601.
fn pbf_stand(pfad: &Path) -> Option<String> {
    let mut r = BlobReader::from_path(pfad).ok()?;
    let blob = r.next()?.ok()?;
    match blob.decode().ok()? {
        BlobDecode::OsmHeader(h) => h.osmosis_replication_timestamp().map(iso),
        _ => None,
    }
}

/// Sekunden seit 1970 → `JJJJ-MM-TTThh:mm:ssZ` (UTC).
fn iso(t: i64) -> String {
    let (days, secs) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    // Howard Hinnant, „civil_from_days“.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

/// „bremen-latest.osm.pbf“ → „bremen“.
fn gebiet_aus(pfad: &Path) -> String {
    let n = pfad
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("gebiet");
    let n = n
        .strip_suffix(".osm.pbf")
        .or_else(|| n.strip_suffix(".pbf"))
        .unwrap_or(n);
    n.strip_suffix("-latest").unwrap_or(n).to_string()
}

// ---------------------------------------------------------------------------
// Befehle

fn bauen(
    eingabe: &Path,
    ausgabe: &Path,
    gebiet: Option<String>,
    stand: Option<String>,
) -> Result<(), String> {
    let t0 = Instant::now();
    let mut b = Bericht::default();
    let sammler = sammeln(eingabe, &mut b)?;
    let kopf = Kopf {
        gebiet: gebiet.unwrap_or_else(|| gebiet_aus(eingabe)),
        stand: stand.or_else(|| pbf_stand(eingabe)).unwrap_or_default(),
        quelle: format!(
            "OpenStreetMap-Auszug {}",
            eingabe.file_name().and_then(|n| n.to_str()).unwrap_or("")
        ),
        lizenz: adressen::LIZENZ_OSM.to_string(),
        werkzeug: format!("funkloch-adressen {}", env!("CARGO_PKG_VERSION")),
    };
    b.add("an den Schreiber übergeben", sammler.len() as u64);
    let tmp = ausgabe.with_extension("adressen.tmp");
    let f = File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let mut w = BufWriter::new(f);
    let g = adressen::schreiben(&mut w, &kopf, sammler)
        .map_err(|e| format!("{}: {e}", tmp.display()))?;
    w.flush().map_err(|e| e.to_string())?;
    drop(w);
    std::fs::rename(&tmp, ausgabe).map_err(|e| format!("{}: {e}", ausgabe.display()))?;
    b.add(
        "verworfen: Dublette (gleiche Straße, PLZ, Nummer, < 300 m)",
        g.dubletten,
    );
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "funkloch-adressen: Bericht für {}", eingabe.display());
    for (k, v) in &b.0 {
        let _ = writeln!(err, "  {k}: {v}");
    }
    let _ = writeln!(
        err,
        "  geschrieben: {} Adressen in {} Gruppen ({} Straßennamen), {} Rohtext-Nummern\n  Datei: {} ({} Byte, {:.2} Byte je Adresse), Stand {}, {:.1} s",
        g.adressen,
        g.gruppen,
        g.namen,
        g.rohtexte,
        ausgabe.display(),
        g.bytes,
        g.bytes as f64 / g.adressen.max(1) as f64,
        kopf.stand,
        t0.elapsed().as_secs_f64()
    );
    Ok(())
}

fn pruefen(datei: &Path, anzahl: usize, suche: Option<&[String]>) -> Result<(), String> {
    let t0 = Instant::now();
    let a = Adressen::oeffnen(datei)?;
    let t_open = t0.elapsed();
    let k = a.kopf();
    println!(
        "{}: {} Adressen, {} Gruppen; Gebiet {}, Stand {}, Lizenz {}",
        datei.display(),
        a.anzahl(),
        a.gruppen_anzahl(),
        k.gebiet,
        k.stand,
        k.lizenz
    );
    println!(
        "Öffnen (mit Prüfsumme): {:.1} ms, Arbeitsspeicher des Lesers ~{} KB",
        t_open.as_secs_f64() * 1e3,
        a.speicher() / 1024
    );
    if let Some([strasse, nummer]) = suche {
        let g = a.gruppen(strasse, None)?;
        for (i, g) in g.iter().enumerate() {
            println!(
                "Gruppe {i}: {} – {} {} – {} Adressen, Ausdehnung {:?}",
                g.name, g.plz, g.ort, g.anzahl, g.ausdehnung
            );
        }
        for t in a.suchen(&g, nummer, None)? {
            println!(
                "  {:?}: {} {} (Gruppe {}) bei {:.5}, {:.5}",
                t.guete, g[t.gruppe].name, t.eintrag.nummer, t.gruppe, t.eintrag.lat, t.eintrag.lon
            );
        }
        return Ok(());
    }
    let namen: Vec<String> = a.blockanfaenge().map(str::to_string).collect();
    if namen.is_empty() {
        return Ok(());
    }
    // Pseudozufällig, aber wiederholbar.
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let (mut gruppen, mut treffer, mut genau, mut leer) = (0usize, 0usize, 0usize, 0usize);
    let t1 = Instant::now();
    for _ in 0..anzahl {
        let n = &namen[(next() % namen.len() as u64) as usize];
        let nr = (next() % 60 + 1).to_string();
        let g = a.gruppen_canon(n, None)?;
        gruppen += g.len();
        let t = a.suchen(&g, &nr, None)?;
        if t.is_empty() {
            leer += 1;
        }
        treffer += t.len();
        genau += t
            .iter()
            .filter(|t| t.guete == adressen::Guete::Genau)
            .count();
    }
    let dt = t1.elapsed();
    println!(
        "{anzahl} Abfragen (Gruppen zum Namen + Hausnummer 1–60): {:.1} ms gesamt, {:.1} µs je Abfrage; {gruppen} Gruppen, {treffer} Treffer ({genau} genau), {leer} ohne Treffer",
        dt.as_secs_f64() * 1e3,
        dt.as_secs_f64() * 1e6 / anzahl.max(1) as f64
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knoten_auswahl() {
        assert_eq!(&*auswahl(&[1, 2, 3, 1]), [1, 2, 3]);
        assert_eq!(&*auswahl(&[1, 2]), [1, 2]);
        assert_eq!(&*auswahl(&[5]), [5]);
        let v: Vec<i64> = (0..17).collect();
        let mut w = v.clone();
        w.push(0);
        assert_eq!(&*auswahl(&w), [0, 2, 4, 6, 8, 10, 12, 14]);
        assert_eq!(auswahl(&v).len(), MAX_KNOTEN);
    }

    #[test]
    fn zeitstempel() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(1_764_547_200), "2025-12-01T00:00:00Z");
        assert_eq!(iso(951_782_400 + 3661), "2000-02-29T01:01:01Z");
    }

    #[test]
    fn gebietsname() {
        assert_eq!(gebiet_aus(Path::new("/x/bremen-latest.osm.pbf")), "bremen");
        assert_eq!(
            gebiet_aus(Path::new("detmold-regbez-latest.osm.pbf")),
            "detmold-regbez"
        );
        assert_eq!(gebiet_aus(Path::new("a.pbf")), "a");
    }

    #[test]
    fn merkmale() {
        let tags = [
            ("addr:housenumber", " 12 "),
            ("addr:place", "Anleger"),
            ("addr:postcode", ""),
        ];
        let k = kand(0, 1, &tags, Some((0, 0)), Box::new([])).unwrap();
        assert!(k.hat_strasse && k.aus_place);
        assert_eq!(k.felder(), ["Anleger", "12", "", ""]);
        assert!(kand(0, 1, &[("addr:street", "X")], None, Box::new([])).is_none());
        let k = kand(
            1,
            1,
            &[("addr:housenumber", "1"), ("addr:city", "A\x1fB")],
            None,
            Box::new([]),
        )
        .unwrap();
        assert!(!k.hat_strasse);
        assert_eq!(k.felder(), ["", "1", "", "A B"]);
    }
}
