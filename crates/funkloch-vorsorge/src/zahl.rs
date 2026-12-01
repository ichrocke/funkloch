//! Zahlen lesen und anzeigen, wie man sie im Deutschen schreibt (Komma).

/// Größter angenommener Wert (schützt vor Tippfehlern und Unendlich).
pub const MAX: f64 = 1.0e9;

/// Liest eine nicht negative Zahl: `12`, `1,5`, `1.5`, ` 0,25 `. Kein
/// Tausenderpunkt, kein Vorzeichen, keine Exponenten.
pub fn lesen(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty()
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b',' || b == b'.')
    {
        return None;
    }
    let z: f64 = s.replace(',', ".").parse().ok()?;
    (z.is_finite() && (0.0..=MAX).contains(&z)).then_some(z)
}

/// Schreibt eine Zahl mit höchstens `stellen` Nachkommastellen, ohne
/// überflüssige Nullen, mit Komma: `12`, `1,5`, `0,25`.
pub fn text(z: f64, stellen: usize) -> String {
    if !z.is_finite() {
        return "–".into();
    }
    let mut s = format!("{z:.stellen$}");
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if s == "-0" {
        s = "0".into();
    }
    s.replace('.', ",")
}

/// Wie [`text`] mit zwei Nachkommastellen (Mengen) – unter 10 genauer als darüber.
pub fn kurz(z: f64) -> String {
    text(z, if z.abs() < 10.0 { 2 } else { 1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lesen_und_schreiben() {
        assert_eq!(lesen("12"), Some(12.0));
        assert_eq!(lesen(" 1,5 "), Some(1.5));
        assert_eq!(lesen("1.5"), Some(1.5));
        assert_eq!(lesen("0"), Some(0.0));
        for s in [
            "",
            "-1",
            "1e3",
            "abc",
            "1,2,3",
            "inf",
            "NaN",
            "1 000",
            "99999999999",
        ] {
            assert_eq!(lesen(s), None, "{s}");
        }
        assert_eq!(text(12.0, 2), "12");
        assert_eq!(text(1.5, 2), "1,5");
        assert_eq!(text(0.254, 2), "0,25");
        assert_eq!(text(100.0, 0), "100");
        assert_eq!(text(-0.001, 2), "0");
        assert_eq!(text(f64::INFINITY, 2), "–");
        assert_eq!(kurz(3.24159), "3,24");
        assert_eq!(kurz(32.4159), "32,4");
        assert_eq!(kurz(120.0), "120");
    }
}
