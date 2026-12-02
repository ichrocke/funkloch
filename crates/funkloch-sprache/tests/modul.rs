//! Ende-zu-Ende-Tests: das echte Programm starten, statt `whisper-server` und
//! `espeak-ng` die Test-Doppelgänger aus `examples/` benutzen, statt
//! sherpa-onnx `--synth-attrappe`, und per HTTP abfragen. Geprüft werden
//! Modul-Schnittstelle, Paket-Erkennung, Vorlesen (Satzteilung, Doppellaute,
//! Text über stdin, Hänger und Absturz von eSpeak), Erkennen (Umrechnung auf
//! 16 kHz mono, NDJSON, Absturz, Hänger, Ladefehler, Stille, Opus, Leerlauf),
//! Lastgrenze, Schutzköpfe, das Präfix der Freigabe, „nichts gespeichert“ und
//! das saubere Ende.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const EXE: &str = env!("CARGO_BIN_EXE_funkloch-sprache");
const KOPF: &str = "X-Funkloch-Sprache";

fn beispiel(name: &str) -> PathBuf {
    let dir = Path::new(EXE).parent().unwrap().join("examples");
    let p = dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    assert!(
        p.is_file(),
        "{} fehlt – bitte `cargo test -p funkloch-sprache` ohne --test-Filter laufen lassen \
         (baut die Beispiele mit) oder `cargo build -p funkloch-sprache --examples`",
        p.display()
    );
    p
}

/// Legt eine Stimme an, wie `stimme-umwandeln.py` sie erzeugt (ONNX-Inhalt egal).
fn stimme(dir: &Path, stamm: &str, sprache: &str) -> Vec<PathBuf> {
    let json = json!({
        "format": 1, "stimme": stamm, "sprache": sprache, "name": "Probe",
        "phoneme": "espeak", "espeak_stimme": sprache, "abtastrate": 16000,
        "sprecher": 1, "sprecher_standard": 0, "cluster": {"aɪ": "U+E000"},
        "inferenz": {"noise_scale": 0.5, "length_scale": 1.0, "noise_w": 0.333},
        "lizenz": "MIT", "nennung": "Teststimme für Funkloch",
    });
    let mut tokens = String::from("_ 0\n^ 1\n$ 2\n  3\n! 4\n, 8\n. 10\n? 13\n");
    for (i, c) in ('a'..='z').chain(['ɪ', 'ü', '\u{E000}']).enumerate() {
        tokens.push_str(&format!("{c} {}\n", 20 + i));
    }
    [
        (".onnx", b"onnx".to_vec()),
        (".tokens.txt", tokens.into_bytes()),
        (".stimme.json", serde_json::to_vec(&json).unwrap()),
        (".MODEL_CARD.txt", b"# Model card fuer Tests".to_vec()),
    ]
    .into_iter()
    .map(|(e, inhalt)| {
        let p = dir.join(format!("{stamm}{e}"));
        std::fs::write(&p, inhalt).unwrap();
        p
    })
    .collect()
}

fn ggml(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, b"lmgg-attrappe").unwrap();
    p
}

/// WAV (16 Bit) mit `kanaele` Kanälen, Sinus 440 Hz.
fn wav(rate: u32, kanaele: u16, sekunden: f32, laut: f32) -> Vec<u8> {
    let n = (rate as f32 * sekunden) as usize;
    let mut daten = Vec::new();
    for i in 0..n {
        let x = laut * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / rate as f32).sin();
        for _ in 0..kanaele {
            daten.extend_from_slice(&((x * 32767.0) as i16).to_le_bytes());
        }
    }
    let mut o = b"RIFF".to_vec();
    o.extend_from_slice(&(36 + daten.len() as u32).to_le_bytes());
    o.extend_from_slice(b"WAVEfmt ");
    o.extend_from_slice(&16u32.to_le_bytes());
    o.extend_from_slice(&1u16.to_le_bytes());
    o.extend_from_slice(&kanaele.to_le_bytes());
    o.extend_from_slice(&rate.to_le_bytes());
    o.extend_from_slice(&(rate * 2 * u32::from(kanaele)).to_le_bytes());
    o.extend_from_slice(&(2 * kanaele).to_le_bytes());
    o.extend_from_slice(&16u16.to_le_bytes());
    o.extend_from_slice(b"data");
    o.extend_from_slice(&(daten.len() as u32).to_le_bytes());
    o.extend_from_slice(&daten);
    o
}

struct Modul {
    child: Child,
    stdin: Option<ChildStdin>,
    port: u16,
    dir: tempfile::TempDir,
    // Nur unter Unix gelesen.
    #[cfg_attr(not(unix), allow(dead_code))]
    stderr: std::sync::Arc<std::sync::Mutex<String>>,
}

struct Start<'a> {
    stimmen: bool,
    modelle: &'a [&'a str],
    extra: &'a [&'a str],
    env: &'a [(&'a str, &'a str)],
    synth: bool,
}

impl Default for Start<'_> {
    fn default() -> Self {
        Start {
            stimmen: true,
            modelle: &["ggml-small-q5_1.bin", "ggml-large-v3-turbo-q5_0.bin"],
            extra: &[],
            env: &[],
            synth: true,
        }
    }
}

impl Modul {
    fn start(s: Start) -> Modul {
        let dir = tempfile::tempdir().unwrap();
        let packs = dir.path().join("packs");
        let tmp = dir.path().join("tmp");
        std::fs::create_dir(&packs).unwrap();
        std::fs::create_dir(&tmp).unwrap();
        let mut cmd = Command::new(EXE);
        cmd.args(["--bind", "127.0.0.1", "--port", "0", "--lang", "de"])
            .arg("--whisper")
            .arg(beispiel("whisper-attrappe"))
            .arg("--espeak")
            .arg(beispiel("espeak-attrappe"))
            .arg("--daten")
            .arg(dir.path().join("daten"));
        if s.synth {
            cmd.arg("--synth-attrappe");
        }
        if s.stimmen {
            for p in stimme(&packs, "de_DE-probe-medium", "de") {
                // Wie der Launcher: jede Datei einzeln als --pack.
                cmd.arg("--pack").arg(p);
            }
        }
        for m in s.modelle {
            cmd.arg("--pack").arg(ggml(&packs, m));
        }
        cmd.args(s.extra)
            .env("ATTRAPPE_LOG", dir.path().join("log"))
            .env("ATTRAPPE_STEUER", dir.path().join("steuer"))
            .env("ESPEAK_ATTRAPPE_LOG", dir.path().join("espeak-log"))
            .env("TMPDIR", &tmp)
            .env("TMP", &tmp)
            .env("TEMP", &tmp)
            .env_remove("ESPEAK_ATTRAPPE")
            .env_remove("FUNKLOCH_SPRACHE_ESPEAK_ZEITLIMIT_MS")
            .env("FUNKLOCH_SPRACHE_RAM_MB", "16000")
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

    fn steuern(&self, modus: &str) {
        std::fs::write(self.dir.path().join("steuer"), modus).unwrap();
    }

    fn get(&self, path: &str) -> Resp {
        request(self.port, "GET", path, &self.host(), &[], b"")
    }

    fn tts(&self, body: &Value) -> Resp {
        request(
            self.port,
            "POST",
            "/api/tts",
            &self.host(),
            &[("Content-Type", "application/json"), (KOPF, "1")],
            &serde_json::to_vec(body).unwrap(),
        )
    }

    fn stt(&self, query: &str, typ: &str, body: &[u8]) -> Resp {
        request(
            self.port,
            "POST",
            &format!("/api/stt{query}"),
            &self.host(),
            &[("Content-Type", typ), (KOPF, "1")],
            body,
        )
    }

    fn starts(&self) -> usize {
        std::fs::read_to_string(self.dir.path().join("log"))
            .unwrap_or_default()
            .lines()
            .filter(|l| l.starts_with("start "))
            .count()
    }

    fn espeak_log(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("espeak-log")).unwrap_or_default()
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

    /// NDJSON-Zeilen.
    fn zeilen(&self) -> Vec<Value> {
        String::from_utf8_lossy(&self.body)
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    /// Letztes Ereignis eines NDJSON-Stroms.
    fn ende(&self) -> Value {
        self.zeilen().pop().expect("mindestens ein Ereignis")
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
    s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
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
    let chunked = headers
        .iter()
        .any(|(k, v)| k == "transfer-encoding" && v.eq_ignore_ascii_case("chunked"));
    if chunked {
        loop {
            let mut l = String::new();
            r.read_line(&mut l).unwrap();
            let n = usize::from_str_radix(l.trim(), 16).unwrap();
            if n == 0 {
                break;
            }
            let mut teil = vec![0; n + 2];
            r.read_exact(&mut teil).unwrap();
            body.extend_from_slice(&teil[..n]);
        }
    } else if let Some((_, n)) = headers.iter().find(|(k, _)| k == "content-length") {
        body.resize(n.parse().unwrap(), 0);
        r.read_exact(&mut body).unwrap();
    } else {
        r.read_to_end(&mut body).unwrap();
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

/// Wartet, bis `f` gilt (höchstens `s` Sekunden).
#[cfg_attr(not(unix), allow(dead_code))]
fn warte(s: u64, mut f: impl FnMut() -> bool) -> bool {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(s) {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

// ---------------------------------------------------------------------------

#[test]
fn faehigkeiten_und_pakete() {
    let m = Modul::start(Start::default());
    let r = m.get("/api/faehigkeiten");
    assert_eq!(r.status, 200);
    let j = r.json();
    assert_eq!(j["spracheingabe"]["bereit"], true);
    let stufen: Vec<&str> = j["spracheingabe"]["modelle"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["stufe"].as_str().unwrap())
        .collect();
    assert_eq!(stufen, ["mittel", "gross"]);
    assert_eq!(j["spracheingabe"]["standard"], "gross");
    assert_eq!(j["vorlesen"]["eingebaut"], true);
    assert_eq!(j["vorlesen"]["espeak"], true);
    let sp = j["vorlesen"]["sprachen"].as_array().unwrap();
    let status = |c: &str| sp.iter().find(|s| s["code"] == c).unwrap()["status"].clone();
    assert_eq!(status("de"), "bereit");
    assert_eq!(status("fr"), "fehlt");
    assert_eq!(status("tr"), "nicht-verfuegbar");
    assert_eq!(status("zh-Hans"), "nicht-verfuegbar");
    let de = sp.iter().find(|s| s["code"] == "de").unwrap();
    assert_eq!(de["stimmen"][0]["nennung"], "Teststimme für Funkloch");
    // Über die Freigabe: großes Modell nicht erlaubt, Standard ohne „groß“
    let r = request(
        m.port,
        "GET",
        "/api/faehigkeiten",
        &m.host(),
        &[("X-Forwarded-Host", "funkloch.local:8080")],
        b"",
    );
    let j = r.json();
    assert_eq!(j["fern"], true);
    assert_eq!(j["spracheingabe"]["standard"], "mittel");
    assert_eq!(j["spracheingabe"]["modelle"][1]["erlaubt"], false);
    // Lizenzseite nennt Stimme, Modell und eSpeak-Hinweis (ohne QUELLE.txt: „nicht enthalten“)
    let l = String::from_utf8(m.get("/lizenzen").body).unwrap();
    assert!(l.contains("Teststimme für Funkloch"));
    assert!(l.contains("ggml-small-q5_1.bin"));
    assert!(l.contains("eSpeak NG"));
}

#[test]
fn unbrauchbare_dateien_und_ohne_pakete() {
    let dir = tempfile::tempdir().unwrap();
    let fremd = dir.path().join("liesmich.pdf");
    std::fs::write(&fremd, b"x").unwrap();
    let f = fremd.to_string_lossy().into_owned();
    let m = Modul::start(Start {
        stimmen: false,
        modelle: &[],
        extra: &["--pack", &f],
        ..Default::default()
    });
    let j = m.get("/api/faehigkeiten").json();
    assert_eq!(j["spracheingabe"]["bereit"], false);
    assert_eq!(j["unbrauchbar"][0]["datei"], "liesmich.pdf");
    let r = m.stt("", "audio/wav", &wav(16000, 1, 0.5, 0.5));
    assert_eq!(r.status, 409);
    assert_eq!(r.json()["schluessel"], "fehler-kein-modell");
    let r = m.tts(&json!({"sprache": "de", "text": "Hallo"}));
    assert_eq!(r.status, 409);
    assert_eq!(r.json()["schluessel"], "fehler-keine-stimme");
    let seite = String::from_utf8(m.get("/").body).unwrap();
    assert!(seite.contains("\"_faehigkeiten\""));
}

#[test]
fn vorlesen_mit_attrappen() {
    let m = Modul::start(Start::default());
    let r = m.tts(&json!({"sprache": "de", "text": "Ei. Hallo, Welt!"}));
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(r.header("content-type"), Some("audio/wav"));
    assert_eq!(r.header("cache-control"), Some("no-store"));
    assert_eq!(r.header("x-funkloch-saetze"), Some("2"));
    assert_eq!(&r.body[0..4], b"RIFF");
    // Satz 1 „Ei.“ → eSpeak-Attrappe „aɪ“ → Doppellaut U+E000 + „.“ = 2 Zeichen
    // (ohne Ersetzung wären es 3). Satz 2 „hallo, welt!“ = 12 Zeichen.
    // Attrappe: 10 ms je Zeichen + 100 ms Pause je Satz.
    assert_eq!(r.header("x-funkloch-dauer-ms"), Some("340"));
    // eSpeak bekam jeden Teilsatz einzeln über stdin, mit der Stimme aus der Beschreibung
    assert_eq!(m.espeak_log(), "de\tEi\nde\tHallo\nde\tWelt\n");

    // Text mit Shell-Zeichen und führendem Minus geht unverändert über stdin
    let r = m.tts(&json!({"sprache": "de", "text": "-v en; rm -rf $HOME `x`"}));
    assert_eq!(r.status, 200);
    assert!(m
        .espeak_log()
        .ends_with("de\t-v en\nde\trm -rf $HOME `x`\n"));

    // Tempo verkürzt
    let a = m.tts(&json!({"sprache": "de", "text": "Hallo Welt", "tempo": 2.0}));
    let b = m.tts(&json!({"sprache": "de", "text": "Hallo Welt", "tempo": 0.5}));
    assert!(a.body.len() < b.body.len());
    // Nichts Lesbares
    let r = m.tts(&json!({"sprache": "de", "text": "... !!!"}));
    assert_eq!(r.status, 422);
    // Grenzen
    let r = m.tts(&json!({"sprache": "de", "text": "a".repeat(5001)}));
    assert_eq!(r.status, 413);
    let r = m.tts(&json!({"sprache": "tr", "text": "Merhaba"}));
    assert_eq!(
        (r.status, r.json()["schluessel"].clone()),
        (409, json!("sp-tr-keine-stimme"))
    );
    let h = m.get("/health").json();
    assert_eq!(h["stimmen"], 1);
}

#[test]
fn espeak_haenger_und_absturz() {
    let m = Modul::start(Start {
        env: &[
            ("ESPEAK_ATTRAPPE", "haenger"),
            ("FUNKLOCH_SPRACHE_ESPEAK_ZEITLIMIT_MS", "500"),
        ],
        ..Default::default()
    });
    let t = Instant::now();
    let r = m.tts(&json!({"sprache": "de", "text": "Hallo"}));
    assert_eq!(r.status, 504);
    assert_eq!(r.json()["schluessel"], "fehler-espeak");
    assert!(t.elapsed() < Duration::from_secs(5));
    drop(m);
    let m = Modul::start(Start {
        env: &[("ESPEAK_ATTRAPPE", "absturz")],
        ..Default::default()
    });
    let r = m.tts(&json!({"sprache": "de", "text": "Hallo"}));
    assert_eq!(r.status, 500);
    let j = r.json();
    assert_eq!(j["schluessel"], "fehler-espeak");
    assert!(j["detail"].as_str().unwrap().contains("kaputt"));
}

#[test]
fn vorlesen_nicht_eingebaut() {
    let m = Modul::start(Start {
        synth: false,
        ..Default::default()
    });
    let j = m.get("/api/faehigkeiten").json();
    let eingebaut = cfg!(feature = "tts");
    assert_eq!(j["vorlesen"]["eingebaut"], eingebaut);
    if !eingebaut {
        let r = m.tts(&json!({"sprache": "de", "text": "Hallo"}));
        assert_eq!(r.status, 501);
        assert_eq!(r.json()["schluessel"], "fehler-nicht-eingebaut");
    }
}

#[test]
fn erkennen_rechnet_um_und_streamt() {
    let m = Modul::start(Start::default());
    // 44,1 kHz Stereo, 1 s → 16 kHz mono, 16000 Werte
    let r = m.stt(
        "?sprache=de&modell=mittel",
        "audio/wav",
        &wav(44100, 2, 1.0, 0.5),
    );
    assert_eq!(r.status, 200);
    assert!(r
        .header("content-type")
        .unwrap()
        .starts_with("application/x-ndjson"));
    assert!(r.header("content-security-policy").is_some());
    let z = r.zeilen();
    let status: Vec<&str> = z
        .iter()
        .filter(|e| e["art"] == "status")
        .map(|e| e["status"].as_str().unwrap())
        .collect();
    assert_eq!(status, ["umwandeln", "wartet", "erkennt"]);
    let e = z.last().unwrap();
    assert_eq!(e["art"], "ergebnis", "{e}");
    assert_eq!(
        e["text"],
        "Echo: 16000 Hz, 1 Kanal, 16 Bit, 16000 Werte, Sprache de, Format verbose_json"
    );
    assert_eq!(e["sprache"], "en"); // die Attrappe meldet „english“ → Code
    assert_eq!(e["modell"], "mittel");
    assert_eq!(e["sekunden"], 1.0);
    assert_eq!(e["stille"], false);
    // automatisch → „german“ → de; zweite Anfrage startet nicht neu
    let e = m
        .stt("?sprache=auto", "audio/wav", &wav(16000, 1, 0.5, 0.5))
        .ende();
    assert_eq!(e["sprache"], "de");
    assert!(e["text"].as_str().unwrap().contains("Sprache auto"));
    // automatisch gewählt wurde „groß“ (genug Speicher) → anderes Modell = Neustart
    assert_eq!(m.starts(), 2);
    let e = m
        .stt(
            "?sprache=zh-Hans&modell=gross",
            "audio/wav",
            &wav(8000, 1, 0.5, 0.5),
        )
        .ende();
    assert!(e["text"].as_str().unwrap().contains("Sprache zh,"), "{e}");
    assert_eq!(m.starts(), 2);
    let h = m.get("/health").json();
    assert_eq!(h["whisper"]["laeuft"], true);
    assert_eq!(h["whisper"]["starts"], 2);
}

#[test]
fn erkennen_stille_opus_und_kaputtes() {
    let m = Modul::start(Start::default());
    let e = m.stt("", "audio/wav", &wav(16000, 1, 1.0, 0.0)).ende();
    assert_eq!(
        (e["art"].clone(), e["stille"].clone()),
        (json!("ergebnis"), json!(true))
    );
    assert_eq!(e["text"], "");
    assert_eq!(
        m.starts(),
        0,
        "bei Stille wird whisper-server nicht gestartet"
    );
    let mut ogg = b"OggS".to_vec();
    ogg.extend_from_slice(&[0; 24]);
    ogg.extend_from_slice(b"OpusHead");
    let e = m.stt("", "audio/ogg", &ogg).ende();
    assert_eq!(e["schluessel"], "fehler-audio-opus");
    let e = m
        .stt("", "application/octet-stream", b"das ist kein Audio")
        .ende();
    assert_eq!(e["schluessel"], "fehler-audio-format");
    let r = m.stt("", "audio/wav", b"");
    assert_eq!(r.status, 400);
    // zu groß (angekündigte Länge) → 413 ohne den Körper zu lesen
    let mut s = TcpStream::connect(("127.0.0.1", m.port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    write!(
        s,
        "POST /api/stt HTTP/1.1\r\nHost: {}\r\nContent-Type: audio/wav\r\n{KOPF}: 1\r\nContent-Length: 30000000\r\n\r\n",
        m.host()
    )
    .unwrap();
    let mut zeile = String::new();
    BufReader::new(s).read_line(&mut zeile).unwrap();
    assert!(zeile.starts_with("HTTP/1.1 413"), "{zeile}");
    // zu lang (über 10 min, 8 kHz)
    let e = m.stt("", "audio/wav", &wav(8000, 1, 601.0, 0.5)).ende();
    assert_eq!(e["schluessel"], "fehler-audio-lang");
    assert!(e["text"].as_str().unwrap().contains("10 Minuten"));
}

#[test]
fn absturz_ladefehler_und_neustart() {
    let m = Modul::start(Start::default());
    m.steuern("absturz");
    let e = m.stt("", "audio/wav", &wav(16000, 1, 0.5, 0.5)).ende();
    assert_eq!(e["art"], "fehler");
    assert_eq!(e["schluessel"], "fehler-absturz");
    assert!(e["detail"].as_str().unwrap().contains("absichtlich"), "{e}");
    m.steuern("echo");
    let e = m.stt("", "audio/wav", &wav(16000, 1, 0.5, 0.5)).ende();
    assert_eq!(e["art"], "ergebnis");
    assert_eq!(m.starts(), 2);
    // Ladefehler beim nächsten Start (anderes Modell erzwingt den Neustart)
    m.steuern("ladefehler");
    let e = m
        .stt("?modell=mittel", "audio/wav", &wav(16000, 1, 0.5, 0.5))
        .ende();
    assert_eq!(e["schluessel"], "fehler-laden");
    assert!(
        e["detail"].as_str().unwrap().contains("failed to load"),
        "{e}"
    );
}

#[test]
fn haenger_laeuft_ins_zeitlimit() {
    let m = Modul::start(Start {
        extra: &["--zeitlimit", "5"],
        ..Default::default()
    });
    m.steuern("haenger");
    let t = Instant::now();
    let r = m.stt("", "audio/wav", &wav(16000, 1, 0.5, 0.5));
    let z = r.zeilen();
    let e = z.last().unwrap();
    assert_eq!(e["schluessel"], "fehler-zeitlimit", "{e}");
    assert!(t.elapsed() >= Duration::from_secs(5));
    // Lebenszeichen: „erkennt“ mindestens zweimal (sofort und nach 5 s)
    assert!(
        z.iter().filter(|e| e["status"] == "erkennt").count() >= 2,
        "{z:?}"
    );
    // Danach geht es mit neuem Prozess weiter
    m.steuern("echo");
    let e = m.stt("", "audio/wav", &wav(16000, 1, 0.5, 0.5)).ende();
    assert_eq!(e["art"], "ergebnis");
    assert_eq!(m.starts(), 2);
}

#[cfg(unix)]
#[test]
fn leerlauf_beendet_whisper_server() {
    let m = Modul::start(Start {
        extra: &["--leerlauf", "1"],
        ..Default::default()
    });
    let e = m.stt("", "audio/wav", &wav(16000, 1, 0.5, 0.5)).ende();
    assert_eq!(e["art"], "ergebnis");
    let pid: u32 = std::fs::read_to_string(m.dir.path().join("log"))
        .unwrap()
        .lines()
        .last()
        .unwrap()
        .split(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    assert!(lebt(pid));
    assert!(
        warte(10, || m.get("/health").json()["whisper"]["laeuft"] == false),
        "{}",
        m.stderr.lock().unwrap()
    );
    assert!(warte(5, || !lebt(pid)), "whisper-server läuft noch");
}

#[test]
fn lastgrenze_503() {
    let m = Modul::start(Start::default());
    m.steuern("langsam");
    let port = m.port;
    let host = m.host();
    let w = wav(16000, 1, 0.5, 0.5);
    let fäden: Vec<_> = (0..3)
        .map(|_| {
            let (host, w) = (host.clone(), w.clone());
            std::thread::spawn(move || {
                request(
                    port,
                    "POST",
                    "/api/stt",
                    &host,
                    &[("Content-Type", "audio/wav"), (KOPF, "1")],
                    &w,
                )
            })
        })
        .collect();
    std::thread::sleep(Duration::from_millis(500));
    let r = m.stt("", "audio/wav", &w);
    assert_eq!(r.status, 503);
    assert_eq!(r.header("retry-after"), Some("3"));
    assert_eq!(r.json()["schluessel"], "fehler-belegt");
    for f in fäden {
        assert_eq!(f.join().unwrap().ende()["art"], "ergebnis");
    }
    // danach wieder frei
    m.steuern("echo");
    assert_eq!(m.stt("", "audio/wav", &w).ende()["art"], "ergebnis");
}

#[test]
fn schutzkoepfe() {
    let m = Modul::start(Start::default());
    let w = wav(16000, 1, 0.5, 0.5);
    let post = |path: &str, extra: &[(&str, &str)], body: &[u8]| {
        request(m.port, "POST", path, &m.host(), extra, body).status
    };
    // ohne eigenen Kopf
    assert_eq!(post("/api/stt", &[("Content-Type", "audio/wav")], &w), 403);
    assert_eq!(
        post("/api/tts", &[("Content-Type", "application/json")], b"{}"),
        403
    );
    // falscher Inhaltstyp (Formular) und fremde Herkunft
    assert_eq!(
        post(
            "/api/stt",
            &[("Content-Type", "text/plain"), (KOPF, "1")],
            &w
        ),
        403
    );
    assert_eq!(
        post(
            "/api/stt",
            &[
                ("Content-Type", "audio/wav"),
                (KOPF, "1"),
                ("Origin", "http://evil.example")
            ],
            &w
        ),
        403
    );
    // fremder Host (DNS-Rebinding)
    let r = request(m.port, "GET", "/", "evil.example", &[], b"");
    assert_eq!(r.status, 403);
    let r = m.get("/");
    assert_eq!(r.status, 200);
    let csp = r.header("content-security-policy").unwrap();
    assert!(csp.contains("default-src 'none'") && csp.contains("media-src blob:"));
    assert_eq!(r.header("x-frame-options"), Some("DENY"));
    assert_eq!(m.starts(), 0);
}

#[test]
fn hinter_der_freigabe_mit_praefix() {
    let m = Modul::start(Start {
        extra: &["--base-path", "/sprache"],
        ..Default::default()
    });
    let freigabe = [
        ("Content-Type", "audio/wav"),
        (KOPF, "1"),
        ("Origin", "http://funkloch.local:8080"),
        ("X-Forwarded-Host", "funkloch.local:8080"),
        ("X-Forwarded-Proto", "http"),
    ];
    let w = wav(16000, 1, 0.5, 0.5);
    let r = request(
        m.port,
        "POST",
        "/sprache/api/stt?sprache=de",
        &m.host(),
        &freigabe,
        &w,
    );
    assert_eq!(r.status, 200);
    assert_eq!(r.ende()["art"], "ergebnis");
    // „groß“ nur am Rechner selbst
    let r = request(
        m.port,
        "POST",
        "/sprache/api/stt?modell=gross",
        &m.host(),
        &freigabe,
        &w,
    );
    assert_eq!(r.status, 403);
    assert_eq!(r.json()["schluessel"], "fehler-gross-nur-hier");
    // Vorlesen über die Freigabe
    let mut tts = freigabe;
    tts[0] = ("Content-Type", "application/json");
    let r = request(
        m.port,
        "POST",
        "/sprache/api/tts",
        &m.host(),
        &tts,
        br#"{"sprache":"de","text":"Hallo"}"#,
    );
    assert_eq!(r.status, 200);
    let seite = String::from_utf8(m.get("/sprache/").body).unwrap();
    assert!(seite.contains("<base href=\"/sprache/\">"));
}

#[test]
fn nichts_wird_gespeichert_und_ende_ist_sauber() {
    let mut m = Modul::start(Start::default());
    assert_eq!(
        m.tts(&json!({"sprache": "de", "text": "Hallo Welt."}))
            .status,
        200
    );
    assert_eq!(
        m.stt("", "audio/wav", &wav(16000, 1, 0.5, 0.5)).ende()["art"],
        "ergebnis"
    );
    let tmp = m.dir.path().join("tmp");
    let reste: Vec<_> = std::fs::read_dir(&tmp).unwrap().collect();
    assert!(reste.is_empty(), "temporäre Dateien: {reste:?}");
    assert!(!m.dir.path().join("daten").exists(), "Datenordner angelegt");
    #[cfg(unix)]
    let pid: u32 = std::fs::read_to_string(m.dir.path().join("log"))
        .unwrap()
        .lines()
        .last()
        .unwrap()
        .split(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    // Launcher schließt stdin → sauberes Ende, whisper-server endet mit
    drop(m.stdin.take());
    assert!(m.wait_exit().success());
    #[cfg(unix)]
    assert!(warte(5, || !lebt(pid)), "whisper-server läuft weiter");
}

#[cfg(unix)]
#[test]
fn harter_abbruch_nimmt_whisper_server_mit() {
    let mut m = Modul::start(Start::default());
    assert_eq!(
        m.stt("", "audio/wav", &wav(16000, 1, 0.5, 0.5)).ende()["art"],
        "ergebnis"
    );
    let pid: u32 = std::fs::read_to_string(m.dir.path().join("log"))
        .unwrap()
        .lines()
        .last()
        .unwrap()
        .split(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    m.child.kill().unwrap();
    let _ = m.child.wait();
    assert!(warte(5, || !lebt(pid)), "whisper-server verwaist");
}

#[test]
fn module_toml_passt() {
    let text = include_str!("../module.toml");
    let m = funkloch_core::manifest::ModuleManifest::parse(text).unwrap();
    assert_eq!(m.id, "funkloch-sprache");
    assert_eq!(m.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(m.executable, "funkloch-sprache");
    assert!(m.accepts_packs.is_empty());
    assert!(!m.needs_packs && !m.data_dir && !m.suche);
    let f = m.freigabe.expect("[freigabe]");
    assert_eq!(
        (f.pfad.as_str(), f.name.as_str(), f.schreibt),
        ("sprache", "Funkloch Sprache", false)
    );
    let cargo = include_str!("../Cargo.toml");
    assert!(cargo.contains(
        "[package.metadata.funkloch]\nmin_launcher = \"0.3.8\"\nneeds_packs = false\ndata_dir = false\n"
    ));
    assert!(cargo.contains(
        "[package.metadata.funkloch.freigabe]\npfad = \"sprache\"\nname = \"Funkloch Sprache\"\nschreibt = false"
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
