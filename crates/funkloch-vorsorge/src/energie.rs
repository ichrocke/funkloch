//! Geräteliste des Energie-Rechners in `energie.toml`.
//!
//! ```toml
//! [[geraet]]
//! name = "Radio"
//! watt = 3
//! stunden_je_tag = 4
//! ```
//!
//! Gelesen wird streng wie bei den Vorräten: Was sich nicht lesen lässt, wird
//! gemeldet und nie überschrieben.

use serde::Deserialize;

use crate::ablage::{Ablage, Ergebnis, Fehler};
use crate::listen::saeubern;
use crate::rechnen::Geraet;
use crate::vorrat::{toml_text, toml_zahl};
use crate::zahl;

/// Dateiname im Datenordner.
pub const DATEI: &str = "energie.toml";
/// Größte Zahl von Geräten.
pub const MAX_GERAETE: usize = 200;
/// Größte Leistung eines Geräts in Watt.
pub const MAX_WATT: f64 = 100_000.0;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Datei {
    #[serde(default)]
    geraet: Vec<Roh>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Roh {
    name: String,
    watt: f64,
    stunden_je_tag: f64,
}

fn gueltig(watt: f64, stunden: f64) -> bool {
    (0.0..=MAX_WATT).contains(&watt) && (0.0..=24.0).contains(&stunden)
}

/// Liest den Text der Datei. Fehler nennen den Grund für den Nutzer.
pub fn lesen(text: &str) -> Result<Vec<Geraet>, String> {
    let datei: Datei = toml::from_str(text).map_err(|e| e.to_string())?;
    if datei.geraet.len() > MAX_GERAETE {
        return Err(format!("mehr als {MAX_GERAETE} Geräte"));
    }
    datei
        .geraet
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            if !gueltig(r.watt, r.stunden_je_tag) {
                return Err(format!(
                    "Gerät {}: watt muss zwischen 0 und {MAX_WATT} liegen, stunden_je_tag zwischen 0 und 24",
                    i + 1
                ));
            }
            Ok(Geraet {
                name: r.name,
                watt: r.watt,
                stunden: r.stunden_je_tag,
            })
        })
        .collect()
}

/// Text für die Datei.
pub fn schreiben(geraete: &[Geraet]) -> String {
    let mut s = String::from(
        "# Funkloch Vorsorge – Geräte für den Energie-Rechner. Diese Datei darfst du von Hand ändern.\n\
# Felder je Gerät: name, watt, stunden_je_tag (0 bis 24).\n\
# Achtung: Kommentare gehen verloren, sobald über die Oberfläche gespeichert wird.\n",
    );
    for g in geraete {
        s.push_str(&format!(
            "\n[[geraet]]\nname = {}\nwatt = {}\nstunden_je_tag = {}\n",
            toml_text(&g.name),
            toml_zahl(g.watt),
            toml_zahl(g.stunden)
        ));
    }
    s
}

/// Lädt die Geräte samt Fassung; ohne Datei ist die Liste leer.
pub fn laden(ab: &Ablage) -> Ergebnis<(Vec<Geraet>, String)> {
    match ab.datei_lesen(DATEI)? {
        None => Ok((Vec::new(), String::new())),
        Some((text, fassung)) => Ok((lesen(&text).map_err(Fehler::Unlesbar)?, fassung)),
    }
}

/// Ändert die Geräteliste in einem Schritt (`fassung` wie bei den Vorräten).
pub fn aendern(
    ab: &Ablage,
    fassung: Option<&str>,
    f: impl FnOnce(&mut Vec<Geraet>) -> Ergebnis<()>,
) -> Ergebnis<()> {
    let _g = ab.sperren();
    let (mut geraete, aktuell) = laden(ab)?;
    if fassung.is_some_and(|f| f != aktuell) {
        return Err(Fehler::Konflikt);
    }
    f(&mut geraete)?;
    if geraete.len() > MAX_GERAETE {
        return Err(Fehler::ZuGross);
    }
    ab.datei_schreiben(DATEI, &aktuell, &schreiben(&geraete))
}

/// Baut ein Gerät aus Formularfeldern. Fehler: Name des Feldes, das nicht passt.
pub fn aus_formular(feld: impl Fn(&str) -> String) -> Result<Geraet, &'static str> {
    let name = saeubern(&feld("name"));
    if name.is_empty() {
        return Err("name");
    }
    let watt = zahl::lesen(&feld("watt")).ok_or("watt")?;
    let stunden = zahl::lesen(&feld("stunden")).ok_or("stunden")?;
    if !(0.0..=MAX_WATT).contains(&watt) {
        return Err("watt");
    }
    if !(0.0..=24.0).contains(&stunden) {
        return Err("stunden");
    }
    Ok(Geraet {
        name,
        watt,
        stunden,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schreiben_lesen_und_kaputtes() {
        let geraete = vec![
            Geraet {
                name: "Radio \"klein\"".into(),
                watt: 3.0,
                stunden: 4.0,
            },
            Geraet {
                name: "Kühlbox".into(),
                watt: 45.5,
                stunden: 0.25,
            },
        ];
        let text = schreiben(&geraete);
        assert!(text.contains("watt = 45.5\nstunden_je_tag = 0.25\n"));
        assert_eq!(lesen(&text).unwrap(), geraete);
        assert!(lesen("").unwrap().is_empty());
        for (text, teil) in [
            ("[[geraet]]\nname = \"a\"\nwatt = 5\n", "stunden_je_tag"),
            (
                "[[geraet]]\nname = \"a\"\nwatt = 5\nstunden_je_tag = 25\n",
                "Gerät 1",
            ),
            (
                "[[geraet]]\nname = \"a\"\nwatt = -5\nstunden_je_tag = 2\n",
                "Gerät 1",
            ),
            (
                "[[geraet]]\nname = \"a\"\nwatt = 5\nstunden_je_tag = 2\nfarbe = 1\n",
                "farbe",
            ),
        ] {
            let grund = lesen(text).unwrap_err();
            assert!(grund.contains(teil), "{text:?}: {grund}");
        }
    }

    #[test]
    fn formular_und_ablage() {
        let f = |paare: &'static [(&'static str, &'static str)]| {
            aus_formular(move |n| {
                paare
                    .iter()
                    .find(|(k, _)| *k == n)
                    .map(|(_, v)| v.to_string())
                    .unwrap_or_default()
            })
        };
        let g = f(&[("name", "Lampe"), ("watt", "4,5"), ("stunden", "6")]).unwrap();
        assert_eq!((g.watt, g.stunden), (4.5, 6.0));
        assert_eq!(
            f(&[("name", ""), ("watt", "1"), ("stunden", "1")]),
            Err("name")
        );
        assert_eq!(
            f(&[("name", "x"), ("watt", ""), ("stunden", "1")]),
            Err("watt")
        );
        assert_eq!(
            f(&[("name", "x"), ("watt", "1"), ("stunden", "25")]),
            Err("stunden")
        );

        let d = tempfile::tempdir().unwrap();
        let ab = Ablage::oeffnen(d.path().join("v")).unwrap();
        aendern(&ab, None, |l| {
            l.push(g.clone());
            Ok(())
        })
        .unwrap();
        let (liste, fassung) = laden(&ab).unwrap();
        assert_eq!(liste, [g]);
        assert!(matches!(
            aendern(&ab, Some("alt"), |l| {
                l.clear();
                Ok(())
            }),
            Err(Fehler::Konflikt)
        ));
        let pfad = ab.ordner().join(DATEI);
        std::fs::write(&pfad, "kaputt").unwrap();
        assert!(matches!(laden(&ab), Err(Fehler::Unlesbar(_))));
        assert!(aendern(&ab, Some(&fassung), |l| {
            l.clear();
            Ok(())
        })
        .is_err());
        assert_eq!(std::fs::read_to_string(&pfad).unwrap(), "kaputt");
    }
}
