//! Eingebaute Schriften des Designs „Topografie“: Barlow (Text), Barlow
//! Condensed (Überschriften) und JetBrains Mono (Werte). Alle unter der SIL Open
//! Font License 1.1; Herkunft und Prüfsummen in `assets/schriften/QUELLEN.toml`,
//! die Lizenztexte zeigt der Launcher unter „Einstellungen“ an.
//!
//! egui kennt keine Schriftschnitte; jeder Schnitt ist darum eine eigene
//! Schriftfamilie. Die eingebauten egui-Schriften bleiben als Rückfall für
//! Zeichen dahinter (Pfeile, Häkchen, Emoji).

use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

macro_rules! schrift {
    ($datei:literal) => {
        include_bytes!(concat!("../assets/schriften/", $datei))
    };
}

/// Lizenztexte der eingebauten Schriften (Barlow, JetBrains Mono).
pub const LICENSES: [(&str, &str); 2] = [
    (
        "Barlow, Barlow Condensed",
        include_str!("../assets/schriften/OFL-Barlow.txt"),
    ),
    (
        "JetBrains Mono",
        include_str!("../assets/schriften/OFL-JetBrainsMono.txt"),
    ),
];

/// Text, mittlere Stärke (Barlow Medium).
pub const MEDIUM: &str = "barlow-mittel";
/// Text, halbfett (Barlow SemiBold): Namen in Listen, Knöpfe.
pub const SEMIBOLD: &str = "barlow-halbfett";
/// Überschriften (Barlow Condensed SemiBold).
pub const CONDENSED: &str = "barlow-schmal";
/// Große Überschriften (Barlow Condensed Bold).
pub const CONDENSED_BOLD: &str = "barlow-schmal-fett";
/// Werte, mittlere Stärke (JetBrains Mono Medium).
pub const MONO_MEDIUM: &str = "mono-mittel";

/// Schriftfamilie mit diesem Namen.
pub fn family(name: &'static str) -> FontFamily {
    FontFamily::Name(name.into())
}

/// Meldet die Schriften bei egui an.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(definitions());
}

fn definitions() -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    // Rückfall: alle Schriften, die egui mitbringt (Proportional vor Festbreite).
    let mut fallback: Vec<String> = Vec::new();
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        for name in defs.families.get(&fam).cloned().unwrap_or_default() {
            if !fallback.contains(&name) {
                fallback.push(name);
            }
        }
    }
    let fonts: [(&str, &'static [u8]); 7] = [
        ("Barlow-Regular", schrift!("Barlow-Regular.ttf")),
        ("Barlow-Medium", schrift!("Barlow-Medium.ttf")),
        ("Barlow-SemiBold", schrift!("Barlow-SemiBold.ttf")),
        (
            "BarlowCondensed-SemiBold",
            schrift!("BarlowCondensed-SemiBold.ttf"),
        ),
        ("BarlowCondensed-Bold", schrift!("BarlowCondensed-Bold.ttf")),
        (
            "JetBrainsMono-Regular",
            schrift!("JetBrainsMono-Regular.ttf"),
        ),
        ("JetBrainsMono-Medium", schrift!("JetBrainsMono-Medium.ttf")),
    ];
    for (name, bytes) in fonts {
        defs.font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    let with_fallback = |first: &str| {
        let mut v = vec![first.to_owned()];
        v.extend(fallback.iter().cloned());
        v
    };
    defs.families
        .insert(FontFamily::Proportional, with_fallback("Barlow-Regular"));
    defs.families.insert(
        FontFamily::Monospace,
        with_fallback("JetBrainsMono-Regular"),
    );
    for (fam, font) in [
        (MEDIUM, "Barlow-Medium"),
        (SEMIBOLD, "Barlow-SemiBold"),
        (CONDENSED, "BarlowCondensed-SemiBold"),
        (CONDENSED_BOLD, "BarlowCondensed-Bold"),
        (MONO_MEDIUM, "JetBrainsMono-Medium"),
    ] {
        defs.families.insert(family(fam), with_fallback(font));
    }
    defs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alle_familien_haben_eine_schrift() {
        let defs = definitions();
        for fam in [MEDIUM, SEMIBOLD, CONDENSED, CONDENSED_BOLD, MONO_MEDIUM] {
            let list = &defs.families[&family(fam)];
            assert!(defs.font_data.contains_key(&list[0]), "{fam}");
        }
    }

    #[test]
    fn lizenztexte_sind_ofl() {
        for (_, text) in LICENSES {
            assert!(text.contains("SIL OPEN FONT LICENSE Version 1.1"));
        }
    }
}
