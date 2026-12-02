//! # Funkloch Karte
//!
//! Offline-Kartenviewer als lokaler HTTP-Server (FUNKLOCH.md §6, §7.2):
//! liefert PMTiles-Dateien per HTTP-Range aus und eine eingebettete
//! Oberfläche mit MapLibre GL JS. Nichts wird aus dem Internet geladen.
//!
//! Ablauf: Argumente lesen → Pakete prüfen → Server starten → genau eine
//! `ready`-Zeile auf stdout → Anfragen beantworten, bis ein Wächter
//! ([`wache`]) das Ende meldet. Alle Meldungen gehen nach stderr.

use funkloch_karte::{args, hausnummern, packs, server, strassen, texte, wache};

use std::io::Write;
use std::net::SocketAddr;
use std::sync::Arc;

/// Anzahl der Threads, die Anfragen beantworten (Kachelabrufe kommen parallel).
const WORKERS: usize = 8;

fn main() {
    let cmd = match args::parse(std::env::args_os().skip(1)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("funkloch-karte: {e}\n\n{}", args::HELP);
            std::process::exit(2);
        }
    };
    let args = match cmd {
        args::Command::Help => {
            print!("{}", args::HELP);
            return;
        }
        args::Command::Version => {
            println!("funkloch-karte {}", server::VERSION);
            return;
        }
        args::Command::Run(a) => a,
    };
    let base = match server::normalize_base(&args.base_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("funkloch-karte: {e}");
            std::process::exit(2);
        }
    };

    let (texts, warn) = texte::Texts::load(&args.lang);
    if let Some(w) = warn {
        eprintln!("funkloch-karte: {w}");
    }
    // `.adressen`-Dateien sind keine Karten, sondern Adresspakete.
    let (karten, adresspakete) = hausnummern::trennen(&args.packs);
    let (packs, warnings) = packs::load(&karten);
    for w in &warnings {
        eprintln!("funkloch-karte: Kartenpaket übersprungen: {w}");
    }
    for p in &packs {
        eprintln!(
            "funkloch-karte: Kartenpaket „{}“ ({}, Zoom {}–{}, {} Byte)",
            p.name,
            p.header.tile_type.as_str(),
            p.header.min_zoom,
            p.header.max_zoom,
            p.len
        );
    }
    if packs.is_empty() {
        eprintln!("funkloch-karte: kein Kartenpaket geladen");
    }

    let addr = SocketAddr::new(args.bind, args.port);
    let server = match tiny_http::Server::http(addr) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("funkloch-karte: kann nicht auf {addr} lauschen: {e}");
            std::process::exit(1);
        }
    };
    let port = server
        .server_addr()
        .to_ip()
        .map(|a| a.port())
        .unwrap_or(args.port);
    let lan = !args.bind.is_loopback();
    let mut app = server::App::new(packs, &texts, port, lan, &base);
    // Eigene Orte aus dem Datenordner (kaputte Datei: melden, nicht überschreiben).
    app.eigene = funkloch_karte::eigene_orte::EigeneOrte::oeffnen(args.daten.as_deref());
    if let (_, Some(k)) = app.eigene.alle() {
        eprintln!("funkloch-karte: eigene Orte nicht lesbar ({k}); die Datei bleibt unverändert, Speichern ist gesperrt");
    }
    let app = Arc::new(app);

    // Orts- und danach Straßenverzeichnis im Hintergrund aufbauen; bis dahin
    // meldet die Suche „wird vorbereitet“. Die Karte selbst ist sofort bedienbar.
    {
        let bg = Arc::clone(&app);
        let daten = args.daten.clone();
        let started = std::thread::Builder::new()
            .name("ortsverzeichnis".into())
            .spawn(move || {
                let mut log = |m: String| eprintln!("funkloch-karte: {m}");
                bg.orte.build(&bg.packs, daten.as_deref(), &mut log);
                // Danach die Straßen (brauchen die Orte für „Straße in …“).
                if let Some(orte) = bg.orte.get() {
                    bg.strassen
                        .build(&bg.packs, orte, daten.as_deref(), &mut log);
                }
                if let Some(d) = daten.as_deref() {
                    strassen::cleanup_cache(d, &bg.packs, &mut log);
                }
            });
        if let Err(e) = started {
            // Leeres Verzeichnis statt ewig „wird vorbereitet“.
            eprintln!("funkloch-karte: Ortsverzeichnis nicht gestartet: {e}");
            app.orte.build(&[], None, &mut |_| {});
            if let Some(orte) = app.orte.get() {
                app.strassen.build(&[], orte, None, &mut |_| {});
            }
        }
    }

    // Adresspakete im Hintergrund öffnen (die Prüfsumme liest jede Datei ganz);
    // bis dahin sucht die Suche ohne Hausnummern.
    if !adresspakete.is_empty() {
        let bg = Arc::clone(&app);
        let started = std::thread::Builder::new()
            .name("adresspakete".into())
            .spawn(move || {
                bg.adressen
                    .laden(&adresspakete, &mut |m| eprintln!("funkloch-karte: {m}"));
            });
        if let Err(e) = started {
            eprintln!("funkloch-karte: Adresspakete nicht geöffnet: {e}");
        }
    }

    for _ in 0..WORKERS {
        let (server, app) = (Arc::clone(&server), Arc::clone(&app));
        std::thread::spawn(move || server::serve(&server, &app));
    }

    // Die Oberfläche öffnet der Launcher immer lokal.
    let host = if args.bind.is_ipv6() && args.bind.is_loopback() {
        "[::1]".to_string()
    } else {
        "127.0.0.1".to_string()
    };
    let url = format!("http://{host}:{port}/");
    if lan {
        eprintln!(
            "funkloch-karte: im lokalen Netz erreichbar über Port {port} (Adresse {})",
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
    eprintln!("funkloch-karte: bereit unter {url}");

    let reason = rx.recv().unwrap_or("Wächter beendet");
    eprintln!("funkloch-karte: beende ({reason})");
    server.unblock();
    // Eigene Orte werden bei jeder Änderung sofort gespeichert.
    std::process::exit(0);
}
