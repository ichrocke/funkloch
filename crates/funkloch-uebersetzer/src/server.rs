//! Der HTTP-Teil: Seite, Lizenzen, `/health`, `GET /api/sprachen`,
//! `POST /api/uebersetzen`, `POST /api/abbrechen` und die Weiterleitung an
//! Funkloch Sprache (`/api/sprache/…`, siehe [`crate::sprache`]).
//!
//! Sicherheit wie bei Funkloch KI: strenge Host-Prüfung (DNS-Rebinding), strenge
//! CSP, und `POST` nur mit dem Kopf `X-Funkloch-Uebersetzer: 1`, JSON und gleicher
//! Herkunft (`Origin` gegen `Host` bzw. hinter der Freigabe `X-Forwarded-Host`).
//! Fremde Webseiten können solche Anfragen nicht ohne CORS-Vorabprüfung
//! schicken, und die beantwortet dieses Modul nie positiv.
//!
//! Übersetzen ändert nichts auf der Platte (außer dem Entpacken der Modelle in
//! den Zwischenspeicher) und speichert keinen Text. Gegen Überlastung: höchstens
//! [`MAX_ZEICHEN`] je Anfrage, [`MAX_AUFTRAEGE`] Aufträge zugleich (sonst 429),
//! ein Worker rechnet Stück für Stück, Zeitlimit je Stück.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::{Read, Write};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use funkloch_core::theme::{self, Palette, Theme};
use serde_json::{json, Value};

use crate::pakete::{Paar, Pakete};
use crate::sprache::{self, Sprache};
use crate::stuecke;
use crate::texte::{html, Texts};
use crate::worker::{self, Fehler, Worker};
use crate::zwischenspeicher::Speicher;

/// Content-Security-Policy: nur eigene Dateien, keine fremden Verbindungen.
/// Vorgelesenen Ton spielt die Seite aus `blob:`-Adressen (selbst erzeugt aus
/// der Antwort).
pub const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; \
img-src 'self' data:; media-src blob:; connect-src 'self'; base-uri 'self'; form-action 'none'; \
frame-ancestors 'none'";

/// Sicherheitskopfzeilen jeder Antwort (auch des NDJSON-Stroms).
const SICHERHEIT: &[(&str, &str)] = &[
    ("Content-Security-Policy", CSP),
    ("X-Content-Type-Options", "nosniff"),
    ("Referrer-Policy", "no-referrer"),
    ("X-Frame-Options", "DENY"),
    ("Cross-Origin-Resource-Policy", "same-origin"),
];

/// Höchstens so viele Zeichen je Anfrage.
pub const MAX_ZEICHEN: usize = 5000;
/// Höchstens so viele Zeichen je Worker-Anfrage (Stück).
pub const STUECK: usize = 1500;
/// Höchstens so viele Aufträge zugleich (einer rechnet, die anderen warten).
pub const MAX_AUFTRAEGE: usize = 3;
/// Höchstgröße eines Anfrage-Inhalts (5000 Zeichen, auch als `\uXXXX`).
const MAX_BODY: u64 = 64 * 1024;
/// Eigener Kopf für schreibende Anfragen.
pub const KOPF: &str = "X-Funkloch-Uebersetzer";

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

/// Normalisiert das Pfadpräfix: `/`, `/uebersetzer` → `/uebersetzer/`.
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
    /// Eingelesene Sprachpakete.
    pub pakete: Pakete,
    /// Zwischenspeicher der entpackten Modelle.
    pub speicher: Speicher,
    /// Der (noch nicht gestartete) Worker.
    pub worker: Worker,
    /// Lizenztexte des Workers (`bergamot/LIZENZEN.txt`), falls vorhanden.
    pub worker_lizenzen: Option<String>,
    /// Port.
    pub port: u16,
    /// Im lokalen Netz?
    pub lan: bool,
    /// Pfadpräfix (normalisiert).
    pub base: String,
    /// Verbindung zu Funkloch Sprache (ggf. ohne Adresse).
    pub sprache: Sprache,
}

/// Alles, was zum Beantworten nötig ist.
pub struct App {
    /// Port, auf dem der Server lauscht (für die Host-Prüfung).
    pub port: u16,
    /// Gebunden an eine Adresse außerhalb dieses Rechners?
    pub lan: bool,
    base: String,
    pakete: Pakete,
    sprachen: Value,
    speicher: Speicher,
    worker: Mutex<Worker>,
    /// In diesem Lauf schon geprüfte/entpackte Richtungen.
    bereit: Mutex<HashSet<String>>,
    auftraege: AtomicUsize,
    abbruch: Mutex<HashMap<String, Arc<AtomicBool>>>,
    strings: serde_json::Map<String, Value>,
    index_html: String,
    lizenzen_html: String,
    theme_css: String,
    favicon: String,
    sprache: Sprache,
}

/// Eine geprüfte Erkennung zum Weiterreichen an Funkloch Sprache.
pub struct SttWeiter {
    /// Neu gebaute Abfrage (`sprache=…&modell=…`).
    pub abfrage: String,
    /// Inhaltstyp der Aufnahme.
    pub typ: String,
}

/// Belegter Auftragsplatz; gibt ihn beim Ende frei.
struct Platz<'a>(&'a AtomicUsize);

impl Drop for Platz<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn sperren<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl App {
    /// Baut die App und bereitet die festen Seiten vor.
    pub fn new(setup: Setup, texts: &Texts) -> Self {
        let theme = theme::builtin().clone();
        let sprachen = sprachen_json(&setup.pakete, texts);
        let mut texte = texts.json();
        texte["_version"] = json!(crate::VERSION);
        texte["_debug"] = json!(cfg!(debug_assertions));
        texte["_sprachen"] = sprachen.clone();
        let texte_json = serde_json::to_string(&texte)
            .expect("JSON")
            .replace('<', "\\u003c");
        let index_html = fill(INDEX_TEMPLATE, texts, &setup.base).replace("{{texte}}", &texte_json);
        let lizenzen_html = lizenzen(
            texts,
            &setup.base,
            &setup.pakete,
            setup.worker_lizenzen.as_deref(),
        );
        App {
            port: setup.port,
            lan: setup.lan,
            base: setup.base,
            pakete: setup.pakete,
            sprachen,
            speicher: setup.speicher,
            worker: Mutex::new(setup.worker),
            bereit: Mutex::new(HashSet::new()),
            auftraege: AtomicUsize::new(0),
            abbruch: Mutex::new(HashMap::new()),
            strings: match texts.json() {
                Value::Object(m) => m,
                _ => serde_json::Map::new(),
            },
            index_html,
            lizenzen_html,
            theme_css: theme_css(&theme),
            favicon: favicon(&theme.light, &theme.dark),
            sprache: setup.sprache,
        }
    }

    /// Verbindung zu Funkloch Sprache.
    pub fn sprache(&self) -> &Sprache {
        &self.sprache
    }

    /// Richtungen, die im Zwischenspeicher bleiben dürfen.
    pub fn richtungsordner(&self) -> BTreeSet<String> {
        self.pakete
            .richtungen
            .values()
            .map(|r| r.ordner())
            .collect()
    }

    /// Der Worker (z. B. für Leerlauf und Ende).
    pub fn worker(&self) -> &Mutex<Worker> {
        &self.worker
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

    /// Prüft eine `POST`-Anfrage: eigener Kopf, JSON (bzw. bei `audio` ein
    /// Audio-Typ), gleiche Herkunft.
    fn post_allowed(&self, headers: &dyn Headers, audio: bool) -> bool {
        if headers.get(KOPF).as_deref() != Some("1") {
            return false;
        }
        let typ = headers.get("Content-Type").unwrap_or_default();
        let typ_ok = if audio {
            sprache::audio_typ(&typ).is_some()
        } else {
            typ.trim()
                .to_ascii_lowercase()
                .starts_with("application/json")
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

    /// Geht die Anfrage an die Erkennung (`POST /api/sprache/stt`)? Dann darf
    /// der Körper groß sein, und die Antwort ist ein Strom ([`App::stt_pruefen`]).
    pub fn ist_stt(&self, method: &str, url: &str) -> bool {
        method == "POST" && self.pfad(url).0 == "/api/sprache/stt"
    }

    /// Prüft eine Erkennung (Host, Schutzköpfe, Abfrage, Größe), bevor sie an
    /// Funkloch Sprache geht. `Err` ist die fertige Antwort.
    pub fn stt_pruefen(
        &self,
        url: &str,
        headers: &dyn Headers,
        body: &[u8],
    ) -> Result<SttWeiter, Reply> {
        if !self.host_allowed(headers.get("Host").as_deref()) {
            return Err(Reply::text(403, &self.tr("fehler-host")));
        }
        if !self.post_allowed(headers, true) {
            return Err(Reply::text(403, "Anfrage abgelehnt"));
        }
        let (_, query) = self.pfad(url);
        let abfrage =
            sprache::stt_abfrage(&query).map_err(|d| self.fehler(400, "fehler-anfrage", d))?;
        if body.is_empty() {
            return Err(self.fehler(400, "fehler-audio-leer", ""));
        }
        if body.len() as u64 > sprache::MAX_AUDIO {
            return Err(self.audio_zu_gross());
        }
        if !self.sprache.verbunden() {
            return Err(self.sprache_fehler(&sprache::Fehler::NichtVerbunden));
        }
        let typ = sprache::audio_typ(&headers.get("Content-Type").unwrap_or_default())
            .unwrap_or_else(|| "application/octet-stream".into());
        Ok(SttWeiter { abfrage, typ })
    }

    /// 413 für zu große Aufnahmen.
    pub fn audio_zu_gross(&self) -> Reply {
        let max = (sprache::MAX_AUDIO / (1024 * 1024)).to_string();
        Reply::json(
            413,
            &json!({
                "fehler": self.tr_args("fehler-audio-gross", &[("max", max.as_str())]),
                "schluessel": "fehler-audio-gross",
            }),
        )
    }

    /// Antwort, wenn Funkloch Sprache nicht hilft.
    pub fn sprache_fehler(&self, f: &sprache::Fehler) -> Reply {
        match f {
            sprache::Fehler::NichtVerbunden => self.fehler(503, "fehler-sprache-fehlt", ""),
            sprache::Fehler::NichtErreichbar(d) => self.fehler(502, "fehler-sprache-weg", d),
            sprache::Fehler::Zeitlimit => self.fehler(504, "fehler-sprache-zeitlimit", ""),
            sprache::Fehler::Antwort(d) => self.fehler(502, "fehler-sprache-antwort", d),
            sprache::Fehler::Belegt => self
                .fehler(503, "fehler-sprache-belegt", "")
                .header("Retry-After", "3"),
        }
    }

    /// Ereignis für den NDJSON-Strom, wenn Funkloch Sprache mittendrin ausfällt.
    pub fn sprache_fehler_zeile(&self, f: &sprache::Fehler) -> Value {
        let (key, detail) = match f {
            sprache::Fehler::NichtVerbunden => ("fehler-sprache-fehlt", String::new()),
            sprache::Fehler::NichtErreichbar(d) => ("fehler-sprache-weg", d.clone()),
            sprache::Fehler::Zeitlimit => ("fehler-sprache-zeitlimit", String::new()),
            sprache::Fehler::Antwort(d) => ("fehler-sprache-antwort", d.clone()),
            sprache::Fehler::Belegt => ("fehler-sprache-belegt", String::new()),
        };
        json!({ "art": "fehler", "schluessel": key, "text": self.tr(key), "detail": detail })
    }

    /// `GET /api/sprache/faehigkeiten`: immer 200; `verbunden` sagt, ob
    /// Funkloch Sprache antwortet, `grund` sonst warum nicht.
    fn sprache_faehigkeiten(&self, fern: bool) -> Reply {
        let v = match self.sprache.faehigkeiten(fern) {
            Ok(f) => json!({ "verbunden": true, "fern": fern, "faehigkeiten": f }),
            Err(f) => {
                let grund = match &f {
                    sprache::Fehler::NichtVerbunden => "fehlt",
                    _ => "weg",
                };
                if grund == "weg" {
                    eprintln!("funkloch-uebersetzer: Funkloch Sprache antwortet nicht: {f:?}");
                }
                json!({ "verbunden": false, "fern": fern, "grund": grund })
            }
        };
        Reply::json(200, &v)
    }

    /// `POST /api/sprache/tts` → WAV von Funkloch Sprache.
    fn sprache_tts(&self, body: &[u8]) -> Reply {
        let anfrage = match sprache::tts_anfrage(body) {
            Ok(a) => a,
            Err((413, key, _)) => {
                let max = sprache::MAX_ZEICHEN.to_string();
                return Reply::json(
                    413,
                    &json!({
                        "fehler": self.tr_args(key, &[("max", max.as_str())]),
                        "schluessel": key,
                    }),
                );
            }
            Err((status, key, detail)) => return self.fehler(status, key, &detail),
        };
        match self.sprache.tts(&anfrage) {
            Ok(a) => {
                let mut r =
                    Reply::bytes(a.status, a.typ, a.inhalt).header("Cache-Control", "no-store");
                for (k, v) in a.koepfe {
                    r = r.header(k, v);
                }
                r
            }
            Err(f) => self.sprache_fehler(&f),
        }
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
    ) -> Reply {
        if !self.host_allowed(headers.get("Host").as_deref()) {
            return Reply::text(403, &self.tr("fehler-host"));
        }
        let (path, _query) = self.pfad(url);
        if method == "POST" {
            if path == "/api/sprache/stt" {
                // Normalerweise schon in `serve` als Strom behandelt.
                return match self.stt_pruefen(url, headers, body) {
                    Err(r) => r,
                    Ok(_) => Reply::text(400, "Erkennung nur als Strom"),
                };
            }
            if !self.post_allowed(headers, false) {
                return Reply::text(403, "Anfrage abgelehnt");
            }
            return match path.as_str() {
                "/api/uebersetzen" => self.uebersetzen(body),
                "/api/abbrechen" => self.abbrechen(body),
                "/api/sprache/tts" => self.sprache_tts(body),
                _ => Reply::text(404, &self.tr("fehler-nicht-gefunden")),
            };
        }
        if method != "GET" && method != "HEAD" {
            return Reply::text(405, "Nur GET, HEAD und POST").header("Allow", "GET, HEAD, POST");
        }
        let html_reply =
            |s: &str| Reply::bytes(200, "text/html; charset=utf-8", s.as_bytes().to_vec());
        match path.as_str() {
            "/" | "/index.html" => html_reply(&self.index_html),
            "/lizenzen" => html_reply(&self.lizenzen_html),
            "/health" => {
                let w = sperren(&self.worker);
                Reply::json(
                    200,
                    &json!({
                        "status": "ok",
                        "version": crate::VERSION,
                        "richtungen": self.pakete.richtungen.len(),
                        "worker": { "laeuft": w.laeuft(), "starts": w.starts },
                    }),
                )
            }
            "/api/sprachen" => Reply::json(200, &self.sprachen),
            "/api/sprache/faehigkeiten" => self.sprache_faehigkeiten(fern),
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
        }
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

    /// `POST /api/abbrechen` `{"auftrag":"…"}`
    fn abbrechen(&self, body: &[u8]) -> Reply {
        let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        let Some(id) = v["auftrag"].as_str().filter(|a| auftrag_ok(a)) else {
            return self.fehler(400, "fehler-anfrage", "auftrag fehlt");
        };
        let gefunden = sperren(&self.abbruch).get(id).map(|f| {
            f.store(true, Ordering::SeqCst);
        });
        Reply::json(200, &json!({ "ok": true, "gefunden": gefunden.is_some() }))
    }

    /// `POST /api/uebersetzen` `{"von":"de","nach":"en","text":"…","auftrag":"…"}`
    /// → `{"text":"…","ueber":null|"en","abgebrochen":false,"stuecke":1,"ms":…}`
    fn uebersetzen(&self, body: &[u8]) -> Reply {
        let start = Instant::now();
        let v: Value = match serde_json::from_slice(body) {
            Ok(v) => v,
            Err(e) => return self.fehler(400, "fehler-anfrage", &e.to_string()),
        };
        let (Some(von), Some(nach), Some(text)) =
            (v["von"].as_str(), v["nach"].as_str(), v["text"].as_str())
        else {
            return self.fehler(400, "fehler-anfrage", "von, nach und text nötig");
        };
        let auftrag = match &v["auftrag"] {
            Value::Null => None,
            Value::String(a) if auftrag_ok(a) => Some(a.clone()),
            _ => return self.fehler(400, "fehler-anfrage", "auftrag ungültig"),
        };
        let n = text.chars().count();
        if n > MAX_ZEICHEN {
            let max = MAX_ZEICHEN.to_string();
            return Reply::json(
                413,
                &json!({
                    "fehler": self.tr_args("fehler-zu-lang", &[("max", max.as_str())]),
                    "schluessel": "fehler-zu-lang",
                }),
            );
        }
        let Some(paar) = self.pakete.paar(von, nach) else {
            return self.fehler(400, "fehler-paar", &format!("{von} → {nach}"));
        };
        // Platz belegen (einer rechnet, andere warten – darüber 429).
        let _platz = Platz(&self.auftraege);
        if self.auftraege.fetch_add(1, Ordering::SeqCst) >= MAX_AUFTRAEGE {
            return self
                .fehler(429, "fehler-belegt", "")
                .header("Retry-After", "2");
        }
        let flagge = Arc::new(AtomicBool::new(false));
        if let Some(a) = &auftrag {
            sperren(&self.abbruch).insert(a.clone(), Arc::clone(&flagge));
        }
        let ergebnis = self.rechnen(&paar, text, &flagge);
        if let Some(a) = &auftrag {
            let mut m = sperren(&self.abbruch);
            if m.get(a).is_some_and(|f| Arc::ptr_eq(f, &flagge)) {
                m.remove(a);
            }
        }
        match ergebnis {
            Ok((text, stuecke, abgebrochen)) => Reply::json(
                200,
                &json!({
                    "text": text,
                    "ueber": paar.ueber,
                    "abgebrochen": abgebrochen,
                    "stuecke": stuecke,
                    "ms": start.elapsed().as_millis() as u64,
                }),
            ),
            // Zu altes macOS: Der Worker startet nicht oder bricht sofort ab – das
            // klar sagen statt „abgestürzt, startet neu“.
            Err(Fehler::Start(d) | Fehler::Absturz(d)) if worker::macos_zu_alt().is_some() => {
                let v = worker::macos_zu_alt().unwrap_or_default();
                Reply::json(
                    500,
                    &json!({
                        "fehler": self.tr_args("fehler-macos-alt", &[("version", v.as_str())]),
                        "schluessel": "fehler-macos-alt",
                        "detail": d,
                    }),
                )
            }
            Err(Fehler::Start(d)) => self.fehler(500, "fehler-start", &d),
            Err(Fehler::Absturz(d)) => self.fehler(500, "fehler-absturz", &d),
            Err(Fehler::Zeitlimit) => self.fehler(504, "fehler-zeitlimit", ""),
            Err(Fehler::Antwort(d)) => self.fehler(500, "fehler-worker", &d),
            Err(Fehler::Entpacken(d)) => self.fehler(500, "fehler-entpacken", &d),
        }
    }

    /// Übersetzt Stück für Stück. Liefert (Text, Anzahl Stücke, abgebrochen?).
    fn rechnen(
        &self,
        paar: &Paar,
        text: &str,
        abbruch: &AtomicBool,
    ) -> Result<(String, usize, bool), Fehler> {
        let stuecke = stuecke::zerlege(text, STUECK);
        let mut out = String::with_capacity(text.len() + text.len() / 4);
        let mut gerechnet = 0;
        for s in &stuecke {
            out.push_str(s.vor);
            if !s.kern.is_empty() {
                if abbruch.load(Ordering::SeqCst) {
                    return Ok((out, gerechnet, true));
                }
                let mut w = sperren(&self.worker);
                // Nach dem Warten auf den Worker noch einmal nachsehen.
                if abbruch.load(Ordering::SeqCst) {
                    return Ok((out, gerechnet, true));
                }
                self.bereitstellen(paar)?;
                let t = w.uebersetze(&paar.von, &paar.nach, s.kern)?;
                drop(w);
                out.push_str(&t);
                gerechnet += 1;
            }
            out.push_str(s.nach);
        }
        Ok((out, gerechnet, false))
    }

    /// Entpackt die nötigen Richtungen (einmal je Lauf geprüft).
    fn bereitstellen(&self, paar: &Paar) -> Result<(), Fehler> {
        let mut bereit = sperren(&self.bereit);
        for r in self.pakete.benoetigt(paar) {
            let name = r.ordner();
            if bereit.contains(&name) {
                continue;
            }
            let t = Instant::now();
            self.speicher.bereitstellen(r).map_err(|e| {
                eprintln!("funkloch-uebersetzer: {name} nicht entpackt: {e}");
                Fehler::Entpacken(format!("{name}: {e}"))
            })?;
            eprintln!(
                "funkloch-uebersetzer: Modelle {name} bereit ({} ms)",
                t.elapsed().as_millis()
            );
            bereit.insert(name);
        }
        Ok(())
    }
}

/// Auftragskennung: 1–64 Zeichen `A–Z a–z 0–9 -`.
fn auftrag_ok(a: &str) -> bool {
    (1..=64).contains(&a.len()) && a.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Sprachen und Paare für Seite und `/api/sprachen`.
fn sprachen_json(p: &Pakete, texts: &Texts) -> Value {
    let paare = p.paare();
    let mut codes: Vec<&str> = paare
        .iter()
        .flat_map(|x| [x.von.as_str(), x.nach.as_str()])
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let name = |c: &str| {
        let key = format!("sprache-{c}");
        let t = texts.tr(&key);
        if t == key {
            c.to_string()
        } else {
            t
        }
    };
    // Deutsch und Englisch zuerst, dann nach Namen.
    codes.sort_by_key(|c| (*c != "de", *c != "en", name(c)));
    json!({
        "sprachen": codes.iter().map(|c| json!({ "code": c, "name": name(c) })).collect::<Vec<_>>(),
        "paare": paare.iter().map(|x| json!({ "von": x.von, "nach": x.nach, "ueber": x.ueber })).collect::<Vec<_>>(),
        "max_zeichen": MAX_ZEICHEN,
        "unbrauchbar": p.unbrauchbar.iter().map(|(d, g)| json!({ "datei": d, "grund": g })).collect::<Vec<_>>(),
    })
}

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

fn lizenzen(texts: &Texts, base: &str, pakete: &Pakete, worker: Option<&str>) -> String {
    let mut modelle = String::new();
    if pakete.richtungen.is_empty() {
        modelle.push_str(&format!(
            "<p>{}</p>",
            html(&texts.tr("lizenzen-keine-modelle"))
        ));
    } else {
        modelle.push_str("<ul class=\"liste\">");
        for r in pakete.richtungen.values() {
            let namen: Vec<String> = r.dateien.iter().map(|d| d.name.clone()).collect();
            modelle.push_str(&format!(
                "<li><strong>{}</strong> <span class=\"wert neben\">{}</span></li>",
                html(&r.ordner()),
                html(&namen.join(", "))
            ));
        }
        modelle.push_str("</ul>");
    }
    let programm = format!(
        "<p><strong>Funkloch Übersetzer</strong> <span class=\"wert\">{}</span> · MIT OR Apache-2.0</p>",
        html(crate::VERSION)
    );
    let volltexte = match worker {
        Some(t) => format!("<pre class=\"volltext\">{}</pre>", html(t)),
        None => format!(
            "<p class=\"neben\">{}</p>",
            html(&texts.tr("lizenzen-worker-fehlt"))
        ),
    };
    fill(LIZENZEN_TEMPLATE, texts, base)
        .replace("<!--modelle-->", &modelle)
        .replace("<!--programm-->", &programm)
        .replace("<!--volltexte-->", &volltexte)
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
            eprintln!("funkloch-uebersetzer: Antwort fehlgeschlagen: {e}");
        }
    }
}

/// Reicht eine Erkennung an Funkloch Sprache weiter und den NDJSON-Strom
/// Zeile für Zeile zurück.
fn stt_weiter(app: &App, req: tiny_http::Request, url: &str, body: &[u8], fern: bool) {
    let auftrag = match app.stt_pruefen(url, &TinyHeaders(req.headers()), body) {
        Ok(a) => a,
        Err(r) => return antworten(req, r, false),
    };
    let mut req = Some(req);
    let mut strom: Option<sprache::Strom<Box<dyn Write + Send>>> = None;
    let ergebnis =
        app.sprache().stt(
            &auftrag.abfrage,
            &auftrag.typ,
            body,
            fern,
            &mut |zeile| match zeile {
                None => {
                    let Some(r) = req.take() else { return false };
                    strom = Some(sprache::Strom::start(r.into_writer(), SICHERHEIT));
                    true
                }
                Some(v) => strom.as_mut().is_some_and(|s| s.send(v)),
            },
        );
    match (ergebnis, req, strom) {
        (Ok(Some(a)), Some(req), _) => {
            let mut r = Reply::bytes(a.status, a.typ, a.inhalt);
            for (k, v) in a.koepfe {
                r = r.header(k, v);
            }
            antworten(req, r, false);
        }
        (Err(f), Some(req), _) => antworten(req, app.sprache_fehler(&f), false),
        (Err(f), None, Some(mut s)) => {
            eprintln!("funkloch-uebersetzer: Erkennung abgebrochen: {f:?}");
            s.send(&app.sprache_fehler_zeile(&f));
            s.finish();
        }
        (_, _, Some(s)) => s.finish(),
        (_, _, None) => {}
    }
}

/// Beantwortet Anfragen, bis der Server beendet wird (`unblock`).
pub fn serve(server: &tiny_http::Server, app: &App) {
    while let Ok(mut req) = server.recv() {
        let method = req.method().as_str().to_ascii_uppercase();
        let url = req.url().to_string();
        // Über die Freigabe (X-Forwarded-Host) oder aus dem Netz?
        let fern = TinyHeaders(req.headers()).get("X-Forwarded-Host").is_some()
            || req.remote_addr().is_none_or(|a| !a.ip().is_loopback());
        let stt = app.ist_stt(&method, &url);
        let grenze = if stt { sprache::MAX_AUDIO } else { MAX_BODY };
        let mut body = Vec::new();
        if method == "POST" {
            let zu_gross = |n: u64| n > grenze;
            let antwort_zu_gross = || {
                if stt {
                    app.audio_zu_gross()
                } else {
                    Reply::text(413, "Anfrage zu groß")
                }
            };
            if req.body_length().is_some_and(|n| zu_gross(n as u64)) {
                antworten(req, antwort_zu_gross(), false);
                continue;
            }
            match req.as_reader().take(grenze + 1).read_to_end(&mut body) {
                Ok(_) if zu_gross(body.len() as u64) => {
                    antworten(req, antwort_zu_gross(), false);
                    continue;
                }
                Ok(_) => {}
                Err(_) => {
                    antworten(req, Reply::text(400, "Anfrage unvollständig"), false);
                    continue;
                }
            }
        }
        if stt {
            stt_weiter(app, req, &url, &body, fern);
            continue;
        }
        let reply = app.route(&method, &url, &TinyHeaders(req.headers()), &body, fern);
        antworten(req, reply, method == "HEAD");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worker::Einstellungen;

    fn app(lan: bool) -> App {
        let (texts, _) = Texts::load("de");
        let t = std::env::temp_dir();
        App::new(
            Setup {
                pakete: Pakete::default(),
                speicher: Speicher::new(t.join("funkloch-uebersetzer-test-nie")),
                worker: Worker::new(Einstellungen {
                    programm: "/gibt/es/nicht".into(),
                    modelle: t.clone(),
                    threads: 1,
                    max_zeichen: 2000,
                    zeitlimit: std::time::Duration::from_secs(1),
                }),
                worker_lizenzen: None,
                port: 4321,
                lan,
                base: "/uebersetzer/".into(),
                sprache: Sprache::new(None),
            },
            &texts,
        )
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
        let ohne_kopf = [
            ("Host", "127.0.0.1:4321"),
            ("Content-Type", "application/json"),
        ];
        assert!(!a.post_allowed(&ohne_kopf, false));
        let formular = [
            ("Host", "127.0.0.1:4321"),
            (KOPF, "1"),
            ("Content-Type", "text/plain"),
        ];
        assert!(!a.post_allowed(&formular, false));
        let fremd = [
            ("Host", "127.0.0.1:4321"),
            (KOPF, "1"),
            ("Content-Type", "application/json"),
            ("Origin", "http://evil.example"),
        ];
        assert!(!a.post_allowed(&fremd, false));
        // Hinter der Freigabe: Origin passt zu X-Forwarded-Host.
        let freigabe = [
            ("Host", "127.0.0.1:4321"),
            (KOPF, "1"),
            ("Content-Type", "application/json"),
            ("Origin", "http://funkloch.local:8080"),
            ("X-Forwarded-Host", "funkloch.local:8080"),
        ];
        assert!(a.post_allowed(&freigabe, false));
        // … aber nicht, wenn das Modul selbst im Netz lauscht.
        assert!(!app(true).post_allowed(&freigabe, false));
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
        for p in ["/uebersetzer/", "/uebersetzer", "/", "/uebersetzer/health"] {
            assert_eq!(a.route("GET", p, &h, b"", false).status, 200, "{p}");
        }
        let r = a.route("GET", "/uebersetzer/", &h, b"", false);
        let s = String::from_utf8_lossy(&r.body);
        assert!(s.contains("<base href=\"/uebersetzer/\">"));
        assert!(s.contains("\"_sprachen\""));
        assert_eq!(a.route("DELETE", "/", &h, b"", false).status, 405);
        assert_eq!(a.route("GET", "/gibtsnicht", &h, b"", false).status, 404);
        let r = App::finish(a.route("GET", "/", &h, b"", false));
        assert!(r
            .headers
            .iter()
            .any(|(k, v)| *k == "Content-Security-Policy" && v.contains("default-src 'none'")));
    }

    #[test]
    fn ungueltige_anfragen() {
        let a = app(false);
        let h = [
            ("Host", "127.0.0.1:4321"),
            (KOPF, "1"),
            ("Content-Type", "application/json"),
        ];
        let post = |b: &str| {
            a.route("POST", "/api/uebersetzen", &h, b.as_bytes(), false)
                .status
        };
        assert_eq!(post("kein json"), 400);
        assert_eq!(post("{\"von\":\"de\"}"), 400);
        assert_eq!(post("{\"von\":\"de\",\"nach\":\"en\",\"text\":\"x\"}"), 400);
        let lang = format!(
            "{{\"von\":\"de\",\"nach\":\"en\",\"text\":\"{}\"}}",
            "ä".repeat(MAX_ZEICHEN + 1)
        );
        assert_eq!(post(&lang), 413);
        assert_eq!(
            post("{\"von\":\"de\",\"nach\":\"en\",\"text\":\"x\",\"auftrag\":\"../x\"}"),
            400
        );
        assert_eq!(
            a.route(
                "POST",
                "/api/abbrechen",
                &h,
                b"{\"auftrag\":\"abc\"}",
                false
            )
            .status,
            200
        );
    }

    #[test]
    fn auftragskennung() {
        assert!(auftrag_ok("a1-B2"));
        assert!(!auftrag_ok(""));
        assert!(!auftrag_ok("a b"));
        assert!(!auftrag_ok(&"a".repeat(65)));
    }
}
