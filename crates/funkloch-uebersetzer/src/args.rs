//! Befehlszeile laut FUNKLOCH.md §6:
//! `funkloch-uebersetzer --bind 127.0.0.1 --port 0 --pack <datei> … --lang de --daten <ordner>`.

use std::ffi::OsString;
use std::net::IpAddr;
use std::path::PathBuf;
use std::time::Duration;

/// Einstellungen aus der Befehlszeile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    /// Adresse, an die der Server gebunden wird (Standard: nur dieser Rechner).
    pub bind: IpAddr,
    /// Port; 0 = einen freien Port suchen.
    pub port: u16,
    /// Dateien der Sprachpakete (oder Ordner mit solchen Dateien).
    pub packs: Vec<PathBuf>,
    /// Sprache der Oberfläche.
    pub lang: String,
    /// Pfadpräfix hinter einem Reverse-Proxy (z. B. `/uebersetzer`).
    pub base_path: String,
    /// Eigener Datenordner (dort liegt nur der Zwischenspeicher `modelle/`).
    pub daten: Option<PathBuf>,
    /// Pfad zu `bergamot-worker` (Standard: `bergamot/` neben dem Programm).
    pub worker: Option<PathBuf>,
    /// Rechenthreads des Workers (Standard: halbe Kernzahl, höchstens 2).
    pub threads: Option<usize>,
    /// Zeitlimit je Worker-Anfrage.
    pub zeitlimit: Duration,
    /// Laufendes Funkloch Sprache (Diktieren/Vorlesen), vom Launcher gesetzt.
    pub sprache_url: Option<String>,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            bind: IpAddr::from([127, 0, 0, 1]),
            port: 0,
            packs: Vec::new(),
            lang: "de".into(),
            base_path: "/".into(),
            daten: None,
            worker: None,
            threads: None,
            zeitlimit: Duration::from_secs(60),
            sprache_url: None,
        }
    }
}

/// Was das Programm tun soll.
#[derive(Debug, PartialEq, Eq)]
// Wird einmal beim Start gebaut; die Größe spielt keine Rolle (Clippy meldet sie nur
// unter Windows, wo Pfade breiter sind).
#[allow(clippy::large_enum_variant)]
pub enum Command {
    /// Server starten.
    Run(Args),
    /// Hilfe ausgeben.
    Help,
    /// Version ausgeben.
    Version,
}

/// Hilfetext.
pub const HELP: &str = "\
Funkloch Übersetzer – Texte offline übersetzen, auf diesem Rechner

Aufruf:
  funkloch-uebersetzer [--bind <adresse>] [--port <port>] [--pack <datei>]…
                       [--lang <sprache>] [--daten <ordner>]

  --bind <adresse>    Netzwerkadresse (Standard 127.0.0.1 = nur dieser Rechner)
  --port <port>       Port (Standard 0 = freien Port suchen)
  --pack <datei>      Datei eines Sprachpakets (<von>-<nach>.<name>.zst) oder
                      Ordner mit solchen Dateien (mehrfach möglich)
  --lang <sprache>    Sprache der Oberfläche (Standard de)
  --base-path <pfad>  Pfadpräfix hinter einem Reverse-Proxy (Standard /)
  --daten <ordner>    Datenordner; die Modelle werden nach <ordner>/modelle entpackt
  --worker <pfad>     Programm bergamot-worker (Standard: bergamot/ neben diesem Programm)
  --threads <n>       Rechenthreads (1–16, Standard: halbe Kernzahl, höchstens 2)
  --zeitlimit <s>     Zeitlimit je Textstück in Sekunden (1–600, Standard 60)
  --sprache-url <url> Laufendes Funkloch Sprache für Diktieren und Vorlesen, z. B.
                      http://127.0.0.1:5000/ (nur dieser Rechner)
  --version           Version anzeigen
";

/// Liest die Argumente (ohne Programmnamen).
pub fn parse<I: IntoIterator<Item = OsString>>(args: I) -> Result<Command, String> {
    let mut out = Args::default();
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let text = arg.to_string_lossy().into_owned();
        let (name, inline) = match text.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n.to_string(), Some(OsString::from(v))),
            _ => (text.clone(), None),
        };
        let mut value = |what: &str| -> Result<OsString, String> {
            match inline.clone() {
                Some(v) => Ok(v),
                None => it
                    .next()
                    .ok_or_else(|| format!("{what} braucht einen Wert")),
            }
        };
        let mut string = |what: &str| value(what).map(|v| v.to_string_lossy().into_owned());
        match name.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "--bind" => {
                let s = string("--bind")?;
                out.bind = s
                    .trim_matches(|c| c == '[' || c == ']')
                    .parse()
                    .map_err(|_| format!("--bind: keine IP-Adresse: {s}"))?;
            }
            "--port" => {
                let s = string("--port")?;
                out.port = s.parse().map_err(|_| format!("--port: keine Zahl: {s}"))?;
            }
            "--pack" => out.packs.push(PathBuf::from(value("--pack")?)),
            "--lang" => out.lang = string("--lang")?,
            "--base-path" => out.base_path = string("--base-path")?,
            "--daten" => out.daten = Some(PathBuf::from(value("--daten")?)),
            "--worker" => out.worker = Some(PathBuf::from(value("--worker")?)),
            "--threads" => {
                let s = string("--threads")?;
                let n: usize = s
                    .parse()
                    .ok()
                    .filter(|n| (1..=16).contains(n))
                    .ok_or_else(|| format!("--threads: 1 bis 16, nicht {s}"))?;
                out.threads = Some(n);
            }
            "--zeitlimit" => {
                let s = string("--zeitlimit")?;
                let n: u64 = s
                    .parse()
                    .ok()
                    .filter(|n| (1..=600).contains(n))
                    .ok_or_else(|| format!("--zeitlimit: 1 bis 600 Sekunden, nicht {s}"))?;
                out.zeitlimit = Duration::from_secs(n);
            }
            "--sprache-url" => out.sprache_url = Some(string("--sprache-url")?),
            other => return Err(format!("unbekanntes Argument: {other}")),
        }
    }
    Ok(Command::Run(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(v: &[&str]) -> Result<Command, String> {
        parse(v.iter().map(OsString::from))
    }

    #[test]
    fn launcher_command_line() {
        let Command::Run(a) = run(&[
            "--bind",
            "127.0.0.1",
            "--port",
            "0",
            "--pack",
            "/p/de-en.model.deen.intgemm.alphas.bin.zst",
            "--pack=/p/de-en.vocab.deen.spm.zst",
            "--lang",
            "de",
            "--daten",
            "/d/moduldaten/funkloch-uebersetzer",
            "--base-path",
            "/uebersetzer",
            "--sprache-url",
            "http://127.0.0.1:5000/",
        ])
        .unwrap() else {
            panic!("erwartet Run")
        };
        assert_eq!(a.packs.len(), 2);
        assert_eq!(a.base_path, "/uebersetzer");
        assert_eq!(
            a.daten.as_deref(),
            Some(std::path::Path::new("/d/moduldaten/funkloch-uebersetzer"))
        );
        assert_eq!(a.zeitlimit, Duration::from_secs(60));
        assert_eq!(a.threads, None);
        assert_eq!(a.sprache_url.as_deref(), Some("http://127.0.0.1:5000/"));
    }

    #[test]
    fn defaults_and_errors() {
        assert_eq!(run(&[]).unwrap(), Command::Run(Args::default()));
        assert_eq!(run(&["--version"]).unwrap(), Command::Version);
        assert!(run(&["--port", "70000"]).is_err());
        assert!(run(&["--threads", "0"]).is_err());
        assert!(run(&["--threads", "17"]).is_err());
        assert!(run(&["--zeitlimit", "0"]).is_err());
        assert!(run(&["--bind", "localhost"]).is_err());
        assert!(run(&["--gibtsnicht"]).is_err());
        let Command::Run(a) = run(&["--threads=2", "--zeitlimit", "5"]).unwrap() else {
            panic!()
        };
        assert_eq!((a.threads, a.zeitlimit), (Some(2), Duration::from_secs(5)));
    }
}
