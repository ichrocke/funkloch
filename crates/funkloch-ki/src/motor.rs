//! Der „Motor“: lädt Sprachmodelle in `llama-server` (erst bei Bedarf) oder
//! benutzt einen vorhandenen Server (`--server-url`).
//!
//! Ein eigener, dauerhaft laufender Thread besitzt den Kindprozess. Er startet
//! ihn, prüft `/health`, bis das Modell geladen ist, bemerkt Abstürze und
//! beendet ihn beim Modellwechsel oder Programmende. Den Zustand liest die
//! Oberfläche über [`Motor::snapshot`].

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::oai::{self, Target};
use crate::packs::Model;
use crate::prozess::Kind;

/// Kontextlänge (Token) für den eigenen llama-server.
pub const CONTEXT: u64 = 8192;
/// Höchstdauer für das Laden eines Modells (langsame Festplatte, USB-Stick).
const LOAD_TIMEOUT: Duration = Duration::from_secs(300);
/// Zeilen von stderr, die für Fehlermeldungen aufbewahrt werden.
const TAIL: usize = 20;

/// Woher die Antworten kommen.
pub enum Backend {
    /// Mitgeliefertes `llama-server` mit den Modellen aus `--pack`.
    Own {
        /// Programm `llama-server`.
        program: PathBuf,
        /// Gefundene Modelle.
        models: Vec<Model>,
    },
    /// Vorhandener OpenAI-kompatibler Server.
    Remote {
        /// Basisadresse mit `/v1`.
        base: String,
    },
}

/// Zustand des Motors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Nichts geladen.
    Idle,
    /// Modell wird geladen.
    Loading {
        /// Modell-ID.
        model: String,
        /// Sekunden seit Beginn.
        secs: u64,
    },
    /// Bereit für Fragen.
    Ready {
        /// Modell-ID.
        model: String,
    },
    /// Etwas ist schiefgegangen.
    Failed {
        /// Modell-ID.
        model: String,
        /// Schlüssel der Meldung in `ki.de.ftl`.
        key: &'static str,
        /// Technische Einzelheit (letzte Fehlerzeile).
        detail: String,
    },
}

enum Cmd {
    Load(String),
    Unload,
    Shutdown(Sender<()>),
}

struct Shared {
    state: State,
    since: Instant,
    target: Option<Target>,
    remote_models: Option<(Instant, Result<Vec<String>, String>)>,
}

/// Griff auf den Motor (billig zu klonen).
#[derive(Clone)]
pub struct Motor {
    shared: Arc<Mutex<Shared>>,
    tx: Sender<Cmd>,
    remote: Option<String>,
}

impl Motor {
    /// Startet den Motor-Thread.
    pub fn start(backend: Backend) -> Motor {
        let shared = Arc::new(Mutex::new(Shared {
            state: State::Idle,
            since: Instant::now(),
            target: None,
            remote_models: None,
        }));
        let (tx, rx) = channel();
        let remote = match &backend {
            Backend::Remote { base } => Some(base.clone()),
            Backend::Own { .. } => None,
        };
        let s = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("motor".into())
            .spawn(move || run(backend, &s, &rx))
            .expect("Thread starten");
        Motor { shared, tx, remote }
    }

    /// Aktueller Zustand.
    pub fn snapshot(&self) -> State {
        let s = self.shared.lock().expect("Motor-Zustand");
        match &s.state {
            State::Loading { model, .. } => State::Loading {
                model: model.clone(),
                secs: s.since.elapsed().as_secs(),
            },
            other => other.clone(),
        }
    }

    /// Ziel für Anfragen, wenn `model` bereit ist.
    pub fn target(&self, model: &str) -> Option<Target> {
        let s = self.shared.lock().expect("Motor-Zustand");
        match &s.state {
            State::Ready { model: m } if m == model => s.target.clone(),
            _ => None,
        }
    }

    /// Modell laden (kehrt sofort zurück; Fortschritt über [`Motor::snapshot`]).
    pub fn load(&self, model: &str) {
        {
            // Zustand sofort umstellen, damit eine gleich folgende Abfrage
            // nicht noch den alten Zustand (z. B. einen Fehler) sieht.
            let mut s = self.shared.lock().expect("Motor-Zustand");
            let same = matches!(&s.state, State::Ready { model: m } | State::Loading { model: m, .. } if m == model);
            if !same && self.remote.is_none() {
                s.state = State::Loading {
                    model: model.to_string(),
                    secs: 0,
                };
                s.since = Instant::now();
                s.target = None;
            }
        }
        let _ = self.tx.send(Cmd::Load(model.to_string()));
    }

    /// Modell entladen (Speicher freigeben).
    pub fn unload(&self) {
        let _ = self.tx.send(Cmd::Unload);
    }

    /// Beendet llama-server und wartet darauf (höchstens `wait`).
    pub fn shutdown(&self, wait: Duration) {
        let (ack, done) = channel();
        if self.tx.send(Cmd::Shutdown(ack)).is_ok() {
            let _ = done.recv_timeout(wait);
        }
    }

    /// Modelle eines fremden Servers (für 10 s zwischengespeichert).
    /// `None` im eigenen Betrieb.
    pub fn remote_models(&self) -> Option<Result<Vec<String>, String>> {
        let base = self.remote.as_ref()?;
        {
            let s = self.shared.lock().expect("Motor-Zustand");
            if let Some((t, r)) = &s.remote_models {
                if t.elapsed() < Duration::from_secs(10) {
                    return Some(r.clone());
                }
            }
        }
        let r = oai::models(&oai::agent(Duration::from_secs(3)), base).map_err(|e| e.to_string());
        let mut s = self.shared.lock().expect("Motor-Zustand");
        s.remote_models = Some((Instant::now(), r.clone()));
        Some(r)
    }
}

fn set(shared: &Mutex<Shared>, state: State, target: Option<Target>) {
    let mut s = shared.lock().expect("Motor-Zustand");
    s.state = state;
    s.since = Instant::now();
    s.target = target;
}

/// Ein laufender eigener Server.
struct Running {
    kind: Kind,
    model: String,
    port: u16,
    key: String,
    started: Instant,
    ready: bool,
    tail: Arc<Mutex<VecDeque<String>>>,
}

fn run(backend: Backend, shared: &Mutex<Shared>, rx: &Receiver<Cmd>) {
    let (program, models) = match backend {
        Backend::Own { program, models } => (program, models),
        Backend::Remote { base } => {
            // Fremder Server: „Laden“ heißt nur, das Modell auszuwählen.
            loop {
                match rx.recv() {
                    Ok(Cmd::Load(model)) => {
                        let t = Target {
                            base: base.clone(),
                            key: None,
                            model: model.clone(),
                            own: false,
                        };
                        set(shared, State::Ready { model }, Some(t));
                    }
                    Ok(Cmd::Unload) => set(shared, State::Idle, None),
                    Ok(Cmd::Shutdown(ack)) => {
                        let _ = ack.send(());
                        return;
                    }
                    Err(_) => return,
                }
            }
        }
    };
    let health = oai::agent(Duration::from_secs(2));
    let mut current: Option<Running> = None;
    let mut last_check = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Cmd::Load(id)) => {
                if current.as_ref().is_some_and(|r| r.model == id) {
                    continue;
                }
                if let Some(mut r) = current.take() {
                    r.kind.stop();
                }
                let Some(model) = models.iter().find(|m| m.id == id) else {
                    continue;
                };
                current = spawn(&program, model, shared);
            }
            Ok(Cmd::Unload) => {
                if let Some(mut r) = current.take() {
                    r.kind.stop();
                }
                set(shared, State::Idle, None);
            }
            Ok(Cmd::Shutdown(ack)) => {
                if let Some(mut r) = current.take() {
                    r.kind.stop();
                }
                set(shared, State::Idle, None);
                let _ = ack.send(());
                return;
            }
            Err(RecvTimeoutError::Disconnected) => {
                if let Some(mut r) = current.take() {
                    r.kind.stop();
                }
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        let Some(r) = current.as_mut() else {
            continue;
        };
        if let Some(status) = r.kind.try_wait() {
            let detail = last_error(&r.tail);
            let key = failure_key(status.code(), &detail, r.ready);
            eprintln!(
                "funkloch-ki: llama-server beendet ({status}){}",
                if detail.is_empty() {
                    String::new()
                } else {
                    format!(": {detail}")
                }
            );
            let model = r.model.clone();
            current = None;
            set(shared, State::Failed { model, key, detail }, None);
            continue;
        }
        if r.ready || last_check.elapsed() < Duration::from_millis(250) {
            continue;
        }
        last_check = Instant::now();
        let ok = health
            .get(&format!("http://127.0.0.1:{}/health", r.port))
            .call()
            .is_ok_and(|resp| resp.status().as_u16() == 200);
        if ok {
            r.ready = true;
            eprintln!(
                "funkloch-ki: Modell „{}“ geladen ({:.1} s)",
                r.model,
                r.started.elapsed().as_secs_f32()
            );
            let t = Target {
                base: format!("http://127.0.0.1:{}/v1", r.port),
                key: Some(r.key.clone()),
                model: r.model.clone(),
                own: true,
            };
            set(
                shared,
                State::Ready {
                    model: r.model.clone(),
                },
                Some(t),
            );
        } else if r.started.elapsed() > LOAD_TIMEOUT {
            let model = r.model.clone();
            if let Some(mut r) = current.take() {
                r.kind.stop();
            }
            set(
                shared,
                State::Failed {
                    model,
                    key: "fehler-laden-dauert",
                    detail: String::new(),
                },
                None,
            );
        }
    }
}

/// Startet llama-server für ein Modell.
fn spawn(program: &std::path::Path, model: &Model, shared: &Mutex<Shared>) -> Option<Running> {
    set(
        shared,
        State::Loading {
            model: model.id.clone(),
            secs: 0,
        },
        None,
    );
    if !program.is_file() {
        eprintln!("funkloch-ki: {} fehlt", program.display());
        set(
            shared,
            State::Failed {
                model: model.id.clone(),
                key: "fehler-programm-fehlt",
                detail: program.display().to_string(),
            },
            None,
        );
        return None;
    }
    let port = free_port().unwrap_or(0);
    let key = random_key();
    let ctx = model
        .info
        .context_length
        .map_or(CONTEXT, |c| c.min(CONTEXT));
    let args = server_args(model, port, ctx);
    // Schlüssel über die Umgebung, damit er nicht in der Prozessliste steht.
    match Kind::start(program, &args, &[("LLAMA_API_KEY", &key)]) {
        Ok((kind, stderr)) => {
            eprintln!(
                "funkloch-ki: lade „{}“ (Prozess {}, Port {port})",
                model.name,
                kind.id()
            );
            let tail = Arc::new(Mutex::new(VecDeque::new()));
            let t = Arc::clone(&tail);
            std::thread::spawn(move || collect_stderr(stderr, &t));
            Some(Running {
                kind,
                model: model.id.clone(),
                port,
                key,
                started: Instant::now(),
                ready: false,
                tail,
            })
        }
        Err(e) => {
            eprintln!("funkloch-ki: llama-server startet nicht: {e}");
            set(
                shared,
                State::Failed {
                    model: model.id.clone(),
                    key: "fehler-start",
                    detail: e.to_string(),
                },
                None,
            );
            None
        }
    }
}

/// Befehlszeile für llama-server. Nur Loopback, keine eigene Web-Oberfläche,
/// kein Netzzugriff (`--offline`), eine Anfrage zur Zeit. Der zufällige
/// Schlüssel kommt über `LLAMA_API_KEY`.
pub fn server_args(model: &Model, port: u16, ctx: u64) -> Vec<OsString> {
    let mut a: Vec<OsString> = Vec::new();
    let mut push = |s: &str| a.push(s.into());
    push("--model");
    a.push(model.path.clone().into_os_string());
    for s in [
        "--host",
        "127.0.0.1",
        "--port",
        &port.to_string(),
        "--ctx-size",
        &ctx.to_string(),
        "--parallel",
        "1",
        "--no-webui",
        "--offline",
        "--no-slots",
        "--log-colors",
        "off",
        // Kein zusätzlicher Prompt-Zwischenspeicher im Arbeitsspeicher
        // (Standard wären bis zu 8 GiB).
        "--cache-ram",
        "0",
    ] {
        a.push(s.into());
    }
    a
}

/// Freier Port auf 127.0.0.1 (kurz belegt und wieder freigegeben).
fn free_port() -> Option<u16> {
    std::net::TcpListener::bind(("127.0.0.1", 0))
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .ok()
}

/// Zufälliger Schlüssel: Nur funkloch-ki kann mit llama-server sprechen,
/// auch keine andere Webseite im Browser (DNS-Rebinding).
fn random_key() -> String {
    let mut b = [0u8; 24];
    if getrandom::fill(&mut b).is_err() {
        // Notweg: Zeit und Prozessnummer (schwächer, aber nie leer).
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        return format!("{t:x}{:x}", std::process::id());
    }
    hex::encode(b)
}

fn collect_stderr(stderr: impl std::io::Read, tail: &Mutex<VecDeque<String>>) {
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
        let lower = line.to_ascii_lowercase();
        if lower.contains("error") || lower.contains("failed") || lower.contains("warn") {
            eprintln!("llama-server: {line}");
        }
        if let Ok(mut t) = tail.lock() {
            if t.len() >= TAIL {
                t.pop_front();
            }
            t.push_back(line.chars().take(500).collect());
        }
    }
}

/// Die aussagekräftigste der letzten Zeilen (Fehler bevorzugt).
fn last_error(tail: &Mutex<VecDeque<String>>) -> String {
    // stderr kann noch nachlaufen.
    std::thread::sleep(Duration::from_millis(100));
    let t = tail.lock().map(|t| t.clone()).unwrap_or_default();
    t.iter()
        .rev()
        .find(|l| {
            let l = l.to_ascii_lowercase();
            l.contains("error") || l.contains("failed") || l.contains("cannot")
        })
        .or_else(|| t.back())
        .cloned()
        .unwrap_or_default()
}

/// Laienverständliche Meldung für ein unerwartetes Ende.
pub fn failure_key(code: Option<i32>, detail: &str, was_ready: bool) -> &'static str {
    let d = detail.to_ascii_lowercase();
    // Windows: STATUS_DLL_NOT_FOUND (0xC0000135) – meist fehlt die
    // Microsoft-Laufzeitumgebung (Visual C++ Redistributable).
    if code == Some(0xC000_0135_u32 as i32) {
        return "fehler-windows-laufzeit";
    }
    if d.contains("error while loading shared libraries") || d.contains("library not loaded") {
        return "fehler-bibliothek";
    }
    if code == Some(127) || code == Some(126) {
        return "fehler-programm-fehlt";
    }
    if d.contains("out of memory")
        || d.contains("failed to allocate")
        || d.contains("unable to allocate")
        || code == Some(128 + 9)
    {
        return "fehler-speicher";
    }
    if d.contains("unknown model architecture") || d.contains("failed to load model") {
        return "fehler-modell";
    }
    if was_ready {
        "fehler-abgestuerzt"
    } else {
        "fehler-start"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_messages() {
        assert_eq!(
            failure_key(Some(-1_073_741_515), "", false),
            "fehler-windows-laufzeit"
        );
        assert_eq!(
            failure_key(
                Some(127),
                "error while loading shared libraries: libgomp.so.1",
                false
            ),
            "fehler-bibliothek"
        );
        assert_eq!(
            failure_key(
                Some(1),
                "llama_model_load: error loading model: unknown model architecture: 'xyz'",
                false
            ),
            "fehler-modell"
        );
        assert_eq!(failure_key(Some(137), "", true), "fehler-speicher");
        assert_eq!(failure_key(Some(1), "", true), "fehler-abgestuerzt");
        assert_eq!(failure_key(Some(1), "", false), "fehler-start");
    }

    #[test]
    fn args_are_local_only() {
        let m = Model {
            id: "m".into(),
            name: "M".into(),
            path: PathBuf::from("/x/m.gguf"),
            size: 1,
            info: Default::default(),
        };
        let a: Vec<String> = server_args(&m, 4242, 4096)
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        let pos = |s: &str| a.iter().position(|x| x == s).unwrap();
        assert_eq!(a[pos("--host") + 1], "127.0.0.1");
        assert_eq!(a[pos("--port") + 1], "4242");
        assert!(!a.iter().any(|x| x.contains("api-key")));
        assert!(a.contains(&"--offline".to_string()));
        assert!(a.contains(&"--no-webui".to_string()));
        assert_eq!(random_key().len(), 48);
        assert_ne!(random_key(), random_key());
    }
}
