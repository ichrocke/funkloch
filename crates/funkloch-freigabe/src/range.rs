//! HTTP-Range-Anfragen (RFC 9110, Abschnitt 14) für eine einzelne Byte-Spanne.
//!
//! pmtiles.js fragt immer genau eine Spanne an. Mehrere Spannen in einer
//! Anfrage (multipart/byteranges) werden bewusst nicht unterstützt: Dann wird
//! der Range-Kopf ignoriert und die ganze Datei geliefert, wie es die Norm erlaubt.

/// Ergebnis der Auswertung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Range {
    /// Kein (verwendbarer) Range-Kopf: ganze Datei, Status 200.
    Full,
    /// Bytes `start..=end`, Status 206.
    Partial {
        /// Erstes Byte.
        start: u64,
        /// Letztes Byte (einschließlich).
        end: u64,
    },
    /// Spanne liegt hinter dem Dateiende: Status 416.
    Unsatisfiable,
}

/// Wertet einen `Range`-Kopf für eine Datei der Länge `len` aus.
pub fn parse(header: Option<&str>, len: u64) -> Range {
    let Some(h) = header else {
        return Range::Full;
    };
    let h = h.trim();
    let Some((unit, spec)) = h.split_once('=') else {
        return Range::Full;
    };
    if !unit.trim().eq_ignore_ascii_case("bytes") || spec.contains(',') {
        return Range::Full;
    }
    let Some((a, b)) = spec.trim().split_once('-') else {
        return Range::Full;
    };
    let (a, b) = (a.trim(), b.trim());
    let num = |s: &str| -> Option<u64> {
        if s.is_empty() || !s.bytes().all(|c| c.is_ascii_digit()) {
            None
        } else {
            s.parse().ok()
        }
    };
    if a.is_empty() {
        // Letzte n Bytes: "-n"
        let Some(n) = num(b) else {
            return Range::Full;
        };
        if n == 0 || len == 0 {
            return Range::Unsatisfiable;
        }
        return Range::Partial {
            start: len.saturating_sub(n),
            end: len - 1,
        };
    }
    let Some(start) = num(a) else {
        return Range::Full;
    };
    let end = if b.is_empty() {
        u64::MAX
    } else {
        match num(b) {
            Some(e) if e >= start => e,
            // Ungültige Schreibweise oder zu große Zahl: Kopf ignorieren.
            _ => return Range::Full,
        }
    };
    if start >= len {
        return Range::Unsatisfiable;
    }
    Range::Partial {
        start,
        end: end.min(len - 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: fn(u64, u64) -> Range = |start, end| Range::Partial { start, end };

    #[test]
    fn simple_ranges() {
        assert_eq!(parse(None, 100), Range::Full);
        assert_eq!(parse(Some("bytes=0-0"), 100), P(0, 0));
        assert_eq!(parse(Some("bytes=0-99"), 100), P(0, 99));
        assert_eq!(parse(Some("bytes=10-"), 100), P(10, 99));
        assert_eq!(parse(Some("bytes=-10"), 100), P(90, 99));
        assert_eq!(parse(Some("Bytes = 5-9"), 100), P(5, 9));
    }

    #[test]
    fn boundaries() {
        // Ende hinter der Datei wird gekürzt.
        assert_eq!(parse(Some("bytes=90-200"), 100), P(90, 99));
        assert_eq!(parse(Some("bytes=99-99"), 100), P(99, 99));
        // Start am oder hinter dem Ende: 416.
        assert_eq!(parse(Some("bytes=100-"), 100), Range::Unsatisfiable);
        assert_eq!(parse(Some("bytes=100-150"), 100), Range::Unsatisfiable);
        assert_eq!(parse(Some("bytes=0-"), 0), Range::Unsatisfiable);
        assert_eq!(parse(Some("bytes=-0"), 100), Range::Unsatisfiable);
        // Längerer Suffix als die Datei: ganze Datei als 206.
        assert_eq!(parse(Some("bytes=-500"), 100), P(0, 99));
    }

    #[test]
    fn ignored_headers() {
        for h in [
            "bytes=5-1",
            "bytes=a-b",
            "bytes=1-2,4-5",
            "items=0-1",
            "bytes 0-1",
            "bytes=-",
            "bytes=+1-2",
            "bytes=99999999999999999999999-",
        ] {
            assert_eq!(parse(Some(h), 100), Range::Full, "{h}");
        }
    }

    #[test]
    fn offsets_beyond_4_gib() {
        let len = 7u64 << 30; // 7 GiB
        let start = (4u64 << 30) + 17;
        let r = parse(Some(&format!("bytes={start}-{}", start + 16_383)), len);
        assert_eq!(r, P(start, start + 16_383));
        assert_eq!(parse(Some("bytes=-1"), len), P(len - 1, len - 1));
        assert_eq!(
            parse(Some(&format!("bytes={len}-")), len),
            Range::Unsatisfiable
        );
        assert_eq!(
            parse(Some(&format!("bytes={}-", u64::MAX)), len),
            Range::Unsatisfiable
        );
    }
}
