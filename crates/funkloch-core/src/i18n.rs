//! Übersetzungen mit Fluent (`i18n/*.ftl`).
//!
//! Der Kern bettet selbst **keine** Sprachdatei ein – Programme übergeben den
//! Inhalt ihrer Sprachdatei (z. B. per `include_str!`).

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

use crate::error::Error;

/// Argument für eine Übersetzung.
#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    /// Text.
    Str(String),
    /// Zahl (z. B. für Mehrzahl-Regeln).
    Num(f64),
}

impl From<&str> for Arg {
    fn from(s: &str) -> Self {
        Arg::Str(s.to_string())
    }
}
impl From<String> for Arg {
    fn from(s: String) -> Self {
        Arg::Str(s)
    }
}
impl From<&String> for Arg {
    fn from(s: &String) -> Self {
        Arg::Str(s.clone())
    }
}
impl From<u64> for Arg {
    fn from(n: u64) -> Self {
        Arg::Num(n as f64)
    }
}
impl From<usize> for Arg {
    fn from(n: usize) -> Self {
        Arg::Num(n as f64)
    }
}

/// Übersetzer für eine Sprache.
pub struct Localizer {
    lang: String,
    bundle: FluentBundle<FluentResource>,
}

impl std::fmt::Debug for Localizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Localizer")
            .field("lang", &self.lang)
            .finish()
    }
}

impl Localizer {
    /// Lädt eine Sprachdatei. Bei Syntaxfehlern kommen die Fehler als Text zurück.
    pub fn new(lang: &str, ftl: &str) -> Result<Self, Vec<String>> {
        let langid: LanguageIdentifier = lang
            .parse()
            .map_err(|e| vec![format!("language {lang}: {e:?}")])?;
        let resource = FluentResource::try_new(ftl.to_string())
            .map_err(|(_, errs)| errs.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())?;
        let mut bundle = FluentBundle::new(vec![langid]);
        // Keine Unicode-Isolationszeichen: die Standardschrift zeigt sie sonst als Kästchen.
        bundle.set_use_isolating(false);
        bundle
            .add_resource(resource)
            .map_err(|errs| errs.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())?;
        Ok(Self {
            lang: lang.to_string(),
            bundle,
        })
    }

    /// Sprachkürzel (z. B. `de`).
    pub fn lang(&self) -> &str {
        &self.lang
    }

    /// Gibt es diese Nachricht?
    pub fn has(&self, id: &str) -> bool {
        self.bundle
            .get_message(id)
            .and_then(|m| m.value())
            .is_some()
    }

    /// Text ohne Argumente. Fehlt der Schlüssel, wird der Schlüssel selbst geliefert.
    pub fn tr(&self, id: &str) -> String {
        self.tr_args(id, &[])
    }

    /// Text mit Argumenten.
    pub fn tr_args(&self, id: &str, args: &[(&str, Arg)]) -> String {
        let Some(pattern) = self.bundle.get_message(id).and_then(|m| m.value()) else {
            return id.to_string();
        };
        let mut fargs = FluentArgs::new();
        for (k, v) in args {
            match v {
                Arg::Str(s) => fargs.set(*k, FluentValue::from(s.clone())),
                Arg::Num(n) => fargs.set(*k, FluentValue::from(*n)),
            }
        }
        let mut errors = Vec::new();
        self.bundle
            .format_pattern(pattern, Some(&fargs), &mut errors)
            .into_owned()
    }

    /// Verständliche Meldung zu einem Fehler.
    pub fn error(&self, err: &Error) -> String {
        let args: Vec<(&str, Arg)> = err
            .args()
            .into_iter()
            .map(|(k, v)| (k, Arg::Str(v)))
            .collect();
        self.tr_args(err.key(), &args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_with_args() {
        let l = Localizer::new("de", "hallo = Hallo { $name }!\n").unwrap();
        assert_eq!(
            l.tr_args("hallo", &[("name", "Welt".into())]),
            "Hallo Welt!"
        );
        assert_eq!(l.tr("fehlt"), "fehlt");
        assert!(l.has("hallo"));
        assert!(!l.has("fehlt"));
    }

    #[test]
    fn syntax_error_is_reported() {
        assert!(Localizer::new("de", "= kaputt").is_err());
    }
}
