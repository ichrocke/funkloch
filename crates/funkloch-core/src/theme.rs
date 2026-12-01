//! Design („Topografie“): Farben, Schriftgrößen und Maße aus `design/theme.toml`.
//!
//! `design/theme.toml` ist die **einzige** Quelle für das Aussehen. Sie wird
//! beim Bauen eingebettet ([`builtin`]); die Webseite bekommt daraus
//! `site/theme.css` ([`css`], Werkzeug: `funkloch-pack theme-css`).
//!
//! Ein Fehler in der Datei fällt in den Tests auf (Hex-Farben, Kontrast,
//! Abgleich mit `site/theme.css`), nicht erst beim Nutzer.

use std::fmt;
use std::sync::OnceLock;

use serde::de::{self, Deserializer};
use serde::Deserialize;

/// Die eingebettete Design-Datei.
pub const THEME_TOML: &str = include_str!("../../../design/theme.toml");

/// Eine Farbe als Hex-Wert `#RRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    /// Liest `#RRGGBB`.
    pub fn parse(s: &str) -> Option<Self> {
        let h = s.strip_prefix('#')?;
        if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let v = u32::from_str_radix(h, 16).ok()?;
        Some(Self([(v >> 16) as u8, (v >> 8) as u8, v as u8]))
    }

    /// Relative Helligkeit nach WCAG 2.
    pub fn luminance(self) -> f64 {
        let lin = |c: u8| {
            let c = f64::from(c) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(self.0[0]) + 0.7152 * lin(self.0[1]) + 0.0722 * lin(self.0[2])
    }

    /// Kontrastverhältnis zweier Farben (1 bis 21), WCAG 2.
    pub fn contrast(self, other: Rgb) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        let (hi, lo) = if a >= b { (a, b) } else { (b, a) };
        (hi + 0.05) / (lo + 0.05)
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.0[0], self.0[1], self.0[2])
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Rgb::parse(&s)
            .ok_or_else(|| de::Error::custom(format!("keine Farbe der Form #RRGGBB: {s}")))
    }
}

/// Die Farben für einen Modus (hell oder dunkel), nach Aufgabe benannt.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Palette {
    /// Seitengrund.
    pub bg: Rgb,
    /// Flächen: Listeneinträge, Eingabefelder.
    pub surface: Rgb,
    /// Haupttext.
    pub text: Rgb,
    /// Nebentext.
    pub muted: Rgb,
    /// Trennlinien, Rahmen.
    pub line: Rgb,
    /// Akzent: Hauptaktion, aktiver Reiter, Links.
    pub accent: Rgb,
    /// Text auf Akzentfläche.
    pub on_accent: Rgb,
    /// Fehler und Warnungen.
    pub warn: Rgb,
    /// Optional: Füllfarbe für Hauptknöpfe und Balken, wenn sie von `accent`
    /// (Text, Symbole, aktiver Bereich) abweichen soll. Fehlt sie, gilt `accent`.
    #[serde(default)]
    pub accent_fill: Option<Rgb>,
    /// Optional: Text auf `accent_fill`. Fehlt sie, gilt `on_accent`.
    #[serde(default)]
    pub on_accent_fill: Option<Rgb>,
}

impl Palette {
    /// Füllfarbe für Hauptknöpfe und Balken (`accent_fill`, sonst `accent`).
    pub fn fill(&self) -> Rgb {
        self.accent_fill.unwrap_or(self.accent)
    }

    /// Text auf der Füllfarbe (`on_accent_fill`, sonst `on_accent`).
    pub fn on_fill(&self) -> Rgb {
        self.on_accent_fill.unwrap_or(self.on_accent)
    }
}

/// Schriften und Größen (in px).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fonts {
    /// Schriftfamilie der Webseite (Proportional).
    pub sans: String,
    /// Schriftfamilie der Webseite (Festbreite).
    pub mono: String,
    /// Nebentext, Werte.
    pub size_small: u32,
    /// Fließtext.
    pub size_body: u32,
    /// Abschnittsüberschrift.
    pub size_h2: u32,
    /// Seitentitel.
    pub size_h1: u32,
}

/// Formen und Abstände (in px).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shape {
    /// Eckenrundung.
    pub radius: u32,
    /// Linienstärke.
    pub line_width: u32,
    /// Grundabstand; alle Abstände sind Vielfache davon.
    pub space: u32,
    /// Größte Textbreite der Webseite.
    pub content_max: u32,
}

/// Das ganze Design.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    /// Name des Designs.
    pub name: String,
    /// Farben im hellen Modus.
    pub light: Palette,
    /// Farben im dunklen Modus.
    pub dark: Palette,
    /// Schriften.
    pub font: Fonts,
    /// Formen und Abstände.
    pub shape: Shape,
}

impl Theme {
    /// Liest ein Design aus TOML-Text.
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }
}

/// Das eingebaute Design. Die Datei wird in den Tests geprüft; ein Fehler
/// kann deshalb nur beim Entwickeln auftreten, nicht beim Nutzer.
pub fn builtin() -> &'static Theme {
    static THEME: OnceLock<Theme> = OnceLock::new();
    THEME.get_or_init(|| {
        Theme::parse(THEME_TOML).expect("design/theme.toml ist gültig (siehe Tests)")
    })
}

/// Befehl, mit dem `site/theme.css` neu erzeugt wird.
pub const CSS_COMMAND: &str =
    "cargo run -p funkloch-pack -- theme-css design/theme.toml > site/theme.css";

/// Erzeugt den Inhalt von `site/theme.css` (nur CSS-Variablen).
pub fn css(t: &Theme) -> String {
    fn colors(out: &mut String, p: &Palette) {
        for (name, c) in [
            ("bg", p.bg),
            ("surface", p.surface),
            ("text", p.text),
            ("muted", p.muted),
            ("line", p.line),
            ("accent", p.accent),
            ("on-accent", p.on_accent),
            ("accent-fill", p.fill()),
            ("on-accent-fill", p.on_fill()),
            ("warn", p.warn),
        ] {
            out.push_str(&format!("--{name}:{c};\n"));
        }
    }
    let mut out =
        String::from("/* Erzeugt aus design/theme.toml – nicht von Hand ändern. */\n:root{\n");
    colors(&mut out, &t.light);
    out.push_str(&format!("--font-sans:{};\n", t.font.sans));
    out.push_str(&format!("--font-mono:{};\n", t.font.mono));
    for (name, v) in [
        ("size-small", t.font.size_small),
        ("size-body", t.font.size_body),
        ("size-h2", t.font.size_h2),
        ("size-h1", t.font.size_h1),
        ("radius", t.shape.radius),
        ("line-width", t.shape.line_width),
        ("space", t.shape.space),
        ("content-max", t.shape.content_max),
    ] {
        out.push_str(&format!("--{name}:{v}px;\n"));
    }
    out.push_str("}\n@media (prefers-color-scheme: dark){\n:root{\n");
    colors(&mut out, &t.dark);
    out.push_str("}\n}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_theme_parses() {
        let t = Theme::parse(THEME_TOML).expect("theme.toml muss gültig sein");
        assert_eq!(t.name, "Topografie");
        assert_eq!(t.light.accent.to_string(), "#A84300");
        assert_eq!(t.dark.bg.to_string(), "#10262B");
        assert!(t.shape.space > 0 && t.shape.line_width > 0);
        assert!(t.font.size_small < t.font.size_body);
        assert!(t.font.size_body < t.font.size_h2 && t.font.size_h2 < t.font.size_h1);
    }

    #[test]
    fn fill_falls_back_to_accent() {
        let t = builtin();
        assert_eq!(t.light.fill().to_string(), "#FF8A3D");
        assert_eq!(t.light.on_fill().to_string(), "#10262B");
        let without = THEME_TOML
            .lines()
            .filter(|l| {
                !l.trim_start().starts_with("accent_fill")
                    && !l.trim_start().starts_with("on_accent_fill")
            })
            .collect::<Vec<_>>()
            .join("\n");
        let t = Theme::parse(&without).unwrap();
        assert_eq!(t.light.fill(), t.light.accent);
        assert_eq!(t.light.on_fill(), t.light.on_accent);
    }

    #[test]
    fn bad_hex_is_an_error() {
        let bad = THEME_TOML.replacen("#EDF1EC", "EDF1EC", 1);
        assert!(Theme::parse(&bad).is_err());
        let bad = THEME_TOML.replacen("#EDF1EC", "#EDF1E", 1);
        assert!(Theme::parse(&bad).is_err());
        let bad = THEME_TOML.replacen("#EDF1EC", "#GGGGGG", 1);
        assert!(Theme::parse(&bad).is_err());
    }

    #[test]
    fn contrast_math() {
        let black = Rgb::parse("#000000").unwrap();
        let white = Rgb::parse("#FFFFFF").unwrap();
        assert!((black.contrast(white) - 21.0).abs() < 1e-9);
    }

    #[test]
    fn colors_meet_wcag_aa() {
        let t = builtin();
        for (mode, p) in [("hell", &t.light), ("dunkel", &t.dark)] {
            for (name, fg) in [
                ("text", p.text),
                ("muted", p.muted),
                ("accent", p.accent),
                ("warn", p.warn),
            ] {
                for (bg_name, bg) in [("bg", p.bg), ("surface", p.surface)] {
                    let c = fg.contrast(bg);
                    assert!(c >= 4.5, "{mode}: {name} auf {bg_name} hat nur {c:.2}:1");
                }
            }
            let c = p.on_accent.contrast(p.accent);
            assert!(c >= 4.5, "{mode}: on_accent auf accent hat nur {c:.2}:1");
            let c = p.on_fill().contrast(p.fill());
            assert!(
                c >= 4.5,
                "{mode}: on_accent_fill auf accent_fill hat nur {c:.2}:1"
            );
        }
    }

    #[test]
    fn site_css_matches_theme() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/theme.css");
        let on_disk = std::fs::read_to_string(&path).expect("site/theme.css lesen");
        assert!(
            on_disk == css(builtin()),
            "site/theme.css weicht von design/theme.toml ab. Neu erzeugen mit:\n  {CSS_COMMAND}"
        );
    }
}
