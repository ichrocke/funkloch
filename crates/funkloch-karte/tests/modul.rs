//! Ende-zu-Ende-Tests: das echte Programm starten und per HTTP abfragen.
//! Kartendaten sind synthetisch (nur Kopf + Füllbytes) – es geht um
//! Modul-Schnittstelle, Range-Verhalten, Kopfzeilen und Beenden.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

const EXE: &str = env!("CARGO_BIN_EXE_funkloch-karte");

/// Gültiger PMTiles-v3-Kopf (127 Byte); Kacheldaten = Rest der Datei.
fn header(file_len: u64) -> Vec<u8> {
    let mut b = b"PMTiles".to_vec();
    b.push(3);
    let h = 127u64;
    for v in [h, 0, h, 0, h, 0, h, file_len - h, 0, 0, 0] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(&[1, 1, 2, 1, 0, 14]);
    for v in [84_000_000i32, 519_500_000, 86_200_000, 520_800_000, 0] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.truncate(118);
    b.push(12);
    for v in [85_100_000i32, 520_150_000] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    assert_eq!(b.len(), 127);
    b
}

/// Datei mit Kopf und Bytes `i % 251` (gut prüfbar).
fn pack(dir: &Path, name: &str, len: u64) -> PathBuf {
    let p = dir.join(name);
    let mut data = header(len);
    data.extend((127..len).map(|i| (i % 251) as u8));
    std::fs::write(&p, data).unwrap();
    p
}

struct Modul {
    child: Child,
    stdin: Option<ChildStdin>,
    port: u16,
    url: String,
    stdout: BufReader<std::process::ChildStdout>,
}

impl Modul {
    fn start(args: &[&str]) -> Self {
        let mut child = Command::new(EXE)
            .args(["--bind", "127.0.0.1", "--port", "0", "--lang", "de"])
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        let v: serde_json::Value = serde_json::from_str(line.trim()).expect("ready-Zeile ist JSON");
        assert_eq!(v["event"], "ready");
        assert_eq!(v.as_object().unwrap().len(), 2, "nur event und url");
        let url = v["url"].as_str().unwrap().to_string();
        let port: u16 = url
            .trim_start_matches("http://127.0.0.1:")
            .trim_end_matches('/')
            .parse()
            .expect("URL http://127.0.0.1:<port>/");
        assert_ne!(port, 0);
        Modul {
            child,
            stdin,
            port,
            url,
            stdout,
        }
    }

    fn get(&self, path: &str, extra: &[(&str, &str)]) -> Resp {
        self.request("GET", path, &format!("127.0.0.1:{}", self.port), extra)
    }

    fn request(&self, method: &str, path: &str, host: &str, extra: &[(&str, &str)]) -> Resp {
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n");
        for (k, v) in extra {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        s.write_all(req.as_bytes()).unwrap();
        let mut raw = Vec::new();
        s.read_to_end(&mut raw).unwrap();
        Resp::parse(&raw)
    }
}

impl Drop for Modul {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Debug)]
struct Resp {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Resp {
    fn parse(raw: &[u8]) -> Self {
        let end = raw
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("Kopf vollständig");
        let head = std::str::from_utf8(&raw[..end]).unwrap();
        let mut lines = head.split("\r\n");
        let status = lines
            .next()
            .unwrap()
            .split(' ')
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        let headers = lines
            .filter_map(|l| l.split_once(':'))
            .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
            .collect();
        Resp {
            status,
            headers,
            body: raw[end + 4..].to_vec(),
        }
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

fn expected(start: u64, end_incl: u64) -> Vec<u8> {
    (start..=end_incl).map(|i| (i % 251) as u8).collect()
}

#[test]
fn ready_health_and_security() {
    let dir = tempfile::tempdir().unwrap();
    pack(dir.path(), "stadt.pmtiles", 5000);
    let m = Modul::start(&["--pack", dir.path().join("stadt.pmtiles").to_str().unwrap()]);
    assert!(m.url.starts_with("http://127.0.0.1:"));

    let r = m.get("/health", &[]);
    assert_eq!(r.status, 200);
    let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(v["status"], "ok");
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));

    // DNS-Rebinding: fremder Name wird abgelehnt, localhost akzeptiert.
    let host_ok = format!("localhost:{}", m.port);
    let host_bad = format!("angreifer.example:{}", m.port);
    assert_eq!(m.request("GET", "/health", &host_ok, &[]).status, 200);
    assert_eq!(m.request("GET", "/", &host_bad, &[]).status, 403);
    assert_eq!(m.request("GET", "/", "127.0.0.1:1", &[]).status, 403);

    let r = m.get("/", &[]);
    assert_eq!(r.status, 200);
    let csp = r.header("content-security-policy").expect("CSP");
    for part in [
        "default-src 'none'",
        "connect-src 'self'",
        "script-src 'self'",
        "worker-src 'self' blob:",
    ] {
        assert!(csp.contains(part), "{part} fehlt in {csp}");
    }
    assert!(!csp.contains("http"));
    let html = String::from_utf8(r.body).unwrap();
    assert!(html.contains("<base href=\"/\">"));
    assert!(html.contains("© OpenStreetMap-Mitwirkende"));

    let r = m.get("/api/karten", &[]);
    let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(v["karten"][0]["id"], "stadt");
    assert_eq!(v["karten"][0]["maxzoom"], 14);

    let r = m.get("/stil/stadt/dunkel.json", &[]);
    assert_eq!(r.status, 200);
    let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(v["version"], 8);

    let r = m.get("/lizenzen", &[]);
    let html = String::from_utf8(r.body).unwrap();
    assert!(html.contains("openstreetmap.org/copyright"));
    assert!(html.contains("ESA WorldCover"));
    assert!(html.contains("BSD-3-Clause"));
}

#[test]
fn range_requests() {
    let dir = tempfile::tempdir().unwrap();
    let len = 70_000u64;
    pack(dir.path(), "a.pmtiles", len);
    pack(dir.path(), "b.pmtiles", 3000);
    // Ordner als Paketquelle: beide Dateien.
    let m = Modul::start(&["--pack", dir.path().to_str().unwrap()]);

    // pmtiles.js liest zuerst die ersten 16 KiB.
    let r = m.get("/karten/a.pmtiles", &[("Range", "bytes=0-16383")]);
    assert_eq!(r.status, 206);
    assert_eq!(
        r.header("content-range"),
        Some(&*format!("bytes 0-16383/{len}"))
    );
    assert_eq!(r.header("content-length"), Some("16384"));
    assert_eq!(r.header("accept-ranges"), Some("bytes"));
    assert_eq!(&r.body[..7], b"PMTiles");
    assert_eq!(r.body.len(), 16384);
    let etag = r.header("etag").expect("ETag").to_string();

    // Mitte, Ende, Suffix
    let r = m.get("/karten/a.pmtiles", &[("Range", "bytes=1000-1999")]);
    assert_eq!(r.body, expected(1000, 1999));
    let r = m.get("/karten/a.pmtiles", &[("Range", "bytes=69990-80000")]);
    assert_eq!(r.status, 206);
    assert_eq!(
        r.header("content-range"),
        Some(&*format!("bytes 69990-69999/{len}"))
    );
    assert_eq!(r.body, expected(69990, 69999));
    let r = m.get("/karten/a.pmtiles", &[("Range", "bytes=-5")]);
    assert_eq!(r.body, expected(len - 5, len - 1));

    // Hinter dem Ende: 416 mit Content-Range */Länge
    let r = m.get("/karten/a.pmtiles", &[("Range", &format!("bytes={len}-"))]);
    assert_eq!(r.status, 416);
    assert_eq!(r.header("content-range"), Some(&*format!("bytes */{len}")));

    // Ohne Range: ganze Datei
    let r = m.get("/karten/b.pmtiles", &[]);
    assert_eq!(r.status, 200);
    assert_eq!(r.body.len(), 3000);
    assert_eq!(r.header("content-length"), Some("3000"));

    // HEAD: Kopfzeilen ohne Inhalt
    let host = format!("127.0.0.1:{}", m.port);
    let r = m.request(
        "HEAD",
        "/karten/a.pmtiles",
        &host,
        &[("Range", "bytes=0-99")],
    );
    assert_eq!(r.status, 206);
    assert_eq!(r.header("content-length"), Some("100"));
    assert!(r.body.is_empty());

    // If-Range mit altem ETag → ganze Datei; mit aktuellem → Spanne
    let r = m.get(
        "/karten/b.pmtiles",
        &[("Range", "bytes=0-9"), ("If-Range", "\"alt\"")],
    );
    assert_eq!(r.status, 200);
    let r = m.get(
        "/karten/a.pmtiles",
        &[("Range", "bytes=0-9"), ("If-Range", &etag)],
    );
    assert_eq!(r.status, 206);
    // If-None-Match ohne Range → 304
    let r = m.get("/karten/a.pmtiles", &[("If-None-Match", &etag)]);
    assert_eq!(r.status, 304);

    // Unbekanntes Paket
    assert_eq!(m.get("/karten/c.pmtiles", &[]).status, 404);

    // Mehrere Anfragen über eine Verbindung (keep-alive), wie ein Browser oder Proxy.
    let mut s = TcpStream::connect(("127.0.0.1", m.port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut reader = BufReader::new(s.try_clone().unwrap());
    for (a, b) in [(0u64, 9u64), (500, 1499), (127, 127)] {
        write!(
            s,
            "GET /karten/a.pmtiles HTTP/1.1\r\nHost: {host}\r\nRange: bytes={a}-{b}\r\n\r\n"
        )
        .unwrap();
        let mut status = String::new();
        reader.read_line(&mut status).unwrap();
        assert!(status.starts_with("HTTP/1.1 206"), "{status}");
        let mut length = 0usize;
        loop {
            let mut l = String::new();
            reader.read_line(&mut l).unwrap();
            if l == "\r\n" {
                break;
            }
            if let Some(v) = l.to_ascii_lowercase().strip_prefix("content-length:") {
                length = v.trim().parse().unwrap();
            }
        }
        let mut body = vec![0u8; length];
        reader.read_exact(&mut body).unwrap();
        assert_eq!(
            body,
            if a == 0 {
                header(len)[..10].to_vec()
            } else {
                expected(a, b)
            }
        );
    }
}

/// Dateien über 4 GiB: Offsets jenseits von 32 Bit. Sparse-Datei, belegt kaum Platz.
#[cfg(unix)]
#[test]
fn range_beyond_4_gib() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("gross.pmtiles");
    let len = (5u64 << 30) + 4096;
    let f = std::fs::File::create(&p).unwrap();
    f.set_len(len).unwrap();
    use std::os::unix::fs::FileExt;
    f.write_all_at(&header(len), 0).unwrap();
    let off = (4u64 << 30) + 123;
    f.write_all_at(b"weit hinten", off).unwrap();
    drop(f);
    let m = Modul::start(&["--pack", p.to_str().unwrap()]);
    let r = m.get(
        "/karten/gross.pmtiles",
        &[("Range", &format!("bytes={off}-{}", off + 10))],
    );
    assert_eq!(r.status, 206);
    assert_eq!(r.body, b"weit hinten");
    assert_eq!(
        r.header("content-range"),
        Some(&*format!("bytes {off}-{}/{len}", off + 10))
    );
    let r = m.get("/karten/gross.pmtiles", &[("Range", "bytes=-4")]);
    assert_eq!(
        r.header("content-range"),
        Some(&*format!("bytes {}-{}/{len}", len - 4, len - 1))
    );
    let r = m.request(
        "HEAD",
        "/karten/gross.pmtiles",
        &format!("127.0.0.1:{}", m.port),
        &[],
    );
    assert_eq!(r.header("content-length"), Some(&*len.to_string()));
}

#[test]
fn base_path_for_reverse_proxy() {
    let dir = tempfile::tempdir().unwrap();
    pack(dir.path(), "stadt.pmtiles", 2000);
    let m = Modul::start(&[
        "--pack",
        dir.path().join("stadt.pmtiles").to_str().unwrap(),
        "--base-path",
        "/karte",
    ]);
    // Der Proxy entfernt das Präfix: Das Modul antwortet weiter unter /.
    let html = String::from_utf8(m.get("/", &[]).body).unwrap();
    assert!(html.contains("<base href=\"/karte/\">"));
    assert!(html.contains("href=\"static/app.css\""));
    assert_eq!(m.get("/health", &[]).status, 200);
    // Direkter Aufruf der ready-URL: Die Seite verweist per <base> auf /karte/…,
    // das Modul nimmt solche Adressen ebenfalls an.
    assert_eq!(m.get("/karte/static/app.js", &[]).status, 200);
    assert_eq!(
        m.get("/karte/karten/stadt.pmtiles", &[("Range", "bytes=0-6")])
            .body,
        b"PMTiles"
    );
    assert_eq!(
        m.get("/karten/stadt.pmtiles", &[("Range", "bytes=0-6")])
            .body,
        b"PMTiles"
    );
}

#[test]
fn stops_when_stdin_closes() {
    let mut m = Modul::start(&[]);
    drop(m.stdin.take());
    let t = Instant::now();
    let status = loop {
        if let Some(s) = m.child.try_wait().unwrap() {
            break s;
        }
        assert!(
            t.elapsed() < Duration::from_secs(10),
            "Modul beendet sich nicht"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(status.success());
    // Auf stdout stand nur die eine ready-Zeile.
    let mut rest = String::new();
    m.stdout.read_to_string(&mut rest).unwrap();
    assert_eq!(rest, "");
}

#[cfg(unix)]
#[test]
fn stops_on_sigterm() {
    let mut m = Modul::start(&[]);
    let ok = Command::new("kill")
        .args(["-TERM", &m.child.id().to_string()])
        .status()
        .unwrap();
    assert!(ok.success());
    let t = Instant::now();
    let status = loop {
        if let Some(s) = m.child.try_wait().unwrap() {
            break s;
        }
        assert!(
            t.elapsed() < Duration::from_secs(10),
            "Modul beendet sich nicht"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(status.code(), Some(0), "sauberes Ende mit Code 0");
}

#[test]
fn bad_arguments_fail_clearly() {
    let out = Command::new(EXE).args(["--port", "x"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty(), "keine ready-Zeile");
    let out = Command::new(EXE)
        .args(["--base-path", "/../x"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let out = Command::new(EXE).arg("--version").output().unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("funkloch-karte "));
}

/// Ortssuche mit einem Paket ohne lesbare Verzeichnisse (nur Füllbytes): Der
/// Aufbau scheitert sauber, die Suche antwortet trotzdem (leer), das Modul läuft
/// weiter; mit `--daten` und `--base-path` gestartet.
#[test]
fn search_with_broken_pack_and_data_dir() {
    let dir = tempfile::tempdir().unwrap();
    pack(dir.path(), "kaputt.pmtiles", 5000);
    let daten = dir.path().join("moduldaten");
    let m = Modul::start(&[
        "--pack",
        dir.path().join("kaputt.pmtiles").to_str().unwrap(),
        "--daten",
        daten.to_str().unwrap(),
        "--base-path",
        "/karte",
    ]);
    let t = Instant::now();
    let r = loop {
        let r = m.get("/api/search?q=Biele", &[]);
        if r.status != 503 || t.elapsed() > Duration::from_secs(10) {
            break r;
        }
        assert_eq!(r.header("retry-after"), Some("2"));
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(r.status, 200);
    assert_eq!(r.header("content-type"), Some("application/json"));
    assert_eq!(r.body, b"[]");
    // Straßenverzeichnis: Paket unbrauchbar → übersprungen, Suche trotzdem fertig.
    let t = Instant::now();
    let v = loop {
        let r = m.get("/karte/api/orte?q=Biele", &[]);
        let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
        if v["strassen"] != "aufbau" || t.elapsed() > Duration::from_secs(10) {
            break v;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(v["bereit"], true);
    assert_eq!(v["strassen"], "bereit");
    assert_eq!(v["treffer"], serde_json::json!([]));
    assert_eq!(m.get("/health", &[]).status, 200);
}

#[test]
fn unknown_pack_type_is_skipped() {
    // Eine Datei eines unbekannten Pakettyps (hier `.adressen`, gibt es nicht
    // mehr; auch in einem Ordner) wird nicht als Karte geöffnet und stört
    // weder den Start noch die Suche.
    let dir = tempfile::tempdir().unwrap();
    let karte = pack(dir.path(), "stadt.pmtiles", 5000);
    std::fs::write(dir.path().join("stadt.adressen"), b"kein Kartenpaket").unwrap();
    let m = Modul::start(&[
        "--pack",
        karte.to_str().unwrap(),
        "--pack",
        dir.path().join("stadt.adressen").to_str().unwrap(),
        "--pack",
        dir.path().to_str().unwrap(),
    ]);
    let v: serde_json::Value = serde_json::from_slice(&m.get("/api/karten", &[]).body).unwrap();
    assert_eq!(v["karten"].as_array().unwrap().len(), 1, "{v}");
    let t = Instant::now();
    let r = loop {
        let r = m.get("/api/search?q=Hauptstra%C3%9Fe+12", &[]);
        if r.status != 503 || t.elapsed() > Duration::from_secs(10) {
            break r;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(r.status, 200);
    assert_eq!(m.get("/lizenzen", &[]).status, 200);
    assert_eq!(m.get("/health", &[]).status, 200);
}
