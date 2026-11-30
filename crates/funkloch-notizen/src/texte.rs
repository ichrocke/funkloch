//! Oberflächentexte aus `i18n/notizen.<sprache>.ftl` und kleine Hilfen für
//! HTML und Adressen.

use funkloch_core::i18n::{Arg, Localizer};

/// Eingebettete Sprachdateien: (Sprachkürzel, Inhalt).
pub const LANGUAGES: &[(&str, &str)] = &[("de", include_str!("../../../i18n/notizen.de.ftl"))];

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

    /// Texte für das Skript (Schlüssel mit `js-`) als JSON. Platzhalter
    /// bleiben als `{$name}` stehen und werden dort ersetzt.
    pub fn js_json(&self) -> String {
        let mut m = serde_json::Map::new();
        for k in self.keys.iter().filter(|k| k.starts_with("js-")) {
            m.insert(k.clone(), self.tr(k).into());
        }
        serde_json::Value::Object(m)
            .to_string()
            .replace('<', "\\u003c")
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

/// Maskiert Text für HTML (Inhalt und Attribute).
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

/// Kodiert einen Wert für einen Pfadabschnitt oder eine Abfrage (alles außer
/// `A–Z a–z 0–9 - . _ ~`).
pub fn kodieren(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Dekodiert `%XX`; `plus_leer` wandelt `+` in ein Leerzeichen (Formulare).
/// Ungültiges UTF-8 → `None`.
pub fn dekodieren(s: &str, plus_leer: bool) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                let h = (b[i + 1] as char).to_digit(16);
                let l = (b[i + 2] as char).to_digit(16);
                match (h, l) {
                    (Some(h), Some(l)) => {
                        out.push(u8::try_from(h * 16 + l).ok()?);
                        i += 3;
                        continue;
                    }
                    _ => out.push(b'%'),
                }
            }
            b'+' if plus_leer => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}

/// Liest `a=1&b=2` (Abfrage oder Formular) in Paare.
pub fn paare(s: &str) -> Vec<(String, String)> {
    s.split('&')
        .filter(|p| !p.is_empty())
        .filter_map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            Some((dekodieren(k, true)?, dekodieren(v, true)?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_texts_load_and_are_complete() {
        let (t, warn) = Texts::load("de");
        assert!(warn.is_none());
        assert_eq!(t.tr("notizen-name"), "Funkloch Notizen");
        let j: serde_json::Value = serde_json::from_str(&t.js_json()).unwrap();
        assert!(j["js-gespeichert"].is_string());
        // Jeder im Code oder im Skript benutzte Schlüssel existiert.
        let sources = [
            include_str!("server.rs"),
            include_str!("seiten.rs"),
            include_str!("../web/notizen.js"),
        ];
        let alle = keys(LANGUAGES[0].1);
        for src in sources {
            for part in src.split(['"', '\'', '{', '}', '`', '(', ')', ' ', '[', ']', ',']) {
                if (part.starts_with("notizen-") || part.starts_with("js-"))
                    && part.len() > 4
                    && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                    && !part.ends_with('-')
                {
                    assert!(
                        alle.iter().any(|k| k == part),
                        "Schlüssel fehlt in notizen.de.ftl: {part}"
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
    fn kodierung() {
        assert_eq!(
            html("<a href=\"x\">&'"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
        );
        assert_eq!(
            kodieren("Ärger & Co (2).md"),
            "%C3%84rger%20%26%20Co%20%282%29.md"
        );
        for s in ["Ärger & Co (2).md", "a/b?c#d%e+f", "100%"] {
            assert_eq!(dekodieren(&kodieren(s), false).unwrap(), s);
        }
        assert_eq!(dekodieren("a+b%2", true).unwrap(), "a b%2");
        assert_eq!(dekodieren("%", false).unwrap(), "%");
        assert!(dekodieren("%FF", false).is_none());
        assert_eq!(
            paare("titel=Gr%C3%BC%C3%9Fe+x&text=&leer"),
            vec![
                ("titel".to_string(), "Grüße x".to_string()),
                ("text".to_string(), String::new()),
                ("leer".to_string(), String::new())
            ]
        );
    }
}
