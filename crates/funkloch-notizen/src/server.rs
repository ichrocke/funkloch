//! Der HTTP-Teil: Anfragen beantworten (ohne Netzwerkcode, gut testbar)
//! und die Anbindung an `tiny_http`.
//!
//! Schutz:
//! - `Host` nur 127.0.0.1/localhost/[::1] mit eigenem Port (DNS-Rebinding).
//! - Schreibende Anfragen nur per `POST` mit Formular-Kodierung, passendem
//!   `Origin` (bzw. `Sec-Fetch-Site`) **und** dem Sitzungs-Token aus dem
//!   Formular (CSRF: auch lokale Server können von Webseiten angesprochen
//!   werden). Fremde Seiten können das Token nicht lesen.
//! - Strenge Content-Security-Policy, keine externen Ressourcen.
//! - `--nur-lesen`: Alle schreibenden Wege sind serverseitig gesperrt.

use std::io::Read;
use std::net::IpAddr;

use funkloch_core::i18n::Arg;
use funkloch_core::theme::{self, Palette};
use serde_json::json;

use crate::seiten::{self, Ctx, Hinweis};
use crate::speicher::{Ablage, Fehler, MAX_GROESSE};
use crate::suche;
use crate::texte::{dekodieren, kodieren, paare, Texts};

/// Content-Security-Policy: nur eigene Dateien, Formulare nur an sich selbst.
pub const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
font-src 'self'; img-src 'self'; connect-src 'self'; form-action 'self'; base-uri 'none'; \
frame-ancestors 'none'";

/// Größter angenommener Anfrage-Inhalt (Formular-Kodierung bläht bis zu 3× auf).
/// Höchstzahl Treffer der öffentlichen Suche `/api/search` (Format 1, docs/suche.md).
pub const MAX_SUCHE: usize = 50;

pub const MAX_KOERPER: usize = MAX_GROESSE * 3 + 64 * 1024;

/// Kopf, mit dem die Freigabe meldet: Diese Anfrage kommt von einem anderen Gerät,
/// und das Modul ist ohne Zugangscode nur lesend freigegeben.
pub const NUR_LESEN_KOPF: &str = "X-Funkloch-Nur-Lesen";

const CSS: &str = include_str!("../web/notizen.css");
const JS: &str = include_str!("../web/notizen.js");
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
}

impl Antwort {
    fn neu(status: u16, mime: &str, inhalt: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            kopf: vec![("Content-Type", mime.to_string())],
            inhalt: inhalt.into(),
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

/// Normalisiert das Pfadpräfix: `/`, `/notizen` → `""`, `/notizen` (ohne
/// abschließenden Schrägstrich, leer = ohne Präfix).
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

/// Alles, was zum Beantworten nötig ist.
pub struct App {
    ablage: Ablage,
    /// Sprache; jeder Arbeits-Thread lädt seine eigenen Texte (Fluent ist nicht `Sync`).
    lang: String,
    port: u16,
    basis: String,
    nur_lesen: bool,
    token: String,
    ordner_anzeigen: bool,
    theme_css: String,
    favicon: String,
}

impl App {
    /// Baut die App. `basis` ist das normalisierte Präfix ([`normalize_base`]).
    pub fn new(ablage: Ablage, lang: &str, port: u16, basis: &str, nur_lesen: bool) -> Self {
        let th = theme::builtin();
        App {
            // Hinter einem Proxy (Präfix) könnte die Seite im Heimnetz zu sehen
            // sein: Der Pfad verrät Benutzernamen, also dann nicht zeigen.
            ordner_anzeigen: basis.is_empty(),
            ablage,
            lang: lang.to_string(),
            port,
            basis: basis.to_string(),
            nur_lesen,
            token: neues_token(),
            theme_css: theme::css(th),
            favicon: favicon(&th.light, &th.dark),
        }
    }

    /// Lädt die Texte der eingestellten Sprache.
    pub fn texte(&self) -> Texts {
        Texts::load(&self.lang).0
    }

    /// Die Ablage (zum Sperren beim Beenden).
    pub fn ablage(&self) -> &Ablage {
        &self.ablage
    }

    fn ctx<'a>(&'a self, t: &'a Texts) -> Ctx<'a> {
        self.ctx_mit(t, self.nur_lesen)
    }

    /// Wie [`Self::ctx`], mit eigener Angabe zu „nur lesen“ (für diese Anfrage).
    fn ctx_mit<'a>(&'a self, t: &'a Texts, nur_lesen: bool) -> Ctx<'a> {
        Ctx {
            t,
            basis: &self.basis,
            token: &self.token,
            nur_lesen,
        }
    }

    /// Ist der Host-Kopf erlaubt? Schutz vor DNS-Rebinding: Webseiten aus dem
    /// Internet können sonst über einen eigenen Namen auf 127.0.0.1 zugreifen.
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

    /// Kommt eine schreibende Anfrage von dieser Seite? Geprüft wird `Origin`
    /// gegen `Host` (bzw. den vom Freigabe-Modul gesetzten `X-Forwarded-Host`);
    /// ohne `Origin` muss `Sec-Fetch-Site` (falls vorhanden) „same-origin“ sein.
    /// Das Token wird zusätzlich immer geprüft.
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

    /// Beantwortet eine Anfrage.
    pub fn handle(
        &self,
        t: &Texts,
        methode: &str,
        url: &str,
        kopf: &dyn Headers,
        koerper: &[u8],
    ) -> Antwort {
        let mut a = self.route(t, methode, url, kopf, koerper);
        for (k, v) in [
            ("Content-Security-Policy", CSP),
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

    fn route(
        &self,
        t: &Texts,
        methode: &str,
        url: &str,
        kopf: &dyn Headers,
        koerper: &[u8],
    ) -> Antwort {
        if !self.host_allowed(kopf.get("Host").as_deref()) {
            return Antwort::text(403, "Host nicht erlaubt / host not allowed\n");
        }
        let (pfad, abfrage) = url.split_once('?').unwrap_or((url, ""));
        let pfad = pfad.split('#').next().unwrap_or("");
        let mut teile = Vec::new();
        for roh in pfad.split('/').skip(1) {
            match dekodieren(roh, false) {
                Some(s) if !s.chars().any(char::is_control) => teile.push(s),
                _ => return self.fehlerseite(t, 400, "notizen-fehler-anfrage"),
            }
        }
        while teile.len() > 1 && teile.last().is_some_and(String::is_empty) {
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
        let teile: Vec<&str> = teile.iter().map(String::as_str).collect();
        let abfrage = paare(abfrage);
        // Nur lesen: per Befehlszeile für alle, oder für diese Anfrage, wenn die
        // Freigabe es meldet (schreibendes Modul ohne Zugangscode, andere Geräte).
        // Die Freigabe verwirft den Kopf vom Browser und setzt ihn selbst; auf
        // Loopback kann ihn jeder setzen, hier sperrt er nur (kein Sicherheitsrisiko).
        let nur_lesen = self.nur_lesen || kopf.get(NUR_LESEN_KOPF).is_some_and(|v| v.trim() == "1");
        match methode {
            "GET" | "HEAD" => self.lesen(t, &teile, &abfrage, nur_lesen),
            "POST" => {
                if nur_lesen {
                    return self.fehlerseite(t, 403, "notizen-fehler-nur-lesen");
                }
                let typ = kopf.get("Content-Type").unwrap_or_default();
                if !typ
                    .trim()
                    .to_ascii_lowercase()
                    .starts_with("application/x-www-form-urlencoded")
                {
                    return self.fehlerseite(t, 415, "notizen-fehler-anfrage");
                }
                let Some(formular) = std::str::from_utf8(koerper).ok().map(paare) else {
                    return self.fehlerseite(t, 400, "notizen-fehler-anfrage");
                };
                let token_ok = feld(&formular, "token").is_some_and(|tk| gleich(tk, &self.token));
                let herkunft_ok = self.herkunft_ok(kopf);
                if herkunft_ok && !token_ok {
                    // Eigene Seite, aber altes Token (Modul wurde neu gestartet):
                    // Nichts schreiben, aber den Text auch nicht verlieren.
                    if let Some(a) = self.veraltet(t, &teile, &formular) {
                        return a;
                    }
                }
                if !herkunft_ok || !token_ok {
                    return self.fehlerseite(t, 403, "notizen-fehler-sicherheit");
                }
                self.schreiben(t, &teile, &formular)
            }
            _ => Antwort::text(405, "Nur GET, HEAD und POST\n").mit("Allow", "GET, HEAD, POST"),
        }
    }

    /// Formular mit altem Token: Neue Notiz oder Bearbeiten noch einmal zeigen,
    /// mit dem mitgeschickten Text und frischem Token. Die alte Fassungskennung
    /// bleibt, damit inzwischen erfolgte Änderungen weiter erkannt werden.
    fn veraltet(
        &self,
        t: &Texts,
        teile: &[&str],
        formular: &[(String, String)],
    ) -> Option<Antwort> {
        if feld(formular, "js") == Some("1") {
            return None;
        }
        let c = self.ctx(t);
        let m = t.tr("notizen-fehler-veraltet");
        let titel = feld(formular, "titel").unwrap_or("");
        let text = feld(formular, "text").unwrap_or("");
        let seite = match teile {
            ["neu"] => seiten::neu(&c, titel, text, Some(&m)),
            ["notiz", id, "speichern"] => match self.ablage.lesen(id) {
                Ok(mut n) => {
                    n.fassung = feld(formular, "fassung").unwrap_or("").to_string();
                    seiten::bearbeiten(&c, &n, Some((titel, text)), false, Some(&m))
                }
                Err(_) => seiten::neu(&c, titel, text, Some(&m)),
            },
            _ => return None,
        };
        Some(Antwort::html(403, seite))
    }

    fn fehlerseite(&self, t: &Texts, status: u16, schluessel: &str) -> Antwort {
        Antwort::html(status, seiten::fehler(&self.ctx(t), &t.tr(schluessel)))
    }

    fn nicht_gefunden(&self, t: &Texts) -> Antwort {
        self.fehlerseite(t, 404, "notizen-fehler-nicht-gefunden")
    }

    fn lesen(
        &self,
        t: &Texts,
        teile: &[&str],
        abfrage: &[(String, String)],
        nur_lesen: bool,
    ) -> Antwort {
        let q = |name: &str| feld(abfrage, name);
        let c = self.ctx_mit(t, nur_lesen);
        let gesperrt = || self.fehlerseite(t, 403, "notizen-fehler-nur-lesen");
        match teile {
            [] | [""] => {
                let suche = q("q").unwrap_or("").trim();
                let alle = self.ablage.liste();
                let treffer =
                    (!suche.is_empty()).then(|| suche::suchen(&self.ablage, suche, usize::MAX));
                let hinweis = if let Some(id) = q("geloescht") {
                    self.ablage
                        .lesen_im_korb(id)
                        .ok()
                        .map(|n| Hinweis::Geloescht(id.to_string(), n.titel))
                } else if let Some(id) = q("wiederhergestellt") {
                    self.ablage
                        .lesen(id)
                        .ok()
                        .map(|n| Hinweis::Wiederhergestellt(n.titel))
                } else {
                    None
                };
                let ordner = self.ablage.ordner().display().to_string();
                Antwort::html(
                    200,
                    seiten::liste(
                        &c,
                        &alle,
                        treffer.as_deref(),
                        suche,
                        self.ablage.papierkorb().len(),
                        self.ordner_anzeigen.then_some(ordner.as_str()),
                        hinweis.as_ref(),
                    ),
                )
            }
            ["health"] => Antwort::json(
                200,
                &json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION"), "suche": 1 }),
            ),
            // `/api/search`: einheitliche Suche (Format 1, docs/suche.md), höchstens
            // 50 Treffer. `/api/filter`: dasselbe für die eigene Oberfläche, die
            // alle Treffer zum Filtern der Liste braucht (bis 5000).
            ["api", route @ ("search" | "filter")] => {
                let (standard, hoechst) = if *route == "search" {
                    (20usize, MAX_SUCHE)
                } else {
                    (50, 5000)
                };
                let max = q("limit")
                    .and_then(|l| l.parse().ok())
                    .unwrap_or(standard)
                    .clamp(1, hoechst);
                let frage: String = q("q").unwrap_or("").chars().take(200).collect();
                let treffer = suche::suchen(&self.ablage, &frage, max);
                let v: Vec<_> = treffer
                    .iter()
                    .map(|t| {
                        json!({
                            "title": t.eintrag.titel.chars().take(200).collect::<String>(),
                            "snippet": t.ausschnitt.chars().take(300).collect::<String>(),
                            "url": c.notiz_url(&t.eintrag.id, ""),
                            "art": "notiz",
                        })
                    })
                    .collect();
                Antwort::json(200, &serde_json::Value::Array(v))
            }
            ["static", "theme.css"] => {
                Antwort::neu(200, "text/css; charset=utf-8", self.theme_css.as_bytes())
            }
            ["static", "notizen.css"] => Antwort::neu(200, "text/css; charset=utf-8", CSS),
            ["static", "schriften", name] => match FONTS.iter().find(|(n, _, _)| n == name) {
                Some((_, typ, daten)) => Antwort::neu(200, typ, daten.to_vec()),
                None => self.fehlerseite(t, 404, "notizen-fehler-seite"),
            },
            ["static", "notizen.js"] => Antwort::neu(200, "text/javascript; charset=utf-8", JS),
            ["favicon.svg"] | ["favicon.ico"] => {
                Antwort::neu(200, "image/svg+xml", self.favicon.as_bytes())
            }
            ["neu"] => {
                if nur_lesen {
                    return gesperrt();
                }
                let (titel, text) = seiten::vorlage_felder(t, q("vorlage").unwrap_or(""));
                Antwort::html(200, seiten::neu(&c, &titel, &text, None))
            }
            ["notiz", id] => match self.ablage.lesen(id) {
                Ok(n) => {
                    let h = q("gespeichert").map(|_| Hinweis::Gespeichert);
                    Antwort::html(200, seiten::ansicht(&c, &n, h.as_ref()))
                }
                Err(e) => self.lesefehler(t, &e),
            },
            ["notiz", id, "datei"] => match self.ablage.roh(id) {
                Ok(daten) => herunterladen(id, daten),
                Err(e) => self.lesefehler(t, &e),
            },
            ["notiz", id, aktion @ ("bearbeiten" | "umbenennen" | "loeschen")] => {
                if nur_lesen {
                    return gesperrt();
                }
                match self.ablage.lesen(id) {
                    Ok(n) => Antwort::html(
                        200,
                        match *aktion {
                            "bearbeiten" if !n.utf8 => {
                                seiten::fehler(&c, &t.tr("notizen-kein-utf8"))
                            }
                            "bearbeiten" => seiten::bearbeiten(&c, &n, None, false, None),
                            "umbenennen" => seiten::umbenennen(&c, &n),
                            _ => seiten::loeschen_frage(&c, &n),
                        },
                    ),
                    Err(e) => self.lesefehler(t, &e),
                }
            }
            ["papierkorb"] => {
                let h = q("geleert").map(|_| Hinweis::Geleert);
                Antwort::html(
                    200,
                    seiten::papierkorb(&c, &self.ablage.papierkorb(), h.as_ref()),
                )
            }
            ["papierkorb", "leeren"] => {
                if nur_lesen {
                    return gesperrt();
                }
                Antwort::html(
                    200,
                    seiten::leeren_frage(&c, self.ablage.papierkorb().len()),
                )
            }
            ["papierkorb", id] => match self.ablage.lesen_im_korb(id) {
                Ok(n) => Antwort::html(200, seiten::korb_ansicht(&c, &n)),
                Err(e) => self.lesefehler(t, &e),
            },
            _ => self.fehlerseite(t, 404, "notizen-fehler-seite"),
        }
    }

    fn lesefehler(&self, t: &Texts, e: &Fehler) -> Antwort {
        match e {
            Fehler::NichtGefunden => self.nicht_gefunden(t),
            Fehler::ZuGross => self.fehlerseite(t, 413, "notizen-fehler-zu-gross"),
            e => {
                eprintln!("funkloch-notizen: Lesen fehlgeschlagen: {e}");
                let m = t.tr_args(
                    "notizen-fehler-lesen",
                    &[("grund", Arg::from(e.to_string()))],
                );
                Antwort::html(500, seiten::fehler(&self.ctx(t), &m))
            }
        }
    }

    fn schreibfehler_text(&self, t: &Texts, e: &Fehler) -> String {
        match e {
            Fehler::ZuGross => t.tr("notizen-fehler-zu-gross"),
            Fehler::KeinUtf8 => t.tr("notizen-kein-utf8"),
            Fehler::NichtGefunden => t.tr("notizen-fehler-nicht-gefunden"),
            Fehler::Konflikt => t.tr("notizen-konflikt"),
            Fehler::Io(io) => {
                eprintln!("funkloch-notizen: Speichern fehlgeschlagen: {io}");
                t.tr_args(
                    "notizen-fehler-speichern",
                    &[("grund", Arg::from(io.to_string()))],
                )
            }
        }
    }

    fn schreiben(&self, t: &Texts, teile: &[&str], formular: &[(String, String)]) -> Antwort {
        let f = |name: &str| feld(formular, name);
        let c = self.ctx(t);
        match teile {
            ["neu"] => {
                let titel = f("titel").unwrap_or("").trim();
                let titel = if titel.is_empty() {
                    t.tr("notizen-neu")
                } else {
                    titel.to_string()
                };
                let text = f("text").unwrap_or("");
                match self.ablage.anlegen(&titel, text) {
                    Ok(n) => Antwort::weiter(c.notiz_url(&n.id, "")),
                    Err(e) => {
                        let m = self.schreibfehler_text(t, &e);
                        Antwort::html(status_fuer(&e), seiten::neu(&c, &titel, text, Some(&m)))
                    }
                }
            }
            ["notiz", id, "speichern"] => self.speichern(t, id, formular),
            ["notiz", id, "umbenennen"] => {
                let titel = f("titel").unwrap_or("").trim();
                if titel.is_empty() {
                    return Antwort::weiter(c.notiz_url(id, ""));
                }
                match self.ablage.umbenennen(id, f("fassung"), titel) {
                    Ok(n) => Antwort::weiter(c.notiz_url(&n.id, "")),
                    Err(e) => {
                        let m = self.schreibfehler_text(t, &e);
                        Antwort::html(status_fuer(&e), seiten::fehler(&c, &m))
                    }
                }
            }
            ["notiz", id, "loeschen"] => match self.ablage.loeschen(id) {
                Ok(korb_id) => {
                    Antwort::weiter(c.url(&format!("/?geloescht={}", kodieren(&korb_id))))
                }
                Err(e) => {
                    let m = self.schreibfehler_text(t, &e);
                    Antwort::html(status_fuer(&e), seiten::fehler(&c, &m))
                }
            },
            ["papierkorb", id, "wiederherstellen"] => match self.ablage.wiederherstellen(id) {
                Ok(neu) => {
                    Antwort::weiter(c.url(&format!("/?wiederhergestellt={}", kodieren(&neu))))
                }
                Err(e) => {
                    let m = self.schreibfehler_text(t, &e);
                    Antwort::html(status_fuer(&e), seiten::fehler(&c, &m))
                }
            },
            ["papierkorb", "leeren"] => {
                if f("bestaetigt") != Some("ja") {
                    return self.fehlerseite(t, 400, "notizen-fehler-anfrage");
                }
                match self.ablage.papierkorb_leeren() {
                    Ok(_) => Antwort::weiter(c.url("/papierkorb?geleert=1")),
                    Err(e) => {
                        let m = self.schreibfehler_text(t, &e);
                        Antwort::html(status_fuer(&e), seiten::fehler(&c, &m))
                    }
                }
            }
            _ => self.fehlerseite(t, 404, "notizen-fehler-seite"),
        }
    }

    /// Speichern aus dem Formular oder (mit `js=1`) vom Skript.
    fn speichern(&self, t: &Texts, id: &str, formular: &[(String, String)]) -> Antwort {
        let f = |name: &str| feld(formular, name);
        let c = self.ctx(t);
        let js = f("js") == Some("1");
        let fassung = f("fassung").unwrap_or("");
        let text = f("text").unwrap_or("");
        let titel_feld = f("titel").unwrap_or("").trim().to_string();
        let titel = if titel_feld.is_empty() {
            match self.ablage.lesen(id) {
                Ok(n) => n.titel,
                Err(_) => t.tr("notizen-neu"),
            }
        } else {
            titel_feld
        };
        match self.ablage.speichern(id, fassung, &titel, text) {
            Ok(n) if js => Antwort::json(
                200,
                &json!({
                    "ok": true,
                    "id": n.id,
                    "fassung": n.fassung,
                    "titel": n.titel,
                    "url": c.notiz_url(&n.id, ""),
                    "speichern": c.notiz_url(&n.id, "/speichern"),
                    "bearbeiten": c.notiz_url(&n.id, "/bearbeiten"),
                }),
            ),
            Ok(n) => Antwort::weiter(c.notiz_url(&n.id, "?gespeichert=1")),
            Err(e) if js => {
                let grund = match e {
                    Fehler::Konflikt => "konflikt",
                    Fehler::NichtGefunden => "weg",
                    _ => "fehler",
                };
                Antwort::json(
                    status_fuer(&e),
                    &json!({ "ok": false, "grund": grund, "meldung": self.schreibfehler_text(t, &e) }),
                )
            }
            Err(Fehler::Konflikt) => match self.ablage.lesen(id) {
                // Aktuelle Fassung laden, eigene Fassung im Formular behalten.
                Ok(aktuell) => Antwort::html(
                    409,
                    seiten::bearbeiten(&c, &aktuell, Some((&titel, text)), true, None),
                ),
                Err(_) => self.als_neu_anbieten(t, &titel, text),
            },
            // Notiz inzwischen gelöscht/umbenannt: Text nicht verlieren.
            Err(Fehler::NichtGefunden) => self.als_neu_anbieten(t, &titel, text),
            Err(e) => {
                let m = self.schreibfehler_text(t, &e);
                match self.ablage.lesen(id) {
                    Ok(n) => Antwort::html(
                        status_fuer(&e),
                        seiten::bearbeiten(&c, &n, Some((&titel, text)), false, Some(&m)),
                    ),
                    Err(_) => {
                        Antwort::html(status_fuer(&e), seiten::neu(&c, &titel, text, Some(&m)))
                    }
                }
            }
        }
    }

    fn als_neu_anbieten(&self, t: &Texts, titel: &str, text: &str) -> Antwort {
        let m = t.tr("notizen-fehler-weg");
        Antwort::html(404, seiten::neu(&self.ctx(t), titel, text, Some(&m)))
    }
}

/// Wert eines Feldes aus Abfrage oder Formular.
fn feld<'a>(paare: &'a [(String, String)], name: &str) -> Option<&'a str> {
    paare
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

fn status_fuer(e: &Fehler) -> u16 {
    match e {
        Fehler::NichtGefunden => 404,
        Fehler::Konflikt | Fehler::KeinUtf8 => 409,
        Fehler::ZuGross => 413,
        Fehler::Io(_) => 500,
    }
}

/// Antwort zum Herunterladen einer Notiz-Datei.
fn herunterladen(id: &str, daten: Vec<u8>) -> Antwort {
    let ascii: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || " .-_()".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    Antwort::neu(200, "text/markdown; charset=utf-8", daten)
        .mit(
            "Content-Disposition",
            format!(
                "attachment; filename=\"{ascii}\"; filename*=UTF-8''{}",
                kodieren(id)
            ),
        )
        .mit("Cache-Control", "no-store")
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
    let t = app.texte();
    while let Ok(mut req) = server.recv() {
        let methode = req.method().as_str().to_ascii_uppercase();
        let laenge = req.body_length().unwrap_or(0);
        let antwort = if laenge > MAX_KOERPER {
            // Begrenzt verwerfen: Wird die Verbindung mit ungelesenem Körper
            // geschlossen, sieht der Browser unter Windows einen Abbruch (RST).
            let _ = std::io::copy(
                &mut req.as_reader().take(MAX_KOERPER as u64 * 2),
                &mut std::io::sink(),
            );
            Antwort::text(413, "Anfrage zu groß\n")
        } else {
            let mut koerper = Vec::new();
            let gelesen = req
                .as_reader()
                .take(MAX_KOERPER as u64 + 1)
                .read_to_end(&mut koerper);
            if gelesen.is_err() {
                continue;
            }
            if koerper.len() > MAX_KOERPER {
                Antwort::text(413, "Anfrage zu groß\n")
            } else {
                let url = req.url().to_string();
                app.handle(&t, &methode, &url, &TinyHeaders(req.headers()), &koerper)
            }
        };
        let kopf: Vec<tiny_http::Header> = antwort
            .kopf
            .iter()
            .filter_map(|(k, v)| tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()).ok())
            .collect();
        let len = antwort.inhalt.len();
        let r = tiny_http::Response::new(
            tiny_http::StatusCode(antwort.status),
            kopf,
            std::io::Cursor::new(antwort.inhalt),
            Some(len),
            None,
        )
        .with_chunked_threshold(usize::MAX);
        if let Err(e) = req.respond(r) {
            if e.kind() != std::io::ErrorKind::BrokenPipe
                && e.kind() != std::io::ErrorKind::ConnectionReset
            {
                eprintln!("funkloch-notizen: Antwort fehlgeschlagen: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: (&str, &str) = ("Host", "127.0.0.1:8123");
    const FORM: (&str, &str) = ("Content-Type", "application/x-www-form-urlencoded");

    fn app(nur_lesen: bool, basis: &str) -> (tempfile::TempDir, App) {
        let d = tempfile::tempdir().unwrap();
        let ab = Ablage::oeffnen(d.path().join("n")).unwrap();
        (d, App::new(ab, "de", 8123, basis, nur_lesen))
    }

    fn body(a: &Antwort) -> String {
        String::from_utf8(a.inhalt.clone()).unwrap()
    }

    #[test]
    fn host_check() {
        let (_d, a) = app(false, "");
        for ok in [
            "127.0.0.1:8123",
            "localhost:8123",
            "[::1]:8123",
            "127.0.0.2:8123",
        ] {
            assert!(a.host_allowed(Some(ok)), "{ok}");
        }
        for bad in [
            "evil.example:8123",
            "127.0.0.1:9999",
            "127.0.0.1",
            "192.168.1.5:8123",
            "localhost.evil.example:8123",
            "",
        ] {
            assert!(!a.host_allowed(Some(bad)), "{bad}");
        }
        assert!(!a.host_allowed(None));
    }

    #[test]
    fn base_paths() {
        assert_eq!(normalize_base("/").unwrap(), "");
        assert_eq!(normalize_base("/notizen/").unwrap(), "/notizen");
        assert!(normalize_base("/../x").is_err());
        assert!(normalize_base("/\"><script>").is_err());
    }

    #[test]
    fn csrf_und_herkunft() {
        let (_d, a) = app(false, "");
        let tok = format!("titel=Test&text=x&token={}", a.token);
        // Ohne Token
        let r = a.handle(&a.texte(), "POST", "/neu", &[HOST, FORM], b"titel=x&text=y");
        assert_eq!(r.status, 403);
        // Falsches Token
        let r = a.handle(
            &a.texte(),
            "POST",
            "/neu",
            &[HOST, FORM],
            b"titel=x&token=abc",
        );
        assert_eq!(r.status, 403);
        // Fremder Origin trotz Token
        let r = a.handle(
            &a.texte(),
            "POST",
            "/neu",
            &[HOST, FORM, ("Origin", "https://evil.example")],
            tok.as_bytes(),
        );
        assert_eq!(r.status, 403);
        let r = a.handle(
            &a.texte(),
            "POST",
            "/neu",
            &[HOST, FORM, ("Origin", "null")],
            tok.as_bytes(),
        );
        assert_eq!(r.status, 403);
        // Cross-Site ohne Origin
        let r = a.handle(
            &a.texte(),
            "POST",
            "/neu",
            &[HOST, FORM, ("Sec-Fetch-Site", "cross-site")],
            tok.as_bytes(),
        );
        assert_eq!(r.status, 403);
        // Falscher Inhaltstyp
        let r = a.handle(
            &a.texte(),
            "POST",
            "/neu",
            &[HOST, ("Content-Type", "text/plain")],
            tok.as_bytes(),
        );
        assert_eq!(r.status, 415);
        assert!(a.ablage.liste().is_empty());
        // Richtig: eigener Origin + Token
        let r = a.handle(
            &a.texte(),
            "POST",
            "/neu",
            &[HOST, FORM, ("Origin", "http://127.0.0.1:8123")],
            tok.as_bytes(),
        );
        assert_eq!(r.status, 303);
        assert_eq!(r.kopfzeile("Location"), Some("/notiz/Test.md"));
        // Hinter dem Proxy: Origin passt zu X-Forwarded-Host.
        let r = a.handle(
            &a.texte(),
            "POST",
            "/neu",
            &[
                HOST,
                FORM,
                ("Origin", "http://funkloch.local:8080"),
                ("X-Forwarded-Host", "funkloch.local:8080"),
            ],
            tok.as_bytes(),
        );
        assert_eq!(r.status, 303);
        // PUT/DELETE gibt es nicht.
        assert_eq!(
            a.handle(&a.texte(), "DELETE", "/notiz/Test.md", &[HOST], b"")
                .status,
            405
        );
    }

    #[test]
    fn nur_lesen_kopf_der_freigabe_sperrt_diese_anfrage() {
        let (_d, a) = app(false, "/notizen");
        a.ablage.anlegen("Da", "Text").unwrap();
        let nl = (NUR_LESEN_KOPF, "1");
        let tok = format!("titel=x&token={}", a.token);
        let r = a.handle(
            &a.texte(),
            "POST",
            "/notizen/neu",
            &[HOST, FORM, nl],
            tok.as_bytes(),
        );
        assert_eq!(r.status, 403);
        let r = a.handle(&a.texte(), "GET", "/notizen/neu", &[HOST, nl], b"");
        assert_eq!(r.status, 403);
        let seite = body(&a.handle(&a.texte(), "GET", "/notizen/notiz/Da.md", &[HOST, nl], b""));
        assert!(seite.contains("Text") && !seite.contains("/bearbeiten"));
        // Ohne den Kopf (eigener Rechner) bleibt alles möglich.
        let seite = body(&a.handle(&a.texte(), "GET", "/notizen/notiz/Da.md", &[HOST], b""));
        assert!(seite.contains("/bearbeiten"));
        assert_eq!(
            a.handle(&a.texte(), "GET", "/notizen/neu", &[HOST], b"")
                .status,
            200
        );
    }

    #[test]
    fn vorlage_fuellt_formular() {
        let (_d, a) = app(false, "");
        let seite = body(&a.handle(&a.texte(), "GET", "/neu?vorlage=lagebuch", &[HOST], b""));
        assert!(seite.contains("value=\"Lagebuch 20"));
        assert!(seite.contains("Wofür: ein Protokoll"));
        assert!(seite.contains("name=\"token\""));
        assert!(!seite.contains("{$datum}"));
        // Auswahl mit allen Vorlagen als einfache Links.
        for v in crate::vorlagen::VORLAGEN {
            assert!(seite.contains(&format!("/neu?vorlage={}\"", v.kennung)));
        }
        // Speichern legt eine ganz normale Notiz an; zweite mit gleichem Titel kollidiert nicht.
        let tok = format!("titel=Lagebuch+x&text=Wof%C3%BCr%3A+y&token={}", a.token);
        for _ in 0..2 {
            let r = a.handle(&a.texte(), "POST", "/neu", &[HOST, FORM], tok.as_bytes());
            assert_eq!(r.status, 303);
        }
        assert_eq!(a.ablage.liste().len(), 2);
    }

    #[test]
    fn unbekannte_vorlage_gibt_leeres_formular() {
        let (_d, a) = app(false, "");
        for url in [
            "/neu?vorlage=gibt-es-nicht",
            "/neu?vorlage=",
            "/neu?vorlage=%FF",
        ] {
            let r = a.handle(&a.texte(), "GET", url, &[HOST], b"");
            assert_eq!(r.status, 200, "{url}");
            let seite = body(&r);
            assert!(seite.contains("name=\"titel\" type=\"text\" value=\"\""));
            assert!(seite.contains("></textarea>"));
        }
    }

    #[test]
    fn vorlage_im_nur_lesen_modus_gesperrt() {
        let (_d, a) = app(true, "");
        let r = a.handle(&a.texte(), "GET", "/neu?vorlage=lagebuch", &[HOST], b"");
        assert_eq!(r.status, 403);
    }

    #[test]
    fn nur_lesen_sperrt_alles() {
        let (_d, a) = app(true, "");
        a.ablage.anlegen("Da", "Text").unwrap();
        let tok = format!("titel=x&token={}", a.token);
        for url in [
            "/neu",
            "/notiz/Da.md/speichern",
            "/notiz/Da.md/loeschen",
            "/notiz/Da.md/umbenennen",
            "/papierkorb/leeren",
        ] {
            assert_eq!(
                a.handle(&a.texte(), "POST", url, &[HOST, FORM], tok.as_bytes())
                    .status,
                403,
                "{url}"
            );
        }
        for url in [
            "/neu",
            "/notiz/Da.md/bearbeiten",
            "/notiz/Da.md/loeschen",
            "/papierkorb/leeren",
        ] {
            assert_eq!(
                a.handle(&a.texte(), "GET", url, &[HOST], b"").status,
                403,
                "{url}"
            );
        }
        let seite = body(&a.handle(&a.texte(), "GET", "/notiz/Da.md", &[HOST], b""));
        assert!(seite.contains("Text"));
        assert!(!seite.contains("method=\"post\""));
        assert!(!seite.contains("/bearbeiten"));
        let liste = body(&a.handle(&a.texte(), "GET", "/", &[HOST], b""));
        assert!(!liste.contains("href=\"/neu\""));
        assert!(!liste.contains("name=\"token\""));
        assert_eq!(a.ablage.liste().len(), 1);
    }

    #[test]
    fn seiten_und_kopfzeilen() {
        let (_d, a) = app(false, "");
        a.ablage
            .anlegen("Ärger <b>", "**fett** <script>alert(1)</script>")
            .unwrap();
        let liste = a.handle(&a.texte(), "GET", "/", &[HOST], b"");
        assert_eq!(liste.status, 200);
        let html = body(&liste);
        assert!(html.contains("Ärger &lt;b&gt;"));
        assert!(!html.contains("<b>"));
        let csp = liste.kopfzeile("Content-Security-Policy").unwrap();
        assert!(csp.contains("default-src 'none'") && csp.contains("form-action 'self'"));
        assert!(!csp.contains("http"));
        assert_eq!(liste.kopfzeile("Cache-Control"), Some("no-store"));
        // „no-referrer“ ließe Browser `Origin: null` senden (Formulare gingen nicht).
        assert_eq!(liste.kopfzeile("Referrer-Policy"), Some("same-origin"));
        assert!(!html.contains("no-referrer"));
        let n = a.handle(
            &a.texte(),
            "GET",
            "/notiz/%C3%84rger%20-b-.md",
            &[HOST],
            b"",
        );
        // Dateiname: < und > fallen weg.
        let n = if n.status == 404 {
            a.handle(&a.texte(), "GET", "/notiz/%C3%84rger%20b.md", &[HOST], b"")
        } else {
            n
        };
        assert_eq!(n.status, 200);
        let h = body(&n);
        assert!(h.contains("<strong>fett</strong>"));
        assert!(h.contains("&lt;script&gt;"));
        assert!(!h.contains("<script>alert"));
        for url in [
            "/static/notizen.css",
            "/static/notizen.js",
            "/static/theme.css",
            "/favicon.svg",
            "/health",
        ] {
            assert_eq!(
                a.handle(&a.texte(), "GET", url, &[HOST], b"").status,
                200,
                "{url}"
            );
        }
        assert_eq!(
            a.handle(&a.texte(), "GET", "/gibtsnicht", &[HOST], b"")
                .status,
            404
        );
        assert_eq!(
            a.handle(&a.texte(), "GET", "/notiz/..%2F..%2Fx.md", &[HOST], b"")
                .status,
            404
        );
        assert_eq!(
            a.handle(&a.texte(), "GET", "/notiz/%00.md", &[HOST], b"")
                .status,
            400
        );
        let d = a.handle(
            &a.texte(),
            "GET",
            "/notiz/%C3%84rger%20b.md/datei",
            &[HOST],
            b"",
        );
        assert_eq!(d.status, 200);
        assert!(d
            .kopfzeile("Content-Disposition")
            .unwrap()
            .starts_with("attachment;"));
        assert!(body(&d).starts_with("# Ärger <b>\n"));
    }

    #[test]
    fn health_meldet_suche() {
        let (_d, a) = app(false, "/notizen");
        let r = a.handle(&a.texte(), "GET", "/health", &[HOST], b"");
        let v: serde_json::Value = serde_json::from_slice(&r.inhalt).unwrap();
        assert_eq!(
            (v["status"].as_str(), v["suche"].as_u64()),
            (Some("ok"), Some(1))
        );
    }

    #[test]
    fn suche_limit_oeffentlich_50_filter_mehr() {
        let (_d, a) = app(false, "/notizen");
        for i in 0..60 {
            a.ablage.anlegen(&format!("Eintrag {i:02}"), "x").unwrap();
        }
        let anzahl = |url: &str| {
            let r = a.handle(&a.texte(), "GET", url, &[HOST], b"");
            let v: serde_json::Value = serde_json::from_slice(&r.inhalt).unwrap();
            v.as_array().unwrap().len()
        };
        assert_eq!(anzahl("/api/search?q=eintrag&limit=5000"), 50);
        assert_eq!(anzahl("/api/search?q=eintrag"), 20);
        assert_eq!(anzahl("/api/search?q=eintrag&limit=0"), 1);
        // Interne Route der Oberfläche: alle Treffer.
        assert_eq!(anzahl("/api/filter?q=eintrag&limit=5000"), 60);
    }

    #[test]
    fn suche_api() {
        let (_d, a) = app(false, "/notizen");
        a.ablage.anlegen("Ölwechsel", "Auto").unwrap();
        a.ablage.anlegen("Garten", "Kein Öl").unwrap();
        let r = a.handle(&a.texte(), "GET", "/api/search?q=oel", &[HOST], b"");
        let v: serde_json::Value = serde_json::from_slice(&r.inhalt).unwrap();
        assert_eq!(v.as_array().unwrap().len(), 2);
        assert!(v.as_array().unwrap().iter().all(|x| x["art"] == "notiz"));
        let urls: Vec<_> = v
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["url"].as_str().unwrap().to_string())
            .collect();
        assert!(urls.contains(&"/notizen/notiz/%C3%96lwechsel.md".to_string()));
        assert!(v
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["snippet"] == "Kein Öl"));
        // Liste ohne Skript gefiltert: Nicht passende Zeilen sind ausgeblendet.
        let html = body(&a.handle(&a.texte(), "GET", "/?q=auto", &[HOST], b""));
        assert!(html.contains("<li data-url=\"/notizen/notiz/%C3%96lwechsel.md\"><a"));
        assert!(html.contains("<li data-url=\"/notizen/notiz/Garten.md\" hidden>"));
        assert!(html.contains("eine Notiz passt zu „auto“"));
    }
}
