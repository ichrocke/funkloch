//! Ende-zu-Ende-Tests der eigenen Orte: das echte Programm starten und per
//! HTTP schreiben – Schutz der Schreibwege (Token, Herkunft, Nur-Lesen der
//! Freigabe), GPX-Import mit kaputten, zu großen und bösartigen Dateien.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const EXE: &str = env!("CARGO_BIN_EXE_funkloch-karte");

struct Modul {
    child: Child,
    port: u16,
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
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        let port = v["url"]
            .as_str()
            .unwrap()
            .trim_start_matches("http://127.0.0.1:")
            .trim_end_matches('/')
            .parse()
            .unwrap();
        Modul { child, port }
    }

    fn senden(&self, method: &str, path: &str, extra: &[(&str, &str)], body: &[u8]) -> Resp {
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n",
            self.port
        );
        if method == "POST" {
            req.push_str(&format!("Content-Length: {}\r\n", body.len()));
        }
        for (k, v) in extra {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        s.write_all(req.as_bytes()).unwrap();
        // Große Inhalte: Der Server darf vorzeitig antworten.
        let _ = s.write_all(body);
        let mut raw = Vec::new();
        let _ = s.read_to_end(&mut raw);
        Resp::parse(&raw)
    }

    fn get(&self, path: &str, extra: &[(&str, &str)]) -> Resp {
        self.senden("GET", path, extra, b"")
    }

    fn post(&self, path: &str, extra: &[(&str, &str)], body: &[u8]) -> Resp {
        self.senden("POST", path, extra, body)
    }

    fn token(&self) -> String {
        let html = String::from_utf8(self.get("/", &[]).body).unwrap();
        html.split("name=\"funkloch-token\" content=\"")
            .nth(1)
            .and_then(|r| r.split('"').next())
            .unwrap()
            .to_string()
    }
}

impl Drop for Modul {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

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

    fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap_or(serde_json::Value::Null)
    }
}

#[test]
fn schreiben_nur_mit_schutz() {
    let dir = tempfile::tempdir().unwrap();
    let daten = dir.path().join("daten");
    std::fs::create_dir(&daten).unwrap();
    let m = Modul::start(&["--daten", daten.to_str().unwrap()]);
    let token = m.token();
    assert_eq!(token.len(), 48);
    let origin = format!("http://127.0.0.1:{}", m.port);
    let gut = [
        ("Content-Type", "application/json"),
        ("Origin", origin.as_str()),
        ("X-Funkloch-Token", token.as_str()),
    ];
    let neu =
        br#"{"aktion":"neu","name":"Wasserstelle <b>","notiz":"Brunnen","lat":52.02,"lon":8.53}"#;

    let v = m.get("/api/eigene-orte", &[]).json();
    assert_eq!(v["verfuegbar"], true);
    assert_eq!(v["schreiben"], true);

    // Ohne Token, falsches Token, fremde Herkunft, Nur-Lesen der Freigabe: 403
    let ohne = [
        ("Content-Type", "application/json"),
        ("Origin", origin.as_str()),
    ];
    assert_eq!(m.post("/api/eigene-orte", &ohne, neu).status, 403);
    let falsch = [
        ("Content-Type", "application/json"),
        ("Origin", origin.as_str()),
        ("X-Funkloch-Token", "0000"),
    ];
    assert_eq!(m.post("/api/eigene-orte", &falsch, neu).status, 403);
    let fremd = [
        ("Content-Type", "application/json"),
        ("Origin", "http://angreifer.example"),
        ("X-Funkloch-Token", token.as_str()),
    ];
    assert_eq!(m.post("/api/eigene-orte", &fremd, neu).status, 403);
    let null = [
        ("Content-Type", "application/json"),
        ("Origin", "null"),
        ("X-Funkloch-Token", token.as_str()),
    ];
    assert_eq!(m.post("/api/eigene-orte", &null, neu).status, 403);
    let quer = [
        ("Content-Type", "application/json"),
        ("Sec-Fetch-Site", "cross-site"),
        ("X-Funkloch-Token", token.as_str()),
    ];
    assert_eq!(m.post("/api/eigene-orte", &quer, neu).status, 403);
    let mut nur_lesen = gut.to_vec();
    nur_lesen.push(("X-Funkloch-Nur-Lesen", "1"));
    assert_eq!(m.post("/api/eigene-orte", &nur_lesen, neu).status, 403);
    let v = m
        .get("/api/eigene-orte", &[("X-Funkloch-Nur-Lesen", "1")])
        .json();
    assert_eq!(v["schreiben"], false);
    // Formular-Kodierung (z. B. aus einem fremden Formular) gilt nicht.
    let formular = [
        ("Content-Type", "application/x-www-form-urlencoded"),
        ("Origin", origin.as_str()),
        ("X-Funkloch-Token", token.as_str()),
    ];
    assert_eq!(m.post("/api/eigene-orte", &formular, neu).status, 415);
    assert!(!daten.join("eigene-orte.geojson").exists());

    // Mit Schutz: speichern, umbenennen, suchen
    let r = m.post("/api/eigene-orte", &gut, neu);
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    let id = r.json()["id"].as_u64().unwrap();
    assert_eq!(
        m.get("/api/eigene-orte", &[]).json()["orte"][0]["name"],
        "Wasserstelle <b>"
    );
    let aendern = format!(r#"{{"aktion":"aendern","id":{id},"name":"Treffpunkt","notiz":""}}"#);
    assert_eq!(
        m.post("/api/eigene-orte", &gut, aendern.as_bytes()).status,
        200
    );
    // Ohne Kartenpaket ist das Ortsverzeichnis sofort fertig.
    let mut v = serde_json::Value::Null;
    for _ in 0..100 {
        v = m.get("/api/orte?q=treff", &[]).json();
        if v["bereit"] == true {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(v["treffer"][0]["art"], "eigen", "{v}");
    assert_eq!(v["treffer"][0]["name"], "Treffpunkt");
    let leer = br#"{"aktion":"neu","name":"  ","lat":1,"lon":1}"#;
    assert_eq!(m.post("/api/eigene-orte", &gut, leer).status, 400);
    assert_eq!(m.post("/api/eigene-orte", &gut, b"{kaputt").status, 400);
    let unbekannt = br#"{"aktion":"entfernen","id":999}"#;
    assert_eq!(m.post("/api/eigene-orte", &gut, unbekannt).status, 404);

    // GPX-Export
    let r = m.get("/api/eigene-orte.gpx", &[]);
    assert_eq!(r.status, 200);
    assert!(r
        .header("content-disposition")
        .unwrap()
        .contains("attachment"));
    assert!(String::from_utf8(r.body)
        .unwrap()
        .contains("<name>Treffpunkt</name>"));

    // GPX-Import: gut, bösartig, kaputt, zu groß, ohne Schutz
    let gpx_kopf = [
        ("Content-Type", "application/gpx+xml"),
        ("Origin", origin.as_str()),
        ("X-Funkloch-Token", token.as_str()),
    ];
    let gpx = br#"<?xml version="1.0"?><gpx><wpt lat="52.1" lon="8.6"><name>Lager</name><desc>Zelt</desc></wpt></gpx>"#;
    let r = m.post("/api/eigene-orte/gpx", &gpx_kopf, gpx);
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["neu"], 1);
    let xxe = br#"<?xml version="1.0"?><!DOCTYPE gpx [<!ENTITY x SYSTEM "file:///etc/passwd">]><gpx><wpt lat="1" lon="1"><name>&x;</name></wpt></gpx>"#;
    assert_eq!(m.post("/api/eigene-orte/gpx", &gpx_kopf, xxe).status, 400);
    assert_eq!(
        m.post("/api/eigene-orte/gpx", &gpx_kopf, b"\x00\xff kein gpx")
            .status,
        400
    );
    let gross = vec![b' '; 2 * 1024 * 1024];
    assert_eq!(
        m.post("/api/eigene-orte/gpx", &gpx_kopf, &gross).status,
        413
    );
    let knapp = vec![b' '; 1024 * 1024 + 10];
    assert_eq!(
        m.post("/api/eigene-orte/gpx", &gpx_kopf, &knapp).status,
        413
    );
    assert_eq!(m.post("/api/eigene-orte/gpx", &ohne, gpx).status, 403);

    // Entfernen
    let weg = format!(r#"{{"aktion":"entfernen","id":{id}}}"#);
    assert_eq!(m.post("/api/eigene-orte", &gut, weg.as_bytes()).status, 200);
    let v = m.get("/api/eigene-orte", &[]).json();
    assert_eq!(v["orte"].as_array().unwrap().len(), 1);
    assert_eq!(v["orte"][0]["name"], "Lager");
    let datei = std::fs::read_to_string(daten.join("eigene-orte.geojson")).unwrap();
    assert!(datei.contains("\"name\": \"Lager\""));

    // Andere Pfade bleiben nur lesbar; Server läuft nach allem weiter.
    assert_eq!(m.post("/", &gut, b"").status, 405);
    assert_eq!(m.get("/health", &[]).status, 200);
}

#[test]
fn kaputte_datei_bleibt_und_ohne_datenordner() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("eigene-orte.geojson"), b"{ nicht json").unwrap();
    let m = Modul::start(&["--daten", dir.path().to_str().unwrap()]);
    let v = m.get("/api/eigene-orte", &[]).json();
    assert_eq!(v["schreiben"], false);
    assert!(v["kaputt"]
        .as_str()
        .unwrap()
        .contains("eigene-orte.geojson"));
    let token = m.token();
    let gut = [
        ("Content-Type", "application/json"),
        ("X-Funkloch-Token", token.as_str()),
    ];
    let r = m.post(
        "/api/eigene-orte",
        &gut,
        br#"{"aktion":"neu","name":"x","lat":1,"lon":1}"#,
    );
    assert_eq!(r.status, 409);
    assert_eq!(
        std::fs::read(dir.path().join("eigene-orte.geojson")).unwrap(),
        b"{ nicht json"
    );
    // Ohne Datenordner: keine eigenen Orte, Schreiben 404
    let m2 = Modul::start(&[]);
    assert_eq!(m2.get("/api/eigene-orte", &[]).json()["verfuegbar"], false);
    let token = m2.token();
    let gut = [
        ("Content-Type", "application/json"),
        ("X-Funkloch-Token", token.as_str()),
    ];
    let r = m2.post(
        "/api/eigene-orte",
        &gut,
        br#"{"aktion":"neu","name":"x","lat":1,"lon":1}"#,
    );
    assert_eq!(r.status, 404);
}
