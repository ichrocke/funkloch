//! Nur für Tests (`tests/launch_process.rs`): ein Modul, das sich je nach
//! Umgebungsvariable `FAKE_MODE` unterschiedlich verhält.
//!
//! - `ready`   – Hinweis auf stdout, dann die ready-Zeile; endet, wenn stdin schließt
//! - `silent`  – meldet sich nie (Zeitlimit)
//! - `crash`   – Fehlermeldung auf stderr, Ende mit Code 3
//! - `stubborn` – ready-Zeile, ignoriert das Schließen von stdin (muss hart beendet werden)
//! - `listen`  – wie die Freigabe: lauscht auf `--port` (belegt → Meldung, Code 1),
//!   nennt Heimnetz- und Loopback-Adresse und schreibt die Argumente nach stderr
//!
//! Statt über `FAKE_MODE` lässt sich der Modus auch mit `--fake-mode <modus>`
//! wählen (für Tests, die parallel laufen).

use std::io::{Read, Write};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1).cloned())
    };
    let mode = arg("--fake-mode")
        .or_else(|| std::env::var("FAKE_MODE").ok())
        .unwrap_or_default();
    match mode.as_str() {
        "listen" => {
            let port: u16 = arg("--port").and_then(|p| p.parse().ok()).unwrap_or(0);
            let listener = match std::net::TcpListener::bind(("127.0.0.1", port)) {
                Ok(l) => l,
                Err(_) => {
                    eprintln!("fake: Port {port} ist schon belegt");
                    std::process::exit(1);
                }
            };
            let port = listener.local_addr().unwrap().port();
            eprintln!("fake-args: {}", args.join(" "));
            println!(
                "{{\"event\":\"ready\",\"url\":\"http://192.168.1.2:{port}/\",\"urls\":[\"http://192.168.1.2:{port}/\",\"http://127.0.0.1:{port}/\"]}}"
            );
            std::io::stdout().flush().unwrap();
            let mut sink = Vec::new();
            let _ = std::io::stdin().read_to_end(&mut sink);
            drop(listener);
            return;
        }
        "crash" => {
            eprintln!("fake: kann Archiv nicht öffnen");
            std::process::exit(3);
        }
        "silent" => loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
        },
        _ => {}
    }
    let mut out = std::io::stdout();
    writeln!(out, "kein JSON").unwrap();
    writeln!(
        out,
        "{{\"event\":\"ready\",\"url\":\"http://127.0.0.1:4711/\",\"args\":{}}}",
        args.len()
    )
    .unwrap();
    out.flush().unwrap();
    eprintln!("fake: bereit");
    if mode == "stubborn" {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
    let mut sink = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut sink);
}
