//! Plattform-Erkennung (FUNKLOCH.md §4.2).
//!
//! Kennungen: `linux-x86_64`, `linux-aarch64`, `macos-x86_64`, `macos-aarch64`,
//! `macos-universal`, `windows-x86_64`, `windows-aarch64`.
//!
//! Module dürfen unter Linux und Windows zusätzlich eine Vulkan-Variante
//! (Grafikkarte) anbieten: dieselbe Kennung mit dem Zusatz `-vulkan`, z. B.
//! `linux-x86_64-vulkan`. Launcher bis 0.3.x suchen nur die genauen Kennungen
//! und nehmen deshalb weiter die normale Variante; siehe [`select_module_build`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

use crate::catalog::FileRef;

/// Plattform-Kennung des laufenden Programms, falls Funkloch sie kennt.
pub const fn current_platform() -> Option<&'static str> {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("linux-x86_64")
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Some("linux-aarch64")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("macos-x86_64")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("macos-aarch64")
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("windows-x86_64")
    } else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
        Some("windows-aarch64")
    } else {
        None
    }
}

/// Passende Kennungen in bevorzugter Reihenfolge.
///
/// macOS nimmt auch `macos-universal`; Windows auf ARM kann zur Not
/// x86_64-Programme per Emulation ausführen.
pub fn platform_candidates() -> &'static [&'static str] {
    match current_platform() {
        Some("linux-x86_64") => &["linux-x86_64"],
        Some("linux-aarch64") => &["linux-aarch64"],
        Some("macos-x86_64") => &["macos-x86_64", "macos-universal"],
        Some("macos-aarch64") => &["macos-aarch64", "macos-universal"],
        Some("windows-x86_64") => &["windows-x86_64"],
        Some("windows-aarch64") => &["windows-aarch64", "windows-x86_64"],
        _ => &[],
    }
}

/// Anzeigename der eigenen Plattform (Kennung oder `unknown`).
pub fn current_platform_label() -> &'static str {
    current_platform().unwrap_or("unknown")
}

/// Wählt das passende Archiv nur nach genauer Kennung, ohne Varianten
/// (Selbstaktualisierung des Launchers). Für Module: [`select_module_build`].
pub fn select_build(builds: &BTreeMap<String, FileRef>) -> Option<(&str, &FileRef)> {
    platform_candidates()
        .iter()
        .find_map(|p| builds.get_key_value(*p))
        .map(|(k, v)| (k.as_str(), v))
}

/// Zusatz an der Plattform-Kennung für die Vulkan-Variante eines Moduls.
pub const VULKAN_SUFFIX: &str = "-vulkan";

/// Umgebungsvariable, mit der sich die Wahl der Vulkan-Variante festlegen lässt:
/// `aus` (nie), `an` (immer, wenn angeboten – auch ohne erkannten Vulkan-Loader),
/// sonst bzw. ohne Wert `auto`.
pub const GPU_ENV: &str = "FUNKLOCH_GRAFIKKARTE";

/// Soll ein Modul in der Vulkan-Variante (Grafikkarte) installiert werden?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GpuChoice {
    /// Vulkan-Variante, wenn ein Vulkan-Loader gefunden wurde (Standard).
    #[default]
    Auto,
    /// Nie die Vulkan-Variante.
    Off,
    /// Immer die Vulkan-Variante, wenn der Katalog eine anbietet.
    On,
}

impl GpuChoice {
    /// Liest einen Wert wie `aus`/`an`/`auto` (auch englisch, `0`/`1`).
    /// Unbekannte Werte gelten als `auto`.
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "aus" | "off" | "nein" | "no" | "false" | "0" | "cpu" => GpuChoice::Off,
            "an" | "ein" | "on" | "ja" | "yes" | "true" | "1" | "vulkan" => GpuChoice::On,
            _ => GpuChoice::Auto,
        }
    }

    /// Eindeutiger Wert (`an`/`aus`) aus [`GPU_ENV`]; `None`, wenn die Variable
    /// fehlt, `auto` oder unbekannt ist – dann entscheidet die Einstellung.
    pub fn env_override() -> Option<Self> {
        Some(Self::from_env()).filter(|c| *c != GpuChoice::Auto)
    }

    /// Wirksame Wahl: Umgebungsvariable (wenn eindeutig) vor der Einstellung `setting`.
    pub fn effective(setting: GpuChoice) -> Self {
        Self::env_override().unwrap_or(setting)
    }

    /// Wert aus [`GPU_ENV`] (einmal gelesen, danach zwischengespeichert).
    pub fn from_env() -> Self {
        static CHOICE: OnceLock<GpuChoice> = OnceLock::new();
        *CHOICE.get_or_init(|| {
            std::env::var(GPU_ENV)
                .map(|v| GpuChoice::parse(&v))
                .unwrap_or_default()
        })
    }
}

/// Einstellung „Grafikkarte für die KI“ des Launchers (aus `state.json`), vom
/// Launcher beim Start und bei jeder Änderung gesetzt: 0 = auto, 1 = aus, 2 = an.
static GPU_SETTING: AtomicU8 = AtomicU8::new(0);

/// Merkt sich die Einstellung des Launchers für die Paketauswahl
/// ([`select_module_build`]).
pub fn set_gpu_setting(choice: GpuChoice) {
    let v = match choice {
        GpuChoice::Auto => 0,
        GpuChoice::Off => 1,
        GpuChoice::On => 2,
    };
    GPU_SETTING.store(v, Ordering::Relaxed);
}

/// Die zuletzt mit [`set_gpu_setting`] gemerkte Einstellung.
fn gpu_setting() -> GpuChoice {
    match GPU_SETTING.load(Ordering::Relaxed) {
        1 => GpuChoice::Off,
        2 => GpuChoice::On,
        _ => GpuChoice::Auto,
    }
}

/// Ist auf diesem Rechner ein Vulkan-Loader vorhanden?
///
/// Billig und ohne Nebenwirkungen: Es wird nur nachgesehen, ob die Datei
/// existiert (`vulkan-1.dll` im Windows-Systemordner, `libvulkan.so.1` in den
/// üblichen Bibliotheksordnern unter Linux); nichts wird geladen oder
/// gestartet. Unter macOS immer `false`. Das Ergebnis wird zwischengespeichert.
pub fn has_vulkan_loader() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let name = if cfg!(windows) {
            "vulkan-1.dll"
        } else if cfg!(target_os = "linux") {
            "libvulkan.so.1"
        } else {
            return false;
        };
        file_in_any(&vulkan_loader_dirs(), name)
    })
}

/// Ordner, in denen der Vulkan-Loader üblicherweise liegt.
fn vulkan_loader_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        dirs.push(root.join("System32"));
    } else if cfg!(target_os = "linux") {
        if let Some(paths) = std::env::var_os("LD_LIBRARY_PATH") {
            dirs.extend(std::env::split_paths(&paths).filter(|p| p.is_absolute()));
        }
        let triple = if cfg!(target_arch = "aarch64") {
            "aarch64-linux-gnu"
        } else {
            "x86_64-linux-gnu"
        };
        for base in ["/usr/lib", "/lib", "/usr/local/lib"] {
            dirs.push(Path::new(base).join(triple));
        }
        for d in ["/usr/lib64", "/lib64", "/usr/lib", "/lib", "/usr/local/lib"] {
            dirs.push(PathBuf::from(d));
        }
        // NixOS stellt Grafiktreiber und Loader hier bereit.
        dirs.push(PathBuf::from("/run/opengl-driver/lib"));
    }
    dirs
}

/// Liegt eine Datei `name` in einem der Ordner?
fn file_in_any(dirs: &[PathBuf], name: &str) -> bool {
    dirs.iter().any(|d| d.join(name).is_file())
}

/// Wählt das Programm eines Moduls für diesen Rechner – mit Vulkan-Variante,
/// wenn angeboten und sinnvoll (Regel siehe [`choose_build`]). Rangfolge der
/// Wahl: Umgebungsvariable [`GPU_ENV`] (`an`/`aus`), dann die Einstellung des
/// Launchers ([`set_gpu_setting`]), sonst `auto`.
///
/// `installed_platform` ist die Kennung einer schon installierten Version
/// (aus `state.json`), falls bekannt.
pub fn select_module_build<'a>(
    builds: &'a BTreeMap<String, FileRef>,
    installed_platform: Option<&str>,
) -> Option<(&'a str, &'a FileRef)> {
    choose_build(
        builds,
        platform_candidates(),
        GpuChoice::effective(gpu_setting()),
        has_vulkan_loader(),
        installed_platform,
    )
}

/// Reine Auswahlregel (ohne Umgebung, daher testbar).
///
/// Die Vulkan-Variante (`<kennung>-vulkan`) kommt nur für die eigene
/// Plattform (erste Kennung in `candidates`, also nicht per Emulation) und nie
/// unter macOS in Frage. Sie wird bevorzugt, wenn
/// - `gpu` [`GpuChoice::On`] ist, oder
/// - `gpu` [`GpuChoice::Auto`] ist und ein Vulkan-Loader gefunden wurde
///   oder die installierte Version schon die Vulkan-Variante ist (sie enthält
///   auch alle Prozessor-Teile und läuft ohne Loader; so pendelt ein Stick
///   zwischen Rechnern nicht bei jedem Update zwischen den Varianten).
///
/// Sonst gilt die normale Variante. Gibt es nur die Vulkan-Variante, wird sie
/// genommen, außer bei [`GpuChoice::Off`].
pub fn choose_build<'a>(
    builds: &'a BTreeMap<String, FileRef>,
    candidates: &[&str],
    gpu: GpuChoice,
    vulkan_loader: bool,
    installed_platform: Option<&str>,
) -> Option<(&'a str, &'a FileRef)> {
    let get = |key: &str| builds.get_key_value(key).map(|(k, v)| (k.as_str(), v));
    let plain = || candidates.iter().find_map(|p| get(p));
    let vulkan = candidates
        .first()
        .filter(|p| !p.starts_with("macos"))
        .and_then(|p| get(&format!("{p}{VULKAN_SUFFIX}")));
    let Some(vulkan) = vulkan else {
        return plain();
    };
    let installed_vulkan = installed_platform.is_some_and(|p| p.ends_with(VULKAN_SUFFIX));
    match gpu {
        GpuChoice::Off => plain(),
        GpuChoice::On => Some(vulkan),
        GpuChoice::Auto if vulkan_loader || installed_vulkan => Some(vulkan),
        GpuChoice::Auto => plain().or(Some(vulkan)),
    }
}

/// Dateiname eines Programms auf dieser Plattform (unter Windows mit `.exe`).
pub fn executable_file_name(name: &str) -> String {
    let suffix = std::env::consts::EXE_SUFFIX;
    if suffix.is_empty() || name.to_ascii_lowercase().ends_with(suffix) {
        name.to_string()
    } else {
        format!("{name}{suffix}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_platform_on_ci_targets() {
        // Auf allen offiziell unterstützten Zielen muss eine Kennung existieren.
        if cfg!(any(
            target_os = "linux",
            target_os = "macos",
            target_os = "windows"
        )) && cfg!(any(target_arch = "x86_64", target_arch = "aarch64"))
        {
            assert!(current_platform().is_some());
            assert_eq!(platform_candidates()[0], current_platform().unwrap());
        }
    }

    #[test]
    fn selects_matching_build() {
        let file = |u: &str| FileRef {
            url: u.into(),
            sha256: "0".repeat(64),
            size: 1,
        };
        let mut builds = BTreeMap::new();
        for p in [
            "linux-x86_64",
            "linux-aarch64",
            "macos-universal",
            "windows-x86_64",
        ] {
            builds.insert(p.to_string(), file(p));
        }
        if let Some(p) = current_platform() {
            let (chosen, _) = select_build(&builds).expect("build");
            if p.starts_with("macos") {
                assert_eq!(chosen, "macos-universal");
            } else if p == "windows-aarch64" {
                assert_eq!(chosen, "windows-x86_64");
            } else {
                assert_eq!(chosen, p);
            }
        }
        assert!(select_build(&BTreeMap::new()).is_none());
    }

    fn file(u: &str) -> FileRef {
        FileRef {
            url: u.into(),
            sha256: "0".repeat(64),
            size: 1,
        }
    }

    fn builds(keys: &[&str]) -> BTreeMap<String, FileRef> {
        keys.iter().map(|k| (k.to_string(), file(k))).collect()
    }

    const LINUX: &[&str] = &["linux-x86_64"];
    const WIN: &[&str] = &["windows-x86_64"];

    fn pick(
        b: &BTreeMap<String, FileRef>,
        cand: &[&str],
        gpu: GpuChoice,
        loader: bool,
        installed: Option<&str>,
    ) -> Option<String> {
        choose_build(b, cand, gpu, loader, installed).map(|(k, _)| k.to_string())
    }

    #[test]
    fn vulkan_with_loader() {
        let b = builds(&["linux-x86_64", "linux-x86_64-vulkan", "windows-x86_64"]);
        let got = pick(&b, LINUX, GpuChoice::Auto, true, None);
        assert_eq!(got.as_deref(), Some("linux-x86_64-vulkan"));
        // Keine Vulkan-Variante für Windows im Katalog → normale Variante.
        let got = pick(&b, WIN, GpuChoice::Auto, true, None);
        assert_eq!(got.as_deref(), Some("windows-x86_64"));
    }

    #[test]
    fn plain_without_loader() {
        let b = builds(&["windows-x86_64", "windows-x86_64-vulkan"]);
        let got = pick(&b, WIN, GpuChoice::Auto, false, None);
        assert_eq!(got.as_deref(), Some("windows-x86_64"));
        let got = pick(&b, WIN, GpuChoice::Auto, false, Some("windows-x86_64"));
        assert_eq!(got.as_deref(), Some("windows-x86_64"));
    }

    #[test]
    fn old_catalog_without_variants() {
        let b = builds(&["linux-x86_64", "linux-aarch64", "windows-x86_64"]);
        for gpu in [GpuChoice::Auto, GpuChoice::On, GpuChoice::Off] {
            for loader in [false, true] {
                let got = pick(&b, LINUX, gpu, loader, None);
                assert_eq!(got.as_deref(), Some("linux-x86_64"));
            }
        }
    }

    #[test]
    fn forced_off_and_on() {
        let b = builds(&["linux-aarch64", "linux-aarch64-vulkan"]);
        let cand = &["linux-aarch64"];
        let installed = Some("linux-aarch64-vulkan");
        let got = pick(&b, cand, GpuChoice::Off, true, installed);
        assert_eq!(got.as_deref(), Some("linux-aarch64"));
        let got = pick(&b, cand, GpuChoice::On, false, None);
        assert_eq!(got.as_deref(), Some("linux-aarch64-vulkan"));
    }

    #[test]
    fn installed_vulkan_stays_vulkan() {
        // Stick wandert an einen Rechner ohne Loader: kein Wechsel beim Update.
        let b = builds(&["linux-x86_64", "linux-x86_64-vulkan"]);
        let installed = Some("linux-x86_64-vulkan");
        let got = pick(&b, LINUX, GpuChoice::Auto, false, installed);
        assert_eq!(got.as_deref(), Some("linux-x86_64-vulkan"));
    }

    #[test]
    fn only_vulkan_offered() {
        let b = builds(&["linux-x86_64-vulkan"]);
        let got = pick(&b, LINUX, GpuChoice::Auto, false, None);
        assert_eq!(got.as_deref(), Some("linux-x86_64-vulkan"));
        assert_eq!(pick(&b, LINUX, GpuChoice::Off, true, None), None);
        // Die einfache Auswahl (Selbstaktualisierung, alte Launcher) kennt keine Varianten.
        assert!(select_build(&b).is_none());
    }

    #[test]
    fn no_vulkan_on_macos_or_emulation() {
        let b = builds(&["macos-universal", "macos-universal-vulkan"]);
        let mac = &["macos-aarch64", "macos-universal"];
        let got = pick(&b, mac, GpuChoice::On, true, None);
        assert_eq!(got.as_deref(), Some("macos-universal"));
        // Windows auf ARM nimmt x86_64 per Emulation, aber nicht die Vulkan-Variante.
        let b = builds(&["windows-x86_64", "windows-x86_64-vulkan"]);
        let arm = &["windows-aarch64", "windows-x86_64"];
        let got = pick(&b, arm, GpuChoice::Auto, true, None);
        assert_eq!(got.as_deref(), Some("windows-x86_64"));
    }

    #[test]
    fn parse_gpu_choice() {
        assert_eq!(GpuChoice::parse("aus"), GpuChoice::Off);
        assert_eq!(GpuChoice::parse(" OFF "), GpuChoice::Off);
        assert_eq!(GpuChoice::parse("0"), GpuChoice::Off);
        assert_eq!(GpuChoice::parse("an"), GpuChoice::On);
        assert_eq!(GpuChoice::parse("1"), GpuChoice::On);
        assert_eq!(GpuChoice::parse("auto"), GpuChoice::Auto);
        assert_eq!(GpuChoice::parse("quatsch"), GpuChoice::Auto);
        assert_eq!(GpuChoice::parse(""), GpuChoice::Auto);
    }

    #[test]
    fn einstellung_wird_gemerkt_und_waehlt_normale_variante() {
        // Die Umgebungsvariable ist zwischengespeichert; geprüft wird hier die
        // Einstellung selbst und ihre Wirkung auf die Auswahl.
        set_gpu_setting(GpuChoice::Off);
        assert_eq!(gpu_setting(), GpuChoice::Off);
        set_gpu_setting(GpuChoice::Auto);
        assert_eq!(gpu_setting(), GpuChoice::Auto);
        let b = builds(&["linux-x86_64", "linux-x86_64-vulkan"]);
        let aus = pick(&b, LINUX, GpuChoice::Off, true, None);
        assert_eq!(aus.as_deref(), Some("linux-x86_64"));
        let auto = pick(&b, LINUX, GpuChoice::Auto, true, None);
        assert_eq!(auto.as_deref(), Some("linux-x86_64-vulkan"));
        // Ohne gesetzte Umgebungsvariable gilt die Einstellung.
        if std::env::var_os(GPU_ENV).is_none() {
            assert_eq!(GpuChoice::effective(GpuChoice::Off), GpuChoice::Off);
            assert_eq!(GpuChoice::effective(GpuChoice::Auto), GpuChoice::Auto);
            assert_eq!(GpuChoice::env_override(), None);
        }
        assert_eq!(serde_json::to_string(&GpuChoice::Off).unwrap(), "\"off\"");
    }

    #[test]
    fn loader_lookup_in_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = vec![dir.path().join("fehlt"), dir.path().to_path_buf()];
        assert!(!file_in_any(&dirs, "libvulkan.so.1"));
        std::fs::write(dir.path().join("libvulkan.so.1"), b"").unwrap();
        assert!(file_in_any(&dirs, "libvulkan.so.1"));
        if cfg!(target_os = "macos") {
            assert!(!has_vulkan_loader());
        }
    }

    #[test]
    fn exe_suffix() {
        let name = executable_file_name("funkloch-wiki");
        if cfg!(windows) {
            assert_eq!(name, "funkloch-wiki.exe");
            assert_eq!(executable_file_name("x.exe"), "x.exe");
        } else {
            assert_eq!(name, "funkloch-wiki");
        }
    }
}
