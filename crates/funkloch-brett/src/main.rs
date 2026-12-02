//! # Funkloch Brett
//!
//! Schwarzes Brett und Dateiablage für das Heimnetz als lokaler HTTP-Server
//! (FUNKLOCH.md §6): Aushänge sind Textdateien im Datenordner, bedient wird im
//! Browser. Andere Geräte erreichen das Brett über das Freigabe-Modul; das
//! Modul selbst lauscht nur auf Loopback. Nichts wird aus dem Internet geladen.
//!
//! Ablauf: Argumente lesen → Datenordner öffnen → Server starten → genau eine
//! `ready`-Zeile auf stdout → Anfragen beantworten, bis ein Wächter
//! ([`wache`]) das Ende meldet. Alle Meldungen gehen nach stderr.

mod ablage;
mod args;
mod seiten;
mod server;
mod speicher;
mod suche;
mod texte;
mod wache;
mod zeit;

use std::io::Write;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

/// Anzahl der Threads, die Anfragen beantworten.
const WORKERS: usize = 4;

fn main() {
    let cmd = match args::parse(std::env::args_os().skip(1)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("funkloch-brett: {e}\n\n{}", args::HELP);
            std::process::exit(2);
        }
    };
    let args = match cmd {
        args::Command::Help => {
            print!("{}", args::HELP);
            return;
        }
        args::Command::Version => {
            println!("funkloch-brett {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        args::Command::Run(a) => a,
    };
    let basis = match server::normalize_base(&args.base_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("funkloch-brett: {e}");
            std::process::exit(2);
        }
    };
    let (texts, warn) = texte::Texts::load(&args.lang);
    if let Some(w) = warn {
        eprintln!("funkloch-brett: {w}");
    }
    if args.ignored_packs > 0 {
        eprintln!(
            "funkloch-brett: {} --pack-Angabe(n) ignoriert (das Brett braucht keine Pakete)",
            args.ignored_packs
        );
    }

    let ordner: PathBuf = match args.daten.clone() {
        Some(d) => d,
        None => {
            match funkloch_core::paths::resolve_data_dir(None) {
                Ok(d) => d.join("moduldaten").join("funkloch-brett"),
                Err(e) => {
                    eprintln!("funkloch-brett: Datenverzeichnis nicht gefunden ({e}); nutze --daten <ordner>");
                    std::process::exit(1);
                }
            }
        }
    };
    let brett = match speicher::Brett::oeffnen(&ordner, args.grenzen) {
        Ok(b) => b,
        Err(e) => {
            eprintln!(
                "funkloch-brett: Datenordner {} nicht nutzbar: {e}",
                ordner.display()
            );
            std::process::exit(1);
        }
    };
    brett.aufraeumen();
    mehr_offene_dateien();
    eprintln!(
        "funkloch-brett: Daten in {}{}",
        ordner.display(),
        if args.nur_lesen { " (nur lesen)" } else { "" }
    );

    let addr = SocketAddr::new(args.bind, args.port);
    let server = match tiny_http::Server::http(addr) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("funkloch-brett: kann nicht auf {addr} lauschen: {e}");
            std::process::exit(1);
        }
    };
    let port = server
        .server_addr()
        .to_ip()
        .map(|a| a.port())
        .unwrap_or(args.port);
    let app = Arc::new(server::App::new(
        brett,
        texts.lang(),
        port,
        &basis,
        args.nur_lesen,
    ));

    for _ in 0..WORKERS {
        let (server, app) = (Arc::clone(&server), Arc::clone(&app));
        std::thread::spawn(move || server::serve(&server, &app));
    }

    let host = if args.bind.is_ipv6() {
        "[::1]"
    } else {
        "127.0.0.1"
    };
    let url = format!("http://{host}:{port}/");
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
    eprintln!("funkloch-brett: bereit unter {url}");

    annahme_ueberwachen(SocketAddr::new(args.bind, port), Arc::clone(&app));
    let reason = rx.recv().unwrap_or("Wächter beendet");
    eprintln!("funkloch-brett: beende ({reason})");
    app.beenden();
    server.unblock();
    // Laufendes Speichern abwarten.
    let _sperre = app.brett().sperren();
    std::process::exit(0);
}

/// Hebt die Grenze für offene Dateien an (macOS gibt Programmen sonst nur 256):
/// Jede Verbindung braucht zwei, jeder Download eine weitere. Ist die Grenze
/// erreicht, nimmt der Server nichts mehr an und erholt sich nicht.
#[cfg(unix)]
fn mehr_offene_dateien() {
    const ZIEL: libc::rlim_t = 2048;
    let mut g = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `g` ist ein gültiger, beschreibbarer `rlimit`.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut g) } != 0 {
        return;
    }
    let neu = ZIEL.min(g.rlim_max);
    if g.rlim_cur < neu {
        g.rlim_cur = neu;
        // SAFETY: `g` ist gültig; ein Fehlschlag ändert nichts.
        unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &g) };
    }
}

#[cfg(not(unix))]
fn mehr_offene_dateien() {}

/// Prüft regelmäßig, ob der eigene Port noch Verbindungen annimmt. tiny_http
/// beendet seine Annahme-Schleife beim ersten Fehler (etwa: zu viele offene
/// Dateien) endgültig; das Programm liefe dann weiter, ohne erreichbar zu sein.
/// Dann lieber mit einer Meldung enden – der Launcher sieht, dass es nicht läuft.
fn annahme_ueberwachen(addr: SocketAddr, app: Arc<server::App>) {
    use std::time::Duration;
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(3));
        let versuch = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(2));
        // Nur „abgelehnt“ heißt: Niemand lauscht mehr. Andere Fehler (z. B. selbst
        // gerade keine freie Datei) sagen darüber nichts.
        if versuch.is_err_and(|e| e.kind() == std::io::ErrorKind::ConnectionRefused) {
            eprintln!("funkloch-brett: Server nimmt nichts mehr an; beende");
            let _sperre = app.brett().sperren();
            std::process::exit(1);
        }
    });
}
