//! Befehlszeile laut FUNKLOCH.md §6 plus `--daten`, `--nur-lesen` und Grenzen:
//! `funkloch-brett --bind 127.0.0.1 --port 0 --lang de [--daten <ordner>]`.

use std::ffi::OsString;
use std::net::IpAddr;
use std::path::PathBuf;

/// Grenzen gegen Missbrauch und volle Platten.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grenzen {
    /// Höchstzahl Zeichen eines Aushangs.
    pub max_zeichen: usize,
    /// Höchstzahl sichtbarer Aushänge.
    pub max_aushaenge: usize,
    /// Aushänge, die älter sind, werden ausgeblendet (0 = nie).
    pub tage: u64,
    /// Größte Datei in Byte.
    pub max_datei: u64,
    /// Größe der ganzen Ablage in Byte.
    pub max_ablage: u64,
    /// Höchstzahl Dateien in der Ablage.
    pub max_dateien: usize,
}

impl Default for Grenzen {
    fn default() -> Self {
        Self {
            max_zeichen: 2000,
            max_aushaenge: 300,
            tage: 30,
            max_datei: 10 * MB,
            max_ablage: 500 * MB,
            max_dateien: 1000,
        }
    }
}

/// Ein Megabyte (dezimal, wie es Dateimanager meist zeigen).
pub const MB: u64 = 1_000_000;

/// Einstellungen aus der Befehlszeile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    /// Adresse, an die der Server gebunden wird. Nur Loopback ist erlaubt.
    pub bind: IpAddr,
    /// Port; 0 = einen freien Port suchen.
    pub port: u16,
    /// Sprache der Oberfläche.
    pub lang: String,
    /// Pfadpräfix, unter dem ein Reverse-Proxy das Modul anbietet (z. B. `/brett`).
    pub base_path: String,
    /// Datenordner; `None` = `<Funkloch-Datenverzeichnis>/moduldaten/funkloch-brett`.
    pub daten: Option<PathBuf>,
    /// Alle schreibenden Wege sperren.
    pub nur_lesen: bool,
    /// Grenzen.
    pub grenzen: Grenzen,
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
            grenzen: Grenzen::default(),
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
Funkloch Brett – schwarzes Brett und Dateiablage für das Heimnetz

Aufruf:
  funkloch-brett [--port <port>] [--lang <sprache>] [--daten <ordner>] [--nur-lesen]

  --bind <adresse>  Netzwerkadresse (nur 127.0.0.1 oder ::1; ins Heimnetz bringt
                    es das Freigabe-Modul)
  --port <port>     Port (Standard 0 = freien Port suchen)
  --lang <sprache>  Sprache der Oberfläche (Standard de)
  --daten <ordner>  Datenordner (Standard: moduldaten/funkloch-brett im
                    Funkloch-Datenverzeichnis)
  --nur-lesen       nur anzeigen; Aushängen, Hochladen und Entfernen sind gesperrt
  --base-path <pfad>
                    Pfadpräfix hinter einem Reverse-Proxy (Standard /, z. B. /brett)
  --max-zeichen <n>    längster Aushang in Zeichen (Standard 2000)
  --max-aushaenge <n>  höchstens so viele sichtbare Aushänge (Standard 300)
  --tage <n>           ältere Aushänge ausblenden (Standard 30, 0 = nie)
  --max-datei-mb <n>   größte Datei in MB (Standard 10)
  --max-ablage-mb <n>  alle Dateien zusammen in MB (Standard 500)
  --pack <pfad>     wird angenommen und ignoriert (das Brett braucht keine Pakete)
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
        let mut zahl = |what: &str, min: u64| -> Result<u64, String> {
            let v = value(what)?;
            let s = v.to_string_lossy();
            match s.parse::<u64>() {
                Ok(n) if n >= min && n <= 1_000_000 => Ok(n),
                _ => Err(format!("{what}: keine passende Zahl: {s}")),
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
                        "--bind {ip}: Das Brett läuft nur auf diesem Rechner (127.0.0.1). \
                         Ins Heimnetz bringt es das Freigabe-Modul."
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
            "--max-zeichen" => out.grenzen.max_zeichen = zahl("--max-zeichen", 1)? as usize,
            "--max-aushaenge" => out.grenzen.max_aushaenge = zahl("--max-aushaenge", 1)? as usize,
            "--tage" => out.grenzen.tage = zahl("--tage", 0)?,
            "--max-datei-mb" => out.grenzen.max_datei = zahl("--max-datei-mb", 1)? * MB,
            "--max-ablage-mb" => out.grenzen.max_ablage = zahl("--max-ablage-mb", 1)? * MB,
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
            "--lang",
            "de",
            "--base-path",
            "/brett",
            "--daten",
            "/tmp/b",
            "--nur-lesen",
            "--max-zeichen=500",
            "--max-aushaenge",
            "20",
            "--tage",
            "0",
            "--max-datei-mb",
            "2",
            "--max-ablage-mb=50",
        ])
        .unwrap() else {
            panic!("erwartet Run")
        };
        assert_eq!(a.ignored_packs, 1);
        assert_eq!(a.base_path, "/brett");
        assert_eq!(a.daten, Some(PathBuf::from("/tmp/b")));
        assert!(a.nur_lesen);
        assert_eq!(
            a.grenzen,
            Grenzen {
                max_zeichen: 500,
                max_aushaenge: 20,
                tage: 0,
                max_datei: 2 * MB,
                max_ablage: 50 * MB,
                max_dateien: 1000,
            }
        );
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
        assert!(run(&["--max-zeichen", "0"]).is_err());
        assert!(run(&["--max-datei-mb", "-1"]).is_err());
        assert!(run(&["--gibtsnicht"]).is_err());
    }
}
