//! Test-Doppelgänger für Funkloch Sprache (für `tests/modul.rs`): beantwortet
//! `GET /api/faehigkeiten`, `POST /api/tts` (kleine WAV) und `POST /api/stt`
//! (NDJSON-Strom) so, wie das echte Modul es tut. Schreibt eine
//! `ready`-Zeile auf stdout und je Anfrage eine Zeile ins Protokoll.
//!
//! Umgebung: `ATTRAPPE_LOG` (Protokolldatei), `ATTRAPPE_MODUS`:
//!
//! - leer     – alles klappt; die Erkennung meldet nach 1,5 s das Ergebnis
//!   (dazwischen Lebenszeichen alle 0,5 s)
//! - `belegt` – Vorlesen und Erkennen antworten 503 mit JSON
//! - `kaputt` – Fähigkeiten kein JSON, Vorlesen HTML statt WAV, Erkennen eine
//!   Zeile, die kein JSON ist
//! - `abbruch` – endet nach dem ersten Lebenszeichen der Erkennung (wie ein Absturz)

use std::io::{Read, Write};
use std::time::Duration;

use serde_json::{json, Value};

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

fn kopf(req: &tiny_http::Request, name: &str) -> Option<String> {
    req.headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str().to_string())
}

fn antwort(
    req: tiny_http::Request,
    status: u16,
    typ: &str,
    inhalt: Vec<u8>,
    extra: &[(&str, &str)],
) {
    let mut h = vec![tiny_http::Header::from_bytes("Content-Type", typ).unwrap()];
    for (k, v) in extra {
        h.push(tiny_http::Header::from_bytes(*k, *v).unwrap());
    }
    let len = inhalt.len();
    let _ = req.respond(tiny_http::Response::new(
        tiny_http::StatusCode(status),
        h,
        std::io::Cursor::new(inhalt),
        Some(len),
        None,
    ));
}

fn wav(werte: usize) -> Vec<u8> {
    let mut b = Vec::new();
    let daten = (werte * 2) as u32;
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + daten).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&22050u32.to_le_bytes());
    b.extend_from_slice(&44100u32.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&daten.to_le_bytes());
    b.resize(44 + werte * 2, 0);
    b
}

fn faehigkeiten(fern: bool) -> Value {
    let stimme = |s: &str, hinweis: &str| json!({ "stimme": s, "name": s, "lizenz": "CC0-1.0", "nennung": "Test", "hinweis": hinweis, "braucht_espeak": true });
    json!({
        "version": "0.1.0",
        "spracheingabe": {
            "bereit": true, "programm": true,
            "modelle": [{ "stufe": "klein", "datei": "ggml-base-q5_1.bin", "mb": 57, "nur_englisch": false, "passt": true, "erlaubt": true }],
            "standard": "klein",
            "sprachen": [{ "code": "de", "name": "Deutsch" }, { "code": "en", "name": "Englisch" }, { "code": "fr", "name": "Französisch" }],
            "max_mb": 20, "max_sekunden": 600, "formate": ["wav"],
        },
        "vorlesen": {
            "eingebaut": true, "espeak": true, "max_zeichen": 5000, "tempo": [0.5, 2.0],
            "sprachen": [
                { "code": "de", "name": "Deutsch", "status": "bereit", "grund": null, "stimmen": [stimme("de_DE-kerstin-low", "")] },
                { "code": "en", "name": "Englisch", "status": "fehlt", "grund": null, "stimmen": [] },
                { "code": "fr", "name": "Französisch", "status": "bereit", "grund": null, "stimmen": [stimme("fr_FR-siwis-medium", "")] },
                { "code": "tr", "name": "Türkisch", "status": "nicht-verfuegbar", "grund": "Türkisch kann noch nicht vorgelesen werden.", "stimmen": [] },
                { "code": "ar", "name": "Arabisch", "status": "bereit", "grund": null, "stimmen": [stimme("ar_JO-kareem-medium", "Beta – schwache Qualität")] },
            ],
        },
        "fern": fern,
        "unbrauchbar": [],
    })
}

/// Schreibt einen NDJSON-Strom wie Funkloch Sprache (chunked, Zeile für Zeile).
fn strom(req: tiny_http::Request, zeilen: &[(u64, Value)], abbruch: bool) {
    let mut w = req.into_writer();
    let _ = w.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson; charset=utf-8\r\nTransfer-Encoding: chunked\r\nCache-Control: no-store\r\n\r\n",
    );
    let _ = w.flush();
    for (i, (warten, v)) in zeilen.iter().enumerate() {
        std::thread::sleep(Duration::from_millis(*warten));
        let mut z = match v {
            Value::String(s) => s.clone().into_bytes(),
            v => serde_json::to_vec(v).unwrap(),
        };
        z.push(b'\n');
        let _ = write!(w, "{:x}\r\n", z.len());
        let _ = w.write_all(&z);
        let _ = w.write_all(b"\r\n");
        let _ = w.flush();
        if abbruch && i == 0 {
            // Wie ein Absturz mitten in der Erkennung: Prozess endet, die
            // Verbindung bricht ohne Schluss-Chunk ab.
            std::process::exit(3);
        }
    }
    let _ = w.write_all(b"0\r\n\r\n");
    let _ = w.flush();
}

fn main() {
    let modus = std::env::var("ATTRAPPE_MODUS").unwrap_or_default();
    let server = tiny_http::Server::http("127.0.0.1:0").expect("lauschen");
    let port = server.server_addr().to_ip().unwrap().port();
    println!(
        "{}",
        json!({ "event": "ready", "url": format!("http://127.0.0.1:{port}/") })
    );
    let _ = std::io::stdout().flush();
    let server = std::sync::Arc::new(server);
    let mut threads = Vec::new();
    for _ in 0..4 {
        let server = std::sync::Arc::clone(&server);
        let modus = modus.clone();
        threads.push(std::thread::spawn(move || {
            while let Ok(mut req) = server.recv() {
                let methode = req.method().as_str().to_string();
                let url = req.url().to_string();
                let mut inhalt = Vec::new();
                let _ = req.as_reader().read_to_end(&mut inhalt);
                let fern = kopf(&req, "X-Forwarded-Host").is_some();
                let schutz = kopf(&req, "X-Funkloch-Sprache").unwrap_or_default();
                let typ = kopf(&req, "Content-Type").unwrap_or_default();
                let host = kopf(&req, "Host").unwrap_or_default();
                let zusammenfassung = if typ.starts_with("application/json") {
                    String::from_utf8_lossy(&inhalt).into_owned()
                } else {
                    format!("{} Bytes", inhalt.len())
                };
                log(&format!(
                    "{methode} {url} host={host} fern={fern} kopf={schutz} typ={typ} inhalt={zusammenfassung}"
                ));
                let (pfad, abfrage) = url.split_once('?').unwrap_or((&url, ""));
                match (methode.as_str(), pfad) {
                    ("GET", "/api/faehigkeiten") if modus == "kaputt" => {
                        antwort(req, 200, "text/html", b"<html>".to_vec(), &[]);
                    }
                    ("GET", "/api/faehigkeiten") => antwort(
                        req,
                        200,
                        "application/json",
                        serde_json::to_vec(&faehigkeiten(fern)).unwrap(),
                        &[],
                    ),
                    ("POST", _) if schutz != "1" => {
                        antwort(req, 403, "text/plain", b"Anfrage abgelehnt".to_vec(), &[]);
                    }
                    ("POST", "/api/tts" | "/api/stt") if modus == "belegt" => antwort(
                        req,
                        503,
                        "application/json",
                        br#"{"fehler":"Gerade beschaeftigt.","schluessel":"fehler-belegt","detail":""}"#.to_vec(),
                        &[("Retry-After", "3")],
                    ),
                    ("POST", "/api/tts") if modus == "kaputt" => {
                        antwort(req, 200, "text/html", b"<html>".to_vec(), &[]);
                    }
                    ("POST", "/api/tts") => {
                        let v: Value = serde_json::from_slice(&inhalt).unwrap_or(Value::Null);
                        if v["sprache"] == "en" {
                            antwort(
                                req,
                                409,
                                "application/json",
                                br#"{"fehler":"Keine Stimme.","schluessel":"fehler-keine-stimme","detail":"en"}"#.to_vec(),
                                &[],
                            );
                        } else {
                            let n = v["text"].as_str().map_or(0, |t| t.chars().count());
                            antwort(
                                req,
                                200,
                                "audio/wav",
                                wav(n * 100),
                                &[("X-Funkloch-Stimme", "de_DE-kerstin-low"), ("X-Funkloch-Dauer-Ms", "123"), ("X-Geheim", "nein")],
                            );
                        }
                    }
                    ("POST", "/api/stt") => {
                        let status = |s: &str| json!({ "art": "status", "status": s });
                        let ergebnis = json!({
                            "art": "ergebnis", "text": format!("erkannt {} Bytes ({abfrage})", inhalt.len()),
                            "sprache": "de", "sekunden": 2.5, "ms": 1500, "modell": "klein", "stille": false,
                        });
                        match modus.as_str() {
                            "kaputt" => strom(req, &[(0, status("umwandeln")), (0, Value::String("kein json".into()))], false),
                            "abbruch" => strom(req, &[(0, status("umwandeln")), (0, ergebnis)], true),
                            _ => strom(
                                req,
                                &[
                                    (0, status("umwandeln")),
                                    (500, status("erkennt")),
                                    (500, status("erkennt")),
                                    (500, ergebnis),
                                ],
                                false,
                            ),
                        }
                    }
                    _ => antwort(req, 404, "text/plain", b"nicht gefunden".to_vec(), &[]),
                }
            }
        }));
    }
    // Ende, wenn stdin schließt (wie die echten Module) – oder per Signal.
    let mut rest = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut rest);
    server.unblock();
}
