//! Befehlszeile laut FUNKLOCH.md §6:
//! `funkloch-ki --bind 127.0.0.1 --port 0 --pack <pfad> … --lang de`.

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
    /// Sprachmodelle: `.gguf`-Dateien oder Ordner, die solche enthalten.
    pub packs: Vec<PathBuf>,
    /// Sprache der Oberfläche.
    pub lang: String,
    /// Pfadpräfix, unter dem ein Reverse-Proxy das Modul anbietet (z. B. `/ki`).
    pub base_path: String,
    /// Vorhandener OpenAI-kompatibler Server (Ollama, LM Studio …) statt des
    /// mitgelieferten Programms, z. B. `http://127.0.0.1:11434/v1`.
    pub server_url: Option<String>,
    /// Adresse eines laufenden Funkloch Wiki (für „Mit Wikipedia nachschlagen“).
    pub wiki_url: Option<String>,
    /// Pfad zu `llama-server` (Standard: `llama/llama-server` neben dem Programm).
    pub llama_server: Option<PathBuf>,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            bind: IpAddr::from([127, 0, 0, 1]),
            port: 0,
            packs: Vec::new(),
            lang: "de".into(),
            base_path: "/".into(),
            server_url: None,
            wiki_url: None,
            llama_server: None,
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
Funkloch KI – KI-Chat, der vollständig auf diesem Rechner läuft

Aufruf:
  funkloch-ki [--bind <adresse>] [--port <port>] [--pack <pfad>]… [--lang <sprache>]

  --bind <adresse>    Netzwerkadresse (Standard 127.0.0.1 = nur dieser Rechner;
                      0.0.0.0 = im lokalen Netz sichtbar)
  --port <port>       Port (Standard 0 = freien Port suchen)
  --pack <pfad>       Sprachmodell: .gguf-Datei oder Ordner mit .gguf-Dateien
                      (mehrfach möglich)
  --lang <sprache>    Sprache der Oberfläche (Standard de)
  --base-path <pfad>  Pfadpräfix hinter einem Reverse-Proxy (Standard /, z. B. /ki)
  --server-url <url>  Vorhandenen OpenAI-kompatiblen Server benutzen (Ollama,
                      LM Studio), z. B. http://127.0.0.1:11434/v1 – nur dieser
                      Rechner oder lokales Netz
  --wiki-url <url>    Laufendes Funkloch Wiki zum Nachschlagen, z. B.
                      http://127.0.0.1:53000/
  --llama-server <pfad>
                      Programm llama-server (Standard: llama/ neben funkloch-ki)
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
            "--server-url" => out.server_url = Some(string("--server-url")?),
            "--wiki-url" => out.wiki_url = Some(string("--wiki-url")?),
            "--llama-server" => out.llama_server = Some(PathBuf::from(value("--llama-server")?)),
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
            "a.gguf",
            "--pack=ordner",
            "--lang",
            "de",
            "--base-path",
            "/ki",
            "--wiki-url",
            "http://127.0.0.1:5000/",
        ])
        .unwrap() else {
            panic!("erwartet Run")
        };
        assert_eq!(a.bind.to_string(), "127.0.0.1");
        assert_eq!(a.port, 0);
        assert_eq!(
            a.packs,
            vec![PathBuf::from("a.gguf"), PathBuf::from("ordner")]
        );
        assert_eq!(a.lang, "de");
        assert_eq!(a.base_path, "/ki");
        assert_eq!(a.wiki_url.as_deref(), Some("http://127.0.0.1:5000/"));
        assert_eq!(a.server_url, None);
    }

    #[test]
    fn defaults_and_errors() {
        assert_eq!(run(&[]).unwrap(), Command::Run(Args::default()));
        assert_eq!(run(&["--version"]).unwrap(), Command::Version);
        assert!(run(&["--port", "70000"]).is_err());
        assert!(run(&["--port"]).is_err());
        assert!(run(&["--bind", "localhost"]).is_err());
        assert!(run(&["--gibtsnicht"]).is_err());
    }
}
