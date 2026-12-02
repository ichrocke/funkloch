//! Ende-zu-Ende: das echte Programm vor kleinen Test-Diensten.

mod common;

use std::io::{Read, Write};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use common::*;

fn echo(r: &Resp) -> serde_json::Value {
    assert_eq!(r.status, 200, "{}", r.text());
    serde_json::from_slice(&r.body).unwrap()
}

fn kopf<'a>(v: &'a serde_json::Value, name: &str) -> Option<&'a str> {
    v["kopf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p[0].as_str().unwrap().eq_ignore_ascii_case(name))
        .map(|p| p[1].as_str().unwrap())
}

#[test]
fn ready_line_and_health() {
    let f = Freigabe::start(&[]);
    let urls = f.ready["urls"].as_array().unwrap();
    assert_eq!(
        f.ready.as_object().unwrap().len(),
        3,
        "ohne Netz kein name_url"
    );
    assert_eq!(urls[0], f.ready["url"]);
    assert_eq!(f.ready["url"], format!("http://127.0.0.1:{}/", f.port));
    let r = f.get("/health");
    assert_eq!(r.status, 200);
    let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(v["status"], "ok");
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
}

/// Im Heimnetz-Modus meldet sich die Freigabe per mDNS an. Ob das klappt, hängt
/// vom Rechner ab (Multicast, Firewall, kein Netz): Die Zeile hat `name_url`
/// nur bei Erfolg und dann in der Form `http://funkloch[-N].local:<port>/`.
/// Die Freigabe läuft in jedem Fall; die Hauptadresse bleibt die IP-Adresse.
#[test]
fn ready_line_with_name_url() {
    let mut f = Freigabe::start_mit(
        &[
            "--bind",
            "0.0.0.0",
            "--port",
            "0",
            "--name",
            "funkloch-test",
        ],
        &[],
    );
    let url = f.ready["url"].as_str().unwrap();
    assert!(!url.contains(".local"), "url bleibt die IP-Adresse: {url}");
    if let Some(n) = f.ready.get("name_url") {
        let n = n.as_str().unwrap();
        let rest = n.strip_prefix("http://funkloch-test").unwrap();
        let rest = rest.trim_start_matches(|c: char| c == '-' || c.is_ascii_digit());
        assert_eq!(rest, format!(".local:{}/", f.port), "{n}");
    }
    assert_eq!(f.get("/health").status, 200);
    // Sauberes Beenden über das Ende von stdin (meldet auch den Namen ab).
    drop(f.stdin.take());
    assert!(beendet_bald(&mut f));
}

#[test]
fn ready_line_in_lan_mode() {
    let f = Freigabe::start_mit(&["--bind", "0.0.0.0", "--port", "0", "--kein-mdns"], &[]);
    assert!(f.ready.get("name_url").is_none());
    let urls: Vec<&str> = f.ready["urls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u.as_str().unwrap())
        .collect();
    assert_eq!(urls[0], f.ready["url"].as_str().unwrap());
    let lokal = format!("http://127.0.0.1:{}/", f.port);
    assert_eq!(urls.last().copied(), Some(lokal.as_str()));
    for u in &urls {
        assert!(
            u.starts_with("http://") && u.ends_with(&format!(":{}/", f.port)),
            "{u}"
        );
    }
    // Über Loopback erreichbar.
    assert_eq!(f.get("/health").status, 200);
}

#[test]
fn start_page_lists_services() {
    let d = TestDienst::start();
    let f = Freigabe::start(&[
        "--dienst",
        &d.arg("t"),
        "--dienst",
        "karte=Funkloch Karte=http://127.0.0.1:9/",
    ]);
    let r = f.get("/");
    assert_eq!(r.status, 200);
    let html = r.text();
    assert!(html.contains("Funkloch im Netz"));
    assert!(html.contains("href=\"/t/\"") && html.contains("Test t"));
    assert!(html.contains("href=\"/karte/\"") && html.contains("Funkloch Karte"));
    assert!(!html.contains("/dateien/"));
    let csp = r.header("Content-Security-Policy").unwrap();
    assert!(csp.contains("default-src 'none'"));
    assert_eq!(r.header("X-Content-Type-Options"), Some("nosniff"));
    let css = f.get("/_freigabe/stil.css");
    assert_eq!(css.status, 200);
    assert!(css.text().contains("--accent:") && css.text().contains("prefers-color-scheme: dark"));
    assert_eq!(f.get("/gibtsnicht/").status, 404);
}

#[test]
fn prefix_removed_and_host_rewritten() {
    let d = TestDienst::start();
    let f = Freigabe::start(&["--dienst", &d.arg("t")]);
    let v = echo(&f.anfrage(
        "GET",
        "/t/suche?q=a%20b",
        &[
            ("Host", "funkloch.local:8080"),
            ("Accept-Encoding", "gzip"),
            ("Connection", "close, X-Weg"),
            ("X-Weg", "nein"),
            ("Cookie", "funkloch_freigabe=geheim; modul=1"),
        ],
        b"",
    ));
    assert_eq!(v["methode"], "GET");
    assert_eq!(v["ziel"], "/suche?q=a%20b");
    assert_eq!(
        kopf(&v, "host"),
        Some(format!("127.0.0.1:{}", d.port).as_str())
    );
    assert_eq!(kopf(&v, "accept-encoding"), Some("gzip"));
    assert_eq!(kopf(&v, "connection"), Some("close"));
    assert_eq!(kopf(&v, "x-weg"), None);
    assert_eq!(kopf(&v, "cookie"), Some("modul=1"));
    // Wurzel des Dienstes.
    assert_eq!(echo(&f.get("/t/"))["ziel"], "/");
    // Ohne Schrägstrich: Weiterleitung.
    let r = f.get("/t?x=1");
    assert_eq!((r.status, r.header("Location")), (308, Some("/t/?x=1")));
    // HEAD und POST.
    let r = f.anfrage("HEAD", "/t/x", &[], b"");
    assert_eq!(r.status, 200);
    assert!(r.header("Content-Length").unwrap().parse::<u64>().unwrap() > 0);
    let v = echo(&f.anfrage(
        "POST",
        "/t/formular",
        &[("Content-Type", "application/x-www-form-urlencoded")],
        b"a=1&b=2",
    ));
    assert_eq!(
        (v["methode"].as_str(), v["inhalt"].as_str()),
        (Some("POST"), Some("a=1&b=2"))
    );
    assert_eq!(kopf(&v, "content-length"), Some("7"));
}

#[test]
fn response_headers_passed_through() {
    let d = TestDienst::start();
    let f = Freigabe::start(&["--dienst", &d.arg("t")]);
    let r = f.get("/t/kopf");
    assert_eq!(r.status, 200);
    assert_eq!(r.text(), "kopf");
    assert_eq!(r.header("ETag"), Some("\"e1\""));
    assert_eq!(r.header("Cache-Control"), Some("max-age=60"));
    assert_eq!(
        r.header("Content-Security-Policy"),
        Some("default-src 'none'")
    );
    assert_eq!(r.header("Content-Type"), Some("text/html; charset=utf-8"));
    assert_eq!(r.header("Set-Cookie"), Some("modul=1; Path=/"));
    assert_eq!(r.header("Content-Length"), Some("4"));
    assert_eq!(r.header("X-Weg"), None);
    assert_eq!(r.header("Keep-Alive"), None);
    let r = f.get("/t/304");
    assert_eq!((r.status, r.body.len()), (304, 0));
    assert_eq!(r.header("ETag"), Some("\"e1\""));
}

#[test]
fn ranges_and_206() {
    let d = TestDienst::start();
    let f = Freigabe::start(&["--dienst", &d.arg("t")]);
    let r = f.anfrage("GET", "/t/range", &[("Range", "bytes=1000-1999")], b"");
    assert_eq!(r.status, 206);
    assert_eq!(r.header("Content-Range"), Some("bytes 1000-1999/100000"));
    assert_eq!(r.header("Content-Length"), Some("1000"));
    assert_eq!(r.header("Accept-Ranges"), Some("bytes"));
    assert_eq!(r.body, muster(1000, 2000));
    let r = f.get("/t/range");
    assert_eq!((r.status, r.body.len() as u64), (200, RANGE_LEN));
}

#[test]
fn large_response_streamed() {
    let d = TestDienst::start();
    let f = Freigabe::start(&["--dienst", &d.arg("t")]);
    let r = f.get("/t/gross");
    assert_eq!(r.status, 200);
    assert_eq!(r.header("Content-Length"), Some(GROSS.to_string().as_str()));
    assert_eq!(r.body.len() as u64, GROSS);
    assert!(r.body == muster(0, GROSS));

    // Die erste Hälfte kommt an, bevor der Dienst den Rest schickt.
    let mut s = f.verbinden();
    senden(&mut s, "GET", "/t/halb", f.port, &[], b"");
    let mut gelesen = Vec::new();
    let mut buf = vec![0u8; 64 * 1024];
    while gelesen.len() < 1024 * 1024 + 40 {
        let n = s.read(&mut buf).unwrap();
        assert!(n > 0, "Verbindung zu früh beendet");
        gelesen.extend_from_slice(&buf[..n]);
    }
    d.weiter.store(true, Ordering::SeqCst);
    s.read_to_end(&mut gelesen).unwrap();
    let r = Resp::parse(&gelesen, false);
    assert_eq!(r.body, muster(0, 2 * 1024 * 1024));
}

#[test]
fn server_sent_events_not_buffered() {
    let d = TestDienst::start();
    let f = Freigabe::start(&["--dienst", &d.arg("t")]);
    let mut s = f.verbinden();
    senden(
        &mut s,
        "GET",
        "/t/sse",
        f.port,
        &[("Accept", "text/event-stream")],
        b"",
    );
    let mut gelesen = Vec::new();
    let mut buf = [0u8; 4096];
    let start = Instant::now();
    while !String::from_utf8_lossy(&gelesen).contains("data: eins") {
        let n = s
            .read(&mut buf)
            .expect("erstes Ereignis kommt ohne Pufferung an");
        assert!(n > 0);
        gelesen.extend_from_slice(&buf[..n]);
    }
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(!String::from_utf8_lossy(&gelesen).contains("zwei"));
    d.weiter.store(true, Ordering::SeqCst);
    s.read_to_end(&mut gelesen).unwrap();
    let r = Resp::parse(&gelesen, false);
    assert_eq!(r.header("Content-Type"), Some("text/event-stream"));
    assert_eq!(r.header("Transfer-Encoding"), Some("chunked"));
    assert_eq!(r.text(), "data: eins\n\ndata: zwei\n\n");
}

#[test]
fn close_delimited_body_becomes_chunked() {
    let d = TestDienst::start();
    d.weiter.store(true, Ordering::SeqCst);
    let f = Freigabe::start(&["--dienst", &d.arg("t")]);
    let r = f.get("/t/strom");
    assert_eq!(r.header("Transfer-Encoding"), Some("chunked"));
    assert_eq!(r.text(), "erste Zeile\nzweite Zeile\n");
}

#[test]
fn redirects_stay_in_prefix() {
    let d = TestDienst::start();
    let f = Freigabe::start(&["--dienst", &d.arg("t")]);
    for (pfad, status, ziel) in [
        ("/t/weiter-absolut", 302, "/t/ziel?x=1"),
        ("/t/weiter-pfad", 301, "/t/ziel"),
        ("/t/weiter-praefix", 303, "/t/ziel"),
        ("/t/weiter-fremd", 302, "https://example.org/"),
    ] {
        let r = f.get(pfad);
        assert_eq!(
            (r.status, r.header("Location")),
            (status, Some(ziel)),
            "{pfad}"
        );
    }
}

#[test]
fn parallel_requests() {
    let d = TestDienst::start();
    let f = Freigabe::start(&["--dienst", &d.arg("t")]);
    let port = f.port;
    let start = Instant::now();
    let threads: Vec<_> = (0..40)
        .map(|_| {
            std::thread::spawn(move || {
                let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
                s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
                senden(&mut s, "GET", "/t/langsam", port, &[], b"");
                let mut raw = Vec::new();
                s.read_to_end(&mut raw).unwrap();
                Resp::parse(&raw, false)
            })
        })
        .collect();
    for t in threads {
        let r = t.join().unwrap();
        assert_eq!((r.status, r.text().as_str()), (200, "ok"));
    }
    // 40 × 0,4 s nacheinander wären 16 s.
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn keep_alive_connection_serves_several_requests() {
    let d = TestDienst::start();
    let f = Freigabe::start(&["--dienst", &d.arg("t")]);
    let mut s = f.verbinden();
    for i in 0..3 {
        senden(
            &mut s,
            "GET",
            &format!("/t/range?i={i}"),
            f.port,
            &[("Connection", "keep-alive"), ("Range", "bytes=0-9")],
            b"",
        );
        // Kopf + 10 Bytes lesen.
        let mut raw = Vec::new();
        let mut b = [0u8; 1];
        while !raw.ends_with(b"\r\n\r\n") {
            s.read_exact(&mut b).unwrap();
            raw.push(b[0]);
        }
        let mut body = [0u8; 10];
        s.read_exact(&mut body).unwrap();
        raw.extend_from_slice(&body);
        let r = Resp::parse(&raw, false);
        assert_eq!(r.status, 206);
        assert_eq!(r.body, muster(0, 10));
    }
    s.write_all(b"").unwrap();
}

#[test]
fn dead_or_broken_service_gives_502() {
    let tot = toter_port();
    let d = TestDienst::start();
    let f = Freigabe::start(&[
        "--dienst",
        &format!("tot=Funkloch Tot=http://127.0.0.1:{tot}/"),
        "--dienst",
        &d.arg("t"),
    ]);
    let start = Instant::now();
    let r = f.get("/tot/irgendwas");
    assert_eq!(r.status, 502);
    assert!(start.elapsed() < Duration::from_secs(5));
    let html = r.text();
    assert!(html.contains("Funkloch Tot antwortet nicht"), "{html}");
    assert!(html.contains("Launcher"));
    let r = f.get("/t/kaputt");
    assert_eq!(r.status, 502);
}

#[test]
fn foreign_host_rejected() {
    let d = TestDienst::start();
    let f = Freigabe::start(&["--dienst", &d.arg("t")]);
    for host in ["evil.example", "evil.example:80", "127.0.0.1.nip.io"] {
        let r = f.anfrage("GET", "/t/", &[("Host", host)], b"");
        assert_eq!(r.status, 403, "{host}");
        assert!(r.text().contains("Zahlen-Adresse"));
    }
    for host in [
        "192.168.178.20:8080",
        "funkloch.local",
        "localhost:1",
        "[::1]:80",
    ] {
        assert_eq!(
            f.anfrage("GET", "/", &[("Host", host)], b"").status,
            200,
            "{host}"
        );
    }
}

#[test]
fn client_abort_does_not_hurt() {
    let d = TestDienst::start();
    let f = Freigabe::start(&["--dienst", &d.arg("t")]);
    for _ in 0..5 {
        let mut s = f.verbinden();
        senden(&mut s, "GET", "/t/gross", f.port, &[], b"");
        let mut buf = [0u8; 1000];
        let _ = s.read(&mut buf).unwrap();
        drop(s);
    }
    assert_eq!(f.get("/t/range").status, 200);
}

#[test]
fn port_in_use_message() {
    let belegt = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = belegt.local_addr().unwrap().port().to_string();
    let out = std::process::Command::new(EXE)
        .args(["--bind", "127.0.0.1", "--port", &port])
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("belegt") && err.contains("--port 0"), "{err}");
}

#[test]
fn bad_arguments() {
    let out = std::process::Command::new(EXE)
        .args(["--dienst", "wiki=Wiki=http://192.168.1.2:80/"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("nur Module auf diesem Rechner"));
    let out = std::process::Command::new(EXE)
        .arg("--version")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        concat!("funkloch-freigabe ", env!("CARGO_PKG_VERSION"))
    );
}

fn beendet_bald(f: &mut Freigabe) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if f.child.try_wait().unwrap().is_some() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn stops_when_stdin_closes() {
    let mut f = Freigabe::start(&[]);
    drop(f.stdin.take());
    assert!(beendet_bald(&mut f));
    assert_eq!(f.child.wait().unwrap().code(), Some(0));
}

#[cfg(unix)]
#[test]
fn stops_on_sigterm() {
    let mut f = Freigabe::start(&[]);
    let ok = std::process::Command::new("kill")
        .args(["-TERM", &f.child.id().to_string()])
        .status()
        .unwrap();
    assert!(ok.success());
    assert!(beendet_bald(&mut f));
    assert_eq!(f.child.wait().unwrap().code(), Some(0));
}

#[test]
fn forwarded_headers_set_and_origin_passed() {
    let d = TestDienst::start();
    let f = Freigabe::start(&["--dienst", &d.arg("t")]);
    let v = echo(&f.anfrage(
        "POST",
        "/t/formular",
        &[
            ("Host", "192.168.178.20:8080"),
            ("Origin", "http://192.168.178.20:8080"),
            ("Content-Type", "application/x-www-form-urlencoded"),
            // Von Clients mitgeschickte Werte werden verworfen.
            ("X-Forwarded-Host", "evil.example"),
            ("X-Forwarded-Proto", "https"),
            ("x-forwarded-for", "6.6.6.6"),
            ("Forwarded", "host=evil.example"),
        ],
        b"a=1",
    ));
    assert_eq!(kopf(&v, "x-forwarded-host"), Some("192.168.178.20:8080"));
    assert_eq!(kopf(&v, "x-forwarded-proto"), Some("http"));
    assert_eq!(kopf(&v, "origin"), Some("http://192.168.178.20:8080"));
    assert_eq!(
        kopf(&v, "host"),
        Some(format!("127.0.0.1:{}", d.port).as_str())
    );
    assert_eq!(kopf(&v, "x-forwarded-for"), None);
    assert_eq!(kopf(&v, "forwarded"), None);
    let alle: Vec<&str> = v["kopf"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p[0].as_str().unwrap())
        .filter(|k| k.to_ascii_lowercase().starts_with("x-forwarded-"))
        .collect();
    assert_eq!(alle.len(), 2, "genau Host und Proto: {alle:?}");
}

/// Startet das Programm über `sh` mit kleiner Grenze für offene Dateien.
#[cfg(unix)]
fn mit_grenze(ulimit: &str) -> Freigabe {
    let mut c = std::process::Command::new("sh");
    c.arg("-c")
        .arg(format!("{ulimit}; exec \"$0\" \"$@\""))
        .arg(EXE);
    Freigabe::start_befehl(c, &["--bind", "127.0.0.1", "--port", "0"], &[], &[])
}

/// Gut hundert offene Verbindungen eines Geräts dürfen die Freigabe nicht still
/// sterben lassen (macOS erlaubt Programmen sonst nur 256 offene Dateien, jede
/// Verbindung braucht zwei): Das Programm hebt seine Grenze beim Start an.
#[cfg(unix)]
#[test]
fn viele_verbindungen_ueberlebt() {
    let f = mit_grenze("ulimit -S -n 64");
    let offen: Vec<std::net::TcpStream> = (0..100)
        .filter_map(|_| std::net::TcpStream::connect(("127.0.0.1", f.port)).ok())
        .collect();
    std::thread::sleep(Duration::from_millis(500));
    drop(offen);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(f.get("/health").status, 200);
}

/// Reicht auch die angehobene Grenze nicht für alle Plätze, nimmt die Freigabe
/// entsprechend weniger Verbindungen an und weist die übrigen ab, statt taub zu
/// werden: Sie läuft weiter und ist wieder da, sobald die Verbindungen enden.
#[cfg(unix)]
#[test]
fn kleine_dateigrenze_macht_nicht_taub() {
    let mut f = mit_grenze("ulimit -n 40");
    let offen: Vec<std::net::TcpStream> = (0..60)
        .filter_map(|_| std::net::TcpStream::connect(("127.0.0.1", f.port)).ok())
        .collect();
    // Die überzähligen bekommen eine kurze Antwort oder werden geschlossen.
    let mut abgewiesen = 0;
    for mut s in offen.iter().skip(10) {
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut b = [0u8; 12];
        match s.read(&mut b) {
            Ok(n) if b[..n].starts_with(b"HTTP/1.1 503") => abgewiesen += 1,
            Ok(0) | Err(_) => {}
            Ok(n) => panic!("unerwartet: {:?}", String::from_utf8_lossy(&b[..n])),
        }
    }
    assert!(abgewiesen > 0, "keine Verbindung bekam 503");
    assert!(f.child.try_wait().unwrap().is_none(), "läuft weiter");
    drop(offen);
    let start = Instant::now();
    loop {
        let s = std::net::TcpStream::connect(("127.0.0.1", f.port)).unwrap();
        let mut s2 = s.try_clone().unwrap();
        s2.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        senden(&mut s2, "GET", "/health", f.port, &[], b"");
        let mut raw = Vec::new();
        let _ = s2.read_to_end(&mut raw);
        if raw.starts_with(b"HTTP/1.1 200") {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "nicht wieder erreichbar: {:?}",
            String::from_utf8_lossy(&raw)
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}
