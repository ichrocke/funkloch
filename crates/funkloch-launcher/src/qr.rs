//! QR-Code für die Freigabe-Adresse (Crate `qrcodegen`, MIT).
//!
//! Hier entsteht nur die Modulmatrix; gezeichnet wird sie mit dem egui-Painter
//! in `style::qr`.

use qrcodegen::{QrCode, QrCodeEcc};

/// Modulmatrix eines QR-Codes (ohne Ruhezone).
#[derive(Clone, PartialEq, Eq)]
pub struct Qr {
    size: usize,
    dark: Vec<bool>,
}

impl Qr {
    /// Erzeugt den Code (Fehlerkorrektur „M“: ~15 %, kleiner als „Q“/„H“ und
    /// für einen Bildschirm reichlich). `None`, wenn der Text zu lang ist.
    pub fn encode(text: &str) -> Option<Self> {
        let code = QrCode::encode_text(text, QrCodeEcc::Medium).ok()?;
        let n = usize::try_from(code.size()).ok()?;
        let mut dark = Vec::with_capacity(n * n);
        for y in 0..code.size() {
            for x in 0..code.size() {
                dark.push(code.get_module(x, y));
            }
        }
        Some(Self { size: n, dark })
    }

    /// Kantenlänge in Modulen.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Ist das Modul in Spalte `x`, Zeile `y` dunkel?
    pub fn dark(&self, x: usize, y: usize) -> bool {
        x < self.size && y < self.size && self.dark[y * self.size + x]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sucher-Muster (7×7) an einer Ecke: Rahmen dunkel, Ring hell, Kern 3×3 dunkel.
    fn finder_at(q: &Qr, ox: usize, oy: usize) -> bool {
        (0..7).all(|y| {
            (0..7).all(|x| {
                let ring = x == 0 || y == 0 || x == 6 || y == 6;
                let core = (2..=4).contains(&x) && (2..=4).contains(&y);
                q.dark(ox + x, oy + y) == (ring || core)
            })
        })
    }

    #[test]
    fn structure_of_a_typical_address() {
        let q = Qr::encode("http://192.168.178.20:8080/").unwrap();
        // 27 Zeichen im Byte-Modus passen bei Stufe M nicht mehr in Version 2
        // (höchstens 26) → Version 3 (29×29).
        assert_eq!(q.size(), 29);
        let n = q.size();
        assert!(finder_at(&q, 0, 0));
        assert!(finder_at(&q, n - 7, 0));
        assert!(finder_at(&q, 0, n - 7));
        // Taktlinien zwischen den Suchern: abwechselnd dunkel/hell.
        for i in 8..n - 8 {
            assert_eq!(q.dark(i, 6), i % 2 == 0);
            assert_eq!(q.dark(6, i), i % 2 == 0);
        }
        // Das „dunkle Modul“ neben dem unteren linken Sucher.
        assert!(q.dark(8, n - 8));
    }

    #[test]
    fn deterministic_and_bounded() {
        let a = Qr::encode("http://10.0.0.2:8080/").unwrap();
        assert!(a == Qr::encode("http://10.0.0.2:8080/").unwrap());
        assert!(!a.dark(a.size(), 0));
        assert!(Qr::encode(&"x".repeat(5000)).is_none());
    }
}
