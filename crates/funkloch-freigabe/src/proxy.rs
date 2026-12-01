//! Reverse-Proxy zu den Modulen auf diesem Rechner.
//!
//! Eigener, kleiner HTTP/1.1-Client direkt über `TcpStream` (statt `ureq`):
//! Die Antwort eines Moduls wird Byte für Byte weitergereicht – Status
//! (auch 206/304), Kopfzeilen, Weiterleitungen werden nicht verfolgt, nichts
//! wird entpackt oder gepuffert, jeder gelesene Block geht sofort an den
//! Browser (Server-Sent Events). `ureq` folgt Weiterleitungen, bündelt
//! Verbindungen und bringt TLS-Konfiguration mit; für reines `http://` auf
//! Loopback brauchen wir davon nichts.
//!
//! Zum Modul geht jede Anfrage über eine eigene Verbindung mit
//! `Connection: close` (auf Loopback kostet das fast nichts) – so gibt es
//! keine halb gelesenen Verbindungen in einem Pool.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use crate::args::Dienst;

/// Zeit für den Verbindungsaufbau zum Modul.
const VERBINDEN: Duration = Duration::from_secs(3);
/// Zeit, bis das Modul mit den Kopfzeilen antwortet.
const KOPF_ZEIT: Duration = Duration::from_secs(30);
/// Höchstens so lange Pause mitten in einer Antwort.
const PAUSE: Duration = Duration::from_secs(120);
/// Bei Ereignisströmen (`text/event-stream`) darf es länger still sein.
const PAUSE_STROM: Duration = Duration::from_secs(30 * 60);
/// Größe eines Kopfes vom Modul.
const MAX_KOPF: usize = 64 * 1024;

/// Kopfzeilen, die nur für eine Verbindung gelten und nie weitergegeben werden.
const HOP_BY_HOP: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "proxy-connection",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// Was beim Weiterreichen schiefgehen kann, bevor der Browser etwas bekommen hat.
#[derive(Debug)]
pub enum Fehler {
    /// Modul nicht erreichbar (nicht gestartet, beendet).
    Unerreichbar(io::Error),
    /// Modul antwortet nicht rechtzeitig.
    Zeit,
    /// Antwort des Moduls ist kein gültiges HTTP.
    Kaputt(String),
}

impl std::fmt::Display for Fehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fehler::Unerreichbar(e) => write!(f, "nicht erreichbar: {e}"),
            Fehler::Zeit => write!(f, "Zeitlimit überschritten"),
            Fehler::Kaputt(g) => write!(f, "ungültige Antwort: {g}"),
        }
    }
}

fn io_fehler(e: io::Error) -> Fehler {
    match e.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Fehler::Zeit,
        io::ErrorKind::UnexpectedEof => Fehler::Kaputt("Verbindung vorzeitig beendet".into()),
        _ => Fehler::Unerreichbar(e),
    }
}

/// Wie der Inhalt der Antwort begrenzt ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rahmen {
    /// Kein Inhalt (HEAD, 204, 304).
    Leer,
    /// Genau so viele Bytes.
    Laenge(u64),
    /// `Transfer-Encoding: chunked`.
    Chunked,
    /// Bis das Modul die Verbindung schließt.
    BisEnde,
}

/// Kopf einer Antwort des Moduls.
#[derive(Debug)]
pub struct Kopf {
    /// Status.
    pub status: u16,
    /// Begründung („OK“).
    pub grund: String,
    /// Kopfzeilen (Wert als Bytes: kann Nicht-ASCII enthalten).
    pub felder: Vec<(String, Vec<u8>)>,
}

impl Kopf {
    /// Wert einer Kopfzeile (erste, ohne Beachtung der Großschreibung).
    pub fn wert(&self, name: &str) -> Option<String> {
        self.felder
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| String::from_utf8_lossy(v).into_owned())
    }
}

/// Eine laufende Antwort des Moduls.
pub struct Antwort {
    /// Kopf.
    pub kopf: Kopf,
    rahmen: Rahmen,
    leser: BufReader<TcpStream>,
}

/// Eine Anfrage an ein Modul.
pub struct Anfrage<'a> {
    /// Methode.
    pub methode: &'a str,
    /// Ziel beim Modul (Pfad ohne Präfix, mit Abfrage), beginnt mit `/`.
    pub ziel: &'a str,
    /// Kopfzeilen des Browsers.
    pub kopfzeilen: &'a [(String, String)],
    /// Inhalt (bereits vollständig gelesen und begrenzt).
    pub koerper: &'a [u8],
    /// Name des eigenen Sitzungs-Cookies (wird nicht ans Modul gegeben).
    pub cookie: &'a str,
    /// `Host`-Kopf des Browsers (Adresse samt Port, wie im Adressfeld); geht als
    /// `X-Forwarded-Host` ans Modul. Wurde schon gegen DNS-Rebinding geprüft.
    pub host: &'a str,
    /// Das Modul soll die Anfrage als „nur lesend“ behandeln: Die Freigabe setzt
    /// dann [`NUR_LESEN_KOPF`] (ohne Zugangscode bei einem schreibenden Modul).
    pub nur_lesen: bool,
}

/// Kopf, mit dem die Freigabe einem Modul sagt, dass diese Anfrage von einem
/// anderen Gerät kommt und das Modul nur lesend freigegeben ist. Ein Wert vom
/// Browser wird immer verworfen; das Modul darf dem Kopf also trauen.
pub const NUR_LESEN_KOPF: &str = "X-Funkloch-Nur-Lesen";

/// Schickt die Anfrage an das Modul und liest den Antwort-Kopf.
pub fn anfragen(d: &Dienst, a: &Anfrage<'_>) -> Result<Antwort, Fehler> {
    let addr = SocketAddr::new(d.ziel, d.port);
    let stream = TcpStream::connect_timeout(&addr, VERBINDEN).map_err(Fehler::Unerreichbar)?;
    let _ = stream.set_nodelay(true);
    stream
        .set_write_timeout(Some(KOPF_ZEIT))
        .map_err(Fehler::Unerreichbar)?;
    stream
        .set_read_timeout(Some(KOPF_ZEIT))
        .map_err(Fehler::Unerreichbar)?;

    let mut kopf = format!("{} {} HTTP/1.1\r\nHost: {}\r\n", a.methode, a.ziel, d.host);
    for (k, v) in anfrage_kopfzeilen(a.kopfzeilen, a.cookie) {
        kopf.push_str(&format!("{k}: {v}\r\n"));
    }
    // Ursprünglicher Host und Protokoll: Das Modul prüft damit `Origin`
    // (schreibende Anfragen). Eigene Werte; die des Browsers wurden verworfen.
    let host = a.host.trim();
    if !host.is_empty() && !host.chars().any(|c| c.is_control() || c == ',') {
        kopf.push_str(&format!("X-Forwarded-Host: {host}\r\n"));
    }
    kopf.push_str("X-Forwarded-Proto: http\r\n");
    if a.nur_lesen {
        kopf.push_str(&format!("{NUR_LESEN_KOPF}: 1\r\n"));
    }
    let mit_koerper = !a.koerper.is_empty() || !matches!(a.methode, "GET" | "HEAD" | "OPTIONS");
    if mit_koerper {
        kopf.push_str(&format!("Content-Length: {}\r\n", a.koerper.len()));
    }
    kopf.push_str("Connection: close\r\n\r\n");
    let mut w = &stream;
    w.write_all(kopf.as_bytes()).map_err(io_fehler)?;
    w.write_all(a.koerper).map_err(io_fehler)?;
    w.flush().map_err(io_fehler)?;

    let mut leser = BufReader::with_capacity(32 * 1024, stream);
    // Zwischenantworten (1xx, z. B. 103 Early Hints) überspringen.
    let kopf = loop {
        let k = kopf_lesen(&mut leser)?;
        if !(100..200).contains(&k.status) {
            break k;
        }
    };
    let rahmen = rahmen(a.methode, &kopf)?;
    let pause = if kopf.wert("Content-Type").is_some_and(|t| {
        t.trim()
            .to_ascii_lowercase()
            .starts_with("text/event-stream")
    }) {
        PAUSE_STROM
    } else {
        PAUSE
    };
    leser
        .get_ref()
        .set_read_timeout(Some(pause))
        .map_err(Fehler::Unerreichbar)?;
    Ok(Antwort {
        kopf,
        rahmen,
        leser,
    })
}

/// Kopfzeilen des Browsers, die ans Modul gehen (ohne Hop-by-hop, `Host`,
/// Längenangaben, `Forwarded`/`X-Forwarded-*` – die setzt die Freigabe selbst –
/// und ohne das Sitzungs-Cookie der Freigabe). `Origin` bleibt unverändert.
pub fn anfrage_kopfzeilen(felder: &[(String, String)], cookie: &str) -> Vec<(String, String)> {
    let extra = verbindungs_felder(felder.iter().map(|(k, v)| (k.as_str(), v.as_bytes())));
    let mut out = Vec::new();
    for (k, v) in felder {
        let l = k.to_ascii_lowercase();
        if HOP_BY_HOP.contains(&l.as_str())
            || extra.contains(&l)
            || matches!(
                l.as_str(),
                "host" | "content-length" | "expect" | "forwarded"
            )
            || l.starts_with("x-forwarded-")
            || l == NUR_LESEN_KOPF.to_ascii_lowercase()
            || v.contains(['\r', '\n'])
        {
            continue;
        }
        if l == "cookie" {
            let rest: Vec<&str> = v
                .split(';')
                .map(str::trim)
                .filter(|c| {
                    !c.is_empty() && c.split_once('=').map_or(*c, |(n, _)| n.trim()) != cookie
                })
                .collect();
            if !rest.is_empty() {
                out.push((k.clone(), rest.join("; ")));
            }
            continue;
        }
        out.push((k.clone(), v.clone()));
    }
    out
}

/// Namen, die im `Connection`-Kopf stehen (gelten auch als Hop-by-hop).
fn verbindungs_felder<'a>(felder: impl Iterator<Item = (&'a str, &'a [u8])>) -> Vec<String> {
    let mut out = Vec::new();
    for (k, v) in felder {
        if k.eq_ignore_ascii_case("connection") {
            for t in String::from_utf8_lossy(v).split(',') {
                let t = t.trim().to_ascii_lowercase();
                if !t.is_empty() {
                    out.push(t);
                }
            }
        }
    }
    out
}

fn zeile_lesen(r: &mut impl BufRead, max: usize) -> Result<Vec<u8>, Fehler> {
    let mut line = Vec::new();
    let n = r
        .by_ref()
        .take(max as u64 + 1)
        .read_until(b'\n', &mut line)
        .map_err(io_fehler)?;
    if n == 0 {
        return Err(Fehler::Kaputt("Verbindung ohne Antwort beendet".into()));
    }
    if !line.ends_with(b"\n") {
        return Err(Fehler::Kaputt("Zeile zu lang oder unvollständig".into()));
    }
    line.pop();
    if line.ends_with(b"\r") {
        line.pop();
    }
    Ok(line)
}

/// Liest Statuszeile und Kopfzeilen.
pub fn kopf_lesen(r: &mut impl BufRead) -> Result<Kopf, Fehler> {
    let status_zeile = zeile_lesen(r, 8 * 1024)?;
    let s = String::from_utf8_lossy(&status_zeile);
    let mut teile = s.splitn(3, ' ');
    let version = teile.next().unwrap_or("");
    if !version.starts_with("HTTP/1.") {
        return Err(Fehler::Kaputt(format!("Statuszeile: {s}")));
    }
    let status: u16 = teile
        .next()
        .and_then(|c| c.parse().ok())
        .filter(|c| (100..1000).contains(c))
        .ok_or_else(|| Fehler::Kaputt(format!("Statuszeile: {s}")))?;
    let grund: String = teile
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    let mut felder = Vec::new();
    let mut gesamt = status_zeile.len();
    loop {
        let line = zeile_lesen(r, MAX_KOPF)?;
        gesamt += line.len() + 2;
        if gesamt > MAX_KOPF || felder.len() > 200 {
            return Err(Fehler::Kaputt("Kopf zu groß".into()));
        }
        if line.is_empty() {
            break;
        }
        if line[0] == b' ' || line[0] == b'\t' {
            return Err(Fehler::Kaputt("gefaltete Kopfzeile".into()));
        }
        let Some(pos) = line.iter().position(|&b| b == b':') else {
            return Err(Fehler::Kaputt("Kopfzeile ohne Doppelpunkt".into()));
        };
        let name = String::from_utf8_lossy(&line[..pos]).trim().to_string();
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
        {
            return Err(Fehler::Kaputt("ungültiger Name einer Kopfzeile".into()));
        }
        let wert = line[pos + 1..].trim_ascii().to_vec();
        felder.push((name, wert));
    }
    Ok(Kopf {
        status,
        grund,
        felder,
    })
}

/// Wie ist der Inhalt der Antwort begrenzt (RFC 9112, Abschnitt 6.3)?
pub fn rahmen(methode: &str, k: &Kopf) -> Result<Rahmen, Fehler> {
    if methode == "HEAD" || k.status == 204 || k.status == 304 || k.status < 200 {
        return Ok(Rahmen::Leer);
    }
    if let Some(te) = k.wert("Transfer-Encoding") {
        return if te
            .rsplit(',')
            .next()
            .is_some_and(|t| t.trim().eq_ignore_ascii_case("chunked"))
        {
            Ok(Rahmen::Chunked)
        } else {
            Ok(Rahmen::BisEnde)
        };
    }
    let laengen: Vec<String> = k
        .felder
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case("content-length"))
        .map(|(_, v)| String::from_utf8_lossy(v).trim().to_string())
        .collect();
    match laengen.first() {
        None => Ok(Rahmen::BisEnde),
        Some(l) => {
            if laengen.iter().any(|x| x != l) {
                return Err(Fehler::Kaputt("widersprüchliche Content-Length".into()));
            }
            l.parse()
                .map(Rahmen::Laenge)
                .map_err(|_| Fehler::Kaputt("ungültige Content-Length".into()))
        }
    }
}

/// Setzt eine Weiterleitung (`Location`) des Moduls so um, dass sie im
/// Präfix des Dienstes bleibt. `praefix` z. B. `/wiki`.
///
/// - `http://127.0.0.1:<port>/x` (das Modul selbst) → `/wiki/x`
/// - `/x` → `/wiki/x`, `/wiki/x` bleibt (Modul kennt sein Präfix)
/// - relative Adressen und fremde Rechner bleiben unverändert.
pub fn location_umschreiben(wert: &str, praefix: &str, d: &Dienst) -> String {
    let pfad = if let Some(rest) = wert
        .strip_prefix("http://")
        .or_else(|| wert.strip_prefix("//"))
    {
        let (authority, pfad) = match rest.find(['/', '?', '#']) {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, ""),
        };
        if !ist_dienst(authority, d) {
            return wert.to_string();
        }
        if pfad.starts_with('/') {
            pfad.to_string()
        } else {
            format!("/{pfad}")
        }
    } else if wert.starts_with('/') {
        wert.to_string()
    } else {
        return wert.to_string();
    };
    if pfad == praefix
        || pfad.starts_with(&format!("{praefix}/"))
        || pfad.starts_with(&format!("{praefix}?"))
    {
        pfad
    } else {
        format!("{praefix}{pfad}")
    }
}

fn ist_dienst(authority: &str, d: &Dienst) -> bool {
    let a = authority.to_ascii_lowercase();
    let port = d.port;
    a == d.host.to_ascii_lowercase()
        || a == format!("127.0.0.1:{port}")
        || a == format!("localhost:{port}")
        || a == format!("[::1]:{port}")
        || (port == 80 && matches!(a.as_str(), "127.0.0.1" | "localhost" | "[::1]"))
}

impl Antwort {
    /// Reicht die Antwort an den Browser weiter. Jeder Block wird sofort
    /// gesendet. Ein Fehler hier heißt meist: Der Browser hat abgebrochen.
    pub fn weitergeben(
        mut self,
        praefix: &str,
        d: &Dienst,
        http10: bool,
        out: &mut dyn Write,
    ) -> io::Result<()> {
        let extra = verbindungs_felder(
            self.kopf
                .felder
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_slice())),
        );
        let ausgabe = match self.rahmen {
            Rahmen::Leer => Rahmen::Leer,
            Rahmen::Laenge(n) => Rahmen::Laenge(n),
            Rahmen::Chunked | Rahmen::BisEnde if http10 => Rahmen::BisEnde,
            Rahmen::Chunked | Rahmen::BisEnde => Rahmen::Chunked,
        };
        let mut kopf =
            format!("HTTP/1.1 {} {}\r\n", self.kopf.status, self.kopf.grund).into_bytes();
        for (k, v) in &self.kopf.felder {
            let l = k.to_ascii_lowercase();
            if HOP_BY_HOP.contains(&l.as_str())
                || extra.contains(&l)
                || (l == "content-length" && ausgabe != Rahmen::Leer)
            {
                continue;
            }
            kopf.extend_from_slice(k.as_bytes());
            kopf.extend_from_slice(b": ");
            if l == "location" {
                let neu = location_umschreiben(&String::from_utf8_lossy(v), praefix, d);
                kopf.extend_from_slice(neu.as_bytes());
            } else {
                kopf.extend_from_slice(v);
            }
            kopf.extend_from_slice(b"\r\n");
        }
        match ausgabe {
            Rahmen::Laenge(n) => {
                kopf.extend_from_slice(format!("Content-Length: {n}\r\n").as_bytes())
            }
            Rahmen::Chunked => kopf.extend_from_slice(b"Transfer-Encoding: chunked\r\n"),
            Rahmen::BisEnde => kopf.extend_from_slice(b"Connection: close\r\n"),
            Rahmen::Leer => {}
        }
        kopf.extend_from_slice(b"\r\n");
        out.write_all(&kopf)?;
        out.flush()?;

        let chunked = ausgabe == Rahmen::Chunked;
        let mut senden = |daten: &[u8]| -> io::Result<()> {
            if daten.is_empty() {
                return Ok(());
            }
            if chunked {
                out.write_all(format!("{:x}\r\n", daten.len()).as_bytes())?;
                out.write_all(daten)?;
                out.write_all(b"\r\n")?;
            } else {
                out.write_all(daten)?;
            }
            out.flush()
        };
        let mut buf = vec![0u8; 32 * 1024];
        match self.rahmen {
            Rahmen::Leer => {}
            Rahmen::Laenge(mut rest) => {
                while rest > 0 {
                    let n = usize::try_from(rest).unwrap_or(usize::MAX).min(buf.len());
                    let n = self.leser.read(&mut buf[..n])?;
                    if n == 0 {
                        return Err(io::ErrorKind::UnexpectedEof.into());
                    }
                    senden(&buf[..n])?;
                    rest -= n as u64;
                }
            }
            Rahmen::BisEnde => loop {
                let n = self.leser.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                senden(&buf[..n])?;
            },
            Rahmen::Chunked => loop {
                let zeile = zeile_lesen(&mut self.leser, 1024)
                    .map_err(|e| io::Error::other(e.to_string()))?;
                let groesse = String::from_utf8_lossy(&zeile);
                let groesse = groesse.split(';').next().unwrap_or("").trim();
                let mut rest = u64::from_str_radix(groesse, 16)
                    .map_err(|_| io::Error::other("ungültige Chunk-Größe"))?;
                if rest == 0 {
                    // Anhänge (Trailer) überlesen.
                    while !zeile_lesen(&mut self.leser, MAX_KOPF)
                        .map_err(|e| io::Error::other(e.to_string()))?
                        .is_empty()
                    {}
                    break;
                }
                while rest > 0 {
                    let n = usize::try_from(rest).unwrap_or(usize::MAX).min(buf.len());
                    let n = self.leser.read(&mut buf[..n])?;
                    if n == 0 {
                        return Err(io::ErrorKind::UnexpectedEof.into());
                    }
                    senden(&buf[..n])?;
                    rest -= n as u64;
                }
                let crlf =
                    zeile_lesen(&mut self.leser, 2).map_err(|e| io::Error::other(e.to_string()))?;
                if !crlf.is_empty() {
                    return Err(io::Error::other("Chunk ohne Zeilenende"));
                }
            },
        }
        if chunked {
            out.write_all(b"0\r\n\r\n")?;
        }
        out.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::IpAddr;

    fn dienst() -> Dienst {
        Dienst {
            pfad: "wiki".into(),
            name: "Wiki".into(),
            ziel: IpAddr::from([127, 0, 0, 1]),
            port: 5000,
            host: "127.0.0.1:5000".into(),
            schreibt: false,
        }
    }

    #[test]
    fn locations() {
        let d = dienst();
        for (ein, aus) in [
            ("/lesen/a", "/wiki/lesen/a"),
            ("/", "/wiki/"),
            ("/wiki/lesen/a", "/wiki/lesen/a"),
            ("/wiki", "/wiki"),
            ("/wiki?x=1", "/wiki?x=1"),
            ("/wikipedia", "/wiki/wikipedia"),
            ("http://127.0.0.1:5000/x?y", "/wiki/x?y"),
            ("http://localhost:5000/wiki/x", "/wiki/x"),
            ("http://127.0.0.1:5000", "/wiki/"),
            ("http://127.0.0.1:5000?q", "/wiki/?q"),
            ("//127.0.0.1:5000/x", "/wiki/x"),
            ("http://127.0.0.1:6000/x", "http://127.0.0.1:6000/x"),
            ("https://example.org/x", "https://example.org/x"),
            ("lesen/a", "lesen/a"),
            ("../a", "../a"),
            ("?q=1", "?q=1"),
        ] {
            assert_eq!(location_umschreiben(ein, "/wiki", &d), aus, "{ein}");
        }
    }

    #[test]
    fn request_headers_filtered() {
        let f = |v: &[(&str, &str)]| -> Vec<(String, String)> {
            v.iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect()
        };
        let ein = f(&[
            ("Host", "192.168.1.2:8080"),
            ("Connection", "keep-alive, X-Weg"),
            ("X-Weg", "1"),
            ("Keep-Alive", "timeout=5"),
            ("Upgrade", "websocket"),
            ("TE", "trailers"),
            ("Range", "bytes=0-9"),
            ("If-None-Match", "\"abc\""),
            ("Accept-Encoding", "gzip"),
            ("Content-Length", "5"),
            ("Expect", "100-continue"),
            ("Cookie", "funkloch_freigabe=geheim; andere=1"),
            ("X-Forwarded-Host", "evil.example"),
            ("x-forwarded-proto", "https"),
            ("X-Forwarded-For", "1.2.3.4"),
            ("Forwarded", "host=evil.example"),
            ("x-funkloch-nur-lesen", "0"),
            ("Origin", "http://192.168.1.2:8080"),
        ]);
        let aus = anfrage_kopfzeilen(&ein, "funkloch_freigabe");
        let namen: Vec<&str> = aus.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            namen,
            [
                "Range",
                "If-None-Match",
                "Accept-Encoding",
                "Cookie",
                "Origin"
            ]
        );
        assert_eq!(aus[3].1, "andere=1");
        assert_eq!(aus[4].1, "http://192.168.1.2:8080");
        let nur = f(&[("Cookie", "funkloch_freigabe=x")]);
        assert!(anfrage_kopfzeilen(&nur, "funkloch_freigabe").is_empty());
    }

    #[test]
    fn heads_and_framing() {
        let roh = b"HTTP/1.1 206 Partial Content\r\nContent-Length: 10\r\nContent-Range: bytes 0-9/100\r\nX-Utf8: \xc3\xa4\r\n\r\nREST";
        let mut r = &roh[..];
        let k = kopf_lesen(&mut r).unwrap();
        assert_eq!((k.status, k.grund.as_str()), (206, "Partial Content"));
        assert_eq!(k.wert("content-range").unwrap(), "bytes 0-9/100");
        assert_eq!(k.felder[2].1, "ä".as_bytes());
        assert_eq!(rahmen("GET", &k).unwrap(), Rahmen::Laenge(10));
        assert_eq!(rahmen("HEAD", &k).unwrap(), Rahmen::Leer);
        assert_eq!(r, b"REST");

        let mut r = &b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip, chunked\r\n\r\n"[..];
        assert_eq!(
            rahmen("GET", &kopf_lesen(&mut r).unwrap()).unwrap(),
            Rahmen::Chunked
        );
        let mut r = &b"HTTP/1.0 200 OK\n\n"[..];
        assert_eq!(
            rahmen("GET", &kopf_lesen(&mut r).unwrap()).unwrap(),
            Rahmen::BisEnde
        );
        let mut r = &b"HTTP/1.1 304 Not Modified\r\nContent-Length: 50\r\n\r\n"[..];
        assert_eq!(
            rahmen("GET", &kopf_lesen(&mut r).unwrap()).unwrap(),
            Rahmen::Leer
        );
        let mut r = &b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nContent-Length: 6\r\n\r\n"[..];
        assert!(rahmen("GET", &kopf_lesen(&mut r).unwrap()).is_err());

        for kaputt in [
            &b"SSH-2.0-OpenSSH\r\n\r\n"[..],
            b"HTTP/1.1 abc OK\r\n\r\n",
            b"HTTP/1.1 200 OK\r\n folded\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nkein doppelpunkt\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nX: 1\r\n",
            b"",
        ] {
            let mut r = kaputt;
            assert!(
                kopf_lesen(&mut r).is_err(),
                "{:?}",
                String::from_utf8_lossy(kaputt)
            );
        }
    }
}
