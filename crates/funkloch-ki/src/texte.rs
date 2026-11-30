//! Oberflächentexte aus `i18n/ki.<sprache>.ftl`.

use funkloch_core::i18n::{Arg, Localizer};

/// Eingebettete Sprachdateien: (Sprachkürzel, Inhalt).
pub const LANGUAGES: &[(&str, &str)] = &[("de", include_str!("../../../i18n/ki.de.ftl"))];

/// Texte einer Sprache.
pub struct Texts {
    loc: Localizer,
    keys: Vec<String>,
}

impl Texts {
    /// Lädt die gewünschte Sprache; fehlt sie, wird Deutsch genommen.
    pub fn load(lang: &str) -> (Self, Option<String>) {
        let (code, ftl, warning) = match LANGUAGES.iter().find(|(l, _)| *l == lang) {
            Some((l, f)) => (*l, *f, None),
            None => (
                LANGUAGES[0].0,
                LANGUAGES[0].1,
                Some(format!(
                    "Sprache „{lang}“ gibt es noch nicht, nehme „{}“",
                    LANGUAGES[0].0
                )),
            ),
        };
        let loc = Localizer::new(code, ftl).expect("Sprachdatei ist gültig (siehe Tests)");
        (
            Self {
                loc,
                keys: keys(ftl),
            },
            warning,
        )
    }

    /// Sprachkürzel.
    pub fn lang(&self) -> &str {
        self.loc.lang()
    }

    /// Text ohne Argumente.
    pub fn tr(&self, key: &str) -> String {
        self.loc.tr(key)
    }

    /// Text mit Argumenten.
    pub fn tr_args(&self, key: &str, args: &[(&str, Arg)]) -> String {
        self.loc.tr_args(key, args)
    }

    /// Alle Texte als JSON-Objekt für den Browser. Platzhalter bleiben als
    /// `{$name}` stehen und werden dort ersetzt.
    pub fn json(&self) -> serde_json::Value {
        let mut m = serde_json::Map::new();
        for k in &self.keys {
            m.insert(k.clone(), self.tr(k).into());
        }
        serde_json::Value::Object(m)
    }
}

/// Schlüssel einer Fluent-Datei (einfache Nachrichten `schluessel = …`).
fn keys(ftl: &str) -> Vec<String> {
    ftl.lines()
        .filter_map(|l| {
            let (k, _) = l.split_once('=')?;
            let k = k.trim_end();
            (!k.is_empty()
                && k.starts_with(|c: char| c.is_ascii_lowercase())
                && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
            .then(|| k.to_string())
        })
        .collect()
}

/// Maskiert Text für HTML.
pub fn html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Größe in Byte lesbar, z. B. „2,1 GB“.
pub fn size(bytes: u64) -> String {
    const GB: f64 = 1_000_000_000.0;
    const MB: f64 = 1_000_000.0;
    let b = bytes as f64;
    let s = if b >= GB {
        format!("{:.1} GB", b / GB)
    } else {
        format!("{:.0} MB", (b / MB).max(1.0))
    };
    s.replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_texts_load_and_are_complete() {
        let (t, warn) = Texts::load("de");
        assert!(warn.is_none());
        assert_eq!(t.tr("ki-titel"), "Funkloch KI");
        let j = t.json();
        assert!(j["ki-leer"]
            .as_str()
            .unwrap()
            .contains("Sprachmodell im Katalog"));
        assert!(j["ram-knapp"].as_str().unwrap().contains("{$frei}"));
        // Jeder im Code oder in web/ benutzte Schlüssel existiert.
        let sources = [
            include_str!("server.rs"),
            include_str!("motor.rs"),
            include_str!("chat.rs"),
            include_str!("../web/app.js"),
            include_str!("../web/index.html"),
            include_str!("../web/lizenzen.html"),
        ];
        let prefixes = ["ki-", "lizenzen-", "fehler-", "ram-", "stil-", "hinweis-"];
        for src in sources {
            for part in src.split(['"', '\'', '{', '}', '`', '(', ')', ' ', '[', ']', ',']) {
                if prefixes
                    .iter()
                    .any(|p| part.starts_with(p) && part.len() > p.len())
                    && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                    && !part.ends_with('-')
                {
                    assert!(
                        j.get(part).is_some(),
                        "Schlüssel fehlt in ki.de.ftl: {part}"
                    );
                }
            }
        }
    }

    #[test]
    fn unknown_language_falls_back() {
        let (t, warn) = Texts::load("xx");
        assert_eq!(t.lang(), "de");
        assert!(warn.is_some());
    }

    #[test]
    fn escapes_html_and_sizes() {
        assert_eq!(
            html("<a href=\"x\">&'"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
        );
        assert_eq!(size(2_147_023_008), "2,1 GB");
        assert_eq!(size(512_000_000), "512 MB");
    }
}
