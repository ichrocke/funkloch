//! Der HTTP-Teil: Anfragen beantworten (ohne Netzwerkcode, gut testbar)
//! und die Anbindung an `tiny_http`. Aufbau wie bei den Notizen.
//!
//! Schutz:
//! - `Host` nur 127.0.0.1/localhost/[::1] mit eigenem Port (DNS-Rebinding).
//! - Schreibende Anfragen nur per `POST` mit passendem `Origin` (bzw.
//!   `Sec-Fetch-Site`) **und** dem Sitzungs-Token aus dem Formular (CSRF).
//! - Nur lesen: per `--nur-lesen` oder für eine Anfrage, wenn die Freigabe den
//!   Kopf `X-Funkloch-Nur-Lesen: 1` setzt (andere Geräte ohne Zugangscode).
//! - Entfernen nur direkt vom eigenen Rechner: Über die Freigabe kommt jede
//!   Anfrage mit `X-Forwarded-Host`/`-Proto` an (vom Browser gesetzte Werte
//!   verwirft die Freigabe).
//! - Strenge Content-Security-Policy, keine externen Ressourcen.
//! - Große Antworten (Dateien, lange Seiten) schickt je ein eigener Thread
//!   ([`MAX_SENDER`]): Ein Empfänger, der nicht liest, hält sonst einen der
//!   wenigen Arbeits-Threads fest.

use std::io::Read;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use funkloch_core::i18n::Arg;
use funkloch_core::theme::{self, Palette};
use serde_json::json;

use crate::ablage::{self, UploadFehler};
use crate::seiten::{self, Ctx};
use crate::speicher::{Brett, Fehler};
use crate::suche;
use crate::texte::{dekodieren, kodieren, paare, Texts};

/// Content-Security-Policy: nur eigene Dateien, Formulare nur an sich selbst.
pub const CSP: &str = "default-src 'none'; style-src 'self'; font-src 'self'; img-src 'self'; \
form-action 'self'; base-uri 'none'; frame-ancestors 'none'";

/// Größter angenommener Formular-Inhalt (Formular-Kodierung bläht bis zu 9× auf:
/// ein Zeichen aus 3 Byte UTF-8 wird zu `%XX%XX%XX`).
pub const MAX_FORMULAR: usize = 256 * 1024;

/// Antworten bis zu dieser Größe schickt der Arbeits-Thread selbst: Sie passen
/// immer in den Sendepuffer der Verbindung, das Senden kann also nicht hängen.
const KLEIN: usize = 16 * 1024;

/// Höchstens so viele große Antworten (Dateien, lange Seiten) werden gleichzeitig
/// gesendet; jede hat ihren eigenen Thread. Darüber: 503.
pub const MAX_SENDER: usize = 64;

/// Spielraum eines Uploads über die Dateigröße hinaus (Formularrahmen, Dateiname,
/// weitere Felder).
const UPLOAD_RAHMEN: u64 = 64 * 1024;

/// Kopf, mit dem die Freigabe meldet: Diese Anfrage kommt von einem anderen Gerät,
/// und das Modul ist ohne Zugangscode nur lesend freigegeben.
pub const NUR_LESEN_KOPF: &str = "X-Funkloch-Nur-Lesen";

/// Köpfe, an denen eine weitergeleitete Anfrage zu erkennen ist. Die Freigabe
/// setzt immer `X-Forwarded-Host` und `X-Forwarded-Proto`.
const WEITERGELEITET: &[&str] = &[
    "X-Forwarded-Host",
    "X-Forwarded-Proto",
    "X-Forwarded-For",
    "Forwarded",
    "X-Real-IP",
];

const CSS: &str = include_str!("../web/brett.css");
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

/// Eine Antwort.
#[derive(Debug)]
pub struct Antwort {
    /// HTTP-Status.
    pub status: u16,
    /// Kopfzeilen.
    pub kopf: Vec<(&'static str, String)>,
    /// Inhalt.
    pub inhalt: Vec<u8>,
    /// Statt `inhalt`: eine Datei der Ablage (Datei, Größe), wird gestreamt.
    pub datei: Option<(std::fs::File, u64)>,
}

impl Antwort {
    fn neu(status: u16, mime: &str, inhalt: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            kopf: vec![("Content-Type", mime.to_string())],
            inhalt: inhalt.into(),
            datei: None,
        }
    }

    fn html(status: u16, s: String) -> Self {
        Self::neu(status, "text/html; charset=utf-8", s).mit("Cache-Control", "no-store")
    }

    fn json(status: u16, v: &serde_json::Value) -> Self {
        Self::neu(
            status,
            "application/json",
            serde_json::to_vec(v).expect("JSON"),
        )
        .mit("Cache-Control", "no-store")
    }

    fn text(status: u16, s: &str) -> Self {
        Self::neu(status, "text/plain; charset=utf-8", s.as_bytes().to_vec())
    }

    fn weiter(ziel: String) -> Self {
        Self::neu(303, "text/plain; charset=utf-8", Vec::new()).mit("Location", ziel)
    }

    fn mit(mut self, name: &'static str, wert: impl Into<String>) -> Self {
        self.kopf.push((name, wert.into()));
        self
    }

    /// Wert einer Kopfzeile (für Tests).
    pub fn kopfzeile(&self, name: &str) -> Option<&str> {
        self.kopf
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Normalisiert das Pfadpräfix: `/`, `/brett/` → `""`, `/brett`.
pub fn normalize_base(base: &str) -> Result<String, String> {
    let trimmed = base.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Ok(String::new());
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
    Ok(format!("/{trimmed}"))
}

/// Erzeugt ein zufälliges Sitzungs-Token.
pub fn neues_token() -> String {
    let mut b = [0u8; 24];
    getrandom::fill(&mut b).expect("Zufallszahlen des Betriebssystems");
    hex::encode(b)
}

/// Vergleich ohne frühen Abbruch (Token).
fn gleich(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// Kam die Anfrage direkt (nicht über die Freigabe oder einen anderen Proxy)?
/// Das Modul lauscht nur auf Loopback und prüft `Host`: direkt heißt also
/// „vom eigenen Rechner“.
pub fn direkt(kopf: &dyn Headers) -> bool {
    WEITERGELEITET.iter().all(|k| kopf.get(k).is_none())
}

/// Wert eines Feldes aus Abfrage oder Formular.
pub fn feld<'a>(paare: &'a [(String, String)], name: &str) -> Option<&'a str> {
    paare
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

/// Eine zerlegte Anfrage (Pfad ohne Präfix, Abfrage, Rechte).
pub struct Ziel {
    /// Pfadteile (dekodiert, ohne Präfix).
    pub teile: Vec<String>,
    /// Abfrage-Paare.
    pub abfrage: Vec<(String, String)>,
    /// Schreiben gesperrt.
    pub nur_lesen: bool,
    /// Direkt vom eigenen Rechner.
    pub lokal: bool,
}

/// Alles, was zum Beantworten nötig ist.
pub struct App {
    brett: Brett,
    /// Sprache; jeder Arbeits-Thread lädt seine eigenen Texte (Fluent ist nicht `Sync`).
    lang: String,
    port: u16,
    basis: String,
    nur_lesen: bool,
    token: String,
    theme_css: String,
    favicon: String,
    /// Wird beendet (dann ist ein Fehler beim Annehmen kein Ausfall).
    endet: AtomicBool,
    /// Laufende Sende-Threads für große Antworten.
    sender: Arc<AtomicUsize>,
}

impl App {
    /// Baut die App. `basis` ist das normalisierte Präfix ([`normalize_base`]).
    pub fn new(brett: Brett, lang: &str, port: u16, basis: &str, nur_lesen: bool) -> Self {
        let th = theme::builtin();
        App {
            brett,
            lang: lang.to_string(),
            port,
            basis: basis.to_string(),
            nur_lesen,
            token: neues_token(),
            theme_css: theme::css(th),
            favicon: favicon(&th.light, &th.dark),
            endet: AtomicBool::new(false),
            sender: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Meldet, dass das Programm jetzt beendet wird (vor `Server::unblock`).
    pub fn beenden(&self) {
        self.endet.store(true, Ordering::SeqCst);
    }

    /// Lädt die Texte der eingestellten Sprache.
    pub fn texte(&self) -> Texts {
        Texts::load(&self.lang).0
    }

    /// Das Brett (zum Sperren beim Beenden).
    pub fn brett(&self) -> &Brett {
        &self.brett
    }

    fn ctx<'a>(&'a self, t: &'a Texts, z: &Ziel) -> Ctx<'a> {
        Ctx {
            t,
            basis: &self.basis,
            token: &self.token,
            nur_lesen: z.nur_lesen,
            lokal: z.lokal,
            grenzen: self.brett.grenzen(),
        }
    }

    /// Ist der Host-Kopf erlaubt? Schutz vor DNS-Rebinding.
    pub fn host_allowed(&self, host: Option<&str>) -> bool {
        let Some(host) = host.map(str::trim) else {
            return false;
        };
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
        port_ok
            && (name.eq_ignore_ascii_case("localhost")
                || name.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback()))
    }

    /// Kommt eine schreibende Anfrage von dieser Seite? `Origin` gegen `Host`
    /// bzw. `X-Forwarded-Host` (Freigabe); ohne `Origin` muss `Sec-Fetch-Site`
    /// (falls vorhanden) „same-origin“ sein. Das Token wird zusätzlich geprüft.
    fn herkunft_ok(&self, kopf: &dyn Headers) -> bool {
        if let Some(origin) = kopf.get("Origin") {
            let origin = origin.trim();
            let passt = |h: &str| {
                let h = h.trim();
                !h.is_empty()
                    && (origin.eq_ignore_ascii_case(&format!("http://{h}"))
                        || origin.eq_ignore_ascii_case(&format!("https://{h}")))
            };
            let host = kopf.get("Host");
            let weiter = kopf
                .get("X-Forwarded-Host")
                .map(|v| v.split(',').next().unwrap_or("").to_string());
            return host.as_deref().is_some_and(passt) || weiter.as_deref().is_some_and(passt);
        }
        match kopf.get("Sec-Fetch-Site") {
            Some(s) => matches!(s.trim(), "same-origin" | "none"),
            None => true,
        }
    }

    /// Darf eine schreibende Anfrage mit diesem Token durch?
    pub fn schreiben_erlaubt(&self, kopf: &dyn Headers, token: Option<&str>) -> bool {
        self.herkunft_ok(kopf) && token.is_some_and(|tk| gleich(tk, &self.token))
    }

    /// Zerlegt die Adresse. `Err`: fertige Fehlerantwort (Host, Kodierung).
    pub fn ziel(&self, t: &Texts, url: &str, kopf: &dyn Headers) -> Result<Ziel, Antwort> {
        let nur_lesen = self.nur_lesen || kopf.get(NUR_LESEN_KOPF).is_some_and(|v| v.trim() == "1");
        let lokal = direkt(kopf);
        let mut z = Ziel {
            teile: Vec::new(),
            abfrage: Vec::new(),
            nur_lesen,
            lokal,
        };
        if !self.host_allowed(kopf.get("Host").as_deref()) {
            return Err(Antwort::text(
                403,
                "Host nicht erlaubt / host not allowed\n",
            ));
        }
        let (pfad, abfrage) = url.split_once('?').unwrap_or((url, ""));
        let pfad = pfad.split('#').next().unwrap_or("");
        let mut teile = Vec::new();
        for roh in pfad.split('/').skip(1) {
            match dekodieren(roh, false) {
                Some(s) if !s.chars().any(char::is_control) => teile.push(s),
                _ => return Err(self.fehlerseite(t, &z, 400, "brett-fehler-anfrage")),
            }
        }
        while teile.last().is_some_and(String::is_empty) {
            teile.pop();
        }
        // Mit Pfadpräfix: Der Proxy entfernt es normalerweise; kommt es trotzdem
        // mit, wird es hier entfernt.
        if !self.basis.is_empty() {
            let praefix: Vec<&str> = self.basis.split('/').skip(1).collect();
            if teile.len() >= praefix.len() && teile.iter().zip(&praefix).all(|(a, b)| a == b) {
                teile.drain(..praefix.len());
            }
        }
        z.teile = teile;
        z.abfrage = paare(abfrage);
        Ok(z)
    }

    /// Beantwortet eine Anfrage (Formulare; Uploads siehe [`serve`]).
    pub fn handle(
        &self,
        t: &Texts,
        methode: &str,
        url: &str,
        kopf: &dyn Headers,
        koerper: &[u8],
    ) -> Antwort {
        let a = match self.ziel(t, url, kopf) {
            Ok(z) => self.route(t, methode, &z, kopf, koerper),
            Err(a) => a,
        };
        sicherheitskoepfe(a)
    }

    fn route(
        &self,
        t: &Texts,
        methode: &str,
        z: &Ziel,
        kopf: &dyn Headers,
        koerper: &[u8],
    ) -> Antwort {
        let teile: Vec<&str> = z.teile.iter().map(String::as_str).collect();
        match methode {
            "GET" | "HEAD" => self.lesen(t, z, &teile),
            "POST" => {
                if z.nur_lesen {
                    return self.fehlerseite(t, z, 403, "brett-fehler-nur-lesen");
                }
                let typ = kopf.get("Content-Type").unwrap_or_default();
                if !typ
                    .trim()
                    .to_ascii_lowercase()
                    .starts_with("application/x-www-form-urlencoded")
                {
                    return self.fehlerseite(t, z, 415, "brett-fehler-anfrage");
                }
                let Some(formular) = std::str::from_utf8(koerper).ok().map(paare) else {
                    return self.fehlerseite(t, z, 400, "brett-fehler-anfrage");
                };
                if !self.schreiben_erlaubt(kopf, feld(&formular, "token")) {
                    return self.fehlerseite(t, z, 403, "brett-fehler-sicherheit");
                }
                self.schreiben(t, z, &teile, &formular)
            }
            _ => Antwort::text(405, "Nur GET, HEAD und POST\n").mit("Allow", "GET, HEAD, POST"),
        }
    }

    fn fehlerseite(&self, t: &Texts, z: &Ziel, status: u16, schluessel: &str) -> Antwort {
        Antwort::html(status, seiten::fehler(&self.ctx(t, z), &t.tr(schluessel)))
    }

    fn lesen(&self, t: &Texts, z: &Ziel, teile: &[&str]) -> Antwort {
        let q = |name: &str| feld(&z.abfrage, name);
        let c = self.ctx(t, z);
        match teile {
            [] => {
                let m = if q("neu").is_some() {
                    seiten::meldung(&t.tr("brett-ausgehaengt"), false)
                } else if q("entfernt").is_some() {
                    seiten::meldung(&t.tr("brett-entfernt"), false)
                } else {
                    String::new()
                };
                Antwort::html(
                    200,
                    seiten::brett(&c, &self.brett.aushaenge(), &m, ("", "")),
                )
            }
            ["health"] => Antwort::json(
                200,
                &json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION"), "suche": 1 }),
            ),
            ["api", "search"] => {
                let max = funkloch_core::suche::limit(q("limit"));
                let v: Vec<_> = suche::suchen(&self.brett, t, q("q").unwrap_or(""), max)
                    .into_iter()
                    .map(|h| {
                        json!({
                            "title": h.title,
                            "snippet": h.snippet,
                            "url": c.url(h.pfad),
                            "art": h.art,
                        })
                    })
                    .collect();
                Antwort::json(200, &serde_json::Value::Array(v))
            }
            ["static", "theme.css"] => {
                Antwort::neu(200, "text/css; charset=utf-8", self.theme_css.as_bytes())
            }
            ["static", "brett.css"] => Antwort::neu(200, "text/css; charset=utf-8", CSS),
            ["static", "schriften", name] => match FONTS.iter().find(|(n, _, _)| n == name) {
                Some((_, typ, daten)) => Antwort::neu(200, typ, daten.to_vec()),
                None => self.fehlerseite(t, z, 404, "brett-fehler-seite"),
            },
            ["favicon.svg"] | ["favicon.ico"] => {
                Antwort::neu(200, "image/svg+xml", self.favicon.as_bytes())
            }
            ["ablage"] => {
                // Nur für Dateien, die es gibt: sonst ließe sich über die Adresse
                // beliebiger Text als Meldung der Seite ausgeben.
                let m = if let Some(n) = q("hochgeladen").filter(|n| self.brett.datei_vorhanden(n))
                {
                    seiten::meldung(
                        &t.tr_args("brett-hochgeladen", &[("name", Arg::from(n))]),
                        false,
                    )
                } else if q("entfernt").is_some() {
                    seiten::meldung(&t.tr("brett-entfernt"), false)
                } else {
                    String::new()
                };
                self.ablage_seite(t, z, 200, &m)
            }
            ["ablage", name] => match self.brett.datei_oeffnen(name) {
                Ok((f, len)) => herunterladen(name, f, len),
                Err(e) => {
                    Antwort::html(status_fuer(&e), seiten::fehler(&c, &self.fehlertext(t, &e)))
                }
            },
            _ => self.fehlerseite(t, z, 404, "brett-fehler-seite"),
        }
    }

    /// Meldung zu einem Schreibfehler.
    pub fn fehlertext(&self, t: &Texts, e: &Fehler) -> String {
        let g = self.brett.grenzen();
        match e {
            Fehler::Leer => t.tr("brett-fehler-leer"),
            Fehler::ZuLang => t.tr_args(
                "brett-fehler-zu-lang",
                &[("zeichen", Arg::from(g.max_zeichen))],
            ),
            Fehler::Voll => t.tr("brett-fehler-voll"),
            Fehler::NichtGefunden => t.tr("brett-fehler-nicht-gefunden"),
            Fehler::KeinPlatz => t.tr("brett-fehler-kein-platz"),
            Fehler::Io(io) => {
                eprintln!("funkloch-brett: Speichern fehlgeschlagen: {io}");
                t.tr_args(
                    "brett-fehler-speichern",
                    &[("grund", Arg::from(io.to_string()))],
                )
            }
        }
    }

    fn schreiben(
        &self,
        t: &Texts,
        z: &Ziel,
        teile: &[&str],
        formular: &[(String, String)],
    ) -> Antwort {
        let f = |name: &str| feld(formular, name);
        let c = self.ctx(t, z);
        match teile {
            ["aushang"] => {
                let (von, text) = (f("von").unwrap_or(""), f("text").unwrap_or(""));
                match self.brett.aushaengen(von, text) {
                    Ok(_) => Antwort::weiter(c.url("/?neu=1")),
                    Err(e) => {
                        // Seite mit Meldung, der Text bleibt im Formular.
                        let m = seiten::meldung(&self.fehlertext(t, &e), true);
                        Antwort::html(
                            status_fuer(&e),
                            seiten::brett(&c, &self.brett.aushaenge(), &m, (von, text)),
                        )
                    }
                }
            }
            ["aushang", id, "entfernen"] => {
                if !c.darf_entfernen() {
                    return self.fehlerseite(t, z, 403, "brett-fehler-nur-lokal");
                }
                match self.brett.aushang_entfernen(id) {
                    Ok(()) => Antwort::weiter(c.url("/?entfernt=1")),
                    Err(e) => {
                        Antwort::html(status_fuer(&e), seiten::fehler(&c, &self.fehlertext(t, &e)))
                    }
                }
            }
            ["ablage", name, "entfernen"] => {
                if !c.darf_entfernen() {
                    return self.fehlerseite(t, z, 403, "brett-fehler-nur-lokal");
                }
                match self.brett.datei_entfernen(name) {
                    Ok(()) => Antwort::weiter(c.url("/ablage?entfernt=1")),
                    Err(e) => {
                        Antwort::html(status_fuer(&e), seiten::fehler(&c, &self.fehlertext(t, &e)))
                    }
                }
            }
            _ => self.fehlerseite(t, z, 404, "brett-fehler-seite"),
        }
    }
}

impl App {
    fn ablage_seite(&self, t: &Texts, z: &Ziel, status: u16, meldung: &str) -> Antwort {
        let d = self.brett.dateien();
        Antwort::html(status, seiten::ablage(&self.ctx(t, z), &d, meldung))
    }

    /// Ist das der Upload (`POST …/ablage/hochladen`)? Der wird gestreamt.
    pub fn ist_upload(&self, t: &Texts, methode: &str, url: &str, kopf: &dyn Headers) -> bool {
        methode == "POST"
            && self
                .ziel(t, url, kopf)
                .is_ok_and(|z| z.teile == ["ablage", "hochladen"])
    }

    /// Nimmt einen Upload entgegen. Der Körper wird nur gelesen, wenn alle
    /// Prüfungen bestanden sind, und nie ganz in den Speicher geholt.
    /// Das Token steht in der Adresse (`?token=…`), damit es vor dem Körper
    /// geprüft werden kann.
    pub fn hochladen(
        &self,
        t: &Texts,
        url: &str,
        kopf: &dyn Headers,
        koerper: &mut dyn Read,
        laenge: Option<usize>,
    ) -> Antwort {
        let z = match self.ziel(t, url, kopf) {
            Ok(z) => z,
            Err(a) => return sicherheitskoepfe(a),
        };
        let a = (|| {
            if z.nur_lesen {
                return self.fehlerseite(t, &z, 403, "brett-fehler-nur-lesen");
            }
            let Some(grenze) = kopf
                .get("Content-Type")
                .as_deref()
                .and_then(ablage::boundary)
            else {
                return self.fehlerseite(t, &z, 415, "brett-fehler-anfrage");
            };
            if !self.schreiben_erlaubt(kopf, feld(&z.abfrage, "token")) {
                return self.fehlerseite(t, &z, 403, "brett-fehler-sicherheit");
            }
            let max = self.brett.grenzen().max_datei;
            // Formularrahmen und Dateiname brauchen einige hundert Byte.
            if laenge.is_some_and(|l| l as u64 > max + UPLOAD_RAHMEN) {
                let m = seiten::meldung(&self.upload_fehlertext(t, &UploadFehler::ZuGross), true);
                return self.ablage_seite(t, &z, 413, &m);
            }
            // Auch ohne Längenangabe (chunked) wird nie mehr gelesen: Sonst könnte
            // ein Formular aus endlos vielen kleinen Feldern den Thread festhalten.
            let mut begrenzt = koerper.take(max + UPLOAD_RAHMEN);
            match self.brett.hochladen(&mut begrenzt, &grenze) {
                Ok(name) => Antwort::weiter(
                    self.ctx(t, &z)
                        .url(&format!("/ablage?hochgeladen={}", kodieren(&name))),
                ),
                Err(e) => {
                    let status = match &e {
                        UploadFehler::KeineDatei | UploadFehler::Kaputt => 400,
                        UploadFehler::ZuGross => 413,
                        UploadFehler::Voll => 507,
                        UploadFehler::Speichern(f) => status_fuer(f),
                    };
                    let m = seiten::meldung(&self.upload_fehlertext(t, &e), true);
                    self.ablage_seite(t, &z, status, &m)
                }
            }
        })();
        sicherheitskoepfe(a)
    }

    fn upload_fehlertext(&self, t: &Texts, e: &UploadFehler) -> String {
        let g = self.brett.grenzen();
        match e {
            UploadFehler::KeineDatei => t.tr("brett-fehler-keine-datei"),
            UploadFehler::ZuGross => t.tr_args(
                "brett-fehler-datei-zu-gross",
                &[("groesse", Arg::from(ablage::groesse(g.max_datei)))],
            ),
            UploadFehler::Voll => t.tr_args(
                "brett-fehler-ablage-voll",
                &[("groesse", Arg::from(ablage::groesse(g.max_ablage)))],
            ),
            UploadFehler::Kaputt => t.tr("brett-fehler-abgebrochen"),
            UploadFehler::Speichern(f) => self.fehlertext(t, f),
        }
    }
}

/// Antwort zum Herunterladen: immer als Anhang, nie im Browser dargestellt
/// (fester Typ, `nosniff`, CSP mit `sandbox`) – auch nicht bei HTML oder SVG.
fn herunterladen(name: &str, f: std::fs::File, len: u64) -> Antwort {
    let ascii: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || " .-_()".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut a = Antwort::neu(200, "application/octet-stream", Vec::new())
        .mit(
            "Content-Disposition",
            format!(
                "attachment; filename=\"{ascii}\"; filename*=UTF-8''{}",
                kodieren(name)
            ),
        )
        .mit("Content-Security-Policy", "default-src 'none'; sandbox")
        .mit("Cache-Control", "no-store");
    a.datei = Some((f, len));
    a
}

/// HTTP-Status zu einem Schreibfehler.
pub fn status_fuer(e: &Fehler) -> u16 {
    match e {
        Fehler::Leer => 400,
        Fehler::ZuLang => 413,
        Fehler::Voll | Fehler::KeinPlatz => 507,
        Fehler::NichtGefunden => 404,
        Fehler::Io(_) => 500,
    }
}

/// Antwort auf eine zu große Anfrage (vor jeder weiteren Prüfung).
fn zu_gross() -> Antwort {
    sicherheitskoepfe(Antwort::text(413, "Anfrage zu groß\n"))
}

/// Antwort, wenn schon [`MAX_SENDER`] große Antworten unterwegs sind.
fn ausgelastet() -> Antwort {
    sicherheitskoepfe(
        Antwort::text(
            503,
            "Gerade ist zu viel los. Bitte gleich noch einmal versuchen.\n",
        )
        .mit("Retry-After", "5")
        .mit("Cache-Control", "no-store"),
    )
}

/// Sicherheitsköpfe für jede Antwort.
fn sicherheitskoepfe(mut a: Antwort) -> Antwort {
    if a.kopfzeile("Content-Security-Policy").is_none() {
        a.kopf.push(("Content-Security-Policy", CSP.to_string()));
    }
    for (k, v) in [
        ("X-Content-Type-Options", "nosniff"),
        // Nicht „no-referrer“: Dann schicken Browser bei Formularen `Origin: null`
        // und die Herkunftsprüfung lehnt jedes Speichern ab.
        ("Referrer-Policy", "same-origin"),
        ("X-Frame-Options", "DENY"),
        ("Cross-Origin-Resource-Policy", "same-origin"),
        ("Cross-Origin-Opener-Policy", "same-origin"),
    ] {
        a.kopf.push((k, v.to_string()));
    }
    if a.kopfzeile("Cache-Control").is_none() {
        a.kopf.push(("Cache-Control", "no-cache".into()));
    }
    a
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

/// Kopfzeilen einer Anfrage (kopiert, damit der Körper danach gelesen werden kann).
struct KopfListe(Vec<(String, String)>);

impl Headers for KopfListe {
    fn get(&self, name: &str) -> Option<String> {
        self.0
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    }
}

/// Liest einen ungewollten Körper begrenzt und verwirft ihn: Wird die
/// Verbindung mit ungelesenem Körper geschlossen, sieht der Browser (vor allem
/// unter Windows) einen Abbruch statt der Antwort.
fn verwerfen(req: &mut tiny_http::Request, hoechstens: u64) {
    let _ = std::io::copy(&mut req.as_reader().take(hoechstens), &mut std::io::sink());
}

/// Beantwortet Anfragen, bis der Server beendet wird (`unblock`).
pub fn serve(server: &tiny_http::Server, app: &App) {
    let t = app.texte();
    loop {
        let mut req = match server.recv() {
            Ok(req) => req,
            Err(e) => {
                // Beim Beenden normal. Sonst nimmt der Server nichts mehr an
                // (etwa: zu viele offene Dateien) und erholt sich nicht: lieber
                // sichtbar enden, als ohne lauschenden Server weiterzulaufen.
                if !app.endet.load(Ordering::SeqCst) {
                    eprintln!("funkloch-brett: Server nimmt nichts mehr an ({e}); beende");
                    let _sperre = app.brett.sperren();
                    std::process::exit(1);
                }
                return;
            }
        };
        let methode = req.method().as_str().to_ascii_uppercase();
        let url = req.url().to_string();
        let kopf = KopfListe(
            req.headers()
                .iter()
                .map(|h| {
                    (
                        h.field.as_str().as_str().to_string(),
                        h.value.as_str().to_string(),
                    )
                })
                .collect(),
        );
        if app.ist_upload(&t, &methode, &url, &kopf) {
            let laenge = req.body_length();
            let antwort = app.hochladen(&t, &url, &kopf, req.as_reader(), laenge);
            // Rest begrenzt lesen, damit der Browser die Antwort sieht.
            verwerfen(&mut req, 32 * 1024 * 1024);
            abgeben(req, antwort, &app.sender);
            continue;
        }
        let laenge = req.body_length().unwrap_or(0);
        let antwort = if laenge > MAX_FORMULAR {
            verwerfen(&mut req, MAX_FORMULAR as u64 * 4);
            zu_gross()
        } else {
            let mut koerper = Vec::new();
            let gelesen = req
                .as_reader()
                .take(MAX_FORMULAR as u64 + 1)
                .read_to_end(&mut koerper);
            if gelesen.is_err() {
                continue;
            }
            if koerper.len() > MAX_FORMULAR {
                zu_gross()
            } else {
                app.handle(&t, &methode, &url, &kopf, &koerper)
            }
        };
        abgeben(req, antwort, &app.sender);
    }
}

/// Zählt einen Sende-Thread, solange er läuft.
struct Platz(Arc<AtomicUsize>);

impl Drop for Platz {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Schickt die Antwort: Kleines sofort, Großes (Dateien, lange Seiten) in einem
/// eigenen Thread. tiny_http kennt kein Zeitlimit beim Senden; liest der
/// Empfänger nicht, hängt das Senden – das darf keinen Arbeits-Thread treffen.
fn abgeben(req: tiny_http::Request, antwort: Antwort, sender: &Arc<AtomicUsize>) {
    if antwort.datei.is_none() && antwort.inhalt.len() <= KLEIN {
        return senden(req, antwort);
    }
    let platz = Platz(Arc::clone(sender));
    if sender.fetch_add(1, Ordering::SeqCst) >= MAX_SENDER {
        drop(platz);
        return senden(req, ausgelastet());
    }
    // Startet der Thread nicht, fallen Anfrage und Platz weg (Verbindung zu).
    let gestartet = std::thread::Builder::new()
        .name("senden".into())
        .spawn(move || {
            let _platz = platz;
            senden(req, antwort);
        });
    if let Err(e) = gestartet {
        eprintln!("funkloch-brett: Thread startet nicht: {e}");
    }
}

fn senden(req: tiny_http::Request, antwort: Antwort) {
    let kopf: Vec<tiny_http::Header> = antwort
        .kopf
        .iter()
        .filter_map(|(k, v)| tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()).ok())
        .collect();
    let status = tiny_http::StatusCode(antwort.status);
    let ergebnis = match antwort.datei {
        Some((f, len)) => req.respond(
            tiny_http::Response::new(status, kopf, f, usize::try_from(len).ok(), None)
                .with_chunked_threshold(usize::MAX),
        ),
        None => {
            let len = antwort.inhalt.len();
            req.respond(
                tiny_http::Response::new(
                    status,
                    kopf,
                    std::io::Cursor::new(antwort.inhalt),
                    Some(len),
                    None,
                )
                .with_chunked_threshold(usize::MAX),
            )
        }
    };
    if let Err(e) = ergebnis {
        if e.kind() != std::io::ErrorKind::BrokenPipe
            && e.kind() != std::io::ErrorKind::ConnectionReset
        {
            eprintln!("funkloch-brett: Antwort fehlgeschlagen: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::Grenzen;

    const HOST: (&str, &str) = ("Host", "127.0.0.1:8123");
    const FORM: (&str, &str) = ("Content-Type", "application/x-www-form-urlencoded");
    const PROXY: (&str, &str) = ("X-Forwarded-Host", "funkloch.local:8080");

    fn app(nur_lesen: bool, basis: &str) -> (tempfile::TempDir, App) {
        let d = tempfile::tempdir().unwrap();
        let b = Brett::oeffnen(d.path().join("b"), Grenzen::default()).unwrap();
        (d, App::new(b, "de", 8123, basis, nur_lesen))
    }

    fn body(a: &Antwort) -> String {
        String::from_utf8(a.inhalt.clone()).unwrap()
    }

    #[test]
    fn host_und_praefix() {
        let (_d, a) = app(false, "");
        assert!(a.host_allowed(Some("localhost:8123")));
        assert!(!a.host_allowed(Some("evil.example:8123")));
        assert!(!a.host_allowed(Some("127.0.0.1:1")));
        assert_eq!(normalize_base("/brett/").unwrap(), "/brett");
        assert!(normalize_base("/../x").is_err());
    }

    #[test]
    fn csrf() {
        let (_d, a) = app(false, "");
        let t = a.texte();
        let gut = format!("text=Hallo&token={}", a.token);
        for (kopf, koerper) in [
            (vec![HOST, FORM], "text=Hallo".to_string()),
            (vec![HOST, FORM], "text=Hallo&token=abc".to_string()),
            (
                vec![HOST, FORM, ("Origin", "https://evil.example")],
                gut.clone(),
            ),
            (vec![HOST, FORM, ("Origin", "null")], gut.clone()),
            (
                vec![HOST, FORM, ("Sec-Fetch-Site", "cross-site")],
                gut.clone(),
            ),
        ] {
            let k: [(&str, &str); 3] = [kopf[0], kopf[1], *kopf.get(2).unwrap_or(&HOST)];
            assert_eq!(
                a.handle(&t, "POST", "/aushang", &k, koerper.as_bytes())
                    .status,
                403
            );
        }
        assert_eq!(
            a.handle(
                &t,
                "POST",
                "/aushang",
                &[HOST, ("Content-Type", "text/plain")],
                gut.as_bytes()
            )
            .status,
            415
        );
        assert!(a.brett.aushaenge().is_empty());
        let r = a.handle(
            &t,
            "POST",
            "/aushang",
            &[HOST, FORM, ("Origin", "http://127.0.0.1:8123")],
            gut.as_bytes(),
        );
        assert_eq!((r.status, r.kopfzeile("Location")), (303, Some("/?neu=1")));
        // Über die Freigabe: Origin passt zu X-Forwarded-Host.
        let r = a.handle(
            &t,
            "POST",
            "/aushang",
            &[HOST, FORM, ("Origin", "http://funkloch.local:8080"), PROXY],
            gut.as_bytes(),
        );
        assert_eq!(r.status, 303);
        assert_eq!(a.brett.aushaenge().len(), 2);
    }

    #[test]
    fn nur_lesen_kopf_und_entfernen_nur_lokal() {
        let (_d, a) = app(false, "/brett");
        let t = a.texte();
        let id = a.brett.aushaengen("", "Da").unwrap().id;
        let nl = (NUR_LESEN_KOPF, "1");
        let gut = format!("text=x&token={}", a.token);
        let r = a.handle(
            &t,
            "POST",
            "/brett/aushang",
            &[HOST, FORM, nl],
            gut.as_bytes(),
        );
        assert_eq!(r.status, 403);
        let seite = body(&a.handle(&t, "GET", "/brett/", &[HOST, PROXY, nl], b""));
        assert!(seite.contains("Da"));
        assert!(!seite.contains("<form") && !seite.contains("name=\"token\""));
        // Über die Freigabe mit Code: schreiben ja, entfernen nein.
        let seite = body(&a.handle(&t, "GET", "/brett/", &[HOST, PROXY], b""));
        assert!(seite.contains("action=\"/brett/aushang\""));
        assert!(!seite.contains("/entfernen"));
        let url = format!("/brett/aushang/{id}/entfernen");
        let tok = format!("token={}", a.token);
        let r = a.handle(&t, "POST", &url, &[HOST, FORM, PROXY], tok.as_bytes());
        assert_eq!(r.status, 403);
        let r = a.handle(
            &t,
            "POST",
            &url,
            &[HOST, FORM, ("X-Forwarded-Proto", "http")],
            tok.as_bytes(),
        );
        assert_eq!(r.status, 403);
        assert_eq!(a.brett.aushaenge().len(), 1);
        // Direkt vom Rechner: Knopf da, Entfernen geht.
        let seite = body(&a.handle(&t, "GET", "/brett/", &[HOST], b""));
        assert!(seite.contains(&url));
        let r = a.handle(&t, "POST", &url, &[HOST, FORM], tok.as_bytes());
        assert_eq!(r.status, 303);
        assert!(a.brett.aushaenge().is_empty());
    }

    #[test]
    fn html_bleibt_text_und_koepfe() {
        let (_d, a) = app(false, "");
        let t = a.texte();
        a.brett
            .aushaengen(
                "<b>Eva</b>",
                "<script>alert(1)</script> https://x.example/?a=\"1\"",
            )
            .unwrap();
        let r = a.handle(&t, "GET", "/", &[HOST], b"");
        let h = body(&r);
        assert!(h.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(h.contains("&lt;b&gt;Eva&lt;/b&gt;"));
        assert!(!h.contains("<script") && !h.contains("href=\"https://x.example"));
        let csp = r.kopfzeile("Content-Security-Policy").unwrap();
        assert!(csp.contains("default-src 'none'") && csp.contains("font-src 'self'"));
        assert_eq!(r.kopfzeile("X-Content-Type-Options"), Some("nosniff"));
        for url in [
            "/static/brett.css",
            "/static/theme.css",
            "/favicon.svg",
            "/health",
            "/static/schriften/barlow-400.woff2",
        ] {
            assert_eq!(a.handle(&t, "GET", url, &[HOST], b"").status, 200, "{url}");
        }
        assert_eq!(a.handle(&t, "GET", "/gibtsnicht", &[HOST], b"").status, 404);
        assert_eq!(a.handle(&t, "DELETE", "/", &[HOST], b"").status, 405);
    }

    /// Liefert endlos Formularfelder ohne Datei und zählt mit.
    struct Endlos(usize);
    impl Read for Endlos {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            const TEIL: &[u8] =
                b"--XyZ\r\nContent-Disposition: form-data; name=\"x\"\r\n\r\nwert\r\n";
            if self.0 > 256 * 1024 * 1024 {
                return Err(std::io::ErrorKind::Other.into());
            }
            let ab = self.0 % TEIL.len();
            let n = buf.len().min(TEIL.len() - ab);
            buf[..n].copy_from_slice(&TEIL[ab..ab + n]);
            self.0 += n;
            Ok(n)
        }
    }

    #[test]
    fn upload_ohne_laenge_liest_nicht_endlos() {
        let (_d, a) = app(false, "");
        let t = a.texte();
        let url = format!("/ablage/hochladen?token={}", a.token);
        let mut quelle = Endlos(0);
        let r = a.hochladen(
            &t,
            &url,
            &[HOST, ("Content-Type", "multipart/form-data; boundary=XyZ")],
            &mut quelle,
            None,
        );
        assert_eq!(r.status, 400);
        let max = a.brett.grenzen().max_datei + UPLOAD_RAHMEN;
        assert!(quelle.0 as u64 <= max, "{} Byte gelesen", quelle.0);
        assert!(a.brett.dateien().is_empty());
    }

    #[test]
    fn fehler_behalten_den_text() {
        let (_d, a) = app(false, "");
        let t = a.texte();
        let lang = "x".repeat(2001);
        let k = format!("von=Ina&text={lang}&token={}", a.token);
        let r = a.handle(&t, "POST", "/aushang", &[HOST, FORM], k.as_bytes());
        assert_eq!(r.status, 413);
        let h = body(&r);
        assert!(h.contains(&lang) && h.contains("value=\"Ina\"") && h.contains("2000"));
        let k = format!("text=+&token={}", a.token);
        assert_eq!(
            a.handle(&t, "POST", "/aushang", &[HOST, FORM], k.as_bytes())
                .status,
            400
        );
    }

    fn suche(a: &App, url: &str) -> (u16, serde_json::Value) {
        let r = a.handle(&a.texte(), "GET", url, &[HOST], b"");
        let v = serde_json::from_slice(&r.inhalt).unwrap_or(serde_json::Value::Null);
        (r.status, v)
    }

    fn mit_inhalt(basis: &str) -> (tempfile::TempDir, App) {
        let (d, a) = app(false, basis);
        a.brett
            .aushaengen("Jürgen", "Treffpunkt Feuerwehrhaus, Wasser mitbringen")
            .unwrap();
        a.brett.aushaengen("", "<b>Suppe</b> um 18 Uhr").unwrap();
        std::fs::write(
            a.brett.ordner().join("ablage").join("Müller Plan.pdf"),
            b"x",
        )
        .unwrap();
        (d, a)
    }

    #[test]
    fn suche_findet_aushaenge_und_dateien() {
        let (_d, a) = mit_inhalt("");
        let (status, v) = suche(&a, "/api/search?q=wasser");
        assert_eq!(status, 200);
        assert_eq!(
            v,
            serde_json::json!([{
                "title": "Aushang von Jürgen",
                "snippet": "Treffpunkt Feuerwehrhaus, Wasser mitbringen",
                "url": "/",
                "art": "aushang",
            }])
        );
        // Name des Verfassers zählt mit; Umlaute werden toleriert.
        assert_eq!(
            suche(&a, "/api/search?q=juergen")
                .1
                .as_array()
                .unwrap()
                .len(),
            1
        );
        // Mehrere Wörter: alle müssen vorkommen.
        assert_eq!(
            suche(&a, "/api/search?q=feuerwehrhaus+wasser")
                .1
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(suche(&a, "/api/search?q=feuerwehrhaus+suppe")
            .1
            .as_array()
            .unwrap()
            .is_empty());
        // Dateiname, mit Art und Ablage-Adresse.
        let (_, v) = suche(&a, "/api/search?q=mueller");
        assert_eq!(v[0]["title"], "Müller Plan.pdf");
        assert_eq!(v[0]["art"], "datei");
        assert_eq!(v[0]["url"], "/ablage");
        assert_eq!(v[0]["snippet"], "");
        // Nutzertext bleibt Klartext im JSON (keine HTML-Maskierung nötig, kein Umbau).
        let (_, v) = suche(&a, "/api/search?q=suppe");
        assert_eq!(v[0]["title"], "Aushang");
        assert_eq!(v[0]["snippet"], "<b>Suppe</b> um 18 Uhr");
    }

    #[test]
    fn suche_grenzen() {
        let (_d, a) = mit_inhalt("");
        for url in [
            "/api/search",
            "/api/search?q=",
            "/api/search?q=+++",
            "/api/search?q=nirgends",
        ] {
            let (status, v) = suche(&a, url);
            assert_eq!((status, v), (200, serde_json::json!([])), "{url}");
        }
        // limit: 1 begrenzt, 0 und Unsinn werden nie zum Fehler.
        assert_eq!(
            suche(&a, "/api/search?q=u&limit=1")
                .1
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            suche(&a, "/api/search?q=u&limit=0")
                .1
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(suche(&a, "/api/search?q=u&limit=abc").0, 200);
        assert_eq!(suche(&a, "/api/search?q=u&limit=99999").0, 200);
        // Sehr lange Anfrage wird gekürzt, nicht abgelehnt.
        let lang = "a".repeat(5000);
        assert_eq!(suche(&a, &format!("/api/search?q={lang}")).0, 200);
        // Gleiche Host-Regel wie überall; nur lesen (POST nicht erlaubt).
        let t = a.texte();
        let r = a.handle(
            &t,
            "GET",
            "/api/search?q=suppe",
            &[("Host", "evil.example")],
            b"",
        );
        assert_eq!(r.status, 403);
        let k = format!("token={}", a.token);
        assert_ne!(
            a.handle(
                &t,
                "POST",
                "/api/search?q=suppe",
                &[HOST, FORM],
                k.as_bytes()
            )
            .status,
            200
        );
    }

    #[test]
    fn suche_mit_praefix_und_health() {
        let (_d, a) = mit_inhalt("/brett");
        let (_, v) = suche(&a, "/api/search?q=suppe");
        assert_eq!(v[0]["url"], "/brett/");
        let (_, v) = suche(&a, "/brett/api/search?q=plan");
        assert_eq!(v[0]["url"], "/brett/ablage");
        let (_, h) = suche(&a, "/health");
        assert_eq!(h["suche"], 1);
        assert_eq!(h["status"], "ok");
    }
}
