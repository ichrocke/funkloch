//! Hilfen für die Ende-zu-Ende-Tests: das echte Programm starten, kleine
//! Test-Dienste auf Loopback, ein roher HTTP-Client.

#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const EXE: &str = env!("CARGO_BIN_EXE_funkloch-freigabe");

/// Das Programm, das die Tests starten. Mit `FUNKLOCH_FREIGABE_EXE` lässt sich
/// ein anderer Stand prüfen (z. B. ein älteres Programm, um zu zeigen, dass ein
/// Test den Fehler dort findet).
pub fn exe() -> String {
    std::env::var("FUNKLOCH_FREIGABE_EXE").unwrap_or_else(|_| EXE.to_string())
}

/// Das laufende Programm.
pub struct Freigabe {
    pub child: Child,
    pub stdin: Option<ChildStdin>,
    pub port: u16,
    pub ready: serde_json::Value,
}

impl Freigabe {
    /// Startet auf 127.0.0.1 mit freiem Port und den angegebenen Argumenten.
    pub fn start(args: &[&str]) -> Self {
        Self::start_mit(&["--bind", "127.0.0.1", "--port", "0"], args)
    }

    pub fn start_mit(basis: &[&str], args: &[&str]) -> Self {
        Self::start_env(basis, args, &[])
    }

    /// Wie `start_mit`, mit zusätzlichen Umgebungsvariablen.
    pub fn start_env(basis: &[&str], args: &[&str], env: &[(&str, &str)]) -> Self {
        Self::start_befehl(Command::new(exe()), basis, args, env)
    }

    /// Wie `start_env`, aber mit vorbereitetem Aufruf (z. B. über `sh` mit
    /// kleiner Grenze für offene Dateien).
    pub fn start_befehl(
        mut befehl: Command,
        basis: &[&str],
        args: &[&str],
        env: &[(&str, &str)],
    ) -> Self {
        let mut child = befehl
            .args(basis)
            .args(args)
            .env_remove("FUNKLOCH_FREIGABE_CODE")
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(if std::env::var_os("FREIGABE_LOG").is_some() {
                Stdio::inherit()
            } else {
                Stdio::null()
            })
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        let ready: serde_json::Value =
            serde_json::from_str(line.trim()).expect("ready-Zeile ist JSON");
        assert_eq!(ready["event"], "ready");
        let url = ready["url"].as_str().unwrap();
        let port: u16 = url
            .rsplit(':')
            .next()
            .unwrap()
            .trim_end_matches('/')
            .parse()
            .unwrap();
        // Rest von stdout leeren, damit nichts blockiert.
        std::thread::spawn(move || {
            let mut rest = Vec::new();
            let _ = stdout.read_to_end(&mut rest);
            assert!(rest.is_empty(), "nur eine Zeile auf stdout");
        });
        Freigabe {
            child,
            stdin,
            port,
            ready,
        }
    }

    pub fn get(&self, pfad: &str) -> Resp {
        self.anfrage("GET", pfad, &[], b"")
    }

    pub fn anfrage(&self, methode: &str, pfad: &str, kopf: &[(&str, &str)], inhalt: &[u8]) -> Resp {
        let mut s = self.verbinden();
        senden(&mut s, methode, pfad, self.port, kopf, inhalt);
        let mut raw = Vec::new();
        s.read_to_end(&mut raw).unwrap();
        Resp::parse(&raw, methode == "HEAD")
    }

    pub fn verbinden(&self) -> TcpStream {
        let s = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
        s
    }
}

impl Drop for Freigabe {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Schreibt eine Anfrage (mit `Connection: close`, sofern nicht angegeben).
pub fn senden(
    s: &mut TcpStream,
    methode: &str,
    pfad: &str,
    port: u16,
    kopf: &[(&str, &str)],
    inhalt: &[u8],
) {
    let mut req = format!("{methode} {pfad} HTTP/1.1\r\n");
    if !kopf.iter().any(|(k, _)| k.eq_ignore_ascii_case("host")) {
        req.push_str(&format!("Host: 127.0.0.1:{port}\r\n"));
    }
    if !kopf
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("connection"))
    {
        req.push_str("Connection: close\r\n");
    }
    for (k, v) in kopf {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    if !inhalt.is_empty() {
        req.push_str(&format!("Content-Length: {}\r\n", inhalt.len()));
    }
    req.push_str("\r\n");
    s.write_all(req.as_bytes()).unwrap();
    s.write_all(inhalt).unwrap();
}

#[derive(Debug)]
pub struct Resp {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Resp {
    pub fn parse(raw: &[u8], head: bool) -> Self {
        let end = raw
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("Kopf vollständig");
        let kopf = String::from_utf8_lossy(&raw[..end]).into_owned();
        let mut lines = kopf.lines();
        let status = lines
            .next()
            .unwrap()
            .split(' ')
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        let headers: Vec<(String, String)> = lines
            .map(|l| {
                let (k, v) = l.split_once(':').unwrap();
                (k.trim().to_string(), v.trim().to_string())
            })
            .collect();
        let rest = &raw[end + 4..];
        let chunked = headers.iter().any(|(k, v)| {
            k.eq_ignore_ascii_case("transfer-encoding") && v.eq_ignore_ascii_case("chunked")
        });
        let body = if head {
            Vec::new()
        } else if chunked {
            dechunk(rest)
        } else {
            rest.to_vec()
        };
        Resp {
            status,
            headers,
            body,
        }
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

pub fn dechunk(mut b: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let pos = b.windows(2).position(|w| w == b"\r\n").expect("Chunk-Kopf");
        let n = usize::from_str_radix(std::str::from_utf8(&b[..pos]).unwrap().trim(), 16).unwrap();
        b = &b[pos + 2..];
        if n == 0 {
            return out;
        }
        out.extend_from_slice(&b[..n]);
        assert_eq!(&b[n..n + 2], b"\r\n");
        b = &b[n + 2..];
    }
}

/// Testmuster: Byte `i` hat den Wert `i % 251`.
pub fn muster(von: u64, bis: u64) -> Vec<u8> {
    (von..bis).map(|i| (i % 251) as u8).collect()
}

/// Eine Anfrage, wie der Test-Dienst sie sieht.
#[derive(Debug, Clone)]
pub struct Gesehen {
    pub methode: String,
    pub ziel: String,
    pub kopf: Vec<(String, String)>,
    pub inhalt: Vec<u8>,
}

impl Gesehen {
    pub fn wert(&self, name: &str) -> Option<&str> {
        self.kopf
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Ein kleiner HTTP-Dienst auf Loopback, der verschiedene Fälle nachstellt.
pub struct TestDienst {
    pub port: u16,
    /// Gibt die angehaltenen Antworten (`/halb`, `/sse`) frei.
    pub weiter: Arc<AtomicBool>,
    /// Was der Dienst an Anfragen gesehen hat: `"<Methode> <Ziel> vollständig <n>"`
    /// oder `"<Methode> <Ziel> unvollständig"` (Körper brach ab).
    pub protokoll: Arc<Mutex<Vec<String>>>,
}

pub const GROSS: u64 = 24 * 1024 * 1024;
pub const RANGE_LEN: u64 = 100_000;

impl TestDienst {
    pub fn start() -> Self {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let weiter = Arc::new(AtomicBool::new(false));
        let w = Arc::clone(&weiter);
        let protokoll = Arc::new(Mutex::new(Vec::new()));
        let p = Arc::clone(&protokoll);
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let w = Arc::clone(&w);
                let p = Arc::clone(&p);
                std::thread::spawn(move || {
                    let rest = s.try_clone();
                    let _ = bedienen(s, port, &w, &p);
                    if let Ok(s) = rest {
                        sauber_schliessen(s);
                    }
                });
            }
        });
        TestDienst {
            port,
            weiter,
            protokoll,
        }
    }

    /// Einträge des Protokolls, die `teil` enthalten.
    pub fn gesehen(&self, teil: &str) -> Vec<String> {
        let p = self.protokoll.lock().unwrap();
        p.iter().filter(|e| e.contains(teil)).cloned().collect()
    }

    pub fn arg(&self, pfad: &str) -> String {
        format!("{pfad}=Test {pfad}=http://127.0.0.1:{}/", self.port)
    }
}

/// Schließt die Verbindung geordnet: erst das Senden beenden (FIN), dann bis zum
/// Ende der Gegenseite lesen. Wer einen Socket schließt, in dessen Empfangspuffer
/// noch Bytes liegen, löst unter Windows ein RST aus; der Proxy sähe dann bei
/// Antworten ohne Länge einen Lesefehler statt des Endes (und Windows verwirft
/// dabei auch schon gesendete, aber noch ungelesene Daten).
fn sauber_schliessen(mut s: TcpStream) {
    let _ = s.shutdown(std::net::Shutdown::Write);
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let mut buf = [0u8; 1024];
    while matches!(s.read(&mut buf), Ok(n) if n > 0) {}
}

fn warten(w: &AtomicBool) {
    let start = Instant::now();
    while !w.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Liest einen Körper mit `Transfer-Encoding: chunked`; ohne Schluss-Chunk ein Fehler.
fn chunked_lesen(r: &mut impl BufRead) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let mut z = String::new();
        r.read_line(&mut z)?;
        let n = usize::from_str_radix(z.trim(), 16)
            .map_err(|_| std::io::Error::other(format!("Chunk-Größe: {z:?}")))?;
        let alt = out.len();
        out.resize(alt + n, 0);
        r.read_exact(&mut out[alt..])?;
        let mut crlf = [0u8; 2];
        r.read_exact(&mut crlf)?;
        if &crlf != b"\r\n" {
            return Err(std::io::Error::other("Chunk ohne Zeilenende"));
        }
        if n == 0 {
            return Ok(out);
        }
    }
}

fn bedienen(
    s: TcpStream,
    port: u16,
    weiter: &AtomicBool,
    protokoll: &Mutex<Vec<String>>,
) -> std::io::Result<()> {
    let mut r = BufReader::new(s.try_clone()?);
    let mut w = s;
    let mut zeile = String::new();
    r.read_line(&mut zeile)?;
    let mut teile = zeile.split_whitespace();
    let methode = teile.next().unwrap_or("").to_string();
    let ziel = teile.next().unwrap_or("").to_string();
    let mut kopf = Vec::new();
    loop {
        let mut l = String::new();
        r.read_line(&mut l)?;
        let l = l.trim_end();
        if l.is_empty() {
            break;
        }
        let (k, v) = l.split_once(':').unwrap();
        kopf.push((k.trim().to_string(), v.trim().to_string()));
    }
    let mut g = Gesehen {
        methode,
        ziel,
        kopf,
        inhalt: Vec::new(),
    };
    if g.ziel.starts_with("/frueh") {
        // Antwortet, ohne den Körper zu lesen (wie ein Modul, das eine zu große
        // Datei schon an den Kopfzeilen ablehnt).
        protokoll
            .lock()
            .unwrap()
            .push(format!("{} {} früh", g.methode, g.ziel));
        w.write_all(b"HTTP/1.1 413 Zu gross\r\nContent-Length: 3\r\n\r\nnee")?;
        return w.flush();
    }
    let gelesen = if g
        .wert("transfer-encoding")
        .is_some_and(|v| v.eq_ignore_ascii_case("chunked"))
    {
        chunked_lesen(&mut r).map(|k| g.inhalt = k)
    } else if let Some(n) = g
        .wert("content-length")
        .and_then(|v| v.parse::<usize>().ok())
    {
        g.inhalt = vec![0; n];
        r.read_exact(&mut g.inhalt)
    } else {
        Ok(())
    };
    let eintrag = match &gelesen {
        Ok(()) => format!("{} {} vollständig {}", g.methode, g.ziel, g.inhalt.len()),
        Err(_) => format!("{} {} unvollständig", g.methode, g.ziel),
    };
    protokoll.lock().unwrap().push(eintrag);
    gelesen?;
    let pfad = g.ziel.split('?').next().unwrap_or("").to_string();
    let head = g.methode == "HEAD";
    match pfad.as_str() {
        "/range" => {
            let alles = muster(0, RANGE_LEN);
            let spanne = g.wert("range").and_then(|r| {
                let (a, b) = r.strip_prefix("bytes=")?.split_once('-')?;
                Some((a.parse::<u64>().ok()?, b.parse::<u64>().ok()?))
            });
            let (status, teil, extra) = match spanne {
                Some((a, b)) => (
                    "206 Partial Content",
                    alles[a as usize..=b as usize].to_vec(),
                    format!("Content-Range: bytes {a}-{b}/{RANGE_LEN}\r\n"),
                ),
                None => ("200 OK", alles, String::new()),
            };
            write!(
                w,
                "HTTP/1.1 {status}\r\nContent-Type: application/vnd.pmtiles\r\nAccept-Ranges: bytes\r\nETag: \"r1\"\r\n{extra}Content-Length: {}\r\n\r\n",
                teil.len()
            )?;
            if !head {
                w.write_all(&teil)?;
            }
        }
        "/gross" => {
            write!(
                w,
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {GROSS}\r\n\r\n"
            )?;
            let mut i = 0;
            while i < GROSS {
                let n = (64 * 1024).min(GROSS - i);
                w.write_all(&muster(i, i + n))?;
                i += n;
            }
        }
        "/halb" => {
            // 1 MiB sofort, der Rest erst nach Freigabe durch den Test.
            let len = 2 * 1024 * 1024;
            write!(w, "HTTP/1.1 200 OK\r\nContent-Length: {len}\r\n\r\n")?;
            w.write_all(&muster(0, len / 2))?;
            w.flush()?;
            warten(weiter);
            w.write_all(&muster(len / 2, len))?;
        }
        "/sse" => {
            w.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nTransfer-Encoding: chunked\r\n\r\n")?;
            let ev = b"data: eins\n\n";
            write!(w, "{:x}\r\n", ev.len())?;
            w.write_all(ev)?;
            w.write_all(b"\r\n")?;
            w.flush()?;
            warten(weiter);
            let ev = b"data: zwei\n\n";
            write!(w, "{:x}\r\n", ev.len())?;
            w.write_all(ev)?;
            w.write_all(b"\r\n0\r\n\r\n")?;
        }
        "/strom" => {
            // Ohne Länge, Ende durch Schließen der Verbindung.
            w.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\nerste Zeile\n")?;
            w.flush()?;
            warten(weiter);
            w.write_all(b"zweite Zeile\n")?;
        }
        "/weiter-absolut" => write!(
            w,
            "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{port}/ziel?x=1\r\nContent-Length: 0\r\n\r\n"
        )?,
        "/weiter-pfad" => {
            w.write_all(b"HTTP/1.1 301 Moved\r\nLocation: /ziel\r\nContent-Length: 0\r\n\r\n")?
        }
        "/weiter-praefix" => w.write_all(
            b"HTTP/1.1 303 See Other\r\nLocation: /t/ziel\r\nContent-Length: 0\r\n\r\n",
        )?,
        "/weiter-fremd" => w.write_all(
            b"HTTP/1.1 302 Found\r\nLocation: https://example.org/\r\nContent-Length: 0\r\n\r\n",
        )?,
        "/langsam" => {
            std::thread::sleep(Duration::from_millis(400));
            w.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")?;
        }
        "/kopf" => w.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nETag: \"e1\"\r\nCache-Control: max-age=60\r\nContent-Security-Policy: default-src 'none'\r\nConnection: close, X-Weg\r\nX-Weg: 1\r\nKeep-Alive: timeout=5\r\nSet-Cookie: modul=1; Path=/\r\nContent-Length: 4\r\n\r\nkopf",
        )?,
        "/304" => w.write_all(b"HTTP/1.1 304 Not Modified\r\nETag: \"e1\"\r\n\r\n")?,
        "/kaputt" => w.write_all(b"das ist kein HTTP\r\n\r\n")?,
        "/zaehlen" => {
            // Wie Echo, aber ohne den Inhalt zurückzuschicken (große Körper).
            let summe: u64 = g.inhalt.iter().map(|&b| u64::from(b)).sum();
            let j = serde_json::json!({
                "kopf": g.kopf,
                "laenge": g.inhalt.len(),
                "summe": summe,
            });
            let b = j.to_string();
            write!(
                w,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{b}",
                b.len()
            )?;
        }
        _ => {
            // Echo: Was kam an?
            let j = serde_json::json!({
                "methode": g.methode,
                "ziel": g.ziel,
                "kopf": g.kopf,
                "inhalt": String::from_utf8_lossy(&g.inhalt),
            });
            let b = j.to_string();
            write!(
                w,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                b.len()
            )?;
            if !head {
                w.write_all(b.as_bytes())?;
            }
        }
    }
    w.flush()
}

/// Ein Port, auf dem niemand lauscht. Fest und praktisch nie belegt: Ein eben
/// freigegebener Zufallsport taugt nicht, weil Windows ihn sofort neu vergibt (an
/// die Attrappe eines gleichzeitig laufenden Tests).
pub fn toter_port() -> u16 {
    1
}
