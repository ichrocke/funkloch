//! Suche für `GET /api/search` (Format Version 1, siehe `docs/suche.md`).
//!
//! Durchsucht die Aushänge (Name des Verfassers und Text) und die Dateinamen der
//! Ablage. Es kommt nur vor, was die Seiten `/` und `/ablage` ohnehin jedem
//! zeigen, der das Brett lesen darf; das Brett kennt keine Inhalte, die nur mit
//! Zugangscode sichtbar wären (den prüft die Freigabe vor dem Modul).
//! Abgelaufene Aushänge (`--tage`) fehlen wie auf der Seite.

use funkloch_core::i18n::Arg;
use funkloch_core::suche::{kuerzen, Anfrage, MAX_TITEL};

use crate::speicher::Brett;
use crate::texte::Texts;

/// Ein Treffer; `url` ist ein Pfad ohne Rechner, noch ohne Präfix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Treffer {
    /// Titel (Klartext).
    pub title: String,
    /// Auszug (Klartext, darf leer sein).
    pub snippet: String,
    /// Pfad innerhalb des Moduls (ohne `--base-path`).
    pub pfad: &'static str,
    /// Art: `aushang` oder `datei`.
    pub art: &'static str,
}

/// Sucht zuerst in den Aushängen (neueste zuerst), dann in den Dateinamen
/// (neueste zuerst), höchstens `max` Treffer. Leere Anfrage → keine Treffer.
pub fn suchen(brett: &Brett, t: &Texts, q: &str, max: usize) -> Vec<Treffer> {
    let Some(a) = Anfrage::neu(q) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for h in brett.aushaenge() {
        if out.len() >= max {
            return out;
        }
        if !a.passt(&format!("{}\n{}", h.von, h.text)) {
            continue;
        }
        let title = if h.von.is_empty() {
            t.tr("brett-suche-aushang")
        } else {
            t.tr_args(
                "brett-suche-aushang-von",
                &[("name", Arg::from(h.von.as_str()))],
            )
        };
        out.push(Treffer {
            title: kuerzen(&title, MAX_TITEL),
            snippet: a.auszug(&h.text),
            pfad: "/",
            art: "aushang",
        });
    }
    for d in brett.dateien() {
        if out.len() >= max {
            break;
        }
        if a.passt(&d.name) {
            out.push(Treffer {
                title: kuerzen(&d.name, MAX_TITEL),
                snippet: String::new(),
                pfad: "/ablage",
                art: "datei",
            });
        }
    }
    out
}
