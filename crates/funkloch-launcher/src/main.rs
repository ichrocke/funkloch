//! Funkloch – der Launcher.
//!
//! Zeigt den Katalog, installiert Module und Pakete aus lokalen Ordnern
//! (z. B. USB-Stick) oder aus dem Internet, verwaltet die Bibliothek und
//! aktualisiert sich selbst. Alle Texte stammen aus `i18n/de.ftl`.
//!
//! Befehlszeile:
//! - `--version`: Version ausgeben und beenden (wird auch beim Probestart
//!   einer neuen Version während der Selbstaktualisierung benutzt).
//! - `--data-dir <ordner>`: anderes Datenverzeichnis.
//!
//! Auf demselben Datenverzeichnis läuft immer nur ein Launcher
//! (`funkloch.lock`, siehe `funkloch_core::instance`).
//! - nur mit Feature `screenshot`: `--debug-screenshot <datei.png> [--theme hell|dunkel] [--suche <text>]
//!   [--aufklappen|--zuklappen]
//!   [--ansicht bibliothek|katalog|quellen|einstellungen]` rendert die Oberfläche in ein PNG.
//! - nur Debug-Builds: `--debug-self-update` aktualisiert ohne Oberfläche
//!   (für lokale Ende-zu-Ende-Tests, siehe `FUNKLOCH_CATALOG_URL`).

// Unter Windows im Release kein zusätzliches Konsolenfenster öffnen.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod browser;
mod fonts;
mod format;
mod i18n;
mod icons;
mod modules;
mod online;
mod outline;
mod picker;
mod qr;
mod restart;
#[cfg(feature = "screenshot")]
mod shot;
mod style;
mod worker;

use std::path::PathBuf;
use std::process::ExitCode;

use funkloch_core::instance::{Acquired, InstanceLock};
use funkloch_core::paths::resolve_data_dir;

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

/// Einzelinstanz: Sperre auf das Datenverzeichnis nehmen. Läuft schon ein
/// anderer Launcher darauf, kommt eine Meldung und `Err` (sauber beenden).
/// Ist das Verzeichnis nicht erreichbar, wird nicht blockiert: Die Oberfläche
/// zeigt dann ihren eigenen Startfehler. Der Screenshot-Modus sperrt nicht.
fn single_instance(
    data_dir: &Option<PathBuf>,
    loc: &funkloch_core::i18n::Localizer,
    args: &[std::ffi::OsString],
) -> Result<Option<InstanceLock>, ExitCode> {
    if args.iter().any(|a| a == "--debug-screenshot") {
        return Ok(None);
    }
    let Ok(root) = resolve_data_dir(data_dir.clone()) else {
        return Ok(None);
    };
    match InstanceLock::acquire(&root) {
        Ok(Acquired::Locked(lock)) => Ok(Some(lock)),
        Ok(Acquired::Busy) => {
            let text = loc.tr("fatal-already-running");
            eprintln!("{text}");
            rfd::MessageDialog::new()
                .set_title(loc.tr("app-title"))
                .set_description(text)
                .show();
            Err(ExitCode::SUCCESS)
        }
        Err(_) => Ok(None),
    }
}

/// Fenster-Symbol: rohes RGBA (64×64), erzeugt mit `packaging/icon/make-rgba.py`.
fn window_icon() -> eframe::egui::IconData {
    eframe::egui::IconData {
        rgba: include_bytes!("../../../packaging/icon/funkloch-64.rgba").to_vec(),
        width: 64,
        height: 64,
    }
}

fn main() -> ExitCode {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("funkloch {}", worker::VERSION);
        return ExitCode::SUCCESS;
    }
    let data_dir = data_dir_arg(args.iter().cloned());
    let loc = i18n::load();
    #[cfg(debug_assertions)]
    if args.iter().any(|a| a == "--debug-self-update") {
        return debug_self_update(&loc, data_dir);
    }
    install_panic_hook(loc.tr("fatal-crash"));
    let lock = match single_instance(&data_dir, &loc, &args) {
        Ok(lock) => lock,
        Err(code) => return code,
    };
    let failed_text = loc.tr("fatal-start-failed");
    #[cfg(feature = "screenshot")]
    let shot_size = shot::parse(&args)
        .and_then(|a| a.size)
        .unwrap_or([1040.0, 740.0]);
    #[cfg(not(feature = "screenshot"))]
    let shot_size = [1040.0, 740.0];
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(loc.tr("app-title"))
            .with_app_id("funkloch")
            .with_icon(window_icon())
            .with_inner_size(shot_size)
            .with_min_inner_size([640.0, 480.0]),
        ..Default::default()
    };
    match eframe::run_native(
        "funkloch",
        options,
        Box::new(move |cc| {
            #[allow(unused_mut)]
            let mut app = app::FunklochApp::new(cc, loc, data_dir, lock);
            #[cfg(feature = "screenshot")]
            if let Some(a) = shot::parse(&args) {
                app.debug_screenshot(&cc.egui_ctx, a);
            }
            Ok(Box::new(app))
        }),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            show_fatal(&format!("{failed_text}\n\n{e}"));
            ExitCode::FAILURE
        }
    }
}

/// Zeigt einen schweren Fehler an. Unter Windows hat das Programm (Release)
/// kein Konsolenfenster – deshalb dort zusätzlich ein Meldungsfenster, damit
/// Startfehler nicht lautlos verschwinden.
fn show_fatal(text: &str) {
    eprintln!("{text}");
    #[cfg(windows)]
    win::message_box(text);
}

/// Bei einem Absturz (Panik) eine verständliche Meldung zeigen.
fn install_panic_hook(text: String) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        show_fatal(&format!("{text}\n\n{info}"));
    }));
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: *mut c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }

    const MB_OK: u32 = 0x0000_0000;
    const MB_ICONERROR: u32 = 0x0000_0010;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn message_box(text: &str) {
        let text = wide(text);
        let caption = wide("Funkloch");
        // SAFETY: Beide Zeichenketten sind nullterminiert und leben während des Aufrufs.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                caption.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

/// Nur Debug-Build: Selbstaktualisierung ohne Oberfläche (für lokale Tests
/// mit `FUNKLOCH_CATALOG_URL` und `FUNKLOCH_DEV_PUBLIC_KEY`).
#[cfg(debug_assertions)]
fn debug_self_update(loc: &funkloch_core::i18n::Localizer, data_dir: Option<PathBuf>) -> ExitCode {
    use funkloch_core::catalog::load_remote_catalog;
    use funkloch_core::install::{Installer, NoProgress};
    use funkloch_core::paths::{resolve_data_dir, DataDir};
    use funkloch_core::selfupdate::{self, ApplyOptions, Target};

    let run = || -> funkloch_core::Result<Option<String>> {
        let cfg = online::NetConfig::from_env();
        let data = DataDir::open(resolve_data_dir(data_dir)?)?;
        let installer = Installer::new(data, worker::VERSION).with_net(cfg.net.clone());
        let vc = load_remote_catalog(&cfg.net, &cfg.default_url, &cfg.trusted)?;
        let Some(offer) = selfupdate::find_update(worker::VERSION, [&vc]) else {
            return Ok(None);
        };
        let target = Target::current()?;
        selfupdate::apply(
            &installer,
            &offer,
            worker::VERSION,
            &target,
            ApplyOptions::default(),
            &mut NoProgress,
        )?;
        Ok(Some(offer.version))
    };
    match run() {
        Ok(Some(v)) => {
            println!(
                "{}",
                loc.tr_args("update-debug-done", &[("version", v.into())])
            );
            ExitCode::SUCCESS
        }
        Ok(None) => {
            println!(
                "{}",
                loc.tr_args("update-up-to-date", &[("version", worker::VERSION.into())])
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{} ({e})", loc.error(&e));
            ExitCode::FAILURE
        }
    }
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
