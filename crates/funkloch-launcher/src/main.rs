//! Funkloch – der Launcher.
//!
//! Zeigt den Katalog, installiert Module und Pakete aus lokalen Ordnern
//! (z. B. USB-Stick) und verwaltet die Bibliothek. Alle Texte stammen aus
//! `i18n/de.ftl`.

// Unter Windows im Release kein zusätzliches Konsolenfenster öffnen.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod format;
mod i18n;
mod worker;

use std::path::PathBuf;

/// Liest `--data-dir <pfad>` bzw. `--data-dir=<pfad>` von der Befehlszeile.
fn data_dir_arg(args: impl IntoIterator<Item = std::ffi::OsString>) -> Option<PathBuf> {
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        if a == "--data-dir" {
            return it.next().map(PathBuf::from);
        }
        if let Some(rest) = a.to_str().and_then(|s| s.strip_prefix("--data-dir=")) {
            return Some(PathBuf::from(rest));
        }
    }
    None
}

fn main() -> eframe::Result {
    let data_dir = data_dir_arg(std::env::args_os().skip(1));
    let loc = i18n::load();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(loc.tr("app-title"))
            .with_app_id("funkloch")
            .with_inner_size([1040.0, 740.0])
            .with_min_inner_size([640.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "funkloch",
        options,
        Box::new(move |cc| Ok(Box::new(app::FunklochApp::new(cc, loc, data_dir)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_data_dir() {
        let v = |s: &[&str]| s.iter().map(std::ffi::OsString::from).collect::<Vec<_>>();
        assert_eq!(
            data_dir_arg(v(&["--data-dir", "/x"])),
            Some(PathBuf::from("/x"))
        );
        assert_eq!(
            data_dir_arg(v(&["--data-dir=/y"])),
            Some(PathBuf::from("/y"))
        );
        assert_eq!(data_dir_arg(v(&["--other"])), None);
    }
}
