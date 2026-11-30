//! Befehlszeile (FUNKLOCH.md §6) und Ablauf des Programms.
//!
//! ```text
//! funkloch-wiki --bind 127.0.0.1 --port 0 --pack <datei.zim|ordner> … --lang de
//! ```
//!
//! Sobald der Server bereit ist, steht auf stdout genau eine Zeile
//! `{"event":"ready","url":"http://127.0.0.1:53412/"}`; alles andere geht nach stderr.
//!
//! Beenden: SIGTERM/Prozessende, Strg+C – oder wenn stdin eine Pipe ist und
//! geschlossen wird. Der Launcher startet das Modul mit einer Pipe als stdin;
//! stürzt er ab oder schließt sie, endet das Modul von selbst (kein verwaister Server).

use std::io::Write;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;

use crate::library::Library;
use crate::server::{self, App};

/// Ausgewertete Befehlszeile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Adresse, an die gebunden wird (Standard `127.0.0.1`).
    pub bind: IpAddr,
    /// Port (0 = frei wählen).
    pub port: u16,
    /// ZIM-Dateien oder Ordner mit ZIM-Dateien.
    pub packs: Vec<PathBuf>,
    /// Sprache der Oberfläche.
    pub lang: String,
    /// Pfadpräfix hinter einem Reverse-Proxy (Standard `/`).
    pub base_path: String,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 0,
            packs: Vec::new(),
            lang: "de".into(),
            base_path: "/".into(),
        }
    }
}

/// Was das Programm tun soll.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// Server starten.
    Run(Options),
    /// Version ausgeben.
    Version,
    /// Hilfe ausgeben.
    Help,
}

/// Kurzhilfe.
pub const USAGE: &str = "funkloch-wiki – liest ZIM-Archive (z. B. Wikipedia) offline\n\n\
Aufruf: funkloch-wiki [--bind ADRESSE] [--port PORT] [--pack DATEI|ORDNER]... [--lang de] [--base-path /pfad]\n\n\
  --bind   Adresse (Standard 127.0.0.1; 0.0.0.0 = im lokalen Netz sichtbar)\n\
  --port   Port (Standard 0 = frei wählen)\n\
  --pack   ZIM-Datei oder Ordner mit ZIM-Dateien (mehrfach möglich)\n\
  --lang   Sprache der Oberfläche (Standard de)\n\
  --base-path  Pfadpräfix hinter einem Reverse-Proxy (Standard /), z. B. /wiki\n\
  --version, --help\n";

/// Wertet die Argumente aus (ohne Programmname).
pub fn parse(args: impl IntoIterator<Item = std::ffi::OsString>) -> Result<Command, String> {
    let mut o = Options::default();
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let a_str = a.to_string_lossy().into_owned();
        let (name, inline) = match a_str.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n.to_string(), Some(v.to_string())),
            _ => (a_str.clone(), None),
        };
        let mut value = |what: &str| -> Result<std::ffi::OsString, String> {
            match &inline {
                Some(v) => Ok(v.into()),
                None => it.next().ok_or_else(|| format!("{what} needs a value")),
            }
        };
        match name.as_str() {
            "--version" | "-V" => return Ok(Command::Version),
            "--help" | "-h" => return Ok(Command::Help),
            "--bind" => {
                let v = value("--bind")?;
                o.bind = v
                    .to_string_lossy()
                    .parse()
                    .map_err(|_| format!("--bind: invalid IP address {:?}", v))?;
            }
            "--port" => {
                let v = value("--port")?;
                o.port = v
                    .to_string_lossy()
                    .parse()
                    .map_err(|_| format!("--port: invalid port {:?}", v))?;
            }
            "--pack" => o.packs.push(PathBuf::from(value("--pack")?)),
            "--lang" => o.lang = value("--lang")?.to_string_lossy().into_owned(),
            "--base-path" => {
                let v = value("--base-path")?.to_string_lossy().into_owned();
                if !v.starts_with('/') {
                    return Err(format!("--base-path must start with '/': {v:?}"));
                }
                o.base_path = v;
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(Command::Run(o))
}

/// Startet den Server, schreibt die `ready`-Zeile und wartet.
pub fn run(o: Options) -> Result<(), String> {
    let lib = Library::open(&o.packs);
    server::log(&format!("archives: {}", server::describe(&lib)));
    let lan = !o.bind.is_loopback();
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(4, 16);
    let running = server::start(o.bind, o.port, workers, |port| {
        App::new(lib, &o.lang, port, lan).with_base_path(&o.base_path)
    })
    .map_err(|e| format!("cannot listen on {}:{}: {e}", o.bind, o.port))?;
    let line = serde_json::json!({"event": "ready", "url": running.url()}).to_string();
    {
        let mut out = std::io::stdout().lock();
        writeln!(out, "{line}")
            .and_then(|_| out.flush())
            .map_err(|e| format!("stdout: {e}"))?;
    }
    server::log(&format!("listening on {}", running.url()));
    if stdin_is_pipe() {
        // Der Launcher hält stdin offen. Ende der Pipe = Launcher weg → beenden.
        let mut sink = [0u8; 256];
        let mut stdin = std::io::stdin().lock();
        loop {
            match std::io::Read::read(&mut stdin, &mut sink) {
                Ok(0) => break,
                Ok(_) => continue,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        server::log("stdin closed, shutting down");
        running.stop();
        Ok(())
    } else {
        loop {
            std::thread::park();
        }
    }
}

/// Ist stdin eine Pipe (oder ein Socket)? Nur dann wird auf ihr Ende gewartet –
/// so endet ein Aufruf mit `< /dev/null` oder aus einem Terminal nicht sofort.
fn stdin_is_pipe() -> bool {
    #[cfg(unix)]
    {
        use std::os::fd::AsFd;
        use std::os::unix::fs::FileTypeExt;
        let Ok(fd) = std::io::stdin().as_fd().try_clone_to_owned() else {
            return false;
        };
        std::fs::File::from(fd)
            .metadata()
            .map(|m| m.file_type().is_fifo() || m.file_type().is_socket())
            .unwrap_or(false)
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetFileType(handle: *mut std::ffi::c_void) -> u32;
        }
        const FILE_TYPE_PIPE: u32 = 3;
        // SAFETY: GetFileType liest nur den Typ eines gültigen Handles.
        unsafe {
            GetFileType(std::io::stdin().as_raw_handle() as *mut std::ffi::c_void) == FILE_TYPE_PIPE
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<Command, String> {
        parse(args.iter().map(std::ffi::OsString::from))
    }

    #[test]
    fn parses_spec_command_line() {
        let Command::Run(o) = p(&[
            "--bind",
            "127.0.0.1",
            "--port",
            "0",
            "--pack",
            "a.zim",
            "--pack",
            "b",
            "--lang",
            "de",
        ])
        .unwrap() else {
            panic!()
        };
        assert_eq!(o.port, 0);
        assert_eq!(o.packs, vec![PathBuf::from("a.zim"), PathBuf::from("b")]);
        assert_eq!(o.lang, "de");
        assert!(o.bind.is_loopback());
        let Command::Run(o) = p(&["--bind=0.0.0.0", "--port=8080"]).unwrap() else {
            panic!()
        };
        assert!(o.bind.is_unspecified());
        assert_eq!(o.port, 8080);
        assert_eq!(p(&["--version"]).unwrap(), Command::Version);
        assert!(p(&["--port", "x"]).is_err());
        assert!(p(&["--bind", "localhost"]).is_err());
        assert!(p(&["--pack"]).is_err());
        assert!(p(&["--frobnicate"]).is_err());
        let Command::Run(o) = p(&["--base-path", "/wiki"]).unwrap() else {
            panic!()
        };
        assert_eq!(o.base_path, "/wiki");
        assert!(p(&["--base-path", "wiki"]).is_err());
    }
}
