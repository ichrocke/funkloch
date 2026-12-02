//! Anbindung an Funkloch Sprache (`--sprache-url`, vom Launcher gesetzt):
//! „Diktieren“ und „Vorlesen“ im Übersetzer.
//!
//! Der Browser spricht nur mit dem Übersetzer; der reicht drei feste Anfragen
//! **Server zu Server** über Loopback an das Sprach-Modul weiter (wie Funkloch
//! KI das Wiki fragt). So braucht es kein CORS zwischen zwei Loopback-Ports,
//! und hinter der Freigabe ändert sich nichts.
//!
//! - `GET  /api/sprache/faehigkeiten` → `GET <sprache>/api/faehigkeiten`
//!   (immer 200, eingepackt: `{"verbunden":…,"grund":…,"faehigkeiten":…}`)
//! - `POST /api/sprache/tts` (JSON) → `POST <sprache>/api/tts` → WAV
//! - `POST /api/sprache/stt?sprache=…` (Audio) → `POST <sprache>/api/stt`,
//!   der NDJSON-Strom wird Zeile für Zeile durchgereicht (Lebenszeichen alle
//!   5 s – die Freigabe wartet höchstens 30 s auf den Kopf und 120 s auf das
//!   nächste Byte).
//!
//! Keine offene Weiterleitung: Ziel ist nur die Loopback-Adresse aus der
//! Befehlszeile ([`pruefe_url`]), die Pfade sind fest, Anfrage-JSON und
//! Abfrage werden aus geprüften Feldern neu gebaut, Antworten (JSON, NDJSON)
//! neu geschrieben. Grenzen wie im Sprach-Modul; nichts wird gespeichert.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::IpAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::{json, Map, Value};

/// Kopf, den Funkloch Sprache bei `POST` verlangt.
pub const KOPF_SPRACHE: &str = "X-Funkloch-Sprache";
/// Höchstgröße einer Audiodatei (wie Funkloch Sprache).
pub const MAX_AUDIO: u64 = 20 * 1024 * 1024;
/// Höchstens so viele Zeichen je Vorlese-Auftrag (wie Funkloch Sprache).
pub const MAX_ZEICHEN: usize = 5000;
/// Höchstgröße einer vorgelesenen WAV (5000 Zeichen ≈ 5 min bei 22 kHz/16 bit
/// sind rund 13 MB; langsames Tempo verdoppelt das).
const MAX_WAV: u64 = 40 * 1024 * 1024;
/// Höchstgröße einer JSON-Antwort (Fähigkeiten, Fehler) und einer NDJSON-Zeile.
const MAX_JSON: u64 = 256 * 1024;
/// Höchstens so viele weitergereichte Anfragen zugleich (Sprache rechnet
/// ohnehin je Art nur eine; so bleiben Threads fürs Übersetzen frei).
pub const MAX_WEITER: usize = 4;

/// Was beim Weiterreichen schiefging.
#[derive(Debug, PartialEq, Eq)]
pub enum Fehler {
    /// Kein `--sprache-url` (Sprache nicht installiert oder lief nicht beim Start).
    NichtVerbunden,
    /// Funkloch Sprache antwortet nicht (beendet?).
    NichtErreichbar(String),
    /// Funkloch Sprache antwortet zu langsam.
    Zeitlimit,
    /// Antwort unbrauchbar.
    Antwort(String),
    /// Schon [`MAX_WEITER`] Anfragen unterwegs.
    Belegt,
}

/// Antwort des Sprach-Moduls (ohne Strom).
#[derive(Debug)]
pub struct Antwort {
    /// HTTP-Status.
    pub status: u16,
    /// Inhaltstyp (nur `audio/wav` oder `application/json`).
    pub typ: &'static str,
    /// Ausgewählte Kopfzeilen (`X-Funkloch-…` Werte zur Dauer/Stimme).
    pub koepfe: Vec<(&'static str, String)>,
    /// Inhalt.
    pub inhalt: Vec<u8>,
}

/// Prüft `--sprache-url`: nur `http://` auf diesem Rechner (Loopback-IP oder
/// `localhost`), ohne Anmeldedaten, Abfrage oder Anker. Ergebnis endet auf `/`.
pub fn pruefe_url(url: &str) -> Result<String, String> {
    let falsch = || format!("--sprache-url: nur http://-Adressen auf diesem Rechner: {url}");
    let rest = url.strip_prefix("http://").ok_or_else(falsch)?;
    if rest.contains(['@', '?', '#', '\\']) || rest.chars().any(|c| c.is_whitespace()) {
        return Err(falsch());
    }
    let (hostport, pfad) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = if let Some(r) = hostport.strip_prefix('[') {
        let (h, nach) = r.split_once(']').ok_or_else(falsch)?;
        (h, nach.strip_prefix(':'))
    } else {
        match hostport.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (hostport, None),
        }
    };
    let loopback = host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());
    let port_ok = port.is_none_or(|p| p.parse::<u16>().is_ok_and(|p| p > 0));
    let pfad_ok = pfad.split('/').all(|s| {
        s != ".."
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.~".contains(c))
    });
    if !loopback || !port_ok || !pfad_ok {
        return Err(falsch());
    }
    let mut out = format!("http://{hostport}{pfad}");
    if !out.ends_with('/') {
        out.push('/');
    }
    Ok(out)
}

/// Verbindung zu Funkloch Sprache.
pub struct Sprache {
    basis: Option<String>,
    kurz: ureq::Agent,
    vorlesen: ureq::Agent,
    erkennen: ureq::Agent,
    unterwegs: AtomicUsize,
}

/// Belegter Platz für eine weitergereichte Anfrage.
pub struct Platz<'a>(&'a AtomicUsize);

impl Drop for Platz<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn agent(antwort: Duration, inhalt: Option<Duration>) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(2)))
        .timeout_send_body(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(antwort))
        .timeout_recv_body(inhalt)
        .build();
    ureq::Agent::new_with_config(config)
}

fn fehler_aus(e: ureq::Error) -> Fehler {
    match e {
        // Kommt schon die Verbindung nicht zustande, läuft dort nichts (mehr). Unter Windows
        // wird ein geschlossener Port nicht sofort abgewiesen, sondern läuft ins Zeitlimit –
        // für die Oberfläche ist das dasselbe wie „nicht erreichbar“.
        ureq::Error::Timeout(ureq::Timeout::Connect) => {
            Fehler::NichtErreichbar("keine Verbindung (Zeitlimit beim Verbinden)".into())
        }
        ureq::Error::Timeout(_) => Fehler::Zeitlimit,
        e => Fehler::NichtErreichbar(e.to_string()),
    }
}

/// Liest höchstens `max` Bytes; mehr ist ein Fehler.
fn lesen_begrenzt(r: impl Read, max: u64) -> Result<Vec<u8>, Fehler> {
    let mut v = Vec::new();
    r.take(max + 1)
        .read_to_end(&mut v)
        .map_err(|e| Fehler::Antwort(e.to_string()))?;
    if v.len() as u64 > max {
        return Err(Fehler::Antwort("Antwort zu groß".into()));
    }
    Ok(v)
}

/// JSON-Antwort neu schreiben (nur gültiges JSON geht weiter).
fn json_neu(daten: &[u8]) -> Result<Vec<u8>, Fehler> {
    let v: Value = serde_json::from_slice(daten).map_err(|e| Fehler::Antwort(e.to_string()))?;
    Ok(serde_json::to_vec(&v).expect("JSON"))
}

impl Sprache {
    /// `basis`: geprüfte Adresse aus [`pruefe_url`] oder `None`.
    pub fn new(basis: Option<String>) -> Sprache {
        Sprache {
            basis,
            kurz: agent(Duration::from_secs(5), Some(Duration::from_secs(10))),
            // Funkloch Sprache rechnet die ganze WAV, bevor sie antwortet.
            vorlesen: agent(Duration::from_secs(120), Some(Duration::from_secs(120))),
            // Der Kopf kommt sofort; dann Lebenszeichen alle 5 s bis zum Ergebnis.
            erkennen: agent(Duration::from_secs(30), Some(Duration::from_secs(30 * 60))),
            unterwegs: AtomicUsize::new(0),
        }
    }

    /// Ist eine Adresse bekannt?
    pub fn verbunden(&self) -> bool {
        self.basis.is_some()
    }

    fn ziel(&self, pfad: &str) -> Result<String, Fehler> {
        let b = self.basis.as_ref().ok_or(Fehler::NichtVerbunden)?;
        Ok(format!("{b}{pfad}"))
    }

    fn platz(&self) -> Result<Platz<'_>, Fehler> {
        let p = Platz(&self.unterwegs);
        if self.unterwegs.fetch_add(1, Ordering::SeqCst) >= MAX_WEITER {
            return Err(Fehler::Belegt);
        }
        Ok(p)
    }

    /// `GET /api/faehigkeiten` des Sprach-Moduls.
    pub fn faehigkeiten(&self, fern: bool) -> Result<Value, Fehler> {
        let url = self.ziel("api/faehigkeiten")?;
        let mut req = self.kurz.get(&url);
        if fern {
            req = req.header("X-Forwarded-Host", "funkloch-uebersetzer");
        }
        let resp = req.call().map_err(fehler_aus)?;
        if resp.status().as_u16() != 200 {
            return Err(Fehler::Antwort(format!("Status {}", resp.status())));
        }
        let daten = lesen_begrenzt(resp.into_body().into_reader(), MAX_JSON)?;
        let v: Value =
            serde_json::from_slice(&daten).map_err(|e| Fehler::Antwort(e.to_string()))?;
        if !v.is_object() || !v["vorlesen"].is_object() || !v["spracheingabe"].is_object() {
            return Err(Fehler::Antwort("keine Fähigkeiten".into()));
        }
        Ok(v)
    }

    /// `POST /api/tts`: `anfrage` ist schon geprüft ([`tts_anfrage`]).
    pub fn tts(&self, anfrage: &Value) -> Result<Antwort, Fehler> {
        let url = self.ziel("api/tts")?;
        let _platz = self.platz()?;
        let resp = self
            .vorlesen
            .post(&url)
            .header(KOPF_SPRACHE, "1")
            .header("Content-Type", "application/json")
            .send(serde_json::to_vec(anfrage).expect("JSON").as_slice())
            .map_err(fehler_aus)?;
        let status = resp.status().as_u16();
        let typ = resp
            .headers()
            .get("Content-Type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if status == 200 && typ.starts_with("audio/wav") {
            let mut koepfe = Vec::new();
            for k in [
                "X-Funkloch-Saetze",
                "X-Funkloch-Dauer-Ms",
                "X-Funkloch-Rechenzeit-Ms",
                "X-Funkloch-Gesamt-Ms",
                "X-Funkloch-Stimme",
            ] {
                let wert = resp.headers().get(k).and_then(|v| v.to_str().ok());
                if let Some(w) =
                    wert.filter(|w| w.len() <= 100 && w.bytes().all(|b| b.is_ascii_graphic()))
                {
                    koepfe.push((k, w.to_string()));
                }
            }
            let inhalt = lesen_begrenzt(resp.into_body().into_reader(), MAX_WAV)?;
            if inhalt.len() < 44 || &inhalt[..4] != b"RIFF" || &inhalt[8..12] != b"WAVE" {
                return Err(Fehler::Antwort("keine WAV-Datei".into()));
            }
            return Ok(Antwort {
                status,
                typ: "audio/wav",
                koepfe,
                inhalt,
            });
        }
        if status == 200 || !typ.starts_with("application/json") {
            return Err(Fehler::Antwort(format!("Status {status}, Typ {typ}")));
        }
        let inhalt = json_neu(&lesen_begrenzt(resp.into_body().into_reader(), MAX_JSON)?)?;
        let mut koepfe = Vec::new();
        if status == 503 {
            koepfe.push(("Retry-After", "3".to_string()));
        }
        Ok(Antwort {
            status,
            typ: "application/json",
            koepfe,
            inhalt,
        })
    }

    /// `POST /api/stt?<abfrage>`: `abfrage` ist schon geprüft ([`stt_abfrage`]),
    /// `typ` ein Audio-Typ. Bei Status 200 schreibt `strom` jede NDJSON-Zeile
    /// (neu als JSON geschrieben) und kann abbrechen (`false` = Browser weg).
    /// Sonst kommt die Fehlerantwort zurück.
    pub fn stt(
        &self,
        abfrage: &str,
        typ: &str,
        audio: &[u8],
        fern: bool,
        strom: &mut dyn FnMut(Option<&Value>) -> bool,
    ) -> Result<Option<Antwort>, Fehler> {
        let url = self.ziel(&format!("api/stt?{abfrage}"))?;
        let _platz = self.platz()?;
        let mut req = self
            .erkennen
            .post(&url)
            .header(KOPF_SPRACHE, "1")
            .header("Content-Type", typ);
        if fern {
            // Funkloch Sprache erlaubt das große Erkennungsmodell dann nicht.
            req = req.header("X-Forwarded-Host", "funkloch-uebersetzer");
        }
        let resp = req.send(audio).map_err(fehler_aus)?;
        let status = resp.status().as_u16();
        let rtyp = resp
            .headers()
            .get("Content-Type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if status != 200 {
            if !rtyp.starts_with("application/json") {
                return Err(Fehler::Antwort(format!("Status {status}, Typ {rtyp}")));
            }
            let inhalt = json_neu(&lesen_begrenzt(resp.into_body().into_reader(), MAX_JSON)?)?;
            let mut koepfe = Vec::new();
            if status == 503 {
                koepfe.push(("Retry-After", "3".to_string()));
            }
            return Ok(Some(Antwort {
                status,
                typ: "application/json",
                koepfe,
                inhalt,
            }));
        }
        if !rtyp.starts_with("application/x-ndjson") {
            return Err(Fehler::Antwort(format!("Typ {rtyp}")));
        }
        // Ab hier steht der eigene Kopf (Status 200); Fehler gehen als Zeile.
        if !strom(None) {
            return Ok(None);
        }
        let mut leser = BufReader::new(resp.into_body().into_reader());
        let mut zeile = Vec::new();
        loop {
            zeile.clear();
            let n = (&mut leser).take(MAX_JSON).read_until(b'\n', &mut zeile);
            match n {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) => {
                    let ende = match e.kind() {
                        std::io::ErrorKind::TimedOut => Fehler::Zeitlimit,
                        _ => Fehler::Antwort(e.to_string()),
                    };
                    return Err(ende);
                }
            }
            if zeile.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            let v: Value = serde_json::from_slice(&zeile)
                .map_err(|e| Fehler::Antwort(format!("Zeile: {e}")))?;
            if !v.is_object() {
                return Err(Fehler::Antwort("Zeile ist kein Objekt".into()));
            }
            if !strom(Some(&v)) {
                return Ok(None);
            }
        }
        Ok(None)
    }
}

/// Prüft eine Vorlese-Anfrage und baut sie neu: nur `text`, `sprache`,
/// `stimme`, `tempo`. Fehler: (Status, Schlüssel, Einzelheit).
pub fn tts_anfrage(body: &[u8]) -> Result<Value, (u16, &'static str, String)> {
    let v: Value =
        serde_json::from_slice(body).map_err(|e| (400, "fehler-anfrage", e.to_string()))?;
    let text = v["text"]
        .as_str()
        .ok_or((400, "fehler-anfrage", "text fehlt".into()))?;
    let sprache = v["sprache"].as_str().filter(|s| code_ok(s)).ok_or((
        400,
        "fehler-anfrage",
        "sprache".into(),
    ))?;
    if text.trim().is_empty() {
        return Err((400, "fehler-anfrage", "text ist leer".into()));
    }
    if text.chars().count() > MAX_ZEICHEN {
        return Err((413, "fehler-zu-lang", String::new()));
    }
    let mut out = Map::new();
    out.insert("text".into(), json!(text));
    out.insert("sprache".into(), json!(sprache));
    match &v["stimme"] {
        Value::Null => {}
        Value::String(s)
            if (1..=100).contains(&s.len())
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) =>
        {
            out.insert("stimme".into(), json!(s));
        }
        _ => return Err((400, "fehler-anfrage", "stimme".into())),
    }
    match &v["tempo"] {
        Value::Null => {}
        t => match t.as_f64().filter(|t| (0.5..=2.0).contains(t)) {
            Some(t) => {
                out.insert("tempo".into(), json!(t));
            }
            None => return Err((400, "fehler-anfrage", "tempo 0,5 bis 2".into())),
        },
    }
    Ok(Value::Object(out))
}

/// Sprachcode wie `de`, `zh-Hans`.
fn code_ok(s: &str) -> bool {
    (2..=7).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-')
}

/// Prüft die Abfrage einer Erkennung und baut sie neu (`sprache`, `modell`).
pub fn stt_abfrage(query: &str) -> Result<String, &'static str> {
    let param = |k: &str| {
        query
            .split('&')
            .filter_map(|p| p.split_once('='))
            .find(|(a, _)| *a == k)
            .map(|(_, b)| b)
    };
    let mut teile = Vec::new();
    match param("sprache") {
        None | Some("") => {}
        Some(s) if s == "auto" || code_ok(s) => teile.push(format!("sprache={s}")),
        Some(_) => return Err("sprache"),
    }
    match param("modell") {
        None | Some("") => {}
        Some(m @ ("auto" | "klein" | "mittel" | "gross")) => teile.push(format!("modell={m}")),
        Some(_) => return Err("modell"),
    }
    Ok(teile.join("&"))
}

/// Inhaltstyp einer Aufnahme, wie ihn Funkloch Sprache annimmt.
pub fn audio_typ(typ: &str) -> Option<String> {
    let t = typ.trim().to_ascii_lowercase();
    let ok = (t.starts_with("audio/")
        || t.starts_with("video/")
        || t.starts_with("application/octet-stream"))
        && t.len() <= 100
        && t.bytes().all(|b| b.is_ascii_graphic() || b == b' ');
    ok.then_some(t)
}

/// Schreibt eine Antwort mit `Transfer-Encoding: chunked` direkt auf die
/// Verbindung (tiny_http würde sonst puffern) – jede Zeile sofort.
/// (Wie in Funkloch Sprache und Funkloch KI.)
pub struct Strom<W: Write> {
    w: W,
    kaputt: bool,
}

impl<W: Write> Strom<W> {
    /// Schickt Status und Kopfzeilen.
    pub fn start(mut w: W, koepfe: &[(&str, &str)]) -> Strom<W> {
        let mut kopf = String::from(
            "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson; charset=utf-8\r\nTransfer-Encoding: chunked\r\nCache-Control: no-store\r\nX-Accel-Buffering: no\r\n",
        );
        for (k, v) in koepfe {
            kopf.push_str(k);
            kopf.push_str(": ");
            kopf.push_str(v);
            kopf.push_str("\r\n");
        }
        kopf.push_str("\r\n");
        let kaputt = w
            .write_all(kopf.as_bytes())
            .and_then(|()| w.flush())
            .is_err();
        Strom { w, kaputt }
    }

    /// Schickt eine Zeile. `false`, wenn der Browser nicht mehr zuhört.
    pub fn send(&mut self, v: &Value) -> bool {
        if self.kaputt {
            return false;
        }
        let mut zeile = serde_json::to_vec(v).expect("JSON");
        zeile.push(b'\n');
        let r = write!(self.w, "{:x}\r\n", zeile.len())
            .and_then(|()| self.w.write_all(&zeile))
            .and_then(|()| self.w.write_all(b"\r\n"))
            .and_then(|()| self.w.flush());
        self.kaputt = r.is_err();
        !self.kaputt
    }

    /// Abschluss der Antwort.
    pub fn finish(mut self) {
        if !self.kaputt {
            let _ = self.w.write_all(b"0\r\n\r\n").and_then(|()| self.w.flush());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adressen() {
        assert_eq!(
            pruefe_url("http://127.0.0.1:5000/").unwrap(),
            "http://127.0.0.1:5000/"
        );
        assert_eq!(
            pruefe_url("http://127.0.0.1:5000").unwrap(),
            "http://127.0.0.1:5000/"
        );
        assert_eq!(
            pruefe_url("http://[::1]:5000/sprache").unwrap(),
            "http://[::1]:5000/sprache/"
        );
        assert_eq!(
            pruefe_url("http://localhost:7/").unwrap(),
            "http://localhost:7/"
        );
        for schlecht in [
            "https://127.0.0.1:5000/",
            "http://192.168.1.5:5000/",
            "http://10.0.0.1/",
            "http://example.org/",
            "http://127.0.0.1.example.org/",
            "http://user@127.0.0.1:5000/",
            "http://127.0.0.1:5000/?x=1",
            "http://127.0.0.1:5000/#x",
            "http://127.0.0.1:5000/../x",
            "http://127.0.0.1:0/",
            "http://127.0.0.1:99999/",
            "ftp://127.0.0.1/",
            "",
        ] {
            assert!(pruefe_url(schlecht).is_err(), "{schlecht}");
        }
    }

    #[test]
    fn vorlese_anfrage() {
        let v = tts_anfrage(br#"{"text":"Hallo","sprache":"de","tempo":1.2,"stimme":"de_DE-thorsten-medium","x":"weg"}"#).unwrap();
        assert_eq!(
            v,
            json!({"text":"Hallo","sprache":"de","tempo":1.2,"stimme":"de_DE-thorsten-medium"})
        );
        assert_eq!(tts_anfrage(b"kein json").unwrap_err().0, 400);
        assert_eq!(
            tts_anfrage(br#"{"text":" ","sprache":"de"}"#)
                .unwrap_err()
                .0,
            400
        );
        assert_eq!(
            tts_anfrage(br#"{"text":"x","sprache":"../x"}"#)
                .unwrap_err()
                .0,
            400
        );
        assert_eq!(
            tts_anfrage(br#"{"text":"x","sprache":"de","tempo":3}"#)
                .unwrap_err()
                .0,
            400
        );
        assert_eq!(
            tts_anfrage(br#"{"text":"x","sprache":"de","stimme":"a/b"}"#)
                .unwrap_err()
                .0,
            400
        );
        let lang = format!(
            r#"{{"text":"{}","sprache":"de"}}"#,
            "ä".repeat(MAX_ZEICHEN + 1)
        );
        assert_eq!(
            tts_anfrage(lang.as_bytes()).unwrap_err(),
            (413, "fehler-zu-lang", String::new())
        );
    }

    #[test]
    fn erkennungs_abfrage() {
        assert_eq!(stt_abfrage("sprache=de").unwrap(), "sprache=de");
        assert_eq!(
            stt_abfrage("sprache=zh-Hans&modell=klein&x=1").unwrap(),
            "sprache=zh-Hans&modell=klein"
        );
        assert_eq!(stt_abfrage("").unwrap(), "");
        assert!(stt_abfrage("sprache=de%26modell=gross").is_err());
        assert!(stt_abfrage("modell=riesig").is_err());
        assert_eq!(audio_typ("audio/wav").as_deref(), Some("audio/wav"));
        assert_eq!(audio_typ("Audio/MP4").as_deref(), Some("audio/mp4"));
        assert!(audio_typ("application/json").is_none());
        assert!(audio_typ("audio/wav\r\nX: y").is_none());
    }

    #[test]
    fn ohne_adresse() {
        let s = Sprache::new(None);
        assert!(!s.verbunden());
        assert_eq!(s.faehigkeiten(false).unwrap_err(), Fehler::NichtVerbunden);
        let v = json!({"text":"x","sprache":"de"});
        assert!(matches!(s.tts(&v), Err(Fehler::NichtVerbunden)));
    }

    #[test]
    fn nicht_erreichbar() {
        // Fester, praktisch nie belegter Port. Ein eben freigegebener zufälliger Port taugt
        // nicht: Windows vergibt ihn sofort neu (an die Attrappe eines gleichzeitig laufenden
        // Tests) und weist Verbindungen zu geschlossenen Ports nicht sofort ab.
        let s = Sprache::new(Some("http://127.0.0.1:1/".to_string()));
        assert!(s.faehigkeiten(false).is_err());
    }

    #[test]
    fn belegt() {
        let s = Sprache::new(Some("http://127.0.0.1:1/".into()));
        let plaetze: Vec<_> = (0..MAX_WEITER).map(|_| s.platz().unwrap()).collect();
        assert!(matches!(s.platz(), Err(Fehler::Belegt)));
        drop(plaetze);
        assert!(s.platz().is_ok());
    }
}
