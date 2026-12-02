//! Befehlszeile:
//! `funkloch-freigabe --bind 0.0.0.0 --port 8080 --dienst wiki="Funkloch Wiki"=http://127.0.0.1:53412/ …`

use std::ffi::OsString;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;

/// Ein freigegebenes Modul.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dienst {
    /// Pfadsegment ohne Schrägstriche, z. B. `wiki` (erreichbar unter `/wiki/`).
    pub pfad: String,
    /// Anzeigename, z. B. `Funkloch Wiki`.
    pub name: String,
    /// Interne Adresse: nur Loopback.
    pub ziel: IpAddr,
    /// Port des Moduls.
    pub port: u16,
    /// Wert für den `Host`-Kopf an das Modul (z. B. `127.0.0.1:53412`).
    pub host: String,
    /// Das Modul ändert Daten (`--schreibend <pfad>`). Ohne Zugangscode nimmt die
    /// Freigabe von anderen Geräten nur lesende Anfragen an.
    pub schreibt: bool,
}

/// Einstellungen aus der Befehlszeile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    /// Adresse, an die der Server gebunden wird (Standard: alle Adressen im lokalen Netz).
    pub bind: IpAddr,
    /// Port; 0 = einen freien Port suchen.
    pub port: u16,
    /// Sprache der Oberfläche.
    pub lang: String,
    /// Freigegebene Module.
    pub dienste: Vec<Dienst>,
    /// Ordner, der nur lesend unter `/dateien/` angeboten wird.
    pub ordner: Option<PathBuf>,
    /// Zugangscode (leer = ohne Anmeldung).
    pub code: Option<String>,
    /// Auch Anfragen von Adressen außerhalb des Heimnetzes annehmen.
    pub alle_quellen: bool,
    /// Den Zugangscode auch von diesem Rechner (Loopback) verlangen.
    pub code_auch_lokal: bool,
    /// Im lokalen Netz per mDNS anmelden (`funkloch.local`).
    pub mdns: bool,
    /// Name im Netz ohne `.local` (Standard `funkloch`).
    pub name: String,
    /// Größter Anfragekörper (z. B. Upload) in MiB, der an ein Modul geht
    /// (ohne Angabe: Standard aus [`crate::grenzen::Grenzen`]).
    pub max_anfrage_mb: Option<u64>,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            bind: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            port: 8080,
            lang: "de".into(),
            dienste: Vec::new(),
            ordner: None,
            code: None,
            alle_quellen: false,
            code_auch_lokal: false,
            mdns: true,
            max_anfrage_mb: None,
            name: crate::mdns::STANDARD_NAME.into(),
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

/// Pfade, die die Freigabe selbst benutzt.
pub const RESERVIERT: &[&str] = &["dateien", "health", "favicon.ico", "robots.txt"];

/// Hilfetext.
pub const HELP: &str = "\
Funkloch Freigabe – Funkloch im Heimnetz auf Handy und Tablet

Aufruf:
  funkloch-freigabe [--bind <adresse>] [--port <port>]
                    [--dienst <pfad>=<name>=<adresse>]… [--ordner <pfad>] [--code <text>]
                    [--schreibend <pfad>]… [--code-auch-lokal] [--alle-quellen] [--name <name>] [--kein-mdns]
                    [--max-anfrage-mb <n>]

Zugangscode: bevorzugt über die Umgebungsvariable FUNKLOCH_FREIGABE_CODE
(--code steht in der Prozessliste und ist für andere Benutzer sichtbar).

  --bind <adresse>  Netzwerkadresse (Standard 0.0.0.0 = im lokalen Netz sichtbar)
  --port <port>     Port (Standard 8080; 0 = freien Port suchen)
  --dienst <pfad>=<name>=<adresse>
                    Laufendes Modul freigeben, z. B.
                    --dienst wiki=\"Funkloch Wiki\"=http://127.0.0.1:53412/
                    Das Modul muss mit --base-path /<pfad> gestartet sein.
                    Nur Adressen auf diesem Rechner (127.0.0.1, localhost, [::1]).
                    Mehrfach möglich.
  --schreibend <pfad>
                    Der Dienst mit diesem Pfad ändert Daten (z. B. Notizen). Ohne
                    Zugangscode geben andere Geräte dort nur lesen: Alles außer GET,
                    HEAD und OPTIONS wird abgelehnt (von diesem Rechner aus nicht).
  --ordner <pfad>   Ordner nur zum Lesen unter /dateien/ anbieten
  --code <text>     Zugangscode: Wer die Seiten öffnet, muss ihn erst eingeben
                    (unsicherer als die Umgebungsvariable; hat Vorrang vor ihr)
  --code-auch-lokal Den Code auch auf diesem Rechner (127.0.0.1) verlangen
                    (Standard: von diesem Rechner aus ohne Code)
  --alle-quellen    Auch Geräte außerhalb des Heimnetzes zulassen (nicht empfohlen)
  --name <name>     Name im Heimnetz ohne .local (Standard funkloch, also
                    funkloch.local; nur a-z, 0-9 und Bindestrich). Ist er schon
                    vergeben, wird funkloch-2 usw. genommen.
  --kein-mdns       Den Namen nicht im Netz anmelden (nur die IP-Adresse)
  --max-anfrage-mb <n>
                    Größte Anfrage (z. B. hochgeladene Datei) in MB, die an ein
                    Modul weitergereicht wird (Standard 256)
  --lang <sprache>  Sprache der Oberfläche (Standard de)
  --version         Version anzeigen
";

/// Name der Umgebungsvariable für den Zugangscode.
pub const CODE_UMGEBUNG: &str = "FUNKLOCH_FREIGABE_CODE";

/// Prüft einen Zugangscode (nicht leer, höchstens 200 Zeichen).
fn code_pruefen(c: &str, woher: &str) -> Result<String, String> {
    if c.trim().is_empty() {
        return Err(format!("{woher} darf nicht leer sein"));
    }
    if c.len() > 200 {
        return Err(format!("{woher} ist zu lang (höchstens 200 Zeichen)"));
    }
    Ok(c.to_string())
}

/// Wie [`parse`], liest aber zusätzlich den Zugangscode aus `umgebung`
/// (Wert von `FUNKLOCH_FREIGABE_CODE`), falls `--code` fehlt. `--code` hat
/// Vorrang; eine leere Umgebungsvariable gilt als nicht gesetzt.
pub fn parse_mit_umgebung<I: IntoIterator<Item = OsString>>(
    args: I,
    umgebung: Option<OsString>,
) -> Result<Command, String> {
    let mut cmd = parse(args)?;
    if let Command::Run(a) = &mut cmd {
        if a.code.is_none() {
            if let Some(v) = umgebung {
                let v = v.to_string_lossy();
                if !v.trim().is_empty() {
                    a.code = Some(code_pruefen(&v, CODE_UMGEBUNG)?);
                }
            }
        }
    }
    Ok(cmd)
}

/// Liest die Argumente (ohne Programmnamen).
pub fn parse<I: IntoIterator<Item = OsString>>(args: I) -> Result<Command, String> {
    let mut out = Args::default();
    let mut schreibend: Vec<String> = Vec::new();
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let text = arg.to_string_lossy().into_owned();
        // `--name=wert`; bei `--dienst` gehört alles nach dem ersten `=` zum Wert.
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
            "--lang" => out.lang = value("--lang")?.to_string_lossy().into_owned(),
            "--dienst" => {
                let d = parse_dienst(&value("--dienst")?.to_string_lossy())?;
                if out.dienste.iter().any(|x| x.pfad == d.pfad) {
                    return Err(format!("--dienst: Pfad „{}“ ist doppelt", d.pfad));
                }
                out.dienste.push(d);
            }
            "--schreibend" => {
                let p = value("--schreibend")?.to_string_lossy().trim().to_string();
                schreibend.push(p);
            }
            "--ordner" => out.ordner = Some(PathBuf::from(value("--ordner")?)),
            "--code" => {
                let c = value("--code")?.to_string_lossy().into_owned();
                out.code = Some(code_pruefen(&c, "--code")?);
            }
            "--name" => {
                let n = value("--name")?.to_string_lossy().into_owned();
                crate::mdns::name_pruefen(&n).map_err(|e| format!("--name: {e}"))?;
                out.name = n;
            }
            "--max-anfrage-mb" => {
                let v = value("--max-anfrage-mb")?;
                let s = v.to_string_lossy();
                out.max_anfrage_mb = Some(
                    s.parse()
                        .ok()
                        .filter(|n| (1..=1024 * 1024).contains(n))
                        .ok_or_else(|| format!("--max-anfrage-mb: keine Zahl ab 1: {s}"))?,
                );
            }
            "--kein-mdns" => out.mdns = false,
            "--alle-quellen" => out.alle_quellen = true,
            "--code-auch-lokal" => out.code_auch_lokal = true,
            other => return Err(format!("unbekanntes Argument: {other}")),
        }
    }
    for p in schreibend {
        let p = p.trim_matches('/');
        match out.dienste.iter_mut().find(|d| d.pfad == p) {
            Some(d) => d.schreibt = true,
            None => return Err(format!("--schreibend: kein --dienst mit Pfad „{p}“")),
        }
    }
    Ok(Command::Run(out))
}

/// Liest `<pfad>=<name>=<adresse>`, z. B. `wiki=Funkloch Wiki=http://127.0.0.1:53412/`.
pub fn parse_dienst(s: &str) -> Result<Dienst, String> {
    let fehler = |grund: &str| format!("--dienst „{s}“: {grund}");
    let (pfad, rest) = s
        .split_once('=')
        .ok_or_else(|| fehler("Form <pfad>=<name>=<adresse> erwartet"))?;
    let (name, url) = rest
        .rsplit_once('=')
        .ok_or_else(|| fehler("Form <pfad>=<name>=<adresse> erwartet"))?;
    let pfad = pfad.trim().trim_matches('/');
    let pfad_ok = !pfad.is_empty()
        && pfad.len() <= 40
        && pfad
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !pfad.starts_with('-');
    if !pfad_ok {
        return Err(fehler(
            "Pfad nur aus Kleinbuchstaben a–z, Ziffern und Bindestrich",
        ));
    }
    if RESERVIERT.contains(&pfad) {
        return Err(fehler("dieser Pfad ist für die Freigabe reserviert"));
    }
    let name = name.trim().trim_matches('"').trim();
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
        return Err(fehler("Name fehlt oder ist zu lang"));
    }
    let (ziel, port, host) = parse_loopback_url(url.trim()).map_err(|g| fehler(&g))?;
    Ok(Dienst {
        pfad: pfad.to_string(),
        name: name.to_string(),
        ziel,
        port,
        host,
        schreibt: false,
    })
}

/// `http://127.0.0.1:53412/` → (Adresse, Port, Host-Kopf). Nur Loopback,
/// nur `http`, kein Pfad außer `/`.
fn parse_loopback_url(url: &str) -> Result<(IpAddr, u16, String), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or("Adresse muss mit http:// beginnen")?;
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    if authority.contains(['/', '?', '#', '@']) {
        return Err("Adresse darf keinen Pfad enthalten (nur http://127.0.0.1:<port>/)".into());
    }
    let (hostname, port) = if let Some(r) = authority.strip_prefix('[') {
        let (h, after) = r.split_once(']').ok_or("ungültige IPv6-Adresse")?;
        (h, after.strip_prefix(':'))
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (authority, None),
        }
    };
    let port: u16 = match port {
        Some(p) => p.parse().map_err(|_| format!("ungültiger Port: {p}"))?,
        None => 80,
    };
    if port == 0 {
        return Err("Port 0 ist keine Adresse".into());
    }
    let lower = hostname.to_ascii_lowercase();
    let ip: IpAddr = if lower == "localhost" {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    } else {
        lower
            .parse()
            .map_err(|_| format!("„{hostname}“ ist keine Adresse auf diesem Rechner"))?
    };
    if !ip.is_loopback() {
        return Err("nur Module auf diesem Rechner (127.0.0.1, localhost, [::1])".into());
    }
    let host = match ip {
        IpAddr::V6(v6) if lower != "localhost" => format!("[{v6}]:{port}"),
        _ if lower == "localhost" => format!("localhost:{port}"),
        _ => format!("{ip}:{port}"),
    };
    Ok((ip, port, host))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(v: &[&str]) -> Result<Command, String> {
        parse(v.iter().map(OsString::from))
    }

    #[test]
    fn defaults() {
        let Command::Run(a) = run(&[]).unwrap() else {
            panic!()
        };
        assert_eq!(a.bind.to_string(), "0.0.0.0");
        assert_eq!(a.port, 8080);
        assert!(a.dienste.is_empty() && a.ordner.is_none() && a.code.is_none());
        assert!(!a.alle_quellen);
        assert_eq!(run(&["--version"]).unwrap(), Command::Version);
        assert_eq!(run(&["-h"]).unwrap(), Command::Help);
    }

    #[test]
    fn full_command_line() {
        let Command::Run(a) = run(&[
            "--bind",
            "127.0.0.1",
            "--port",
            "0",
            "--lang",
            "de",
            "--dienst",
            "wiki=Funkloch Wiki=http://127.0.0.1:53412/",
            "--dienst=karte=\"Funkloch Karte\"=http://localhost:4000",
            "--ordner",
            "/tmp/x",
            "--code=geheim 1",
            "--alle-quellen",
        ])
        .unwrap() else {
            panic!()
        };
        assert_eq!(a.port, 0);
        assert_eq!(a.dienste.len(), 2);
        let w = &a.dienste[0];
        assert_eq!(
            (w.pfad.as_str(), w.name.as_str(), w.port, w.host.as_str()),
            ("wiki", "Funkloch Wiki", 53412, "127.0.0.1:53412")
        );
        let k = &a.dienste[1];
        assert_eq!(
            (k.pfad.as_str(), k.name.as_str(), k.host.as_str()),
            ("karte", "Funkloch Karte", "localhost:4000")
        );
        assert!(k.ziel.is_loopback());
        assert_eq!(a.ordner, Some(PathBuf::from("/tmp/x")));
        assert_eq!(a.code.as_deref(), Some("geheim 1"));
        assert!(a.alle_quellen);
    }

    #[test]
    fn code_from_environment() {
        let env = |v: &str| Some(OsString::from(v));
        let code = |args: &[&str], e: Option<OsString>| match parse_mit_umgebung(
            args.iter().map(OsString::from),
            e,
        )
        .unwrap()
        {
            Command::Run(a) => a.code,
            _ => panic!(),
        };
        assert_eq!(code(&[], env("Sonne 42")).as_deref(), Some("Sonne 42"));
        assert_eq!(code(&[], None), None);
        assert_eq!(code(&[], env("")), None, "leer = nicht gesetzt");
        assert_eq!(code(&[], env("  ")), None);
        // --code hat Vorrang.
        assert_eq!(code(&["--code", "A"], env("B")).as_deref(), Some("A"));
        assert!(
            parse_mit_umgebung(std::iter::empty(), env(&"x".repeat(201))).is_err(),
            "zu lang"
        );
        // Ohne Lauf (Hilfe) wird die Umgebung nicht geprüft.
        assert_eq!(
            parse_mit_umgebung([OsString::from("-h")], env(&"x".repeat(201))).unwrap(),
            Command::Help
        );
    }

    #[test]
    fn mdns_options() {
        let Command::Run(a) = run(&[]).unwrap() else {
            panic!()
        };
        assert!(a.mdns);
        assert_eq!(a.name, "funkloch");
        let Command::Run(a) = run(&["--kein-mdns", "--name=kueche-1"]).unwrap() else {
            panic!()
        };
        assert!(!a.mdns);
        assert_eq!(a.name, "kueche-1");
        let Command::Run(a) = run(&["--name", "wohnzimmer"]).unwrap() else {
            panic!()
        };
        assert_eq!(a.name, "wohnzimmer");
        for bad in ["Küche", "", "-x", "a.local", "A"] {
            assert!(run(&["--name", bad]).is_err(), "{bad}");
        }
        assert!(run(&["--name"]).is_err());
    }

    #[test]
    fn schreibend_flag() {
        let Command::Run(a) = run(&[
            "--schreibend",
            "n",
            "--dienst",
            "n=Notizen=http://127.0.0.1:1/",
            "--dienst",
            "w=Wiki=http://127.0.0.1:2/",
        ])
        .unwrap() else {
            panic!()
        };
        assert!(a.dienste[0].schreibt && !a.dienste[1].schreibt);
        assert!(run(&["--schreibend", "gibtsnicht"]).is_err());
        assert!(run(&["--schreibend"]).is_err());
    }

    #[test]
    fn code_auch_lokal_flag() {
        let Command::Run(a) = run(&["--code-auch-lokal"]).unwrap() else {
            panic!()
        };
        assert!(a.code_auch_lokal);
    }

    #[test]
    fn dienst_variants() {
        let d = parse_dienst("/notizen/=Notizen = mit = Gleich=http://[::1]:9000/").unwrap();
        assert_eq!(d.pfad, "notizen");
        assert_eq!(d.name, "Notizen = mit = Gleich");
        assert_eq!(d.host, "[::1]:9000");
        let d = parse_dienst("ki=KI=http://127.0.0.2:81").unwrap();
        assert_eq!((d.port, d.host.as_str()), (81, "127.0.0.2:81"));
        let d = parse_dienst("x=X=http://127.0.0.1").unwrap();
        assert_eq!(d.port, 80);
    }

    #[test]
    fn dienst_errors() {
        for bad in [
            "wiki",
            "wiki=Wiki",
            "=Wiki=http://127.0.0.1:1/",
            "Wiki=Wiki=http://127.0.0.1:1/",
            "wi ki=Wiki=http://127.0.0.1:1/",
            "wi/ki=Wiki=http://127.0.0.1:1/",
            "_x=Wiki=http://127.0.0.1:1/",
            "-x=Wiki=http://127.0.0.1:1/",
            "dateien=Dateien=http://127.0.0.1:1/",
            "health=H=http://127.0.0.1:1/",
            "wiki==http://127.0.0.1:1/",
            "wiki=Wiki=https://127.0.0.1:1/",
            "wiki=Wiki=http://192.168.1.2:1/",
            "wiki=Wiki=http://example.org:1/",
            "wiki=Wiki=http://localhost.example.org:1/",
            "wiki=Wiki=http://127.0.0.1:1/unterpfad",
            "wiki=Wiki=http://user@127.0.0.1:1/",
            "wiki=Wiki=http://127.0.0.1:0/",
            "wiki=Wiki=http://127.0.0.1:99999/",
            "wiki=Wiki=127.0.0.1:1",
        ] {
            assert!(parse_dienst(bad).is_err(), "{bad}");
        }
        assert!(run(&[
            "--dienst",
            "a=A=http://127.0.0.1:1/",
            "--dienst",
            "a=B=http://127.0.0.1:2/"
        ])
        .is_err());
    }

    #[test]
    fn other_errors() {
        assert!(run(&["--port", "70000"]).is_err());
        assert!(run(&["--port"]).is_err());
        assert!(run(&["--bind", "localhost"]).is_err());
        assert!(run(&["--code", " "]).is_err());
        assert!(run(&["--gibtsnicht"]).is_err());
        let Command::Run(a) = run(&["--bind", "[::]"]).unwrap() else {
            panic!()
        };
        assert!(a.bind.is_unspecified());
    }
}
