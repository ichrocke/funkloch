//! # Funkloch Übersetzer
//!
//! Übersetzt Texte offline auf diesem Rechner (FUNKLOCH.md §6,
//! `docs/uebersetzer.md`). Ein lokaler HTTP-Server liefert eine schlichte
//! Oberfläche aus und reicht Texte an `bergamot-worker` (Bergamot/Marian mit den
//! Mozilla-Modellen) weiter, der als Kindprozess über stdin/stdout arbeitet –
//! ohne Netz, nicht einmal Loopback.
//!
//! Ablauf: Argumente lesen → Sprachpakete einlesen, alten Zwischenspeicher
//! aufräumen → Server starten → Signalwache → genau eine `ready`-Zeile auf
//! stdout → Anfragen beantworten, bis ein Wächter ([`wache`]) das Ende meldet →
//! Worker beenden. Modelle werden erst beim ersten Übersetzen entpackt und
//! geladen. Alle Meldungen gehen nach stderr. Nichts wird gespeichert.
//!
//! Mit `--sprache-url` (laufendes Funkloch Sprache) gibt es „Diktieren“ und
//! „Vorlesen“; die Anfragen reicht der Übersetzer über Loopback weiter
//! ([`sprache`]).

mod args;
mod pakete;
mod server;
mod sprache;
mod stuecke;
mod texte;
mod wache;
mod worker;
mod zwischenspeicher;

use std::io::Write;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Version des Moduls (eigener Versionsstand; für Testbuilds zur Bauzeit
/// über `FUNKLOCH_UEBERSETZER_VERSION_OVERRIDE` überschreibbar).
pub const VERSION: &str = match option_env!("FUNKLOCH_UEBERSETZER_VERSION_OVERRIDE") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// Threads, die HTTP-Anfragen beantworten (Übersetzungen warten auf den
/// Worker, Seiten und `/health` sollen trotzdem antworten).
const HTTP_THREADS: usize = 8;

fn main() {
    let cmd = match args::parse(std::env::args_os().skip(1)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("funkloch-uebersetzer: {e}\n\n{}", args::HELP);
            std::process::exit(2);
        }
    };
    let args = match cmd {
        args::Command::Help => {
            print!("{}", args::HELP);
            return;
        }
        args::Command::Version => {
            println!("funkloch-uebersetzer {VERSION}");
            return;
        }
        args::Command::Run(a) => a,
    };
    let base = server::normalize_base(&args.base_path).unwrap_or_else(|e| {
        eprintln!("funkloch-uebersetzer: {e}");
        std::process::exit(2);
    });
    let sprache_url = args.sprache_url.as_deref().map(|u| {
        sprache::pruefe_url(u).unwrap_or_else(|e| {
            eprintln!("funkloch-uebersetzer: {e}");
            std::process::exit(2);
        })
    });
    match &sprache_url {
        Some(u) => eprintln!("funkloch-uebersetzer: Funkloch Sprache unter {u}"),
        None => eprintln!("funkloch-uebersetzer: ohne Funkloch Sprache (kein --sprache-url)"),
    }
    let (texts, warn) = texte::Texts::load(&args.lang);
    if let Some(w) = warn {
        eprintln!("funkloch-uebersetzer: {w}");
    }

    if let Some(v) = worker::macos_zu_alt() {
        eprintln!(
            "funkloch-uebersetzer: macOS {v} ist zu alt für bergamot-worker (braucht macOS {} oder neuer)",
            worker::MACOS_MINDESTENS
        );
    }
    let pakete = pakete::einlesen(&args.packs);
    for (datei, grund) in &pakete.unbrauchbar {
        eprintln!("funkloch-uebersetzer: übersprungen: {datei} ({grund})");
    }
    let liste: Vec<String> = pakete.richtungen.values().map(|r| r.ordner()).collect();
    if liste.is_empty() {
        eprintln!("funkloch-uebersetzer: kein Sprachpaket geladen");
    } else {
        eprintln!("funkloch-uebersetzer: Richtungen: {}", liste.join(", "));
    }

    let modelle = match &args.daten {
        Some(d) => d.join("modelle"),
        None => std::env::temp_dir().join("funkloch-uebersetzer-modelle"),
    };
    let speicher = zwischenspeicher::Speicher::new(modelle);
    let programm = args.worker.clone().unwrap_or_else(standard_worker);
    #[cfg(target_os = "macos")]
    quarantaene_entfernen(&programm);
    let worker_lizenzen = programm
        .parent()
        .and_then(|d| std::fs::read_to_string(d.join("LIZENZEN.txt")).ok());
    let worker = worker::Worker::new(worker::Einstellungen {
        programm,
        modelle: speicher.wurzel().to_path_buf(),
        threads: args.threads.unwrap_or_else(worker::standard_threads),
        // Etwas Luft über der Stückgröße (der Worker zählt genauso in Zeichen).
        max_zeichen: server::STUECK + 500,
        zeitlimit: args.zeitlimit,
    });

    let addr = SocketAddr::new(args.bind, args.port);
    let http = match tiny_http::Server::http(addr) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("funkloch-uebersetzer: kann nicht auf {addr} lauschen: {e}");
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
            speicher: speicher.clone(),
            worker,
            worker_lizenzen,
            port,
            lan,
            base,
            sprache: sprache::Sprache::new(sprache_url),
        },
        &texts,
    ));
    // Richtungen, deren Paket nicht mehr da ist, und Reste abgebrochener Läufe weg.
    speicher.aufraeumen(&app.richtungsordner());

    for _ in 0..HTTP_THREADS {
        let (http, app) = (Arc::clone(&http), Arc::clone(&app));
        std::thread::spawn(move || server::serve(&http, &app));
    }
    // Leerlauf: Worker nach einer Weile ohne Arbeit beenden (gibt Speicher frei).
    {
        let app = Arc::clone(&app);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(30));
            if let Ok(mut w) = app.worker().try_lock() {
                w.leerlauf(worker::LEERLAUF);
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
            "funkloch-uebersetzer: im lokalen Netz erreichbar über Port {port} (Adresse {})",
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
    eprintln!("funkloch-uebersetzer: bereit unter {url}");

    let reason = rx.recv().unwrap_or("Wächter beendet");
    eprintln!("funkloch-uebersetzer: beende ({reason})");
    http.unblock();
    // Worker beenden – auch wenn gerade übersetzt wird (dann hart).
    match app.worker().try_lock() {
        Ok(mut w) => w.stoppen(),
        Err(_) => {
            // Eine Übersetzung läuft; spätestens nach ihr endet der Worker selbst,
            // weil mit diesem Prozess seine Eingabe schließt.
            std::thread::sleep(Duration::from_millis(200));
            if let Ok(mut w) = app.worker().try_lock() {
                w.stoppen();
            }
        }
    }
    std::process::exit(0);
}

/// `bergamot/bergamot-worker[.exe]` neben dem Programm.
fn standard_worker() -> PathBuf {
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_default();
    let name = if cfg!(windows) {
        "bergamot-worker.exe"
    } else {
        "bergamot-worker"
    };
    dir.join("bergamot").join(name)
}

/// macOS: Quarantäne-Attribut vom Worker entfernen (kann anhaften, wenn das
/// Modul per Browser auf einen USB-Stick geladen wurde); sonst verweigert
/// Gatekeeper den Start. Fehler sind egal.
#[cfg(target_os = "macos")]
fn quarantaene_entfernen(programm: &std::path::Path) {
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
