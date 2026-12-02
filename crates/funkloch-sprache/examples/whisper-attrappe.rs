//! Test-Doppelgänger für `whisper-server` (nur für die Tests in `tests/modul.rs`).
//!
//! Versteht `--host`, `--port`, `-m` (Rest wird ignoriert), lauscht auf
//! `GET /health` und `POST /inference` (multipart wie whisper.cpp). Die
//! Antwort beschreibt die empfangene WAV: „Echo: 16000 Hz, 1 Kanal, 32000 Werte,
//! Sprache de“. Verhalten über die Datei in `ATTRAPPE_STEUER` (bei jeder
//! Anfrage neu gelesen): `echo` (Standard), `absturz` (endet bei der Anfrage),
//! `haenger` (antwortet nie), `langsam` (2 s Pause), `ladefehler` (endet schon
//! beim Start). Jeder Start wird in `ATTRAPPE_LOG` notiert.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::time::Duration;

fn modus() -> String {
    std::env::var_os("ATTRAPPE_STEUER")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "echo".into())
}

fn finde(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Wert eines Formularfelds (ohne Datei).
fn feld(body: &[u8], name: &str) -> Option<String> {
    let m = format!("name=\"{name}\"\r\n\r\n");
    let i = finde(body, m.as_bytes())? + m.len();
    let ende = finde(&body[i..], b"\r\n")?;
    Some(String::from_utf8_lossy(&body[i..i + ende]).into_owned())
}

/// Beschreibt die WAV im Feld `file`.
fn wav_info(body: &[u8]) -> String {
    let Some(i) = finde(body, b"RIFF") else {
        return "keine WAV".into();
    };
    let d = &body[i..];
    if d.len() < 44 {
        return "WAV zu kurz".into();
    }
    let le16 = |o: usize| u16::from_le_bytes([d[o], d[o + 1]]);
    let le32 = |o: usize| u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
    let (kanaele, rate, bits, laenge) = (le16(22), le32(24), le16(34), le32(40));
    format!(
        "{rate} Hz, {kanaele} Kanal, {bits} Bit, {} Werte",
        laenge / u32::from(bits / 8).max(1)
    )
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let wert = |k: &str| {
        a.iter()
            .position(|x| x == k)
            .and_then(|i| a.get(i + 1))
            .cloned()
    };
    let port = wert("--port").unwrap_or_else(|| "8080".into());
    let modell = wert("-m").unwrap_or_default();
    if let Some(log) = std::env::var_os("ATTRAPPE_LOG") {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .unwrap();
        writeln!(f, "start {} {modell}", std::process::id()).unwrap();
    }
    if modus() == "ladefehler" {
        eprintln!("whisper_init_from_file: error: failed to load model '{modell}'");
        std::process::exit(1);
    }
    let l = TcpListener::bind(format!("127.0.0.1:{port}")).expect("Port frei");
    for s in l.incoming() {
        let Ok(mut s) = s else { continue };
        let mut r = BufReader::new(s.try_clone().unwrap());
        let mut zeile = String::new();
        if r.read_line(&mut zeile).is_err() {
            continue;
        }
        let mut laenge = 0usize;
        loop {
            let mut h = String::new();
            if r.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                break;
            }
            if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                laenge = v.trim().parse().unwrap_or(0);
            }
        }
        let mut body = vec![0u8; laenge];
        let _ = r.read_exact(&mut body);
        let (status, antwort) = if zeile.starts_with("GET /health") {
            (200, "{\"status\":\"ok\"}".to_string())
        } else if zeile.starts_with("POST /inference") {
            match modus().as_str() {
                "absturz" => {
                    eprintln!("GGML_ASSERT: error: absichtlich abgestürzt");
                    std::process::exit(134);
                }
                "haenger" => {
                    std::thread::sleep(Duration::from_secs(3600));
                    continue;
                }
                "langsam" => std::thread::sleep(Duration::from_secs(2)),
                _ => {}
            }
            let sprache = feld(&body, "language").unwrap_or_default();
            let format = feld(&body, "response_format").unwrap_or_default();
            let erkannt = if sprache == "auto" {
                "german"
            } else {
                "english"
            };
            let text = format!(
                " Echo: {}, Sprache {sprache}, Format {format}",
                wav_info(&body)
            );
            (
                200,
                serde_json::json!({ "text": text, "language": erkannt }).to_string(),
            )
        } else {
            (404, "{}".to_string())
        };
        let _ = write!(
            s,
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{antwort}",
            antwort.len()
        );
    }
}
