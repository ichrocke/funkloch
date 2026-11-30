//! Kleine HTTP-Hilfen: Kodierung von Adressen, HTML-Escaping, Range, Host-Prüfung.

use std::net::IpAddr;

/// Ersetzt `& < > " '` für HTML-Text und -Attribute.
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Kodiert einen Pfad für eine Adresse; `/` bleibt erhalten.
pub fn encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/()!*',:@".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Kodiert einen Wert für die Abfrage (`?q=…`).
pub fn encode_query(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn hex(b: u8) -> Option<u8> {
    (b as char).to_digit(16).map(|v| v as u8)
}

/// Dekodiert `%XX`; `plus_space` wandelt `+` in Leerzeichen (Formulare).
/// Ungültiges UTF-8 → `None`.
pub fn decode(s: &str, plus_space: bool) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => match (hex(b[i + 1]), hex(b[i + 2])) {
                (Some(h), Some(l)) => {
                    out.push(h * 16 + l);
                    i += 3;
                    continue;
                }
                _ => out.push(b'%'),
            },
            b'+' if plus_space => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}

/// Liest einen Abfrageparameter aus `a=1&b=2`.
pub fn query_param(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (decode(k, true)? == name)
            .then(|| decode(v, true))
            .flatten()
    })
}

/// Ergebnis der Auswertung eines `Range`-Kopfes.
#[derive(Debug, PartialEq, Eq)]
pub enum RangeResult {
    /// Kein (brauchbarer) Bereich: ganze Datei senden.
    Full,
    /// Bereich `[start, end)`.
    Part(u64, u64),
    /// Bereich liegt außerhalb → 416.
    Unsatisfiable,
}

/// Wertet `Range: bytes=…` aus. Nur ein einzelner Bereich wird unterstützt;
/// mehrere Bereiche oder falsche Syntax → ganze Datei (erlaubt laut RFC 9110).
pub fn parse_range(header: Option<&str>, len: u64) -> RangeResult {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else {
        return RangeResult::Full;
    };
    if spec.contains(',') {
        return RangeResult::Full;
    }
    let Some((a, b)) = spec.trim().split_once('-') else {
        return RangeResult::Full;
    };
    let (a, b) = (a.trim(), b.trim());
    if a.is_empty() {
        let Ok(suffix) = b.parse::<u64>() else {
            return RangeResult::Full;
        };
        if suffix == 0 || len == 0 {
            return RangeResult::Unsatisfiable;
        }
        return RangeResult::Part(len - suffix.min(len), len);
    }
    let Ok(start) = a.parse::<u64>() else {
        return RangeResult::Full;
    };
    let end = if b.is_empty() {
        len
    } else {
        match b.parse::<u64>() {
            Ok(e) if e >= start => e.saturating_add(1).min(len),
            _ => return RangeResult::Full,
        }
    };
    if start >= len {
        return RangeResult::Unsatisfiable;
    }
    RangeResult::Part(start, end)
}

/// Schutz vor DNS-Rebinding: Darf eine Anfrage mit diesem `Host` beantwortet werden?
///
/// - Immer erlaubt: `127.0.0.1`, `localhost`, `[::1]` mit dem eigenen Port.
/// - Nur wenn im lokalen Netz freigegeben (`lan`): jede IP-Adresse mit dem
///   eigenen Port – aber nie ein Name, denn genau den nutzt ein Angreifer,
///   der seine Domain auf `127.0.0.1` zeigen lässt.
pub fn host_allowed(host: Option<&str>, port: u16, lan: bool) -> bool {
    let Some(host) = host.map(str::trim).filter(|h| !h.is_empty()) else {
        return false;
    };
    let (name, p) = if let Some(rest) = host.strip_prefix('[') {
        // [IPv6]:port
        let Some((addr, after)) = rest.split_once(']') else {
            return false;
        };
        (format!("[{addr}]"), after.strip_prefix(':'))
    } else {
        match host.rsplit_once(':') {
            Some((n, p)) => (n.to_string(), Some(p)),
            None => (host.to_string(), None),
        }
    };
    if let Some(p) = p {
        if p.parse::<u16>().ok() != Some(port) {
            return false;
        }
    } else if port != 80 {
        return false;
    }
    let name = name.to_ascii_lowercase();
    if matches!(name.as_str(), "127.0.0.1" | "localhost" | "[::1]") {
        return true;
    }
    if !lan {
        return false;
    }
    let bare = name.trim_start_matches('[').trim_end_matches(']');
    bare.parse::<IpAddr>().is_ok()
}

/// Größe verständlich („1,5 GB“, Dezimal-Einheiten).
pub fn size_text(loc: &funkloch_core::i18n::Localizer, bytes: u64) -> String {
    const UNITS: [&str; 5] = ["size-bytes", "size-kb", "size-mb", "size-gb", "size-tb"];
    if bytes < 1000 {
        return loc.tr_args("size-bytes", &[("value", bytes.to_string().into())]);
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    let text = if value >= 100.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    };
    let text = text.replace('.', &loc.tr("decimal-separator"));
    loc.tr_args(UNITS[unit], &[("value", text.into())])
}

/// Zahl mit Tausendertrennzeichen („204.317“).
pub fn number_text(loc: &funkloch_core::i18n::Localizer, n: u64) -> String {
    let digits = n.to_string();
    let sep = loc.tr("group-separator");
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push_str(&sep);
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaping_and_encoding() {
        assert_eq!(
            esc("<a href=\"x\">&'"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
        );
        assert_eq!(encode_path("Groß/Ä b?#"), "Gro%C3%9F/%C3%84%20b%3F%23");
        assert_eq!(decode("Gro%C3%9F_(x)", false).unwrap(), "Groß_(x)");
        assert_eq!(decode("a+b%2", true).unwrap(), "a b%2");
        assert_eq!(decode("%", false).unwrap(), "%");
        assert!(decode("%FF", false).is_none());
        assert_eq!(
            query_param("x=1&q=%C3%A4rzte+heute", "q").unwrap(),
            "ärzte heute"
        );
        assert_eq!(query_param("q", "q").unwrap(), "");
        assert!(query_param("a=1", "q").is_none());
        for s in ["Siegessäule (Berlin)", "a/b c", "100%"] {
            assert_eq!(decode(&encode_path(s), false).unwrap(), s);
            assert_eq!(decode(&encode_query(s), true).unwrap(), s);
        }
    }

    #[test]
    fn ranges() {
        use RangeResult::*;
        assert_eq!(parse_range(None, 10), Full);
        assert_eq!(parse_range(Some("bytes=0-3"), 10), Part(0, 4));
        assert_eq!(parse_range(Some("bytes=5-"), 10), Part(5, 10));
        assert_eq!(parse_range(Some("bytes=-3"), 10), Part(7, 10));
        assert_eq!(parse_range(Some("bytes=-30"), 10), Part(0, 10));
        assert_eq!(parse_range(Some("bytes=8-100"), 10), Part(8, 10));
        assert_eq!(parse_range(Some("bytes=10-"), 10), Unsatisfiable);
        assert_eq!(parse_range(Some("bytes=0-1,3-4"), 10), Full);
        assert_eq!(parse_range(Some("bytes=4-2"), 10), Full);
        assert_eq!(parse_range(Some("items=0-1"), 10), Full);
        assert_eq!(parse_range(Some("bytes=x-"), 10), Full);
    }

    #[test]
    fn hosts() {
        assert!(host_allowed(Some("127.0.0.1:8080"), 8080, false));
        assert!(host_allowed(Some("localhost:8080"), 8080, false));
        assert!(host_allowed(Some("[::1]:8080"), 8080, false));
        assert!(!host_allowed(Some("127.0.0.1:8081"), 8080, false));
        assert!(!host_allowed(Some("evil.example:8080"), 8080, false));
        assert!(!host_allowed(Some("192.168.1.5:8080"), 8080, false));
        assert!(host_allowed(Some("192.168.1.5:8080"), 8080, true));
        assert!(host_allowed(Some("[fe80::1]:8080"), 8080, true));
        assert!(!host_allowed(Some("evil.example:8080"), 8080, true));
        assert!(!host_allowed(None, 8080, false));
        assert!(!host_allowed(Some("127.0.0.1"), 8080, false));
    }
}
