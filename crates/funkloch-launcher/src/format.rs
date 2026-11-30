//! Zahlen und Größen verständlich darstellen.

use funkloch_core::i18n::Localizer;

/// Größe in Bytes als „1,5 GB“ (Dezimal-Einheiten, wie auf Datenträgern üblich).
pub fn size(loc: &Localizer, bytes: u64) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        let loc = crate::i18n::load();
        assert_eq!(size(&loc, 0), "0 Byte");
        assert_eq!(size(&loc, 1_500), "1,5 KB");
        assert_eq!(size(&loc, 4_200_000), "4,2 MB");
        assert_eq!(size(&loc, 123_000_000_000), "123 GB");
    }
}
