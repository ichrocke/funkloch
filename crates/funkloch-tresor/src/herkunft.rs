//! Woran der Tresor erkennt, dass eine Anfrage über die Freigabe im Heimnetz
//! (oder einen anderen Proxy) kam. Der spätere Server lehnt solche Anfragen
//! immer ab – zusätzlich dazu, dass der Tresor gar nicht freigebbar ist
//! (kein `[freigabe]`-Abschnitt) und nur an Loopback lauscht.
//!
//! Geprüft am Code der Freigabe (`crates/funkloch-freigabe/src/proxy.rs`,
//! Funktion `anfragen`): Sie setzt bei **jeder** weitergeleiteten Anfrage
//! `X-Forwarded-Proto: http`, fast immer `X-Forwarded-Host` und bei nur
//! lesender Freigabe `X-Funkloch-Nur-Lesen`. Werte, die der Browser unter
//! diesen Namen mitschickt, verwirft sie vorher.

/// Ist das der Name eines Kopfes, den nur ein Proxy setzt?
pub fn ist_weiterleitungskopf(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    n.starts_with("x-forwarded-")
        || matches!(
            n.as_str(),
            "forwarded" | "via" | "x-real-ip" | "x-funkloch-nur-lesen"
        )
}

/// Kam die Anfrage mit diesen Kopfnamen über einen Proxy? Dann ablehnen.
pub fn weitergeleitet<'a>(kopfnamen: impl IntoIterator<Item = &'a str>) -> bool {
    kopfnamen.into_iter().any(ist_weiterleitungskopf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anfragen_der_freigabe_werden_erkannt() {
        // So sieht eine Anfrage hinter der Freigabe aus (proxy.rs).
        assert!(weitergeleitet([
            "Host",
            "X-Forwarded-Host",
            "X-Forwarded-Proto"
        ]));
        // Auch ohne X-Forwarded-Host (leerer Host): Proto wird immer gesetzt.
        assert!(weitergeleitet(["Host", "x-forwarded-proto"]));
        assert!(weitergeleitet(["X-Funkloch-Nur-Lesen"]));
        assert!(weitergeleitet(["Forwarded"]));
        assert!(weitergeleitet(["Via"]));
        assert!(weitergeleitet(["X-Real-IP"]));
        assert!(weitergeleitet(["X-Forwarded-For"]));
    }

    #[test]
    fn direkte_anfragen_bleiben_erlaubt() {
        assert!(!weitergeleitet([
            "Host",
            "Origin",
            "Cookie",
            "Sec-Fetch-Site",
            "Content-Type"
        ]));
        assert!(!weitergeleitet(std::iter::empty()));
    }
}
