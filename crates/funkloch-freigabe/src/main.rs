//! # Funkloch Freigabe
//!
//! Macht laufende Funkloch-Module im Heimnetz erreichbar: ein kleiner
//! Webserver mit Übersichtsseite, der Anfragen an `/<pfad>/…` an das
//! zugehörige Modul auf diesem Rechner weiterreicht (Reverse-Proxy).
//! Siehe `docs/freigabe.md`.
//!
//! Ablauf: Argumente lesen → Server binden → genau eine `ready`-Zeile auf
//! stdout → Anfragen beantworten, bis ein Wächter ([`wache`]) das Ende meldet.
//! Alle Meldungen gehen nach stderr.

mod args;
mod dateien;
mod mdns;
mod netz;
mod proxy;
mod range;
mod seiten;
mod server;
mod wache;
mod zugang;

use std::io::Write;
use std::net::{SocketAddr, TcpListener};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Höchstens so viele Anfragen gleichzeitig (jede in einem eigenen Thread;
/// ein Handy lädt viele Kartenkacheln parallel, Ereignisströme bleiben offen).
const MAX_GLEICHZEITIG: usize = 256;

fn main() {
    let cmd = match args::parse_mit_umgebung(
        std::env::args_os().skip(1),
        std::env::var_os(args::CODE_UMGEBUNG),
    ) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("funkloch-freigabe: {e}\n\n{}", args::HELP);
            std::process::exit(2);
        }
    };
    let args = match cmd {
        args::Command::Help => {
            print!("{}", args::HELP);
            return;
        }
        args::Command::Version => {
            println!("funkloch-freigabe {}", server::VERSION);
            return;
        }
        args::Command::Run(a) => a,
    };

    let (_, warnung) = seiten::texte(&args.lang);
    if let Some(w) = warnung {
        eprintln!("funkloch-freigabe: {w}");
    }
    if args.alle_quellen {
        eprintln!(
            "funkloch-freigabe: Achtung: --alle-quellen – auch Geräte außerhalb des Heimnetzes werden bedient"
        );
    }

    let addr = SocketAddr::new(args.bind, args.port);
    let listener = match TcpListener::bind(addr) {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            eprintln!(
                "funkloch-freigabe: Port {} ist schon belegt. Beende das andere Programm, \
                 wähle mit --port einen anderen Port oder nimm --port 0 (freier Port).",
                args.port
            );
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("funkloch-freigabe: kann nicht auf {addr} lauschen: {e}");
            std::process::exit(1);
        }
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(args.port);
    let server = match tiny_http::Server::from_listener(listener, None) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("funkloch-freigabe: Server startet nicht: {e}");
            std::process::exit(1);
        }
    };

    let lan: Vec<String> = netz::lan_adressen(args.bind)
        .into_iter()
        .map(|ip| netz::url(ip, port))
        .collect();
    let lokal = if args.bind.is_ipv6() && (args.bind.is_loopback() || args.bind.is_unspecified()) {
        format!("http://[::1]:{port}/")
    } else {
        format!("http://127.0.0.1:{port}/")
    };
    let mut urls = lan.clone();
    if (args.bind.is_loopback() || args.bind.is_unspecified()) && !urls.contains(&lokal) {
        urls.push(lokal.clone());
    }
    let url = urls.first().cloned().unwrap_or(lokal);
    if lan.is_empty() || args.bind.is_loopback() {
        eprintln!("funkloch-freigabe: keine Adresse im Heimnetz gefunden – nur auf diesem Rechner erreichbar");
    }

    let mut app = server::App::new(args.dienste, &args.lang, args.alle_quellen);
    app.adressen = lan;
    app.rechner = netz::rechnername();
    if let Some(p) = &args.ordner {
        match dateien::Ordner::neu(p) {
            Ok(o) => {
                eprintln!("funkloch-freigabe: /dateien/ → {} (nur lesen)", p.display());
                app.ordner = Some(o);
            }
            Err(e) => {
                eprintln!("funkloch-freigabe: {e}");
                std::process::exit(2);
            }
        }
    }
    for d in &app.dienste {
        eprintln!(
            "funkloch-freigabe: /{}/ → {} (http://{}/)",
            d.pfad, d.name, d.host
        );
    }
    if let Some(code) = &args.code {
        app.zugang = Some(zugang::Zugang::neu(code, server::COOKIE));
        app.code_auch_lokal = args.code_auch_lokal;
        eprintln!(
            "funkloch-freigabe: Zugangscode ist gesetzt{}",
            if args.code_auch_lokal {
                ""
            } else {
                " (gilt nicht für Anfragen von diesem Rechner)"
            }
        );
    }

    // Name im Heimnetz (mDNS). Klappt das nicht, läuft die Freigabe mit der
    // IP-Adresse normal weiter; der Hinweis geht nur nach stderr.
    let mut anmeldung = None;
    if args.mdns && !app.adressen.is_empty() && !args.bind.is_loopback() {
        match mdns::anmelden(&args.name, port, args.bind) {
            Ok(a) => {
                if a.host != args.name {
                    eprintln!(
                        "funkloch-freigabe: Der Name {}.local ist schon vergeben, \
                         nehme stattdessen {}.local",
                        args.name, a.host
                    );
                }
                app.name_url = Some(mdns::name_url(&a.host, port));
                anmeldung = Some(a);
            }
            Err(e) => {
                eprintln!("funkloch-freigabe: Kein Name im Netz (nur die IP-Adresse geht): {e}")
            }
        }
    }
    let name_url = app.name_url.clone();
    let app = Arc::new(app);

    {
        let server = Arc::clone(&server);
        let app = Arc::clone(&app);
        std::thread::spawn(move || verteilen(&server, &app));
    }

    {
        let mut out = std::io::stdout().lock();
        let mut line = serde_json::json!({ "event": "ready", "url": url, "urls": urls });
        if let Some(n) = &name_url {
            line["name_url"] = n.clone().into();
        }
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
    eprintln!(
        "funkloch-freigabe: bereit unter {}{}",
        name_url.map(|n| format!("{n}, ")).unwrap_or_default(),
        urls.join(", ")
    );

    let (tx, rx) = std::sync::mpsc::channel();
    wache::start(tx);
    let grund = rx.recv().unwrap_or("Wächter beendet");
    eprintln!("funkloch-freigabe: beende ({grund})");
    server.unblock();
    // Goodbye-Pakete: Name und Dienst verschwinden sofort aus dem Netz.
    if let Some(a) = anmeldung {
        a.abmelden();
    }
    // Die Freigabe speichert nichts: Es gibt nichts zu sichern.
    std::process::exit(0);
}

/// Nimmt Anfragen an und beantwortet jede in einem eigenen Thread.
fn verteilen(server: &tiny_http::Server, app: &Arc<server::App>) {
    let offen = Arc::new(AtomicUsize::new(0));
    while let Ok(req) = server.recv() {
        if offen.load(Ordering::SeqCst) >= MAX_GLEICHZEITIG {
            server::senden(req, app.ausgelastet());
            continue;
        }
        offen.fetch_add(1, Ordering::SeqCst);
        let (app, zaehler) = (Arc::clone(app), Arc::clone(&offen));
        let gestartet = std::thread::Builder::new()
            .name("anfrage".into())
            .spawn(move || {
                server::bearbeiten(&app, req);
                zaehler.fetch_sub(1, Ordering::SeqCst);
            });
        if let Err(e) = gestartet {
            offen.fetch_sub(1, Ordering::SeqCst);
            eprintln!("funkloch-freigabe: Thread startet nicht: {e}");
        }
    }
}
