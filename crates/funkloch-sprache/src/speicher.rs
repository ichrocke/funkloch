//! Arbeitsspeicher und Wahl des Erkennungsmodells.
//!
//! Gemessen (docs/sprache.md, Abschnitt 2, 89 s Audio, nur CPU): base 57 MiB →
//! 485 MiB RSS, small 181 MiB → 815 MiB, large-v3-turbo 547 MiB → 1275 MiB.
//! Geschätzt wird deshalb `Dateigröße × 1,3 + 450 MiB`. Ein Modell „passt“,
//! wenn das höchstens die Hälfte des gesamten Speichers ist (KI und Browser
//! laufen oft daneben) und – falls bekannt – nicht mehr als gerade frei ist.
//! Unter macOS ist „frei“ nicht ermittelbar, dort zählt nur der Gesamtwert.
//! Für Tests: `FUNKLOCH_SPRACHE_RAM_MB`, `FUNKLOCH_SPRACHE_RAM_FREI_MB`.
//! (Speicherabfrage übernommen aus `crates/funkloch-ki/src/speicher.rs`.)

use crate::pakete::{SttModell, Stufe};

/// Grundbedarf von whisper-server neben dem Modell.
const GRUND: u64 = 450 * 1024 * 1024;

/// Gesamt- und freier Speicher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ram {
    /// Gesamt (falls bekannt).
    pub total: Option<u64>,
    /// Gerade verfügbar (falls bekannt).
    pub available: Option<u64>,
}

/// Geschätzter Bedarf eines Modells.
pub fn bedarf(m: &SttModell) -> u64 {
    m.groesse
        .saturating_add(m.groesse * 3 / 10)
        .saturating_add(GRUND)
}

/// Passt das Modell in den Speicher?
pub fn passt(m: &SttModell, ram: Ram) -> bool {
    let b = bedarf(m);
    ram.total.is_none_or(|t| b <= t / 2) && ram.available.is_none_or(|f| b <= f)
}

/// Wählt ein Modell: gewünschte Stufe, sonst das größte, das passt (ohne
/// „groß“, wenn `ohne_gross`), sonst das kleinste. Je Stufe das größte.
pub fn waehlen(
    modelle: &[SttModell],
    wunsch: Option<Stufe>,
    ohne_gross: bool,
    ram: Ram,
) -> Option<&SttModell> {
    let erlaubt = |m: &&SttModell| !(ohne_gross && m.stufe == Stufe::Gross);
    if let Some(w) = wunsch {
        return modelle
            .iter()
            .filter(erlaubt)
            .filter(|m| m.stufe == w)
            .max_by_key(|m| m.groesse);
    }
    let mut kandidaten: Vec<&SttModell> = modelle.iter().filter(erlaubt).collect();
    kandidaten.sort_by_key(|m| (m.stufe, m.groesse));
    kandidaten
        .iter()
        .rev()
        .find(|m| passt(m, ram))
        .or_else(|| kandidaten.first())
        .copied()
}

/// Ermittelt den Arbeitsspeicher (Vorgaben aus der Umgebung haben Vorrang).
pub fn ram() -> Ram {
    let env = |k: &str| {
        std::env::var(k)
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map(|mb| mb * 1024 * 1024)
    };
    let sys = system();
    Ram {
        total: env("FUNKLOCH_SPRACHE_RAM_MB").or(sys.total),
        available: env("FUNKLOCH_SPRACHE_RAM_FREI_MB").or(sys.available),
    }
}

#[cfg(target_os = "linux")]
fn system() -> Ram {
    let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    parse_meminfo(&text)
}

/// Liest `MemTotal` und `MemAvailable` (in kB) aus `/proc/meminfo`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_meminfo(text: &str) -> Ram {
    let get = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key))
            .and_then(|r| r.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
            .map(|kb| kb * 1024)
    };
    Ram {
        total: get("MemTotal:"),
        available: get("MemAvailable:"),
    }
}

#[cfg(target_os = "macos")]
fn system() -> Ram {
    let mut value: u64 = 0;
    let mut len = std::mem::size_of::<u64>();
    let name = c"hw.memsize";
    // SAFETY: name ist nullterminiert, value/len zeigen auf passenden Speicher.
    let rc = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            (&raw mut value).cast(),
            &raw mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    Ram {
        total: (rc == 0 && value > 0).then_some(value),
        // Unter macOS ist „frei“ wenig aussagekräftig (Speicher wird komprimiert
        // und zwischengespeichert); geprüft wird nur gegen den gesamten Speicher.
        available: None,
    }
}

#[cfg(windows)]
fn system() -> Ram {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: MEMORYSTATUSEX ist eine einfache C-Struktur; dwLength wird gesetzt.
    unsafe {
        let mut s: MEMORYSTATUSEX = std::mem::zeroed();
        s.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut s) != 0 {
            Ram {
                total: Some(s.ullTotalPhys),
                available: Some(s.ullAvailPhys),
            }
        } else {
            Ram::default()
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn system() -> Ram {
    Ram::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1024 * 1024;

    fn m(name: &str, stufe: Stufe, mb: u64) -> SttModell {
        SttModell {
            datei: name.into(),
            name: name.into(),
            stufe,
            groesse: mb * MB,
            nur_englisch: false,
        }
    }

    #[test]
    fn wahl_nach_speicher() {
        let alle = [
            m("klein", Stufe::Klein, 57),
            m("mittel", Stufe::Mittel, 181),
            m("gross", Stufe::Gross, 547),
        ];
        let viel = Ram {
            total: Some(16 * 1024 * MB),
            available: None,
        };
        let wenig = Ram {
            total: Some(1200 * MB),
            available: None,
        };
        let knapp = Ram {
            total: Some(16 * 1024 * MB),
            available: Some(500 * MB),
        };
        let name = |r: Option<&SttModell>| r.map(|m| m.name.clone());
        assert_eq!(
            name(waehlen(&alle, None, false, viel)).as_deref(),
            Some("gross")
        );
        assert_eq!(
            name(waehlen(&alle, None, true, viel)).as_deref(),
            Some("mittel")
        );
        assert_eq!(
            name(waehlen(&alle, None, false, wenig)).as_deref(),
            Some("klein")
        );
        // nichts passt: das kleinste
        assert_eq!(
            name(waehlen(&alle, None, false, knapp)).as_deref(),
            Some("klein")
        );
        assert_eq!(
            name(waehlen(
                &alle[1..],
                None,
                false,
                Ram {
                    total: Some(100 * MB),
                    available: None
                }
            ))
            .as_deref(),
            Some("mittel")
        );
        // Wunsch
        assert_eq!(
            name(waehlen(&alle, Some(Stufe::Klein), false, viel)).as_deref(),
            Some("klein")
        );
        assert!(waehlen(&alle, Some(Stufe::Gross), true, viel).is_none());
        assert!(waehlen(&[], None, false, viel).is_none());
        assert_eq!(bedarf(&alle[1]) / MB, 181 + 54 + 450);
    }

    #[test]
    fn meminfo() {
        let r = parse_meminfo(
            "MemTotal:       16314748 kB\nMemFree: 1 kB\nMemAvailable:    9000000 kB\n",
        );
        assert_eq!(r.total, Some(16_314_748 * 1024));
        assert_eq!(r.available, Some(9_000_000 * 1024));
    }
}
