//! Koordinaten umrechnen und lesen: Dezimalgrad, Grad-Minuten-Sekunden,
//! UTM und MGRS (UTMREF), alles auf dem Ellipsoid WGS84.
//!
//! **Transversale Mercator-Projektion** nach den Krüger-Reihen in der Form von
//! C. F. F. Karney, „Transverse Mercator with an accuracy of a few nanometers“,
//! J. Geodesy 85 (2011) 475–485, doi:10.1007/s00190-011-0445-3, Gl. (7)–(11)
//! (konforme Breite), (35) (Koeffizienten α, vorwärts) und (36) (β, rückwärts),
//! hier bis zur sechsten Ordnung in n (wie GeographicLib `TransverseMercator`).
//! Fehler innerhalb einer UTM-Zone (±3,5° um den Mittelmeridian) weit unter 1 mm.
//!
//! **UTM:** Zonen 1–60 zu 6°, Maßstab k₀ = 0,9996, Ostwert +500 000 m,
//! Südhalbkugel Nordwert +10 000 000 m (NGA, „The Universal Grids“, DMA TM 8358.2).
//! Ausnahmen umgesetzt: Zone 32V reicht von 3° bis 12° Ost (Norwegen), auf
//! Spitzbergen (Band X, 72–84° N) gibt es nur die Zonen 31, 33, 35 und 37.
//! Polargebiete (südlich 80° S, nördlich 84° N) nutzen UPS – das ist hier
//! **nicht** umgesetzt; Umrechnung dort liefert [`Fehler::Polargebiet`].
//!
//! **MGRS:** 100-km-Quadrate nach dem „AA“-Schema für WGS84 (DMA TM 8358.1,
//! Kap. 3): Spaltenbuchstaben A–Z ohne I/O in drei Sätzen zu acht je nach
//! Zone, Zeilenbuchstaben A–V ohne I/O (20 Stück, 2000 km), in geraden Zonen
//! um fünf Buchstaben verschoben. Ziffern werden abgeschnitten, nicht gerundet
//! (die Angabe bezeichnet die linke untere Ecke des Rasterfelds).

use std::fmt;

/// Große Halbachse WGS84 in Metern.
const A: f64 = 6_378_137.0;
/// Abplattung WGS84.
const F: f64 = 1.0 / 298.257_223_563;
/// Maßstab am Mittelmeridian (UTM).
const K0: f64 = 0.9996;
const FALSCH_OST: f64 = 500_000.0;
const FALSCH_NORD_SUED: f64 = 10_000_000.0;
/// Breitenbänder von 80° S bis 84° N (je 8°, X 12°).
const BAENDER: &[u8; 20] = b"CDEFGHJKLMNPQRSTUVWX";

/// Warum eine Umrechnung nicht geht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fehler {
    /// Breite/Länge außerhalb ±90°/±180° oder keine Zahl.
    Ungueltig,
    /// Südlich 80° S oder nördlich 84° N: dort gilt UPS, nicht UTM.
    Polargebiet,
}

impl fmt::Display for Fehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Fehler::Ungueltig => "ungültige Koordinate",
            Fehler::Polargebiet => "Polargebiet: UTM/MGRS gilt nur von 80° S bis 84° N",
        })
    }
}

/// Eine UTM-Koordinate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Utm {
    /// Zone 1–60.
    pub zone: u8,
    /// Breitenband (C–X ohne I/O).
    pub band: char,
    /// Nordhalbkugel?
    pub nord: bool,
    /// Ostwert in Metern.
    pub ost: f64,
    /// Nordwert in Metern.
    pub nord_wert: f64,
}

/// Abgeleitete Größen des Ellipsoids.
struct Ellipsoid {
    /// Exzentrizität e.
    e: f64,
    /// Rektifizierender Radius A (Karney Gl. 14) mal k₀.
    ka: f64,
    alpha: [f64; 6],
    beta: [f64; 6],
}

fn ellipsoid() -> Ellipsoid {
    let n = F / (2.0 - F);
    let n2 = n * n;
    let n3 = n2 * n;
    let n4 = n3 * n;
    let n5 = n4 * n;
    let n6 = n5 * n;
    let e = (F * (2.0 - F)).sqrt();
    // Karney (2011) Gl. (14): A = a/(1+n) · (1 + n²/4 + n⁴/64 + n⁶/256 + …)
    let a_rekt = A / (1.0 + n) * (1.0 + n2 / 4.0 + n4 / 64.0 + n6 / 256.0);
    // Karney (2011) Gl. (35)
    let alpha = [
        n / 2.0 - 2.0 / 3.0 * n2 + 5.0 / 16.0 * n3 + 41.0 / 180.0 * n4 - 127.0 / 288.0 * n5
            + 7891.0 / 37800.0 * n6,
        13.0 / 48.0 * n2 - 3.0 / 5.0 * n3 + 557.0 / 1440.0 * n4 + 281.0 / 630.0 * n5
            - 1_983_433.0 / 1_935_360.0 * n6,
        61.0 / 240.0 * n3 - 103.0 / 140.0 * n4
            + 15061.0 / 26880.0 * n5
            + 167_603.0 / 181_440.0 * n6,
        49561.0 / 161_280.0 * n4 - 179.0 / 168.0 * n5 + 6_601_661.0 / 7_257_600.0 * n6,
        34729.0 / 80640.0 * n5 - 3_418_889.0 / 1_995_840.0 * n6,
        212_378_941.0 / 319_334_400.0 * n6,
    ];
    // Karney (2011) Gl. (36)
    let beta = [
        n / 2.0 - 2.0 / 3.0 * n2 + 37.0 / 96.0 * n3 - 1.0 / 360.0 * n4 - 81.0 / 512.0 * n5
            + 96199.0 / 604_800.0 * n6,
        1.0 / 48.0 * n2 + 1.0 / 15.0 * n3 - 437.0 / 1440.0 * n4 + 46.0 / 105.0 * n5
            - 1_118_711.0 / 3_870_720.0 * n6,
        17.0 / 480.0 * n3 - 37.0 / 840.0 * n4 - 209.0 / 4480.0 * n5 + 5569.0 / 90720.0 * n6,
        4397.0 / 161_280.0 * n4 - 11.0 / 504.0 * n5 - 830_251.0 / 7_257_600.0 * n6,
        4583.0 / 161_280.0 * n5 - 108_847.0 / 3_991_680.0 * n6,
        20_648_693.0 / 638_668_800.0 * n6,
    ];
    Ellipsoid {
        e,
        ka: K0 * a_rekt,
        alpha,
        beta,
    }
}

/// Transversale Mercator-Projektion (k₀ = 0,9996, ohne falschen Ost-/Nordwert):
/// Breite φ und Längenabstand λ zum Mittelmeridian in Grad → (x, y) in Metern.
pub fn tm_vorwaerts(lat: f64, dlon: f64) -> (f64, f64) {
    let el = ellipsoid();
    let phi = lat.to_radians();
    let lam = dlon.to_radians();
    // Konforme Breite als τ′ = tan χ (Karney Gl. 7–9).
    let tau = phi.tan();
    let sigma = (el.e * (el.e * phi.sin()).atanh()).sinh();
    let tau_k = if lat.abs() == 90.0 {
        tau
    } else {
        tau * (1.0 + sigma * sigma).sqrt() - sigma * (1.0 + tau * tau).sqrt()
    };
    // Gauß-Schreiber-Koordinaten auf der Kugel (Gl. 10)
    let xi_k = tau_k.atan2(lam.cos());
    let eta_k = (lam.sin() / (tau_k * tau_k + lam.cos() * lam.cos()).sqrt()).asinh();
    // Krüger-Reihe (Gl. 11)
    let (mut xi, mut eta) = (xi_k, eta_k);
    for (j, a) in el.alpha.iter().enumerate() {
        let k = 2.0 * (j + 1) as f64;
        xi += a * (k * xi_k).sin() * (k * eta_k).cosh();
        eta += a * (k * xi_k).cos() * (k * eta_k).sinh();
    }
    (el.ka * eta, el.ka * xi)
}

/// Umkehrung von [`tm_vorwaerts`]: (x, y) in Metern → (Breite, Längenabstand) in Grad.
pub fn tm_rueckwaerts(x: f64, y: f64) -> (f64, f64) {
    let el = ellipsoid();
    let xi = y / el.ka;
    let eta = x / el.ka;
    let (mut xi_k, mut eta_k) = (xi, eta);
    for (j, b) in el.beta.iter().enumerate() {
        let k = 2.0 * (j + 1) as f64;
        xi_k -= b * (k * xi).sin() * (k * eta).cosh();
        eta_k -= b * (k * xi).cos() * (k * eta).sinh();
    }
    let tau_k = xi_k.sin() / (eta_k.sinh().powi(2) + xi_k.cos().powi(2)).sqrt();
    let lam = eta_k.sinh().atan2(xi_k.cos());
    // τ aus τ′ per Newton-Verfahren (Karney Gl. 19–21).
    let e2 = el.e * el.e;
    let mut tau = tau_k;
    for _ in 0..8 {
        let sigma = (el.e * (el.e * tau / (1.0 + tau * tau).sqrt()).atanh()).sinh();
        let tk = tau * (1.0 + sigma * sigma).sqrt() - sigma * (1.0 + tau * tau).sqrt();
        let d = (tau_k - tk) / (1.0 + tk * tk).sqrt() * (1.0 + (1.0 - e2) * tau * tau)
            / ((1.0 - e2) * (1.0 + tau * tau).sqrt());
        tau += d;
        if d.abs() < 1e-15 * tau.abs().max(1.0) {
            break;
        }
    }
    (tau.atan().to_degrees(), lam.to_degrees())
}

/// Breitenband zur Breite (−80 ≤ lat ≤ 84).
fn band(lat: f64) -> char {
    let i = (((lat + 80.0) / 8.0).floor() as i32).clamp(0, 19);
    BAENDER[i as usize] as char
}

/// UTM-Zone mit den Ausnahmen für Norwegen und Spitzbergen.
fn zone(lat: f64, lon: f64) -> u8 {
    let mut z = if lon >= 180.0 {
        60
    } else {
        (((lon + 180.0) / 6.0).floor() as i32).rem_euclid(60) + 1
    };
    if (56.0..64.0).contains(&lat) && (3.0..12.0).contains(&lon) {
        z = 32;
    }
    if (72.0..=84.0).contains(&lat) && (0.0..42.0).contains(&lon) {
        z = if lon < 9.0 {
            31
        } else if lon < 21.0 {
            33
        } else if lon < 33.0 {
            35
        } else {
            37
        };
    }
    z as u8
}

fn mittelmeridian(zone: u8) -> f64 {
    f64::from(zone) * 6.0 - 183.0
}

fn pruefen(lat: f64, lon: f64) -> Result<(), Fehler> {
    if !lat.is_finite() || !lon.is_finite() || lat.abs() > 90.0 || lon.abs() > 180.0 {
        return Err(Fehler::Ungueltig);
    }
    if !(-80.0..=84.0).contains(&lat) {
        return Err(Fehler::Polargebiet);
    }
    Ok(())
}

/// Länge auf −180…180 bringen.
fn normal_lon(lon: f64) -> f64 {
    let l = (lon + 180.0).rem_euclid(360.0) - 180.0;
    if l == -180.0 && lon > 0.0 {
        180.0
    } else {
        l
    }
}

/// Breite/Länge (WGS84, Grad) → UTM in der regulären Zone.
pub fn nach_utm(lat: f64, lon: f64) -> Result<Utm, Fehler> {
    pruefen(lat, lon)?;
    let lon = normal_lon(lon);
    let z = zone(lat, lon);
    Ok(nach_utm_in_zone(lat, lon, z))
}

/// Breite/Länge → UTM in einer vorgegebenen Zone (auch außerhalb ihrer Grenzen).
pub fn nach_utm_in_zone(lat: f64, lon: f64, zone: u8) -> Utm {
    let mut dlon = lon - mittelmeridian(zone);
    if dlon > 180.0 {
        dlon -= 360.0;
    } else if dlon < -180.0 {
        dlon += 360.0;
    }
    let (x, y) = tm_vorwaerts(lat, dlon);
    let nord = lat >= 0.0;
    Utm {
        zone,
        band: band(lat),
        nord,
        ost: x + FALSCH_OST,
        nord_wert: if nord { y } else { y + FALSCH_NORD_SUED },
    }
}

/// UTM → Breite/Länge (Grad).
pub fn von_utm(zone: u8, nord: bool, ost: f64, nord_wert: f64) -> Result<(f64, f64), Fehler> {
    if !(1..=60).contains(&zone) || !ost.is_finite() || !nord_wert.is_finite() {
        return Err(Fehler::Ungueltig);
    }
    // Plausibler Bereich (NGA: Ost 100–900 km, Nord 0–10 000 km; großzügig).
    if !(0.0..=1_000_000.0).contains(&ost) || !(0.0..=10_000_000.0).contains(&nord_wert) {
        return Err(Fehler::Ungueltig);
    }
    let y = if nord {
        nord_wert
    } else {
        nord_wert - FALSCH_NORD_SUED
    };
    let (lat, dlon) = tm_rueckwaerts(ost - FALSCH_OST, y);
    let lon = normal_lon(mittelmeridian(zone) + dlon);
    if !(-80.5..=84.5).contains(&lat) {
        return Err(Fehler::Polargebiet);
    }
    Ok((lat, lon))
}

const SPALTEN: [&[u8; 8]; 3] = [b"STUVWXYZ", b"ABCDEFGH", b"JKLMNPQR"];
const ZEILEN: &[u8; 20] = b"ABCDEFGHJKLMNPQRSTUV";

/// Breite/Länge → MGRS mit `stellen` Ziffern je Achse (1 = 10 km … 5 = 1 m).
/// Ausgabe ohne Leerzeichen, z. B. `32ULC6812363456`.
pub fn nach_mgrs(lat: f64, lon: f64, stellen: u8) -> Result<String, Fehler> {
    let u = nach_utm(lat, lon)?;
    Ok(mgrs_aus_utm(&u, stellen))
}

/// MGRS-Text zu einer UTM-Koordinate.
pub fn mgrs_aus_utm(u: &Utm, stellen: u8) -> String {
    let stellen = stellen.clamp(0, 5) as i32;
    // Abschneiden auf 1 m vorab (wie GeographicLib: Rundungsfehler im Nanometerbereich
    // sollen keine Ziffer umwerfen).
    let ost = (u.ost + 1e-9).floor();
    let nord = (u.nord_wert + 1e-9).floor();
    let spalte = ((ost / 100_000.0).floor() as i64 - 1).clamp(0, 7) as usize;
    let satz = SPALTEN[usize::from(u.zone) % 3];
    let versatz = if u.zone.is_multiple_of(2) { 5 } else { 0 };
    let zeile = ((nord / 100_000.0).floor() as i64 + versatz).rem_euclid(20) as usize;
    let teiler = 10f64.powi(5 - stellen);
    let e = ((ost.rem_euclid(100_000.0)) / teiler).floor() as i64;
    let n = ((nord.rem_euclid(100_000.0)) / teiler).floor() as i64;
    let w = stellen as usize;
    format!(
        "{}{}{}{}{:0w$}{:0w$}",
        u.zone, u.band, satz[spalte] as char, ZEILEN[zeile] as char, e, n
    )
}

/// Ergebnis beim Lesen eines MGRS-Texts: Mitte des Rasterfelds und seine Größe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MgrsPunkt {
    /// Breite der Feldmitte.
    pub lat: f64,
    /// Länge der Feldmitte.
    pub lon: f64,
    /// Kantenlänge des Felds in Metern (1, 10, …, 100 000).
    pub genauigkeit: f64,
}

/// MGRS lesen: „32ULC6812363456“, „32U LC 68123 63456“, „32ulc 681 634“.
pub fn von_mgrs(text: &str) -> Option<MgrsPunkt> {
    let s: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    let b = s.as_bytes();
    let ziffern = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if !(1..=2).contains(&ziffern) {
        return None;
    }
    let zone: u8 = s[..ziffern].parse().ok()?;
    if !(1..=60).contains(&zone) {
        return None;
    }
    let rest = &b[ziffern..];
    if rest.len() < 3 {
        return None;
    }
    let band_i = BAENDER.iter().position(|&c| c == rest[0])?;
    let satz = SPALTEN[usize::from(zone) % 3];
    let spalte = satz.iter().position(|&c| c == rest[1])?;
    let zeile = ZEILEN.iter().position(|&c| c == rest[2])?;
    let zahlen = &rest[3..];
    if !zahlen.len().is_multiple_of(2)
        || zahlen.len() > 10
        || !zahlen.iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    let stellen = zahlen.len() / 2;
    let groesse = 10f64.powi(5 - stellen as i32);
    let lies = |t: &[u8]| -> f64 {
        if t.is_empty() {
            0.0
        } else {
            std::str::from_utf8(t)
                .ok()
                .and_then(|x| x.parse::<f64>().ok())
                .unwrap_or(0.0)
        }
    };
    let e = lies(&zahlen[..stellen]) * groesse;
    let n = lies(&zahlen[stellen..]) * groesse;
    let ost = (spalte as f64 + 1.0) * 100_000.0 + e + groesse / 2.0;
    let versatz = if zone.is_multiple_of(2) { 5 } else { 0 };
    let n_rest = ((zeile as i64 - versatz).rem_euclid(20)) as f64 * 100_000.0 + n + groesse / 2.0;
    // Welcher 2000-km-Zyklus? Der, in dem der Punkt nicht südlich der
    // Unterkante seines Breitenbands liegt.
    let band_unten = -80.0 + 8.0 * band_i as f64;
    let nord = band_i >= 10;
    let mm = mittelmeridian(zone);
    let min_nord = [-6.0, -3.0, 0.0, 3.0, 6.0]
        .iter()
        .map(|d| nach_utm_in_zone(band_unten, mm + d, zone).nord_wert)
        .fold(f64::INFINITY, f64::min);
    // Auf der Nordhalbkugel ist die Unterkante von Band N der Äquator (0 m).
    let min_nord = if nord { min_nord.max(0.0) } else { min_nord };
    let mut nord_wert = n_rest;
    while nord_wert < min_nord - 20_000.0 {
        nord_wert += 2_000_000.0;
    }
    let (lat, lon) = von_utm(zone, nord, ost, nord_wert).ok()?;
    // Liegt der Punkt (grob) im angegebenen Band? Sonst ist die Angabe falsch.
    let band_oben = if band_i == 19 { 84.0 } else { band_unten + 8.0 };
    if lat < band_unten - 0.5 || lat > band_oben + 0.5 {
        return None;
    }
    Some(MgrsPunkt {
        lat,
        lon,
        genauigkeit: groesse,
    })
}

/// Dezimalgrad mit Halbkugel: „52,02150° N  8,53500° O“ (5 Nachkommastellen ≈ 1 m).
pub fn dezimal_text(lat: f64, lon: f64) -> String {
    let k = |x: f64| format!("{:.5}", x.abs()).replace('.', ",");
    format!(
        "{}° {}  {}° {}",
        k(lat),
        if lat >= 0.0 { 'N' } else { 'S' },
        k(lon),
        if lon >= 0.0 { 'O' } else { 'W' }
    )
}

/// Grad, Minuten, Sekunden (eine Nachkommastelle ≈ 3 m): „52° 01′ 17,4″ N“.
pub fn gms_text(lat: f64, lon: f64) -> String {
    let teil = |x: f64, pos: char, neg: char| {
        // In Zehntelsekunden runden, dann zerlegen (kein „60,0″“).
        let z = (x.abs() * 36_000.0).round() as i64;
        let (g, rest) = (z / 36_000, z % 36_000);
        let (m, s) = (rest / 600, rest % 600);
        format!(
            "{g}° {m:02}′ {:02},{}″ {}",
            s / 10,
            s % 10,
            if x >= 0.0 { pos } else { neg }
        )
    };
    format!("{}  {}", teil(lat, 'N', 'S'), teil(lon, 'O', 'W'))
}

/// UTM als Text: „32U 468123 5763456“ (auf ganze Meter abgeschnitten wie MGRS).
pub fn utm_text(u: &Utm) -> String {
    format!(
        "{}{} {} {}",
        u.zone,
        u.band,
        (u.ost + 1e-9).floor() as i64,
        (u.nord_wert + 1e-9).floor() as i64
    )
}

/// MGRS mit Leerzeichen zum Lesen: „32U MC 68123 63456“.
pub fn mgrs_lesbar(m: &str) -> String {
    let z = m.bytes().take_while(u8::is_ascii_digit).count();
    if m.len() < z + 3 {
        return m.to_string();
    }
    let (kopf, rest) = m.split_at(z + 1);
    let (quadrat, zahlen) = rest.split_at(2);
    let h = zahlen.len() / 2;
    if zahlen.is_empty() {
        format!("{kopf} {quadrat}")
    } else {
        format!("{kopf} {quadrat} {} {}", &zahlen[..h], &zahlen[h..])
    }
}

// ---------------------------------------------------------------------------
// Eingabe lesen

/// Eine gelesene Koordinate (Breite, Länge) und in welcher Form sie kam.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Eingabe {
    /// Breite in Grad.
    pub lat: f64,
    /// Länge in Grad.
    pub lon: f64,
    /// Erkannte Form.
    pub form: Form,
}

/// Erkannte Form einer Eingabe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// Dezimalgrad.
    Dezimal,
    /// Grad, Minuten, Sekunden.
    Gms,
    /// UTM.
    Utm,
    /// MGRS/UTMREF.
    Mgrs,
}

/// Liest eine Koordinate aus der Suche. `None`, wenn der Text keine ist.
/// Formen: „52.0215, 8.5350“, „52,0215 8,5350“, „-33.86 151.21“,
/// „52°01'17.4"N 8°32'06"E“ (auch O für Ost), „32U 468123 5763456“,
/// „32ULC6812363456“ / „32U LC 68123 63456“.
pub fn lesen(text: &str) -> Option<Eingabe> {
    let t = text.trim();
    if t.is_empty() || t.len() > 80 {
        return None;
    }
    if let Some(m) = von_mgrs(t) {
        return Some(Eingabe {
            lat: m.lat,
            lon: m.lon,
            form: Form::Mgrs,
        });
    }
    if let Some((lat, lon)) = utm_lesen(t) {
        return Some(Eingabe {
            lat,
            lon,
            form: Form::Utm,
        });
    }
    if let Some((lat, lon)) = gms_lesen(t) {
        return Some(Eingabe {
            lat,
            lon,
            form: Form::Gms,
        });
    }
    let (lat, lon) = dezimal_lesen(t)?;
    Some(Eingabe {
        lat,
        lon,
        form: Form::Dezimal,
    })
}

/// „32U 468123 5763456“, „32 U 468123 5763456“, „32U 468123.5 5763456.2“.
/// Der Buchstabe ist das Breitenband (C–M Süd, N–X Nord), wie in MGRS.
fn utm_lesen(t: &str) -> Option<(f64, f64)> {
    let teile: Vec<&str> = t.split_whitespace().collect();
    let (kopf, ost, nord) = match teile.as_slice() {
        [k, o, n] => ((*k).to_string(), *o, *n),
        [z, b, o, n] => (format!("{z}{b}"), *o, *n),
        _ => return None,
    };
    let kopf = kopf.to_ascii_uppercase();
    let z = kopf.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=2).contains(&z) || kopf.len() != z + 1 {
        return None;
    }
    let zone: u8 = kopf[..z].parse().ok()?;
    let band_c = kopf.as_bytes()[z];
    let band_i = BAENDER.iter().position(|&c| c == band_c)?;
    let zahl = |s: &str| -> Option<f64> {
        let s = s.replace(',', ".");
        (!s.is_empty() && s.bytes().all(|c| c.is_ascii_digit() || c == b'.'))
            .then(|| s.parse().ok())
            .flatten()
    };
    let (ost, nord) = (zahl(ost)?, zahl(nord)?);
    let (lat, lon) = von_utm(zone, band_i >= 10, ost, nord).ok()?;
    // Passt die Breite zum Band? (Tippfehler im Nordwert erkennen.)
    let unten = -80.0 + 8.0 * band_i as f64;
    let oben = if band_i == 19 { 84.0 } else { unten + 8.0 };
    (lat >= unten - 0.5 && lat <= oben + 0.5).then_some((lat, lon))
}

/// Halbkugel: (Vorzeichen, ist Breite?).
type Hk = Option<(f64, bool)>;

/// Halbkugel-Buchstabe am Ende oder Anfang: (Rest, Vorzeichen, ist Breite?).
fn halbkugel(s: &str) -> (String, Option<(f64, bool)>) {
    let s = s.trim();
    let mut zeichen: Vec<char> = s.chars().collect();
    let hk = |c: char| match c.to_ascii_uppercase() {
        'N' => Some((1.0, true)),
        'S' => Some((-1.0, true)),
        'E' | 'O' => Some((1.0, false)),
        'W' => Some((-1.0, false)),
        _ => None,
    };
    if let Some(&c) = zeichen.last() {
        if let Some(h) = hk(c) {
            zeichen.pop();
            return (
                zeichen.iter().collect::<String>().trim().to_string(),
                Some(h),
            );
        }
    }
    if let Some(&c) = zeichen.first() {
        if let Some(h) = hk(c) {
            zeichen.remove(0);
            return (
                zeichen.iter().collect::<String>().trim().to_string(),
                Some(h),
            );
        }
    }
    (s.to_string(), None)
}

/// Zwei Werte mit Halbkugel zusammensetzen; ohne Buchstaben Breite zuerst.
fn paar(a: (f64, Option<(f64, bool)>), b: (f64, Option<(f64, bool)>)) -> Option<(f64, f64)> {
    let (lat, lon) = match (a.1, b.1) {
        (Some((sa, true)), Some((sb, false))) => (a.0 * sa, b.0 * sb),
        (Some((sa, false)), Some((sb, true))) => (b.0 * sb, a.0 * sa),
        (None, None) => (a.0, b.0),
        _ => return None,
    };
    ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)).then_some((lat, lon))
}

/// GMS: „52°01'17.4"N 8°32'06"E“, „52° 1′ 17″ N, 8° 32′ 6″ O“, „N 52°01.29' E 8°32.1'“.
fn gms_lesen(t: &str) -> Option<(f64, f64)> {
    if !t.contains('°') {
        return None;
    }
    // In zwei Hälften teilen: nach dem ersten Halbkugel-Buchstaben hinter Zahlen,
    // sonst am Komma/Semikolon.
    let norm: String = t
        .chars()
        .map(|c| match c {
            '′' | '’' | '´' | '`' => '\'',
            '″' | '”' | '“' => '"',
            c => c,
        })
        .collect();
    let haelften = teile_gms(&norm)?;
    let a = gms_wert(&haelften.0)?;
    let b = gms_wert(&haelften.1)?;
    paar(a, b)
}

fn teile_gms(s: &str) -> Option<(String, String)> {
    let c: Vec<char> = s.chars().collect();
    // Halbkugel hinter dem ersten Wert: „…"N 8°…“
    for (i, ch) in c.iter().enumerate() {
        if matches!(ch.to_ascii_uppercase(), 'N' | 'S') && i > 0 {
            let links: String = c[..=i].iter().collect();
            let rechts: String = c[i + 1..].iter().collect();
            let rechts = rechts
                .trim()
                .trim_start_matches([',', ';'])
                .trim()
                .to_string();
            if links.contains('°') && rechts.contains('°') {
                return Some((links, rechts));
            }
        }
    }
    // Halbkugel vorn: „N 52°… E 8°…“
    if let Some(i) = c
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, ch)| matches!(ch.to_ascii_uppercase(), 'E' | 'O' | 'W'))
        .map(|(i, _)| i)
    {
        let links: String = c[..i].iter().collect();
        let rechts: String = c[i..].iter().collect();
        let links = links.trim().trim_end_matches([',', ';']).trim().to_string();
        if links.contains('°') && rechts.contains('°') {
            return Some((links, rechts));
        }
    }
    // Ohne Buchstaben: am Komma oder Semikolon.
    let (l, r) = s.split_once(';').or_else(|| s.split_once(','))?;
    Some((l.trim().to_string(), r.trim().to_string()))
}

/// Ein Wert „52°01'17.4"N“ → (52.0215, Halbkugel).
fn gms_wert(s: &str) -> Option<(f64, Option<(f64, bool)>)> {
    let (rest, hk) = halbkugel(s);
    let (rest, minus) = match rest.strip_prefix('-') {
        Some(r) => (r.trim().to_string(), true),
        None => (rest, false),
    };
    let (g, rest) = rest.split_once('°')?;
    let zahl = |x: &str| -> Option<f64> {
        let x = x.trim().replace(',', ".");
        (!x.is_empty() && x.bytes().all(|c| c.is_ascii_digit() || c == b'.'))
            .then(|| x.parse().ok())
            .flatten()
    };
    let grad = zahl(g)?;
    let mut wert = grad;
    let rest = rest.trim();
    let (m, rest) = match rest.split_once('\'') {
        Some((m, r)) => (Some(m), r.trim()),
        None if !rest.is_empty() && !rest.contains('"') => (Some(rest), ""),
        None => (None, rest),
    };
    if let Some(m) = m {
        let m = zahl(m)?;
        if m >= 60.0 {
            return None;
        }
        wert += m / 60.0;
    }
    let rest = rest.trim();
    if !rest.is_empty() {
        let s = zahl(rest.strip_suffix('"')?)?;
        if s >= 60.0 {
            return None;
        }
        wert += s / 3600.0;
    }
    if minus {
        if hk.is_some() {
            return None;
        }
        wert = -wert;
    }
    Some((wert, hk))
}

/// Dezimalgrad: „52.0215, 8.5350“, „52,0215 8,5350“, „52.0215;8.535“,
/// „52.0215N 8.535E“, „-33.86 151.21“. Mindestens ein Wert braucht
/// Nachkommastellen oder einen Halbkugel-Buchstaben (sonst wäre „12 34“
/// schon eine Koordinate).
fn dezimal_lesen(t: &str) -> Option<(f64, f64)> {
    let t = t.trim();
    let (a, b) = if let Some((a, b)) = t.split_once(';') {
        (a.trim().to_string(), b.trim().to_string())
    } else if t.split_whitespace().count() >= 2 {
        // Leerzeichen trennen; ein Komma direkt am Trenner gehört zum Trenner.
        let teile: Vec<&str> = t
            .split(|c: char| c.is_whitespace())
            .map(|s| s.trim_matches(','))
            .filter(|s| !s.is_empty())
            .collect();
        match teile.as_slice() {
            [a, b] => (a.to_string(), b.to_string()),
            // „52.02 N 8.53 E“
            [a, ha, b, hb] if ha.len() == 1 && hb.len() == 1 => {
                (format!("{a}{ha}"), format!("{b}{hb}"))
            }
            _ => return None,
        }
    } else {
        // Ohne Leerzeichen: genau ein Komma trennt.
        if t.matches(',').count() != 1 {
            return None;
        }
        let (a, b) = t.split_once(',')?;
        (a.to_string(), b.to_string())
    };
    let wert = |s: &str| -> Option<(f64, Hk, bool)> {
        let (rest, hk) = halbkugel(s);
        let rest = rest.trim_end_matches('°').replace(',', ".");
        let ziffern = rest.strip_prefix('-').unwrap_or(&rest);
        if ziffern.is_empty()
            || !ziffern.bytes().all(|c| c.is_ascii_digit() || c == b'.')
            || ziffern.matches('.').count() > 1
        {
            return None;
        }
        if rest.starts_with('-') && hk.is_some() {
            return None;
        }
        Some((rest.parse().ok()?, hk, rest.contains('.')))
    };
    let (va, ha, da) = wert(&a)?;
    let (vb, hb, db) = wert(&b)?;
    if !(da || db || ha.is_some()) {
        return None;
    }
    paar((va, ha), (vb, hb))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Abstand zweier Punkte in Metern (kleine Abstände, Kugel genügt).
    fn abstand(a: (f64, f64), b: (f64, f64)) -> f64 {
        let dy = (a.0 - b.0).to_radians() * 6_371_000.0;
        let dx = (a.1 - b.1).to_radians() * 6_371_000.0 * a.0.to_radians().cos();
        (dx * dx + dy * dy).sqrt()
    }

    #[test]
    fn rundreise_unter_einem_zentimeter() {
        // Gitter über den ganzen UTM-Bereich, auch an Zonengrenzen.
        let mut max = 0.0f64;
        let mut lat = -79.95;
        while lat < 84.0 {
            let mut lon = -179.97;
            while lon < 180.0 {
                let u = nach_utm(lat, lon).unwrap();
                let (b, l) = von_utm(u.zone, u.nord, u.ost, u.nord_wert).unwrap();
                max = max.max(abstand((lat, lon), (b, l)));
                lon += 2.37;
            }
            lat += 1.13;
        }
        assert!(max < 0.01, "größter Fehler {max} m");
        // Ganz nah an den Zonengrenzen und am Äquator
        for (lat, lon) in [
            (0.0, 5.999_999_9),
            (0.0, 6.0),
            (-0.000_001, 12.0),
            (63.999_999, 2.999_999),
            (56.0, 3.0),
            (83.999_999, 41.999_999),
            (-80.0, -179.999_999),
        ] {
            let u = nach_utm(lat, lon).unwrap();
            let (b, l) = von_utm(u.zone, u.nord, u.ost, u.nord_wert).unwrap();
            assert!(abstand((lat, lon), (b, l)) < 0.01, "{lat} {lon}");
        }
    }

    /// Belegte Referenzwerte (Quelle je Zeile). Toleranz: Nachkommastellen
    /// der Quelle (V1 mm genau → 1 mm; IBM/V2 auf Meter gerundet → 1 m).
    /// V1 = chrisveness/geodesy test/utm-mgrs-tests.js Z. 88–100,
    /// V2 = ebd. Z. 159–178 (Werte aus IBM developerWorks „j-coordconvert“,
    ///      UTM gerundet, MGRS abgeschnitten),
    /// M  = movable-type.co.uk/scripts/latlong-utm-mgrs.html (Beispiel),
    /// P  = proj4js/mgrs test/test.js Z. 6–16.
    #[test]
    fn referenzwerte() {
        // (lat, lon, zone, nord, ost, nordwert, toleranz m, MGRS oder "")
        #[allow(clippy::type_complexity)]
        let faelle: &[(f64, f64, u8, bool, f64, f64, f64, &str)] = &[
            // V1 Z. 89 / V2 Z. 168: Äquator, Nullmeridian (Zonengrenze 30/31)
            (
                0.0,
                0.0,
                31,
                true,
                166_021.443_081,
                0.0,
                0.001,
                "31NAA6602100000",
            ),
            // V1 Z. 90 / 91: knapp nördlich / südlich des Äquators
            (
                1.0,
                1.0,
                31,
                true,
                277_438.263_52,
                110_597.972_52,
                0.001,
                "",
            ),
            (
                -1.0,
                -1.0,
                30,
                false,
                722_561.736_48,
                9_889_402.027_48,
                0.001,
                "",
            ),
            // V1 Z. 93: Eiffelturm (31U)
            (
                48.8583,
                2.2945,
                31,
                true,
                448_251.898,
                5_411_943.794,
                0.001,
                "",
            ),
            // V1 Z. 94: Sydney (Südhalbkugel)
            (
                -33.857,
                151.215,
                56,
                false,
                334_873.199,
                6_252_266.092,
                0.001,
                "",
            ),
            // V1 Z. 96: Rio de Janeiro
            (
                -22.9519,
                -43.2106,
                23,
                false,
                683_466.254,
                7_460_687.433,
                0.001,
                "",
            ),
            // V1 Z. 97–100: Bergen, Norwegen – Ausnahmezone 32V
            (
                60.39135,
                5.3249,
                32,
                true,
                297_508.41,
                6_700_645.30,
                0.01,
                "",
            ),
            // V2 #02: nahe Äquator, Zone 30, nahe Zonengrenze
            (
                0.13,
                -0.2324,
                30,
                true,
                808_084.0,
                14_386.0,
                1.0,
                "30NZF0808414385",
            ),
            // V2 #04 / #03: Südhalbkugel
            (
                -12.765,
                -33.8765,
                25,
                false,
                404_859.0,
                8_588_691.0,
                1.0,
                "25LDF0485988691",
            ),
            (
                -45.6456,
                23.3545,
                34,
                false,
                683_474.0,
                4_942_631.0,
                1.0,
                "34GFQ8347342631",
            ),
            // V2 #09 / #10: Pazifik, Hocharktis (57X)
            (
                23.4578,
                -135.4545,
                8,
                true,
                453_580.0,
                2_594_273.0,
                1.0,
                "08QML5358094272",
            ),
            (
                77.345,
                156.9876,
                57,
                true,
                450_794.0,
                8_586_116.0,
                1.0,
                "57XVF5079386116",
            ),
            // M: England, 31U
            (
                52.2,
                0.12,
                31,
                true,
                303_189.0,
                5_787_193.0,
                1.0,
                "31UCT0318987193",
            ),
        ];
        for &(lat, lon, zone, nord, ost, nw, tol, mgrs) in faelle {
            let u = nach_utm(lat, lon).unwrap();
            assert_eq!((u.zone, u.nord), (zone, nord), "{lat} {lon}");
            assert!(
                (u.ost - ost).abs() <= tol && (u.nord_wert - nw).abs() <= tol,
                "{lat} {lon}: {} {} statt {ost} {nw}",
                u.ost,
                u.nord_wert
            );
            if !mgrs.is_empty() {
                // Die Quelle schreibt einstellige Zonen mit führender Null.
                let m = nach_mgrs(lat, lon, 5).unwrap();
                assert_eq!(m, mgrs.trim_start_matches('0'));
                // … und liest sie auch so.
                assert!(von_mgrs(mgrs).is_some());
            }
        }
        // P: Wien-Umgebung, Zone 33U: 16.41450 O, 48.24949 N → 33UXP0500444997
        assert_eq!(nach_mgrs(48.24949, 16.41450, 5).unwrap(), "33UXP0500444997");
        // G = GeographicLib GeoConvert(1), Abschnitt „Examples“: „38SMB4488“
        // (Feldmitte) → 33.33424 44.40363 bzw. UTM 38n 444500 3688500.
        let p = von_mgrs("38SMB4488").unwrap();
        assert!(
            (p.lat - 33.33424).abs() < 6e-6 && (p.lon - 44.40363).abs() < 6e-6,
            "{p:?}"
        );
        let u = nach_utm(p.lat, p.lon).unwrap();
        assert!((u.ost - 444_500.0).abs() < 1e-3 && (u.nord_wert - 3_688_500.0).abs() < 1e-3);
        // Zonen-Ausnahmen (V1 Z. 193–200)
        for (lat, lon, z) in [
            (60.0, 4.0, 32),
            (75.0, 8.0, 31),
            (75.0, 10.0, 33),
            (75.0, 20.0, 33),
            (75.0, 22.0, 35),
            (75.0, 32.0, 35),
            (75.0, 34.0, 37),
        ] {
            assert_eq!(nach_utm(lat, lon).unwrap().zone, z, "{lat} {lon}");
        }
    }

    #[test]
    fn mittelmeridian_und_aequator() {
        // Auf dem Mittelmeridian am Äquator: genau 500 000 / 0.
        let u = nach_utm(0.0, 9.0).unwrap();
        assert_eq!(u.zone, 32);
        assert!((u.ost - 500_000.0).abs() < 1e-6 && u.nord_wert.abs() < 1e-6);
        // Meridianbogen Äquator → Pol × k₀: 10 001 965,729 m × 0,9996
        // (Meridianquadrant WGS84, NGA TR8350.2 Tab. 3.3 / Karney 2011).
        let (_, y) = tm_vorwaerts(90.0, 0.0);
        assert!((y - 10_001_965.729_3 * 0.9996).abs() < 0.001, "{y}");
    }

    #[test]
    fn zonen_und_ausnahmen() {
        assert_eq!(zone(52.0, 8.5), 32);
        assert_eq!(zone(52.0, 13.4), 33);
        assert_eq!(zone(52.0, 5.99), 31);
        // Norwegen: 32V reicht von 3° bis 12°
        assert_eq!(zone(60.0, 5.0), 32);
        assert_eq!(zone(60.0, 2.99), 31);
        assert_eq!(zone(64.0, 5.0), 31);
        // Spitzbergen
        assert_eq!(zone(78.0, 8.9), 31);
        assert_eq!(zone(78.0, 9.0), 33);
        assert_eq!(zone(78.0, 20.9), 33);
        assert_eq!(zone(78.0, 21.0), 35);
        assert_eq!(zone(78.0, 33.0), 37);
        assert_eq!(zone(78.0, 42.0), 38);
        assert_eq!(zone(71.9, 8.9), 32);
        // Länge 180 → Zone 60
        assert_eq!(zone(0.0, 180.0), 60);
        assert_eq!(zone(0.0, -180.0), 1);
        assert_eq!(band(84.0), 'X');
        assert_eq!(band(72.0), 'X');
        assert_eq!(band(-80.0), 'C');
        assert_eq!(band(0.0), 'N');
        assert_eq!(band(-0.1), 'M');
    }

    #[test]
    fn polargebiete_und_unsinn() {
        assert_eq!(nach_utm(84.1, 0.0), Err(Fehler::Polargebiet));
        assert_eq!(nach_utm(-80.1, 0.0), Err(Fehler::Polargebiet));
        assert_eq!(nach_utm(90.0, 0.0), Err(Fehler::Polargebiet));
        assert_eq!(nach_utm(91.0, 0.0), Err(Fehler::Ungueltig));
        assert_eq!(nach_utm(f64::NAN, 0.0), Err(Fehler::Ungueltig));
        assert!(nach_mgrs(85.0, 0.0, 5).is_err());
        assert!(von_utm(0, true, 500_000.0, 0.0).is_err());
        assert!(von_utm(61, true, 500_000.0, 0.0).is_err());
    }

    #[test]
    fn mgrs_rundreise_innerhalb_rasterfeld() {
        let mut lat = -79.9;
        while lat < 84.0 {
            let mut lon = -179.9;
            while lon < 180.0 {
                for stellen in [5u8, 4, 3] {
                    let m = nach_mgrs(lat, lon, stellen).unwrap();
                    let p = von_mgrs(&m).unwrap_or_else(|| panic!("{m} ({lat} {lon})"));
                    // Feldmitte liegt höchstens eine halbe Felddiagonale entfernt.
                    let d = abstand((lat, lon), (p.lat, p.lon));
                    assert!(d <= p.genauigkeit * 0.7072 + 0.01, "{m}: {d} m");
                    // Zurück ins gleiche Feld; liegt die Feldmitte schon im
                    // Nachbarband, unterscheidet sich nur der Bandbuchstabe.
                    let z = nach_mgrs(p.lat, p.lon, stellen).unwrap();
                    let ohne_band = |s: &str| {
                        let i = s.bytes().take_while(u8::is_ascii_digit).count();
                        format!("{}{}", &s[..i], &s[i + 1..])
                    };
                    assert_eq!(ohne_band(&z), ohne_band(&m), "{lat} {lon}");
                }
                lon += 3.71;
            }
            lat += 1.37;
        }
    }

    #[test]
    fn mgrs_lesen_formen() {
        let a = von_mgrs("32ULC6812363456").unwrap();
        let b = von_mgrs("32U LC 68123 63456").unwrap();
        let c = von_mgrs(" 32ulc 68123 63456 ").unwrap();
        assert_eq!(a, b);
        assert_eq!(a, c);
        assert_eq!(a.genauigkeit, 1.0);
        assert_eq!(von_mgrs("32ULC6863").unwrap().genauigkeit, 1000.0);
        assert_eq!(von_mgrs("32ULC").unwrap().genauigkeit, 100_000.0);
        // Ungerade Ziffernzahl, I/O, falsche Spalte für die Zone, Zone 0/61
        assert!(von_mgrs("32ULC681263456").is_none());
        assert!(von_mgrs("32UIC6812363456").is_none());
        assert!(von_mgrs("32UAC6812363456").is_none()); // A gehört zu Zone 1, 4, …
        assert!(von_mgrs("0ULC11").is_none());
        assert!(von_mgrs("61ULC11").is_none());
        assert!(von_mgrs("32ALC11").is_none());
        // Band passt nicht zum Quadrat (Quadrat LC liegt in Band U, nicht in C)
        assert!(von_mgrs("32TLC6812363456").is_none());
        // Dasselbe Quadrat gibt es aber im Band C (Südhalbkugel) wirklich.
        assert!(von_mgrs("32CLC6812363456").unwrap().lat < -72.0);
    }

    #[test]
    fn texte() {
        assert_eq!(gms_text(52.0215, 8.535), "52° 01′ 17,4″ N  8° 32′ 06,0″ O");
        assert_eq!(
            gms_text(-33.0, -70.999_999_9),
            "33° 00′ 00,0″ S  71° 00′ 00,0″ W"
        );
        assert_eq!(dezimal_text(-1.5, 2.25), "1,50000° S  2,25000° O");
        assert_eq!(mgrs_lesbar("32ULC6812363456"), "32U LC 68123 63456");
        assert_eq!(mgrs_lesbar("4QFJ1234"), "4Q FJ 12 34");
        assert_eq!(mgrs_lesbar("32ULC"), "32U LC");
    }

    #[test]
    fn eingaben_lesen() {
        let e = lesen("52.0215, 8.5350").unwrap();
        assert_eq!((e.lat, e.lon, e.form), (52.0215, 8.535, Form::Dezimal));
        let e = lesen("52,0215 8,5350").unwrap();
        assert_eq!((e.lat, e.lon), (52.0215, 8.535));
        let e = lesen("52,0215, 8,5350").unwrap();
        assert_eq!((e.lat, e.lon), (52.0215, 8.535));
        let e = lesen("52.0215,8.535").unwrap();
        assert_eq!((e.lat, e.lon), (52.0215, 8.535));
        let e = lesen("-33.86 151.21").unwrap();
        assert_eq!((e.lat, e.lon), (-33.86, 151.21));
        let e = lesen("8.535E 52.0215N").unwrap();
        assert_eq!((e.lat, e.lon), (52.0215, 8.535));
        let e = lesen("33.86 S 70.5 W").unwrap();
        assert_eq!((e.lat, e.lon), (-33.86, -70.5));
        // GMS
        for t in [
            "52°01'17.4\"N 8°32'06\"E",
            "52° 01′ 17,4″ N  8° 32′ 06,0″ O",
            "N 52°01'17.4\" E 8°32'6\"",
            "52°01'17.4\", 8°32'06\"",
        ] {
            let e = lesen(t).unwrap_or_else(|| panic!("{t}"));
            assert_eq!(e.form, Form::Gms, "{t}");
            assert!(
                (e.lat - 52.0215).abs() < 1e-9 && (e.lon - 8.535).abs() < 1e-9,
                "{t}: {e:?}"
            );
        }
        let e = lesen("52°01.29'N 8°32.1'E").unwrap();
        assert!((e.lat - 52.0215).abs() < 1e-9 && (e.lon - 8.535).abs() < 1e-9);
        // Kein Koordinaten-Text
        for t in [
            "",
            "Bielefeld",
            "Detmolder Straße 12",
            "12 34",
            "33602 Bielefeld",
            "Niederwall 23, 33602 Bielefeld",
            "91.0, 8.0",
            "52.0, 181.0",
            "52.0N 8.0N",
            "1,2,3",
            "52°61'00\"N 8°00'00\"E",
        ] {
            assert!(lesen(t).is_none(), "{t}: {:?}", lesen(t));
        }
        // UTM: Band passt nicht zum Nordwert
        assert!(lesen("32C 468123 5763456").is_none());
        assert!(lesen("32U 468123").is_none());
    }

    #[test]
    fn utm_und_mgrs_eingabe_rundreise() {
        for (lat, lon) in [
            (52.0215, 8.535),
            (-33.86, 151.21),
            (0.0001, -0.0001),
            (78.2, 15.6),
        ] {
            let u = nach_utm(lat, lon).unwrap();
            let e = lesen(&utm_text(&u)).unwrap();
            assert_eq!(e.form, Form::Utm);
            assert!(abstand((lat, lon), (e.lat, e.lon)) < 1.5);
            let m = nach_mgrs(lat, lon, 5).unwrap();
            let e = lesen(&mgrs_lesbar(&m)).unwrap();
            assert_eq!(e.form, Form::Mgrs);
            assert!(abstand((lat, lon), (e.lat, e.lon)) < 1.5);
        }
    }
}
