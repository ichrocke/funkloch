//! # Funkloch Sprache
//!
//! Spracheingabe (Sprache → Text) und Vorlesen (Text → Sprache) offline auf
//! diesem Rechner (`docs/sprache.md`). Ein lokaler HTTP-Server liefert eine
//! schlichte Oberfläche und die Schnittstellen `GET /api/faehigkeiten`,
//! `POST /api/stt` und `POST /api/tts`.
//!
//! - Spracheingabe: `whisper-server` (whisper.cpp, MIT) als Kindprozess auf
//!   Loopback, gestartet bei Bedarf, beendet nach Leerlauf ([`whisper`]).
//! - Vorlesen: sherpa-onnx (Apache-2.0, statisch gelinkt; Feature `tts`) mit
//!   umgewandelten Piper-Stimmen; die Lautschrift liefert das getrennte
//!   Programm eSpeak NG (GPL-3.0-or-later) über stdin/stdout ([`lautschrift`]).
//!
//! Ablauf: Argumente lesen → Pakete einlesen → Server starten → Signalwache →
//! genau eine `ready`-Zeile auf stdout → Anfragen beantworten, bis ein Wächter
//! ([`wache`]) das Ende meldet → `whisper-server` beenden. Alle Meldungen gehen
//! nach stderr. Nichts wird gespeichert.

mod args;
mod audio;
mod lautschrift;
mod pakete;
mod prozess;
mod saetze;
mod server;
mod speicher;
mod texte;
mod vorlesen;
mod wache;
mod whisper;

use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// Version des Moduls (eigener Versionsstand; für Testbuilds zur Bauzeit
/// über `FUNKLOCH_SPRACHE_VERSION_OVERRIDE` überschreibbar).
pub const VERSION: &str = match option_env!("FUNKLOCH_SPRACHE_VERSION_OVERRIDE") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// Threads, die HTTP-Anfragen beantworten (Erkennen und Vorlesen warten,
/// Seiten und `/health` sollen trotzdem antworten).
const HTTP_THREADS: usize = 10;

fn main() {
    let mut raw: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if raw.first().is_some_and(|a| a == "--hueter") {
        raw.remove(0);
        #[cfg(unix)]
        prozess::hueter(raw);
        #[cfg(not(unix))]
        {
            eprintln!("funkloch-sprache: --hueter gibt es nur unter Unix");
            std::process::exit(2);
        }
    }
    let cmd = match args::parse(raw) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("funkloch-sprache: {e}\n\n{}", args::HELP);
            std::process::exit(2);
        }
    };
    let args = match cmd {
        args::Command::Help => {
            print!("{}", args::HELP);
            return;
        }
        args::Command::Version => {
            println!("funkloch-sprache {VERSION}");
            return;
        }
        args::Command::Run(a) => *a,
    };
    let base = server::normalize_base(&args.base_path).unwrap_or_else(|e| {
        eprintln!("funkloch-sprache: {e}");
        std::process::exit(2);
    });
    let (texts, warn) = texte::Texts::load(&args.lang);
    if let Some(w) = warn {
        eprintln!("funkloch-sprache: {w}");
    }

    let pakete = pakete::einlesen(&args.packs);
    for (datei, grund) in &pakete.unbrauchbar {
        eprintln!("funkloch-sprache: übersprungen: {datei} ({grund})");
    }
    let modelle: Vec<&str> = pakete.stt.iter().map(|m| m.name.as_str()).collect();
    let stimmen: Vec<&str> = pakete
        .stimmen
        .iter()
        .map(|s| s.beschreibung.stimme.as_str())
        .collect();
    eprintln!(
        "funkloch-sprache: Erkennung: {}; Stimmen: {}",
        if modelle.is_empty() {
            "kein Modell".to_string()
        } else {
            modelle.join(", ")
        },
        if stimmen.is_empty() {
            "keine".to_string()
        } else {
            stimmen.join(", ")
        }
    );

    let dir = programmordner();
    let whisper_programm = args
        .whisper
        .clone()
        .unwrap_or_else(|| dir.join("whisper").join(exe("whisper-server")));
    let espeak_programm = args
        .espeak
        .clone()
        .unwrap_or_else(|| dir.join("espeak").join(exe("espeak-ng")));
    #[cfg(target_os = "macos")]
    for p in [&whisper_programm, &espeak_programm] {
        quarantaene_entfernen(p);
    }
    let threads = args.threads.unwrap_or_else(args::standard_threads);
    let whisper = whisper::Whisper::new(whisper::Einstellungen {
        programm: whisper_programm,
        threads,
        zeitlimit: args.zeitlimit,
        leerlauf: args.leerlauf,
    });
    let espeak = lautschrift::Espeak::neu(espeak_programm);
    let espeak_lizenz = espeak.programm.parent().and_then(|d| {
        let q = std::fs::read_to_string(d.join("QUELLE.txt")).ok()?;
        let c = std::fs::read_to_string(d.join("COPYING")).ok()?;
        Some((q, c))
    });
    let synth = vorlesen::neu(args.synth_attrappe, threads);
    if synth.is_none() {
        eprintln!("funkloch-sprache: Vorlesen ist in diesem Bau nicht enthalten (Feature tts)");
    }

    let addr = SocketAddr::new(args.bind, args.port);
    let http = match tiny_http::Server::http(addr) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("funkloch-sprache: kann nicht auf {addr} lauschen: {e}");
            std::process::exit(1);
        }
    };
    let port = http
        .server_addr()
        .to_ip()
        .map(|a| a.port())
        .unwrap_or(args.port);
    let lan = !args.bind.is_loopback();
    let app = Arc::new(server::App::new(
        server::Setup {
            pakete,
            whisper,
            espeak,
            synth,
            lizenzen: std::fs::read_to_string(dir.join("LIZENZEN.txt")).ok(),
            espeak_lizenz,
            port,
            lan,
            base,
        },
        &texts,
    ));

    for _ in 0..HTTP_THREADS {
        let (http, app) = (Arc::clone(&http), Arc::clone(&app));
        std::thread::spawn(move || server::serve(&http, &app));
    }
    // Leerlauf: whisper-server beenden, Stimme entladen (gibt Speicher frei).
    {
        let app = Arc::clone(&app);
        let leerlauf = args.leerlauf;
        let takt = (leerlauf / 4).clamp(Duration::from_millis(200), Duration::from_secs(10));
        std::thread::spawn(move || loop {
            std::thread::sleep(takt);
            if let Ok(mut w) = app.whisper().try_lock() {
                w.leerlauf();
            }
            if let Some(Ok(mut s)) = app.synth().map(|s| s.try_lock()) {
                s.leerlauf(leerlauf);
            }
        });
    }

    let host = if args.bind.is_ipv6() && args.bind.is_loopback() {
        "[::1]".to_string()
    } else {
        "127.0.0.1".to_string()
    };
    let url = format!("http://{host}:{port}/");
    if lan {
        eprintln!(
            "funkloch-sprache: im lokalen Netz erreichbar über Port {port} (Adresse {})",
            args.bind
        );
    }
    // Signalwache vor der Bereitmeldung: Wer auf „ready“ hin sofort SIGTERM schickt,
    // trifft sonst noch die Standardbehandlung (Abbruch statt sauberem Ende).
    let (tx, rx) = std::sync::mpsc::channel();
    wache::start(tx);
    {
        let mut out = std::io::stdout().lock();
        let line = serde_json::json!({ "event": "ready", "url": url });
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
    eprintln!("funkloch-sprache: bereit unter {url}");

    let reason = rx.recv().unwrap_or("Wächter beendet");
    eprintln!("funkloch-sprache: beende ({reason})");
    http.unblock();
    // whisper-server beenden – auch wenn gerade erkannt wird.
    let t = std::time::Instant::now();
    loop {
        if let Ok(mut w) = app.whisper().try_lock() {
            w.stoppen();
            break;
        }
        if t.elapsed() > Duration::from_millis(500) {
            // Eine Erkennung läuft: Der Hüter beendet whisper-server, sobald
            // dieser Prozess endet (seine Pipe schließt). Unter Windows erledigt
            // das das Job-Objekt.
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    std::process::exit(0);
}

/// Ordner des Programms.
fn programmordner() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default()
}

/// Programmname mit `.exe` unter Windows.
fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// macOS: Quarantäne-Attribut von den Hilfsprogrammen entfernen (kann
/// anhaften, wenn das Modul per Browser geladen wurde); sonst verweigert
/// Gatekeeper den Start. Fehler sind egal.
#[cfg(target_os = "macos")]
fn quarantaene_entfernen(programm: &Path) {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let Ok(p) = CString::new(programm.as_os_str().as_bytes()) else {
        return;
    };
    // SAFETY: beide Zeichenketten sind nullterminiert.
    unsafe {
        libc::removexattr(p.as_ptr(), c"com.apple.quarantine".as_ptr(), 0);
    }
}
