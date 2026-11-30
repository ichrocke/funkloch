//! Arbeitsspeicher: Wie viel hat der Rechner, wie viel ist frei, und passt
//! ein Modell? Vor dem Laden warnen ist besser, als den Rechner einzufrieren.
//!
//! Zum Ausprobieren lassen sich die Werte vorgeben:
//! `FUNKLOCH_KI_RAM_MB` (gesamt) und `FUNKLOCH_KI_RAM_FREI_MB` (frei).

use crate::packs::Model;

/// Grundbedarf von llama-server ohne Modell und Kontext (geschätzt).
const OVERHEAD: u64 = 400 * 1024 * 1024;
/// Anteil des gesamten Speichers, ab dem ein Modell als zu groß gilt.
/// (Betriebssystem, Browser und Launcher brauchen den Rest.)
const MAX_SHARE: f64 = 0.8;

/// Arbeitsspeicher des Rechners in Byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ram {
    /// Gesamt (falls bekannt).
    pub total: Option<u64>,
    /// Gerade verfügbar (falls bekannt; unter macOS nicht ermittelt).
    pub available: Option<u64>,
}

/// Ergebnis der Prüfung vor dem Laden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// Passt.
    Ok,
    /// Gerade nicht genug frei; andere Programme schließen hilft.
    Tight,
    /// Mehr, als der Rechner sinnvoll hergibt.
    TooBig,
}

impl Fit {
    /// Kennwort für die Oberfläche.
    pub fn as_str(self) -> &'static str {
        match self {
            Fit::Ok => "ok",
            Fit::Tight => "knapp",
            Fit::TooBig => "zu-gross",
        }
    }
}

/// Geschätzter Bedarf eines Modells mit `ctx` Token Kontext.
pub fn need(model: &Model, ctx: u64) -> u64 {
    // Ohne Maße: Kontext grob mit einem Achtel der Modellgröße ansetzen.
    let kv = model.info.kv_bytes(ctx).unwrap_or(model.size / 8);
    model.size.saturating_add(kv).saturating_add(OVERHEAD)
}

/// Passt der Bedarf in den Speicher?
pub fn fit(need: u64, ram: Ram) -> Fit {
    if let Some(total) = ram.total {
        if need as f64 > total as f64 * MAX_SHARE {
            return Fit::TooBig;
        }
    }
    if let Some(avail) = ram.available {
        if need > avail {
            return Fit::Tight;
        }
    }
    Fit::Ok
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
        total: env("FUNKLOCH_KI_RAM_MB").or(sys.total),
        available: env("FUNKLOCH_KI_RAM_FREI_MB").or(sys.available),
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

    const GB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn fit_levels() {
        let ram = Ram {
            total: Some(8 * GB),
            available: Some(4 * GB),
        };
        assert_eq!(fit(3 * GB, ram), Fit::Ok);
        assert_eq!(fit(5 * GB, ram), Fit::Tight);
        assert_eq!(fit(7 * GB, ram), Fit::TooBig);
        assert_eq!(fit(100 * GB, Ram::default()), Fit::Ok);
    }

    #[test]
    fn meminfo() {
        let r = parse_meminfo(
            "MemTotal:       16314748 kB\nMemFree: 1 kB\nMemAvailable:    9000000 kB\n",
        );
        assert_eq!(r.total, Some(16_314_748 * 1024));
        assert_eq!(r.available, Some(9_000_000 * 1024));
    }

    #[test]
    fn this_machine_reports_total() {
        if cfg!(any(target_os = "linux", target_os = "macos", windows)) {
            assert!(system().total.unwrap_or(0) > 256 * 1024 * 1024);
        }
    }
}
