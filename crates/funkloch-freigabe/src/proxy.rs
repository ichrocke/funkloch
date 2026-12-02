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
//!
//! Der Körper einer Anfrage geht nie mit dem Rahmen des Browsers ans Modul:
//! Dessen `Content-Length` und `Transfer-Encoding` werden verworfen, die
//! Freigabe liest den Körper selbst (siehe `http.rs`) und rahmt ihn neu – kleine
//! Körper ganz gelesen mit eigener Längenangabe, große durchgereicht in eigenen
//! Chunks. Bricht die Gegenstelle mitten in einem durchgereichten Körper ab,
//! fehlt dem Modul der Schluss-Chunk: Es erkennt die Anfrage als unvollständig
//! (mit einer Längenangabe sähe ein abgeschnittener Körper für ein Modul, das
//! bis zum Ende liest, wie ein vollständiger aus). Zusammen mit „eine Anfrage
//! je Verbindung“ kann ein Gerät dem Modul so keine zweite Anfrage unterschieben.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};

use crate::args::Dienst;
use crate::grenzen::Grenzen;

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
    /// Der Körper der Anfrage ließ sich nicht (weiter) von der Gegenstelle
    /// lesen: abgebrochen, Zeitlimit, ungültiger Rahmen, zu groß. Das Modul hat
    /// dann eine erkennbar unvollständige Anfrage bekommen.
    Gegenstelle(io::Error),
}

impl std::fmt::Display for Fehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fehler::Unerreichbar(e) => write!(f, "nicht erreichbar: {e}"),
            Fehler::Zeit => write!(f, "Zeitlimit überschritten"),
            Fehler::Kaputt(g) => write!(f, "ungültige Antwort: {g}"),
            Fehler::Gegenstelle(e) => write!(f, "Anfrage unvollständig: {e}"),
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

/// Der Körper einer Anfrage ans Modul.
pub enum Koerper<'a> {
    /// Vollständig gelesen (auch: leer). Geht mit `Content-Length` ans Modul.
    Ganz(&'a [u8]),
    /// Wird durchgereicht: `anfang` ist schon gelesen, der Rest kommt aus `rest`
    /// (ohne Rahmen, mit eigenem Zeitlimit und eigener Größengrenze). Geht in
    /// eigenen Chunks ans Modul; im Speicher liegt nur ein Block.
    Strom {
        /// Schon gelesener Anfang.
        anfang: &'a [u8],
        /// Der Rest des Körpers.
        rest: &'a mut dyn Read,
    },
}

/// Größe eines durchgereichten Blocks.
const BLOCK: usize = 32 * 1024;

fn chunk_schreiben(mut w: &TcpStream, daten: &[u8]) -> io::Result<()> {
    if daten.is_empty() {
        return Ok(());
    }
    w.write_all(format!("{:x}\r\n", daten.len()).as_bytes())?;
    w.write_all(daten)?;
    w.write_all(b"\r\n")
}

/// Schickt die Anfrage an das Modul und liest den Antwort-Kopf.
pub fn anfragen(
    d: &Dienst,
    a: &Anfrage<'_>,
    koerper: Koerper<'_>,
    g: &Grenzen,
) -> Result<Antwort, Fehler> {
    let addr = SocketAddr::new(d.ziel, d.port);
    let stream =
        TcpStream::connect_timeout(&addr, g.modul_verbinden).map_err(Fehler::Unerreichbar)?;
    let _ = stream.set_nodelay(true);
    stream
        .set_write_timeout(Some(g.modul_kopf))
        .map_err(Fehler::Unerreichbar)?;
    stream
        .set_read_timeout(Some(g.modul_kopf))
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
    match &koerper {
        Koerper::Ganz(k) => {
            if !k.is_empty() || !matches!(a.methode, "GET" | "HEAD" | "OPTIONS") {
                kopf.push_str(&format!("Content-Length: {}\r\n", k.len()));
            }
        }
        Koerper::Strom { .. } => kopf.push_str("Transfer-Encoding: chunked\r\n"),
    }
    kopf.push_str("Connection: close\r\n\r\n");
    let mut w = &stream;
    w.write_all(kopf.as_bytes()).map_err(io_fehler)?;
    match koerper {
        Koerper::Ganz(k) => w.write_all(k).map_err(io_fehler)?,
        Koerper::Strom { anfang, rest } => {
            // Schreibfehler zum Modul beenden nur das Senden: Ein Modul darf früh
            // antworten (z. B. 413) und aufhören zu lesen; die Antwort wird unten
            // trotzdem gelesen. Lesefehler von der Gegenstelle brechen ab – das
            // Modul sieht dann einen Körper ohne Schluss-Chunk.
            let mut offen = chunk_schreiben(&stream, anfang).is_ok();
            let mut buf = vec![0u8; BLOCK];
            while offen {
                match rest.read(&mut buf) {
                    Ok(0) => {
                        offen = w.write_all(b"0\r\n\r\n").is_ok();
                        break;
                    }
                    Ok(n) => offen = chunk_schreiben(&stream, &buf[..n]).is_ok(),
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(Fehler::Gegenstelle(e)),
                }
            }
            let _ = offen;
        }
    }
    let _ = w.flush();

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
        g.modul_strom
    } else {
        g.modul_pause
    };
    // Fehler hier nicht werten: Hat das Modul schon geantwortet und geschlossen,
    // lehnt macOS das Setzen ab (EINVAL), die Antwort liegt aber vollständig vor.
    let _ = leser.get_ref().set_read_timeout(Some(pause));
    Ok(Antwort {
        kopf,
        rahmen,
        leser,
    })
}

/// Kopfzeilen, mit denen sonst ein Proxy dem Dienst dahinter sagt, woher eine
/// Anfrage kommt. Vom Browser werden sie nie durchgereicht: Die Module
/// verlassen sich darauf, dass solche Angaben nur von der Freigabe stammen
/// (Brett und Notizen erkennen daran weitergeleitete Anfragen).
const HERKUNFT: &[&str] = &[
    "forwarded",
    "forwarded-for",
    "x-forwarded",
    "x-real-ip",
    "x-client-ip",
    "client-ip",
    "x-cluster-client-ip",
    "true-client-ip",
    "cf-connecting-ip",
    "fastly-client-ip",
    "x-originating-ip",
    "x-remote-ip",
    "x-remote-addr",
    "x-proxyuser-ip",
    "x-original-forwarded-for",
    "x-original-host",
    "x-original-url",
    "x-rewrite-url",
    "x-host",
    "via",
];

/// Darf diese Kopfzeile des Browsers (Name in Kleinbuchstaben) nicht ans Modul?
/// Herkunftsangaben ([`HERKUNFT`], alles mit `x-forwarded-`) und der eigene Kopf
/// der Freigabe ([`NUR_LESEN_KOPF`]). Andere `X-Funkloch-…`-Köpfe gehören den
/// Modulen und bleiben (die KI verlangt `X-Funkloch-KI` als Schutz vor
/// fremden Webseiten).
fn nur_von_der_freigabe(name: &str) -> bool {
    HERKUNFT.contains(&name)
        || name.starts_with("x-forwarded-")
        || name == NUR_LESEN_KOPF.to_ascii_lowercase()
}

/// Kopfzeilen des Browsers, die ans Modul gehen (ohne Hop-by-hop, `Host`,
/// Längenangaben, Herkunftsangaben wie `Forwarded`/`X-Forwarded-*`/`X-Real-IP` –
/// die setzt nur die Freigabe selbst – und ohne das Sitzungs-Cookie der
/// Freigabe). `Origin` bleibt unverändert.
pub fn anfrage_kopfzeilen(felder: &[(String, String)], cookie: &str) -> Vec<(String, String)> {
    let extra = verbindungs_felder(felder.iter().map(|(k, v)| (k.as_str(), v.as_bytes())));
    let mut out = Vec::new();
    for (k, v) in felder {
        let l = k.to_ascii_lowercase();
        if HOP_BY_HOP.contains(&l.as_str())
            || extra.contains(&l)
            || matches!(l.as_str(), "host" | "content-length" | "expect")
            || nur_von_der_freigabe(&l)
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
    /// `Ok(true)`: Die Verbindung zum Browser taugt für eine weitere Anfrage.
    pub fn weitergeben(
        mut self,
        praefix: &str,
        d: &Dienst,
        http10: bool,
        out: &mut dyn Write,
    ) -> io::Result<bool> {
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
        out.flush()?;
        // Ohne Längenangabe und ohne Chunks endet die Antwort mit der Verbindung.
        Ok(ausgabe != Rahmen::BisEnde)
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
            ("X-Funkloch-KI", "1"),
            ("X-Real-IP", "127.0.0.1"),
            ("x-real-ip", "127.0.0.1"),
            ("X-Client-IP", "127.0.0.1"),
            ("True-Client-IP", "127.0.0.1"),
            ("X-Forwarded", "for=127.0.0.1"),
            ("X-Original-Forwarded-For", "127.0.0.1"),
            ("X-Original-Host", "localhost"),
            ("Via", "1.1 irgendwer"),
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
                "X-Funkloch-KI",
                "Origin"
            ]
        );
        assert_eq!(aus[3].1, "andere=1");
        assert_eq!(aus[5].1, "http://192.168.1.2:8080");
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
