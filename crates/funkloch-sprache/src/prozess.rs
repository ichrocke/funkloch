//! Startet `whisper-server` so, dass er **nie verwaist** zurückbleibt – auch
//! nicht, wenn `funkloch-sprache` abstürzt oder hart beendet wird.
//!
//! - **Unix (Linux, macOS):** Zwischen `funkloch-sprache` und `whisper-server` sitzt
//!   ein kleiner Hüter-Prozess (dasselbe Programm, Aufruf `--hueter`). Seine
//!   Standardeingabe ist eine Pipe, deren Schreibende nur `funkloch-sprache` hält.
//!   Endet `funkloch-sprache` – egal wie, auch durch `kill -9` oder einen Absturz –,
//!   schließt das Betriebssystem die Pipe; der Hüter beendet dann
//!   `whisper-server` (erst SIGTERM, nach 1,5 s SIGKILL an dessen Prozessgruppe)
//!   und sich selbst. macOS kennt kein „Signal beim Tod des Elternprozesses“;
//!   die Pipe funktioniert überall gleich. Unter Linux kommt zusätzlich
//!   `PR_SET_PDEATHSIG` dazu (Hüter: SIGTERM, whisper-server: SIGKILL), das
//!   greift sogar, wenn der Hüter selbst hart beendet wird.
//! - **Windows:** `whisper-server` kommt in ein Job-Objekt mit
//!   `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`. Das Handle hält nur `funkloch-sprache`;
//!   endet der Prozess, schließt Windows das Handle und beendet den Job.
//!
//! Übernommen aus Funkloch KI (`crates/funkloch-ki/src/prozess.rs`).
//! `PR_SET_PDEATHSIG` ist unter Linux an den startenden *Thread* gebunden.
//! Erkannt wird in kurzlebigen Threads (Lebenszeichen an den Browser), deshalb
//! startet [`starten`] den Prozess immer aus einem eigenen, dauerhaft
//! laufenden Thread.

use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::{Child, ChildStderr, Command, ExitStatus, Stdio};
#[cfg(unix)]
use std::time::{Duration, Instant};

type Ergebnis = io::Result<(Kind, ChildStderr)>;
type Auftrag = (
    std::path::PathBuf,
    Vec<OsString>,
    std::sync::mpsc::Sender<Ergebnis>,
);

/// Startet wie [`Kind::start`] (ohne zusätzliche Umgebung), aber immer aus
/// demselben, dauerhaft laufenden Thread.
pub fn starten(program: &Path, args: &[OsString]) -> Ergebnis {
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{Mutex, OnceLock};
    static STARTER: OnceLock<Mutex<Sender<Auftrag>>> = OnceLock::new();
    let tx = STARTER
        .get_or_init(|| {
            let (tx, rx) = channel::<Auftrag>();
            std::thread::Builder::new()
                .name("prozess-starter".into())
                .spawn(move || {
                    for (p, a, antwort) in rx {
                        let _ = antwort.send(Kind::start(&p, &a, &[]));
                    }
                })
                .expect("Thread für Kindprozesse");
            Mutex::new(tx)
        })
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let (atx, arx) = channel();
    tx.send((program.to_path_buf(), args.to_vec(), atx))
        .map_err(|_| io::Error::other("Starter-Thread fehlt"))?;
    arx.recv()
        .map_err(|_| io::Error::other("Starter-Thread fehlt"))?
}

/// Wartezeit zwischen freundlichem und hartem Beenden.
#[cfg(unix)]
const GRACE: Duration = Duration::from_millis(1500);

/// Ein laufender `whisper-server` (unter Unix: dessen Hüter).
pub struct Kind {
    child: Child,
    #[cfg(unix)]
    pipe: Option<std::process::ChildStdin>,
    #[cfg(windows)]
    _job: job::Job,
}

impl Kind {
    /// Startet `program args…` geschützt, mit zusätzlichen Umgebungsvariablen
    /// (nicht in der Prozessliste sichtbar); stderr wird als Pipe zurückgegeben.
    pub fn start(
        program: &Path,
        args: &[OsString],
        env: &[(&str, &str)],
    ) -> io::Result<(Kind, ChildStderr)> {
        #[cfg(unix)]
        {
            let exe = std::env::current_exe()?;
            let mut cmd = Command::new(exe);
            cmd.arg("--hueter")
                .arg(program)
                .args(args)
                .envs(env.iter().copied())
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::piped());
            #[cfg(target_os = "linux")]
            {
                use std::os::unix::process::CommandExt;
                let parent = std::process::id();
                // SAFETY: zwischen fork und exec nur async-signal-sichere Aufrufe.
                unsafe {
                    cmd.pre_exec(move || {
                        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                        if libc::getppid() != parent as libc::pid_t {
                            libc::_exit(0);
                        }
                        Ok(())
                    });
                }
            }
            let mut child = cmd.spawn()?;
            let pipe = child.stdin.take();
            let err = child.stderr.take().expect("stderr ist eine Pipe");
            Ok((Kind { child, pipe }, err))
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            /// Kein Konsolenfenster öffnen.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let job = job::Job::new()?;
            let mut child = Command::new(program)
                .args(args)
                .envs(env.iter().copied())
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()?;
            if let Err(e) = job.assign(&child) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
            let err = child.stderr.take().expect("stderr ist eine Pipe");
            Ok((Kind { child, _job: job }, err))
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = (program, args, env);
            Err(io::Error::other("nicht unterstützt"))
        }
    }

    /// Prozessnummer (unter Unix die des Hüters).
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Ist der Prozess beendet? Dann mit Status.
    pub fn try_wait(&mut self) -> Option<ExitStatus> {
        self.child.try_wait().ok().flatten()
    }

    /// Beendet `whisper-server` und wartet darauf (höchstens etwa 3 s).
    pub fn stop(&mut self) {
        #[cfg(unix)]
        {
            // Pipe schließen → der Hüter beendet whisper-server und sich selbst.
            drop(self.pipe.take());
            let t = Instant::now();
            while t.elapsed() < GRACE + Duration::from_secs(1) {
                if self.try_wait().is_some() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Kind {
    fn drop(&mut self) {
        if self.try_wait().is_none() {
            self.stop();
        }
    }
}

/// Der Hüter (nur Unix): startet `program args…` in einer eigenen
/// Prozessgruppe und beendet es, sobald die Standardeingabe endet oder ein
/// Signal kommt. Kehrt nicht zurück.
#[cfg(unix)]
pub fn hueter(mut args: Vec<OsString>) -> ! {
    use std::io::Read;
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    use std::sync::mpsc;

    if args.is_empty() {
        eprintln!("funkloch-sprache --hueter: Programm fehlt");
        std::process::exit(2);
    }
    let program = args.remove(0);
    let me = std::process::id();
    let mut cmd = Command::new(&program);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit());
    // SAFETY: zwischen fork und exec nur async-signal-sichere Aufrufe.
    unsafe {
        cmd.pre_exec(move || {
            libc::setpgid(0, 0);
            #[cfg(target_os = "linux")]
            {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                if libc::getppid() != me as libc::pid_t {
                    libc::_exit(0);
                }
            }
            let _ = me;
            Ok(())
        });
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            eprintln!(
                "funkloch-sprache: {} kann nicht gestartet werden: {e}",
                Path::new(&program).display()
            );
            // 127 = „Programm nicht gefunden“, wie in der Shell.
            std::process::exit(if e.kind() == io::ErrorKind::NotFound {
                127
            } else {
                126
            });
        }
    };
    let pgid = child.id() as libc::pid_t;

    let (tx, rx) = mpsc::channel::<()>();
    let t = tx.clone();
    let _ = ctrlc::set_handler(move || {
        let _ = t.send(());
    });
    std::thread::spawn(move || {
        let mut buf = [0u8; 64];
        let mut stdin = std::io::stdin().lock();
        while matches!(stdin.read(&mut buf), Ok(n) if n > 0) {}
        let _ = tx.send(());
    });

    loop {
        if let Ok(Some(status)) = child.try_wait() {
            let code = status
                .code()
                .unwrap_or_else(|| 128 + status.signal().unwrap_or(0));
            std::process::exit(code);
        }
        if rx.recv_timeout(Duration::from_millis(100)).is_ok() {
            break;
        }
    }
    // Beenden: erst freundlich, dann hart – an die ganze Prozessgruppe.
    // SAFETY: kill mit negativer Gruppennummer betrifft nur unsere Gruppe.
    unsafe {
        libc::kill(-pgid, libc::SIGTERM);
    }
    let t = Instant::now();
    while t.elapsed() < GRACE {
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // SAFETY: wie oben; schadet nicht, wenn die Gruppe schon leer ist.
    unsafe {
        libc::kill(-pgid, libc::SIGKILL);
    }
    let _ = child.wait();
    std::process::exit(0);
}

#[cfg(windows)]
mod job {
    //! Job-Objekt: Alle Prozesse darin enden, sobald das letzte Handle schließt.
    use std::io;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    pub struct Job(HANDLE);

    // SAFETY: Das Handle wird nur von diesem Objekt benutzt und geschlossen.
    unsafe impl Send for Job {}

    impl Job {
        pub fn new() -> io::Result<Job> {
            // SAFETY: Aufrufe nach Windows-Dokumentation; Struktur ist nullinitialisiert.
            unsafe {
                let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if h.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let ok = SetInformationJobObject(
                    h,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast(),
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if ok == 0 {
                    let e = io::Error::last_os_error();
                    CloseHandle(h);
                    return Err(e);
                }
                Ok(Job(h))
            }
        }

        pub fn assign(&self, child: &Child) -> io::Result<()> {
            // SAFETY: beide Handles sind gültig, solange self und child leben.
            let ok = unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle()) };
            if ok == 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: Handle stammt von CreateJobObjectW. Schließen beendet den Job.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}
