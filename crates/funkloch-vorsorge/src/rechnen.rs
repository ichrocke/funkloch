//! Die Rechnungen der beiden Rechner – reine Funktionen ohne Ein-/Ausgabe.
//! Die Oberfläche zeigt nur an, was hier herauskommt, und schreibt die
//! Rechnung Schritt für Schritt dazu.
//!
//! Richtwerte (Vorgaben der Formulare, alle einstellbar) stehen als
//! Konstanten hier, damit sie an einer Stelle zu prüfen sind.

/// Richtwert: Liter Wasser je Person und Tag zum Trinken und Kochen.
pub const TRINKEN_LITER: f64 = 2.0;
/// Richtwert: Liter Wasser je Person und Tag für sparsame Hygiene.
pub const HYGIENE_LITER: f64 = 2.0;
/// Richtwert: Zahl der Tage, für die gerechnet wird.
pub const TAGE: f64 = 10.0;
/// Richtwert: Abschlag in Prozent für Verluste beim Entladen und Wandeln.
pub const ABSCHLAG_PROZENT: f64 = 20.0;
/// Richtwert: Zellspannung in Volt, auf die sich mAh-Angaben meist beziehen.
pub const ZELLSPANNUNG_VOLT: f64 = 3.7;

/// Eingaben des Wasser-Rechners.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WasserEingabe {
    /// Zahl der Personen.
    pub personen: f64,
    /// Zahl der Tage.
    pub tage: f64,
    /// Liter je Person und Tag zum Trinken und Kochen.
    pub trinken: f64,
    /// Liter je Person und Tag für Hygiene.
    pub hygiene: f64,
}

/// Bedarf in Litern.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WasserBedarf {
    /// Trinken und Kochen über alle Tage.
    pub trinken: f64,
    /// Hygiene über alle Tage.
    pub hygiene: f64,
    /// Beides zusammen.
    pub gesamt: f64,
    /// Beides zusammen an einem Tag.
    pub je_tag: f64,
    /// Nur Trinken und Kochen an einem Tag.
    pub trinken_je_tag: f64,
}

/// Bedarf = Personen × Tage × Liter je Person und Tag, getrennt nach Zweck.
pub fn wasser(e: WasserEingabe) -> WasserBedarf {
    let trinken_je_tag = e.personen * e.trinken;
    let je_tag = e.personen * (e.trinken + e.hygiene);
    WasserBedarf {
        trinken: trinken_je_tag * e.tage,
        hygiene: e.personen * e.hygiene * e.tage,
        gesamt: je_tag * e.tage,
        je_tag,
        trinken_je_tag,
    }
}

/// Vergleich des Bedarfs mit einem Vorrat in Litern.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WasserVergleich {
    /// Was fehlt (0, wenn der Vorrat reicht).
    pub fehlt: f64,
    /// Was übrig bleibt (0, wenn etwas fehlt).
    pub uebrig: f64,
    /// Tage, die der Vorrat bei vollem Verbrauch reicht (`None` ohne Verbrauch).
    pub tage: Option<f64>,
    /// Tage, die er nur zum Trinken und Kochen reicht.
    pub tage_trinken: Option<f64>,
}

/// Vergleicht den Bedarf mit `vorrat` Litern.
pub fn wasser_vergleich(b: &WasserBedarf, vorrat: f64) -> WasserVergleich {
    WasserVergleich {
        fehlt: (b.gesamt - vorrat).max(0.0),
        uebrig: (vorrat - b.gesamt).max(0.0),
        tage: teilen(vorrat, b.je_tag),
        tage_trinken: teilen(vorrat, b.trinken_je_tag),
    }
}

/// `a / b`, wenn `b` größer als 0 ist.
pub fn teilen(a: f64, b: f64) -> Option<f64> {
    (b > 0.0).then(|| a / b)
}

/// Ein Stromverbraucher.
#[derive(Debug, Clone, PartialEq)]
pub struct Geraet {
    /// Bezeichnung.
    pub name: String,
    /// Leistung in Watt.
    pub watt: f64,
    /// Betrieb in Stunden je Tag (0–24).
    pub stunden: f64,
}

impl Geraet {
    /// Wattstunden je Tag = Watt × Stunden je Tag.
    pub fn wh_je_tag(&self) -> f64 {
        self.watt * self.stunden
    }
}

/// Bedarf aller Geräte in Wattstunden je Tag.
pub fn wh_je_tag(geraete: &[Geraet]) -> f64 {
    geraete.iter().map(Geraet::wh_je_tag).sum()
}

/// Wattstunden aus Milliamperestunden und Volt: mAh × V ÷ 1000.
pub fn wh_aus_mah(mah: f64, volt: f64) -> f64 {
    mah * volt / 1000.0
}

/// Nutzbare Energie nach einem Abschlag in Prozent (auf 0–100 begrenzt).
pub fn nutzbar(wh: f64, abschlag_prozent: f64) -> f64 {
    wh * (1.0 - abschlag_prozent.clamp(0.0, 100.0) / 100.0)
}

/// Laufzeit eines Stromerzeugers in Stunden: Tankinhalt ÷ Verbrauch je Stunde.
pub fn laufzeit_stunden(tank_liter: f64, liter_je_stunde: f64) -> Option<f64> {
    teilen(tank_liter, liter_je_stunde)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nah(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn wasserbedarf() {
        let b = wasser(WasserEingabe {
            personen: 3.0,
            tage: 10.0,
            trinken: 2.0,
            hygiene: 1.5,
        });
        assert!(nah(b.trinken, 60.0) && nah(b.hygiene, 45.0) && nah(b.gesamt, 105.0));
        assert!(nah(b.je_tag, 10.5) && nah(b.trinken_je_tag, 6.0));
        assert!(nah(b.trinken + b.hygiene, b.gesamt));

        // Vorrat zu klein.
        let v = wasser_vergleich(&b, 42.0);
        assert!(nah(v.fehlt, 63.0) && nah(v.uebrig, 0.0));
        assert!(nah(v.tage.unwrap(), 4.0) && nah(v.tage_trinken.unwrap(), 7.0));
        // Vorrat genau passend und größer.
        let v = wasser_vergleich(&b, 105.0);
        assert!(nah(v.fehlt, 0.0) && nah(v.uebrig, 0.0) && nah(v.tage.unwrap(), 10.0));
        let v = wasser_vergleich(&b, 120.0);
        assert!(nah(v.fehlt, 0.0) && nah(v.uebrig, 15.0));

        // Ohne Verbrauch gibt es keine Reichweite (keine Division durch 0).
        let null = wasser(WasserEingabe {
            personen: 0.0,
            tage: 10.0,
            trinken: 2.0,
            hygiene: 2.0,
        });
        assert!(nah(null.gesamt, 0.0));
        let v = wasser_vergleich(&null, 10.0);
        assert_eq!((v.tage, v.tage_trinken), (None, None));
        // Nur Trinken: Hygiene 0.
        let b = wasser(WasserEingabe {
            personen: 1.0,
            tage: 3.0,
            trinken: TRINKEN_LITER,
            hygiene: 0.0,
        });
        assert!(nah(b.gesamt, 6.0) && nah(b.hygiene, 0.0));
    }

    #[test]
    fn energiebedarf_und_akku() {
        let g = |name: &str, watt, stunden| Geraet {
            name: name.into(),
            watt,
            stunden,
        };
        let geraete = [
            g("Radio", 3.0, 4.0),
            g("Lampe", 5.0, 5.0),
            g("Telefon laden", 10.0, 1.5),
        ];
        assert!(nah(geraete[2].wh_je_tag(), 15.0));
        assert!(nah(wh_je_tag(&geraete), 52.0));
        assert!(nah(wh_je_tag(&[]), 0.0));

        // 20 000 mAh bei 3,7 V sind 74 Wh, nicht 100 Wh (5 V).
        assert!(nah(wh_aus_mah(20_000.0, ZELLSPANNUNG_VOLT), 74.0));
        assert!(nah(wh_aus_mah(20_000.0, 5.0), 100.0));
        assert!(nah(nutzbar(74.0, ABSCHLAG_PROZENT), 59.2));
        assert!(nah(nutzbar(100.0, 0.0), 100.0));
        assert!(nah(nutzbar(100.0, 100.0), 0.0));
        assert!(
            nah(nutzbar(100.0, 250.0), 0.0),
            "Abschlag über 100 % zählt als 100 %"
        );
        assert!(nah(nutzbar(100.0, -5.0), 100.0));

        let tage = teilen(nutzbar(74.0, 20.0), wh_je_tag(&geraete)).unwrap();
        assert!(nah(tage, 59.2 / 52.0));
        assert_eq!(teilen(59.2, 0.0), None, "ohne Geräte keine Reichweite");
    }

    #[test]
    fn stromerzeuger() {
        assert!(nah(laufzeit_stunden(4.0, 0.5).unwrap(), 8.0));
        assert!(nah(laufzeit_stunden(0.0, 0.5).unwrap(), 0.0));
        assert_eq!(laufzeit_stunden(4.0, 0.0), None);
        // 8 Stunden Laufzeit bei 3 Stunden Betrieb je Tag.
        let tage = teilen(laufzeit_stunden(4.0, 0.5).unwrap(), 3.0).unwrap();
        assert!(nah(tage, 8.0 / 3.0));
    }
}
