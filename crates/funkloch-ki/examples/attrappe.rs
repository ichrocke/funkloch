//! Test-Doppelgänger für `llama-server` (nur für die Tests in `tests/`).
//!
//! Bildet nach, was funkloch-ki braucht: `GET /health` (503 beim „Laden“,
//! dann 200), `GET /v1/models` und `POST /v1/chat/completions` mit
//! Server-Sent Events, Token für Token. Prüft `Authorization` gegen
//! `LLAMA_API_KEY` (falls gesetzt).
//!
//! Steuerung über Umgebungsvariablen:
//! - `ATTRAPPE_PIDDATEI`: eigene Prozessnummer hineinschreiben
//! - `ATTRAPPE_LOG`: Ereignisse anhängen (`start`, `geraet <wert von --device>`,
//!   `anfrage`, `fertig`, `abgebrochen`)
//! - `ATTRAPPE_MODUS`: `normal`, `startfehler` (sofort Ende mit Fehlermeldung),
//!   `absturz` (stirbt mitten in einer Antwort), `haengt` (wird nie bereit),
//!   `stur` (ignoriert SIGTERM), `grafikfehler` (scheitert wie ein kaputter
//!   Grafiktreiber, außer mit `--device none`), `immerfehler` (scheitert immer
//!   mit derselben Grafik-Fehlermeldung, auch ohne Grafikkarte)
//! - `ATTRAPPE_LADEZEIT_MS`: so lange antwortet `/health` mit 503 (Standard 300)
//!
//! Die Antwort hängt von der Frage ab: enthält sie „lang“, kommen 200 Token
//! im Abstand von 20 ms; enthält sie „html“, kommt Text mit HTML-Zeichen.
//! Mit der Übersetzungsanweisung als Systemnachricht steht diese als Zeile
//! `system …` im Protokoll, und die Antwort beginnt mit „Übersetzt: “.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

fn log(what: &str) {
    if let Ok(p) = std::env::var("ATTRAPPE_LOG") {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
        {
            let _ = writeln!(f, "{what}");
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1).cloned())
    };
    let port: u16 = arg("--port").and_then(|p| p.parse().ok()).unwrap_or(0);
    let mode = std::env::var("ATTRAPPE_MODUS").unwrap_or_else(|_| "normal".into());
    if let Ok(p) = std::env::var("ATTRAPPE_PIDDATEI") {
        let _ = std::fs::write(p, std::process::id().to_string());
    }
    log("start");
    let device = arg("--device");
    log(&format!("geraet {}", device.as_deref().unwrap_or("auto")));
    if mode == "immerfehler" || (mode == "grafikfehler" && device.as_deref() != Some("none")) {
        eprintln!("ggml_vulkan: Device memory allocation of size 4096 failed.");
        eprintln!("llama_model_load: error loading model: failed to allocate buffer");
        std::process::exit(1);
    }
    if mode == "startfehler" {
        eprintln!("llama_model_load: error loading model: unknown model architecture: 'attrappe'");
        std::process::exit(1);
    }
    #[cfg(unix)]
    if mode == "stur" {
        // SAFETY: SIG_IGN für SIGTERM ist harmlos.
        unsafe {
            libc::signal(libc::SIGTERM, libc::SIG_IGN);
        }
    }
    let load: u64 = std::env::var("ATTRAPPE_LADEZEIT_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("Port belegt");
    if port == 0 {
        // Für Tests, die die Attrappe direkt als „fremden Server“ starten.
        println!("{}", listener.local_addr().unwrap().port());
    }
    eprintln!("attrappe: lauscht auf {}", listener.local_addr().unwrap());
    let started = Instant::now();
    for conn in listener.incoming().flatten() {
        let mode = mode.clone();
        std::thread::spawn(move || {
            let ready = mode != "haengt" && started.elapsed() >= Duration::from_millis(load);
            let _ = handle(conn, ready, &mode);
        });
    }
}

fn handle(mut s: TcpStream, ready: bool, mode: &str) -> std::io::Result<()> {
    let mut r = BufReader::new(s.try_clone()?);
    let mut first = String::new();
    r.read_line(&mut first)?;
    let mut len = 0usize;
    let mut auth = String::new();
    loop {
        let mut l = String::new();
        r.read_line(&mut l)?;
        if l == "\r\n" || l.is_empty() {
            break;
        }
        let lower = l.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("content-length:") {
            len = v.trim().parse().unwrap_or(0);
        }
        if lower.starts_with("authorization:") {
            auth = l["authorization:".len()..].trim().to_string();
        }
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body)?;
    let path = first.split(' ').nth(1).unwrap_or("/").to_string();
    let reply = |s: &mut TcpStream, status: &str, body: &str| {
        write!(
            s,
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    };
    if path == "/health" {
        return if ready {
            reply(&mut s, "200 OK", "{\"status\":\"ok\"}")
        } else {
            reply(
                &mut s,
                "503 Service Unavailable",
                "{\"error\":{\"code\":503,\"message\":\"Loading model\"}}",
            )
        };
    }
    if let Ok(k) = std::env::var("LLAMA_API_KEY") {
        if auth != format!("Bearer {k}") {
            return reply(
                &mut s,
                "401 Unauthorized",
                "{\"error\":{\"message\":\"Invalid API Key\"}}",
            );
        }
    }
    if path == "/v1/models" {
        return reply(
            &mut s,
            "200 OK",
            "{\"object\":\"list\",\"data\":[{\"id\":\"attrappe-1\"},{\"id\":\"attrappe-2\"}]}",
        );
    }
    if path != "/v1/chat/completions" {
        return reply(&mut s, "404 Not Found", "{}");
    }
    let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
    let mut question = v["messages"]
        .as_array()
        .and_then(|m| m.last())
        .and_then(|m| m["content"].as_str())
        .unwrap_or("")
        .to_string();
    if let Some((_, rest)) = question.split_once("Text:\n\"\"\"\n") {
        // Übersetzungsanfrage: der Text steht zwischen den Markierungen.
        question = rest
            .rsplit_once("\n\"\"\"\n\nTranslate")
            .map_or(rest, |(t, _)| t)
            .to_string();
    }
    log("anfrage");
    let system = v["messages"]
        .as_array()
        .and_then(|m| m.first())
        .filter(|m| m["role"] == "system")
        .and_then(|m| m["content"].as_str())
        .unwrap_or("")
        .to_string();
    let translating = system.contains("translation engine");
    if translating {
        log(&format!("system {}", system.replace('\n', " | ")));
    }
    log(&format!(
        "nachrichten {}",
        v["messages"].as_array().map_or(0, Vec::len)
    ));
    let tokens: Vec<String> = if question.contains("lang") {
        (0..200).map(|i| format!("Wort{i} ")).collect()
    } else if question.contains("html") {
        vec![
            "<b>fett</b> ".into(),
            "<script>alert(1)</script> ".into(),
            "&amp;".into(),
        ]
    } else {
        format!(
            "{}{question}",
            if translating {
                "Übersetzt: "
            } else {
                "Antwort auf: "
            }
        )
        .split_inclusive(' ')
        .map(str::to_string)
        .collect()
    };
    let delay = if question.contains("lang") { 20 } else { 5 };
    write!(
        s,
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n"
    )?;
    for (i, t) in tokens.iter().enumerate() {
        if mode == "absturz" && i == 3 {
            log("absturz");
            std::process::exit(3);
        }
        let ev = serde_json::json!({"choices":[{"index":0,"delta":{"content":t}}]});
        if write!(s, "data: {ev}\n\n")
            .and_then(|()| s.flush())
            .is_err()
        {
            log("abgebrochen");
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(delay));
    }
    let end = serde_json::json!({"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]});
    if write!(s, "data: {end}\n\ndata: [DONE]\n\n").is_err() {
        log("abgebrochen");
        return Ok(());
    }
    log("fertig");
    Ok(())
}
