//! Der „Motor“: lädt Sprachmodelle in `llama-server` (erst bei Bedarf) oder
//! benutzt einen vorhandenen Server (`--server-url`).
//!
//! Ein eigener, dauerhaft laufender Thread besitzt den Kindprozess. Er startet
//! ihn, prüft `/health`, bis das Modell geladen ist, bemerkt Abstürze und
//! beendet ihn beim Modellwechsel oder Programmende. Den Zustand liest die
//! Oberfläche über [`Motor::snapshot`].
//!
//! Grafikkarte: Im Modus „Automatisch“ entscheidet llama.cpp selbst (Metal
//! unter macOS, Vulkan in der Vulkan-Variante des Pakets). „Aus“ startet
//! llama-server mit `--device none` (nichts wird ausgelagert, alles rechnet
//! der Prozessor). Scheitert im Modus „Automatisch“ der Start oder das Laden
//! und liegt eine Grafik-Bibliothek von llama.cpp neben dem Programm, wird
//! einmal ohne Grafikkarte neu gestartet (siehe [`retry_without_gpu`]).

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use funkloch_core::platform::GpuChoice;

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
    /// Modell laden; `bool` = Grafikkarte benutzen, wenn möglich.
    Load(String, bool),
    Unload,
    Shutdown(Sender<()>),
}

struct Shared {
    state: State,
    since: Instant,
    target: Option<Target>,
    remote_models: Option<(Instant, Result<Vec<String>, String>)>,
    /// Läuft bzw. lädt das aktuelle Modell mit Grafikkarte (Modus „Automatisch“)?
    gpu: bool,
    /// `FUNKLOCH_GRAFIKKARTE=aus`: nie die Grafikkarte.
    gpu_forced_off: bool,
    /// Die Grafikkarte ist in dieser Sitzung gescheitert, der Prozessor hat
    /// übernommen: bis zum Programmende ohne Grafikkarte.
    gpu_fallback: bool,
}

impl Shared {
    /// Wird mit Grafikkarte gestartet, wenn der Nutzer `wish` gewählt hat?
    fn effective_gpu(&self, wish: bool) -> bool {
        wish && !self.gpu_forced_off && !self.gpu_fallback
    }
}

/// Wie die Grafikkarte gerade benutzt wird (für die Oberfläche).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GpuInfo {
    /// `FUNKLOCH_GRAFIKKARTE=aus` ist gesetzt.
    pub forced_off: bool,
    /// Die Grafikkarte ist in dieser Sitzung gescheitert; es rechnet der Prozessor.
    pub fallback: bool,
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
            gpu: false,
            gpu_forced_off: GpuChoice::from_env() == GpuChoice::Off,
            gpu_fallback: false,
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
    /// `gpu`: Grafikkarte benutzen, wenn möglich (Einstellung „Automatisch“);
    /// `false` = nur Prozessor. Läuft das Modell schon mit der anderen
    /// Einstellung, wird es neu gestartet.
    pub fn load(&self, model: &str, gpu: bool) {
        {
            // Zustand sofort umstellen, damit eine gleich folgende Abfrage
            // nicht noch den alten Zustand (z. B. einen Fehler) sieht.
            let mut s = self.shared.lock().expect("Motor-Zustand");
            let same = matches!(&s.state, State::Ready { model: m } | State::Loading { model: m, .. } if m == model)
                && (self.remote.is_some() || s.effective_gpu(gpu) == s.gpu);
            if !same && self.remote.is_none() {
                s.state = State::Loading {
                    model: model.to_string(),
                    secs: 0,
                };
                s.since = Instant::now();
                s.target = None;
            }
        }
        let _ = self.tx.send(Cmd::Load(model.to_string(), gpu));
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

    /// Wie die Grafikkarte gerade benutzt wird.
    pub fn gpu_info(&self) -> GpuInfo {
        let s = self.shared.lock().expect("Motor-Zustand");
        GpuInfo {
            forced_off: s.gpu_forced_off,
            fallback: s.gpu_fallback,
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
    /// Mit Grafikkarte gestartet (ohne `--device none`)?
    gpu: bool,
    /// Zweiter Versuch ohne Grafikkarte (es gibt keinen dritten)?
    retry: bool,
}

fn run(backend: Backend, shared: &Mutex<Shared>, rx: &Receiver<Cmd>) {
    let (program, models) = match backend {
        Backend::Own { program, models } => (program, models),
        Backend::Remote { base } => {
            // Fremder Server: „Laden“ heißt nur, das Modell auszuwählen.
            loop {
                match rx.recv() {
                    Ok(Cmd::Load(model, _)) => {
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
    let gpu_backend = has_gpu_backend(&program);
    let health = oai::agent(Duration::from_secs(2));
    let mut current: Option<Running> = None;
    let mut last_check = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Cmd::Load(id, wish)) => {
                let gpu = shared.lock().expect("Motor-Zustand").effective_gpu(wish);
                if current
                    .as_ref()
                    .is_some_and(|r| r.model == id && r.gpu == gpu)
                {
                    continue;
                }
                if let Some(mut r) = current.take() {
                    r.kind.stop();
                }
                let Some(model) = models.iter().find(|m| m.id == id) else {
                    continue;
                };
                current = spawn(&program, model, gpu, shared);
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
            let tail = r.tail.lock().map(|t| t.clone()).unwrap_or_default();
            eprintln!(
                "funkloch-ki: llama-server beendet ({status}){}",
                if detail.is_empty() {
                    String::new()
                } else {
                    format!(": {detail}")
                }
            );
            let model = r.model.clone();
            let retry = !r.ready && gpu_backend && r.gpu && retry_without_gpu(key, &tail);
            current = None;
            if retry {
                current = start_without_gpu(&program, &models, &model, shared);
            } else {
                set(shared, State::Failed { model, key, detail }, None);
            }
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
            if r.retry {
                eprintln!("funkloch-ki: ohne Grafikkarte geladen, bleibe für diese Sitzung dabei");
                shared.lock().expect("Motor-Zustand").gpu_fallback = true;
            }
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
            let retry = gpu_backend && r.gpu;
            if let Some(mut r) = current.take() {
                r.kind.stop();
            }
            if retry {
                eprintln!("funkloch-ki: Laden dauert zu lange");
                current = start_without_gpu(&program, &models, &model, shared);
                continue;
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

/// Zweiter (und letzter) Versuch nach einem gescheiterten Start mit Grafikkarte.
fn start_without_gpu(
    program: &std::path::Path,
    models: &[Model],
    id: &str,
    shared: &Mutex<Shared>,
) -> Option<Running> {
    let model = models.iter().find(|m| m.id == id)?;
    eprintln!(
        "funkloch-ki: Start mit Grafikkarte gescheitert, neuer Versuch nur mit dem Prozessor"
    );
    let mut r = spawn(program, model, false, shared)?;
    r.retry = true;
    Some(r)
}

/// Startet llama-server für ein Modell (`gpu`: Grafikkarte erlaubt).
fn spawn(
    program: &std::path::Path,
    model: &Model,
    gpu: bool,
    shared: &Mutex<Shared>,
) -> Option<Running> {
    shared.lock().expect("Motor-Zustand").gpu = gpu;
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
    let args = server_args(model, port, ctx, gpu);
    // Schlüssel über die Umgebung, damit er nicht in der Prozessliste steht.
    match Kind::start(program, &args, &[("LLAMA_API_KEY", &key)]) {
        Ok((kind, stderr)) => {
            eprintln!(
                "funkloch-ki: lade „{}“ (Prozess {}, Port {port}, {})",
                model.name,
                kind.id(),
                if gpu {
                    "Grafikkarte automatisch"
                } else {
                    "nur Prozessor"
                }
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
                gpu,
                retry: false,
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
/// Schlüssel kommt über `LLAMA_API_KEY`. Ohne `gpu` kommt `--device none`
/// dazu: llama.cpp lagert dann nichts auf eine Grafikkarte aus.
pub fn server_args(model: &Model, port: u16, ctx: u64, gpu: bool) -> Vec<OsString> {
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
    if !gpu {
        a.push("--device".into());
        a.push("none".into());
    }
    a
}

/// Liegt neben llama-server eine Grafik-Bibliothek von llama.cpp
/// (`libggml-vulkan.so`, `ggml-vulkan.dll`, `libggml-metal.dylib` …)?
/// Nur dann kann ein Start an der Grafikkarte scheitern und ein zweiter
/// Versuch ohne sie helfen. (Ein Build mit fest eingebautem Grafik-Teil fiele
/// hier durch – dann gibt es eben keinen Rückfall, nur die Fehlermeldung.)
pub fn has_gpu_backend(program: &std::path::Path) -> bool {
    const NAMES: [&str; 5] = [
        "ggml-vulkan",
        "ggml-metal",
        "ggml-cuda",
        "ggml-hip",
        "ggml-sycl",
    ];
    let Some(dir) = program.parent() else {
        return false;
    };
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            NAMES.iter().any(|n| name.contains(n))
        })
    })
}

/// Kann ein zweiter Start ohne Grafikkarte helfen? Nein bei Fehlern, die
/// sicher nichts mit ihr zu tun haben: Programm oder Laufzeitbibliothek fehlt,
/// Modelldatei fehlt oder ist unlesbar/unbekannt. Alles andere (Absturz,
/// Speicher – auch Grafikspeicher –, unklare Meldungen) bekommt einen zweiten
/// Versuch; der kostet bei echten Speicher- oder Modellfehlern nur einen
/// weiteren, meist schnell scheiternden Start.
pub fn retry_without_gpu(key: &str, tail: &VecDeque<String>) -> bool {
    if matches!(
        key,
        "fehler-programm-fehlt" | "fehler-windows-laufzeit" | "fehler-bibliothek"
    ) {
        return false;
    }
    !tail.iter().any(|l| {
        let l = l.to_ascii_lowercase();
        l.contains("unknown model architecture")
            || l.contains("failed to open gguf file")
            || l.contains("error while loading shared libraries")
            || l.contains("library not loaded")
    })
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
    fn which_failures_get_a_cpu_retry() {
        let tail = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<VecDeque<_>>();
        let vulkan = tail(&[
            "ggml_vulkan: Device memory allocation of size 123 failed.",
            "llama_model_load: error loading model: failed to allocate buffer",
            "srv load_model: failed to load model",
        ]);
        assert!(retry_without_gpu("fehler-speicher", &vulkan));
        assert!(retry_without_gpu("fehler-start", &tail(&[])));
        assert!(!retry_without_gpu("fehler-programm-fehlt", &tail(&[])));
        assert!(!retry_without_gpu("fehler-windows-laufzeit", &tail(&[])));
        assert!(!retry_without_gpu("fehler-bibliothek", &tail(&[])));
        let arch = tail(&[
            "llama_model_load: error loading model: unknown model architecture: 'xyz'",
            "srv server_run_i: exiting due to model loading error",
        ]);
        assert!(!retry_without_gpu("fehler-start", &arch));
        let missing = tail(&["gguf_init_from_file: failed to open GGUF file '/x' (No such file)"]);
        assert!(!retry_without_gpu("fehler-start", &missing));
    }

    #[test]
    fn gpu_backend_next_to_program() {
        let d = tempfile::tempdir().unwrap();
        let prog = d.path().join("llama-server");
        std::fs::write(&prog, b"").unwrap();
        assert!(!has_gpu_backend(&prog));
        std::fs::write(d.path().join("libggml-vulkan.so"), b"").unwrap();
        assert!(has_gpu_backend(&prog));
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
        let a: Vec<String> = server_args(&m, 4242, 4096, true)
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert!(
            !a.contains(&"--device".to_string()),
            "Automatisch: llama.cpp entscheidet"
        );
        let cpu: Vec<String> = server_args(&m, 4242, 4096, false)
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert_eq!(&cpu[cpu.len() - 2..], ["--device", "none"]);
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
