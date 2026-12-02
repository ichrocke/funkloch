//! Der HTTP-Teil: Seite, Lizenzen, `/health`, `GET /api/faehigkeiten`,
//! `POST /api/tts` (Text → WAV) und `POST /api/stt` (Audio → Text, NDJSON).
//!
//! Sicherheit wie beim Übersetzer: strenge Host-Prüfung (DNS-Rebinding), strenge
//! CSP, und `POST` nur mit dem Kopf `X-Funkloch-Sprache: 1`, passendem
//! Inhaltstyp (JSON bzw. Audio) und gleicher Herkunft (`Origin` gegen `Host`
//! bzw. hinter der Freigabe `X-Forwarded-Host`). Fremde Webseiten können solche
//! Anfragen nicht ohne CORS-Vorabprüfung schicken, und die beantwortet dieses
//! Modul nie positiv.
//!
//! Nichts wird gespeichert: Audio und Text liegen nur im Speicher, eSpeak bekommt
//! den Text über stdin, `whisper-server` die WAV über Loopback (er liest sie im
//! Speicher). Gegen Überlastung: je Art eine Aufgabe zugleich und zwei
//! wartende ([`MAX_AUFTRAEGE`], sonst 503 mit `Retry-After`), höchstens
//! [`MAX_ZEICHEN`] Zeichen zum Vorlesen, [`MAX_AUDIO`] Bytes und
//! [`MAX_SEKUNDEN`] Sekunden Audio zum Erkennen; das große Modell nur vom
//! eigenen Rechner.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use funkloch_core::theme::{self, Palette, Theme};
use serde_json::{json, Value};

use crate::audio;
use crate::lautschrift::{self, Espeak};
use crate::pakete::{Pakete, Phoneme, Stimme, Stufe};
use crate::saetze;
use crate::speicher;
use crate::texte::{html, Texts};
use crate::vorlesen::{self, Synth};
use crate::whisper::{self, Whisper};

/// Content-Security-Policy: nur eigene Dateien, keine fremden Verbindungen.
/// Ton spielt die Seite aus `blob:`-Adressen (selbst erzeugt aus der Antwort).
pub const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; \
img-src 'self' data:; media-src blob:; connect-src 'self'; base-uri 'self'; form-action 'none'; \
frame-ancestors 'none'";

/// Sprachen der Projektentscheidung (Codes wie beim Übersetzer).
pub const SPRACHEN: &[&str] = &[
    "de", "en", "fr", "es", "it", "pl", "tr", "uk", "ru", "ar", "zh-Hans",
];
/// Sprachen ohne Vorlesen (mit Grund).
const OHNE_VORLESEN: &[(&str, &str)] = &[
    ("tr", "sp-tr-keine-stimme"),
    ("zh-Hans", "sp-zh-noch-nicht"),
];

/// Höchstens so viele Zeichen je Vorlese-Auftrag.
pub const MAX_ZEICHEN: usize = 5000;
/// Höchstgröße einer Audiodatei.
pub const MAX_AUDIO: u64 = 20 * 1024 * 1024;
/// Höchstlänge einer Aufnahme in Sekunden.
pub const MAX_SEKUNDEN: f64 = 600.0;
/// Je Art (Erkennen, Vorlesen) höchstens so viele Aufträge: einer rechnet, zwei warten.
pub const MAX_AUFTRAEGE: usize = 3;
/// Höchstgröße einer JSON-Anfrage (5000 Zeichen, auch als `\uXXXX`).
pub const MAX_BODY: u64 = 64 * 1024;
/// Tempo-Grenzen beim Vorlesen.
pub const TEMPO: (f64, f64) = (0.5, 2.0);
/// Eigener Kopf für `POST`.
pub const KOPF: &str = "X-Funkloch-Sprache";
/// Abstand der Lebenszeichen im NDJSON-Strom (die Freigabe wartet höchstens
/// 30 s auf den Antwortkopf und 120 s auf das nächste Byte).
const LEBENSZEICHEN: Duration = Duration::from_secs(5);
/// Unter diesem Effektivwert gilt eine Aufnahme als still (Whisper erfindet
/// bei Stille gern Text).
const STILLE_RMS: f32 = 0.002;

const INDEX_TEMPLATE: &str = include_str!("../web/index.html");
const LIZENZEN_TEMPLATE: &str = include_str!("../web/lizenzen.html");
const APP_JS: &str = include_str!("../web/app.js");
const APP_CSS: &str = include_str!("../web/app.css");
/// Eingebettete Schriften (SIL OFL 1.1) und ihre Lizenztexte: (Dateiname, Typ, Inhalt).
const FONTS: &[(&str, &str, &[u8])] = &[
    (
        "barlow-400.woff2",
        "font/woff2",
        include_bytes!("../assets/schriften/barlow-latin-400-normal.woff2"),
    ),
    (
        "barlow-500.woff2",
        "font/woff2",
        include_bytes!("../assets/schriften/barlow-latin-500-normal.woff2"),
    ),
    (
        "barlow-600.woff2",
        "font/woff2",
        include_bytes!("../assets/schriften/barlow-latin-600-normal.woff2"),
    ),
    (
        "barlow-condensed-600.woff2",
        "font/woff2",
        include_bytes!("../assets/schriften/barlow-condensed-latin-600-normal.woff2"),
    ),
    (
        "barlow-condensed-700.woff2",
        "font/woff2",
        include_bytes!("../assets/schriften/barlow-condensed-latin-700-normal.woff2"),
    ),
    (
        "jetbrains-mono-400.woff2",
        "font/woff2",
        include_bytes!("../assets/schriften/jetbrains-mono-latin-400-normal.woff2"),
    ),
    (
        "OFL-Barlow.txt",
        "text/plain; charset=utf-8",
        include_bytes!("../assets/schriften/OFL-Barlow.txt"),
    ),
    (
        "OFL-JetBrainsMono.txt",
        "text/plain; charset=utf-8",
        include_bytes!("../assets/schriften/OFL-JetBrainsMono.txt"),
    ),
];

/// Eine Antwort.
pub struct Reply {
    /// HTTP-Status.
    pub status: u16,
    /// Zusätzliche Kopfzeilen.
    pub headers: Vec<(&'static str, String)>,
    /// Inhalt.
    pub body: Cow<'static, [u8]>,
}

impl Reply {
    fn bytes(status: u16, mime: &str, body: impl Into<Cow<'static, [u8]>>) -> Self {
        Reply {
            status,
            headers: vec![("Content-Type", mime.to_string())],
            body: body.into(),
        }
    }

    fn text(status: u16, text: &str) -> Self {
        Self::bytes(
            status,
            "text/plain; charset=utf-8",
            format!("{text}\n").into_bytes(),
        )
    }

    fn json(status: u16, v: &Value) -> Self {
        Self::bytes(
            status,
            "application/json",
            serde_json::to_vec(v).expect("JSON"),
        )
        .header("Cache-Control", "no-store")
    }

    fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }
}

/// Was eine Anfrage ergibt.
pub enum Route<'a> {
    /// Eine fertige Antwort.
    Reply(Reply),
    /// Eine Erkennung, deren Antwort gestreamt wird.
    Stt(SttAuftrag<'a>),
}

/// Eine angenommene Erkennung (Platz ist schon belegt).
pub struct SttAuftrag<'a> {
    modell: PathBuf,
    stufe: Stufe,
    sprache: Option<String>,
    _platz: Platz<'a>,
}

/// Zugriff auf Anfrage-Kopfzeilen (Name ohne Beachtung der Groß-/Kleinschreibung).
pub trait Headers {
    /// Wert der Kopfzeile `name`.
    fn get(&self, name: &str) -> Option<String>;
}

impl<const N: usize> Headers for [(&str, &str); N] {
    fn get(&self, name: &str) -> Option<String> {
        self.iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.to_string())
    }
}

/// Normalisiert das Pfadpräfix: `/`, `/sprache` → `/sprache/`.
pub fn normalize_base(base: &str) -> Result<String, String> {
    let trimmed = base.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Ok("/".into());
    }
    let ok = trimmed.split('/').all(|seg| {
        !seg.is_empty()
            && seg != "."
            && seg != ".."
            && seg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~'))
    });
    if !ok {
        return Err(format!("--base-path: ungültiger Pfad: {base}"));
    }
    Ok(format!("/{trimmed}/"))
}

/// Einstellungen für [`App::new`].
pub struct Setup {
    /// Eingelesene Pakete.
    pub pakete: Pakete,
    /// Spracherkennung (noch nicht gestartet).
    pub whisper: Whisper,
    /// eSpeak NG (Pfad; ob es da ist, wird geprüft).
    pub espeak: Espeak,
    /// Synthesizer (None = nicht eingebaut).
    pub synth: Option<Box<dyn Synth>>,
    /// Lizenztexte der Fremdteile (`LIZENZEN.txt` neben dem Programm).
    pub lizenzen: Option<String>,
    /// `espeak/QUELLE.txt` und `espeak/COPYING`.
    pub espeak_lizenz: Option<(String, String)>,
    /// Port.
    pub port: u16,
    /// Im lokalen Netz?
    pub lan: bool,
    /// Pfadpräfix (normalisiert).
    pub base: String,
}

/// Belegter Auftragsplatz; gibt ihn beim Ende frei.
pub struct Platz<'a>(&'a AtomicUsize);

impl Drop for Platz<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl<'a> Platz<'a> {
    /// Belegt einen Platz, wenn noch einer frei ist.
    fn belegen(z: &'a AtomicUsize) -> Option<Platz<'a>> {
        let p = Platz(z);
        (z.fetch_add(1, Ordering::SeqCst) < MAX_AUFTRAEGE).then_some(p)
    }
}

/// Alles, was zum Beantworten nötig ist.
pub struct App {
    /// Port, auf dem der Server lauscht (für die Host-Prüfung).
    pub port: u16,
    /// Gebunden an eine Adresse außerhalb dieses Rechners?
    pub lan: bool,
    base: String,
    pakete: Pakete,
    espeak: Option<Espeak>,
    whisper: Mutex<Whisper>,
    whisper_da: bool,
    synth: Option<Mutex<Box<dyn Synth>>>,
    symbole: Mutex<HashMap<String, Arc<HashSet<char>>>>,
    stt_auftraege: AtomicUsize,
    tts_auftraege: AtomicUsize,
    strings: serde_json::Map<String, Value>,
    namen: HashMap<String, String>,
    index_html: String,
    lizenzen_html: String,
    espeak_copying: Option<String>,
    theme_css: String,
    favicon: String,
}

fn sperren<T: ?Sized>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whisper-Code einer Funkloch-Sprache (`zh-Hans` → `zh`).
pub fn whisper_code(sprache: &str) -> &str {
    sprache.split('-').next().unwrap_or(sprache)
}

/// Funkloch-Sprache zu einem Whisper-Code (`zh` → `zh-Hans`).
pub fn funkloch_code(whisper: &str) -> String {
    SPRACHEN
        .iter()
        .find(|s| whisper_code(s) == whisper)
        .map_or_else(|| whisper.to_string(), |s| s.to_string())
}

impl App {
    /// Baut die App und bereitet die festen Seiten vor.
    pub fn new(setup: Setup, texts: &Texts) -> Self {
        let theme = theme::builtin().clone();
        let strings = match texts.json() {
            Value::Object(m) => m,
            _ => serde_json::Map::new(),
        };
        let namen: HashMap<String, String> = SPRACHEN
            .iter()
            .map(|c| (c.to_string(), texts.tr(&format!("sprache-{c}"))))
            .collect();
        let espeak = Some(setup.espeak).filter(Espeak::vorhanden);
        let whisper_da = setup.whisper.vorhanden();
        let espeak_copying = setup.espeak_lizenz.as_ref().map(|(_, c)| c.clone());
        let mut app = App {
            port: setup.port,
            lan: setup.lan,
            base: setup.base,
            pakete: setup.pakete,
            espeak,
            whisper: Mutex::new(setup.whisper),
            whisper_da,
            synth: setup.synth.map(Mutex::new),
            symbole: Mutex::new(HashMap::new()),
            stt_auftraege: AtomicUsize::new(0),
            tts_auftraege: AtomicUsize::new(0),
            strings,
            namen,
            index_html: String::new(),
            lizenzen_html: String::new(),
            espeak_copying,
            theme_css: theme_css(&theme),
            favicon: favicon(&theme.light, &theme.dark),
        };
        let mut texte = texts.json();
        texte["_version"] = json!(crate::VERSION);
        texte["_debug"] = json!(cfg!(debug_assertions));
        texte["_faehigkeiten"] = app.faehigkeiten(false);
        let texte_json = serde_json::to_string(&texte)
            .expect("JSON")
            .replace('<', "\\u003c");
        app.index_html = fill(INDEX_TEMPLATE, texts, &app.base).replace("{{texte}}", &texte_json);
        app.lizenzen_html = app.lizenzen(
            texts,
            setup.lizenzen.as_deref(),
            setup.espeak_lizenz.as_ref().map(|(q, _)| q.as_str()),
        );
        app
    }

    /// Spracherkennung (für Leerlauf und Ende).
    pub fn whisper(&self) -> &Mutex<Whisper> {
        &self.whisper
    }

    /// Synthesizer (für den Leerlauf).
    pub fn synth(&self) -> Option<&Mutex<Box<dyn Synth>>> {
        self.synth.as_ref()
    }

    fn tr(&self, key: &str) -> String {
        self.strings
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or(key)
            .to_string()
    }

    fn tr_args(&self, key: &str, args: &[(&str, &str)]) -> String {
        let mut s = self.tr(key);
        for (k, v) in args {
            s = s.replace(&format!("{{${k}}}"), v);
        }
        s
    }

    fn name(&self, code: &str) -> String {
        self.namen
            .get(code)
            .cloned()
            .unwrap_or_else(|| code.to_string())
    }

    /// Was geht gerade? (`fern`: Anfrage kommt nicht vom eigenen Rechner.)
    pub fn faehigkeiten(&self, fern: bool) -> Value {
        let ram = speicher::ram();
        let standard = speicher::waehlen(&self.pakete.stt, None, fern, ram).map(|m| m.stufe);
        let modelle: Vec<Value> = self
            .pakete
            .stt
            .iter()
            .map(|m| {
                json!({
                    "stufe": m.stufe.name(),
                    "datei": m.name,
                    "mb": m.groesse / (1024 * 1024),
                    "nur_englisch": m.nur_englisch,
                    "passt": speicher::passt(m, ram),
                    "erlaubt": !(fern && m.stufe == Stufe::Gross),
                })
            })
            .collect();
        let sprachen_stt: Vec<Value> = SPRACHEN
            .iter()
            .map(|c| json!({ "code": c, "name": self.name(c) }))
            .collect();
        let mut sprachen_tts = Vec::new();
        for c in SPRACHEN {
            let stimmen: Vec<Value> = self
                .pakete
                .stimmen_fuer(c)
                .map(|s| {
                    let b = &s.beschreibung;
                    json!({
                        "stimme": b.stimme, "name": b.name, "lizenz": b.lizenz,
                        "nennung": b.nennung, "hinweis": b.hinweis,
                        "braucht_espeak": b.phoneme == Phoneme::Espeak,
                    })
                })
                .collect();
            let (status, grund) = match OHNE_VORLESEN.iter().find(|(s, _)| s == c) {
                Some((_, g)) if stimmen.is_empty() => ("nicht-verfuegbar", Some(*g)),
                _ if stimmen.is_empty() => ("fehlt", None),
                _ => ("bereit", None),
            };
            sprachen_tts.push(json!({
                "code": c, "name": self.name(c), "status": status,
                "grund": grund.map(|g| self.tr(g)), "stimmen": stimmen,
            }));
        }
        // Stimmen in weiteren Sprachen (nicht in der Liste oben)
        for s in &self.pakete.stimmen {
            let b = &s.beschreibung;
            if !SPRACHEN.contains(&b.sprache.as_str()) {
                sprachen_tts.push(json!({
                    "code": b.sprache, "name": self.name(&b.sprache), "status": "bereit",
                    "grund": null,
                    "stimmen": [{ "stimme": b.stimme, "name": b.name, "lizenz": b.lizenz,
                                  "nennung": b.nennung, "hinweis": b.hinweis,
                                  "braucht_espeak": b.phoneme == Phoneme::Espeak }],
                }));
            }
        }
        json!({
            "version": crate::VERSION,
            "spracheingabe": {
                "bereit": self.whisper_da && !self.pakete.stt.is_empty(),
                "programm": self.whisper_da,
                "modelle": modelle,
                "standard": standard.map(Stufe::name),
                "sprachen": sprachen_stt,
                "max_mb": MAX_AUDIO / (1024 * 1024),
                "max_sekunden": MAX_SEKUNDEN as u64,
                "formate": ["wav", "mp3", "m4a/aac", "flac", "ogg-vorbis"],
            },
            "vorlesen": {
                "eingebaut": self.synth.is_some(),
                "espeak": self.espeak.is_some(),
                "sprachen": sprachen_tts,
                "max_zeichen": MAX_ZEICHEN,
                "tempo": [TEMPO.0, TEMPO.1],
            },
            "fern": fern,
            "unbrauchbar": self.pakete.unbrauchbar.iter()
                .map(|(d, g)| json!({ "datei": d, "grund": g })).collect::<Vec<_>>(),
        })
    }

    /// Ist der Host-Kopf erlaubt? Schutz vor DNS-Rebinding.
    pub fn host_allowed(&self, host: Option<&str>) -> bool {
        let Some(host) = host else {
            return false;
        };
        let host = host.trim();
        let (name, port) = if let Some(rest) = host.strip_prefix('[') {
            let Some((addr, after)) = rest.split_once(']') else {
                return false;
            };
            (addr, after.strip_prefix(':'))
        } else {
            match host.rsplit_once(':') {
                Some((n, p)) => (n, Some(p)),
                None => (host, None),
            }
        };
        let port_ok = match port {
            Some(p) => p.parse::<u16>() == Ok(self.port),
            None => self.port == 80,
        };
        if !port_ok {
            return false;
        }
        if name.eq_ignore_ascii_case("localhost") {
            return true;
        }
        match name.parse::<IpAddr>() {
            Ok(ip) => ip.is_loopback() || self.lan,
            Err(_) => false,
        }
    }

    /// Prüft eine `POST`-Anfrage: eigener Kopf, Inhaltstyp, gleiche Herkunft.
    fn post_allowed(&self, headers: &dyn Headers, audio: bool) -> bool {
        if headers.get(KOPF).as_deref() != Some("1") {
            return false;
        }
        let typ = headers
            .get("Content-Type")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        let typ_ok = if audio {
            typ.starts_with("audio/")
                || typ.starts_with("video/")
                || typ.starts_with("application/octet-stream")
        } else {
            typ.starts_with("application/json")
        };
        if !typ_ok {
            return false;
        }
        if let Some(origin) = headers.get("Origin") {
            let origin = origin.trim();
            let passt = |schema: &str, h: &str| {
                let h = h.trim();
                !h.is_empty() && origin.eq_ignore_ascii_case(&format!("{schema}://{h}"))
            };
            let host = headers.get("Host").unwrap_or_default();
            let mut ok = passt("http", &host);
            // Hinter „Funkloch Freigabe“ ist `Host` die Loopback-Adresse; der Browser
            // kennt nur die Adresse der Freigabe. Die setzt sie als `X-Forwarded-Host`
            // (und verwirft solche Köpfe vom Browser). Nur gelten lassen, solange das
            // Modul auf Loopback bleibt (`lan` aus): dann kommt der Kopf nur von ihr.
            if !ok && !self.lan {
                if let Some(weiter) = headers.get("X-Forwarded-Host") {
                    let weiter = weiter.split(',').next().unwrap_or("").to_string();
                    let schema = match headers.get("X-Forwarded-Proto") {
                        Some(p) if p.trim().eq_ignore_ascii_case("https") => "https",
                        _ => "http",
                    };
                    ok = passt(schema, &weiter);
                }
            }
            if !ok {
                return false;
            }
        }
        if let Some(site) = headers.get("Sec-Fetch-Site") {
            if site != "same-origin" && site != "none" {
                return false;
            }
        }
        true
    }

    /// Pfad ohne Präfix und Abfrage.
    fn pfad(&self, url: &str) -> (String, String) {
        let (path, query) = url.split_once('?').unwrap_or((url, ""));
        let mut path = path.to_string();
        if self.base != "/" {
            if let Some(rest) = path.strip_prefix(self.base.as_str()) {
                path = format!("/{rest}");
            } else if path == self.base.trim_end_matches('/') {
                path = "/".into();
            }
        }
        (path, query.to_string())
    }

    /// Geht die Anfrage an `/api/stt`? (Dann darf der Körper groß sein.)
    pub fn ist_stt(&self, url: &str) -> bool {
        self.pfad(url).0 == "/api/stt"
    }

    /// Beantwortet eine Anfrage. `fern`: kommt nicht vom eigenen Rechner
    /// (über die Freigabe oder aus dem Netz).
    pub fn route(
        &self,
        method: &str,
        url: &str,
        headers: &dyn Headers,
        body: &[u8],
        fern: bool,
    ) -> Route<'_> {
        if !self.host_allowed(headers.get("Host").as_deref()) {
            return Route::Reply(Reply::text(403, &self.tr("fehler-host")));
        }
        let (path, query) = self.pfad(url);
        if method == "POST" {
            let audio = path == "/api/stt";
            if !self.post_allowed(headers, audio) {
                return Route::Reply(Reply::text(403, "Anfrage abgelehnt"));
            }
            return match path.as_str() {
                "/api/stt" => self.stt_annehmen(&query, body, fern),
                "/api/tts" => Route::Reply(self.tts(body)),
                _ => Route::Reply(Reply::text(404, &self.tr("fehler-nicht-gefunden"))),
            };
        }
        if method != "GET" && method != "HEAD" {
            return Route::Reply(
                Reply::text(405, "Nur GET, HEAD und POST").header("Allow", "GET, HEAD, POST"),
            );
        }
        let html_reply =
            |s: &str| Reply::bytes(200, "text/html; charset=utf-8", s.as_bytes().to_vec());
        Route::Reply(match path.as_str() {
            "/" | "/index.html" => html_reply(&self.index_html),
            "/lizenzen" => html_reply(&self.lizenzen_html),
            "/lizenzen/espeak-copying.txt" => match &self.espeak_copying {
                Some(t) => Reply::bytes(200, "text/plain; charset=utf-8", t.as_bytes().to_vec()),
                None => Reply::text(404, &self.tr("fehler-nicht-gefunden")),
            },
            "/health" => {
                let (laeuft, starts, pid) = match self.whisper.try_lock() {
                    Ok(mut w) => (Some(w.modell().is_some()), w.starts, w.pid()),
                    Err(_) => (None, 0, None),
                };
                let stimme = self
                    .synth
                    .as_ref()
                    .and_then(|s| s.try_lock().ok().map(|s| s.geladen()));
                Reply::json(
                    200,
                    &json!({
                        "status": "ok",
                        "version": crate::VERSION,
                        "modelle": self.pakete.stt.len(),
                        "stimmen": self.pakete.stimmen.len(),
                        "whisper": { "laeuft": laeuft, "starts": starts, "pid": pid },
                        "stimme_geladen": stimme,
                    }),
                )
            }
            "/api/faehigkeiten" => Reply::json(200, &self.faehigkeiten(fern)),
            "/theme.css" => Reply::bytes(
                200,
                "text/css; charset=utf-8",
                self.theme_css.clone().into_bytes(),
            ),
            "/favicon.svg" | "/favicon.ico" => {
                Reply::bytes(200, "image/svg+xml", self.favicon.clone().into_bytes())
            }
            "/static/app.js" => {
                Reply::bytes(200, "text/javascript; charset=utf-8", APP_JS.as_bytes())
            }
            "/static/ton.js" => Reply::bytes(
                200,
                "text/javascript; charset=utf-8",
                funkloch_core::web::TON_JS.as_bytes(),
            ),
            "/static/app.css" => Reply::bytes(200, "text/css; charset=utf-8", APP_CSS.as_bytes()),
            p => match p
                .strip_prefix("/static/schriften/")
                .and_then(|name| FONTS.iter().find(|(n, _, _)| *n == name))
            {
                Some((_, typ, data)) => Reply::bytes(200, typ, *data),
                None => Reply::text(404, &self.tr("fehler-nicht-gefunden")),
            },
        })
    }

    /// Ergänzt die Sicherheitskopfzeilen.
    pub fn finish(reply: Reply) -> Reply {
        let mut r = reply;
        for (k, v) in SICHERHEIT {
            r = r.header(k, *v);
        }
        if !r.headers.iter().any(|(k, _)| *k == "Cache-Control") {
            r.headers.push(("Cache-Control", "no-cache".into()));
        }
        r
    }

    fn fehler(&self, status: u16, key: &str, detail: &str) -> Reply {
        Reply::json(
            status,
            &json!({ "fehler": self.tr(key), "schluessel": key, "detail": detail }),
        )
    }

    fn belegt(&self) -> Reply {
        self.fehler(503, "fehler-belegt", "")
            .header("Retry-After", "3")
    }

    // -----------------------------------------------------------------------
    // Vorlesen

    /// Token-Symbole einer Stimme (einmal gelesen).
    fn symbole(&self, s: &Stimme) -> Result<Arc<HashSet<char>>, String> {
        let mut m = sperren(&self.symbole);
        if let Some(x) = m.get(&s.beschreibung.stimme) {
            return Ok(Arc::clone(x));
        }
        let text = std::fs::read_to_string(&s.tokens).map_err(|e| e.to_string())?;
        let sym = Arc::new(lautschrift::token_symbole(&text));
        m.insert(s.beschreibung.stimme.clone(), Arc::clone(&sym));
        Ok(sym)
    }

    /// `POST /api/tts` `{"text":"…","sprache":"de","stimme"?:"…","tempo"?:1.0}` → WAV.
    fn tts(&self, body: &[u8]) -> Reply {
        let start = Instant::now();
        let v: Value = match serde_json::from_slice(body) {
            Ok(v) => v,
            Err(e) => return self.fehler(400, "fehler-anfrage", &e.to_string()),
        };
        let (Some(text), Some(sprache)) = (v["text"].as_str(), v["sprache"].as_str()) else {
            return self.fehler(400, "fehler-anfrage", "text und sprache nötig");
        };
        if text.trim().is_empty() {
            return self.fehler(400, "fehler-anfrage", "text ist leer");
        }
        if text.chars().count() > MAX_ZEICHEN {
            let max = MAX_ZEICHEN.to_string();
            return Reply::json(
                413,
                &json!({
                    "fehler": self.tr_args("fehler-zu-lang", &[("max", max.as_str())]),
                    "schluessel": "fehler-zu-lang",
                }),
            );
        }
        let tempo = match &v["tempo"] {
            Value::Null => 1.0,
            t => match t.as_f64().filter(|t| (TEMPO.0..=TEMPO.1).contains(t)) {
                Some(t) => t,
                None => return self.fehler(400, "fehler-anfrage", "tempo 0,5 bis 2"),
            },
        };
        let stimme = match v["stimme"].as_str() {
            Some(name) => self
                .pakete
                .stimme(name)
                .filter(|s| s.beschreibung.sprache == sprache),
            None => self.pakete.stimmen_fuer(sprache).next(),
        };
        let Some(stimme) = stimme else {
            if let Some((_, grund)) = OHNE_VORLESEN.iter().find(|(s, _)| *s == sprache) {
                return self.fehler(409, grund, sprache);
            }
            return self.fehler(409, "fehler-keine-stimme", sprache);
        };
        let Some(synth) = &self.synth else {
            return self.fehler(501, "fehler-nicht-eingebaut", "");
        };
        let b = &stimme.beschreibung;
        if b.phoneme == Phoneme::Espeak && self.espeak.is_none() {
            return self.fehler(500, "fehler-espeak-fehlt", "");
        }
        let Some(_platz) = Platz::belegen(&self.tts_auftraege) else {
            return self.belegt();
        };
        let symbole = match self.symbole(stimme) {
            Ok(s) => s,
            Err(e) => return self.fehler(500, "fehler-vorlesen", &e),
        };
        let mut synth = sperren(synth);
        let saetze = saetze::zerlege(text);
        let cps = match lautschrift::saetze_umwandeln(&saetze, b, &symbole, self.espeak.as_ref()) {
            Ok(c) => c,
            Err(lautschrift::Fehler::Zeitlimit) => {
                return self.fehler(504, "fehler-espeak", "Zeitlimit")
            }
            Err(lautschrift::Fehler::Start(d) | lautschrift::Fehler::Absturz(d)) => {
                eprintln!("funkloch-sprache: eSpeak NG: {d}");
                return self.fehler(500, "fehler-espeak", &d);
            }
        };
        if cps.is_empty() {
            return self.fehler(422, "fehler-nichts-zu-lesen", "");
        }
        let rechnen = Instant::now();
        let (werte, rate) = match synth.erzeuge(stimme, &cps, tempo as f32) {
            Ok(x) => x,
            Err(e) => {
                eprintln!("funkloch-sprache: Vorlesen: {e}");
                return self.fehler(500, "fehler-vorlesen", &e);
            }
        };
        drop(synth);
        let dauer_ms = werte.len() as u64 * 1000 / u64::from(rate.max(1));
        Reply::bytes(200, "audio/wav", audio::wav16(&werte, rate))
            .header("Cache-Control", "no-store")
            .header("X-Funkloch-Saetze", cps.len().to_string())
            .header("X-Funkloch-Dauer-Ms", dauer_ms.to_string())
            .header(
                "X-Funkloch-Rechenzeit-Ms",
                rechnen.elapsed().as_millis().to_string(),
            )
            .header(
                "X-Funkloch-Gesamt-Ms",
                start.elapsed().as_millis().to_string(),
            )
            .header("X-Funkloch-Stimme", b.stimme.clone())
    }

    // -----------------------------------------------------------------------
    // Spracheingabe

    /// Prüft eine Erkennung (`?sprache=de|auto&modell=klein|mittel|gross`) und
    /// belegt einen Platz; die Arbeit macht [`App::stt`].
    fn stt_annehmen(&self, query: &str, body: &[u8], fern: bool) -> Route<'_> {
        let r = |x| Route::Reply(x);
        let param = |k: &str| {
            query
                .split('&')
                .filter_map(|p| p.split_once('='))
                .find(|(a, _)| *a == k)
                .map(|(_, b)| b.to_string())
        };
        let sprache = match param("sprache").as_deref() {
            None | Some("") | Some("auto") => None,
            Some(s)
                if (2..=7).contains(&s.len())
                    && s.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-') =>
            {
                Some(whisper_code(s).to_ascii_lowercase())
            }
            Some(_) => return r(self.fehler(400, "fehler-anfrage", "sprache")),
        };
        let wunsch = match param("modell").as_deref() {
            None | Some("") | Some("auto") => None,
            Some(s) => match Stufe::aus_name(s) {
                Some(st) => Some(st),
                None => return r(self.fehler(400, "fehler-anfrage", "modell")),
            },
        };
        if body.is_empty() {
            return r(self.fehler(400, "fehler-audio-leer", ""));
        }
        if body.len() as u64 > MAX_AUDIO {
            return r(self.zu_gross());
        }
        if self.pakete.stt.is_empty() {
            return r(self.fehler(409, "fehler-kein-modell", ""));
        }
        if fern && wunsch == Some(Stufe::Gross) {
            return r(self.fehler(403, "fehler-gross-nur-hier", ""));
        }
        let Some(modell) = speicher::waehlen(&self.pakete.stt, wunsch, fern, speicher::ram())
        else {
            return r(self.fehler(409, "fehler-modell-fehlt", wunsch.map_or("", Stufe::name)));
        };
        if !self.whisper_da {
            return r(self.fehler(500, "fehler-whisper-fehlt", ""));
        }
        let Some(platz) = Platz::belegen(&self.stt_auftraege) else {
            return r(self.belegt());
        };
        Route::Stt(SttAuftrag {
            modell: modell.datei.clone(),
            stufe: modell.stufe,
            sprache,
            _platz: platz,
        })
    }

    fn zu_gross(&self) -> Reply {
        let max = (MAX_AUDIO / (1024 * 1024)).to_string();
        Reply::json(
            413,
            &json!({
                "fehler": self.tr_args("fehler-audio-gross", &[("max", max.as_str())]),
                "schluessel": "fehler-audio-gross",
            }),
        )
    }

    /// Erkennt Sprache und streamt Status und Ergebnis als NDJSON auf `w`.
    /// Ereignisse: `{"art":"status","status":"umwandeln|wartet|erkennt"}` (auch
    /// als Lebenszeichen alle 5 s), am Ende `{"art":"ergebnis","text":…}` oder
    /// `{"art":"fehler","schluessel":…,"text":…}`.
    pub fn stt(&self, auftrag: SttAuftrag<'_>, body: Vec<u8>, w: impl Write) {
        let mut s = Stream::start(w, SICHERHEIT);
        let start = Instant::now();
        let namen = ["umwandeln", "wartet", "erkennt"];
        let (tx, rx) = std::sync::mpsc::channel();
        let ergebnis = std::thread::scope(|scope| {
            let auftrag = &auftrag;
            let body = &body;
            scope.spawn(move || {
                let melden = |z: usize| {
                    let _ = tx.send(Nachricht::Status(z));
                };
                let e = self.stt_rechnen(auftrag, body, &melden);
                let _ = tx.send(Nachricht::Fertig(e));
            });
            let mut z = 0;
            s.send(&json!({ "art": "status", "status": namen[z] }));
            loop {
                match rx.recv_timeout(LEBENSZEICHEN) {
                    Ok(Nachricht::Status(neu)) => {
                        z = neu.min(2);
                        s.send(&json!({ "art": "status", "status": namen[z] }));
                    }
                    Ok(Nachricht::Fertig(e)) => break e,
                    // Lebenszeichen, damit die Freigabe die Verbindung offen hält
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        s.send(&json!({ "art": "status", "status": namen[z] }));
                    }
                    Err(_) => break Err(("fehler-intern", String::new())),
                }
            }
        });
        match ergebnis {
            Ok((text, sprache, sekunden, stille)) => {
                s.send(&json!({
                    "art": "ergebnis",
                    "text": text,
                    "sprache": sprache.map(|x| funkloch_code(&x)),
                    "sekunden": (sekunden * 10.0).round() / 10.0,
                    "ms": start.elapsed().as_millis() as u64,
                    "modell": auftrag.stufe.name(),
                    "stille": stille,
                }));
            }
            Err((key, detail)) => {
                let text = if key == "fehler-audio-lang" {
                    let max = (MAX_SEKUNDEN as u64 / 60).to_string();
                    self.tr_args(key, &[("min", max.as_str())])
                } else {
                    self.tr(key)
                };
                s.send(
                    &json!({ "art": "fehler", "schluessel": key, "text": text, "detail": detail }),
                );
            }
        }
        s.finish();
    }

    /// Die eigentliche Arbeit: lesen, umrechnen, erkennen; `melden` bekommt
    /// den Zustand (1 = wartet auf die Erkennung, 2 = erkennt).
    fn stt_rechnen(&self, a: &SttAuftrag<'_>, body: &[u8], melden: &dyn Fn(usize)) -> SttErgebnis {
        let ton = audio::lesen(body, MAX_SEKUNDEN).map_err(|e| match e {
            audio::Fehler::Opus => ("fehler-audio-opus", String::new()),
            audio::Fehler::ZuLang => ("fehler-audio-lang", String::new()),
            audio::Fehler::Leer => ("fehler-audio-leer", String::new()),
            audio::Fehler::Format(d) => ("fehler-audio-format", d),
        })?;
        let sekunden = ton.sekunden();
        if ton.rms() < STILLE_RMS {
            return Ok((String::new(), a.sprache.clone(), sekunden, true));
        }
        let werte = audio::umrechnen(&ton, audio::RATE_STT);
        drop(ton);
        let wav = audio::wav16(&werte, audio::RATE_STT);
        drop(werte);
        melden(1);
        let mut w = sperren(&self.whisper);
        melden(2);
        let t = Instant::now();
        let r = w.erkenne(&a.modell, &wav, a.sprache.as_deref());
        drop(w);
        match r {
            Ok(e) => {
                eprintln!(
                    "funkloch-sprache: {sekunden:.1} s Audio erkannt in {} ms ({})",
                    t.elapsed().as_millis(),
                    a.stufe.name()
                );
                Ok((e.text, e.sprache, sekunden, false))
            }
            Err(whisper::Fehler::ProgrammFehlt(d)) => Err(("fehler-whisper-fehlt", d)),
            Err(whisper::Fehler::Start(d)) => Err(("fehler-start", d)),
            Err(whisper::Fehler::Laden(d)) => Err(("fehler-laden", d)),
            Err(whisper::Fehler::Absturz(d)) => Err(("fehler-absturz", d)),
            Err(whisper::Fehler::Zeitlimit) => Err(("fehler-zeitlimit", String::new())),
            Err(whisper::Fehler::Antwort(d)) => Err(("fehler-whisper", d)),
        }
    }

    // -----------------------------------------------------------------------
    // Lizenzseite

    fn lizenzen(&self, texts: &Texts, fremd: Option<&str>, espeak_quelle: Option<&str>) -> String {
        let mut pakete = String::new();
        if self.pakete.stt.is_empty() && self.pakete.stimmen.is_empty() {
            pakete.push_str(&format!(
                "<p>{}</p>",
                html(&texts.tr("lizenzen-keine-pakete"))
            ));
        } else {
            pakete.push_str("<ul class=\"liste\">");
            for m in &self.pakete.stt {
                pakete.push_str(&format!(
                    "<li><strong>{}</strong> <span class=\"wert neben\">{}</span><br><span class=\"neben\">{}</span></li>",
                    html(&texts.tr(&format!("sp-stufe-{}", m.stufe.name()))),
                    html(&m.name),
                    html(&texts.tr("lizenzen-whisper-modell")),
                ));
            }
            for s in &self.pakete.stimmen {
                let b = &s.beschreibung;
                pakete.push_str(&format!(
                    "<li><strong>{} ({})</strong> <span class=\"wert neben\">{} · {}</span><br>{}<details><summary>MODEL_CARD</summary><pre class=\"volltext\">{}</pre></details></li>",
                    html(&b.name),
                    html(&self.name(&b.sprache)),
                    html(&b.stimme),
                    html(&b.lizenz),
                    html(&b.nennung),
                    html(&s.model_card),
                ));
            }
            pakete.push_str("</ul>");
        }
        let programm = format!(
            "<p><strong>Funkloch Sprache</strong> <span class=\"wert\">{}</span> · MIT OR Apache-2.0{}</p>",
            html(crate::VERSION),
            if vorlesen::EINGEBAUT {
                html(&texts.tr("lizenzen-mit-sherpa"))
            } else {
                String::new()
            }
        );
        let espeak = match espeak_quelle {
            Some(q) => format!(
                "<p>{}</p><pre class=\"volltext\">{}</pre><p><a href=\"lizenzen/espeak-copying.txt\">COPYING (GPL-3.0)</a></p>",
                html(&texts.tr("lizenzen-espeak-text")),
                html(q)
            ),
            None => format!("<p class=\"neben\">{}</p>", html(&texts.tr("lizenzen-espeak-fehlt"))),
        };
        let volltexte = match fremd {
            Some(t) => format!("<pre class=\"volltext\">{}</pre>", html(t)),
            None => format!(
                "<p class=\"neben\">{}</p>",
                html(&texts.tr("lizenzen-fremd-fehlt"))
            ),
        };
        fill(LIZENZEN_TEMPLATE, texts, &self.base)
            .replace("<!--pakete-->", &pakete)
            .replace("<!--programm-->", &programm)
            .replace("<!--espeak-->", &espeak)
            .replace("<!--volltexte-->", &volltexte)
    }
}

/// Ergebnis einer Erkennung: (Text, Sprache, Sekunden, still?) oder
/// (Schlüssel der Meldung, Einzelheit).
type SttErgebnis = Result<(String, Option<String>, f64, bool), (&'static str, String)>;

/// Nachricht vom rechnenden Thread an den Strom.
enum Nachricht {
    Status(usize),
    Fertig(SttErgebnis),
}

/// Sicherheitskopfzeilen jeder Antwort.
const SICHERHEIT: &[(&str, &str)] = &[
    ("Content-Security-Policy", CSP),
    ("X-Content-Type-Options", "nosniff"),
    ("Referrer-Policy", "no-referrer"),
    ("X-Frame-Options", "DENY"),
    ("Cross-Origin-Resource-Policy", "same-origin"),
];

fn fill(template: &str, texts: &Texts, base: &str) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let key = &after[..end];
        match key {
            "base" => out.push_str(&html(base)),
            "lang" => out.push_str(texts.lang()),
            "texte" => out.push_str("{{texte}}"),
            k => out.push_str(&html(&texts.tr(k))),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

/// CSS-Variablen aus dem Design plus erzwungene Modi über `data-schema`
/// (nur in Debug-Builds über `?schema=hell|dunkel` benutzt, für Bildschirmfotos).
pub fn theme_css(t: &Theme) -> String {
    let mut css = theme::css(t);
    for (attr, p, scheme) in [("hell", &t.light, "light"), ("dunkel", &t.dark, "dark")] {
        css.push_str(&format!(
            ":root[data-schema={attr}]{{color-scheme:{scheme};\n"
        ));
        for (name, c) in [
            ("bg", p.bg),
            ("surface", p.surface),
            ("text", p.text),
            ("muted", p.muted),
            ("line", p.line),
            ("accent", p.accent),
            ("on-accent", p.on_accent),
            ("accent-fill", p.fill()),
            ("on-accent-fill", p.on_fill()),
            ("warn", p.warn),
        ] {
            css.push_str(&format!("--{name}:{c};\n"));
        }
        css.push_str("}\n");
    }
    css
}

/// Symbol (wie das Funkloch-Logo) in den Farben des Designs.
fn favicon(l: &Palette, d: &Palette) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 64\"><style>.b{{fill:{lb}}}.s{{stroke:{la}}}.f{{fill:{la}}}.h{{stroke:{lb}}}.k{{stroke:{lt}}}@media (prefers-color-scheme:dark){{.b{{fill:{db}}}.s{{stroke:{da}}}.f{{fill:{da}}}.h{{stroke:{db}}}.k{{stroke:{dt}}}}}</style><rect class=\"b\" width=\"64\" height=\"64\" rx=\"4\"/><g fill=\"none\" stroke-width=\"4\" stroke-linecap=\"round\"><path class=\"s\" d=\"M12 28a28 28 0 0 1 40 0\"/><path class=\"s\" d=\"M20 37a16 16 0 0 1 24 0\"/></g><circle class=\"f\" cx=\"32\" cy=\"46\" r=\"3\"/><path class=\"h\" d=\"M10 56L54 8\" stroke-width=\"10\" stroke-linecap=\"round\"/><path class=\"k\" d=\"M10 56L54 8\" stroke-width=\"4\" stroke-linecap=\"round\"/></svg>",
        lb = l.bg,
        la = l.accent,
        lt = l.text,
        db = d.bg,
        da = d.accent,
        dt = d.text
    )
}

/// Schreibt eine Antwort mit `Transfer-Encoding: chunked` direkt auf die
/// Verbindung (tiny_http würde sonst puffern) – jede Zeile sofort.
/// (Wie in Funkloch KI, `crates/funkloch-ki/src/chat.rs`.)
pub struct Stream<W: Write> {
    w: W,
    broken: bool,
}

impl<W: Write> Stream<W> {
    /// Schickt Status und Kopfzeilen.
    pub fn start(mut w: W, headers: &[(&str, &str)]) -> Stream<W> {
        let mut head = String::from(
            "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson; charset=utf-8\r\nTransfer-Encoding: chunked\r\nCache-Control: no-store\r\nX-Accel-Buffering: no\r\n",
        );
        for (k, v) in headers {
            head.push_str(k);
            head.push_str(": ");
            head.push_str(v);
            head.push_str("\r\n");
        }
        head.push_str("\r\n");
        let broken = w
            .write_all(head.as_bytes())
            .and_then(|()| w.flush())
            .is_err();
        Stream { w, broken }
    }

    /// Schickt ein Ereignis. `false`, wenn der Browser nicht mehr zuhört.
    pub fn send(&mut self, v: &Value) -> bool {
        if self.broken {
            return false;
        }
        let mut line = serde_json::to_vec(v).expect("JSON");
        line.push(b'\n');
        let r = write!(self.w, "{:x}\r\n", line.len())
            .and_then(|()| self.w.write_all(&line))
            .and_then(|()| self.w.write_all(b"\r\n"))
            .and_then(|()| self.w.flush());
        self.broken = r.is_err();
        !self.broken
    }

    /// Abschluss der Antwort.
    pub fn finish(mut self) {
        if !self.broken {
            let _ = self.w.write_all(b"0\r\n\r\n").and_then(|()| self.w.flush());
        }
    }
}

// ---------------------------------------------------------------------------
// Anbindung an tiny_http

struct TinyHeaders<'a>(&'a [tiny_http::Header]);

impl Headers for TinyHeaders<'_> {
    fn get(&self, name: &str) -> Option<String> {
        self.0
            .iter()
            .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
            .map(|h| h.value.as_str().to_string())
    }
}

fn antworten(req: tiny_http::Request, reply: Reply, head: bool) {
    let reply = App::finish(reply);
    let status = tiny_http::StatusCode(reply.status);
    let len = reply.body.len();
    let headers: Vec<tiny_http::Header> = reply
        .headers
        .iter()
        .filter_map(|(k, v)| tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()).ok())
        .collect();
    let body: &[u8] = if head { &[] } else { &reply.body };
    let resp = tiny_http::Response::new(status, headers, body, Some(len), None)
        .with_chunked_threshold(usize::MAX);
    if let Err(e) = req.respond(resp) {
        if e.kind() != std::io::ErrorKind::BrokenPipe
            && e.kind() != std::io::ErrorKind::ConnectionReset
        {
            eprintln!("funkloch-sprache: Antwort fehlgeschlagen: {e}");
        }
    }
}

/// Beantwortet Anfragen, bis der Server beendet wird (`unblock`).
pub fn serve(server: &tiny_http::Server, app: &App) {
    while let Ok(mut req) = server.recv() {
        let method = req.method().as_str().to_ascii_uppercase();
        let url = req.url().to_string();
        let headers = TinyHeaders(req.headers());
        // Über die Freigabe (X-Forwarded-Host) oder aus dem Netz?
        let fern = headers.get("X-Forwarded-Host").is_some()
            || req.remote_addr().is_none_or(|a| !a.ip().is_loopback());
        let mut body = Vec::new();
        if method == "POST" {
            let grenze = if app.ist_stt(&url) {
                MAX_AUDIO
            } else {
                MAX_BODY
            };
            let angekuendigt = req.body_length().map(|n| n as u64);
            if angekuendigt.is_some_and(|n| n > grenze) {
                let r = if grenze == MAX_AUDIO {
                    app.zu_gross()
                } else {
                    Reply::text(413, "Anfrage zu groß")
                };
                antworten(req, r, false);
                continue;
            }
            match req.as_reader().take(grenze + 1).read_to_end(&mut body) {
                Ok(_) if body.len() as u64 > grenze => {
                    let r = if grenze == MAX_AUDIO {
                        app.zu_gross()
                    } else {
                        Reply::text(413, "Anfrage zu groß")
                    };
                    antworten(req, r, false);
                    continue;
                }
                Ok(_) => {}
                Err(_) => {
                    // abgebrochene Übertragung (z. B. fehlender Schluss-Chunk)
                    antworten(req, Reply::text(400, "Anfrage unvollständig"), false);
                    continue;
                }
            }
        }
        let route = app.route(&method, &url, &TinyHeaders(req.headers()), &body, fern);
        match route {
            Route::Stt(auftrag) => {
                let w = req.into_writer();
                app.stt(auftrag, body, w);
            }
            Route::Reply(reply) => antworten(req, reply, method == "HEAD"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::whisper::Einstellungen;

    fn app_mit(lan: bool, pakete: Pakete, synth: bool) -> App {
        let (texts, _) = Texts::load("de");
        App::new(
            Setup {
                pakete,
                whisper: Whisper::new(Einstellungen {
                    programm: "/gibt/es/nicht".into(),
                    threads: 1,
                    zeitlimit: Duration::from_secs(5),
                    leerlauf: Duration::from_secs(5),
                }),
                espeak: Espeak::neu("/gibt/es/nicht/espeak-ng".into()),
                synth: vorlesen::neu(synth, 1),
                lizenzen: None,
                espeak_lizenz: None,
                port: 4321,
                lan,
                base: "/sprache/".into(),
            },
            &texts,
        )
    }

    fn app(lan: bool) -> App {
        app_mit(lan, Pakete::default(), false)
    }

    fn reply(r: Route<'_>) -> Reply {
        match r {
            Route::Reply(r) => r,
            Route::Stt(_) => panic!("erwartet Antwort"),
        }
    }

    #[test]
    fn host_und_herkunft() {
        let a = app(false);
        assert!(a.host_allowed(Some("127.0.0.1:4321")));
        assert!(a.host_allowed(Some("localhost:4321")));
        assert!(a.host_allowed(Some("[::1]:4321")));
        assert!(!a.host_allowed(Some("127.0.0.1:4322")));
        assert!(!a.host_allowed(Some("evil.example:4321")));
        assert!(!a.host_allowed(Some("192.168.1.5:4321")));
        assert!(!a.host_allowed(None));
        assert!(app(true).host_allowed(Some("192.168.1.5:4321")));

        let gut = [
            ("Host", "127.0.0.1:4321"),
            (KOPF, "1"),
            ("Content-Type", "application/json"),
            ("Origin", "http://127.0.0.1:4321"),
        ];
        assert!(a.post_allowed(&gut, false));
        assert!(!a.post_allowed(&gut, true), "JSON an /api/stt");
        let audio = [
            ("Host", "127.0.0.1:4321"),
            (KOPF, "1"),
            ("Content-Type", "audio/wav"),
        ];
        assert!(a.post_allowed(&audio, true));
        assert!(!a.post_allowed(&audio, false), "Audio an /api/tts");
        let formular = [
            ("Host", "127.0.0.1:4321"),
            (KOPF, "1"),
            ("Content-Type", "multipart/form-data; boundary=x"),
        ];
        assert!(!a.post_allowed(&formular, true));
        let ohne_kopf = [("Host", "127.0.0.1:4321"), ("Content-Type", "audio/wav")];
        assert!(!a.post_allowed(&ohne_kopf, true));
        let fremd = [
            ("Host", "127.0.0.1:4321"),
            (KOPF, "1"),
            ("Content-Type", "application/json"),
            ("Origin", "http://evil.example"),
        ];
        assert!(!a.post_allowed(&fremd, false));
        let freigabe = [
            ("Host", "127.0.0.1:4321"),
            (KOPF, "1"),
            ("Content-Type", "audio/mp4"),
            ("Origin", "http://funkloch.local:8080"),
            ("X-Forwarded-Host", "funkloch.local:8080"),
        ];
        assert!(a.post_allowed(&freigabe, true));
        assert!(!app(true).post_allowed(&freigabe, true));
        let site = [
            ("Host", "127.0.0.1:4321"),
            (KOPF, "1"),
            ("Content-Type", "application/json"),
            ("Sec-Fetch-Site", "cross-site"),
        ];
        assert!(!a.post_allowed(&site, false));
    }

    #[test]
    fn praefix_und_seiten() {
        let a = app(false);
        let h = [("Host", "127.0.0.1:4321")];
        for p in [
            "/sprache/",
            "/sprache",
            "/",
            "/sprache/health",
            "/sprache/api/faehigkeiten",
        ] {
            assert_eq!(reply(a.route("GET", p, &h, b"", false)).status, 200, "{p}");
        }
        let r = reply(a.route("GET", "/sprache/", &h, b"", false));
        let s = String::from_utf8_lossy(&r.body);
        assert!(s.contains("<base href=\"/sprache/\">"));
        assert!(s.contains("\"_faehigkeiten\""));
        assert_eq!(reply(a.route("DELETE", "/", &h, b"", false)).status, 405);
        assert_eq!(
            reply(a.route("GET", "/gibtsnicht", &h, b"", false)).status,
            404
        );
        let r = App::finish(reply(a.route("GET", "/", &h, b"", false)));
        assert!(r
            .headers
            .iter()
            .any(|(k, v)| *k == "Content-Security-Policy" && v.contains("media-src blob:")));
        assert!(a.ist_stt("/sprache/api/stt?sprache=de"));
        assert!(!a.ist_stt("/sprache/api/tts"));
    }

    #[test]
    fn faehigkeiten_ohne_pakete() {
        let a = app(false);
        let f = a.faehigkeiten(false);
        assert_eq!(f["spracheingabe"]["bereit"], false);
        assert_eq!(f["vorlesen"]["eingebaut"], vorlesen::EINGEBAUT);
        assert_eq!(f["vorlesen"]["espeak"], false);
        let sp = f["vorlesen"]["sprachen"].as_array().unwrap();
        assert_eq!(sp.len(), SPRACHEN.len());
        let tr = sp.iter().find(|s| s["code"] == "tr").unwrap();
        assert_eq!(tr["status"], "nicht-verfuegbar");
        assert!(tr["grund"].as_str().unwrap().contains("Türkisch"));
        let zh = sp.iter().find(|s| s["code"] == "zh-Hans").unwrap();
        assert_eq!(zh["status"], "nicht-verfuegbar");
        let de = sp.iter().find(|s| s["code"] == "de").unwrap();
        assert_eq!(de["status"], "fehlt");
    }

    #[test]
    fn tts_grenzen() {
        let t = tempfile::tempdir().unwrap();
        crate::pakete::tests::stimme_anlegen(t.path(), "de_DE-x-medium", "de");
        let a = app_mit(
            false,
            crate::pakete::einlesen(&[t.path().to_path_buf()]),
            true,
        );
        let h = [
            ("Host", "127.0.0.1:4321"),
            (KOPF, "1"),
            ("Content-Type", "application/json"),
        ];
        let post = |b: Value| {
            let r = reply(a.route(
                "POST",
                "/api/tts",
                &h,
                &serde_json::to_vec(&b).unwrap(),
                false,
            ));
            let j: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
            (r.status, j["schluessel"].as_str().unwrap_or("").to_string())
        };
        assert_eq!(
            reply(a.route("POST", "/api/tts", &h, b"kein json", false)).status,
            400
        );
        assert_eq!(post(json!({"sprache": "de"})).0, 400);
        assert_eq!(post(json!({"sprache": "de", "text": "  "})).0, 400);
        let lang = "ä".repeat(MAX_ZEICHEN + 1);
        assert_eq!(
            post(json!({"sprache": "de", "text": lang})),
            (413, "fehler-zu-lang".into())
        );
        assert_eq!(
            post(json!({"sprache": "de", "text": "x", "tempo": 3})).0,
            400
        );
        assert_eq!(
            post(json!({"sprache": "de", "text": "x", "tempo": "schnell"})).0,
            400
        );
        assert_eq!(
            post(json!({"sprache": "fr", "text": "x"})),
            (409, "fehler-keine-stimme".into())
        );
        assert_eq!(
            post(json!({"sprache": "tr", "text": "x"})),
            (409, "sp-tr-keine-stimme".into())
        );
        assert_eq!(
            post(json!({"sprache": "de", "text": "x", "stimme": "en_US-y"})).0,
            409
        );
        // eSpeak fehlt in diesem Test
        assert_eq!(
            post(json!({"sprache": "de", "text": "x"})),
            (500, "fehler-espeak-fehlt".into())
        );
        // ohne Synthesizer
        let b = app_mit(
            false,
            crate::pakete::einlesen(&[t.path().to_path_buf()]),
            false,
        );
        if !vorlesen::EINGEBAUT {
            let r = reply(b.route(
                "POST",
                "/api/tts",
                &h,
                br#"{"sprache":"de","text":"Hallo"}"#,
                false,
            ));
            assert_eq!(r.status, 501);
        }
    }

    #[test]
    fn stt_grenzen() {
        let t = tempfile::tempdir().unwrap();
        crate::pakete::tests::ggml_anlegen(t.path(), "ggml-small-q5_1.bin");
        crate::pakete::tests::ggml_anlegen(t.path(), "ggml-large-v3-turbo-q5_0.bin");
        let a = app_mit(
            false,
            crate::pakete::einlesen(&[t.path().to_path_buf()]),
            false,
        );
        let h = [
            ("Host", "127.0.0.1:4321"),
            (KOPF, "1"),
            ("Content-Type", "audio/wav"),
        ];
        let status = |url: &str, body: &[u8], fern: bool| match a.route("POST", url, &h, body, fern)
        {
            Route::Reply(r) => {
                let j: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
                (r.status, j["schluessel"].as_str().unwrap_or("").to_string())
            }
            Route::Stt(_) => (0, "stt".into()),
        };
        assert_eq!(
            status("/api/stt", b"", false),
            (400, "fehler-audio-leer".into())
        );
        assert_eq!(status("/api/stt?sprache=d e", b"x", false).0, 400);
        assert_eq!(status("/api/stt?modell=riesig", b"x", false).0, 400);
        assert_eq!(
            status("/api/stt?modell=gross", b"x", true),
            (403, "fehler-gross-nur-hier".into())
        );
        assert_eq!(
            status("/api/stt?modell=klein", b"x", false),
            (409, "fehler-modell-fehlt".into())
        );
        // whisper-server fehlt in diesem Test
        assert_eq!(
            status("/api/stt", b"x", false),
            (500, "fehler-whisper-fehlt".into())
        );
        let leer = app(false);
        assert_eq!(
            match leer.route("POST", "/api/stt", &h, b"x", false) {
                Route::Reply(r) => r.status,
                Route::Stt(_) => 0,
            },
            409
        );
    }

    #[test]
    fn sprachcodes() {
        assert_eq!(whisper_code("zh-Hans"), "zh");
        assert_eq!(whisper_code("de"), "de");
        assert_eq!(funkloch_code("zh"), "zh-Hans");
        assert_eq!(funkloch_code("nl"), "nl");
    }

    #[test]
    fn plaetze() {
        let z = AtomicUsize::new(0);
        let a = Platz::belegen(&z).unwrap();
        let b = Platz::belegen(&z).unwrap();
        let c = Platz::belegen(&z).unwrap();
        assert!(Platz::belegen(&z).is_none());
        drop((a, b));
        assert_eq!(z.load(Ordering::SeqCst), 1);
        drop(c);
        assert_eq!(z.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn stream_ist_chunked() {
        let mut out = Vec::new();
        let mut s = Stream::start(&mut out, &[("X-Test", "1")]);
        assert!(s.send(&json!({"art": "status"})));
        s.finish();
        let t = String::from_utf8(out).unwrap();
        assert!(t.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(t.contains("X-Test: 1\r\n"));
        assert!(t.ends_with("0\r\n\r\n"));
    }
}
