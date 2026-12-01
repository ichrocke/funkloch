//! Entfernung und Richtung zwischen Punkten (Werkzeug „Messen“).
//!
//! Gerechnet wird auf einer Kugel mit dem mittleren Erdradius
//! R₁ = 6 371 008,8 m (IUGG; Moritz, „Geodetic Reference System 1980“,
//! Bull. Géodésique 54, 1980): Großkreisentfernung mit der Haversine-Formel,
//! Anfangsrichtung (rechtweisend, also zu geografisch Nord) mit
//! θ = atan2(sin Δλ · cos φ₂, cos φ₁ · sin φ₂ − sin φ₁ · cos φ₂ · cos Δλ)
//! (beide z. B. in E. Williams, „Aviation Formulary V1.47“, Abschnitt
//! „Distance between points“ / „Course between points“).
//!
//! Genauigkeit: Gegenüber dem Ellipsoid WGS84 weicht die Kugel-Entfernung um
//! höchstens etwa 0,5 % ab (meist weniger als 0,3 %), die Richtung um
//! Bruchteile eines Grads – für eine Karte zum Planen genügt das. Die
//! **Missweisung** (Unterschied zu magnetisch Nord) wird bewusst nicht
//! berechnet: Sie hängt von Ort und Jahr ab.

/// Mittlerer Erdradius R₁ (IUGG) in Metern.
pub const ERDRADIUS: f64 = 6_371_008.8;

/// Höchstens so viele Punkte je Messung.
pub const MAX_PUNKTE: usize = 200;

/// Zentriwinkel zwischen zwei Punkten (Grad) in Radiant (Haversine).
pub fn zentriwinkel(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (p1, p2) = (a.0.to_radians(), b.0.to_radians());
    let dp = p2 - p1;
    let dl = (b.1 - a.1).to_radians();
    let h = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * h.sqrt().min(1.0).asin()
}

/// Großkreisentfernung in Metern.
pub fn entfernung(a: (f64, f64), b: (f64, f64)) -> f64 {
    ERDRADIUS * zentriwinkel(a, b)
}

/// Anfangsrichtung von `a` nach `b` in Grad (0 ≤ θ < 360, rechtweisend).
pub fn peilung(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (p1, p2) = (a.0.to_radians(), b.0.to_radians());
    let dl = (b.1 - a.1).to_radians();
    let y = dl.sin() * p2.cos();
    let x = p1.cos() * p2.sin() - p1.sin() * p2.cos() * dl.cos();
    let t = y.atan2(x).to_degrees().rem_euclid(360.0);
    if t >= 360.0 {
        0.0
    } else {
        t
    }
}

/// Himmelsrichtung (16 Striche, deutsch: N, NNO, NO, ONO, O, …).
pub fn himmelsrichtung(grad: f64) -> &'static str {
    const R: [&str; 16] = [
        "N", "NNO", "NO", "ONO", "O", "OSO", "SO", "SSO", "S", "SSW", "SW", "WSW", "W", "WNW",
        "NW", "NNW",
    ];
    R[((grad.rem_euclid(360.0) / 22.5).round() as usize) % 16]
}

/// Entfernung lesbar: unter 1 km in Metern, sonst km mit sinnvoller Rundung
/// (3 gültige Stellen, ab 1000 km ganze km). Dezimalkomma, schmales Leerzeichen
/// als Tausendertrenner.
pub fn entfernung_text(m: f64) -> String {
    let komma = |s: String| s.replace('.', ",");
    if m < 1000.0 {
        let gerundet = if m < 100.0 {
            m.round()
        } else {
            (m / 5.0).round() * 5.0
        };
        if gerundet >= 1000.0 {
            return "1,00 km".into();
        }
        format!("{gerundet:.0} m")
    } else {
        let km = m / 1000.0;
        if km < 9.995 {
            komma(format!("{km:.2} km"))
        } else if km < 99.95 {
            komma(format!("{km:.1} km"))
        } else {
            let ganz = km.round() as u64;
            let s = ganz.to_string();
            let mut out = String::new();
            for (i, c) in s.chars().enumerate() {
                if i > 0 && (s.len() - i).is_multiple_of(3) {
                    out.push('\u{202F}');
                }
                out.push(c);
            }
            format!("{out} km")
        }
    }
}

/// Richtung als ganze Grad: 359,6° → „0°“.
pub fn peilung_grad(t: f64) -> u16 {
    (t.round() as u16) % 360
}

/// Liest „lat,lon;lat,lon;…“. `None` bei Unsinn oder zu vielen Punkten.
pub fn punkte_lesen(s: &str) -> Option<Vec<(f64, f64)>> {
    let mut v = Vec::new();
    for teil in s.split(';').filter(|t| !t.trim().is_empty()) {
        if v.len() >= MAX_PUNKTE {
            return None;
        }
        let (a, b) = teil.split_once(',')?;
        let (lat, lon) = (a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?);
        if !lat.is_finite() || !lon.is_finite() || lat.abs() > 90.0 || lon.abs() > 180.0 {
            return None;
        }
        v.push((lat, lon));
    }
    Some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// E. Williams, Aviation Formulary V1.47 (edwilliams.org/avform147.htm),
    /// Beispiel LAX (33°57′ N, 118°24′ W) → JFK (40°38′ N, 73°47′ W):
    /// d = 0,623585 rad (= 2144 nm), Anfangskurs 1,150035 rad (= 66°).
    #[test]
    fn referenz_williams_lax_jfk() {
        let lax = (33.0 + 57.0 / 60.0, -(118.0 + 24.0 / 60.0));
        let jfk = (40.0 + 38.0 / 60.0, -(73.0 + 47.0 / 60.0));
        let d = zentriwinkel(lax, jfk);
        assert!((d - 0.623585).abs() < 5e-7, "{d}");
        let nm = d * 180.0 * 60.0 / std::f64::consts::PI;
        assert_eq!(nm.round(), 2144.0);
        let t = peilung(lax, jfk).to_radians();
        assert!((t - 1.150035).abs() < 5e-7, "{t}");
        assert_eq!(peilung_grad(peilung(lax, jfk)), 66);
        assert_eq!(himmelsrichtung(peilung(lax, jfk)), "ONO");
    }

    /// C. Veness, geodesy-Bibliothek, test/latlon-spherical-tests.js:
    /// Cambridge (52.205, 0.119) → Paris (48.857, 2.351) mit R = 6371 km:
    /// 404279 m, Anfangsrichtung 156,2°, zurück 337,9°.
    #[test]
    fn referenz_veness_cambridge_paris() {
        let cam = (52.205, 0.119);
        let par = (48.857, 2.351);
        assert_eq!((zentriwinkel(cam, par) * 6_371_000.0).round(), 404_279.0);
        assert_eq!(format!("{:.1}", peilung(cam, par)), "156.2");
        assert_eq!(format!("{:.1}", peilung(par, cam)), "337.9");
        assert_eq!(himmelsrichtung(156.2), "SSO");
    }

    #[test]
    fn sonderfaelle() {
        // Gleicher Punkt, Gegenpunkt, Pole, Datumsgrenze
        assert_eq!(entfernung((10.0, 10.0), (10.0, 10.0)), 0.0);
        let halb = std::f64::consts::PI * ERDRADIUS;
        assert!((entfernung((0.0, 0.0), (0.0, 180.0)) - halb).abs() < 1e-6);
        assert!(
            (entfernung((0.0, 179.5), (0.0, -179.5)) - ERDRADIUS * 1f64.to_radians()).abs() < 1e-6
        );
        assert_eq!(peilung((0.0, 179.5), (0.0, -179.5)), 90.0);
        assert_eq!(peilung((10.0, 0.0), (20.0, 0.0)), 0.0);
        assert_eq!(peilung((10.0, 0.0), (0.0, 0.0)), 180.0);
        assert_eq!(peilung((0.0, 10.0), (0.0, 0.0)), 270.0);
        assert_eq!(peilung_grad(359.6), 0);
        assert_eq!(himmelsrichtung(359.0), "N");
        assert_eq!(himmelsrichtung(11.24), "N");
        assert_eq!(himmelsrichtung(11.26), "NNO");
        assert_eq!(himmelsrichtung(270.0), "W");
        assert_eq!(himmelsrichtung(225.0), "SW");
    }

    #[test]
    fn texte() {
        assert_eq!(entfernung_text(0.0), "0 m");
        assert_eq!(entfernung_text(87.4), "87 m");
        assert_eq!(entfernung_text(642.0), "640 m");
        assert_eq!(entfernung_text(998.0), "1,00 km");
        assert_eq!(entfernung_text(1234.0), "1,23 km");
        assert_eq!(entfernung_text(9996.0), "10,0 km");
        assert_eq!(entfernung_text(45_678.0), "45,7 km");
        assert_eq!(entfernung_text(404_279.0), "404 km");
        assert_eq!(entfernung_text(3_970_000.0), "3\u{202F}970 km");
    }

    #[test]
    fn punkte() {
        assert_eq!(
            punkte_lesen("52,8;53,9").unwrap(),
            vec![(52.0, 8.0), (53.0, 9.0)]
        );
        assert_eq!(punkte_lesen("").unwrap(), vec![]);
        assert!(punkte_lesen("91,0").is_none());
        assert!(punkte_lesen("1;2").is_none());
        assert!(punkte_lesen("NaN,1").is_none());
        let viele = vec!["1,1"; MAX_PUNKTE + 1].join(";");
        assert!(punkte_lesen(&viele).is_none());
    }
}
