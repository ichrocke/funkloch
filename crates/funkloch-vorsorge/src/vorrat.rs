//! Vorräte: eine Liste von Einträgen in `vorrat.toml`.
//!
//! ```toml
//! [[eintrag]]
//! name = "Trinkwasser"
//! menge = 12
//! einheit = "Liter"
//! kategorie = "Wasser"
//! ort = "Keller"
//! haltbar_bis = "2027-03"
//! notiz = "6 Flaschen je 2 Liter"
//! ```
//!
//! Gelesen wird streng: Unbekannte Felder oder falsche Werte machen die Datei
//! „nicht lesbar“ – dann wird sie angezeigt, aber nie überschrieben (sonst
//! ginge von Hand Ergänztes still verloren).

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::ablage::{Ablage, Ergebnis, Fehler};
use crate::datum::Monat;
use crate::listen::saeubern;

/// Dateiname im Datenordner.
pub const DATEI: &str = "vorrat.toml";
/// Größte Zahl von Einträgen.
pub const MAX_EINTRAEGE: usize = 2000;

/// Ein Vorrat.
#[derive(Debug, Clone, PartialEq)]
pub struct Eintrag {
    /// Was es ist.
    pub name: String,
    /// Menge (≥ 0).
    pub menge: f64,
    /// Einheit, frei („Liter“, „Dosen“ …), kann leer sein.
    pub einheit: String,
    /// Kategorie, frei, kann leer sein.
    pub kategorie: String,
    /// Lagerort, frei, kann leer sein.
    pub ort: String,
    /// Haltbar bis einschließlich dieses Monats.
    pub haltbar: Option<Monat>,
    /// Notiz, kann leer sein.
    pub notiz: String,
}

/// Alle Vorräte in der Reihenfolge der Datei.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Vorrat {
    /// Einträge.
    pub eintraege: Vec<Eintrag>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Datei {
    #[serde(default)]
    eintrag: Vec<Roh>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Roh {
    name: String,
    #[serde(default)]
    menge: f64,
    #[serde(default)]
    einheit: String,
    #[serde(default)]
    kategorie: String,
    #[serde(default)]
    ort: String,
    #[serde(default)]
    haltbar_bis: Option<String>,
    #[serde(default)]
    notiz: String,
}

/// Liest den Text der Datei. Fehler nennen den Grund für den Nutzer.
pub fn lesen(text: &str) -> Result<Vorrat, String> {
    let datei: Datei = toml::from_str(text).map_err(|e| e.to_string())?;
    if datei.eintrag.len() > MAX_EINTRAEGE {
        return Err(format!("mehr als {MAX_EINTRAEGE} Einträge"));
    }
    let mut eintraege = Vec::with_capacity(datei.eintrag.len());
    for (i, r) in datei.eintrag.into_iter().enumerate() {
        let nr = i + 1;
        if !(r.menge.is_finite() && r.menge >= 0.0) {
            return Err(format!("Eintrag {nr}: menge ist keine Zahl ab 0"));
        }
        let haltbar = match r.haltbar_bis.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(s) => Some(Monat::lesen(s).ok_or_else(|| {
                format!(
                    "Eintrag {nr}: haltbar_bis „{s}“ ist kein Monat (erwartet z. B. \"2027-03\")"
                )
            })?),
        };
        eintraege.push(Eintrag {
            name: r.name,
            menge: r.menge,
            einheit: r.einheit,
            kategorie: r.kategorie,
            ort: r.ort,
            haltbar,
            notiz: r.notiz,
        });
    }
    Ok(Vorrat { eintraege })
}

/// TOML-Zeichenkette in Anführungszeichen.
pub fn toml_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// TOML-Zahl: ganze Zahlen ohne Komma, sonst mit Punkt.
pub fn toml_zahl(z: f64) -> String {
    if z.fract() == 0.0 && z.abs() < 1.0e15 {
        format!("{z:.0}")
    } else {
        format!("{z}")
    }
}

/// Text für die Datei.
pub fn schreiben(v: &Vorrat) -> String {
    let mut s = String::from(
        "# Funkloch Vorsorge – Vorräte. Diese Datei darfst du von Hand ändern.\n\
# Felder je Eintrag: name, menge, einheit, kategorie, ort, haltbar_bis, notiz.\n\
# haltbar_bis ist Jahr-Monat, z. B. \"2027-03\" (gilt bis zum Monatsende).\n\
# Achtung: Kommentare gehen verloren, sobald über die Oberfläche gespeichert wird.\n",
    );
    for e in &v.eintraege {
        s.push_str("\n[[eintrag]]\n");
        s.push_str(&format!("name = {}\n", toml_text(&e.name)));
        s.push_str(&format!("menge = {}\n", toml_zahl(e.menge)));
        for (feld, wert) in [
            ("einheit", &e.einheit),
            ("kategorie", &e.kategorie),
            ("ort", &e.ort),
        ] {
            if !wert.is_empty() {
                s.push_str(&format!("{feld} = {}\n", toml_text(wert)));
            }
        }
        if let Some(m) = e.haltbar {
            s.push_str(&format!("haltbar_bis = \"{}\"\n", m.iso()));
        }
        if !e.notiz.is_empty() {
            s.push_str(&format!("notiz = {}\n", toml_text(&e.notiz)));
        }
    }
    s
}

/// Lädt die Vorräte samt Fassung. Gibt es die Datei nicht, ist die Liste leer
/// und die Fassung `""`.
pub fn laden(ab: &Ablage) -> Ergebnis<(Vorrat, String)> {
    match ab.datei_lesen(DATEI)? {
        None => Ok((Vorrat::default(), String::new())),
        Some((text, fassung)) => Ok((lesen(&text).map_err(Fehler::Unlesbar)?, fassung)),
    }
}

/// Ändert die Vorräte in einem Schritt. `fassung`: die Fassung, die der Nutzer
/// gesehen hat (`None` = egal, z. B. beim Anhängen). Lässt sich die Datei
/// nicht lesen, wird nichts geschrieben.
pub fn aendern(
    ab: &Ablage,
    fassung: Option<&str>,
    f: impl FnOnce(&mut Vorrat) -> Ergebnis<()>,
) -> Ergebnis<()> {
    let _g = ab.sperren();
    let (mut v, aktuell) = laden(ab)?;
    if fassung.is_some_and(|f| f != aktuell) {
        return Err(Fehler::Konflikt);
    }
    f(&mut v)?;
    if v.eintraege.len() > MAX_EINTRAEGE {
        return Err(Fehler::ZuGross);
    }
    ab.datei_schreiben(DATEI, &aktuell, &schreiben(&v))
}

/// Baut einen Eintrag aus Formularfeldern. Fehler: Name des Feldes, das nicht passt.
pub fn aus_formular(feld: impl Fn(&str) -> String) -> Result<Eintrag, &'static str> {
    let name = saeubern(&feld("name"));
    if name.is_empty() {
        return Err("name");
    }
    let menge_text = feld("menge");
    let menge = if menge_text.trim().is_empty() {
        0.0
    } else {
        crate::zahl::lesen(&menge_text).ok_or("menge")?
    };
    let haltbar_text = feld("haltbar");
    let haltbar = if haltbar_text.trim().is_empty() {
        None
    } else {
        Some(Monat::lesen(&haltbar_text).ok_or("haltbar")?)
    };
    Ok(Eintrag {
        name,
        menge,
        einheit: saeubern(&feld("einheit")),
        kategorie: saeubern(&feld("kategorie")),
        ort: saeubern(&feld("ort")),
        haltbar,
        notiz: saeubern(&feld("notiz")),
    })
}

/// Reihenfolge der Anzeige.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sortierung {
    /// Früheste Haltbarkeit zuerst, ohne Angabe am Ende.
    Haltbar,
    /// Nach Name.
    Name,
    /// Nach Kategorie, dann Name.
    Kategorie,
    /// Nach Ort, dann Name.
    Ort,
}

impl Sortierung {
    /// Aus dem Abfragewert (`sort=…`); Unbekanntes → Haltbarkeit.
    pub fn lesen(s: &str) -> Self {
        match s {
            "name" => Self::Name,
            "kategorie" => Self::Kategorie,
            "ort" => Self::Ort,
            _ => Self::Haltbar,
        }
    }

    /// Abfragewert.
    pub fn wert(self) -> &'static str {
        match self {
            Self::Haltbar => "haltbar",
            Self::Name => "name",
            Self::Kategorie => "kategorie",
            Self::Ort => "ort",
        }
    }
}

/// Einträge mit ihrer Nummer in der Datei, sortiert für die Anzeige.
pub fn sortiert(v: &Vorrat, s: Sortierung) -> Vec<(usize, &Eintrag)> {
    let mut out: Vec<(usize, &Eintrag)> = v.eintraege.iter().enumerate().collect();
    let klein = |s: &str| s.to_lowercase();
    // Leere Angaben ans Ende.
    let mit_leer = |s: &str| (s.is_empty(), s.to_lowercase());
    out.sort_by(|(_, a), (_, b)| {
        let nach_name = klein(&a.name).cmp(&klein(&b.name));
        match s {
            Sortierung::Haltbar => (a.haltbar.is_none(), a.haltbar)
                .cmp(&(b.haltbar.is_none(), b.haltbar))
                .then(nach_name),
            Sortierung::Name => nach_name,
            Sortierung::Kategorie => mit_leer(&a.kategorie)
                .cmp(&mit_leer(&b.kategorie))
                .then(nach_name),
            Sortierung::Ort => mit_leer(&a.ort).cmp(&mit_leer(&b.ort)).then(nach_name),
        }
    });
    out
}

/// Summe einer Kategorie.
#[derive(Debug, Clone, PartialEq)]
pub struct Summe {
    /// Kategorie (`""` = ohne).
    pub kategorie: String,
    /// Anzahl der Einträge.
    pub anzahl: usize,
    /// Mengen je Einheit (`""` = ohne Einheit), nach Einheit sortiert.
    /// Verschiedene Einheiten werden nicht verrechnet.
    pub mengen: Vec<(String, f64)>,
}

/// Summen je Kategorie und Einheit. Kategorien nach Name, „ohne“ am Ende.
pub fn summen(v: &Vorrat) -> Vec<Summe> {
    let mut gruppen: BTreeMap<(bool, String), (usize, BTreeMap<String, f64>)> = BTreeMap::new();
    for e in &v.eintraege {
        let g = gruppen
            .entry((e.kategorie.is_empty(), e.kategorie.clone()))
            .or_default();
        g.0 += 1;
        *g.1.entry(e.einheit.clone()).or_default() += e.menge;
    }
    gruppen
        .into_iter()
        .map(|((_, kategorie), (anzahl, mengen))| Summe {
            kategorie,
            anzahl,
            mengen: mengen.into_iter().collect(),
        })
        .collect()
}

/// Liter aus Menge und Einheit, wenn die Einheit ein Raummaß ist, das sich
/// ohne Annahmen umrechnen lässt (Liter, Milliliter).
pub fn liter(e: &Eintrag) -> Option<f64> {
    match e.einheit.trim().to_lowercase().as_str() {
        "l" | "liter" | "ltr" | "ltr." => Some(e.menge),
        "ml" | "milliliter" => Some(e.menge / 1000.0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, menge: f64, einheit: &str, kategorie: &str, haltbar: Option<&str>) -> Eintrag {
        Eintrag {
            name: name.into(),
            menge,
            einheit: einheit.into(),
            kategorie: kategorie.into(),
            ort: String::new(),
            haltbar: haltbar.map(|h| Monat::lesen(h).unwrap()),
            notiz: String::new(),
        }
    }

    #[test]
    fn schreiben_und_wieder_lesen() {
        let mut v = Vorrat::default();
        assert_eq!(lesen(&schreiben(&v)).unwrap(), v);
        v.eintraege.push(Eintrag {
            name: "Wasser \"still\" \\ 1,5 l".into(),
            menge: 12.0,
            einheit: "Liter".into(),
            kategorie: "Wasser".into(),
            ort: "Keller, Regal 2".into(),
            haltbar: Monat::lesen("2027-03"),
            notiz: "Zeile\tmit Tab\u{7f} und Ünicode €".into(),
        });
        v.eintraege.push(e("Linsen", 0.5, "kg", "", None));
        let text = schreiben(&v);
        assert!(text.contains("menge = 12\n") && text.contains("menge = 0.5\n"));
        assert!(text.contains("haltbar_bis = \"2027-03\"\n"));
        assert!(!text.contains("ort = \"\""), "leere Felder entfallen");
        assert_eq!(lesen(&text).unwrap(), v);
    }

    #[test]
    fn von_hand_geschrieben() {
        let v = lesen(
            "# mein Vorrat\n[[eintrag]]\nname = 'Reis'\nmenge = 2.5\neinheit = \"kg\"\nhaltbar_bis = \"3/2028\"\n\n[[eintrag]]\nname = \"Kerzen\"\n",
        )
        .unwrap();
        assert_eq!(v.eintraege.len(), 2);
        assert_eq!(v.eintraege[0].haltbar, Monat::lesen("2028-03"));
        assert_eq!(v.eintraege[1].menge, 0.0);
        assert_eq!(lesen("").unwrap(), Vorrat::default());
    }

    #[test]
    fn kaputtes_wird_abgelehnt_mit_grund() {
        for (text, teil) in [
            ("[[eintrag]]\nname = \"a\"\nfarbe = \"rot\"\n", "farbe"),
            ("[[eintrag]]\nmenge = 1\n", "name"),
            ("[[eintrag]]\nname = \"a\"\nmenge = \"viel\"\n", "menge"),
            (
                "[[eintrag]]\nname = \"a\"\nmenge = -1\n",
                "Eintrag 1: menge",
            ),
            (
                "[[eintrag]]\nname = \"a\"\n[[eintrag]]\nname = \"b\"\nhaltbar_bis = \"bald\"\n",
                "Eintrag 2: haltbar_bis",
            ),
            ("[[eintrag]\nname = \"a\"\n", "TOML"),
            ("sonstwas = 1\n", "sonstwas"),
        ] {
            let grund = lesen(text).unwrap_err();
            assert!(grund.contains(teil), "{text:?}: {grund}");
        }
    }

    #[test]
    fn ablage_schuetzt_unlesbare_datei() {
        let d = tempfile::tempdir().unwrap();
        let ab = Ablage::oeffnen(d.path().join("v")).unwrap();
        let (v, fassung) = laden(&ab).unwrap();
        assert!(v.eintraege.is_empty() && fassung.is_empty());
        aendern(&ab, Some(""), |v| {
            v.eintraege.push(e("Wasser", 6.0, "Liter", "Wasser", None));
            Ok(())
        })
        .unwrap();
        let (v, fassung) = laden(&ab).unwrap();
        assert_eq!(v.eintraege.len(), 1);
        // Alte Fassung: Konflikt. Ohne Fassung (Anhängen): geht.
        let r = aendern(&ab, Some(""), |v| {
            v.eintraege.clear();
            Ok(())
        });
        assert!(matches!(r, Err(Fehler::Konflikt)));
        aendern(&ab, None, |v| {
            v.eintraege.push(e("Reis", 1.0, "kg", "", None));
            Ok(())
        })
        .unwrap();
        assert_ne!(laden(&ab).unwrap().1, fassung);

        // Von Hand kaputt gemacht: lesen meldet den Grund, schreiben fasst nichts an.
        let pfad = ab.ordner().join(DATEI);
        let kaputt = "[[eintrag]]\nname = \"a\"\nextra = 1\n";
        std::fs::write(&pfad, kaputt).unwrap();
        assert!(matches!(laden(&ab), Err(Fehler::Unlesbar(g)) if g.contains("extra")));
        let r = aendern(&ab, None, |v| {
            v.eintraege.clear();
            Ok(())
        });
        assert!(matches!(r, Err(Fehler::Unlesbar(_))));
        assert_eq!(std::fs::read_to_string(&pfad).unwrap(), kaputt);
    }

    #[test]
    fn formular() {
        let f = |paare: &'static [(&'static str, &'static str)]| {
            aus_formular(move |n| {
                paare
                    .iter()
                    .find(|(k, _)| *k == n)
                    .map(|(_, v)| v.to_string())
                    .unwrap_or_default()
            })
        };
        let e = f(&[
            ("name", " Nudeln\n"),
            ("menge", "2,5"),
            ("einheit", "kg"),
            ("haltbar", "03/2027"),
        ])
        .unwrap();
        assert_eq!((e.name.as_str(), e.menge), ("Nudeln", 2.5));
        assert_eq!(e.haltbar.unwrap().iso(), "2027-03");
        assert_eq!(f(&[("name", "x")]).unwrap().menge, 0.0);
        assert_eq!(f(&[("name", " ")]), Err("name"));
        assert_eq!(f(&[("name", "x"), ("menge", "viel")]), Err("menge"));
        assert_eq!(f(&[("name", "x"), ("haltbar", "13/2027")]), Err("haltbar"));
    }

    #[test]
    fn sortieren_und_summen() {
        let v = Vorrat {
            eintraege: vec![
                e("Wasser still", 12.0, "Liter", "Wasser", Some("2027-06")),
                e("Bohnen", 4.0, "Dosen", "Lebensmittel", Some("2026-12")),
                e("kerzen", 10.0, "Stück", "", None),
                e("Wasser Kanister", 20.0, "Liter", "Wasser", None),
                e("Apfelsaft", 750.0, "ml", "Wasser", Some("2026-12")),
                e("Reis", 2.0, "kg", "Lebensmittel", Some("2028-01")),
            ],
        };
        let namen = |s| -> Vec<&str> {
            sortiert(&v, s)
                .iter()
                .map(|(_, e)| e.name.as_str())
                .collect()
        };
        assert_eq!(
            namen(Sortierung::Haltbar),
            [
                "Apfelsaft",
                "Bohnen",
                "Wasser still",
                "Reis",
                "kerzen",
                "Wasser Kanister"
            ]
        );
        assert_eq!(
            namen(Sortierung::Name)[..3],
            ["Apfelsaft", "Bohnen", "kerzen"]
        );
        assert_eq!(
            namen(Sortierung::Kategorie)[5],
            "kerzen",
            "ohne Kategorie am Ende"
        );
        // Die Nummer bleibt die Stelle in der Datei.
        assert_eq!(sortiert(&v, Sortierung::Haltbar)[0].0, 4);
        assert_eq!(Sortierung::lesen("ort"), Sortierung::Ort);
        assert_eq!(Sortierung::lesen("quatsch").wert(), "haltbar");

        let s = summen(&v);
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].kategorie, "Lebensmittel");
        assert_eq!(
            s[0].mengen,
            [("Dosen".to_string(), 4.0), ("kg".to_string(), 2.0)]
        );
        assert_eq!((s[1].kategorie.as_str(), s[1].anzahl), ("Wasser", 3));
        assert_eq!(
            s[1].mengen,
            [("Liter".to_string(), 32.0), ("ml".to_string(), 750.0)]
        );
        assert_eq!(s[2].kategorie, "");

        assert_eq!(liter(&v.eintraege[0]), Some(12.0));
        assert_eq!(liter(&v.eintraege[4]), Some(0.75));
        assert_eq!(liter(&v.eintraege[1]), None);
    }
}
