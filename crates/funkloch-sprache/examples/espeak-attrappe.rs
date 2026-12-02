//! Test-Doppelgänger für `espeak-ng` (nur für die Tests in `tests/modul.rs`).
//!
//! Erwartet `--path=<ordner> -q --ipa -b 1 -v <stimme>` und den Text auf stdin.
//! Gibt den Text klein geschrieben zurück, „ei“ als „aɪ“ (zum Prüfen der
//! Doppellaut-Ersetzung). Jeder Aufruf wird mit Stimme und Text in
//! `ESPEAK_ATTRAPPE_LOG` notiert. `ESPEAK_ATTRAPPE=haenger|absturz` ändert
//! das Verhalten.

use std::io::{Read, Write};
use std::time::Duration;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let ok = a.len() == 7
        && a[0].starts_with("--path=")
        && a[1..5] == ["-q", "--ipa", "-b", "1"]
        && a[5] == "-v";
    if !ok {
        eprintln!("espeak-attrappe: unerwartete Argumente {a:?}");
        std::process::exit(2);
    }
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).unwrap();
    if let Some(log) = std::env::var_os("ESPEAK_ATTRAPPE_LOG") {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .unwrap();
        writeln!(f, "{}\t{text}", a[6]).unwrap();
    }
    match std::env::var("ESPEAK_ATTRAPPE").as_deref() {
        Ok("haenger") => std::thread::sleep(Duration::from_secs(3600)),
        Ok("absturz") => {
            eprintln!("espeak-attrappe: kaputt");
            std::process::exit(1);
        }
        _ => {}
    }
    let ipa = text.to_lowercase().replace("ei", "aɪ");
    // eSpeak schreibt eine Zeile je Teilsatz; hier eine, plus Sprachwechsel-Marke
    println!(" {} (en)(de)\n", ipa.trim());
}
