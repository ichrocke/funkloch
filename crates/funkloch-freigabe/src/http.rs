//! Kleiner HTTP/1.1-Server direkt über `TcpStream`.
//!
//! Eigener Server statt `tiny_http`, weil die Freigabe jedem Gerät im Heimnetz
//! offensteht und dafür den Socket selbst in der Hand haben muss: Zeitlimits
//! beim Lesen der Kopfzeilen und des Körpers, beim Schreiben zur Gegenstelle,
//! Grenzen je Quelladresse schon bei der Annahme, und Anfragekörper, die
//! durchgereicht statt ganz in den Speicher gelesen werden. `tiny_http` liest
//! Kopfzeilen ohne Zeitlimit in eigenen Threads und gibt den Socket nicht heraus.
//!
//! Umfang bewusst klein: HTTP/1.0 und 1.1, eine Anfrage nach der anderen je
//! Verbindung (Keep-Alive), Körper mit `Content-Length` oder `chunked`.
//! Streng beim Rahmen (Schutz vor Request-Smuggling): `Transfer-Encoding`
//! zusammen mit `Content-Length`, widersprüchliche oder ungültige Längen,
//! gefaltete Kopfzeilen und Zeilenenden ohne CR werden mit 400 abgelehnt.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Shutdown, TcpStream};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::grenzen::{Grenzen, Voll};
use crate::server::{self, App};

/// Größe aller Kopfzeilen einer Anfrage.
pub const MAX_KOPF: usize = 64 * 1024;
/// Höchstens so viele Kopfzeilen.
const MAX_FELDER: usize = 100;

/// Eine Anfrage (ohne Körper; der wird über [`Verbindung`] gelesen).
#[derive(Debug)]
pub struct Anfrage {
    /// Methode in Großbuchstaben.
    pub methode: String,
    /// Ziel wie in der Anfragezeile.
    pub ziel: String,
    /// HTTP/1.0.
    pub http10: bool,
    /// Kopfzeilen.
    pub felder: Vec<(String, String)>,
    /// Länge des Körpers; `None` bei `Transfer-Encoding: chunked`.
    pub laenge: Option<u64>,
    /// `Expect: 100-continue`: Die Gegenstelle wartet vor dem Körper auf eine Antwort.
    pub erwartet_100: bool,
    /// Die Verbindung soll nach dieser Anfrage enden.
    pub schliessen: bool,
}

/// Warum keine Anfrage gelesen wurde.
#[derive(Debug, PartialEq, Eq)]
pub enum KopfFehler {
    /// Verbindung beendet oder ohne neue Anfrage zu lange offen: still schließen.
    Ende,
    /// Kopfzeilen kamen nicht rechtzeitig vollständig an (408).
    Zeit,
    /// Ungültige Anfrage; Status der Antwort (400, 417, 431, 501, 505).
    Ungueltig(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chunk {
    /// Als Nächstes kommt eine Größenzeile.
    Groesse,
    /// So viele Bytes des Chunks fehlen noch.
    Daten(u64),
    /// Zeilenende nach den Daten.
    DatenEnde,
    /// Anhänge (Trailer) nach dem letzten Chunk.
    Anhang,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rest {
    /// Kein (weiterer) Körper.
    Keiner,
    /// So viele Bytes fehlen noch.
    Laenge(u64),
    /// `chunked`.
    Chunked(Chunk),
    /// Lesefehler oder ungültiger Rahmen: Die Verbindung ist nicht mehr brauchbar.
    Kaputt,
}

/// Eine Verbindung zu einem Browser: gepuffertes Lesen der Anfragen, der Körper
/// der aktuellen Anfrage über [`Read`].
pub struct Verbindung<'a> {
    strom: &'a TcpStream,
    /// Gelesene, noch nicht verbrauchte Bytes: `puffer[von..]`.
    puffer: Vec<u8>,
    von: usize,
    koerper: Rest,
}

fn ist_zeit(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    )
}

fn ungueltig(text: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, text.to_string())
}

fn ist_token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

impl<'a> Verbindung<'a> {
    /// Neue Verbindung.
    pub fn neu(strom: &'a TcpStream) -> Self {
        Verbindung {
            strom,
            puffer: Vec::new(),
            von: 0,
            koerper: Rest::Keiner,
        }
    }

    /// Der Socket zum Schreiben der Antwort.
    pub fn strom(&self) -> &'a TcpStream {
        self.strom
    }

    /// Ist vom Körper der aktuellen Anfrage noch etwas ungelesen (oder der
    /// Rahmen kaputt)? Dann taugt die Verbindung nicht für eine weitere Anfrage.
    pub fn koerper_offen(&self) -> bool {
        self.koerper != Rest::Keiner
    }

    /// Wie viel vom Körper noch fehlt, soweit bekannt (`None`: in Chunks oder
    /// nicht mehr lesbar).
    pub fn koerper_rest(&self) -> Option<u64> {
        match self.koerper {
            Rest::Keiner => Some(0),
            Rest::Laenge(n) => Some(n),
            Rest::Chunked(_) | Rest::Kaputt => None,
        }
    }

    /// Leerlauf-Limit für das Lesen des Körpers setzen.
    pub fn lese_zeit(&self, zeit: Duration) {
        let _ = self.strom.set_read_timeout(Some(zeit));
    }

    /// Liest rohe Bytes: erst aus dem Puffer, dann vom Socket.
    fn roh(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.von < self.puffer.len() {
            let n = out.len().min(self.puffer.len() - self.von);
            out[..n].copy_from_slice(&self.puffer[self.von..self.von + n]);
            self.von += n;
            return Ok(n);
        }
        loop {
            match (&mut &*self.strom).read(out) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                r => return r,
            }
        }
    }

    fn byte(&mut self) -> io::Result<u8> {
        if self.von >= self.puffer.len() {
            self.puffer.clear();
            self.puffer.resize(4096, 0);
            self.von = 0;
            let n = loop {
                match (&mut &*self.strom).read(&mut self.puffer) {
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => {
                        self.puffer.clear();
                        return Err(e);
                    }
                    Ok(n) => break n,
                }
            };
            self.puffer.truncate(n);
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
        }
        let b = self.puffer[self.von];
        self.von += 1;
        Ok(b)
    }

    /// Eine Zeile des Chunk-Rahmens (ohne CRLF), höchstens `max` Bytes.
    fn zeile(&mut self, max: usize) -> io::Result<Vec<u8>> {
        let mut z = Vec::new();
        loop {
            let b = self.byte()?;
            if b == b'\n' {
                if z.pop() != Some(b'\r') {
                    return Err(ungueltig("Zeilenende ohne CR"));
                }
                return Ok(z);
            }
            if z.len() > max {
                return Err(ungueltig("Zeile im Chunk-Rahmen zu lang"));
            }
            z.push(b);
        }
    }

    /// Wartet auf die nächste Anfrage und liest ihre Kopfzeilen.
    pub fn kopf_lesen(&mut self, g: &Grenzen) -> Result<Anfrage, KopfFehler> {
        self.puffer.drain(..self.von);
        self.von = 0;
        self.koerper = Rest::Keiner;
        let mut beginn = (!self.puffer.is_empty()).then(Instant::now);
        let ende = loop {
            // Leerzeilen vor der Anfragezeile sind erlaubt (RFC 9112, 2.2).
            while self.puffer.starts_with(b"\r\n") {
                self.puffer.drain(..2);
            }
            if let Some(p) = self.puffer.windows(4).position(|w| w == b"\r\n\r\n") {
                break p;
            }
            if self.puffer.len() > MAX_KOPF {
                return Err(KopfFehler::Ungueltig(431));
            }
            let warten = match beginn {
                None => g.ruhe,
                Some(t) => match g.kopf.checked_sub(t.elapsed()) {
                    Some(d) if !d.is_zero() => d,
                    _ => return Err(KopfFehler::Zeit),
                },
            };
            let _ = self.strom.set_read_timeout(Some(warten));
            let alt = self.puffer.len();
            self.puffer.resize(alt + 8192, 0);
            let gelesen = (&mut &*self.strom).read(&mut self.puffer[alt..]);
            self.puffer.truncate(alt + *gelesen.as_ref().unwrap_or(&0));
            match gelesen {
                Ok(0) => return Err(KopfFehler::Ende),
                Ok(_) => {
                    beginn.get_or_insert_with(Instant::now);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if ist_zeit(&e) && beginn.is_some() => return Err(KopfFehler::Zeit),
                Err(_) => return Err(KopfFehler::Ende),
            }
        };
        if ende > MAX_KOPF {
            return Err(KopfFehler::Ungueltig(431));
        }
        let a = kopf_auswerten(&self.puffer[..ende]).map_err(KopfFehler::Ungueltig)?;
        self.von = ende + 4;
        self.koerper = match a.laenge {
            Some(0) => Rest::Keiner,
            Some(n) => Rest::Laenge(n),
            None => Rest::Chunked(Chunk::Groesse),
        };
        Ok(a)
    }

    fn koerper_lesen(&mut self, out: &mut [u8]) -> io::Result<usize> {
        loop {
            match self.koerper {
                Rest::Keiner => return Ok(0),
                Rest::Kaputt => return Err(ungueltig("Körper nicht mehr lesbar")),
                Rest::Laenge(rest) => {
                    let n = self.teil(out, rest)?;
                    let rest = rest - n as u64;
                    self.koerper = if rest == 0 {
                        Rest::Keiner
                    } else {
                        Rest::Laenge(rest)
                    };
                    return Ok(n);
                }
                Rest::Chunked(Chunk::Groesse) => {
                    let z = self.zeile(256)?;
                    let z = String::from_utf8_lossy(&z);
                    let hex = z.split(';').next().unwrap_or("").trim_matches([' ', '\t']);
                    if hex.is_empty()
                        || hex.len() > 15
                        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
                    {
                        return Err(ungueltig("ungültige Chunk-Größe"));
                    }
                    let n = u64::from_str_radix(hex, 16)
                        .map_err(|_| ungueltig("ungültige Chunk-Größe"))?;
                    self.koerper = Rest::Chunked(if n == 0 {
                        Chunk::Anhang
                    } else {
                        Chunk::Daten(n)
                    });
                }
                Rest::Chunked(Chunk::Daten(rest)) => {
                    let n = self.teil(out, rest)?;
                    let rest = rest - n as u64;
                    self.koerper = Rest::Chunked(if rest == 0 {
                        Chunk::DatenEnde
                    } else {
                        Chunk::Daten(rest)
                    });
                    return Ok(n);
                }
                Rest::Chunked(Chunk::DatenEnde) => {
                    if !self.zeile(2)?.is_empty() {
                        return Err(ungueltig("Chunk ohne Zeilenende"));
                    }
                    self.koerper = Rest::Chunked(Chunk::Groesse);
                }
                Rest::Chunked(Chunk::Anhang) => {
                    // Anhänge werden gelesen und verworfen, in Grenzen.
                    let mut gesamt = 0;
                    loop {
                        let z = self.zeile(8192)?;
                        if z.is_empty() {
                            break;
                        }
                        gesamt += z.len();
                        if gesamt > 16 * 1024 {
                            return Err(ungueltig("Anhang zu groß"));
                        }
                    }
                    self.koerper = Rest::Keiner;
                    return Ok(0);
                }
            }
        }
    }

    /// Liest höchstens `rest` Bytes des Körpers; ein vorzeitiges Ende ist ein Fehler.
    fn teil(&mut self, out: &mut [u8], rest: u64) -> io::Result<usize> {
        let n = usize::try_from(rest).unwrap_or(usize::MAX).min(out.len());
        match self.roh(&mut out[..n])? {
            0 => Err(io::ErrorKind::UnexpectedEof.into()),
            k => Ok(k),
        }
    }

    /// Liest den Rest des Körpers und verwirft ihn – höchstens `max` Bytes und
    /// `frist` lang. `true`, wenn der Körper danach vollständig gelesen ist.
    ///
    /// Wird eine Anfrage beantwortet (403, 401, 405 …) und die Verbindung mit
    /// ungelesenen Bytes geschlossen, quittiert Windows das mit einem RST: Der
    /// Browser sieht dann einen Abbruch statt der Antwort.
    pub fn verwerfen(&mut self, max: u64, frist: Duration) -> bool {
        let start = Instant::now();
        let mut gelesen = 0u64;
        let mut buf = [0u8; 16 * 1024];
        while self.koerper_offen() {
            let Some(zeit) = frist.checked_sub(start.elapsed()).filter(|d| !d.is_zero()) else {
                return false;
            };
            if gelesen >= max {
                return false;
            }
            self.lese_zeit(zeit);
            match self.read(&mut buf) {
                Ok(n) => gelesen += n as u64,
                Err(_) => return false,
            }
        }
        true
    }
}

impl Read for Verbindung<'_> {
    /// Liest den Körper der aktuellen Anfrage (ohne Rahmen); `Ok(0)` am Ende.
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        let r = self.koerper_lesen(out);
        if r.is_err() {
            self.koerper = Rest::Kaputt;
        }
        r
    }
}

/// Wertet Anfragezeile und Kopfzeilen aus (`roh` ohne die abschließende Leerzeile).
/// Fehler: Status der Antwort.
pub fn kopf_auswerten(roh: &[u8]) -> Result<Anfrage, u16> {
    // Nur druckbares ASCII (und Tab): wie bisher mit tiny_http.
    if !roh
        .iter()
        .all(|&b| (0x20..0x7f).contains(&b) || matches!(b, b'\r' | b'\n' | b'\t'))
    {
        return Err(400);
    }
    let text = std::str::from_utf8(roh).map_err(|_| 400u16)?;
    let mut zeilen = text.split("\r\n");
    let erste = zeilen.next().unwrap_or("");
    let mut teile = erste.split(' ');
    let (Some(methode), Some(ziel), Some(version), None) =
        (teile.next(), teile.next(), teile.next(), teile.next())
    else {
        return Err(400);
    };
    if !ist_token(methode) || methode.len() > 32 || ziel.is_empty() || ziel.contains('\t') {
        return Err(400);
    }
    let http10 = match version {
        "HTTP/1.1" => false,
        "HTTP/1.0" => true,
        v if v.starts_with("HTTP/") => return Err(505),
        _ => return Err(400),
    };
    let mut felder: Vec<(String, String)> = Vec::new();
    for z in zeilen {
        // Einzelnes CR oder LF mitten im Kopf, gefaltete Zeilen: ablehnen.
        if z.contains(['\r', '\n']) || z.starts_with([' ', '\t']) {
            return Err(400);
        }
        let (name, wert) = z.split_once(':').ok_or(400u16)?;
        if !ist_token(name) {
            return Err(400);
        }
        if felder.len() >= MAX_FELDER {
            return Err(431);
        }
        felder.push((name.to_string(), wert.trim_matches([' ', '\t']).to_string()));
    }
    let werte = |name: &str| -> Vec<&str> {
        felder
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
            .collect()
    };
    let te = werte("transfer-encoding");
    let cl = werte("content-length");
    let laenge = if !te.is_empty() {
        // Beides zugleich oder `chunked` unter HTTP/1.0 ist der klassische Weg,
        // zwei Leser unterschiedlich zählen zu lassen.
        if http10 || !cl.is_empty() {
            return Err(400);
        }
        if te.len() != 1 || !te[0].eq_ignore_ascii_case("chunked") {
            return Err(501);
        }
        None
    } else if let Some(erste) = cl.first() {
        if cl.iter().any(|x| x != erste)
            || erste.is_empty()
            || erste.len() > 18
            || !erste.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(400);
        }
        Some(erste.parse::<u64>().map_err(|_| 400u16)?)
    } else {
        Some(0)
    };
    let mut erwartet_100 = false;
    for e in werte("expect") {
        if e.eq_ignore_ascii_case("100-continue") {
            erwartet_100 = !http10;
        } else {
            return Err(417);
        }
    }
    let schliessen = http10
        || werte("connection")
            .iter()
            .flat_map(|v| v.split(','))
            .any(|t| t.trim().eq_ignore_ascii_case("close"));
    Ok(Anfrage {
        methode: methode.to_ascii_uppercase(),
        ziel: ziel.to_string(),
        http10,
        felder,
        laenge,
        erwartet_100,
        schliessen,
    })
}

fn grund(status: u16) -> &'static str {
    match status {
        200 => "OK",
        206 => "Partial Content",
        303 => "See Other",
        304 => "Not Modified",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        413 => "Content Too Large",
        416 => "Range Not Satisfiable",
        417 => "Expectation Failed",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        505 => "HTTP Version Not Supported",
        _ => "Status",
    }
}

/// Datum im Format der Kopfzeile `Date` (RFC 9110, 5.6.7).
pub fn http_datum(zeit: SystemTime) -> String {
    let sek = zeit
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let tage = sek.div_euclid(86_400);
    let rest = sek.rem_euclid(86_400);
    // Tage seit 1970 → Jahr, Monat, Tag (Algorithmus nach Howard Hinnant).
    let z = tage + 719_468;
    let aera = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let tag = doy - (153 * mp + 2) / 5 + 1;
    let monat = if mp < 10 { mp + 3 } else { mp - 9 };
    let jahr = yoe + aera * 400 + i64::from(monat <= 2);
    const TAGE: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONATE: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!(
        "{}, {:02} {} {:04} {:02}:{:02}:{:02} GMT",
        TAGE[tage.rem_euclid(7) as usize],
        tag,
        MONATE[(monat - 1) as usize],
        jahr,
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Baut den Kopf einer eigenen Antwort. `laenge`: Wert für `Content-Length`
/// (entfällt bei Antworten ohne Inhalt: 1xx, 204, 304).
pub fn antwort_kopf(
    status: u16,
    kopf: &[(&str, String)],
    laenge: u64,
    schliessen: bool,
) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 {status} {}\r\nDate: {}\r\n",
        grund(status),
        http_datum(SystemTime::now())
    );
    for (k, v) in kopf {
        if ist_token(k) && !v.contains(['\r', '\n']) {
            out.push_str(&format!("{k}: {v}\r\n"));
        }
    }
    if !(status < 200 || status == 204 || status == 304) {
        out.push_str(&format!("Content-Length: {laenge}\r\n"));
    }
    out.push_str(if schliessen {
        "Connection: close\r\n\r\n"
    } else {
        "\r\n"
    });
    out.into_bytes()
}

/// Schickt eine kleine Textantwort und beendet danach die Verbindung.
fn kurz(strom: &TcpStream, status: u16, text: &str, extra: &[(&str, String)]) {
    let mut kopf: Vec<(&str, String)> = vec![
        ("Content-Type", "text/plain; charset=utf-8".into()),
        ("Cache-Control", "no-store".into()),
        ("X-Content-Type-Options", "nosniff".into()),
    ];
    kopf.extend(extra.iter().map(|(k, v)| (*k, v.clone())));
    let mut daten = antwort_kopf(status, &kopf, text.len() as u64, true);
    daten.extend_from_slice(text.as_bytes());
    let _ = (&mut &*strom).write_all(&daten);
}

/// Schließt geordnet: erst das Senden beenden, dann kurz lesen, was noch
/// unterwegs ist. Ein Socket, der mit ungelesenen Bytes geschlossen wird, löst
/// (vor allem unter Windows) ein RST aus, das die eben gesendete Antwort beim
/// Empfänger verwerfen kann.
pub fn ausklingen(strom: &TcpStream) {
    let _ = strom.shutdown(Shutdown::Write);
    let start = Instant::now();
    let mut buf = [0u8; 8192];
    let mut gesamt = 0usize;
    let _ = strom.set_read_timeout(Some(Duration::from_millis(250)));
    while start.elapsed() < Duration::from_secs(1) && gesamt < 1024 * 1024 {
        match (&mut &*strom).read(&mut buf) {
            Ok(n) if n > 0 => gesamt += n,
            _ => break,
        }
    }
}

/// Weist eine Verbindung ab, für die es keinen Platz gibt: kurze Antwort mit
/// `Retry-After` statt eines hängenden Verbindungsaufbaus.
pub fn abweisen(strom: &TcpStream, voll: Voll) {
    let _ = strom.set_write_timeout(Some(Duration::from_millis(500)));
    let _ = strom.set_read_timeout(Some(Duration::from_millis(100)));
    // Die Anfrage ist meist schon unterwegs: einmal lesen, damit das Schließen
    // die Antwort nicht mit einem RST überholt.
    let mut buf = [0u8; 4096];
    let _ = (&mut &*strom).read(&mut buf);
    let (status, text) = match voll {
        Voll::Geraet => (
            429,
            "Zu viele Verbindungen von diesem Gerät. Versuch es gleich noch einmal.\n",
        ),
        Voll::Gesamt => (
            503,
            "Gerade sind zu viele Verbindungen offen. Versuch es gleich noch einmal.\n",
        ),
    };
    kurz(strom, status, text, &[("Retry-After", "2".into())]);
    let _ = strom.shutdown(Shutdown::Write);
}

/// Bedient eine Verbindung, bis sie endet.
pub fn bedienen(app: &App, strom: &TcpStream, quelle: IpAddr) {
    let g = &app.grenzen;
    let _ = strom.set_nodelay(true);
    let _ = strom.set_write_timeout(Some(g.schreiben));
    let mut v = Verbindung::neu(strom);
    loop {
        let anfrage = match v.kopf_lesen(g) {
            Ok(a) => a,
            Err(KopfFehler::Ende) => return,
            Err(KopfFehler::Zeit) => {
                kurz(strom, 408, "Die Anfrage kam nicht rechtzeitig an.\n", &[]);
                return;
            }
            Err(KopfFehler::Ungueltig(status)) => {
                kurz(strom, status, "Ungültige Anfrage.\n", &[]);
                ausklingen(strom);
                return;
            }
        };
        if !server::bearbeiten(app, &mut v, &anfrage, quelle) {
            ausklingen(strom);
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn kopf(text: &str) -> Result<Anfrage, u16> {
        kopf_auswerten(text.as_bytes())
    }

    #[test]
    fn anfragezeile_und_felder() {
        let a = kopf("get /wiki/?q=a%20b HTTP/1.1\r\nHost: funkloch.local:8080\r\nX-Leer:\r\nCookie:  a=1 \t").unwrap();
        assert_eq!(
            (a.methode.as_str(), a.ziel.as_str()),
            ("GET", "/wiki/?q=a%20b")
        );
        assert!(!a.http10 && !a.schliessen && !a.erwartet_100);
        assert_eq!(a.laenge, Some(0));
        assert_eq!(a.felder[1], ("X-Leer".to_string(), String::new()));
        assert_eq!(a.felder[2].1, "a=1");
        let a = kopf("GET / HTTP/1.0\r\nHost: x").unwrap();
        assert!(a.http10 && a.schliessen);
        let a = kopf("GET / HTTP/1.1\r\nConnection: Keep-Alive, Close").unwrap();
        assert!(a.schliessen);
        for (roh, status) in [
            ("GET /", 400),
            ("GET / HTTP/1.1 x", 400),
            ("GET  / HTTP/1.1", 400),
            ("G(T / HTTP/1.1", 400),
            ("GET / HTTP/2.0", 505),
            ("GET / FTP/1.1", 400),
            ("GET / HTTP/1.1\r\nkein doppelpunkt", 400),
            ("GET / HTTP/1.1\r\nName : wert", 400),
            ("GET / HTTP/1.1\r\nA: 1\r\n gefaltet", 400),
            ("GET / HTTP/1.1\r\nA: 1\nB: 2", 400),
            ("GET / HTTP/1.1\r\nA: \u{e4}", 400),
            ("GET / HTTP/1.1\r\nA: a\0b", 400),
            ("GET / HTTP/1.1\r\nExpect: etwas", 417),
        ] {
            assert_eq!(kopf(roh).err(), Some(status), "{roh:?}");
        }
        let viele = format!("GET / HTTP/1.1{}", "\r\nA: 1".repeat(MAX_FELDER + 1));
        assert_eq!(kopf(&viele).err(), Some(431));
    }

    /// Der Rahmen des Körpers ist eindeutig oder die Anfrage wird abgelehnt.
    #[test]
    fn rahmen_ist_streng() {
        let l = |roh: &str| kopf(&format!("POST / HTTP/1.1\r\n{roh}")).map(|a| a.laenge);
        assert_eq!(l("Content-Length: 12"), Ok(Some(12)));
        assert_eq!(l("Content-Length: 12\r\ncontent-length: 12"), Ok(Some(12)));
        assert_eq!(l("Transfer-Encoding: Chunked"), Ok(None));
        for (roh, status) in [
            ("Content-Length: 12\r\nContent-Length: 13", 400),
            ("Content-Length: 12, 12", 400),
            ("Content-Length: +12", 400),
            ("Content-Length: 0x10", 400),
            ("Content-Length: -1", 400),
            ("Content-Length:", 400),
            ("Content-Length: 99999999999999999999", 400),
            ("Transfer-Encoding: chunked\r\nContent-Length: 5", 400),
            ("Content-Length: 5\r\nTransfer-Encoding: chunked", 400),
            ("Transfer-Encoding: gzip, chunked", 501),
            (
                "Transfer-Encoding: chunked\r\nTransfer-Encoding: chunked",
                501,
            ),
            ("Transfer-Encoding: xchunked", 501),
            ("Transfer-Encoding: identity", 501),
        ] {
            assert_eq!(l(roh).err(), Some(status), "{roh:?}");
        }
        assert_eq!(
            kopf("POST / HTTP/1.0\r\nTransfer-Encoding: chunked").err(),
            Some(400)
        );
        let a = kopf("PUT / HTTP/1.1\r\nExpect: 100-Continue\r\nContent-Length: 3").unwrap();
        assert!(a.erwartet_100);
    }

    /// Ein Paar verbundener Sockets: (Server-Seite, Client-Seite).
    fn paar() -> (TcpStream, TcpStream) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let (s, _) = l.accept().unwrap();
        (s, c)
    }

    fn schnell() -> Grenzen {
        Grenzen {
            ruhe: Duration::from_millis(300),
            kopf: Duration::from_millis(300),
            ..Grenzen::default()
        }
    }

    #[test]
    fn koerper_mit_laenge_und_folgeanfrage() {
        let (s, mut c) = paar();
        c.write_all(
            b"\r\nPOST /a HTTP/1.1\r\nContent-Length: 5\r\n\r\nhalloGET /b HTTP/1.1\r\n\r\n",
        )
        .unwrap();
        let mut v = Verbindung::neu(&s);
        let a = v.kopf_lesen(&schnell()).unwrap();
        assert_eq!((a.ziel.as_str(), a.laenge), ("/a", Some(5)));
        assert!(v.koerper_offen());
        let mut k = Vec::new();
        v.read_to_end(&mut k).unwrap();
        assert_eq!(k, b"hallo");
        assert!(!v.koerper_offen());
        // Die zweite Anfrage lag schon im Puffer.
        let b = v.kopf_lesen(&schnell()).unwrap();
        assert_eq!(b.ziel, "/b");
        // Danach kommt nichts mehr: still beenden.
        assert_eq!(v.kopf_lesen(&schnell()).err(), Some(KopfFehler::Ende));
    }

    #[test]
    fn koerper_chunked() {
        let (s, mut c) = paar();
        c.write_all(
            b"POST /a HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n\
              5\r\nhallo\r\nA;ext=1\r\n0123456789\r\n0\r\nX-Anhang: 1\r\n\r\nGET /b HTTP/1.1\r\n\r\n",
        )
        .unwrap();
        let mut v = Verbindung::neu(&s);
        let a = v.kopf_lesen(&schnell()).unwrap();
        assert_eq!(a.laenge, None);
        let mut k = Vec::new();
        v.read_to_end(&mut k).unwrap();
        assert_eq!(k, b"hallo0123456789");
        assert_eq!(v.kopf_lesen(&schnell()).unwrap().ziel, "/b");
    }

    #[test]
    fn kaputter_oder_abgebrochener_koerper_ist_ein_fehler() {
        for roh in [
            &b"POST / HTTP/1.1\r\nContent-Length: 10\r\n\r\nhal"[..],
            b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhal",
            b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhallo\r\n",
            b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhalloXX0\r\n\r\n",
            b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n",
            b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n-5\r\nhallo\r\n0\r\n\r\n",
            b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5\nhallo\n0\n\n",
            b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n11111111111111111\r\n",
        ] {
            let (s, mut c) = paar();
            c.write_all(roh).unwrap();
            drop(c);
            let mut v = Verbindung::neu(&s);
            v.kopf_lesen(&schnell()).unwrap();
            let mut k = Vec::new();
            assert!(
                v.read_to_end(&mut k).is_err(),
                "{:?}",
                String::from_utf8_lossy(roh)
            );
            assert!(v.koerper_offen());
            assert!(v.read(&mut [0u8; 8]).is_err(), "bleibt kaputt");
        }
    }

    #[test]
    fn kopfzeilen_haben_ein_zeitlimit() {
        // Gar nichts gesendet: still beenden (kein 408 an Vorab-Verbindungen).
        let (s, _c) = paar();
        let t = Instant::now();
        assert_eq!(
            Verbindung::neu(&s).kopf_lesen(&schnell()).err(),
            Some(KopfFehler::Ende)
        );
        assert!(t.elapsed() < Duration::from_secs(2));
        // Tröpfelnde Kopfzeilen: Gesamtzeit zählt, nicht der Leerlauf.
        let (s, mut c) = paar();
        let tropf = std::thread::spawn(move || {
            let _ = c.write_all(b"GET / HTTP/1.1\r\n");
            for _ in 0..40 {
                std::thread::sleep(Duration::from_millis(50));
                if c.write_all(b"X-A: 1\r\n").is_err() {
                    break;
                }
            }
            c
        });
        let t = Instant::now();
        assert_eq!(
            Verbindung::neu(&s).kopf_lesen(&schnell()).err(),
            Some(KopfFehler::Zeit)
        );
        assert!(
            t.elapsed() < Duration::from_millis(1500),
            "{:?}",
            t.elapsed()
        );
        drop(s);
        let _ = tropf.join();
        // Zu große Kopfzeilen.
        let (s, mut c) = paar();
        let schreiber = std::thread::spawn(move || {
            let _ = c.write_all(b"GET / HTTP/1.1\r\nX: ");
            let _ = c.write_all(&vec![b'a'; MAX_KOPF + 10_000]);
            c
        });
        let lang = Grenzen::default();
        assert_eq!(
            Verbindung::neu(&s).kopf_lesen(&lang).err(),
            Some(KopfFehler::Ungueltig(431))
        );
        drop(s);
        let _ = schreiber.join();
    }

    #[test]
    fn verwerfen_ist_begrenzt() {
        let (s, mut c) = paar();
        c.write_all(b"POST / HTTP/1.1\r\nContent-Length: 6\r\n\r\nabcdef")
            .unwrap();
        let mut v = Verbindung::neu(&s);
        v.kopf_lesen(&schnell()).unwrap();
        assert!(v.verwerfen(100, Duration::from_secs(1)));
        // Körper kommt nicht: nach der Frist aufgeben.
        let (s, mut c) = paar();
        c.write_all(b"POST / HTTP/1.1\r\nContent-Length: 600\r\n\r\nabc")
            .unwrap();
        let mut v = Verbindung::neu(&s);
        v.kopf_lesen(&schnell()).unwrap();
        let t = Instant::now();
        assert!(!v.verwerfen(1000, Duration::from_millis(200)));
        assert!(t.elapsed() < Duration::from_secs(2));
        // Mehr als die erlaubte Menge.
        let (s, mut c) = paar();
        c.write_all(b"POST / HTTP/1.1\r\nContent-Length: 1000000\r\n\r\n")
            .unwrap();
        c.write_all(&[b'x'; 40_000]).unwrap();
        let mut v = Verbindung::neu(&s);
        v.kopf_lesen(&schnell()).unwrap();
        let t = Instant::now();
        assert!(!v.verwerfen(10, Duration::from_secs(5)));
        assert!(t.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn datum() {
        let t = |s: u64| http_datum(UNIX_EPOCH + Duration::from_secs(s));
        assert_eq!(t(0), "Thu, 01 Jan 1970 00:00:00 GMT");
        assert_eq!(t(784_111_777), "Sun, 06 Nov 1994 08:49:37 GMT");
        assert_eq!(t(1_709_210_096), "Thu, 29 Feb 2024 12:34:56 GMT");
        assert_eq!(t(1_796_083_200), "Tue, 01 Dec 2026 00:00:00 GMT");
    }

    #[test]
    fn antwortkopf() {
        let k = antwort_kopf(
            200,
            &[("X-A", "1".into()), ("X-B", "a\r\nb".into())],
            5,
            true,
        );
        let k = String::from_utf8(k).unwrap();
        assert!(k.starts_with("HTTP/1.1 200 OK\r\nDate: "));
        assert!(k.contains("\r\nX-A: 1\r\n") && !k.contains("X-B"));
        assert!(k.ends_with("Content-Length: 5\r\nConnection: close\r\n\r\n"));
        let k = String::from_utf8(antwort_kopf(304, &[], 0, false)).unwrap();
        assert!(!k.contains("Content-Length") && k.ends_with("GMT\r\n\r\n"));
    }
}
