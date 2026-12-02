//! Gemeinsame Bausteine für die Browser-Oberflächen der Module.
//!
//! [`TON_JS`] (`crates/funkloch-core/web/ton.js`): Aufnehmen, im Browser in
//! 16-kHz-WAV umwandeln, NDJSON lesen, Text in Sätze teilen, Stücke vorlesen.
//! Funkloch Sprache und Funkloch Übersetzer betten die Datei beim Bauen ein
//! und liefern sie selbst als `static/ton.js` aus: eine Quelle, keine
//! Abhängigkeit zur Laufzeit und keine Anfragen an eine fremde Herkunft.

/// Ton-Bausteine (`window.FunklochTon`).
pub const TON_JS: &str = include_str!("../web/ton.js");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ton_js_ist_eigenstaendig() {
        assert!(TON_JS.contains("window.FunklochTon"));
        // Nur eigene Mittel: kein HTML einsetzen, nichts nachladen.
        for verboten in [
            "innerHTML",
            "outerHTML",
            "insertAdjacentHTML",
            "eval(",
            "import(",
            "http://",
            "https://",
        ] {
            assert!(!TON_JS.contains(verboten), "{verboten}");
        }
    }
}
