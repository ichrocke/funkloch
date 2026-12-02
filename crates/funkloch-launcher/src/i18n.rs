//! Eingebettete Sprachdateien.

use funkloch_core::i18n::Localizer;

/// Deutsche Sprachdatei (ins Programm eingebettet).
pub const FTL_DE: &str = include_str!("../../../i18n/de.ftl");

/// Lädt die Oberflächensprache. Die Sprachdatei wird in den Tests geprüft,
/// daher kann das Laden hier nicht fehlschlagen.
pub fn load() -> Localizer {
    Localizer::new("de", FTL_DE).expect("i18n/de.ftl ist gültig (siehe Tests)")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sucht alle Schlüssel, die im Code mit `tr("…")` / `tr_args("…"` benutzt werden.
    fn used_keys(src: &str) -> Vec<String> {
        let mut keys = Vec::new();
        for pat in ["tr(", "tr_args("] {
            let mut rest = src;
            while let Some(pos) = rest.find(pat) {
                rest = &rest[pos + pat.len()..];
                let trimmed = rest.trim_start();
                if let Some(after) = trimmed.strip_prefix('"') {
                    if let Some(end) = after.find('"') {
                        keys.push(after[..end].to_string());
                    }
                }
            }
        }
        keys
    }

    #[test]
    fn ftl_parses() {
        load();
    }

    #[test]
    fn all_used_keys_exist() {
        let loc = load();
        let sources = [
            include_str!("main.rs"),
            include_str!("app.rs"),
            include_str!("app/share.rs"),
            include_str!("app/stick.rs"),
            include_str!("app/sicherung.rs"),
            include_str!("app/browse.rs"),
            include_str!("app/helper.rs"),
            include_str!("app/suche.rs"),
            include_str!("style.rs"),
            include_str!("format.rs"),
            include_str!("worker.rs"),
            include_str!("online.rs"),
            include_str!("restart.rs"),
            include_str!("modules.rs"),
            include_str!("picker.rs"),
        ];
        let mut count = 0;
        for src in sources {
            for key in used_keys(src) {
                count += 1;
                assert!(loc.has(&key), "Schlüssel `{key}` fehlt in i18n/de.ftl");
            }
        }
        assert!(count > 30, "zu wenige Schlüssel gefunden: {count}");
    }

    /// Schlüssel, die im Code zusammengesetzt werden (nicht als Literal in `tr("…")`).
    #[test]
    fn dynamic_keys_exist() {
        let loc = load();
        for base in [
            "status-offline-local",
            "status-unknown",
            "status-checking",
            "status-online",
            "status-offline",
        ] {
            assert!(loc.has(base), "{base}");
            assert!(loc.has(&format!("{base}-hint")), "{base}-hint");
        }
        for key in [
            "update-check",
            "update-checking",
            "update-now",
            "update-busy",
            "row-on-stick",
            "row-not-on-stick",
            "stick-target-pick",
            "stick-target-pick-busy",
            "stick-cancel",
            "stick-cancelling",
            "stick-done-title",
            "stick-done-partial-title",
            "stick-done-step1",
            "stick-done-step2",
            "stick-done-step3",
            "stick-leftover",
        ] {
            assert!(loc.has(key), "{key}");
        }
    }

    #[test]
    fn all_error_keys_exist() {
        let loc = load();
        for key in funkloch_core::Error::ALL_KEYS {
            assert!(loc.has(key), "Fehlerschlüssel `{key}` fehlt in i18n/de.ftl");
        }
    }

    #[test]
    fn not_on_stick_messages_name_the_part_in_german() {
        use funkloch_core::{Error, StickProblem};
        let loc = load();
        let mk = |problem| Error::NotOnStick {
            file: "a.zim".into(),
            detail: "Teil a.zim.001 fehlt".into(),
            problem,
        };
        let plain = loc.error(&mk(StickProblem::Unknown));
        assert!(
            plain.contains("„a.zim“") && !plain.contains("Teil"),
            "{plain}"
        );
        for (problem, word) in [
            (
                StickProblem::MissingPart("a.zim.001".into()),
                "fehlt der Teil",
            ),
            (
                StickProblem::ExtraPart("a.zim.003".into()),
                "überzähliger Teil",
            ),
        ] {
            let part = match &problem {
                StickProblem::MissingPart(p) | StickProblem::ExtraPart(p) => p.clone(),
                StickProblem::Unknown => unreachable!(),
            };
            let text = loc.error(&mk(problem));
            assert!(text.contains(word) && text.contains(&part), "{text}");
            assert!(text.contains("Schreib den Stick neu"), "{text}");
            assert!(!text.contains('$') && !text.contains('{'), "{text}");
        }
    }

    #[test]
    fn no_isolation_marks() {
        let loc = load();
        let s = loc.tr_args("size-mb", &[("value", "1,5".into())]);
        assert!(!s.contains('\u{2068}') && !s.contains('\u{2069}'));
    }
}
