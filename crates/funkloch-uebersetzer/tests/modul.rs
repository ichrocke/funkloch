//! Ende-zu-Ende-Tests: das echte Programm starten, statt `bergamot-worker` den
//! Test-Doppelgänger `examples/worker-attrappe.rs` benutzen und per HTTP abfragen.
//! Geprüft werden Modul-Schnittstelle, Sprachpakete samt Entpacken, Stückelung,
//! Abbrechen, Fehlerzeile, Absturz, Hänger (Zeitlimit), Lastgrenze,
//! Schutzköpfe, das Präfix der Freigabe und das saubere Ende.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const EXE: &str = env!("CARGO_BIN_EXE_funkloch-uebersetzer");
const KOPF: &str = "X-Funkloch-Uebersetzer";

fn attrappe() -> PathBuf {
    let dir = Path::new(EXE).parent().unwrap().join("examples");
    let p = dir.join(format!("worker-attrappe{}", std::env::consts::EXE_SUFFIX));
    assert!(
        p.is_file(),
        "{} fehlt – bitte `cargo test -p funkloch-uebersetzer` ohne --test-Filter laufen lassen \
         (baut die Beispiele mit) oder `cargo build -p funkloch-uebersetzer --example worker-attrappe`",
        p.display()
    );
    p
}

fn zst(daten: &[u8]) -> Vec<u8> {
    ruzstd::encoding::compress_to_vec(daten, ruzstd::encoding::CompressionLevel::Fastest)
}

/// Legt die Dateien einer Richtung an, wie der Launcher sie ablegt
/// (`<von>-<nach>.<Mozilla-Name>.zst`); Inhalt der Modelldatei: `inhalt`.
fn richtung(dir: &Path, von: &str, nach: &str, inhalt: &str) -> Vec<PathBuf> {
    let k = format!("{}{}", &von[..2], &nach[..2]);
    [
        (format!("model.{k}.intgemm.alphas.bin"), inhalt.to_string()),
        (format!("lex.50.50.{k}.s2t.bin"), "lex".to_string()),
        (format!("vocab.{k}.spm"), "vocab".to_string()),
    ]
    .into_iter()
    .map(|(name, inhalt)| {
        let p = dir.join(format!("{von}-{nach}.{name}.zst"));
        std::fs::write(&p, zst(inhalt.as_bytes())).unwrap();
        p
    })
    .collect()
}

struct Modul {
    child: Child,
    stdin: Option<ChildStdin>,
    port: u16,
    dir: tempfile::TempDir,
    // Nur unter Unix gelesen (Test mit der Meldung des Hilfsprogramms).
    #[cfg_attr(not(unix), allow(dead_code))]
    stderr: std::sync::Arc<std::sync::Mutex<String>>,
}

struct Start<'a> {
    richtungen: &'a [(&'a str, &'a str)],
    extra: &'a [&'a str],
    env: &'a [(&'a str, &'a str)],
}

impl Default for Start<'_> {
    fn default() -> Self {
        Start {
            richtungen: &[("de", "en"), ("en", "de"), ("en", "fr"), ("fr", "en")],
            extra: &[],
            env: &[],
        }
    }
}

impl Modul {
    fn start(s: Start) -> Modul {
        let dir = tempfile::tempdir().unwrap();
        let packs = dir.path().join("packs");
        std::fs::create_dir(&packs).unwrap();
        let mut cmd = Command::new(EXE);
        cmd.args(["--bind", "127.0.0.1", "--port", "0", "--lang", "de"])
            .arg("--worker")
            .arg(attrappe())
            .arg("--daten")
            .arg(dir.path().join("daten"));
        for (von, nach) in s.richtungen {
            for p in richtung(&packs, von, nach, &format!("Modell {von}-{nach}")) {
                // Wie der Launcher: jede Datei einzeln als --pack.
                cmd.arg("--pack").arg(p);
            }
        }
        cmd.args(s.extra)
            .env("ATTRAPPE_LOG", dir.path().join("log"))
            .env_remove("ATTRAPPE_LANGSAM_MS")
            .envs(s.env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().unwrap();
        let stdin = child.stdin.take();
        let stderr = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        {
            let e = child.stderr.take().unwrap();
            let s = std::sync::Arc::clone(&stderr);
            std::thread::spawn(move || {
                for l in BufReader::new(e).lines().map_while(Result::ok) {
                    let mut t = s.lock().unwrap();
                    t.push_str(&l);
                    t.push('\n');
                }
            });
        }
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(line.trim()).expect("ready-Zeile ist JSON");
        assert_eq!(v["event"], "ready");
        assert_eq!(v.as_object().unwrap().len(), 2, "nur event und url");
        let port = v["url"]
            .as_str()
            .unwrap()
            .trim_start_matches("http://127.0.0.1:")
            .trim_end_matches('/')
            .parse()
            .unwrap();
        std::thread::spawn(move || {
            let mut rest = String::new();
            let _ = out.read_to_string(&mut rest);
            assert_eq!(rest, "", "weitere Ausgabe auf stdout");
        });
        Modul {
            child,
            stdin,
            port,
            dir,
            stderr,
        }
    }

    fn host(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    fn get(&self, path: &str) -> Resp {
        request(self.port, "GET", path, &self.host(), &[], b"")
    }

    fn post(&self, path: &str, body: &Value) -> Resp {
        request(
            self.port,
            "POST",
            path,
            &self.host(),
            &[("Content-Type", "application/json"), (KOPF, "1")],
            &serde_json::to_vec(body).unwrap(),
        )
    }

    fn uebersetze(&self, von: &str, nach: &str, text: &str) -> Resp {
        self.post(
            "/api/uebersetzen",
            &json!({ "von": von, "nach": nach, "text": text }),
        )
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("log")).unwrap_or_default()
    }

    fn starts(&self) -> usize {
        self.log()
            .lines()
            .filter(|l| l.starts_with("start "))
            .count()
    }

    fn wait_exit(&mut self) -> std::process::ExitStatus {
        let t = Instant::now();
        loop {
            if let Some(s) = self.child.try_wait().unwrap() {
                return s;
            }
            assert!(
                t.elapsed() < Duration::from_secs(10),
                "Modul beendet sich nicht"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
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

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&self.body)))
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

fn request(
    port: u16,
    method: &str,
    path: &str,
    host: &str,
    extra: &[(&str, &str)],
    body: &[u8],
) -> Resp {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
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
    let mut r = BufReader::new(s);
    let mut status_line = String::new();
    r.read_line(&mut status_line).unwrap();
    let status = status_line.split(' ').nth(1).unwrap().parse().unwrap();
    let mut headers = Vec::new();
    loop {
        let mut l = String::new();
        r.read_line(&mut l).unwrap();
        if l == "\r\n" || l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    let mut body = Vec::new();
    match headers.iter().find(|(k, _)| k == "content-length") {
        Some((_, n)) => {
            body.resize(n.parse().unwrap(), 0);
            r.read_exact(&mut body).unwrap();
        }
        None => {
            r.read_to_end(&mut body).unwrap();
        }
    }
    Resp {
        status,
        headers,
        body,
    }
}

#[cfg(unix)]
fn lebt(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}

/// PID des zuletzt gestarteten Workers (aus der stderr-Meldung des Moduls).
#[cfg(unix)]
fn worker_pid(m: &Modul) -> u32 {
    let t = Instant::now();
    loop {
        let e = m.stderr.lock().unwrap().clone();
        if let Some(pid) = e
            .lines()
            .rev()
            .find_map(|l| l.split("(Prozess ").nth(1))
            .and_then(|r| r.split(',').next())
            .and_then(|p| p.parse().ok())
        {
            return pid;
        }
        assert!(
            t.elapsed() < Duration::from_secs(5),
            "keine Startmeldung: {e}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

// ---------------------------------------------------------------------------

#[test]
fn sprachen_direkt_und_ueber_englisch() {
    let m = Modul::start(Start::default());
    let r = m.get("/api/sprachen");
    assert_eq!(r.status, 200);
    let j = r.json();
    let codes: Vec<&str> = j["sprachen"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, ["de", "en", "fr"]);
    assert_eq!(j["sprachen"][2]["name"], "Französisch");
    let paare: Vec<String> = j["paare"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| format!("{}>{}:{}", p["von"], p["nach"], p["ueber"]))
        .collect();
    assert!(
        paare.contains(&"\"de\">\"fr\":\"en\"".to_string()),
        "{paare:?}"
    );
    assert!(paare.contains(&"\"de\">\"en\":null".to_string()));
    assert_eq!(j["max_zeichen"], 5000);
    let h = m.get("/health").json();
    assert_eq!(h["status"], "ok");
    assert_eq!(h["richtungen"], 4);
    assert_eq!(h["worker"]["laeuft"], false, "Worker erst bei Bedarf");
    // Seite: Daten eingebettet, strenge CSP
    let s = m.get("/");
    assert_eq!(s.status, 200);
    assert!(s.text().contains("\"_sprachen\""));
    assert!(s
        .header("content-security-policy")
        .unwrap()
        .contains("default-src 'none'"));
    assert_eq!(m.get("/lizenzen").status, 200);
    assert_eq!(m.get("/static/app.js").status, 200);
    assert_eq!(m.get("/static/schriften/barlow-400.woff2").status, 200);
}

#[test]
fn uebersetzt_entpackt_und_pivotiert() {
    let m = Modul::start(Start::default());
    assert_eq!(m.starts(), 0);
    let r = m.uebersetze("de", "en", "Hallo Welt.");
    assert_eq!(r.status, 200, "{}", r.text());
    let j = r.json();
    assert_eq!(j["text"], "HALLO WELT.");
    assert_eq!(j["ueber"], Value::Null);
    assert_eq!(j["abgebrochen"], false);
    // Entpackt im Datenordner, Inhalt stimmt (die Attrappe liest die Modelldatei).
    let modell = m
        .dir
        .path()
        .join("daten/modelle/de-en/model.deen.intgemm.alphas.bin");
    assert_eq!(std::fs::read_to_string(&modell).unwrap(), "Modell de-en");
    let r = m.uebersetze("de", "en", "INHALT");
    assert_eq!(r.json()["text"], "Modell de-en");
    // Über Englisch: beide Richtungen werden entpackt, der Worker bekommt de→fr.
    let r = m.uebersetze("de", "fr", "Guten Tag");
    let j = r.json();
    assert_eq!(j["text"], "GUTEN TAG");
    assert_eq!(j["ueber"], "en");
    assert!(m.dir.path().join("daten/modelle/en-fr").is_dir());
    assert!(
        m.log().contains("anfrage de fr 9 html=false"),
        "{}",
        m.log()
    );
    // Nicht verfügbares Paar, gleiche Sprache
    assert_eq!(m.uebersetze("de", "es", "x").status, 400);
    assert_eq!(m.uebersetze("de", "de", "x").status, 400);
    // Leerraum ohne Inhalt geht nicht an den Worker.
    let vorher = m.log().lines().count();
    assert_eq!(m.uebersetze("de", "en", " \n\n ").json()["text"], " \n\n ");
    assert_eq!(m.log().lines().count(), vorher);
    assert_eq!(m.starts(), 1, "ein Worker für alles");
    assert_eq!(m.get("/health").json()["worker"]["laeuft"], true);
}

#[test]
fn langer_text_in_stuecken_mit_leerraum() {
    let m = Modul::start(Start::default());
    let absatz = "Das ist ein Satz. ".repeat(50); // 900 Zeichen
    let text = format!("  {absatz}\n\n{absatz}\n{absatz}\n\n{absatz}\n");
    assert!(text.chars().count() < 5000);
    let r = m.uebersetze("de", "en", &text);
    let j = r.json();
    assert_eq!(j["text"].as_str().unwrap(), text.to_uppercase());
    let n = j["stuecke"].as_u64().unwrap();
    assert!(n >= 3, "{n}");
    let anfragen = m.log().lines().filter(|l| l.starts_with("anfrage")).count();
    assert_eq!(anfragen as u64, n);
    // Über der Grenze: 413, ohne den Worker zu fragen.
    let r = m.uebersetze("de", "en", &"x".repeat(5001));
    assert_eq!(r.status, 413);
    assert!(r.json()["fehler"].as_str().unwrap().contains("5000"));
}

#[test]
fn abbrechen_zwischen_stuecken() {
    let m = Modul::start(Start {
        env: &[("ATTRAPPE_LANGSAM_MS", "400")],
        ..Default::default()
    });
    let text = "Ein Satz hier. ".repeat(300); // 4500 Zeichen → 3–4 Stücke
    let port = m.port;
    let host = m.host();
    let t = std::thread::spawn(move || {
        request(
            port,
            "POST",
            "/api/uebersetzen",
            &host,
            &[("Content-Type", "application/json"), (KOPF, "1")],
            &serde_json::to_vec(
                &json!({ "von": "de", "nach": "en", "text": text, "auftrag": "abc-1" }),
            )
            .unwrap(),
        )
    });
    std::thread::sleep(Duration::from_millis(200));
    let a = m.post("/api/abbrechen", &json!({ "auftrag": "abc-1" }));
    assert_eq!(a.json()["gefunden"], true);
    let r = t.join().unwrap();
    let j = r.json();
    assert_eq!(j["abgebrochen"], true, "{j}");
    assert_eq!(j["stuecke"], 1);
    assert!(j["text"].as_str().unwrap().starts_with("EIN SATZ HIER."));
    // Unbekannter Auftrag: kein Fehler
    let a = m.post("/api/abbrechen", &json!({ "auftrag": "gibt-es-nicht" }));
    assert_eq!(a.json()["gefunden"], false);
}

#[test]
fn fehlerzeile_absturz_und_neustart() {
    let m = Modul::start(Start::default());
    let r = m.uebersetze("de", "en", "FEHLER bitte");
    assert_eq!(r.status, 500);
    let j = r.json();
    assert_eq!(j["schluessel"], "fehler-worker");
    assert_eq!(j["detail"], "Testfehler");
    // Nach einer Fehlerzeile läuft derselbe Worker weiter.
    assert_eq!(m.uebersetze("de", "en", "ok").json()["text"], "OK");
    assert_eq!(m.starts(), 1);
    // Absturz: Fehler an die wartende Anfrage, mit stderr des Workers.
    let r = m.uebersetze("de", "en", "ABSTURZ");
    assert_eq!(r.status, 500);
    let j = r.json();
    assert_eq!(j["schluessel"], "fehler-absturz");
    assert!(
        j["detail"].as_str().unwrap().contains("terminate called"),
        "{j}"
    );
    // Die nächste Anfrage startet einen neuen Worker.
    assert_eq!(m.uebersetze("de", "en", "weiter").json()["text"], "WEITER");
    assert_eq!(m.starts(), 2);
}

#[test]
fn haenger_laeuft_ins_zeitlimit() {
    let m = Modul::start(Start {
        extra: &["--zeitlimit", "1"],
        ..Default::default()
    });
    assert_eq!(m.uebersetze("de", "en", "vorher").status, 200);
    #[cfg(unix)]
    let alt = worker_pid(&m);
    let t = Instant::now();
    let r = m.uebersetze("de", "en", "HAENGER");
    assert_eq!(r.status, 504);
    assert_eq!(r.json()["schluessel"], "fehler-zeitlimit");
    assert!(t.elapsed() < Duration::from_secs(5));
    #[cfg(unix)]
    {
        std::thread::sleep(Duration::from_millis(100));
        assert!(!lebt(alt), "hängender Worker wurde beendet");
    }
    assert_eq!(m.uebersetze("de", "en", "danach").json()["text"], "DANACH");
    assert_eq!(m.starts(), 2);
}

#[test]
fn lastgrenze_429() {
    let m = Modul::start(Start {
        env: &[("ATTRAPPE_LANGSAM_MS", "700")],
        ..Default::default()
    });
    let mut laeufe = Vec::new();
    for _ in 0..3 {
        let (port, host) = (m.port, m.host());
        laeufe.push(std::thread::spawn(move || {
            request(
                port,
                "POST",
                "/api/uebersetzen",
                &host,
                &[("Content-Type", "application/json"), (KOPF, "1")],
                br#"{"von":"de","nach":"en","text":"warte"}"#,
            )
            .status
        }));
    }
    std::thread::sleep(Duration::from_millis(250));
    let r = m.uebersetze("de", "en", "zu viel");
    assert_eq!(r.status, 429);
    assert_eq!(r.header("retry-after"), Some("2"));
    for l in laeufe {
        assert_eq!(l.join().unwrap(), 200);
    }
    assert_eq!(m.uebersetze("de", "en", "wieder frei").status, 200);
}

#[test]
fn schutzkoepfe() {
    let m = Modul::start(Start::default());
    let body = br#"{"von":"de","nach":"en","text":"x"}"#;
    let host = m.host();
    // ohne eigenen Kopf (z. B. Formular einer fremden Seite)
    let r = request(
        m.port,
        "POST",
        "/api/uebersetzen",
        &host,
        &[("Content-Type", "application/json")],
        body,
    );
    assert_eq!(r.status, 403);
    // falscher Inhaltstyp
    let r = request(
        m.port,
        "POST",
        "/api/uebersetzen",
        &host,
        &[("Content-Type", "text/plain"), (KOPF, "1")],
        body,
    );
    assert_eq!(r.status, 403);
    // fremde Herkunft
    let r = request(
        m.port,
        "POST",
        "/api/uebersetzen",
        &host,
        &[
            ("Content-Type", "application/json"),
            (KOPF, "1"),
            ("Origin", "http://evil.example"),
        ],
        body,
    );
    assert_eq!(r.status, 403);
    // DNS-Rebinding: fremder Host
    let r = request(m.port, "GET", "/", "evil.example", &[], b"");
    assert_eq!(r.status, 403);
    // zu großer Körper
    let gross = vec![b'x'; 70_000];
    let r = request(
        m.port,
        "POST",
        "/api/uebersetzen",
        &host,
        &[("Content-Type", "application/json"), (KOPF, "1")],
        &gross,
    );
    assert_eq!(r.status, 413);
    // Nichts davon hat den Worker gestartet.
    assert_eq!(m.starts(), 0);
}

#[test]
fn hinter_der_freigabe_mit_praefix() {
    let m = Modul::start(Start {
        extra: &["--base-path", "/uebersetzer"],
        ..Default::default()
    });
    let host = m.host();
    let r = request(m.port, "GET", "/uebersetzer/", &host, &[], b"");
    assert_eq!(r.status, 200);
    assert!(r.text().contains("<base href=\"/uebersetzer/\">"));
    // Auch ohne Präfix (Öffnen im Browser vom Launcher aus).
    assert_eq!(m.get("/").status, 200);
    assert_eq!(m.get("/uebersetzer/api/sprachen").status, 200);
    // POST wie von der Freigabe weitergereicht: Origin des Handys, X-Forwarded-Host.
    let r = request(
        m.port,
        "POST",
        "/uebersetzer/api/uebersetzen",
        &host,
        &[
            ("Content-Type", "application/json"),
            (KOPF, "1"),
            ("Origin", "http://funkloch.local:8080"),
            ("X-Forwarded-Host", "funkloch.local:8080"),
            ("X-Forwarded-Proto", "http"),
        ],
        br#"{"von":"en","nach":"de","text":"hello"}"#,
    );
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.json()["text"], "HELLO");
    // Ohne passenden X-Forwarded-Host bleibt eine fremde Herkunft draußen.
    let r = request(
        m.port,
        "POST",
        "/uebersetzer/api/uebersetzen",
        &host,
        &[
            ("Content-Type", "application/json"),
            (KOPF, "1"),
            ("Origin", "http://funkloch.local:8080"),
            ("X-Forwarded-Host", "anderer.local:8080"),
        ],
        br#"{"von":"en","nach":"de","text":"hello"}"#,
    );
    assert_eq!(r.status, 403);
}

#[test]
fn ohne_sprachpaket_und_mit_unbrauchbaren_dateien() {
    let dir = tempfile::tempdir().unwrap();
    let alt = dir.path().join("87ba9213-f69e-4e31-9251-aa2e297d1f26.zst");
    std::fs::write(&alt, zst(b"x")).unwrap();
    let alt = alt.to_string_lossy().into_owned();
    let m = Modul::start(Start {
        richtungen: &[],
        extra: &["--pack", &alt],
        ..Default::default()
    });
    let j = m.get("/api/sprachen").json();
    assert_eq!(j["paare"].as_array().unwrap().len(), 0);
    assert_eq!(j["unbrauchbar"].as_array().unwrap().len(), 1);
    assert_eq!(m.get("/").status, 200);
    assert_eq!(m.uebersetze("de", "en", "x").status, 400);
    assert_eq!(m.starts(), 0);
}

#[test]
fn alte_richtungen_werden_aufgeraeumt_und_ende_ist_sauber() {
    let mut m = Modul::start(Start {
        richtungen: &[("de", "en"), ("en", "de")],
        ..Default::default()
    });
    // Vorhandener Zwischenspeicher einer entfernten Richtung und ein Rest
    // (wird beim nächsten Start entfernt).
    let modelle = m.dir.path().join("daten/modelle");
    assert_eq!(m.uebersetze("de", "en", "a").status, 200);
    std::fs::create_dir_all(modelle.join("en-fr")).unwrap();
    std::fs::create_dir_all(modelle.join(".neu-de-en-1-0")).unwrap();
    #[cfg(unix)]
    let pid = worker_pid(&m);
    // Ende über stdin (wie der Launcher): Modul und Worker gehen.
    drop(m.stdin.take());
    assert!(m.wait_exit().success());
    #[cfg(unix)]
    {
        let t = Instant::now();
        while lebt(pid) && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!lebt(pid), "Worker läuft nach dem Ende weiter");
    }
    // Neustart mit denselben Daten: en-fr und der Rest verschwinden, de-en bleibt.
    let daten = m.dir.path().join("daten");
    let mut cmd = Command::new(EXE);
    cmd.args(["--port", "0", "--worker"])
        .arg(attrappe())
        .arg("--daten")
        .arg(&daten)
        .arg("--pack")
        .arg(m.dir.path().join("packs"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut c = cmd.spawn().unwrap();
    let mut line = String::new();
    BufReader::new(c.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert!(line.contains("ready"));
    let mut namen: Vec<String> = std::fs::read_dir(&modelle)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    namen.sort();
    assert_eq!(namen, ["de-en"]);
    drop(c.stdin.take());
    assert!(c.wait().unwrap().success());
}

#[test]
fn fehlender_worker_wird_gemeldet() {
    let m = Modul::start(Start {
        extra: &["--worker", "/gibt/es/nicht/bergamot-worker"],
        ..Default::default()
    });
    let r = m.uebersetze("de", "en", "x");
    assert_eq!(r.status, 500);
    assert_eq!(r.json()["schluessel"], "fehler-start");
}

#[test]
fn module_toml_passt() {
    let text = include_str!("../module.toml");
    let m = funkloch_core::manifest::ModuleManifest::parse(text).unwrap();
    assert_eq!(m.id, "funkloch-uebersetzer");
    assert_eq!(m.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(m.executable, "funkloch-uebersetzer");
    assert!(m.accepts_packs.is_empty());
    assert!(!m.needs_packs && m.data_dir && !m.suche);
    let f = m.freigabe.expect("[freigabe]");
    assert_eq!(
        (f.pfad.as_str(), f.name.as_str(), f.schreibt),
        ("uebersetzer", "Funkloch Übersetzer", false)
    );
    let cargo = include_str!("../Cargo.toml");
    assert!(cargo.contains(
        "[package.metadata.funkloch]\nmin_launcher = \"0.3.8\"\nneeds_packs = false\ndata_dir = true\n"
    ));
    assert!(cargo.contains(
        "[package.metadata.funkloch.freigabe]\npfad = \"uebersetzer\"\nname = \"Funkloch Übersetzer\"\nschreibt = false"
    ));
}

#[test]
fn falsche_argumente_enden_mit_2() {
    for args in [&["--port", "x"][..], &["--gibtsnicht"], &["--threads", "0"]] {
        let s = Command::new(EXE)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert_eq!(s.code(), Some(2), "{args:?}");
    }
}
