//! Ende-zu-Ende-Tests: das echte Programm starten und per HTTP bedienen
//! (direkt und über einen kleinen Reverse-Proxy mit Pfadpräfix).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

const EXE: &str = env!("CARGO_BIN_EXE_funkloch-notizen");

struct Modul {
    child: Child,
    stdin: Option<ChildStdin>,
    port: u16,
}

impl Modul {
    fn start(daten: &Path, extra: &[&str]) -> Self {
        let mut child = Command::new(EXE)
            .args([
                "--bind",
                "127.0.0.1",
                "--port",
                "0",
                "--lang",
                "de",
                "--daten",
            ])
            .arg(daten)
            .args(extra)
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
        let url = v["url"].as_str().unwrap();
        let port: u16 = url
            .strip_prefix("http://127.0.0.1:")
            .and_then(|r| r.strip_suffix('/'))
            .expect("URL http://127.0.0.1:<port>/")
            .parse()
            .unwrap();
        // Genau eine Zeile: Danach kommt auf stdout nichts mehr.
        std::thread::spawn(move || {
            let mut rest = String::new();
            let _ = stdout.read_to_string(&mut rest);
            assert!(rest.is_empty(), "weitere Ausgabe auf stdout: {rest}");
        });
        Modul { child, stdin, port }
    }

    fn host(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    fn get(&self, path: &str) -> Resp {
        http(self.port, "GET", path, &self.host(), &[], b"")
    }

    fn post(&self, path: &str, extra: &[(&str, &str)], body: &str) -> Resp {
        let mut h = vec![("Content-Type", "application/x-www-form-urlencoded")];
        h.extend_from_slice(extra);
        http(self.port, "POST", path, &self.host(), &h, body.as_bytes())
    }

    fn token(&self) -> String {
        token_aus(&self.get("/neu").text())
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
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
    fn text(&self) -> String {
        String::from_utf8(self.body.clone()).unwrap()
    }
}

/// Liest bis zum Ende der Verbindung. Ein `ConnectionReset` (Windows meldet so
/// ein Schließen mit ungelesenen Bytes) gilt nur dann als normales Ende, wenn
/// Kopf und Körper laut `Content-Length` schon vollständig da sind; jeder andere
/// Fehler lässt den Test fehlschlagen.
fn lesen_bis_ende(s: &mut TcpStream, raw: &mut Vec<u8>) {
    match s.read_to_end(raw) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset && antwort_vollstaendig(raw) => {}
        Err(e) => panic!("Lesen fehlgeschlagen: {e} (nach {} Bytes)", raw.len()),
    }
}

fn antwort_vollstaendig(raw: &[u8]) -> bool {
    let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return false;
    };
    let head = String::from_utf8_lossy(&raw[..end]).to_ascii_lowercase();
    head.lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse::<usize>().ok())
        .is_some_and(|n| raw.len() - (end + 4) >= n)
}

fn http(
    port: u16,
    method: &str,
    path: &str,
    host: &str,
    extra: &[(&str, &str)],
    body: &[u8],
) -> Resp {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in extra {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    s.write_all(req.as_bytes()).unwrap();
    s.write_all(body).unwrap();
    let mut raw = Vec::new();
    lesen_bis_ende(&mut s, &mut raw);
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n").expect("Kopf");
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

fn token_aus(html: &str) -> String {
    let p = html
        .find("name=\"token\" value=\"")
        .expect("Token im Formular")
        + 20;
    html[p..p + html[p..].find('"').unwrap()].to_string()
}

fn wert_aus(html: &str, name: &str) -> String {
    let m = format!("name=\"{name}\" value=\"");
    let p = html.find(&m).expect("Feld") + m.len();
    html[p..p + html[p..].find('"').unwrap()].to_string()
}

fn form(paare: &[(&str, &str)]) -> String {
    paare
        .iter()
        .map(|(k, v)| format!("{k}={}", kodieren(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn kodieren(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

#[test]
fn ready_health_host_csp_und_pakete_ignoriert() {
    let d = tempfile::tempdir().unwrap();
    let m = Modul::start(&d.path().join("n"), &["--pack", "egal.zim", "--pack", "x"]);
    assert!(d.path().join("n/papierkorb").is_dir(), "Ordner angelegt");
    let r = m.get("/health");
    assert_eq!(r.status, 200);
    let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(v["status"], "ok");
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
    // DNS-Rebinding
    assert_eq!(
        http(
            m.port,
            "GET",
            "/",
            &format!("angreifer.example:{}", m.port),
            &[],
            b""
        )
        .status,
        403
    );
    assert_eq!(
        http(m.port, "GET", "/", "127.0.0.1:1", &[], b"").status,
        403
    );
    assert_eq!(
        http(
            m.port,
            "GET",
            "/health",
            &format!("localhost:{}", m.port),
            &[],
            b""
        )
        .status,
        200
    );
    let r = m.get("/");
    assert_eq!(r.status, 200);
    let csp = r.header("content-security-policy").expect("CSP");
    for teil in [
        "default-src 'none'",
        "script-src 'self'",
        "form-action 'self'",
        "frame-ancestors 'none'",
    ] {
        assert!(csp.contains(teil), "{teil} fehlt: {csp}");
    }
    assert!(!csp.contains("http"));
    let html = r.text();
    assert!(
        !html.contains("http://") && !html.contains("https://"),
        "keine externen Adressen"
    );
    assert!(html.contains("Hier ist noch nichts."));
}

#[test]
fn csrf_wird_abgewehrt() {
    let d = tempfile::tempdir().unwrap();
    let ordner = d.path().join("n");
    let m = Modul::start(&ordner, &[]);
    let tok = m.token();
    let body = form(&[("titel", "Böse"), ("text", "x")]);
    // Ohne Token
    assert_eq!(m.post("/neu", &[], &body).status, 403);
    // Mit Token, aber von fremder Seite
    let mit = format!("{body}&token={tok}");
    assert_eq!(
        m.post("/neu", &[("Origin", "http://evil.example")], &mit)
            .status,
        403
    );
    assert_eq!(
        m.post("/neu", &[("Sec-Fetch-Site", "cross-site")], &mit)
            .status,
        403
    );
    // Per GET wird nie geschrieben.
    assert_eq!(m.get("/neu?titel=x&text=y").status, 200);
    assert_eq!(
        std::fs::read_dir(&ordner).unwrap().count(),
        1,
        "nur der Papierkorb"
    );
    // Richtig
    let origin = format!("http://{}", m.host());
    let r = m.post("/neu", &[("Origin", &origin)], &mit);
    assert_eq!(r.status, 303);
    assert!(ordner.join("Böse.md").is_file());

    // Eigene Seite, aber altes Token (Modul neu gestartet): nichts gespeichert,
    // der Text kommt mit frischem Token und alter Fassungskennung zurück.
    let ed = m.get("/notiz/B%C3%B6se.md/bearbeiten").text();
    let fassung = wert_aus(&ed, "fassung");
    let alt = form(&[
        ("titel", "Böse"),
        ("text", "Mein wichtiger Text"),
        ("fassung", &fassung),
        ("token", "altes-token"),
    ]);
    let r = m.post(
        "/notiz/B%C3%B6se.md/speichern",
        &[("Origin", &origin)],
        &alt,
    );
    assert_eq!(r.status, 403);
    let html = r.text();
    assert!(html.contains(">Mein wichtiger Text</textarea>"));
    assert_eq!(token_aus(&html), tok);
    assert_eq!(wert_aus(&html, "fassung"), fassung);
    assert_eq!(
        std::fs::read_to_string(ordner.join("Böse.md")).unwrap(),
        "# Böse\n\nx\n"
    );
    // Von fremder Seite: nur Ablehnung, kein Formular, kein Token.
    let r = m.post(
        "/notiz/B%C3%B6se.md/speichern",
        &[("Origin", "http://evil.example")],
        &alt,
    );
    assert_eq!(r.status, 403);
    assert!(!r.text().contains("Mein wichtiger Text"));
    assert!(!r.text().contains("name=\"token\""));
}

#[test]
fn anlegen_aendern_loeschen_wiederherstellen() {
    let d = tempfile::tempdir().unwrap();
    let ordner = d.path().join("n");
    let m = Modul::start(&ordner, &[]);
    let tok = m.token();
    let origin = format!("http://{}", m.host());
    let o = [("Origin", origin.as_str())];

    // Anlegen
    let r = m.post(
        "/neu",
        &o,
        &form(&[
            ("titel", "Vorrat: Keller"),
            ("text", "- [ ] Wasser\n- [x] Reis\n<script>x</script>"),
            ("token", &tok),
        ]),
    );
    assert_eq!(r.status, 303);
    let ort = r.header("location").unwrap().to_string();
    assert_eq!(ort, "/notiz/Vorrat-%20Keller.md");
    assert_eq!(
        std::fs::read_to_string(ordner.join("Vorrat- Keller.md")).unwrap(),
        "# Vorrat: Keller\n\n- [ ] Wasser\n- [x] Reis\n<script>x</script>\n"
    );
    let html = m.get(&ort).text();
    assert!(html.contains("<h1>Vorrat: Keller</h1>"));
    assert!(html.contains("type=\"checkbox\" disabled checked"));
    assert!(html.contains("&lt;script&gt;x&lt;/script&gt;"));

    // Bearbeiten: Fassung aus dem Formular
    let ed = m.get(&format!("{ort}/bearbeiten")).text();
    let fassung = wert_aus(&ed, "fassung");
    let r = m.post(
        &format!("{ort}/speichern"),
        &o,
        &form(&[
            ("titel", "Vorrat: Keller"),
            ("text", "Tab 1"),
            ("fassung", &fassung),
            ("token", &tok),
        ]),
    );
    assert_eq!(r.status, 303);
    assert_eq!(
        r.header("location").unwrap(),
        format!("{ort}?gespeichert=1")
    );
    // Zweiter Tab mit alter Fassung: Konflikt, nichts überschrieben, eigene Fassung bleibt im Formular.
    let r = m.post(
        &format!("{ort}/speichern"),
        &o,
        &form(&[
            ("titel", "Vorrat: Keller"),
            ("text", "Tab 2"),
            ("fassung", &fassung),
            ("token", &tok),
        ]),
    );
    assert_eq!(r.status, 409);
    let html = r.text();
    assert!(html.contains("inzwischen geändert"));
    assert!(html.contains(">Tab 2</textarea>"));
    assert!(std::fs::read_to_string(ordner.join("Vorrat- Keller.md"))
        .unwrap()
        .contains("Tab 1"));
    // Dasselbe für das Skript (JSON)
    let r = m.post(
        &format!("{ort}/speichern"),
        &o,
        &form(&[
            ("titel", "Vorrat: Keller"),
            ("text", "Tab 2"),
            ("fassung", &fassung),
            ("token", &tok),
            ("js", "1"),
        ]),
    );
    assert_eq!(r.status, 409);
    let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(v["grund"], "konflikt");

    // Änderung von außen (Editor) wird beim nächsten Laden übernommen.
    std::fs::write(
        ordner.join("Vorrat- Keller.md"),
        "# Vorrat: Keller\n\nvon außen geändert\n",
    )
    .unwrap();
    assert!(m.get(&ort).text().contains("von außen geändert"));
    let neu = std::fs::write(ordner.join("Selbst angelegt.md"), "Ohne Überschrift");
    neu.unwrap();
    assert!(m.get("/").text().contains(">Selbst angelegt</a>"));

    // Autospeichern mit Umbenennen (JSON)
    let fassung = wert_aus(&m.get(&format!("{ort}/bearbeiten")).text(), "fassung");
    let r = m.post(
        &format!("{ort}/speichern"),
        &o,
        &form(&[
            ("titel", "Keller"),
            ("text", "neu"),
            ("fassung", &fassung),
            ("token", &tok),
            ("js", "1"),
        ]),
    );
    assert_eq!(r.status, 200);
    let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["url"], "/notiz/Keller.md");
    assert!(!ordner.join("Vorrat- Keller.md").exists());
    assert!(ordner.join("Keller.md").is_file());

    // Umbenennen über das eigene Formular
    let r = m.post(
        "/notiz/Keller.md/umbenennen",
        &o,
        &form(&[("titel", "Keller (alt)"), ("token", &tok)]),
    );
    assert_eq!(r.status, 303);
    assert_eq!(
        r.header("location").unwrap(),
        "/notiz/Keller%20%28alt%29.md"
    );

    // Herunterladen
    let r = m.get("/notiz/Keller%20%28alt%29.md/datei");
    assert_eq!(r.status, 200);
    assert!(r
        .header("content-disposition")
        .unwrap()
        .contains("attachment"));
    assert_eq!(r.text(), "# Keller (alt)\n\nneu\n");

    // Löschen → Papierkorb → Rückgängig
    let r = m.post(
        "/notiz/Keller%20%28alt%29.md/loeschen",
        &o,
        &form(&[("token", &tok)]),
    );
    assert_eq!(r.status, 303);
    let ort = r.header("location").unwrap().to_string();
    assert!(ort.starts_with("/?geloescht="));
    assert!(ordner.join("papierkorb/Keller (alt).md").is_file());
    assert!(!ordner.join("Keller (alt).md").exists());
    let html = m.get(&ort).text();
    assert!(html.contains("liegt jetzt im Papierkorb"));
    assert!(m.get("/papierkorb").text().contains("Keller (alt)"));
    let r = m.post(
        "/papierkorb/Keller%20%28alt%29.md/wiederherstellen",
        &o,
        &form(&[("token", &tok)]),
    );
    assert_eq!(r.status, 303);
    assert!(ordner.join("Keller (alt).md").is_file());

    // Papierkorb leeren nur mit Bestätigung
    m.post(
        "/notiz/Selbst%20angelegt.md/loeschen",
        &o,
        &form(&[("token", &tok)]),
    );
    assert_eq!(
        m.post("/papierkorb/leeren", &o, &form(&[("token", &tok)]))
            .status,
        400
    );
    assert!(ordner.join("papierkorb/Selbst angelegt.md").is_file());
    let r = m.post(
        "/papierkorb/leeren",
        &o,
        &form(&[("token", &tok), ("bestaetigt", "ja")]),
    );
    assert_eq!(r.status, 303);
    assert!(!ordner.join("papierkorb/Selbst angelegt.md").exists());

    // Pfadausbruch über die Adresse
    std::fs::write(d.path().join("geheim.md"), "# geheim").unwrap();
    for p in [
        "/notiz/..%2Fgeheim.md",
        "/notiz/%2E%2E%2Fgeheim.md/datei",
        "/papierkorb/..%2F..%2Fgeheim.md",
    ] {
        assert_eq!(m.get(p).status, 404, "{p}");
    }
    assert_eq!(
        m.post(
            "/notiz/..%2Fgeheim.md/loeschen",
            &o,
            &form(&[("token", &tok)])
        )
        .status,
        404
    );
    assert!(d.path().join("geheim.md").is_file());
}

#[test]
fn nur_lesen() {
    let d = tempfile::tempdir().unwrap();
    let ordner = d.path().join("n");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(ordner.join("Info.md"), "# Info\n\nNur zum Lesen").unwrap();
    let m = Modul::start(&ordner, &["--nur-lesen"]);
    let html = m.get("/").text();
    assert!(html.contains(">Info</a>"));
    assert!(!html.contains("name=\"token\""));
    assert!(!html.contains("/neu\""));
    let html = m.get("/notiz/Info.md").text();
    assert!(html.contains("Nur zum Lesen"));
    assert!(!html.contains("/bearbeiten") && !html.contains("/loeschen"));
    assert_eq!(m.get("/neu").status, 403);
    assert_eq!(m.get("/notiz/Info.md/bearbeiten").status, 403);
    let origin = format!("http://{}", m.host());
    for p in [
        "/neu",
        "/notiz/Info.md/loeschen",
        "/notiz/Info.md/speichern",
        "/papierkorb/leeren",
    ] {
        assert_eq!(
            m.post(p, &[("Origin", &origin)], "token=x&titel=y&bestaetigt=ja")
                .status,
            403,
            "{p}"
        );
    }
    assert!(ordner.join("Info.md").is_file());
    assert_eq!(std::fs::read_dir(&ordner).unwrap().count(), 2);
}

// --- Reverse-Proxy mit Pfadpräfix (wie das spätere Freigabe-Modul) -------

/// `/notizen/…` → `127.0.0.1:<port>/…`; setzt `Host` auf das Ziel und
/// `X-Forwarded-Host` auf die eigene Adresse.
fn proxy(backend_port: u16) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            std::thread::spawn(move || weiterleiten(conn, backend_port, port));
        }
    });
    port
}

fn weiterleiten(mut client: TcpStream, backend: u16, eigen: u16) {
    let mut reader = BufReader::new(client.try_clone().unwrap());
    let mut head = Vec::new();
    let mut laenge = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
            break;
        }
        if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            laenge = v.trim().parse().unwrap_or(0);
        }
        head.push(line);
    }
    let mut body = vec![0u8; laenge];
    reader.read_exact(&mut body).unwrap();
    let Some(first) = head.first() else { return };
    let mut parts = first.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let Some(rest) = path.strip_prefix("/notizen") else {
        let _ = client
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    let rest = if rest.is_empty() { "/" } else { rest };
    let mut up = TcpStream::connect(("127.0.0.1", backend)).unwrap();
    let mut req = format!(
        "{method} {rest} HTTP/1.1\r\nHost: 127.0.0.1:{backend}\r\nX-Forwarded-Host: 127.0.0.1:{eigen}\r\nX-Forwarded-Proto: http\r\nConnection: close\r\n"
    );
    for h in &head[1..] {
        let l = h.to_ascii_lowercase();
        if !l.starts_with("host:") && !l.starts_with("connection:") {
            req.push_str(h);
        }
    }
    req.push_str("\r\n");
    up.write_all(req.as_bytes()).unwrap();
    up.write_all(&body).unwrap();
    let mut resp = Vec::new();
    let _ = up.read_to_end(&mut resp);
    let _ = client.write_all(&resp);
    // Sauber beenden: Senderichtung schließen und Reste der Anfrage lesen, damit
    // das Schließen unter Windows kein RST (Abbruch beim Client) auslöst.
    let _ = client.flush();
    let _ = client.shutdown(std::net::Shutdown::Write);
    let _ = client.set_read_timeout(Some(Duration::from_millis(500)));
    let mut rest = [0u8; 1024];
    while matches!(reader.read(&mut rest), Ok(n) if n > 0) {}
}

/// Alle Adressen in `href`, `src` und `action`.
fn adressen(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    for attr in ["href=\"", "src=\"", "action=\""] {
        let mut rest = html;
        while let Some(p) = rest.find(attr) {
            rest = &rest[p + attr.len()..];
            if let Some(end) = rest.find('"') {
                out.push(rest[..end].to_string());
            }
        }
    }
    out
}

#[test]
fn base_path_ueber_proxy() {
    let d = tempfile::tempdir().unwrap();
    let ordner = d.path().join("n");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(ordner.join("Da.md"), "# Da\n\n[Link](Da.md)").unwrap();
    let m = Modul::start(&ordner, &["--base-path", "/notizen"]);
    let p = proxy(m.port);
    let host = format!("127.0.0.1:{p}");
    let get = |pfad: &str| http(p, "GET", pfad, &host, &[], b"");

    // ready und /health bleiben unverändert.
    assert_eq!(m.get("/health").status, 200);
    let tok = token_aus(&get("/notizen/neu").text());
    for pfad in [
        "/notizen/",
        "/notizen/neu",
        "/notizen/notiz/Da.md",
        "/notizen/notiz/Da.md/bearbeiten",
        "/notizen/notiz/Da.md/umbenennen",
        "/notizen/notiz/Da.md/loeschen",
        "/notizen/papierkorb",
        "/notizen/gibtsnicht",
    ] {
        let r = get(pfad);
        let html = r.text();
        assert!(html.contains("data-base=\"/notizen\""), "{pfad}");
        for a in adressen(&html) {
            assert!(
                a.starts_with("/notizen/"),
                "{pfad}: Adresse ohne Präfix: {a}"
            );
        }
        assert!(
            !html.contains("Textdateien in"),
            "Ordnerpfad bleibt hinter dem Proxy verborgen"
        );
    }
    for datei in [
        "/notizen/static/notizen.css",
        "/notizen/static/notizen.js",
        "/notizen/static/theme.css",
        "/notizen/favicon.svg",
    ] {
        assert_eq!(get(datei).status, 200, "{datei}");
    }
    // Formular über den Proxy: Origin = Adresse des Proxys (X-Forwarded-Host).
    let origin = format!("http://{host}");
    let r = http(
        p,
        "POST",
        "/notizen/neu",
        &host,
        &[
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("Origin", &origin),
        ],
        form(&[("titel", "Über Proxy"), ("text", "ok"), ("token", &tok)]).as_bytes(),
    );
    assert_eq!(r.status, 303);
    let ort = r.header("location").unwrap().to_string();
    assert_eq!(ort, "/notizen/notiz/%C3%9Cber%20Proxy.md");
    assert!(get(&ort).text().contains("<h1>Über Proxy</h1>"));
    let r = http(
        p,
        "POST",
        "/notizen/notiz/%C3%9Cber%20Proxy.md/loeschen",
        &host,
        &[
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("Origin", &origin),
        ],
        form(&[("token", &tok)]).as_bytes(),
    );
    assert!(r
        .header("location")
        .unwrap()
        .starts_with("/notizen/?geloescht="));
    // Fremder Origin auch über den Proxy abgelehnt
    let r = http(
        p,
        "POST",
        "/notizen/neu",
        &host,
        &[
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("Origin", "http://evil.example"),
        ],
        form(&[("titel", "x"), ("token", &tok)]).as_bytes(),
    );
    assert_eq!(r.status, 403);
    // Such-API liefert Pfade mit Präfix
    let v: serde_json::Value =
        serde_json::from_slice(&get("/notizen/api/search?q=da").body).unwrap();
    assert_eq!(v[0]["url"], "/notizen/notiz/Da.md");
    assert_eq!(v[0]["art"], "notiz");
    let h: serde_json::Value = serde_json::from_slice(&get("/notizen/health").body).unwrap();
    assert_eq!(h["suche"], 1);
    // Interner Link in der Notiz
    assert!(get("/notizen/notiz/Da.md")
        .text()
        .contains("<a href=\"/notizen/notiz/Da.md\">Link</a>"));
}

// --- Beenden ----------------------------------------------------------------

fn wartet_auf_ende(m: &mut Modul) -> std::process::ExitStatus {
    let start = Instant::now();
    loop {
        if let Some(s) = m.child.try_wait().unwrap() {
            return s;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "Modul hat sich nicht beendet"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn beendet_sich_wenn_stdin_schliesst() {
    let d = tempfile::tempdir().unwrap();
    let mut m = Modul::start(&d.path().join("n"), &[]);
    assert_eq!(m.get("/health").status, 200);
    drop(m.stdin.take());
    let s = wartet_auf_ende(&mut m);
    assert!(s.success(), "{s:?}");
}

#[cfg(unix)]
#[test]
fn beendet_sich_bei_sigterm() {
    let d = tempfile::tempdir().unwrap();
    let mut m = Modul::start(&d.path().join("n"), &[]);
    let ok = Command::new("kill")
        .args(["-TERM", &m.child.id().to_string()])
        .status()
        .unwrap();
    assert!(ok.success());
    let s = wartet_auf_ende(&mut m);
    assert!(s.success(), "{s:?}");
}

#[test]
fn fehlerhafte_aufrufe() {
    for args in [
        &["--bind", "0.0.0.0"][..],
        &["--base-path", "/../x"],
        &["--unbekannt"],
    ] {
        let s = Command::new(EXE)
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert_eq!(s.code(), Some(2), "{args:?}");
    }
}

#[test]
fn module_toml_passt() {
    let text = include_str!("../module.toml");
    let m = funkloch_core::manifest::ModuleManifest::parse(text).unwrap();
    assert_eq!(m.id, "funkloch-notizen");
    assert_eq!(m.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(m.executable, "funkloch-notizen");
    assert!(m.accepts_packs.is_empty());
    assert!(!m.needs_packs && m.data_dir && m.suche);
    let f = m.freigabe.expect("[freigabe]");
    assert_eq!(
        (f.pfad.as_str(), f.name.as_str(), f.schreibt),
        ("notizen", "Funkloch Notizen", true)
    );
    // Vorlage und Crate-Metadaten (daraus erzeugt make-module.sh die module.toml)
    // müssen übereinstimmen.
    let cargo = include_str!("../Cargo.toml");
    assert!(cargo.contains(
        "[package.metadata.funkloch]\nmin_launcher = \"0.2.0\"\nneeds_packs = false\ndata_dir = true\nsuche = true"
    ));
    assert!(cargo.contains(
        "[package.metadata.funkloch.freigabe]\npfad = \"notizen\"\nname = \"Funkloch Notizen\"\nschreibt = true"
    ));
}
