//! Befehlszeile laut FUNKLOCH.md §6 plus `--daten` und `--nur-lesen`:
//! `funkloch-notizen --bind 127.0.0.1 --port 0 --lang de [--daten <ordner>]`.

use std::ffi::OsString;
use std::net::IpAddr;
use std::path::PathBuf;

/// Einstellungen aus der Befehlszeile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    /// Adresse, an die der Server gebunden wird. Nur Loopback ist erlaubt.
    pub bind: IpAddr,
    /// Port; 0 = einen freien Port suchen.
    pub port: u16,
    /// Sprache der Oberfläche.
    pub lang: String,
    /// Pfadpräfix, unter dem ein Reverse-Proxy das Modul anbietet (z. B. `/notizen`).
    pub base_path: String,
    /// Ordner der Notizen; `None` = `<Funkloch-Datenverzeichnis>/moduldaten/funkloch-notizen`.
    pub daten: Option<PathBuf>,
    /// Alle schreibenden Wege sperren.
    pub nur_lesen: bool,
    /// Anzahl der übergebenen `--pack`-Argumente (werden ignoriert).
    pub ignored_packs: usize,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            bind: IpAddr::from([127, 0, 0, 1]),
            port: 0,
            lang: "de".into(),
            base_path: "/".into(),
            daten: None,
            nur_lesen: false,
            ignored_packs: 0,
        }
    }
}

/// Was das Programm tun soll.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// Server starten.
    Run(Args),
    /// Hilfe ausgeben.
    Help,
    /// Version ausgeben.
    Version,
}

/// Hilfetext (die Befehlszeile ist für den Launcher gedacht, daher knapp).
pub const HELP: &str = "\
Funkloch Notizen – einfache Notizen, lokal gespeichert, im Browser bedient

Aufruf:
  funkloch-notizen [--port <port>] [--lang <sprache>] [--daten <ordner>] [--nur-lesen]

  --bind <adresse>  Netzwerkadresse (nur 127.0.0.1 oder ::1; für das Heimnetz
                    gibt es das Freigabe-Modul)
  --port <port>     Port (Standard 0 = freien Port suchen)
  --lang <sprache>  Sprache der Oberfläche (Standard de)
  --daten <ordner>  Ordner der Notizen (Standard: moduldaten/funkloch-notizen im
                    Funkloch-Datenverzeichnis; ein früherer Ordner „notizen“
                    wird einmalig dorthin verschoben)
  --nur-lesen       Notizen nur anzeigen; Anlegen, Ändern und Löschen sind gesperrt
  --base-path <pfad>
                    Pfadpräfix hinter einem Reverse-Proxy (Standard /, z. B. /notizen)
  --pack <pfad>     wird angenommen und ignoriert (Notizen brauchen keine Pakete)
  --version         Version anzeigen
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
                let v = value("--bind")?;
                let s = v.to_string_lossy();
                let ip: IpAddr = s
                    .trim_matches(|c| c == '[' || c == ']')
                    .parse()
                    .map_err(|_| format!("--bind: keine IP-Adresse: {s}"))?;
                if !ip.is_loopback() {
                    return Err(format!(
                        "--bind {ip}: Notizen laufen nur auf diesem Rechner (127.0.0.1). \
                         Für das Heimnetz ist das Freigabe-Modul gedacht."
                    ));
                }
                out.bind = ip;
            }
            "--port" => {
                let v = value("--port")?;
                let s = v.to_string_lossy();
                out.port = s.parse().map_err(|_| format!("--port: keine Zahl: {s}"))?;
            }
            "--pack" => {
                value("--pack")?;
                out.ignored_packs += 1;
            }
            "--lang" => out.lang = value("--lang")?.to_string_lossy().into_owned(),
            "--base-path" => out.base_path = value("--base-path")?.to_string_lossy().into_owned(),
            "--daten" => {
                let v = value("--daten")?;
                if v.is_empty() {
                    return Err("--daten braucht einen Ordner".into());
                }
                out.daten = Some(PathBuf::from(v));
            }
            "--nur-lesen" if inline.is_none() => out.nur_lesen = true,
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
            "egal.zim",
            "--pack=ordner",
            "--lang",
            "de",
            "--base-path",
            "/notizen",
            "--daten",
            "/tmp/n",
            "--nur-lesen",
        ])
        .unwrap() else {
            panic!("erwartet Run")
        };
        assert_eq!(a.port, 0);
        assert_eq!(a.ignored_packs, 2);
        assert_eq!(a.base_path, "/notizen");
        assert_eq!(a.daten, Some(PathBuf::from("/tmp/n")));
        assert!(a.nur_lesen);
    }

    #[test]
    fn defaults_and_errors() {
        assert_eq!(run(&[]).unwrap(), Command::Run(Args::default()));
        assert_eq!(run(&["--version"]).unwrap(), Command::Version);
        assert!(run(&["--port", "70000"]).is_err());
        assert!(run(&["--bind", "0.0.0.0"]).is_err(), "nur Loopback");
        assert!(run(&["--bind", "192.168.1.2"]).is_err());
        assert!(run(&["--daten", ""]).is_err());
        assert!(run(&["--nur-lesen=nein"]).is_err());
        assert!(run(&["--gibtsnicht"]).is_err());
        let Command::Run(a) = run(&["--bind", "[::1]"]).unwrap() else {
            panic!()
        };
        assert!(a.bind.is_loopback());
    }
}
