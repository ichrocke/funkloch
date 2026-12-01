//! Befehlszeile laut FUNKLOCH.md §6:
//! `funkloch-karte --bind 127.0.0.1 --port 0 --pack <pfad> … --lang de`.

use std::ffi::OsString;
use std::net::IpAddr;
use std::path::PathBuf;

/// Einstellungen aus der Befehlszeile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    /// Adresse, an die der Server gebunden wird (Standard: nur dieser Rechner).
    pub bind: IpAddr,
    /// Port; 0 = einen freien Port suchen.
    pub port: u16,
    /// Kartenpakete: `.pmtiles`-Dateien oder Ordner, die solche enthalten;
    /// dazu Adresspakete (`.adressen`, siehe [`crate::hausnummern::trennen`]).
    pub packs: Vec<PathBuf>,
    /// Sprache der Oberfläche.
    pub lang: String,
    /// Pfadpräfix, unter dem ein Reverse-Proxy das Modul anbietet (z. B. `/karte`).
    pub base_path: String,
    /// Eigener Datenordner (vom Launcher bei `data_dir = true`); hier liegt der
    /// Zwischenspeicher von Orts- und Straßenverzeichnis. Ohne: nur im
    /// Arbeitsspeicher (Straßen nur für kleine Pakete).
    pub daten: Option<PathBuf>,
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

/// Hilfetext (Befehlszeile ist für den Launcher gedacht, daher knapp).
pub const HELP: &str = "\
Funkloch Karte – Offline-Karten im Browser

Aufruf:
  funkloch-karte [--bind <adresse>] [--port <port>] [--pack <pfad>]… [--lang <sprache>]
                 [--daten <ordner>] [--base-path <pfad>]

  --bind <adresse>  Netzwerkadresse (Standard 127.0.0.1 = nur dieser Rechner;
                    0.0.0.0 = im lokalen Netz sichtbar)
  --port <port>     Port (Standard 0 = freien Port suchen)
  --pack <pfad>     Kartenpaket: .pmtiles-Datei oder Ordner mit .pmtiles-Dateien
                    (mehrfach möglich); .adressen-Dateien (auch in Ordnern) sind
                    Adresspakete für die Suche mit Hausnummer
  --lang <sprache>  Sprache der Oberfläche (Standard de)
  --base-path <pfad>
                    Pfadpräfix hinter einem Reverse-Proxy (Standard /, z. B. /karte);
                    das Modul selbst wird weiter unter / angesprochen
  --daten <ordner>  Ordner für den Zwischenspeicher von Orts- und
                    Straßenverzeichnis (ohne: Ortsverzeichnis wird bei jedem Start
                    neu aufgebaut, Straßen nur für kleine Kartenpakete)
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
                out.bind = s
                    .trim_matches(|c| c == '[' || c == ']')
                    .parse()
                    .map_err(|_| format!("--bind: keine IP-Adresse: {s}"))?;
            }
            "--port" => {
                let v = value("--port")?;
                let s = v.to_string_lossy();
                out.port = s.parse().map_err(|_| format!("--port: keine Zahl: {s}"))?;
            }
            "--pack" => out.packs.push(PathBuf::from(value("--pack")?)),
            "--lang" => out.lang = value("--lang")?.to_string_lossy().into_owned(),
            "--base-path" => out.base_path = value("--base-path")?.to_string_lossy().into_owned(),
            "--daten" => out.daten = Some(PathBuf::from(value("--daten")?)),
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
            "a.pmtiles",
            "--pack=ordner",
            "--lang",
            "de",
            "--base-path",
            "/karte",
            "--daten",
            "/tmp/moduldaten/funkloch-karte",
        ])
        .unwrap() else {
            panic!("erwartet Run")
        };
        assert_eq!(a.bind.to_string(), "127.0.0.1");
        assert_eq!(a.port, 0);
        assert_eq!(
            a.packs,
            vec![PathBuf::from("a.pmtiles"), PathBuf::from("ordner")]
        );
        assert_eq!(a.lang, "de");
        assert_eq!(a.base_path, "/karte");
        assert_eq!(
            a.daten,
            Some(PathBuf::from("/tmp/moduldaten/funkloch-karte"))
        );
    }

    #[test]
    fn defaults_and_errors() {
        assert_eq!(run(&[]).unwrap(), Command::Run(Args::default()));
        assert_eq!(run(&["--version"]).unwrap(), Command::Version);
        assert!(run(&["--port", "70000"]).is_err());
        assert!(run(&["--port"]).is_err());
        assert!(run(&["--daten"]).is_err());
        assert!(run(&["--bind", "localhost"]).is_err());
        assert!(run(&["--gibtsnicht"]).is_err());
        let Command::Run(a) = run(&["--bind", "[::1]"]).unwrap() else {
            panic!()
        };
        assert!(a.bind.is_loopback());
    }
}
