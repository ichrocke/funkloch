//! Schutz vor Überlastung durch einzelne Geräte: Zeitlimits je Phase, Plätze
//! je Quelladresse, durchgereichte Anfragekörper, strenger Rahmen.
//!
//! Jeder Test stellt nach, womit ein Gerät im Heimnetz die Freigabe vorher
//! lahmlegen oder ein Modul täuschen konnte. Zeitlimits und Grenzen werden über
//! `FUNKLOCH_FREIGABE_GRENZEN` klein gestellt, damit die Tests schnell sind;
//! `auch_lokal=1` wendet die Grenzen je Gerät auch auf Loopback an (die Tests
//! kommen alle von 127.0.0.1, das sonst ausgenommen ist).

mod common;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use common::*;

const GRENZEN: &str = "FUNKLOCH_FREIGABE_GRENZEN";

fn start(d: &TestDienst, grenzen: &str, extra: &[&str]) -> Freigabe {
    let dienst = d.arg("t");
    let mut args = vec!["--dienst", dienst.as_str()];
    args.extend_from_slice(extra);
    Freigabe::start_env(
        &["--bind", "127.0.0.1", "--port", "0"],
        &args,
        &[(GRENZEN, grenzen)],
    )
}

/// Liest, bis die Gegenseite schließt oder `zeit` um ist. `true`: geschlossen.
fn bis_ende(s: &mut TcpStream, zeit: Duration) -> (Vec<u8>, bool) {
    let start = Instant::now();
    let mut raw = Vec::new();
    let mut buf = [0u8; 64 * 1024];
    s.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
    while start.elapsed() < zeit {
        match s.read(&mut buf) {
            Ok(0) => return (raw, true),
            Ok(n) => raw.extend_from_slice(&buf[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            // Zurückgesetzt: auch ein Ende.
            Err(_) => return (raw, true),
        }
    }
    (raw, false)
}

fn status(raw: &[u8]) -> u16 {
    String::from_utf8_lossy(&raw[..raw.len().min(12)])
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

fn kopf_wert(v: &serde_json::Value, name: &str) -> Option<String> {
    v["kopf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p[0].as_str().unwrap().eq_ignore_ascii_case(name))
        .map(|p| p[1].as_str().unwrap().to_string())
}

// ---------------------------------------------------------------------------
// Zeitlimits

/// Ein Gerät fordert eine große Antwort an und liest nicht. Vorher hielt das
/// einen Platz (und die Verbindung zum Modul), bis TCP aufgab – beliebig lange.
/// Jetzt endet die Verbindung, wenn eine Zeit lang kein Byte abfließt.
#[test]
fn stockender_empfaenger_wird_getrennt() {
    let d = TestDienst::start();
    let f = start(&d, "schreiben_ms=300", &[]);
    let mut s = f.verbinden();
    senden(&mut s, "GET", "/t/gross", f.port, &[], b"");
    // Nicht lesen: Die Puffer laufen voll, dann fließt nichts mehr.
    std::thread::sleep(Duration::from_millis(1500));
    let (raw, zu) = bis_ende(&mut s, Duration::from_secs(10));
    assert!(zu, "Verbindung blieb offen");
    assert!(
        (raw.len() as u64) < GROSS,
        "ganze Antwort kam an ({} Byte): Der Platz war die ganze Zeit belegt",
        raw.len()
    );
    // Wer liest, bekommt weiterhin alles – auch wenn es länger dauert als das Limit.
    let mut s = f.verbinden();
    senden(&mut s, "GET", "/t/gross", f.port, &[], b"");
    let mut gelesen = 0u64;
    let mut buf = vec![0u8; 256 * 1024];
    let mut kopf_ende = None;
    let mut anfang = Vec::new();
    loop {
        let n = s.read(&mut buf).unwrap();
        if n == 0 {
            break;
        }
        if kopf_ende.is_none() {
            anfang.extend_from_slice(&buf[..n]);
            kopf_ende = anfang.windows(4).position(|w| w == b"\r\n\r\n");
        }
        gelesen += n as u64;
        // Langsamer Leser: kurze Pausen weit unter dem Limit.
        if gelesen % (4 * 1024 * 1024) < n as u64 {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    assert_eq!(gelesen - (kopf_ende.unwrap() as u64 + 4), GROSS);
}

/// Dasselbe für Dateien aus dem freigegebenen Ordner.
#[test]
fn stockender_empfaenger_einer_datei_wird_getrennt() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("gross.bin"), muster(0, GROSS)).unwrap();
    let ordner = dir.path().to_str().unwrap();
    let f = Freigabe::start_env(
        &["--bind", "127.0.0.1", "--port", "0"],
        &["--ordner", ordner],
        &[(GRENZEN, "schreiben_ms=300")],
    );
    let mut s = f.verbinden();
    senden(&mut s, "GET", "/dateien/gross.bin", f.port, &[], b"");
    std::thread::sleep(Duration::from_millis(1500));
    let (raw, zu) = bis_ende(&mut s, Duration::from_secs(10));
    assert!(zu, "Verbindung blieb offen");
    assert!((raw.len() as u64) < GROSS, "ganze Datei kam an");
    let r = f.get("/dateien/gross.bin");
    assert_eq!((r.status, r.body.len() as u64), (200, GROSS));
}

/// Kopfzeilen, die nicht fertig werden (Slowloris), und Verbindungen, über die
/// gar nichts kommt: vorher unbegrenzt offen.
#[test]
fn langsame_kopfzeilen_und_stille_verbindungen() {
    let d = TestDienst::start();
    let f = start(&d, "kopf_ms=300,ruhe_ms=400", &[]);
    // Halbe Anfrage, dann tröpfeln: nach dem Limit 408 und Schluss.
    let mut s = f.verbinden();
    s.write_all(b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\n")
        .unwrap();
    let mut tropf = s.try_clone().unwrap();
    std::thread::spawn(move || {
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(100));
            if tropf.write_all(b"X-A: 1\r\n").is_err() {
                break;
            }
        }
    });
    let t = Instant::now();
    let (raw, zu) = bis_ende(&mut s, Duration::from_secs(3));
    assert!(zu, "Verbindung blieb offen");
    assert_eq!(status(&raw), 408, "{}", String::from_utf8_lossy(&raw));
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    // Gar nichts gesendet: still geschlossen (kein 408 an Vorab-Verbindungen).
    let mut s = f.verbinden();
    let (raw, zu) = bis_ende(&mut s, Duration::from_secs(3));
    assert!(zu && raw.is_empty(), "{}", String::from_utf8_lossy(&raw));
    // Eine normale Anfrage auf einer wartenden Verbindung geht weiter.
    let mut s = f.verbinden();
    std::thread::sleep(Duration::from_millis(150));
    senden(&mut s, "GET", "/health", f.port, &[], b"");
    let (raw, _) = bis_ende(&mut s, Duration::from_secs(3));
    assert_eq!(status(&raw), 200);
}

/// Ein Körper, der nicht weiterkommt: vorher hielt das den Platz unbegrenzt.
/// Klein (wird ganz gelesen): Das Modul sieht nichts. Groß (wird
/// durchgereicht): Das Modul sieht eine erkennbar unvollständige Anfrage.
#[test]
fn stockender_koerper() {
    let d = TestDienst::start();
    let f = start(&d, "koerper_ms=300,puffer=1000", &[]);
    for (ziel, laenge, gesendet) in [("/t/klein", 500, 100), ("/t/gross-k", 100_000, 5000)] {
        let mut s = f.verbinden();
        s.write_all(
            format!("POST {ziel} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {laenge}\r\n\r\n")
                .as_bytes(),
        )
        .unwrap();
        s.write_all(&vec![b'x'; gesendet]).unwrap();
        let t = Instant::now();
        let (raw, zu) = bis_ende(&mut s, Duration::from_secs(3));
        assert!(zu, "{ziel}: Verbindung blieb offen");
        assert_eq!(status(&raw), 408, "{ziel}");
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    }
    std::thread::sleep(Duration::from_millis(100));
    assert!(d.gesehen("/klein").is_empty(), "{:?}", d.gesehen(""));
    assert_eq!(d.gesehen("/gross-k"), ["POST /gross-k unvollständig"]);
}

/// Antwortet das Modul nicht rechtzeitig, gibt es 504 statt eines belegten Platzes.
#[test]
fn modul_antwortet_nicht_rechtzeitig() {
    let d = TestDienst::start();
    let f = start(&d, "modul_kopf_ms=150", &[]);
    let t = Instant::now();
    let r = f.get("/t/langsam");
    assert_eq!(r.status, 504, "{}", r.text());
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
}

/// Ein Ereignisstrom mit Pausen, die länger sind als das Schreib-Limit, läuft
/// weiter: Das Limit gilt dem Abfluss zur Gegenstelle, nicht der Stille des Moduls.
#[test]
fn ereignisstrom_ueberlebt_pausen() {
    let d = TestDienst::start();
    let f = start(
        &d,
        "schreiben_ms=200,koerper_ms=200,ruhe_ms=200,kopf_ms=200",
        &[],
    );
    let mut s = f.verbinden();
    senden(&mut s, "GET", "/t/sse", f.port, &[], b"");
    let (raw, zu) = bis_ende(&mut s, Duration::from_millis(900));
    assert!(!zu, "Strom wurde getrennt");
    assert!(String::from_utf8_lossy(&raw).contains("data: eins"));
    d.weiter.store(true, Ordering::SeqCst);
    let (raw, zu) = bis_ende(&mut s, Duration::from_secs(5));
    assert!(zu && String::from_utf8_lossy(&raw).contains("data: zwei"));
}

// ---------------------------------------------------------------------------
// Grenzen je Gerät

/// Ein Gerät kann nicht beliebig viele Verbindungen offen halten: Darüber gibt
/// es sofort 429 mit `Retry-After`. Vorher: unbegrenzt.
#[test]
fn verbindungen_je_geraet_begrenzt() {
    let d = TestDienst::start();
    let f = start(&d, "auch_lokal=1,verbindungen_je_ip=4", &[]);
    let mut offen: Vec<TcpStream> = (0..4).map(|_| f.verbinden()).collect();
    std::thread::sleep(Duration::from_millis(100));
    let mut s = f.verbinden();
    senden(&mut s, "GET", "/health", f.port, &[], b"");
    let (raw, zu) = bis_ende(&mut s, Duration::from_secs(3));
    let text = String::from_utf8_lossy(&raw).into_owned();
    assert!(zu, "abgewiesene Verbindung blieb offen");
    assert_eq!(status(&raw), 429, "{text}");
    assert!(text.contains("Retry-After: 2"), "{text}");
    // Die offenen Verbindungen selbst funktionieren.
    senden(
        &mut offen[0],
        "GET",
        "/health",
        f.port,
        &[("Connection", "keep-alive")],
        b"",
    );
    let (raw, _) = bis_ende(&mut offen[0], Duration::from_millis(300));
    assert_eq!(status(&raw), 200);
    // Wird eine frei, geht wieder eine neue.
    offen.pop();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(f.get("/health").status, 200);
}

/// Ohne `auch_lokal` ist der eigene Rechner von den Grenzen je Gerät ausgenommen.
#[test]
fn eigener_rechner_ist_ausgenommen() {
    let d = TestDienst::start();
    let f = start(&d, "verbindungen_je_ip=4,anfragen_je_ip=2", &[]);
    let offen: Vec<TcpStream> = (0..20).map(|_| f.verbinden()).collect();
    let haengend: Vec<TcpStream> = (0..5)
        .map(|_| {
            let mut s = f.verbinden();
            senden(&mut s, "GET", "/t/halb", f.port, &[], b"");
            s
        })
        .collect();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(f.get("/t/range").status, 200);
    d.weiter.store(true, Ordering::SeqCst);
    drop((offen, haengend));
}

/// Ein Gerät kann nicht alle Plätze für weitergereichte Anfragen belegen:
/// Darüber gibt es sofort 429 statt eines weiteren belegten Platzes; eigene
/// Seiten der Freigabe gehen weiter. Vorher: bis alle 256 Plätze voll waren.
#[test]
fn anfragen_je_geraet_begrenzt() {
    let d = TestDienst::start();
    let f = start(&d, "auch_lokal=1,anfragen_je_ip=3", &[]);
    // Drei Antworten, die hängen (das Modul liefert erst nach Freigabe weiter).
    let mut haengend: Vec<TcpStream> = (0..3)
        .map(|_| {
            let mut s = f.verbinden();
            senden(&mut s, "GET", "/t/strom", f.port, &[], b"");
            s
        })
        .collect();
    std::thread::sleep(Duration::from_millis(200));
    let t = Instant::now();
    let r = f.get("/t/range");
    assert_eq!(r.status, 429, "{}", r.text());
    assert_eq!(r.header("Retry-After"), Some("2"));
    assert!(r.text().contains("zu viele Anfragen"), "{}", r.text());
    assert!(t.elapsed() < Duration::from_secs(1));
    assert_eq!(f.get("/health").status, 200);
    assert_eq!(f.get("/").status, 200);
    // Gibt das Gerät einen Platz frei, geht es weiter.
    d.weiter.store(true, Ordering::SeqCst);
    for s in &mut haengend {
        let (raw, zu) = bis_ende(s, Duration::from_secs(5));
        assert!(zu && status(&raw) == 200);
    }
    assert_eq!(f.get("/t/range").status, 200);
}

/// Die Gesamtgrenze bleibt: Darüber 503.
#[test]
fn gesamtgrenze_bleibt() {
    let d = TestDienst::start();
    let f = start(&d, "auch_lokal=1,anfragen=2,reserve=0", &[]);
    let haengend: Vec<TcpStream> = (0..2)
        .map(|_| {
            let mut s = f.verbinden();
            senden(&mut s, "GET", "/t/strom", f.port, &[], b"");
            s
        })
        .collect();
    std::thread::sleep(Duration::from_millis(200));
    let r = f.get("/t/range");
    assert_eq!(r.status, 503, "{}", r.text());
    assert_eq!(r.header("Retry-After"), Some("2"));
    d.weiter.store(true, Ordering::SeqCst);
    drop(haengend);
}

// ---------------------------------------------------------------------------
// Anfragekörper

/// Große Körper werden durchgereicht statt ganz in den Speicher gelesen – auch
/// über die früheren 16 MiB hinaus (vorher 413). Das Modul bekommt sie in
/// eigenen Chunks der Freigabe; kleine wie bisher mit Längenangabe.
#[test]
fn grosser_koerper_wird_durchgereicht() {
    let d = TestDienst::start();
    let f = start(&d, "", &[]);
    let gross = muster(0, 20 * 1024 * 1024);
    let summe: u64 = gross.iter().map(|&b| u64::from(b)).sum();
    let r = f.anfrage("POST", "/t/zaehlen", &[], &gross);
    assert_eq!(r.status, 200, "{}", r.text());
    let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(v["laenge"], gross.len());
    assert_eq!(v["summe"], summe);
    assert_eq!(
        kopf_wert(&v, "Transfer-Encoding").as_deref(),
        Some("chunked")
    );
    assert_eq!(kopf_wert(&v, "Content-Length"), None);
    // Klein: wie bisher.
    let r = f.anfrage("POST", "/t/zaehlen", &[], b"a=1&b=2");
    let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(kopf_wert(&v, "Content-Length").as_deref(), Some("7"));
    assert_eq!(kopf_wert(&v, "Transfer-Encoding"), None);
    assert_eq!(v["laenge"], 7);
}

/// Die Obergrenze ist einstellbar und greift früh: bei zu großer Längenangabe,
/// ohne den Körper zu lesen; bei Chunks, sobald sie überschritten ist.
#[test]
fn obergrenze_fuer_koerper() {
    let d = TestDienst::start();
    let f = start(&d, "puffer=1000", &["--max-anfrage-mb", "1"]);
    // Längenangabe zu groß: Antwort kommt, ohne dass der Körper gesendet wurde.
    let mut s = f.verbinden();
    s.write_all(b"POST /t/a HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 1048577\r\n\r\n")
        .unwrap();
    let (raw, zu) = bis_ende(&mut s, Duration::from_secs(5));
    assert!(zu);
    assert_eq!(status(&raw), 413);
    assert!(String::from_utf8_lossy(&raw).contains("zu groß"));
    // Genau an der Grenze geht es.
    let r = f.anfrage("POST", "/t/zaehlen", &[], &vec![b'x'; 1024 * 1024]);
    assert_eq!(r.status, 200);
    // Chunks ohne Längenangabe, zusammen zu groß.
    let mut s = f.verbinden();
    s.write_all(b"POST /t/b HTTP/1.1\r\nHost: 127.0.0.1\r\nTransfer-Encoding: chunked\r\n\r\n")
        .unwrap();
    let teil = vec![b'y'; 300_000];
    for _ in 0..4 {
        if s.write_all(format!("{:x}\r\n", teil.len()).as_bytes())
            .and_then(|()| s.write_all(&teil))
            .and_then(|()| s.write_all(b"\r\n"))
            .is_err()
        {
            break;
        }
    }
    let _ = s.write_all(b"0\r\n\r\n");
    let (raw, zu) = bis_ende(&mut s, Duration::from_secs(5));
    assert!(zu);
    assert_eq!(status(&raw), 413, "{}", String::from_utf8_lossy(&raw));
    std::thread::sleep(Duration::from_millis(100));
    assert!(d.gesehen("/a").is_empty());
    assert_eq!(d.gesehen("/b"), ["POST /b unvollständig"]);
    let aus = std::process::Command::new(exe())
        .args(["--max-anfrage-mb", "0"])
        .output()
        .unwrap();
    assert_eq!(aus.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&aus.stderr).contains("--max-anfrage-mb"));
}

/// Antwortet das Modul, ohne den durchgereichten Körper zu lesen (Datei zu
/// groß), kommt seine Antwort beim Browser an – kein 502.
#[test]
fn fruehe_antwort_des_moduls_kommt_an() {
    let d = TestDienst::start();
    let f = start(&d, "", &[]);
    let mut s = f.verbinden();
    let gross = vec![b'x'; 3 * 1024 * 1024];
    s.write_all(
        format!(
            "POST /t/frueh HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
            gross.len()
        )
        .as_bytes(),
    )
    .unwrap();
    // Das Senden darf scheitern: Die Antwort ist dann schon unterwegs.
    let _ = s.write_all(&gross);
    let (raw, zu) = bis_ende(&mut s, Duration::from_secs(5));
    assert!(zu);
    assert_eq!(status(&raw), 413, "{}", String::from_utf8_lossy(&raw));
    assert!(raw.ends_with(b"nee"));
    assert_eq!(d.gesehen("/frueh"), ["POST /frueh früh"]);
}

/// Körper in Chunks vom Browser: Die Freigabe liest sie selbst und rahmt neu.
#[test]
fn koerper_in_chunks() {
    let d = TestDienst::start();
    let f = start(&d, "puffer=1000", &[]);
    for (teile, gross) in [
        (vec!["hallo ", "welt"], false),
        (vec!["0123456789"; 300], true),
    ] {
        let mut s = f.verbinden();
        s.write_all(
            b"POST /t/echo HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nTransfer-Encoding: chunked\r\n\r\n",
        )
        .unwrap();
        for t in &teile {
            s.write_all(format!("{:x}\r\n{t}\r\n", t.len()).as_bytes())
                .unwrap();
        }
        s.write_all(b"0\r\n\r\n").unwrap();
        let (raw, zu) = bis_ende(&mut s, Duration::from_secs(5));
        assert!(zu);
        let r = Resp::parse(&raw, false);
        assert_eq!(r.status, 200, "{}", r.text());
        let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
        assert_eq!(v["inhalt"], teile.concat());
        // Klein: mit Längenangabe; groß: in eigenen Chunks.
        assert_eq!(kopf_wert(&v, "Content-Length").is_some(), !gross);
        assert_eq!(kopf_wert(&v, "Transfer-Encoding").is_some(), gross);
    }
}

/// Bricht die Gegenstelle mitten im Körper ab, kommt beim Modul keine Anfrage
/// an, die vollständig aussieht.
#[test]
fn abbruch_mitten_im_koerper() {
    let d = TestDienst::start();
    let f = start(&d, "puffer=1000", &[]);
    for (ziel, laenge, gesendet) in [("/t/ab-klein", 800, 300), ("/t/ab-gross", 50_000, 20_000)] {
        let mut s = f.verbinden();
        s.write_all(
            format!("POST {ziel} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {laenge}\r\n\r\n")
                .as_bytes(),
        )
        .unwrap();
        s.write_all(&vec![b'x'; gesendet]).unwrap();
        s.shutdown(std::net::Shutdown::Write).unwrap();
        let (raw, zu) = bis_ende(&mut s, Duration::from_secs(5));
        assert!(zu);
        assert_eq!(status(&raw), 400, "{ziel}");
    }
    std::thread::sleep(Duration::from_millis(100));
    assert!(d.gesehen("/ab-klein").is_empty());
    assert_eq!(d.gesehen("/ab-gross"), ["POST /ab-gross unvollständig"]);
    assert_eq!(f.get("/t/range").status, 200);
}

/// `Expect: 100-continue`: Die Zwischenantwort kommt erst, wenn feststeht, dass
/// der Körper gebraucht wird – nicht vor der Anmeldeseite. Vorher wurde auch
/// von nicht angemeldeten Geräten bis zu 1 MiB Körper angefordert und gelesen.
#[test]
fn expect_100_continue() {
    let d = TestDienst::start();
    let f = start(&d, "", &[]);
    let mut s = f.verbinden();
    s.write_all(
        b"POST /t/echo HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nExpect: 100-continue\r\nContent-Length: 5\r\n\r\n",
    )
    .unwrap();
    let mut b = [0u8; 25];
    s.read_exact(&mut b).unwrap();
    assert_eq!(&b, b"HTTP/1.1 100 Continue\r\n\r\n");
    s.write_all(b"hallo").unwrap();
    let (raw, _) = bis_ende(&mut s, Duration::from_secs(5));
    let r = Resp::parse(&raw, false);
    let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(v["inhalt"], "hallo");
    assert_eq!(kopf_wert(&v, "Expect"), None);

    // Mit Zugangscode, nicht angemeldet: sofort 401, kein „Continue“.
    let dienst = d.arg("t");
    let f = Freigabe::start(&[
        "--dienst",
        &dienst,
        "--code",
        "geheim 1",
        "--code-auch-lokal",
    ]);
    let mut s = f.verbinden();
    s.write_all(
        b"POST /t/echo HTTP/1.1\r\nHost: 127.0.0.1\r\nExpect: 100-continue\r\nContent-Length: 500000\r\n\r\n",
    )
    .unwrap();
    let (raw, zu) = bis_ende(&mut s, Duration::from_secs(5));
    assert!(zu, "Verbindung blieb offen");
    assert_eq!(status(&raw), 401, "{}", String::from_utf8_lossy(&raw));
    assert!(
        d.gesehen("/echo").len() == 1,
        "nur die erste Anfrage kam an"
    );
}

/// Die Zugangsprüfung greift, bevor der Körper gelesen wird: Ein nicht
/// angemeldetes Gerät bekommt die Antwort sofort, auch wenn es den Körper
/// nie schickt, und beim Modul kommt nichts an.
#[test]
fn zugangspruefung_vor_dem_koerper() {
    let d = TestDienst::start();
    let dienst = d.arg("t");
    let f = Freigabe::start(&[
        "--dienst",
        &dienst,
        "--code",
        "geheim 1",
        "--code-auch-lokal",
    ]);
    let mut s = f.verbinden();
    s.write_all(b"POST /t/x HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 200000000\r\n\r\n")
        .unwrap();
    s.write_all(&vec![b'x'; 100_000]).unwrap();
    let t = Instant::now();
    let (raw, zu) = bis_ende(&mut s, Duration::from_secs(8));
    assert!(zu, "Verbindung blieb offen");
    assert_eq!(status(&raw), 401);
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
    assert!(d.gesehen("/x").is_empty());
}

// ---------------------------------------------------------------------------
// Rahmen und Kopfzeilen

/// Mehrdeutig gerahmte Anfragen werden abgelehnt, und das Modul sieht je
/// Anfrage genau eine – mit dem Rahmen der Freigabe, nie dem des Browsers.
#[test]
fn mehrdeutiger_rahmen_wird_abgelehnt() {
    let d = TestDienst::start();
    let f = start(&d, "", &[]);
    for kopf in [
        "Content-Length: 5\r\nTransfer-Encoding: chunked",
        "Transfer-Encoding: chunked\r\nContent-Length: 5",
        "Content-Length: 5\r\nContent-Length: 6",
        "Content-Length: 5, 5",
        "Content-Length: abc",
        "Transfer-Encoding: gzip, chunked",
        "Transfer-Encoding : chunked",
        "X-A: 1\r\n Transfer-Encoding: chunked",
    ] {
        let mut s = f.verbinden();
        s.write_all(
            format!("POST /t/schmuggel HTTP/1.1\r\nHost: 127.0.0.1\r\n{kopf}\r\n\r\n0\r\n\r\nGET /t/zweite HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
                .as_bytes(),
        )
        .unwrap();
        let (raw, zu) = bis_ende(&mut s, Duration::from_secs(5));
        assert!(zu, "{kopf}");
        let st = status(&raw);
        assert!(st == 400 || st == 501, "{kopf}: {st}");
        // Genau eine Antwort, dann Schluss: Der Rest wird nicht als Anfrage gelesen.
        assert_eq!(
            String::from_utf8_lossy(&raw).matches("HTTP/1.1 ").count(),
            1,
            "{kopf}"
        );
    }
    std::thread::sleep(Duration::from_millis(100));
    assert!(d.gesehen("").is_empty(), "{:?}", d.gesehen(""));
    // Ein Körper, der wie eine zweite Anfrage aussieht, bleibt Körper.
    let innen = b"GET /zweite HTTP/1.1\r\nHost: x\r\n\r\n";
    let r = f.anfrage("POST", "/t/echo", &[], innen);
    assert_eq!(r.status, 200);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(d.gesehen("").len(), 1, "{:?}", d.gesehen(""));
}

/// Angaben zur Herkunft, die sonst nur ein Proxy setzt, kommen vom Browser
/// nicht beim Modul an (vorher wurde `X-Real-IP` durchgereicht).
#[test]
fn herkunftskoepfe_vom_browser_werden_verworfen() {
    let d = TestDienst::start();
    let f = start(&d, "", &[]);
    let falsch = [
        ("X-Real-IP", "127.0.0.1"),
        ("X-Forwarded-For", "127.0.0.1"),
        ("X-Forwarded-Host", "localhost"),
        ("X-Forwarded-Proto", "https"),
        ("X-Forwarded-Irgendwas", "1"),
        ("Forwarded", "for=127.0.0.1"),
        ("X-Client-IP", "127.0.0.1"),
        ("True-Client-IP", "127.0.0.1"),
        ("X-Original-Host", "localhost"),
        ("X-Funkloch-Nur-Lesen", "0"),
    ];
    let mut alle = falsch.to_vec();
    alle.push(("X-Funkloch-KI", "1"));
    let r = f.anfrage("GET", "/t/echo", &alle, b"");
    assert_eq!(r.status, 200);
    let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    for (name, wert) in falsch {
        let an = kopf_wert(&v, name);
        assert_ne!(an.as_deref(), Some(wert), "{name} kam durch");
    }
    // Die eigenen Angaben der Freigabe stehen drin.
    assert_eq!(
        kopf_wert(&v, "X-Forwarded-Host"),
        Some(format!("127.0.0.1:{}", f.port))
    );
    assert_eq!(kopf_wert(&v, "X-Forwarded-Proto").as_deref(), Some("http"));
    assert_eq!(kopf_wert(&v, "X-Real-IP"), None);
    // Köpfe der Module selbst bleiben (die KI verlangt diesen bei jeder Änderung).
    assert_eq!(kopf_wert(&v, "X-Funkloch-KI").as_deref(), Some("1"));
    assert_eq!(kopf_wert(&v, "X-Funkloch-Nur-Lesen"), None);
}

/// Mehrere Anfragen mit Körper über eine Verbindung (Keep-Alive).
#[test]
fn keep_alive_mit_koerper() {
    let d = TestDienst::start();
    let f = start(&d, "puffer=1000", &[]);
    let mut s = f.verbinden();
    for (i, n) in [10usize, 5000, 0, 700].into_iter().enumerate() {
        let inhalt = vec![b'a' + i as u8; n];
        senden(
            &mut s,
            "POST",
            &format!("/t/zaehlen?i={i}"),
            f.port,
            &[("Connection", "keep-alive")],
            &inhalt,
        );
        let (raw, zu) = bis_ende(&mut s, Duration::from_millis(400));
        assert!(!zu, "Verbindung wurde geschlossen ({i})");
        let r = Resp::parse(&raw, false);
        assert_eq!(r.status, 200);
        let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
        assert_eq!(v["laenge"], n, "{i}");
    }
}
