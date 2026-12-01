//! Zeitpunkte ohne Zusatz-Crate: UTC, Kalender nach H. Hinnant.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Zerlegter Zeitpunkt in UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Utc {
    pub jahr: i64,
    pub monat: u32,
    pub tag: u32,
    pub stunde: u64,
    pub minute: u64,
    pub sekunde: u64,
}

/// Zerlegt einen Zeitpunkt (vor 1970 → 1970-01-01).
pub fn utc(t: SystemTime) -> Utc {
    let s = t
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (jahr, monat, tag) = datum_aus_tagen(i64::try_from(s / 86_400).unwrap_or(0));
    let rest = s % 86_400;
    Utc {
        jahr,
        monat,
        tag,
        stunde: rest / 3600,
        minute: rest % 3600 / 60,
        sekunde: rest % 60,
    }
}

impl Utc {
    /// `2026-12-01T18:05:09Z`
    pub fn iso(&self) -> String {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
            self.jahr, self.monat, self.tag, self.stunde, self.minute, self.sekunde
        )
    }

    /// `01.12.2026 18:05`
    pub fn lesbar(&self) -> String {
        format!(
            "{:02}.{:02}.{:04} {:02}:{:02}",
            self.tag, self.monat, self.jahr, self.stunde, self.minute
        )
    }

    /// `20261201-180509` (für Dateinamen, sortiert nach Zeit)
    pub fn kompakt(&self) -> String {
        format!(
            "{:04}{:02}{:02}-{:02}{:02}{:02}",
            self.jahr, self.monat, self.tag, self.stunde, self.minute, self.sekunde
        )
    }
}

/// Liest `JJJJMMTT-hhmmss` (Anfang einer Aushang-Kennung).
pub fn aus_kompakt(s: &str) -> Option<SystemTime> {
    let b = s.as_bytes();
    if b.len() < 15 || b[8] != b'-' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| -> Option<u64> {
        let t = s.get(r)?;
        t.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| t.parse().ok())?
    };
    let (j, m, d) = (n(0..4)?, n(4..6)?, n(6..8)?);
    let (h, mi, se) = (n(9..11)?, n(11..13)?, n(13..15)?);
    if !(1970..=9999).contains(&j) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    if h > 23 || mi > 59 || se > 60 {
        return None;
    }
    let tage = tage_aus_datum(j as i64, m as i64, d as i64);
    let sek = u64::try_from(tage).ok()? * 86_400 + h * 3600 + mi * 60 + se;
    Some(UNIX_EPOCH + Duration::from_secs(sek))
}

/// Kalenderdatum aus Tagen seit 1970-01-01.
fn datum_aus_tagen(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let j = yoe + era * 400 + i64::from(m <= 2);
    (
        j,
        u32::try_from(m).unwrap_or(1),
        u32::try_from(d).unwrap_or(1),
    )
}

/// Tage seit 1970-01-01 aus einem Kalenderdatum.
fn tage_aus_datum(j: i64, m: i64, d: i64) -> i64 {
    let j = if m <= 2 { j - 1 } else { j };
    let era = j.div_euclid(400);
    let yoe = j - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hin_und_zurueck() {
        for s in [0u64, 951_782_400, 1_764_612_309, 4_102_444_799] {
            let t = UNIX_EPOCH + Duration::from_secs(s);
            let u = utc(t);
            assert_eq!(aus_kompakt(&u.kompakt()), Some(t), "{s}");
        }
        let u = utc(UNIX_EPOCH + Duration::from_secs(1_764_612_309));
        assert_eq!(u.iso(), "2025-12-01T18:05:09Z");
        assert_eq!(u.lesbar(), "01.12.2025 18:05");
        assert!(aus_kompakt("2025120-180509").is_none());
        assert!(aus_kompakt("20251301-180509").is_none());
        assert!(aus_kompakt("2025+201-180509").is_none());
    }
}
