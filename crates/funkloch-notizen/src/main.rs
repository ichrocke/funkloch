//! # Funkloch Notizen
//!
//! Einfache Notizen als lokaler HTTP-Server (FUNKLOCH.md §6, §7.3): Jede Notiz
//! ist eine Markdown-Datei im Datenordner, bedient wird im Browser. Nichts
//! wird aus dem Internet geladen.
//!
//! Ablauf: Argumente lesen → Datenordner öffnen → Server starten → genau eine
//! `ready`-Zeile auf stdout → Anfragen beantworten, bis ein Wächter
//! ([`wache`]) das Ende meldet. Vor dem Beenden wird auf laufendes Speichern
//! gewartet. Alle Meldungen gehen nach stderr.

mod args;
mod markdown;
mod seiten;
mod server;
mod speicher;
mod standard;
mod suche;
mod texte;
mod vorlagen;
mod wache;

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
            eprintln!("funkloch-notizen: {e}\n\n{}", args::HELP);
            std::process::exit(2);
        }
    };
    let args = match cmd {
        args::Command::Help => {
            print!("{}", args::HELP);
            return;
        }
        args::Command::Version => {
            println!("funkloch-notizen {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        args::Command::Run(a) => a,
    };
    let basis = match server::normalize_base(&args.base_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("funkloch-notizen: {e}");
            std::process::exit(2);
        }
    };
    let (texts, warn) = texte::Texts::load(&args.lang);
    if let Some(w) = warn {
        eprintln!("funkloch-notizen: {w}");
    }
    if args.ignored_packs > 0 {
        eprintln!(
            "funkloch-notizen: {} --pack-Angabe(n) ignoriert (Notizen brauchen keine Pakete)",
            args.ignored_packs
        );
    }

    let ordner: PathBuf = match args.daten.clone() {
        Some(d) => d,
        None => match funkloch_core::paths::resolve_data_dir(None) {
            Ok(d) => {
                let mut meldungen = Vec::new();
                let o = standard::standardordner(&d, &mut meldungen);
                for m in meldungen {
                    eprintln!("funkloch-notizen: {m}");
                }
                o
            }
            Err(e) => {
                eprintln!("funkloch-notizen: Datenverzeichnis nicht gefunden ({e}); nutze --daten <ordner>");
                std::process::exit(1);
            }
        },
    };
    let ablage = match speicher::Ablage::oeffnen(&ordner) {
        Ok(a) => a,
        Err(e) => {
            eprintln!(
                "funkloch-notizen: Notizordner {} nicht nutzbar: {e}",
                ordner.display()
            );
            std::process::exit(1);
        }
    };
    eprintln!(
        "funkloch-notizen: Notizen in {}{}",
        ordner.display(),
        if args.nur_lesen { " (nur lesen)" } else { "" }
    );

    let addr = SocketAddr::new(args.bind, args.port);
    let server = match tiny_http::Server::http(addr) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("funkloch-notizen: kann nicht auf {addr} lauschen: {e}");
            std::process::exit(1);
        }
    };
    let port = server
        .server_addr()
        .to_ip()
        .map(|a| a.port())
        .unwrap_or(args.port);
    let app = Arc::new(server::App::new(
        ablage,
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
    eprintln!("funkloch-notizen: bereit unter {url}");

    let reason = rx.recv().unwrap_or("Wächter beendet");
    eprintln!("funkloch-notizen: beende ({reason})");
    server.unblock();
    // Laufendes Speichern abwarten: Jede Änderung hält diese Sperre, bis die
    // Datei vollständig geschrieben und umbenannt ist.
    let _sperre = app.ablage().sperren();
    std::process::exit(0);
}
