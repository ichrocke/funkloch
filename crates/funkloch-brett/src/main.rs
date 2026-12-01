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
    {
        let mut out = std::io::stdout().lock();
        let line = serde_json::json!({ "event": "ready", "url": url });
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
    eprintln!("funkloch-brett: bereit unter {url}");

    let (tx, rx) = std::sync::mpsc::channel();
    wache::start(tx);
    let reason = rx.recv().unwrap_or("Wächter beendet");
    eprintln!("funkloch-brett: beende ({reason})");
    server.unblock();
    // Laufendes Speichern abwarten.
    let _sperre = app.brett().sperren();
    std::process::exit(0);
}
