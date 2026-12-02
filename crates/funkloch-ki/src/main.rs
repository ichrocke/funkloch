//! # Funkloch KI
//!
//! KI-Chat, der vollständig offline auf dem eigenen Rechner läuft
//! (FUNKLOCH.md §6, §7.3). Ein lokaler HTTP-Server liefert eine schlichte
//! Oberfläche aus und reicht Fragen an `llama-server` (llama.cpp) weiter,
//! der als Kindprozess nur auf 127.0.0.1 lauscht – oder an einen vorhandenen
//! OpenAI-kompatiblen Server (`--server-url`).
//!
//! Ablauf: Argumente lesen → Modelle finden → Server starten → genau eine
//! `ready`-Zeile auf stdout → Anfragen beantworten, bis ein Wächter ([`wache`])
//! das Ende meldet → llama-server beenden. Das Modell wird erst geladen,
//! wenn die Oberfläche es braucht. Alle Meldungen gehen nach stderr.

mod args;
mod chat;
mod gguf;
mod motor;
mod oai;
mod packs;
mod prozess;
mod server;
mod speicher;
mod texte;
mod uebersetzen;
mod wache;
mod wiki;

use std::io::Write;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Version des Moduls (eigener Versionsstand; für Testbuilds zur Bauzeit
/// über `FUNKLOCH_KI_VERSION_OVERRIDE` überschreibbar).
pub const VERSION: &str = match option_env!("FUNKLOCH_KI_VERSION_OVERRIDE") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// Threads, die Anfragen beantworten (eine Antwort streamt, Status-Abfragen laufen nebenher).
const WORKERS: usize = 6;

fn main() {
    let mut raw: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if raw.first().is_some_and(|a| a == "--hueter") {
        raw.remove(0);
        #[cfg(unix)]
        prozess::hueter(raw);
        #[cfg(not(unix))]
        {
            eprintln!("funkloch-ki: --hueter gibt es nur unter Unix");
            std::process::exit(2);
        }
    }
    let cmd = match args::parse(raw) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("funkloch-ki: {e}\n\n{}", args::HELP);
            std::process::exit(2);
        }
    };
    let args = match cmd {
        args::Command::Help => {
            print!("{}", args::HELP);
            return;
        }
        args::Command::Version => {
            println!("funkloch-ki {VERSION}");
            return;
        }
        args::Command::Run(a) => a,
    };
    let fail = |e: String| -> ! {
        eprintln!("funkloch-ki: {e}");
        std::process::exit(2);
    };
    let base = server::normalize_base(&args.base_path).unwrap_or_else(|e| fail(e));
    let remote = args
        .server_url
        .as_deref()
        .map(|u| check_local_url(u, "--server-url").unwrap_or_else(|e| fail(e)));
    let wiki = args.wiki_url.as_deref().map(|u| {
        let u = check_local_url(u, "--wiki-url").unwrap_or_else(|e| fail(e));
        wiki::Wiki::new(&u).unwrap_or_else(|e| fail(e))
    });

    let (texts, warn) = texte::Texts::load(&args.lang);
    if let Some(w) = warn {
        eprintln!("funkloch-ki: {w}");
    }

    let program = args
        .llama_server
        .clone()
        .unwrap_or_else(default_llama_server);
    let (models, backend) = match &remote {
        Some(url) => {
            if !args.packs.is_empty() {
                eprintln!("funkloch-ki: --server-url gesetzt, Sprachmodelle aus --pack werden nicht benutzt");
            }
            eprintln!("funkloch-ki: benutze den KI-Server unter {url}");
            (Vec::new(), motor::Backend::Remote { base: url.clone() })
        }
        None => {
            let (models, warnings) = packs::load(&args.packs);
            for w in &warnings {
                eprintln!("funkloch-ki: Sprachmodell übersprungen: {w}");
            }
            for m in &models {
                eprintln!(
                    "funkloch-ki: Sprachmodell „{}“ ({}, {})",
                    m.name,
                    texte::size(m.size),
                    m.info
                        .license
                        .as_deref()
                        .unwrap_or("Lizenz nicht angegeben")
                );
            }
            if models.is_empty() {
                eprintln!("funkloch-ki: kein Sprachmodell geladen");
            }
            #[cfg(target_os = "macos")]
            clear_quarantine(&program);
            (
                models.clone(),
                motor::Backend::Own {
                    program: program.clone(),
                    models,
                },
            )
        }
    };
    let llama_licenses = program
        .parent()
        .and_then(|d| std::fs::read_to_string(d.join("LIZENZEN.txt")).ok());

    let addr = SocketAddr::new(args.bind, args.port);
    let server = match tiny_http::Server::http(addr) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("funkloch-ki: kann nicht auf {addr} lauschen: {e}");
            std::process::exit(1);
        }
    };
    let port = server
        .server_addr()
        .to_ip()
        .map(|a| a.port())
        .unwrap_or(args.port);
    let lan = !args.bind.is_loopback();
    let motor = motor::Motor::start(backend);
    let setup = server::Setup {
        models,
        remote,
        wiki,
        llama_licenses,
        port,
        lan,
        base,
    };
    let app = Arc::new(server::App::new(setup, &texts, motor.clone()));

    for _ in 0..WORKERS {
        let (server, app) = (Arc::clone(&server), Arc::clone(&app));
        std::thread::spawn(move || server::serve(&server, &app));
    }

    let host = if args.bind.is_ipv6() && args.bind.is_loopback() {
        "[::1]".to_string()
    } else {
        "127.0.0.1".to_string()
    };
    let url = format!("http://{host}:{port}/");
    if lan {
        eprintln!(
            "funkloch-ki: im lokalen Netz erreichbar über Port {port} (Adresse {})",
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
    eprintln!("funkloch-ki: bereit unter {url}");

    let reason = rx.recv().unwrap_or("Wächter beendet");
    eprintln!("funkloch-ki: beende ({reason})");
    server.unblock();
    // Das Wichtigste: llama-server mitbeenden (hält sonst GB an Speicher).
    motor.shutdown(Duration::from_secs(4));
    std::process::exit(0);
}

/// `llama/llama-server[.exe]` neben dem Programm.
fn default_llama_server() -> PathBuf {
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_default();
    let name = if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    };
    dir.join("llama").join(name)
}

/// Erlaubt nur `http://` zu diesem Rechner oder ins lokale Netz (IP-Adressen,
/// keine Namen außer `localhost`): nichts soll den Rechner bzw. das lokale
/// Netz verlassen. Liefert die Adresse ohne abschließenden Schrägstrich.
fn check_local_url(url: &str, what: &str) -> Result<String, String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("{what}: nur http://-Adressen im eigenen Netz: {url}"))?;
    let hostport = rest.split('/').next().unwrap_or("");
    let host = if let Some(r) = hostport.strip_prefix('[') {
        r.split(']').next().unwrap_or("")
    } else {
        hostport.rsplit_once(':').map_or(hostport, |(h, _)| h)
    };
    let ok = host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| is_local(&ip));
    if !ok || hostport.contains('@') {
        return Err(format!(
            "{what}: nur dieser Rechner oder das lokale Netz erlaubt (IP-Adresse oder localhost): {url}"
        ));
    }
    Ok(url.trim_end_matches('/').to_string())
}

/// Loopback oder privates Netz (RFC 1918, Link-Local, IPv6 ULA).
fn is_local(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => {
            let first = v6.segments()[0];
            v6.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
        }
    }
}

/// macOS: Quarantäne-Attribut von llama-server und seinen Bibliotheken
/// entfernen (kann anhaften, wenn das Modul per Browser auf einen USB-Stick
/// geladen wurde); sonst verweigert Gatekeeper den Start. Fehler sind egal.
#[cfg(target_os = "macos")]
fn clear_quarantine(program: &std::path::Path) {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let Some(dir) = program.parent() else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let Ok(p) = CString::new(e.path().as_os_str().as_bytes()) else {
            continue;
        };
        // SAFETY: beide Zeichenketten sind nullterminiert.
        unsafe {
            libc::removexattr(p.as_ptr(), c"com.apple.quarantine".as_ptr(), 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_servers() {
        for ok in [
            "http://127.0.0.1:11434/v1",
            "http://localhost:1234/v1/",
            "http://192.168.1.20:8080/v1",
            "http://10.0.0.5/v1",
            "http://[::1]:11434/v1",
            "http://[fd00::1]:80/v1",
        ] {
            assert!(check_local_url(ok, "x").is_ok(), "{ok}");
        }
        for bad in [
            "https://api.example.com/v1",
            "http://api.example.com/v1",
            "http://8.8.8.8/v1",
            "http://127.0.0.1@evil.example/v1",
            "ftp://127.0.0.1/",
            "http://[2001:db8::1]/v1",
        ] {
            assert!(check_local_url(bad, "x").is_err(), "{bad}");
        }
        assert_eq!(
            check_local_url("http://localhost:1234/v1/", "x").unwrap(),
            "http://localhost:1234/v1"
        );
    }
}
