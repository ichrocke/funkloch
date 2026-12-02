//! Der HTTP-Teil: Seiten, Status, Laden, Chat (gestreamt), Abbrechen.
//!
//! Sicherheit: strenge Host-Prüfung (DNS-Rebinding), strenge CSP, und alle
//! `POST`-Anfragen brauchen den Kopf `X-Funkloch-KI: 1` sowie JSON. Fremde
//! Webseiten können solche Anfragen nicht ohne CORS-Vorabprüfung schicken,
//! und die beantwortet dieses Modul nie positiv.

use std::borrow::Cow;
use std::io::Read;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use funkloch_core::i18n::Arg;
use funkloch_core::theme::{self, Palette, Theme};
use serde_json::{json, Value};

use crate::chat::{self, Stream};
use crate::motor::{self, Motor, State};
use crate::oai::{self, End, Event};
use crate::packs::Model;
use crate::speicher::{self, Fit};
use crate::texte::{html, size, Texts};
use crate::uebersetzen;
use crate::wiki::Wiki;

/// Content-Security-Policy: nur eigene Dateien, keine fremden Verbindungen.
pub const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; \
img-src 'self' data:; connect-src 'self'; base-uri 'self'; form-action 'none'; \
frame-ancestors 'none'";

/// Höchstgröße eines Anfrage-Inhalts.
const MAX_BODY: u64 = 512 * 1024;

const INDEX_TEMPLATE: &str = include_str!("../web/index.html");
const LIZENZEN_TEMPLATE: &str = include_str!("../web/lizenzen.html");
const UEBERSETZEN_TEMPLATE: &str = include_str!("../web/uebersetzen.html");
const APP_JS: &str = include_str!("../web/app.js");
const UEBERSETZEN_JS: &str = include_str!("../web/uebersetzen.js");
const APP_CSS: &str = include_str!("../web/app.css");
/// Eingebettete Schriften (SIL OFL 1.1) und ihre Lizenztexte: (Dateiname, Typ, Inhalt).
const FONTS: &[(&str, &str, &[u8])] = &[
    (
        "barlow-400.woff2",
        "font/woff2",
        include_bytes!("../web/schriften/barlow-latin-400-normal.woff2"),
    ),
    (
        "barlow-500.woff2",
        "font/woff2",
        include_bytes!("../web/schriften/barlow-latin-500-normal.woff2"),
    ),
    (
        "barlow-600.woff2",
        "font/woff2",
        include_bytes!("../web/schriften/barlow-latin-600-normal.woff2"),
    ),
    (
        "barlow-condensed-600.woff2",
        "font/woff2",
        include_bytes!("../web/schriften/barlow-condensed-latin-600-normal.woff2"),
    ),
    (
        "barlow-condensed-700.woff2",
        "font/woff2",
        include_bytes!("../web/schriften/barlow-condensed-latin-700-normal.woff2"),
    ),
    (
        "jetbrains-mono-400.woff2",
        "font/woff2",
        include_bytes!("../web/schriften/jetbrains-mono-latin-400-normal.woff2"),
    ),
    (
        "OFL-Barlow.txt",
        "text/plain; charset=utf-8",
        include_bytes!("../web/schriften/OFL-Barlow.txt"),
    ),
    (
        "OFL-JetBrainsMono.txt",
        "text/plain; charset=utf-8",
        include_bytes!("../web/schriften/OFL-JetBrainsMono.txt"),
    ),
];

/// Bestandteile für die Lizenzseite: (Name, Version, Lizenz, Zweck).
pub const COMPONENTS: &[(&str, &str, &str, &str)] = &[
    (
        "llama.cpp (llama-server)",
        "b12774 (v1.1.0)",
        "MIT",
        "rechnet die Antworten des Sprachmodells",
    ),
    (
        "cpp-httplib (in llama.cpp)",
        "",
        "MIT",
        "HTTP im llama-server",
    ),
    (
        "nlohmann/json (in llama.cpp)",
        "",
        "MIT",
        "JSON im llama-server",
    ),
    ("xxHash (in llama.cpp)", "", "BSD-2-Clause", "Prüfsummen"),
    (
        "stb_image, miniaudio, subprocess.h, sha1, sha256 (in llama.cpp)",
        "",
        "gemeinfrei bzw. MIT/Unlicense",
        "Hilfsfunktionen",
    ),
    (
        "LLVM OpenMP (nur Windows)",
        "",
        "Apache-2.0 WITH LLVM-exception",
        "Rechnen auf mehreren Kernen",
    ),
];

/// Alles, was zum Beantworten nötig ist.
pub struct App {
    /// Port, auf dem der Server lauscht (für die Host-Prüfung).
    pub port: u16,
    /// Gebunden an eine Adresse außerhalb dieses Rechners?
    pub lan: bool,
    base: String,
    motor: Motor,
    models: Vec<Model>,
    remote: Option<String>,
    wiki: Option<Wiki>,
    /// Alle Texte (Platzhalter als `{$name}`), threadsicher vorbereitet.
    strings: serde_json::Map<String, Value>,
    index_html: String,
    uebersetzen_html: String,
    lizenzen_html: String,
    theme_css: String,
    favicon: String,
    busy: AtomicBool,
    cancel: Arc<AtomicBool>,
    agent: ureq::Agent,
}

/// Eine Antwort (ohne Streaming).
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
    }

    fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }
}

/// Was eine Anfrage auslöst.
pub enum Route {
    /// Normale Antwort.
    Reply(Reply),
    /// Gestreamte Chat-Antwort.
    Chat(chat::Request),
    /// Gestreamte Übersetzung.
    Translate(uebersetzen::Request),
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

/// Normalisiert das Pfadpräfix: `/`, `/ki` → `/ki/`.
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
    /// Gefundene Modelle (leer bei fremdem Server).
    pub models: Vec<Model>,
    /// Fremder Server (`--server-url`).
    pub remote: Option<String>,
    /// Funkloch Wiki zum Nachschlagen.
    pub wiki: Option<Wiki>,
    /// Lizenztexte von llama.cpp (aus dem Modul-Archiv), falls vorhanden.
    pub llama_licenses: Option<String>,
    /// Port.
    pub port: u16,
    /// Im lokalen Netz?
    pub lan: bool,
    /// Pfadpräfix (normalisiert).
    pub base: String,
}

impl App {
    /// Baut die App und bereitet die festen Seiten vor.
    pub fn new(setup: Setup, texts: &Texts, motor: Motor) -> Self {
        let theme = theme::builtin().clone();
        let mut texte = texts.json();
        texte["_version"] = json!(crate::VERSION);
        texte["_wiki"] = json!(setup.wiki.is_some());
        texte["_debug"] = json!(cfg!(debug_assertions));
        texte["_sprachen"] = json!(uebersetzen::SPRACHEN
            .iter()
            .map(|(code, _, karte)| json!([code, karte]))
            .collect::<Vec<_>>());
        texte["_max_zeichen"] = json!(uebersetzen::MAX_CHARS);
        let texte_json = serde_json::to_string(&texte)
            .expect("JSON")
            .replace('<', "\\u003c");
        let index_html = fill(INDEX_TEMPLATE, texts, &setup.base).replace("{{texte}}", &texte_json);
        let uebersetzen_html =
            fill(UEBERSETZEN_TEMPLATE, texts, &setup.base).replace("{{texte}}", &texte_json);
        let lizenzen_html = lizenzen(
            texts,
            &setup.base,
            &setup.models,
            setup.llama_licenses.as_deref(),
        );
        App {
            port: setup.port,
            lan: setup.lan,
            base: setup.base,
            motor,
            models: setup.models,
            remote: setup.remote,
            wiki: setup.wiki,
            index_html,
            uebersetzen_html,
            lizenzen_html,
            theme_css: theme_css(&theme),
            favicon: favicon(&theme.light, &theme.dark),
            strings: match texts.json() {
                Value::Object(m) => m,
                _ => serde_json::Map::new(),
            },
            busy: AtomicBool::new(false),
            cancel: Arc::new(AtomicBool::new(false)),
            agent: oai::agent(Duration::from_secs(900)),
        }
    }

    /// Text ohne Argumente.
    fn tr(&self, key: &str) -> String {
        self.strings
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or(key)
            .to_string()
    }

    /// Text mit Argumenten (`{$name}` wird ersetzt).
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

    /// Prüft eine `POST`-Anfrage: eigener Kopf, JSON, gleiche Herkunft.
    fn post_allowed(&self, headers: &dyn Headers) -> bool {
        if headers.get("X-Funkloch-KI").as_deref() != Some("1") {
            return false;
        }
        let json = headers.get("Content-Type").is_some_and(|c| {
            c.trim()
                .to_ascii_lowercase()
                .starts_with("application/json")
        });
        if !json {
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

    /// Beantwortet eine Anfrage (Streaming wird als [`Route::Chat`] gemeldet).
    pub fn route(&self, method: &str, url: &str, headers: &dyn Headers, body: &[u8]) -> Route {
        if !self.host_allowed(headers.get("Host").as_deref()) {
            return Route::Reply(Reply::text(403, &self.tr("fehler-host")));
        }
        let (path, _query) = url.split_once('?').unwrap_or((url, ""));
        let mut path = path.to_string();
        if self.base != "/" {
            if let Some(rest) = path.strip_prefix(self.base.as_str()) {
                path = format!("/{rest}");
            } else if path == self.base.trim_end_matches('/') {
                path = "/".into();
            }
        }
        if method == "POST" {
            if !self.post_allowed(headers) {
                return Route::Reply(Reply::text(403, "Anfrage abgelehnt"));
            }
            return match path.as_str() {
                "/api/chat" => match chat::Request::parse(body) {
                    Ok(r) => Route::Chat(r),
                    Err(e) => Route::Reply(self.error(400, "fehler-anfrage", &e)),
                },
                "/api/uebersetzen" => match uebersetzen::Request::parse(body) {
                    Ok(r) => Route::Translate(r),
                    Err(uebersetzen::Refused::TooLong) => Route::Reply(Reply::json(
                        413,
                        &json!({
                            "fehler": self.tr_args(
                                "uebersetzen-zu-lang",
                                &[("max", &uebersetzen::MAX_CHARS.to_string())],
                            ),
                            "schluessel": "uebersetzen-zu-lang",
                            "detail": "",
                        }),
                    )),
                    Err(uebersetzen::Refused::Invalid(e)) => {
                        Route::Reply(self.error(400, "fehler-anfrage", &e))
                    }
                },
                "/api/laden" => Route::Reply(self.load(body)),
                "/api/entladen" => {
                    if self.busy.load(Ordering::SeqCst) {
                        return Route::Reply(self.error(409, "ki-belegt", ""));
                    }
                    self.motor.unload();
                    Route::Reply(Reply::json(200, &json!({ "ok": true })))
                }
                "/api/abbrechen" => {
                    self.cancel.store(true, Ordering::SeqCst);
                    Route::Reply(Reply::json(200, &json!({ "ok": true })))
                }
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
            "/uebersetzen" => html_reply(&self.uebersetzen_html),
            "/lizenzen" => html_reply(&self.lizenzen_html),
            "/health" => Reply::json(200, &json!({ "status": "ok", "version": crate::VERSION }))
                .header("Cache-Control", "no-store"),
            "/api/status" => Reply::json(200, &self.status()).header("Cache-Control", "no-store"),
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
            "/static/uebersetzen.js" => Reply::bytes(
                200,
                "text/javascript; charset=utf-8",
                UEBERSETZEN_JS.as_bytes(),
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
        let mut r = reply
            .header("Content-Security-Policy", CSP)
            .header("X-Content-Type-Options", "nosniff")
            .header("Referrer-Policy", "no-referrer")
            .header("X-Frame-Options", "DENY")
            .header("Cross-Origin-Resource-Policy", "same-origin");
        if !r.headers.iter().any(|(k, _)| *k == "Cache-Control") {
            r.headers.push(("Cache-Control", "no-cache".into()));
        }
        r
    }

    fn error(&self, status: u16, key: &str, detail: &str) -> Reply {
        Reply::json(
            status,
            &json!({ "fehler": self.tr(key), "schluessel": key, "detail": detail }),
        )
    }

    /// `GET /api/status`
    pub fn status(&self) -> Value {
        let ram = speicher::ram();
        let mut list: Vec<Value> = self
            .models
            .iter()
            .map(|m| {
                let need = speicher::need(m, motor::CONTEXT);
                json!({
                    "id": m.id,
                    "name": m.name,
                    "groesse": size(m.size),
                    "bedarf": size(need),
                    "passt": speicher::fit(need, ram).as_str(),
                    "lizenz": m.info.license,
                })
            })
            .collect();
        let mut remote_error = None;
        if let Some(r) = self.motor.remote_models() {
            match r {
                Ok(ids) => {
                    list = ids
                        .iter()
                        .map(|id| json!({ "id": id, "name": id, "passt": "ok" }))
                        .collect();
                }
                Err(e) => remote_error = Some(e),
            }
        }
        let state = match self.motor.snapshot() {
            State::Idle => json!({ "art": "aus" }),
            State::Loading { model, secs } => {
                json!({ "art": "laedt", "modell": model, "sekunden": secs })
            }
            State::Ready { model } => json!({ "art": "bereit", "modell": model }),
            State::Failed { model, key, detail } => json!({
                "art": "fehler", "modell": model, "text": self.tr(key), "detail": detail,
            }),
        };
        json!({
            "modelle": list,
            "zustand": state,
            "beschaeftigt": self.busy.load(Ordering::SeqCst),
            "fern": self.remote,
            "fern_fehler": remote_error.map(|e| {
                let adresse = self.remote.clone().unwrap_or_default();
                json!({ "text": self.tr_args("fehler-fern", &[("adresse", adresse.as_str())]), "detail": e })
            }),
            "wiki": self.wiki.is_some(),
            "grafikkarte": if self.remote.is_some() {
                Value::Null
            } else {
                let g = self.motor.gpu_info();
                json!({ "aus_erzwungen": g.forced_off, "rueckfall": g.fallback })
            },
        })
    }

    /// `POST /api/laden` `{"modell":"…","trotzdem":false,"grafikkarte":"auto"}`
    /// (`grafikkarte`: `auto` oder `aus`; fehlt der Wert, gilt `auto`)
    fn load(&self, body: &[u8]) -> Reply {
        let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        let Some(id) = v["modell"].as_str() else {
            return self.error(400, "fehler-anfrage", "modell fehlt");
        };
        let force = v["trotzdem"].as_bool().unwrap_or(false);
        let gpu = v["grafikkarte"].as_str() != Some("aus");
        if self.busy.load(Ordering::SeqCst) {
            return self.error(409, "ki-belegt", "");
        }
        if self.remote.is_none() {
            let Some(m) = self.models.iter().find(|m| m.id == id) else {
                return self.error(404, "fehler-anfrage", "unbekanntes Modell");
            };
            let need = speicher::need(m, motor::CONTEXT);
            let ram = speicher::ram();
            let fit = speicher::fit(need, ram);
            if fit != Fit::Ok && !force {
                let key = if fit == Fit::TooBig {
                    "ram-zu-gross"
                } else {
                    "ram-knapp"
                };
                let text = self.tr_args(
                    key,
                    &[
                        ("modell", m.name.as_str()),
                        ("bedarf", size(need).as_str()),
                        ("frei", size(ram.available.unwrap_or(0)).as_str()),
                        ("gesamt", size(ram.total.unwrap_or(0)).as_str()),
                    ],
                );
                return Reply::json(
                    200,
                    &json!({ "geladen": false, "warnung": fit.as_str(), "text": text }),
                );
            }
        }
        self.motor.load(id, gpu);
        Reply::json(202, &json!({ "geladen": true }))
    }

    /// Abschluss-Ereignis für den Browser.
    fn end_event(&self, result: Result<End, oai::Error>) -> Value {
        match result {
            Ok(End::Done) => json!({ "art": "ende", "grund": "fertig" }),
            Ok(End::Length) => json!({ "art": "ende", "grund": "laenge" }),
            Ok(End::Cancelled) => json!({ "art": "ende", "grund": "abgebrochen" }),
            Err(e) => {
                eprintln!("funkloch-ki: Antwort fehlgeschlagen: {e}");
                let key = match (&e, &self.remote) {
                    (oai::Error::Server(..), _) => "fehler-antwort",
                    (_, Some(_)) => "fehler-fern",
                    (_, None) => "fehler-verbindung",
                };
                let adresse = self.remote.clone().unwrap_or_default();
                json!({
                    "art": "fehler",
                    "schluessel": key,
                    "text": self.tr_args(key, &[("adresse", adresse.as_str())]),
                    "detail": e.to_string(),
                })
            }
        }
    }

    /// Übersetzt gestreamt auf `w`: Stück für Stück, jedes als eigene Modellanfrage.
    /// Teilt sich mit dem Chat die „eine Anfrage zur Zeit“ und den Abbruch.
    pub fn translate(&self, req: &uebersetzen::Request, w: impl std::io::Write) {
        let security = [
            ("Content-Security-Policy", CSP),
            ("X-Content-Type-Options", "nosniff"),
        ];
        if self
            .busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            let mut s = Stream::start(w, &security);
            s.send(&json!({ "art": "fehler", "schluessel": "ki-belegt", "text": self.tr("ki-belegt") }));
            s.finish();
            return;
        }
        struct Busy<'a>(&'a AtomicBool);
        impl Drop for Busy<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::SeqCst);
            }
        }
        let _busy = Busy(&self.busy);
        self.cancel.store(false, Ordering::SeqCst);
        let mut s = Stream::start(w, &security);
        let Some(target) = self.motor.target(&req.modell) else {
            s.send(&json!({ "art": "fehler", "schluessel": "fehler-nicht-geladen", "text": self.tr("fehler-nicht-geladen") }));
            s.finish();
            return;
        };
        let mut end = json!({ "art": "ende", "grund": "fertig" });
        for chunk in uebersetzen::chunks(&req.text, uebersetzen::CHUNK_CHARS) {
            let (lead, core, trail) = uebersetzen::split_space(&chunk);
            if !lead.is_empty() && !s.send(&chat::text(lead)) {
                self.cancel.store(true, Ordering::SeqCst);
            }
            if !core.is_empty() {
                let result = oai::chat(
                    &self.agent,
                    &target,
                    &req.messages(core),
                    req.params(),
                    &self.cancel,
                    |e| match e {
                        Event::Text(t) => s.send(&chat::text(&t)),
                        Event::Thinking => true,
                    },
                );
                match result {
                    Ok(End::Done) => {}
                    other => {
                        end = self.end_event(other);
                        break;
                    }
                }
            }
            if !trail.is_empty() {
                s.send(&chat::text(trail));
            }
            if self.cancel.load(Ordering::SeqCst) {
                end = json!({ "art": "ende", "grund": "abgebrochen" });
                break;
            }
        }
        s.send(&end);
        s.finish();
    }

    /// Beantwortet eine Chat-Anfrage gestreamt auf `w`.
    pub fn chat(&self, req: &chat::Request, w: impl std::io::Write) {
        let security = [
            ("Content-Security-Policy", CSP),
            ("X-Content-Type-Options", "nosniff"),
        ];
        // Eine Anfrage zur Zeit (llama-server rechnet ohnehin nur eine).
        if self
            .busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            let mut s = Stream::start(w, &security);
            s.send(&json!({ "art": "fehler", "schluessel": "ki-belegt", "text": self.tr("ki-belegt") }));
            s.finish();
            return;
        }
        struct Busy<'a>(&'a AtomicBool);
        impl Drop for Busy<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::SeqCst);
            }
        }
        let _busy = Busy(&self.busy);
        self.cancel.store(false, Ordering::SeqCst);
        let mut s = Stream::start(w, &security);
        let Some(target) = self.motor.target(&req.modell) else {
            s.send(&json!({ "art": "fehler", "schluessel": "fehler-nicht-geladen", "text": self.tr("fehler-nicht-geladen") }));
            s.finish();
            return;
        };
        let params = req.params();
        let ctx = self
            .models
            .iter()
            .find(|m| m.id == req.modell)
            .and_then(|m| m.info.context_length)
            .map_or(motor::CONTEXT, |c| c.min(motor::CONTEXT));
        // Wikipedia: Artikel suchen und als Zusatz zum Systemprompt mitgeben.
        let mut extra = None;
        if req.wiki {
            if let Some(w) = &self.wiki {
                let question = req.nachrichten.last().map_or("", |t| t.text.as_str());
                let found = w.lookup(question);
                if !found.is_empty() {
                    s.send(&json!({ "art": "quellen", "liste": found.iter().map(|a| json!({ "titel": a.title, "url": a.url })).collect::<Vec<_>>() }));
                    extra = Some(crate::wiki::context(&found));
                } else {
                    s.send(&json!({ "art": "hinweis", "schluessel": "hinweis-wiki-nichts" }));
                }
            }
        }
        let (messages, cut) = chat::messages(req, extra.as_deref(), ctx, params.max_tokens);
        if cut {
            s.send(&json!({ "art": "hinweis", "schluessel": "hinweis-verlauf-gekuerzt" }));
        }
        let mut thinking_sent = false;
        let result = oai::chat(
            &self.agent,
            &target,
            &messages,
            params,
            &self.cancel,
            |e| match e {
                Event::Text(t) => s.send(&chat::text(&t)),
                Event::Thinking => {
                    if thinking_sent {
                        true
                    } else {
                        thinking_sent = true;
                        s.send(&json!({ "art": "denkt" }))
                    }
                }
            },
        );
        let end = self.end_event(result);
        s.send(&end);
        s.finish();
    }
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

fn lizenzen(texts: &Texts, base: &str, models: &[Model], llama: Option<&str>) -> String {
    let mut modelle = String::new();
    if models.is_empty() {
        modelle.push_str(&format!(
            "<p>{}</p>",
            html(&texts.tr("lizenzen-keine-modelle"))
        ));
    } else {
        modelle.push_str("<ul class=\"liste\">");
        for m in models {
            let lic = match &m.info.license {
                Some(l) => texts.tr_args("lizenzen-modell-lizenz", &[("lizenz", Arg::from(l))]),
                None => texts.tr("lizenzen-modell-ohne"),
            };
            let file = m
                .path
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default();
            modelle.push_str(&format!(
                "<li><strong>{}</strong> <span class=\"wert\">{}</span><br><span class=\"neben\">{}</span>",
                html(&m.name),
                html(&file),
                html(&lic)
            ));
            if let Some(link) = &m.info.license_link {
                modelle.push_str(&format!(
                    " <span class=\"wert neben\">{}</span>",
                    html(link)
                ));
            }
            modelle.push_str("</li>");
        }
        modelle.push_str("</ul>");
    }
    let mut teile = String::from("<ul class=\"liste\">");
    for (name, version, license, purpose) in COMPONENTS {
        teile.push_str(&format!(
            "<li><strong>{}</strong> <span class=\"wert\">{}</span> · {} <span class=\"neben\">– {}</span></li>",
            html(name),
            html(version),
            html(license),
            html(purpose)
        ));
    }
    teile.push_str(&format!(
        "<li><strong>Funkloch KI</strong> <span class=\"wert\">{}</span> · MIT OR Apache-2.0</li></ul>",
        html(crate::VERSION)
    ));
    let volltexte = match llama {
        Some(t) => format!("<pre class=\"volltext\">{}</pre>", html(t)),
        None => format!(
            "<p class=\"neben\">{}</p>",
            html(&texts.tr("lizenzen-llama-fehlt"))
        ),
    };
    fill(LIZENZEN_TEMPLATE, texts, base)
        .replace("<!--modelle-->", &modelle)
        .replace("<!--teile-->", &teile)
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

/// Beantwortet Anfragen, bis der Server beendet wird (`unblock`).
pub fn serve(server: &tiny_http::Server, app: &App) {
    while let Ok(mut req) = server.recv() {
        let method = req.method().as_str().to_ascii_uppercase();
        let mut body = Vec::new();
        if method == "POST" {
            let _ = req.as_reader().take(MAX_BODY).read_to_end(&mut body);
        }
        let url = req.url().to_string();
        let route = app.route(&method, &url, &TinyHeaders(req.headers()), &body);
        match route {
            Route::Chat(chat) => {
                let w = req.into_writer();
                app.chat(&chat, w);
            }
            Route::Translate(tr) => {
                let w = req.into_writer();
                app.translate(&tr, w);
            }
            Route::Reply(reply) => {
                let reply = App::finish(reply);
                let status = tiny_http::StatusCode(reply.status);
                let len = reply.body.len();
                let headers: Vec<tiny_http::Header> = reply
                    .headers
                    .iter()
                    .filter_map(|(k, v)| {
                        tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()).ok()
                    })
                    .collect();
                let body: &[u8] = if method == "HEAD" { &[] } else { &reply.body };
                let resp = tiny_http::Response::new(status, headers, body, Some(len), None)
                    .with_chunked_threshold(usize::MAX);
                if let Err(e) = req.respond(resp) {
                    if e.kind() != std::io::ErrorKind::BrokenPipe
                        && e.kind() != std::io::ErrorKind::ConnectionReset
                    {
                        eprintln!("funkloch-ki: Antwort fehlgeschlagen: {e}");
                    }
                }
            }
        }
    }
}
