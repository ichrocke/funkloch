//! Spracherkennung über `whisper-server` (whisper.cpp, MIT) als Kindprozess.
//!
//! - Start erst bei Bedarf, auf `127.0.0.1` und einem freien Port, mit genau
//!   einem Modell (`-m`); ein anderes Modell = Neustart. Bereit, sobald
//!   `GET /health` 200 liefert (Zeitlimit [`LADEZEIT`]).
//! - Eine Erkennung = `POST /inference` (multipart, Feld `file` = WAV 16 kHz
//!   mono, `language` = Sprachcode oder `auto`, `response_format=verbose_json`).
//!   Der Server liest die WAV im Speicher (unser Bau hat `--convert` und `/load`
//!   abgeschaltet, `packaging/sprache/patches/01-…`), es entsteht keine Datei.
//! - Absturz: wird bemerkt (Verbindung bricht ab, Prozess beendet) und als
//!   Fehler gemeldet; die nächste Anfrage startet neu. Hänger: nach dem
//!   Zeitlimit wird der Prozess beendet.
//! - Nach [`Einstellungen::leerlauf`] ohne Arbeit wird er beendet (Speicher frei).
//! - Der Prozess endet mit dem Modul, auch bei einem Absturz ([`crate::prozess`]).

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::prozess::{self, Kind};

/// Höchstdauer für das Laden eines Modells (langsame Platte, USB-Stick).
pub const LADEZEIT: Duration = Duration::from_secs(180);
/// Zeilen von stderr, die für Fehlermeldungen aufbewahrt werden.
const TAIL: usize = 20;

/// Einstellungen.
#[derive(Debug, Clone)]
pub struct Einstellungen {
    /// Programm `whisper-server`.
    pub programm: PathBuf,
    /// Rechenthreads.
    pub threads: usize,
    /// Zeitlimit je Erkennung.
    pub zeitlimit: Duration,
    /// Nach so langer Ruhe wird beendet.
    pub leerlauf: Duration,
}

/// Was schiefgehen kann.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fehler {
    /// Programm fehlt.
    ProgrammFehlt(String),
    /// Start fehlgeschlagen.
    Start(String),
    /// Modell ließ sich nicht laden (Prozess endete beim Start, oder zu langsam).
    Laden(String),
    /// Während der Erkennung abgestürzt.
    Absturz(String),
    /// Zeitlimit überschritten (Prozess wurde beendet).
    Zeitlimit,
    /// Unerwartete Antwort.
    Antwort(String),
}

/// Ergebnis einer Erkennung.
#[derive(Debug, Clone, PartialEq)]
pub struct Ergebnis {
    /// Erkannter Text (ohne Leerraum am Rand).
    pub text: String,
    /// Erkannte oder vorgegebene Sprache (Whisper-Code, z. B. `de`).
    pub sprache: Option<String>,
}

struct Laufend {
    kind: Kind,
    port: u16,
    modell: PathBuf,
    tail: Arc<Mutex<VecDeque<String>>>,
}

/// Verwaltung des Kindprozesses.
pub struct Whisper {
    e: Einstellungen,
    laufend: Option<Laufend>,
    zuletzt: Instant,
    /// Wie oft gestartet (für `/health` und Tests).
    pub starts: u32,
}

impl Whisper {
    /// Noch nichts gestartet.
    pub fn new(e: Einstellungen) -> Whisper {
        Whisper {
            e,
            laufend: None,
            zuletzt: Instant::now(),
            starts: 0,
        }
    }

    /// Ist das Programm da?
    pub fn vorhanden(&self) -> bool {
        self.e.programm.is_file()
    }

    /// Läuft gerade ein Prozess (und mit welchem Modell)?
    pub fn modell(&mut self) -> Option<PathBuf> {
        self.pruefen();
        self.laufend.as_ref().map(|l| l.modell.clone())
    }

    /// Prozessnummer (Hüter unter Unix), falls einer läuft.
    pub fn pid(&self) -> Option<u32> {
        self.laufend.as_ref().map(|l| l.kind.id())
    }

    /// Beendet den Prozess, wenn er zu lange nichts zu tun hatte.
    pub fn leerlauf(&mut self) {
        if self.laufend.is_some() && self.zuletzt.elapsed() >= self.e.leerlauf {
            eprintln!("funkloch-sprache: Spracherkennung ruht, beende whisper-server");
            self.stoppen();
        }
    }

    /// Beendet den Prozess.
    pub fn stoppen(&mut self) {
        if let Some(mut l) = self.laufend.take() {
            l.kind.stop();
        }
    }

    /// Räumt einen beendeten Prozess weg.
    fn pruefen(&mut self) {
        if let Some(l) = &mut self.laufend {
            if let Some(status) = l.kind.try_wait() {
                eprintln!("funkloch-sprache: whisper-server beendet ({status})");
                self.laufend = None;
            }
        }
    }

    /// Stellt sicher, dass ein Prozess mit diesem Modell bereit ist; gibt den Port.
    fn bereit(&mut self, modell: &Path) -> Result<u16, Fehler> {
        self.pruefen();
        if let Some(l) = &self.laufend {
            if l.modell == modell {
                return Ok(l.port);
            }
            self.stoppen();
        }
        if !self.vorhanden() {
            return Err(Fehler::ProgrammFehlt(self.e.programm.display().to_string()));
        }
        let port = freier_port().ok_or_else(|| Fehler::Start("kein freier Port".into()))?;
        let args: Vec<OsString> = vec![
            "--host".into(),
            "127.0.0.1".into(),
            "--port".into(),
            port.to_string().into(),
            "-m".into(),
            modell.as_os_str().to_owned(),
            "-t".into(),
            self.e.threads.to_string().into(),
            // Keine Zeitstempel in der Ausgabe, kein Übersetzen ins Englische.
            "-nt".into(),
        ];
        let (kind, stderr) =
            prozess::starten(&self.e.programm, &args).map_err(|e| Fehler::Start(e.to_string()))?;
        self.starts += 1;
        eprintln!(
            "funkloch-sprache: starte whisper-server mit {} (Prozess {}, Port {port})",
            modell
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            kind.id()
        );
        let tail = Arc::new(Mutex::new(VecDeque::new()));
        {
            let t = Arc::clone(&tail);
            std::thread::spawn(move || stderr_sammeln(stderr, &t));
        }
        self.laufend = Some(Laufend {
            kind,
            port,
            modell: modell.to_path_buf(),
            tail,
        });
        let start = Instant::now();
        loop {
            if let Ok((200, _)) = http(port, "GET", "/health", None, &[], Duration::from_secs(2)) {
                break;
            }
            let l = self.laufend.as_mut().expect("eben gestartet");
            if let Some(status) = l.kind.try_wait() {
                let detail = letzter_fehler(&l.tail);
                self.laufend = None;
                return Err(Fehler::Laden(if detail.is_empty() {
                    format!("whisper-server endete mit {status}")
                } else {
                    detail
                }));
            }
            if start.elapsed() > LADEZEIT {
                self.stoppen();
                return Err(Fehler::Laden("Modell lädt zu langsam".into()));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        eprintln!(
            "funkloch-sprache: whisper-server bereit ({} ms)",
            start.elapsed().as_millis()
        );
        Ok(port)
    }

    /// Erkennt Sprache in einer WAV (16 kHz mono). `sprache` = Whisper-Code
    /// oder `None` für automatisch.
    pub fn erkenne(
        &mut self,
        modell: &Path,
        wav: &[u8],
        sprache: Option<&str>,
    ) -> Result<Ergebnis, Fehler> {
        self.zuletzt = Instant::now();
        let port = self.bereit(modell)?;
        let grenze = "funkloch-sprache-grenze-7f3a9c";
        let mut body = Vec::with_capacity(wav.len() + 1024);
        let feld = |b: &mut Vec<u8>, name: &str, wert: &str| {
            b.extend_from_slice(
                format!(
                    "--{grenze}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{wert}\r\n"
                )
                .as_bytes(),
            );
        };
        feld(&mut body, "language", sprache.unwrap_or("auto"));
        feld(&mut body, "response_format", "verbose_json");
        feld(&mut body, "temperature", "0.0");
        body.extend_from_slice(
            format!(
                "--{grenze}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(wav);
        body.extend_from_slice(format!("\r\n--{grenze}--\r\n").as_bytes());
        let typ = format!("multipart/form-data; boundary={grenze}");
        let antwort = http(
            port,
            "POST",
            "/inference",
            Some(&typ),
            &body,
            self.e.zeitlimit,
        );
        self.zuletzt = Instant::now();
        match antwort {
            Ok((200, inhalt)) => {
                let v: Value = serde_json::from_slice(&inhalt)
                    .map_err(|e| Fehler::Antwort(format!("kein JSON: {e}")))?;
                let text = v["text"]
                    .as_str()
                    .ok_or_else(|| Fehler::Antwort("Feld text fehlt".into()))?;
                Ok(Ergebnis {
                    text: text.trim().to_string(),
                    sprache: v["language"]
                        .as_str()
                        .and_then(sprachcode)
                        .or_else(|| sprache.map(str::to_string)),
                })
            }
            Ok((status, inhalt)) => Err(Fehler::Antwort(format!(
                "HTTP {status}: {}",
                String::from_utf8_lossy(&inhalt[..inhalt.len().min(300)])
            ))),
            Err(e)
                if e.kind() == std::io::ErrorKind::TimedOut
                    || e.kind() == std::io::ErrorKind::WouldBlock =>
            {
                eprintln!("funkloch-sprache: whisper-server antwortet nicht, beende ihn");
                self.stoppen();
                Err(Fehler::Zeitlimit)
            }
            Err(e) => {
                // Verbindung abgebrochen: abgestürzt? Kurz warten, dann nachsehen.
                std::thread::sleep(Duration::from_millis(100));
                let detail = self
                    .laufend
                    .as_ref()
                    .map(|l| letzter_fehler(&l.tail))
                    .unwrap_or_default();
                self.stoppen();
                Err(Fehler::Absturz(if detail.is_empty() {
                    e.to_string()
                } else {
                    detail
                }))
            }
        }
    }
}

impl Drop for Whisper {
    fn drop(&mut self) {
        self.stoppen();
    }
}

/// Whisper meldet die erkannte Sprache als englischen Namen (`german`);
/// daraus wird der Code (`de`). Unbekannte Namen bleiben, wie sie sind.
pub fn sprachcode(name: &str) -> Option<String> {
    const NAMEN: &[(&str, &str)] = &[
        ("german", "de"),
        ("english", "en"),
        ("french", "fr"),
        ("spanish", "es"),
        ("italian", "it"),
        ("polish", "pl"),
        ("turkish", "tr"),
        ("ukrainian", "uk"),
        ("russian", "ru"),
        ("arabic", "ar"),
        ("chinese", "zh"),
        ("dutch", "nl"),
        ("portuguese", "pt"),
        ("czech", "cs"),
        ("persian", "fa"),
        ("romanian", "ro"),
        ("greek", "el"),
        ("hungarian", "hu"),
        ("swedish", "sv"),
        ("danish", "da"),
        ("norwegian", "no"),
        ("finnish", "fi"),
        ("croatian", "hr"),
        ("serbian", "sr"),
        ("bulgarian", "bg"),
        ("japanese", "ja"),
        ("korean", "ko"),
        ("vietnamese", "vi"),
        ("hindi", "hi"),
    ];
    let n = name.trim().to_ascii_lowercase();
    if n.is_empty() || n == "unknown" {
        return None;
    }
    Some(
        NAMEN
            .iter()
            .find(|(a, _)| *a == n)
            .map_or(n.clone(), |(_, c)| c.to_string()),
    )
}

/// Freier Port auf 127.0.0.1 (kurz belegt und wieder freigegeben).
fn freier_port() -> Option<u16> {
    std::net::TcpListener::bind(("127.0.0.1", 0))
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .ok()
}

fn stderr_sammeln(stderr: impl Read, tail: &Mutex<VecDeque<String>>) {
    let mut r = BufReader::new(stderr);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match r.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&buf).trim_end().to_string();
        if line.is_empty() {
            continue;
        }
        if let Ok(mut t) = tail.lock() {
            if t.len() >= TAIL {
                t.pop_front();
            }
            t.push_back(line.chars().take(300).collect());
        }
    }
}

/// Die aussagekräftigste der letzten Zeilen (Fehler bevorzugt).
fn letzter_fehler(tail: &Mutex<VecDeque<String>>) -> String {
    std::thread::sleep(Duration::from_millis(50));
    let t = tail.lock().map(|t| t.clone()).unwrap_or_default();
    t.iter()
        .rev()
        .find(|l| {
            let l = l.to_ascii_lowercase();
            l.contains("error") || l.contains("failed") || l.contains("cannot")
        })
        .cloned()
        .unwrap_or_default()
}

/// Kleiner HTTP/1.1-Client nur für Loopback (`Connection: close`).
/// Liefert Status und Inhalt (mit `Content-Length` oder bis zum Ende).
pub fn http(
    port: u16,
    methode: &str,
    pfad: &str,
    typ: Option<&str>,
    body: &[u8],
    zeitlimit: Duration,
) -> std::io::Result<(u16, Vec<u8>)> {
    let adr = SocketAddr::from(([127, 0, 0, 1], port));
    // Zeitlimit beim Verbinden = dort lauscht niemand (Windows weist geschlossene Ports nicht
    // sofort ab). Das ist kein „antwortet nicht“ des laufenden Servers.
    let mut s = TcpStream::connect_timeout(&adr, Duration::from_secs(2)).map_err(|e| {
        if e.kind() == std::io::ErrorKind::TimedOut {
            std::io::Error::new(std::io::ErrorKind::ConnectionRefused, e)
        } else {
            e
        }
    })?;
    s.set_read_timeout(Some(zeitlimit))?;
    s.set_write_timeout(Some(Duration::from_secs(30)))?;
    let mut kopf = format!(
        "{methode} {pfad} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    if let Some(t) = typ {
        kopf.push_str(&format!("Content-Type: {t}\r\n"));
    }
    kopf.push_str("\r\n");
    s.write_all(kopf.as_bytes())?;
    s.write_all(body)?;
    s.flush()?;
    let mut r = BufReader::new(s);
    let mut zeile = String::new();
    r.read_line(&mut zeile)?;
    let status: u16 = zeile
        .split(' ')
        .nth(1)
        .and_then(|x| x.parse().ok())
        .ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, "keine HTTP-Antwort")
        })?;
    let mut laenge: Option<usize> = None;
    let mut chunked = false;
    loop {
        let mut l = String::new();
        if r.read_line(&mut l)? == 0 || l == "\r\n" || l == "\n" {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            let k = k.trim().to_ascii_lowercase();
            if k == "content-length" {
                laenge = v.trim().parse().ok();
            } else if k == "transfer-encoding" && v.trim().eq_ignore_ascii_case("chunked") {
                chunked = true;
            }
        }
    }
    let mut inhalt = Vec::new();
    if chunked {
        loop {
            let mut l = String::new();
            r.read_line(&mut l)?;
            let n = usize::from_str_radix(l.trim().split(';').next().unwrap_or(""), 16)
                .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "chunk"))?;
            if n == 0 {
                break;
            }
            let mut teil = vec![0; n];
            r.read_exact(&mut teil)?;
            inhalt.extend_from_slice(&teil);
            let mut crlf = [0u8; 2];
            r.read_exact(&mut crlf)?;
        }
    } else if let Some(n) = laenge {
        inhalt.resize(n.min(16 * 1024 * 1024), 0);
        r.read_exact(&mut inhalt)?;
    } else {
        r.take(16 * 1024 * 1024).read_to_end(&mut inhalt)?;
    }
    Ok((status, inhalt))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprachnamen() {
        assert_eq!(sprachcode("german").as_deref(), Some("de"));
        assert_eq!(sprachcode("Chinese").as_deref(), Some("zh"));
        assert_eq!(sprachcode("de").as_deref(), Some("de"));
        assert_eq!(sprachcode("klingon").as_deref(), Some("klingon"));
        assert_eq!(sprachcode(""), None);
    }

    #[test]
    fn programm_fehlt() {
        let mut w = Whisper::new(Einstellungen {
            programm: "/gibt/es/nicht/whisper-server".into(),
            threads: 1,
            zeitlimit: Duration::from_secs(5),
            leerlauf: Duration::from_secs(5),
        });
        assert!(!w.vorhanden());
        assert!(matches!(
            w.erkenne(Path::new("/x/ggml-small.bin"), b"RIFF", None),
            Err(Fehler::ProgrammFehlt(_))
        ));
        assert_eq!(w.starts, 0);
        assert!(w.modell().is_none());
    }

    #[test]
    fn http_client_liest_laenge_und_chunked() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for (i, s) in l.incoming().take(2).enumerate() {
                let mut s = s.unwrap();
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf);
                let antwort: &[u8] = if i == 0 {
                    b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhallo"
                } else {
                    b"HTTP/1.1 503 X\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n"
                };
                s.write_all(antwort).unwrap();
                // Sauber schließen: erst die eigene Richtung beenden, dann den Rest der Anfrage
                // abholen. Schließt die Attrappe mit ungelesenen Daten, bricht Windows die
                // Verbindung ab (10053), bevor der Klient die Antwort gelesen hat.
                let _ = s.shutdown(std::net::Shutdown::Write);
                let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
                while matches!(s.read(&mut buf), Ok(n) if n > 0) {}
            }
        });
        let a = http(port, "GET", "/", None, b"", Duration::from_secs(5)).unwrap();
        assert_eq!(a, (200, b"hallo".to_vec()));
        let b = http(
            port,
            "POST",
            "/",
            Some("x/y"),
            b"123",
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(b, (503, b"abcde".to_vec()));
    }
}
