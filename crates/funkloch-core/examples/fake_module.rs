//! Nur für Tests (`tests/launch_process.rs`): ein Modul, das sich je nach
//! Umgebungsvariable `FAKE_MODE` unterschiedlich verhält.
//!
//! - `ready`   – Hinweis auf stdout, dann die ready-Zeile; endet, wenn stdin schließt
//! - `silent`  – meldet sich nie (Zeitlimit)
//! - `crash`   – Fehlermeldung auf stderr, Ende mit Code 3
//! - `stubborn` – ready-Zeile, ignoriert das Schließen von stdin (muss hart beendet werden)

use std::io::{Read, Write};

fn main() {
    let mode = std::env::var("FAKE_MODE").unwrap_or_default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match mode.as_str() {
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
