//! Der Kindprozess `bergamot-worker` (C++, `packaging/uebersetzer/worker`).
//!
//! Protokoll: je Zeile ein JSON-Objekt auf stdin
//! `{"id":…,"von":"de","nach":"en","text":"…","html":false}`, je Anfrage genau eine
//! Zeile auf stdout `{"id":…,"text":"…"}` oder `{"id":…,"fehler":"…"}`.
//! Endet stdin, endet der Worker – deshalb bleibt er auch dann nicht zurück,
//! wenn dieses Programm hart beendet wird (spätestens nach der laufenden Anfrage).
//!
//! - Start erst bei Bedarf (erste Übersetzung), Ende nach [`LEERLAUF`] ohne Arbeit.
//! - Eine Anfrage zur Zeit (der Aufrufer hält [`Worker`] hinter einem Mutex).
//! - Zeitlimit je Anfrage: danach wird der Worker beendet und die Anfrage mit
//!   Fehler beantwortet; die nächste startet einen neuen.
//! - Absturz (stdout endet ohne Antwort, z. B. `std::terminate` in einem
//!   Rechenthread): die wartende Anfrage bekommt einen Fehler mit Rückgabewert
//!   und den letzten Zeilen von stderr, die nächste startet neu.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

/// Ohne Arbeit so lange laufen lassen, dann beenden (gibt Speicher frei).
pub const LEERLAUF: Duration = Duration::from_secs(10 * 60);
/// So lange darf sich der Worker nach dem Schließen von stdin Zeit lassen.
const ENDE_FRIST: Duration = Duration::from_secs(2);
/// Höchstlänge einer Antwortzeile.
const MAX_ZEILE: u64 = 4 << 20;
/// So viele Richtungen hält der Worker geladen (`--max-modelle`). Jede braucht
/// auf dem Mac rund 100 MB (gemessen: de→en 208 MB, de→fr über Englisch 313 MB
/// Spitze); zwei reichen für Hin und Zurück oder ein Paar über Englisch, ein
/// Wechsel lädt in 0,1–0,3 s nach.
pub const MAX_MODELLE: usize = 2;
/// So viele Zeilen von stderr bleiben für Fehlermeldungen.
const STDERR_ZEILEN: usize = 12;

/// Feste Einstellungen.
#[derive(Debug, Clone)]
pub struct Einstellungen {
    /// Programm `bergamot-worker`.
    pub programm: PathBuf,
    /// Ordner mit `<von>-<nach>/` (Zwischenspeicher).
    pub modelle: PathBuf,
    /// Rechenthreads.
    pub threads: usize,
    /// Zeichengrenze je Anfrage (an den Worker weitergegeben).
    pub max_zeichen: usize,
    /// Zeitlimit je Anfrage.
    pub zeitlimit: Duration,
}

/// Was schiefgehen kann.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fehler {
    /// Programm lässt sich nicht starten (fehlt, keine Rechte …).
    Start(String),
    /// Worker hat sich ohne Antwort beendet.
    Absturz(String),
    /// Keine Antwort innerhalb des Zeitlimits.
    Zeitlimit,
    /// Worker hat mit einer Fehlerzeile geantwortet (z. B. Modell kaputt).
    Antwort(String),
    /// Die Modelle ließen sich nicht entpacken (vor dem Worker, im Server).
    Entpacken(String),
}

struct Lauf {
    child: Child,
    stdin: Option<ChildStdin>,
    zeilen: Receiver<String>,
    stderr: Arc<Mutex<VecDeque<String>>>,
}

impl Lauf {
    fn stderr_text(&self) -> String {
        self.stderr
            .lock()
            .map(|t| t.iter().cloned().collect::<Vec<_>>().join("\n"))
            .unwrap_or_default()
    }

    /// Freundlich beenden (stdin zu), nach [`ENDE_FRIST`] hart.
    fn beenden(mut self) {
        drop(self.stdin.take());
        let t = Instant::now();
        while t.elapsed() < ENDE_FRIST {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn hart_beenden(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Verwaltet höchstens einen laufenden Worker.
pub struct Worker {
    e: Einstellungen,
    lauf: Option<Lauf>,
    id: u64,
    zuletzt: Instant,
    /// Wie oft gestartet (für `/health` und Tests).
    pub starts: u64,
}

impl Worker {
    /// Noch nichts gestartet.
    pub fn new(e: Einstellungen) -> Self {
        Worker {
            e,
            lauf: None,
            id: 0,
            zuletzt: Instant::now(),
            starts: 0,
        }
    }

    /// Läuft gerade ein Worker?
    pub fn laeuft(&self) -> bool {
        self.lauf.is_some()
    }

    fn starten(&mut self) -> Result<(), Fehler> {
        let mut cmd = Command::new(&self.e.programm);
        cmd.arg("--modelle")
            .arg(&self.e.modelle)
            .arg("--threads")
            .arg(self.e.threads.to_string())
            .arg("--max-zeichen")
            .arg(self.e.max_zeichen.to_string())
            .arg("--max-modelle")
            .arg(MAX_MODELLE.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            /// Kein Konsolenfenster öffnen.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| Fehler::Start(format!("{}: {e}", self.e.programm.display())))?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().expect("stdout ist eine Pipe");
        let stderr = child.stderr.take().expect("stderr ist eine Pipe");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut r = BufReader::new(stdout);
            let mut buf = Vec::new();
            loop {
                buf.clear();
                match (&mut r).take(MAX_ZEILE).read_until(b'\n', &mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let zeile = String::from_utf8_lossy(&buf).trim_end().to_string();
                        if tx.send(zeile).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        let tail: Arc<Mutex<VecDeque<String>>> = Arc::default();
        let t = Arc::clone(&tail);
        std::thread::spawn(move || {
            let mut r = BufReader::new(stderr);
            let mut buf = Vec::new();
            loop {
                buf.clear();
                match (&mut r).take(64 * 1024).read_until(b'\n', &mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if let Ok(mut q) = t.lock() {
                            if q.len() >= STDERR_ZEILEN {
                                q.pop_front();
                            }
                            q.push_back(String::from_utf8_lossy(&buf).trim_end().to_string());
                        }
                    }
                }
            }
        });
        self.starts += 1;
        eprintln!(
            "funkloch-uebersetzer: Worker gestartet (Prozess {}, {} Threads)",
            child.id(),
            self.e.threads
        );
        self.lauf = Some(Lauf {
            child,
            stdin,
            zeilen: rx,
            stderr: tail,
        });
        Ok(())
    }

    /// Übersetzt einen Text (ohne HTML) mit dem Worker.
    pub fn uebersetze(&mut self, von: &str, nach: &str, text: &str) -> Result<String, Fehler> {
        self.zuletzt = Instant::now();
        // Ist ein früherer Worker unbemerkt beendet worden: neu starten.
        if let Some(l) = self.lauf.as_mut() {
            if let Ok(Some(_)) = l.child.try_wait() {
                self.lauf = None;
            }
        }
        if self.lauf.is_none() {
            self.starten()?;
        }
        self.id += 1;
        let id = self.id;
        let zeile = json!({ "id": id, "von": von, "nach": nach, "text": text, "html": false });
        let lauf = self.lauf.as_mut().expect("gestartet");
        let geschrieben = lauf
            .stdin
            .as_mut()
            .is_some_and(|s| writeln!(s, "{zeile}").is_ok() && s.flush().is_ok());
        if !geschrieben {
            return Err(self.absturz());
        }
        let ende = Instant::now() + self.e.zeitlimit;
        loop {
            let rest = ende.saturating_duration_since(Instant::now());
            let lauf = self.lauf.as_mut().expect("gestartet");
            match lauf.zeilen.recv_timeout(rest) {
                Ok(z) => {
                    let Ok(v) = serde_json::from_str::<Value>(&z) else {
                        continue; // keine JSON-Zeile (sollte nicht vorkommen)
                    };
                    if v["id"].as_u64() != Some(id) {
                        continue;
                    }
                    self.zuletzt = Instant::now();
                    if let Some(t) = v["text"].as_str() {
                        return Ok(t.to_string());
                    }
                    let f = v["fehler"].as_str().unwrap_or("unbekannte Antwort");
                    return Err(Fehler::Antwort(f.to_string()));
                }
                Err(RecvTimeoutError::Timeout) => {
                    eprintln!(
                        "funkloch-uebersetzer: Worker antwortet nicht in {} s – wird beendet",
                        self.e.zeitlimit.as_secs()
                    );
                    if let Some(l) = self.lauf.take() {
                        l.hart_beenden();
                    }
                    return Err(Fehler::Zeitlimit);
                }
                Err(RecvTimeoutError::Disconnected) => return Err(self.absturz()),
            }
        }
    }

    /// Worker ist weg: Status und stderr einsammeln, Lauf vergessen.
    fn absturz(&mut self) -> Fehler {
        let Some(mut l) = self.lauf.take() else {
            return Fehler::Absturz(String::new());
        };
        drop(l.stdin.take());
        let t = Instant::now();
        let mut status = None;
        while t.elapsed() < ENDE_FRIST {
            if let Ok(Some(s)) = l.child.try_wait() {
                status = Some(s);
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if status.is_none() {
            let _ = l.child.kill();
            status = l.child.wait().ok();
        }
        // stderr-Leser kurz auslaufen lassen.
        std::thread::sleep(Duration::from_millis(30));
        let mut detail = status.map(|s| s.to_string()).unwrap_or_default();
        let err = l.stderr_text();
        if !err.is_empty() {
            detail = format!("{detail}\n{err}");
        }
        eprintln!("funkloch-uebersetzer: Worker abgestürzt: {detail}");
        Fehler::Absturz(detail)
    }

    /// Beendet den Worker nach [`LEERLAUF`] (bzw. `nach`) ohne Arbeit.
    pub fn leerlauf(&mut self, nach: Duration) {
        if self.lauf.is_some() && self.zuletzt.elapsed() >= nach {
            eprintln!("funkloch-uebersetzer: Worker ohne Arbeit – wird beendet");
            self.stoppen();
        }
    }

    /// Beendet den Worker (falls er läuft).
    pub fn stoppen(&mut self) {
        if let Some(l) = self.lauf.take() {
            l.beenden();
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stoppen();
    }
}

/// Rechenthreads: höchstens 2, höchstens die Hälfte der Kerne, mindestens 1.
/// Mehr Threads helfen nur bei langen Texten (Bergamot verteilt Sätze), jeder
/// bekommt aber einen eigenen Arbeitsbereich (bis 128 MB). Texte bis 5000
/// Zeichen dauern auf dem Mac auch mit 2 Threads unter einer Sekunde.
pub fn standard_threads() -> usize {
    let kerne = std::thread::available_parallelism().map_or(2, |n| n.get());
    (kerne / 2).clamp(1, 2)
}

/// Ältestes macOS, auf dem `bergamot-worker` läuft (Hauptversion; gebaut mit
/// Mindestversion 11.0, die libc++ der aktuellen SDKs lehnt Älteres ab). Das
/// Modul selbst läuft wie der Launcher ab 10.13.
pub const MACOS_MINDESTENS: u32 = 11;

/// Ist dieses macOS zu alt für den Worker? Dann die Version (z. B. `10.15.7`),
/// sonst `None` (auch auf anderen Systemen und wenn sie sich nicht lesen lässt).
pub fn macos_zu_alt() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let plist =
            std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist").ok()?;
        let v = produkt_version(&plist)?;
        macos_version_zu_alt(&v).then_some(v)
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// `ProductVersion` aus `SystemVersion.plist` (einfaches XML, kein Parser nötig).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn produkt_version(plist: &str) -> Option<String> {
    let (_, rest) = plist.split_once("<key>ProductVersion</key>")?;
    let (_, rest) = rest.split_once("<string>")?;
    let (v, _) = rest.split_once("</string>")?;
    Some(v.trim().to_string())
}

/// Älter als [`MACOS_MINDESTENS`]? `10.16` ist die Kompatibilitätsnummer von
/// macOS 11 für alte Programme und zählt nicht als alt.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn macos_version_zu_alt(v: &str) -> bool {
    let mut teile = v.split('.').map(|t| t.parse::<u32>().ok());
    match (teile.next().flatten(), teile.next().flatten()) {
        (Some(10), Some(neben)) => neben < 16,
        (Some(haupt), _) => haupt < MACOS_MINDESTENS,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_version_aus_plist() {
        let plist = "<?xml version=\"1.0\"?>\n<plist version=\"1.0\"><dict>\n\
            <key>ProductName</key>\n<string>Mac OS X</string>\n\
            <key>ProductVersion</key>\n\t<string>10.15.7</string>\n</dict></plist>";
        assert_eq!(produkt_version(plist).as_deref(), Some("10.15.7"));
        assert_eq!(produkt_version("<dict></dict>"), None);
        for (v, alt) in [
            ("10.13.6", true),
            ("10.15.7", true),
            ("10.16", false),
            ("11.0", false),
            ("11.7.10", false),
            ("27.2", false),
            ("unsinn", false),
        ] {
            assert_eq!(macos_version_zu_alt(v), alt, "{v}");
        }
    }

    #[test]
    fn dieser_rechner_ist_nicht_zu_alt() {
        // Die Tests laufen auf macOS 11+ (CI und Entwicklung), anderswo immer None.
        assert_eq!(macos_zu_alt(), None);
    }
}
