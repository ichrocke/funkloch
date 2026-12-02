//! Test-Doppelgänger für `bergamot-worker` (für `tests/modul.rs`). Eigener Name,
//! weil Beispiele im gemeinsamen `target/` landen (`funkloch-ki` hat `attrappe`).
//!
//! Spricht dasselbe Protokoll (eine JSON-Zeile je Anfrage und Antwort) und
//! „übersetzt“ in Großbuchstaben. Prüft wie der echte Worker, dass die Modelle
//! unter `--modelle <ordner>/<von>-<nach>/` liegen (sonst über Englisch).
//! Steuerung über den Text:
//!
//! - `ABSTURZ` – beendet sich ohne Antwort (wie `std::terminate` im Rechenthread)
//! - `HAENGER` – antwortet nie
//! - `FEHLER`  – antwortet mit einer Fehlerzeile
//! - `INHALT`  – antwortet mit dem Inhalt der Modelldatei (prüft das Entpacken)
//!
//! Umgebung: `ATTRAPPE_LOG` (Datei: je Start und je Anfrage eine Zeile),
//! `ATTRAPPE_LANGSAM_MS` (Wartezeit je Anfrage).

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn log(zeile: &str) {
    if let Some(p) = std::env::var_os("ATTRAPPE_LOG") {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
        {
            let _ = writeln!(f, "{zeile}");
        }
    }
}

fn modelldatei(ordner: &Path) -> Option<PathBuf> {
    std::fs::read_dir(ordner)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("model.") && n.ends_with(".bin"))
        })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let modelle = args
        .iter()
        .position(|a| a == "--modelle")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            eprintln!("attrappe: --modelle fehlt");
            std::process::exit(2)
        });
    log(&format!("start {}", args.join(" ")));
    let langsam = std::env::var("ATTRAPPE_LANGSAM_MS")
        .ok()
        .and_then(|s| s.parse().ok())
        .map(Duration::from_millis);
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for zeile in stdin.lock().lines() {
        let Ok(zeile) = zeile else { break };
        if zeile.trim().is_empty() {
            continue;
        }
        let v: serde_json::Value = match serde_json::from_str(&zeile) {
            Ok(v) => v,
            Err(_) => {
                let _ = writeln!(out, "{{\"id\":null,\"fehler\":\"ungültiges JSON\"}}");
                let _ = out.flush();
                continue;
            }
        };
        let id = v["id"].clone();
        let von = v["von"].as_str().unwrap_or("");
        let nach = v["nach"].as_str().unwrap_or("");
        let text = v["text"].as_str().unwrap_or("");
        log(&format!(
            "anfrage {von} {nach} {} html={}",
            text.chars().count(),
            v["html"]
        ));
        if let Some(d) = langsam {
            std::thread::sleep(d);
        }
        let direkt = modelle.join(format!("{von}-{nach}"));
        let da = direkt.is_dir()
            || (modelle.join(format!("{von}-en")).is_dir()
                && modelle.join(format!("en-{nach}")).is_dir());
        let antwort = if text.contains("ABSTURZ") {
            eprintln!("terminate called after throwing an instance of 'marian::Exception'");
            std::process::exit(134);
        } else if text.contains("HAENGER") {
            std::thread::sleep(Duration::from_secs(3600));
            return;
        } else if text.contains("FEHLER") {
            serde_json::json!({ "id": id, "fehler": "Testfehler" })
        } else if !da {
            serde_json::json!({ "id": id, "fehler": format!("Modell fehlt: {von}-{nach}") })
        } else if text.contains("INHALT") {
            let inhalt = modelldatei(&direkt)
                .and_then(|p| std::fs::read_to_string(p).ok())
                .unwrap_or_default();
            serde_json::json!({ "id": id, "text": inhalt })
        } else {
            serde_json::json!({ "id": id, "text": text.to_uppercase() })
        };
        let _ = writeln!(out, "{antwort}");
        let _ = out.flush();
    }
    log("ende");
}
