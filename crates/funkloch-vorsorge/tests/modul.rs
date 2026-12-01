//! Ende-zu-Ende-Tests: das echte Programm starten und per HTTP bedienen
//! (direkt, auch mit Pfadpräfix).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

const EXE: &str = env!("CARGO_BIN_EXE_funkloch-vorsorge");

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
        token_aus(&self.get("/checklisten").text())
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
    let m = Modul::start(&d.path().join("v"), &["--pack", "egal.zim", "--pack", "x"]);
    assert!(d.path().join("v/listen").is_dir(), "Ordner angelegt");
    let r = m.get("/health");
    assert_eq!(r.status, 200);
    let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(v["status"], "ok");
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
    // DNS-Rebinding
    let fremd = format!("angreifer.example:{}", m.port);
    assert_eq!(http(m.port, "GET", "/", &fremd, &[], b"").status, 403);
    assert_eq!(
        http(m.port, "GET", "/", "127.0.0.1:1", &[], b"").status,
        403
    );
    let lokal = format!("localhost:{}", m.port);
    assert_eq!(http(m.port, "GET", "/health", &lokal, &[], b"").status, 200);
    for pfad in ["/", "/checklisten", "/vorlage/notgepaeck"] {
        let r = m.get(pfad);
        assert_eq!(r.status, 200, "{pfad}");
        let csp = r.header("content-security-policy").expect("CSP");
        for teil in [
            "default-src 'none'",
            "script-src 'self'",
            "font-src 'self'",
            "form-action 'self'",
            "frame-ancestors 'none'",
        ] {
            assert!(csp.contains(teil), "{teil} fehlt: {csp}");
        }
        assert!(!csp.contains("http"));
        let html = r.text();
        assert!(
            !html.contains("http://") && !html.contains("https://"),
            "keine externen Adressen auf {pfad}"
        );
        assert!(!html.contains(" style=") && !html.contains("<style"));
    }
    assert!(m
        .get("/static/vorsorge.css")
        .text()
        .contains("@media print"));
}

#[test]
fn checkliste_von_anfang_bis_ende() {
    let d = tempfile::tempdir().unwrap();
    let ordner = d.path().join("v");
    let m = Modul::start(&ordner, &[]);
    let token = m.token();
    // Ohne Token wird nichts angelegt.
    let r = m.post("/checklisten/neu", &[], "vorlage=auto&titel=Auto");
    assert_eq!(r.status, 403);
    // Fremde Seite mit (erratenem) Token: Herkunft passt nicht.
    let k = form(&[("token", &token), ("vorlage", "auto"), ("titel", "Auto")]);
    let r = m.post(
        "/checklisten/neu",
        &[("Origin", "http://boese.example")],
        &k,
    );
    assert_eq!(r.status, 403);
    assert!(std::fs::read_dir(ordner.join("listen"))
        .unwrap()
        .next()
        .is_none());

    let herkunft = format!("http://{}", m.host());
    let r = m.post("/checklisten/neu", &[("Origin", &herkunft)], &k);
    assert_eq!(r.status, 303);
    assert_eq!(r.header("location"), Some("/liste/Auto.md"));
    let seite = m.get("/liste/Auto.md").text();
    assert!(seite.contains("0 von 12 erledigt"));
    let fassung = wert_aus(&seite, "fassung");
    let k = form(&[("token", &token), ("fassung", &fassung), ("p", "1")]);
    assert_eq!(m.post("/liste/Auto.md/speichern", &[], &k).status, 303);
    let datei = std::fs::read_to_string(ordner.join("listen/Auto.md")).unwrap();
    assert_eq!(datei.matches("- [x]").count(), 1);
    assert!(m.get("/liste/Auto.md").text().contains("1 von 12 erledigt"));

    // Von Hand geändert, während die Seite offen ist: Das alte Formular
    // überschreibt nichts.
    std::fs::write(
        ordner.join("listen/Auto.md"),
        "# Auto\n- [ ] nur noch das\n",
    )
    .unwrap();
    let k = form(&[("token", &token), ("fassung", &fassung), ("p", "0")]);
    let r = m.post("/liste/Auto.md/speichern", &[], &k);
    assert_eq!(r.status, 409);
    assert_eq!(
        std::fs::read_to_string(ordner.join("listen/Auto.md")).unwrap(),
        "# Auto\n- [ ] nur noch das\n"
    );
}

#[test]
fn nur_lesen() {
    let d = tempfile::tempdir().unwrap();
    let ordner = d.path().join("v");
    std::fs::create_dir_all(ordner.join("listen")).unwrap();
    std::fs::write(ordner.join("listen/Da.md"), "# Da\n- [ ] eins\n").unwrap();
    let m = Modul::start(&ordner, &["--nur-lesen"]);
    let seite = m.get("/liste/Da.md").text();
    assert!(seite.contains("eins") && !seite.contains("<form"));
    let r = m.post("/liste/Da.md/speichern", &[], "token=x&fassung=y&p=0");
    assert_eq!(r.status, 403);
    assert_eq!(
        std::fs::read_to_string(ordner.join("listen/Da.md")).unwrap(),
        "# Da\n- [ ] eins\n"
    );
}

#[test]
fn base_path_adressen() {
    let d = tempfile::tempdir().unwrap();
    let m = Modul::start(&d.path().join("v"), &["--base-path", "/vorsorge"]);
    // Mit und ohne Präfix erreichbar; alle Adressen der Seite tragen das Präfix.
    for pfad in ["/", "/vorsorge/", "/checklisten", "/vorsorge/checklisten"] {
        let r = m.get(pfad);
        assert_eq!(r.status, 200, "{pfad}");
        let html = r.text();
        for teil in html
            .split("href=\"")
            .skip(1)
            .chain(html.split("src=\"").skip(1))
            .chain(html.split("action=\"").skip(1))
        {
            let adresse = &teil[..teil.find('"').unwrap()];
            assert!(adresse.starts_with("/vorsorge/"), "{adresse} auf {pfad}");
        }
    }
    assert_eq!(m.get("/health").status, 200);
    assert_eq!(
        m.get("/vorsorge/static/schriften/barlow-400.woff2").status,
        200
    );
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
    let mut m = Modul::start(&d.path().join("v"), &[]);
    assert_eq!(m.get("/health").status, 200);
    drop(m.stdin.take());
    let s = wartet_auf_ende(&mut m);
    assert!(s.success(), "{s:?}");
}

#[cfg(unix)]
#[test]
fn beendet_sich_bei_sigterm() {
    let d = tempfile::tempdir().unwrap();
    let mut m = Modul::start(&d.path().join("v"), &[]);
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
    assert_eq!(m.id, "funkloch-vorsorge");
    assert_eq!(m.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(m.executable, "funkloch-vorsorge");
    assert!(m.accepts_packs.is_empty());
    assert!(!m.needs_packs && m.data_dir);
    let f = m.freigabe.expect("[freigabe]");
    assert_eq!(
        (f.pfad.as_str(), f.name.as_str(), f.schreibt),
        ("vorsorge", "Funkloch Vorsorge", true)
    );
    // Vorlage und Crate-Metadaten (daraus erzeugt make-module.sh die module.toml)
    // müssen übereinstimmen.
    let cargo = include_str!("../Cargo.toml");
    assert!(cargo.contains(
        "[package.metadata.funkloch]\nmin_launcher = \"0.2.0\"\nneeds_packs = false\ndata_dir = true"
    ));
    assert!(cargo.contains(
        "[package.metadata.funkloch.freigabe]\npfad = \"vorsorge\"\nname = \"Funkloch Vorsorge\"\nschreibt = true"
    ));
}
