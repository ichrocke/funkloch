//! Plattform-Erkennung (FUNKLOCH.md §4.2).
//!
//! Kennungen: `linux-x86_64`, `linux-aarch64`, `macos-x86_64`, `macos-aarch64`,
//! `macos-universal`, `windows-x86_64`, `windows-aarch64`.

use std::collections::BTreeMap;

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

/// Wählt das passende Programm aus den Builds eines Moduls.
pub fn select_build(builds: &BTreeMap<String, FileRef>) -> Option<(&str, &FileRef)> {
    platform_candidates()
        .iter()
        .find_map(|p| builds.get_key_value(*p))
        .map(|(k, v)| (k.as_str(), v))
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
