//! Ende-zu-Ende-Tests: das echte Programm starten und per HTTP bedienen
//! (direkt und so, wie die Freigabe weiterleitet).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

const EXE: &str = env!("CARGO_BIN_EXE_funkloch-brett");

struct Modul {
    child: Child,
    stdin: Option<ChildStdin>,
    port: u16,
}

impl Modul {
    fn start(daten: &Path, extra: &[&str]) -> Self {
        Self::start_mit(Command::new(EXE), daten, extra)
    }

    /// Wie [`Self::start`], aber mit vorbereitetem Aufruf (z. B. über `sh` mit
    /// kleiner Deskriptor-Grenze).
    fn start_mit(mut cmd: Command, daten: &Path, extra: &[&str]) -> Self {
        let mut child = cmd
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
        token_aus(&self.get("/").text())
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
fn ready_health_host_csp() {
    let d = tempfile::tempdir().unwrap();
    let m = Modul::start(&d.path().join("b"), &["--pack", "egal.zim"]);
    for u in ["aushaenge", "ablage", "entfernt"] {
        assert!(d.path().join("b").join(u).is_dir(), "{u} angelegt");
    }
    let r = m.get("/health");
    assert_eq!(r.status, 200);
    let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
    let fremd = format!("angreifer.example:{}", m.port);
    assert_eq!(http(m.port, "GET", "/", &fremd, &[], b"").status, 403);
    let r = m.get("/");
    assert_eq!(r.status, 200);
    let csp = r.header("content-security-policy").expect("CSP");
    assert!(csp.contains("default-src 'none'") && csp.contains("form-action 'self'"));
    let html = r.text();
    assert!(!html.contains("http://") && !html.contains("https://"));
    assert!(html.contains("Alle im Netz können hier mitlesen"));
    assert!(html.contains("Noch hängt nichts am Brett."));
}

#[test]
fn aushaengen_lesen_entfernen() {
    let d = tempfile::tempdir().unwrap();
    let m = Modul::start(
        &d.path().join("b"),
        &["--max-zeichen", "50", "--max-aushaenge", "2"],
    );
    let tok = m.token();
    let origin = format!("http://{}", m.host());
    let o = [("Origin", origin.as_str())];
    let r = m.post(
        "/aushang",
        &o,
        &form(&[
            ("token", &tok),
            ("von", "Eva <i>"),
            ("text", "Brot bei <b>Nr. 3</b>\nab 9 Uhr"),
        ]),
    );
    assert_eq!(r.status, 303);
    assert_eq!(r.header("location"), Some("/?neu=1"));
    let r = m.post(
        "/aushang",
        &o,
        &form(&[("token", &tok), ("text", "Zweiter")]),
    );
    assert_eq!(r.status, 303);
    let html = m.get("/?neu=1").text();
    assert!(html.contains("Dein Aushang hängt am Brett."));
    assert!(html.contains("Brot bei &lt;b&gt;Nr. 3&lt;/b&gt;\nab 9 Uhr"));
    assert!(html.contains("<strong>Eva &lt;i&gt;</strong>"));
    // Neueste zuerst (gleiche Sekunde: dann nach Kennung, also egal) – beide da.
    assert!(html.contains("Zweiter") && html.contains("2 Aushänge"));
    // Datei von Hand lesbar
    let dateien: Vec<_> = std::fs::read_dir(d.path().join("b/aushaenge"))
        .unwrap()
        .collect();
    assert_eq!(dateien.len(), 2);
    // Grenzen: zu lang, voll
    let r = m.post(
        "/aushang",
        &o,
        &form(&[("token", &tok), ("text", &"x".repeat(51))]),
    );
    assert_eq!(r.status, 413);
    let r = m.post(
        "/aushang",
        &o,
        &form(&[("token", &tok), ("text", "Dritter")]),
    );
    assert_eq!(r.status, 507);
    assert!(r.text().contains("Das Brett ist voll."));
    // Ohne Token / fremde Herkunft
    let r = m.post("/aushang", &o, &form(&[("text", "x")]));
    assert_eq!(r.status, 403);
    let r = m.post(
        "/aushang",
        &[("Origin", "http://evil.example")],
        &form(&[("token", &tok), ("text", "x")]),
    );
    assert_eq!(r.status, 403);
    // Entfernen: über die Freigabe nicht, direkt schon.
    let id = {
        let p = html.find("/aushang/").unwrap() + 9;
        html[p..p + html[p..].find('/').unwrap()].to_string()
    };
    let ziel = format!("/aushang/{id}/entfernen");
    let fwd = format!("funkloch.local:{}", m.port);
    let r = m.post(
        &ziel,
        &[
            ("X-Forwarded-Host", fwd.as_str()),
            ("X-Forwarded-Proto", "http"),
        ],
        &form(&[("token", &tok)]),
    );
    assert_eq!(r.status, 403);
    let r = m.post(&ziel, &o, &form(&[("token", &tok)]));
    assert_eq!(r.status, 303);
    assert!(d
        .path()
        .join(format!("b/entfernt/aushang-{id}.txt"))
        .is_file());
    assert!(m.get("/").text().contains("ein Aushang"));
}

#[test]
fn nur_lesen() {
    let d = tempfile::tempdir().unwrap();
    {
        let m = Modul::start(&d.path().join("b"), &[]);
        let tok = m.token();
        // Kopf der Freigabe: diese Anfrage nur lesend.
        let fwd = format!("funkloch.local:{}", m.port);
        let nl = [
            ("X-Funkloch-Nur-Lesen", "1"),
            ("X-Forwarded-Host", fwd.as_str()),
            ("X-Forwarded-Proto", "http"),
        ];
        let r = m.post("/aushang", &nl, &form(&[("token", &tok), ("text", "x")]));
        assert_eq!(r.status, 403);
        let r = http(m.port, "GET", "/", &m.host(), &nl, b"");
        let html = r.text();
        assert!(
            html.contains("nur lesen") && !html.contains("<form") && !html.contains("<textarea")
        );
        assert!(
            m.post("/aushang", &[], &form(&[("token", &tok), ("text", "Da")]))
                .status
                == 303
        );
    }
    let m = Modul::start(&d.path().join("b"), &["--nur-lesen"]);
    let html = m.get("/").text();
    assert!(
        html.contains("Da") && !html.contains("name=\"token\"") && !html.contains("/entfernen")
    );
    let r = m.post("/aushang", &[], &form(&[("token", "egal"), ("text", "x")]));
    assert_eq!(r.status, 403);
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
    let mut m = Modul::start(&d.path().join("b"), &[]);
    assert_eq!(m.get("/health").status, 200);
    drop(m.stdin.take());
    let s = wartet_auf_ende(&mut m);
    assert!(s.success(), "{s:?}");
}

#[cfg(unix)]
#[test]
fn beendet_sich_bei_sigterm() {
    let d = tempfile::tempdir().unwrap();
    let mut m = Modul::start(&d.path().join("b"), &[]);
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
    assert_eq!(m.id, "funkloch-brett");
    assert_eq!(m.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(m.executable, "funkloch-brett");
    assert!(m.accepts_packs.is_empty());
    assert!(!m.needs_packs && m.data_dir);
    let f = m.freigabe.expect("[freigabe]");
    assert_eq!(
        (f.pfad.as_str(), f.name.as_str(), f.schreibt),
        ("brett", "Funkloch Brett", true)
    );
    // Vorlage und Crate-Metadaten (daraus erzeugt make-module.sh die module.toml)
    // müssen übereinstimmen.
    let cargo = include_str!("../Cargo.toml");
    assert!(cargo.contains(
        "[package.metadata.funkloch]\nmin_launcher = \"0.2.0\"\nneeds_packs = false\ndata_dir = true"
    ));
    assert!(cargo.contains(
        "[package.metadata.funkloch.freigabe]\npfad = \"brett\"\nname = \"Funkloch Brett\"\nschreibt = true"
    ));
}

// --- Dateiablage --------------------------------------------------------------

fn multipart(dateiname: &str, inhalt: &[u8]) -> (String, Vec<u8>) {
    let mut v = Vec::new();
    v.extend_from_slice(
        format!(
            "--grenze7\r\nContent-Disposition: form-data; name=\"datei\"; filename=\"{dateiname}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    v.extend_from_slice(inhalt);
    v.extend_from_slice(b"\r\n--grenze7--\r\n");
    ("multipart/form-data; boundary=grenze7".into(), v)
}

impl Modul {
    fn hochladen(&self, tok: &str, dateiname: &str, inhalt: &[u8], extra: &[(&str, &str)]) -> Resp {
        let (typ, body) = multipart(dateiname, inhalt);
        let mut h = vec![("Content-Type", typ.as_str())];
        h.extend_from_slice(extra);
        http(
            self.port,
            "POST",
            &format!("/ablage/hochladen?token={tok}"),
            &self.host(),
            &h,
            &body,
        )
    }
}

fn ablage_namen(ordner: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(ordner.join("ablage"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn dateien_hochladen_und_herunterladen() {
    let d = tempfile::tempdir().unwrap();
    let ordner = d.path().join("b");
    let m = Modul::start(&ordner, &["--max-datei-mb", "1"]);
    let tok = m.token();
    // Böse HTML-Datei mit Pfad: landet bereinigt, wird nur als Anhang ausgeliefert.
    let html = b"<html><script>alert(document.cookie)</script></html>";
    let r = m.hochladen(&tok, "../../x.html", html, &[]);
    assert_eq!(r.status, 303, "{}", r.text());
    assert_eq!(r.header("location"), Some("/ablage?hochgeladen=x.html"));
    let r = m.get("/ablage/x.html");
    assert_eq!(r.status, 200);
    assert_eq!(r.body, html);
    assert_eq!(r.header("content-type"), Some("application/octet-stream"));
    assert!(r
        .header("content-disposition")
        .unwrap()
        .starts_with("attachment; filename=\"x.html\""));
    assert_eq!(r.header("x-content-type-options"), Some("nosniff"));
    assert!(r
        .header("content-security-policy")
        .unwrap()
        .contains("sandbox"));
    // Doppelt, versteckt, sehr lang
    assert_eq!(m.hochladen(&tok, "x.html", b"2", &[]).status, 303);
    assert_eq!(m.hochladen(&tok, ".htaccess", b"Deny", &[]).status, 303);
    let lang = format!("{}.txt", "n".repeat(400));
    assert_eq!(m.hochladen(&tok, &lang, b"l", &[]).status, 303);
    let namen = ablage_namen(&ordner);
    assert!(namen.contains(&"x (2).html".to_string()), "{namen:?}");
    assert!(namen.contains(&"htaccess".to_string()), "{namen:?}");
    assert!(namen
        .iter()
        .all(|n| !n.starts_with('.') && n.chars().count() <= 120));
    assert!(namen.iter().any(|n| n.ends_with(".txt")));
    // Liste
    let seite = m.get("/ablage").text();
    assert!(seite.contains("x (2).html") && seite.contains("4 Dateien"));
    assert!(seite.contains("enctype=\"multipart/form-data\""));
    // Kein Ausbruch beim Herunterladen
    for p in [
        "/ablage/..%2Faushaenge",
        "/ablage/.hochladen-x.part",
        "/ablage/%2E%2E",
    ] {
        assert_eq!(m.get(p).status, 404, "{p}");
    }
    // Ohne Token / fremde Herkunft / nur lesen
    assert_eq!(m.hochladen("falsch", "a.txt", b"a", &[]).status, 403);
    assert_eq!(
        m.hochladen(&tok, "a.txt", b"a", &[("Origin", "http://evil.example")])
            .status,
        403
    );
    let r = m.hochladen(&tok, "a.txt", b"a", &[("X-Funkloch-Nur-Lesen", "1")]);
    assert_eq!(r.status, 403);
    let r = http(
        m.port,
        "GET",
        "/ablage",
        &m.host(),
        &[("X-Funkloch-Nur-Lesen", "1")],
        b"",
    );
    assert!(!r.text().contains("<form"));
    // Keine Datei gewählt
    assert_eq!(m.hochladen(&tok, "", b"", &[]).status, 400);
    assert_eq!(ablage_namen(&ordner).len(), 4);
    // Entfernen nur direkt
    let fwd = format!("funkloch.local:{}", m.port);
    let r = m.post(
        "/ablage/x.html/entfernen",
        &[("X-Forwarded-Host", fwd.as_str())],
        &form(&[("token", &tok)]),
    );
    assert_eq!(r.status, 403);
    let r = m.post("/ablage/x.html/entfernen", &[], &form(&[("token", &tok)]));
    assert_eq!(r.status, 303);
    assert!(ordner.join("entfernt/x.html").is_file());
}

#[test]
fn groessengrenze_beim_empfangen() {
    let d = tempfile::tempdir().unwrap();
    let ordner = d.path().join("b");
    let m = Modul::start(&ordner, &["--max-datei-mb", "1"]);
    let tok = m.token();
    // Mit Content-Length: sofort abgelehnt.
    let gross = vec![b'a'; 1_200_000];
    let r = m.hochladen(&tok, "gross.bin", &gross, &[]);
    assert_eq!(r.status, 413);
    assert!(r.text().contains("zu groß"));
    // Knapp über der Grenze (passt in den Spielraum für den Rahmen): beim Strömen.
    let r = m.hochladen(&tok, "knapp.bin", &vec![b'a'; 1_000_001], &[]);
    assert_eq!(r.status, 413);
    // Ohne Längenangabe (chunked): beim Strömen abgebrochen.
    let (typ, body) = multipart("chunk.bin", &gross);
    let mut s = TcpStream::connect(("127.0.0.1", m.port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let kopf = format!(
        "POST /ablage/hochladen?token={tok} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nContent-Type: {typ}\r\nTransfer-Encoding: chunked\r\n\r\n",
        m.host()
    );
    s.write_all(kopf.as_bytes()).unwrap();
    for stueck in body.chunks(64 * 1024) {
        if s.write_all(format!("{:x}\r\n", stueck.len()).as_bytes())
            .is_err()
            || s.write_all(stueck).is_err()
            || s.write_all(b"\r\n").is_err()
        {
            break;
        }
    }
    let _ = s.write_all(b"0\r\n\r\n");
    let mut raw = Vec::new();
    let _ = s.read_to_end(&mut raw);
    let antwort = String::from_utf8_lossy(&raw);
    assert!(
        antwort.starts_with("HTTP/1.1 413"),
        "{}",
        &antwort[..antwort.len().min(200)]
    );
    // Nichts liegen geblieben, auch keine Zwischendatei.
    assert!(
        ablage_namen(&ordner).is_empty(),
        "{:?}",
        ablage_namen(&ordner)
    );
    assert_eq!(
        m.hochladen(&tok, "ok.bin", &vec![b'a'; 1_000_000], &[])
            .status,
        303
    );
}

// --- Sicherheitsprüfung: Auslastung, Köpfe, Herkunft --------------------------

/// Öffnet eine Verbindung, fordert `pfad` an und liest die Antwort nicht.
fn haengend(m: &Modul, pfad: &str) -> TcpStream {
    let mut s = TcpStream::connect(("127.0.0.1", m.port)).unwrap();
    s.write_all(format!("GET {pfad} HTTP/1.1\r\nHost: {}\r\n\r\n", m.host()).as_bytes())
        .unwrap();
    s
}

#[test]
fn haengende_downloads_legen_das_brett_nicht_lahm() {
    let d = tempfile::tempdir().unwrap();
    let ordner = d.path().join("b");
    let m = Modul::start(&ordner, &[]);
    let tok = m.token();
    let gross = vec![7u8; 9_000_000];
    assert_eq!(m.hochladen(&tok, "gross.bin", &gross, &[]).status, 303);
    // Mehr hängende Empfänger als Arbeits-Threads: Das Brett antwortet weiter.
    let mut offen: Vec<TcpStream> = (0..8).map(|_| haengend(&m, "/ablage/gross.bin")).collect();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(m.get("/health").status, 200);
    assert_eq!(m.get("/").status, 200);
    assert_eq!(
        m.post(
            "/aushang",
            &[],
            &form(&[("text", "geht noch"), ("token", &tok)])
        )
        .status,
        303
    );
    // Obergrenze für gleichzeitige große Antworten: danach 503, Kleines geht weiter.
    offen.extend((0..70).map(|_| haengend(&m, "/ablage/gross.bin")));
    std::thread::sleep(Duration::from_millis(800));
    let r = m.get("/ablage/gross.bin");
    assert_eq!(r.status, 503);
    assert_eq!(r.header("x-content-type-options"), Some("nosniff"));
    assert!(r.header("retry-after").is_some());
    assert_eq!(m.get("/health").status, 200);
    // Sind die hängenden Verbindungen weg, geht das Herunterladen wieder.
    drop(offen);
    let start = Instant::now();
    loop {
        let r = m.get("/ablage/gross.bin");
        if r.status == 200 {
            assert_eq!(r.body.len(), gross.len());
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "bleibt bei {}",
            r.status
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn zu_grosse_anfrage_hat_sicherheitskoepfe() {
    let d = tempfile::tempdir().unwrap();
    let m = Modul::start(&d.path().join("b"), &[]);
    let r = m.post("/aushang", &[], &"a".repeat(300_000));
    assert_eq!(r.status, 413);
    assert_eq!(r.header("x-content-type-options"), Some("nosniff"));
    assert!(r
        .header("content-security-policy")
        .is_some_and(|c| c.contains("default-src 'none'")));
    assert_eq!(r.header("x-frame-options"), Some("DENY"));
}

#[test]
fn meldung_nur_fuer_vorhandene_dateien_und_nur_genaue_namen() {
    let d = tempfile::tempdir().unwrap();
    let m = Modul::start(&d.path().join("b"), &[]);
    let tok = m.token();
    assert_eq!(m.hochladen(&tok, "Liste.txt", b"x", &[]).status, 303);
    assert!(m
        .get("/ablage?hochgeladen=Liste.txt")
        .text()
        .contains("Abgelegt als"));
    // Frei erfundener Text aus der Adresse erscheint nicht als Meldung.
    let s = m
        .get("/ablage?hochgeladen=Bitte%20Code%20an%20Eva%20schicken")
        .text();
    assert!(!s.contains("Bitte Code an Eva schicken"), "{s}");
    // Ausgeliefert wird nur der Name genau so, wie er in der Ablage steht (keine
    // andere Schreibweise, die das Dateisystem auf dieselbe Datei abbildet).
    assert_eq!(m.get("/ablage/Liste.txt").status, 200);
    for p in [
        "/ablage/liste.txt",
        "/ablage/LISTE.TXT",
        "/ablage/Liste.txt.",
        "/ablage/C:Liste.txt",
        "/ablage/Liste.txt::$DATA",
    ] {
        assert_eq!(m.get(p).status, 404, "{p}");
    }
}

/// Abgelegte Dateien tragen unter macOS die Quarantäne-Markierung (wie ein
/// Download im Browser): Ein Doppelklick im Finder führt nichts ungefragt aus.
#[cfg(target_os = "macos")]
#[test]
fn abgelegte_dateien_sind_als_fremd_markiert() {
    let d = tempfile::tempdir().unwrap();
    let ordner = d.path().join("b");
    let m = Modul::start(&ordner, &[]);
    assert_eq!(
        m.hochladen(&m.token(), "start.command", b"#!/bin/sh\n", &[])
            .status,
        303
    );
    let aus = Command::new("/usr/bin/xattr")
        .args(["-p", "com.apple.quarantine"])
        .arg(ordner.join("ablage/start.command"))
        .output()
        .unwrap();
    let wert = String::from_utf8_lossy(&aus.stdout);
    assert!(
        aus.status.success() && wert.contains("funkloch-brett"),
        "{wert:?} {:?}",
        aus.stderr
    );
    // Nie ausführbar.
    use std::os::unix::fs::PermissionsExt;
    let modus = std::fs::metadata(ordner.join("ablage/start.command"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(modus & 0o111, 0, "{modus:o}");
}

/// Startet das Programm über `sh` mit kleiner Grenze für offene Dateien.
#[cfg(unix)]
fn mit_grenze(ulimit: &str) -> Command {
    let mut c = Command::new("sh");
    c.arg("-c")
        .arg(format!("{ulimit}; exec \"$0\" \"$@\""))
        .arg(EXE);
    c
}

/// Viele offene Verbindungen dürfen den Server nicht still sterben lassen
/// (macOS erlaubt Programmen sonst nur 256 offene Dateien; jede Verbindung
/// braucht zwei): Das Programm hebt seine Grenze beim Start an.
#[cfg(unix)]
#[test]
fn viele_verbindungen_ueberlebt() {
    let d = tempfile::tempdir().unwrap();
    let m = Modul::start_mit(mit_grenze("ulimit -S -n 64"), &d.path().join("b"), &[]);
    let offen: Vec<TcpStream> = (0..100)
        .filter_map(|_| TcpStream::connect(("127.0.0.1", m.port)).ok())
        .collect();
    std::thread::sleep(Duration::from_millis(500));
    drop(offen);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(m.get("/health").status, 200);
}

/// Reicht auch die angehobene Grenze nicht, beendet sich das Programm mit einer
/// Meldung, statt ohne lauschenden Server weiterzulaufen.
#[cfg(unix)]
#[test]
fn ohne_annahme_beendet_es_sich() {
    let d = tempfile::tempdir().unwrap();
    let mut m = Modul::start_mit(mit_grenze("ulimit -n 40"), &d.path().join("b"), &[]);
    let offen: Vec<TcpStream> = (0..60)
        .filter_map(|_| TcpStream::connect(("127.0.0.1", m.port)).ok())
        .collect();
    let start = Instant::now();
    let status = loop {
        if let Some(s) = m.child.try_wait().unwrap() {
            break s;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "läuft ohne Server weiter"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(status.code(), Some(1));
    drop(offen);
}
