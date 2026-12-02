//! Befehlszeile laut FUNKLOCH.md §6:
//! `funkloch-sprache --bind 127.0.0.1 --port 0 --pack <datei> … --lang de`.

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
    /// Paketdateien (Whisper-Modelle, Dateien der Stimmen) oder Ordner damit.
    pub packs: Vec<PathBuf>,
    /// Sprache der Oberfläche.
    pub lang: String,
    /// Pfadpräfix hinter einem Reverse-Proxy (z. B. `/sprache`).
    pub base_path: String,
    /// Datenordner (wird angenommen, aber nicht gebraucht: nichts wird gespeichert).
    pub daten: Option<PathBuf>,
    /// Programm `whisper-server` (Standard: `whisper/` neben dem Programm).
    pub whisper: Option<PathBuf>,
    /// Programm `espeak-ng` (Standard: `espeak/` neben dem Programm; die Daten
    /// liegen in `espeak-ng-data/` daneben).
    pub espeak: Option<PathBuf>,
    /// Rechenthreads (Spracheingabe und Vorlesen).
    pub threads: Option<usize>,
    /// Zeitlimit für eine Erkennung (whisper-server).
    pub zeitlimit: Duration,
    /// Nach so langer Ruhe wird `whisper-server` beendet und die Stimme entladen.
    pub leerlauf: Duration,
    /// Nur für Tests: statt sherpa-onnx einen Ton erzeugen.
    pub synth_attrappe: bool,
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
            whisper: None,
            espeak: None,
            threads: None,
            zeitlimit: Duration::from_secs(600),
            leerlauf: Duration::from_secs(300),
            synth_attrappe: false,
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
    Run(Box<Args>),
    /// Hilfe ausgeben.
    Help,
    /// Version ausgeben.
    Version,
}

/// Hilfetext.
pub const HELP: &str = "\
Funkloch Sprache – Spracheingabe und Vorlesen, offline auf diesem Rechner

Aufruf:
  funkloch-sprache [--bind <adresse>] [--port <port>] [--pack <datei>]…
                   [--lang <sprache>]

  --bind <adresse>    Netzwerkadresse (Standard 127.0.0.1 = nur dieser Rechner)
  --port <port>       Port (Standard 0 = freien Port suchen)
  --pack <datei>      Whisper-Modell (ggml-*.bin) oder Datei einer Stimme
                      (<stimme>.onnx, .tokens.txt, .stimme.json, .MODEL_CARD.txt)
                      oder ein Ordner mit solchen Dateien (mehrfach möglich)
  --lang <sprache>    Sprache der Oberfläche (Standard de)
  --base-path <pfad>  Pfadpräfix hinter einem Reverse-Proxy (Standard /)
  --daten <ordner>    wird angenommen, aber nicht benutzt (nichts wird gespeichert)
  --whisper <pfad>    Programm whisper-server (Standard: whisper/ neben diesem Programm)
  --espeak <pfad>     Programm espeak-ng (Standard: espeak/ neben diesem Programm)
  --threads <n>       Rechenthreads (1–16, Standard: halbe Kernzahl, höchstens 4)
  --zeitlimit <s>     Zeitlimit je Erkennung in Sekunden (5–3600, Standard 600)
  --leerlauf <s>      Spracherkennung nach so vielen Sekunden Ruhe beenden
                      (1–86400, Standard 300)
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
        match name.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "--bind" => {
                let s = value("--bind")?.to_string_lossy().into_owned();
                out.bind = s
                    .trim_matches(|c| c == '[' || c == ']')
                    .parse()
                    .map_err(|_| format!("--bind: keine IP-Adresse: {s}"))?;
            }
            "--port" => out.port = zahl("--port", &value("--port")?, 0, 65535)? as u16,
            "--pack" => out.packs.push(PathBuf::from(value("--pack")?)),
            "--lang" => out.lang = value("--lang")?.to_string_lossy().into_owned(),
            "--base-path" => out.base_path = value("--base-path")?.to_string_lossy().into_owned(),
            "--daten" => out.daten = Some(PathBuf::from(value("--daten")?)),
            "--whisper" => out.whisper = Some(PathBuf::from(value("--whisper")?)),
            "--espeak" => out.espeak = Some(PathBuf::from(value("--espeak")?)),
            "--threads" => {
                out.threads = Some(zahl("--threads", &value("--threads")?, 1, 16)? as usize)
            }
            "--zeitlimit" => {
                out.zeitlimit =
                    Duration::from_secs(zahl("--zeitlimit", &value("--zeitlimit")?, 5, 3600)?)
            }
            "--leerlauf" => {
                out.leerlauf =
                    Duration::from_secs(zahl("--leerlauf", &value("--leerlauf")?, 1, 86_400)?)
            }
            "--synth-attrappe" => out.synth_attrappe = true,
            other => return Err(format!("unbekanntes Argument: {other}")),
        }
    }
    Ok(Command::Run(Box::new(out)))
}

/// Liest eine Zahl im Bereich `min..=max`.
fn zahl(what: &str, s: &OsString, min: u64, max: u64) -> Result<u64, String> {
    let s = s.to_string_lossy();
    s.parse::<u64>()
        .ok()
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| format!("{what}: {min} bis {max}, nicht {s}"))
}

/// Standard-Threadzahl: halbe Kernzahl, mindestens 1, höchstens 4.
pub fn standard_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get() / 2)
        .unwrap_or(2)
        .clamp(1, 4)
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
            "/p/sprache-erkennung-mittel/1/ggml-small-q5_1.bin",
            "--pack=/p/stimme-de-kerstin/1/de_DE-kerstin-medium.onnx",
            "--lang",
            "de",
            "--base-path",
            "/sprache",
        ])
        .unwrap() else {
            panic!("erwartet Run")
        };
        assert_eq!(a.packs.len(), 2);
        assert_eq!(a.base_path, "/sprache");
        assert_eq!(a.zeitlimit, Duration::from_secs(600));
        assert_eq!(a.leerlauf, Duration::from_secs(300));
        assert!(!a.synth_attrappe);
    }

    #[test]
    fn defaults_and_errors() {
        assert_eq!(run(&[]).unwrap(), Command::Run(Box::default()));
        assert_eq!(run(&["--version"]).unwrap(), Command::Version);
        assert_eq!(run(&["-h"]).unwrap(), Command::Help);
        assert!(run(&["--port", "70000"]).is_err());
        assert!(run(&["--threads", "0"]).is_err());
        assert!(run(&["--zeitlimit", "1"]).is_err());
        assert!(run(&["--leerlauf", "0"]).is_err());
        assert!(run(&["--bind", "localhost"]).is_err());
        assert!(run(&["--pack"]).is_err());
        assert!(run(&["--gibtsnicht"]).is_err());
        let Command::Run(a) = run(&["--threads=2", "--leerlauf", "5", "--synth-attrappe"]).unwrap()
        else {
            panic!()
        };
        assert_eq!(a.threads, Some(2));
        assert_eq!(a.leerlauf, Duration::from_secs(5));
        assert!(a.synth_attrappe);
        assert!((1..=4).contains(&standard_threads()));
    }
}
