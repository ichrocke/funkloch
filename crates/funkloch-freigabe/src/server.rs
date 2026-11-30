//! Anfragen beantworten: Prüfungen (Quelle, Host), eigene Seiten,
//! Weitergabe an die Module.

use std::io::Read;
use std::net::IpAddr;

use funkloch_core::i18n::{Arg, Localizer};
use funkloch_core::theme;

use crate::args::Dienst;
use crate::netz;
use crate::proxy::{self, Anfrage, Fehler};
use crate::seiten;

/// Größter Inhalt einer Anfrage, die an ein Modul geht (z. B. Formulare).
pub const MAX_KOERPER: usize = 16 * 1024 * 1024;

/// Name des Sitzungs-Cookies.
pub const COOKIE: &str = "funkloch_freigabe";

/// Versionsstand des Moduls (für Testbuilds zur Bauzeit überschreibbar).
pub const VERSION: &str = match option_env!("FUNKLOCH_FREIGABE_VERSION_OVERRIDE") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// Alles, was zum Beantworten nötig ist.
pub struct App {
    /// Freigegebene Module.
    pub dienste: Vec<Dienst>,
    /// Auch Anfragen von außerhalb des Heimnetzes annehmen.
    pub alle_quellen: bool,
    /// Adressen im Heimnetz (für Startseite und Beispiele).
    pub adressen: Vec<String>,
    /// Rechnername.
    pub rechner: Option<String>,
    sprache: String,
    css: String,
}

/// Eine einfache Antwort (eigene Seiten).
pub struct Antwort {
    /// Status.
    pub status: u16,
    /// Kopfzeilen.
    pub kopf: Vec<(&'static str, String)>,
    /// Inhalt.
    pub inhalt: Vec<u8>,
}

impl Antwort {
    fn neu(status: u16, typ: &str, inhalt: impl Into<Vec<u8>>) -> Self {
        Antwort {
            status,
            kopf: vec![("Content-Type", typ.to_string())],
            inhalt: inhalt.into(),
        }
    }

    /// HTML-Seite mit strenger CSP.
    pub fn seite(status: u16, html: String) -> Self {
        Self::neu(status, "text/html; charset=utf-8", html)
            .mit("Content-Security-Policy", seiten::CSP)
            .mit("Cache-Control", "no-store")
            .mit("X-Frame-Options", "DENY")
    }

    /// Weiterleitung.
    pub fn weiter(status: u16, ziel: &str) -> Self {
        Self::neu(status, "text/plain; charset=utf-8", "").mit("Location", ziel)
    }

    /// Kopfzeile ergänzen.
    pub fn mit(mut self, name: &'static str, wert: impl Into<String>) -> Self {
        self.kopf.push((name, wert.into()));
        self
    }
}

/// Was mit einer Anfrage passiert.
pub enum Ergebnis {
    /// Eigene Antwort.
    Fertig(Antwort),
    /// An ein Modul weitergeben: Index des Dienstes, Ziel beim Modul.
    Weitergeben(usize, String),
}

/// Die für die Entscheidung nötigen Teile einer Anfrage.
pub struct Info<'a> {
    /// Methode.
    pub methode: &'a str,
    /// Adresse samt Abfrage.
    pub url: &'a str,
    /// Absender.
    pub quelle: Option<IpAddr>,
    /// `Host`.
    pub host: Option<&'a str>,
}

impl App {
    /// Baut die App.
    pub fn new(dienste: Vec<Dienst>, sprache: &str, alle_quellen: bool) -> Self {
        let mut css = theme::css(theme::builtin());
        css.push_str(seiten::CSS);
        App {
            dienste,
            alle_quellen,
            adressen: Vec::new(),
            rechner: None,
            sprache: sprache.to_string(),
            css,
        }
    }

    /// Texte. `Localizer` ist nicht threadsicher; er wird je Anfrage
    /// gebaut (nur für eigene Seiten, das Lesen der kleinen Datei ist billig).
    pub fn texte(&self) -> Localizer {
        seiten::texte(&self.sprache).0
    }

    fn fehlerseite(&self, status: u16, titel: &str, text: &str) -> Antwort {
        Antwort::seite(status, seiten::fehler(&self.texte(), titel, text, false))
    }

    fn nicht_gefunden(&self) -> Antwort {
        self.fehlerseite(
            404,
            &self.texte().tr("fehler-nicht-gefunden-titel"),
            &self.texte().tr("fehler-nicht-gefunden"),
        )
    }

    /// Entscheidet, was mit der Anfrage passiert.
    pub fn route(&self, a: &Info<'_>) -> Ergebnis {
        let t = &self.texte();
        if !self.alle_quellen && !a.quelle.is_some_and(netz::quelle_im_heimnetz) {
            return Ergebnis::Fertig(self.fehlerseite(
                403,
                &t.tr("fehler-abgelehnt-titel"),
                &t.tr("fehler-quelle"),
            ));
        }
        if !netz::host_erlaubt(a.host) {
            let beispiel = self
                .adressen
                .first()
                .cloned()
                .unwrap_or_else(|| "http://192.168.1.20:8080/".into());
            return Ergebnis::Fertig(self.fehlerseite(
                403,
                &t.tr("fehler-abgelehnt-titel"),
                &t.tr_args("fehler-host", &[("beispiel", Arg::from(beispiel))]),
            ));
        }
        if !a.url.starts_with('/') {
            return Ergebnis::Fertig(self.fehlerseite(
                400,
                &t.tr("fehler-anfrage"),
                &t.tr("fehler-anfrage"),
            ));
        }
        let (pfad, abfrage) = match a.url.find(['?', '#']) {
            Some(i) => (&a.url[..i], &a.url[i..]),
            None => (a.url, ""),
        };
        let lesend = matches!(a.methode, "GET" | "HEAD");

        // Ohne Anmeldung erreichbar.
        match pfad {
            "/health" => {
                let j = serde_json::json!({ "status": "ok", "version": VERSION });
                return Ergebnis::Fertig(
                    Antwort::neu(200, "application/json", j.to_string())
                        .mit("Cache-Control", "no-store"),
                );
            }
            "/_freigabe/stil.css" => {
                return Ergebnis::Fertig(
                    Antwort::neu(200, "text/css; charset=utf-8", self.css.clone())
                        .mit("Cache-Control", "max-age=3600"),
                )
            }
            "/_freigabe/symbol.svg" | "/favicon.ico" => {
                return Ergebnis::Fertig(
                    Antwort::neu(200, "image/svg+xml", seiten::SYMBOL)
                        .mit("Cache-Control", "max-age=86400"),
                )
            }
            _ => {}
        }

        if pfad == "/" {
            if !lesend {
                return Ergebnis::Fertig(self.methode_falsch());
            }
            let html = seiten::start(
                t,
                &seiten::Start {
                    dienste: &self.dienste,
                    dateien: false,
                    rechner: self.rechner.as_deref(),
                    adressen: &self.adressen,
                    abmelden: false,
                },
            );
            return Ergebnis::Fertig(Antwort::seite(200, html));
        }

        let erstes = pfad[1..].split('/').next().unwrap_or("");
        if let Some(i) = self.dienste.iter().position(|d| d.pfad == erstes) {
            let praefix = format!("/{erstes}");
            if pfad == praefix {
                // `/wiki` → `/wiki/`, damit relative Adressen der Module stimmen.
                return Ergebnis::Fertig(Antwort::weiter(308, &format!("{praefix}/{abfrage}")));
            }
            return Ergebnis::Weitergeben(i, a.url[praefix.len()..].to_string());
        }
        Ergebnis::Fertig(self.nicht_gefunden())
    }

    fn methode_falsch(&self) -> Antwort {
        self.fehlerseite(
            405,
            &self.texte().tr("fehler-anfrage"),
            &self.texte().tr("fehler-methode"),
        )
        .mit("Allow", "GET, HEAD")
    }

    /// Seite „Modul antwortet nicht“ (502) bzw. „braucht zu lange“ (504).
    pub fn dienst_fehler(&self, d: &Dienst, f: &Fehler) -> Antwort {
        let t = &self.texte();
        let name = [("name", Arg::from(&d.name))];
        match f {
            Fehler::Zeit => self.fehlerseite(
                504,
                &t.tr_args("fehler-zeit-titel", &name),
                &t.tr("fehler-zeit-text"),
            ),
            _ => self.fehlerseite(
                502,
                &t.tr_args("fehler-dienst-titel", &name),
                &t.tr("fehler-dienst-text"),
            ),
        }
    }

    /// Antwort, wenn zu viele Anfragen gleichzeitig offen sind.
    pub fn ausgelastet(&self) -> Antwort {
        self.fehlerseite(
            503,
            &self.texte().tr("fehler-ausgelastet"),
            &self.texte().tr("fehler-ausgelastet"),
        )
        .mit("Retry-After", "2")
    }
}

// ---------------------------------------------------------------------------
// Anbindung an tiny_http

fn kopf_wert(req: &tiny_http::Request, name: &str) -> Option<String> {
    req.headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str().to_string())
}

/// Schickt eine eigene Antwort (immer mit Content-Length).
pub fn senden(req: tiny_http::Request, a: Antwort) {
    let mut kopf: Vec<tiny_http::Header> = a
        .kopf
        .iter()
        .filter_map(|(k, v)| tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()).ok())
        .collect();
    for (k, v) in [
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
    ] {
        if let Ok(h) = tiny_http::Header::from_bytes(k, v) {
            kopf.push(h);
        }
    }
    let len = a.inhalt.len();
    let antwort = tiny_http::Response::new(
        tiny_http::StatusCode(a.status),
        kopf,
        std::io::Cursor::new(a.inhalt),
        Some(len),
        None,
    )
    .with_chunked_threshold(usize::MAX);
    let _ = req.respond(antwort);
}

/// Beantwortet eine Anfrage vollständig.
pub fn bearbeiten(app: &App, mut req: tiny_http::Request) {
    let methode = req.method().as_str().to_ascii_uppercase();
    let url = req.url().to_string();
    let host = kopf_wert(&req, "Host");
    let quelle = req.remote_addr().map(|a| a.ip());
    let info = Info {
        methode: &methode,
        url: &url,
        quelle,
        host: host.as_deref(),
    };
    match app.route(&info) {
        Ergebnis::Fertig(a) => {
            if a.status == 403 {
                eprintln!(
                    "funkloch-freigabe: abgelehnt: {} (Host {:?})",
                    quelle.map_or("?".into(), |q| q.to_string()),
                    host
                );
            }
            senden(req, a)
        }
        Ergebnis::Weitergeben(i, ziel) => {
            let d = &app.dienste[i];
            if req.body_length().is_some_and(|l| l > MAX_KOERPER) {
                let t = app.texte();
                return senden(
                    req,
                    app.fehlerseite(413, &t.tr("fehler-zu-gross"), &t.tr("fehler-zu-gross")),
                );
            }
            let mut koerper = Vec::new();
            if req.body_length() != Some(0) && !matches!(methode.as_str(), "GET" | "HEAD") {
                let gelesen = req
                    .as_reader()
                    .take(MAX_KOERPER as u64 + 1)
                    .read_to_end(&mut koerper);
                if gelesen.is_err() {
                    return;
                }
                if koerper.len() > MAX_KOERPER {
                    let t = app.texte();
                    return senden(
                        req,
                        app.fehlerseite(413, &t.tr("fehler-zu-gross"), &t.tr("fehler-zu-gross")),
                    );
                }
            }
            let kopfzeilen: Vec<(String, String)> = req
                .headers()
                .iter()
                .map(|h| (h.field.as_str().to_string(), h.value.as_str().to_string()))
                .collect();
            let anfrage = Anfrage {
                methode: &methode,
                ziel: &ziel,
                kopfzeilen: &kopfzeilen,
                koerper: &koerper,
                cookie: COOKIE,
            };
            match proxy::anfragen(d, &anfrage) {
                Err(f) => {
                    eprintln!("funkloch-freigabe: {} ({}): {f}", d.name, d.host);
                    senden(req, app.dienst_fehler(d, &f));
                }
                Ok(antwort) => {
                    let http10 = *req.http_version() == (1, 0);
                    let mut w = req.into_writer();
                    if let Err(e) = antwort.weitergeben(&format!("/{}", d.pfad), d, http10, &mut w)
                    {
                        // Meist hat der Browser abgebrochen (Kachel nicht mehr gebraucht).
                        if !matches!(
                            e.kind(),
                            std::io::ErrorKind::BrokenPipe
                                | std::io::ErrorKind::ConnectionReset
                                | std::io::ErrorKind::ConnectionAborted
                        ) {
                            eprintln!("funkloch-freigabe: {}: Antwort abgebrochen: {e}", d.name);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let d = crate::args::parse_dienst("wiki=Wiki=http://127.0.0.1:5000/").unwrap();
        App::new(vec![d], "de", false)
    }

    fn info<'a>(url: &'a str, quelle: &str, host: &'a str) -> Info<'a> {
        Info {
            methode: "GET",
            url,
            quelle: Some(quelle.parse().unwrap()),
            host: Some(host),
        }
    }

    fn status(e: &Ergebnis) -> u16 {
        match e {
            Ergebnis::Fertig(a) => a.status,
            Ergebnis::Weitergeben(..) => 0,
        }
    }

    #[test]
    fn routing() {
        let a = app();
        let h = "192.168.1.2:8080";
        let q = "192.168.1.50";
        assert_eq!(status(&a.route(&info("/", q, h))), 200);
        assert_eq!(status(&a.route(&info("/health", q, h))), 200);
        assert_eq!(status(&a.route(&info("/gibtsnicht", q, h))), 404);
        assert_eq!(status(&a.route(&info("/wikix/", q, h))), 404);
        match a.route(&info("/wiki?x=1", q, h)) {
            Ergebnis::Fertig(r) => {
                assert_eq!(r.status, 308);
                assert!(r.kopf.contains(&("Location", "/wiki/?x=1".into())));
            }
            _ => panic!(),
        }
        match a.route(&info("/wiki/suche?q=a%20b", q, h)) {
            Ergebnis::Weitergeben(0, ziel) => assert_eq!(ziel, "/suche?q=a%20b"),
            _ => panic!(),
        }
        match a.route(&info("/wiki/", q, h)) {
            Ergebnis::Weitergeben(0, ziel) => assert_eq!(ziel, "/"),
            _ => panic!(),
        }
    }

    #[test]
    fn rejects_foreign_sources_and_hosts() {
        let a = app();
        assert_eq!(status(&a.route(&info("/", "8.8.8.8", "192.168.1.2"))), 403);
        assert_eq!(
            status(&a.route(&info("/wiki/", "8.8.8.8", "192.168.1.2"))),
            403
        );
        assert_eq!(
            status(&a.route(&info("/", "10.0.0.1", "evil.example"))),
            403
        );
        assert_eq!(
            status(&a.route(&info("/", "10.0.0.1", "funkloch.local"))),
            200
        );
        let ohne = Info {
            methode: "GET",
            url: "/",
            quelle: None,
            host: Some("127.0.0.1"),
        };
        assert_eq!(status(&a.route(&ohne)), 403);
        let mut offen = app();
        offen.alle_quellen = true;
        assert_eq!(status(&offen.route(&info("/", "8.8.8.8", "1.2.3.4"))), 200);
        assert_eq!(
            status(&a.route(&info("http://x/", "10.0.0.1", "1.2.3.4"))),
            400
        );
    }

    #[test]
    fn own_pages_have_strict_csp() {
        let a = app();
        let Ergebnis::Fertig(r) = a.route(&info("/", "127.0.0.1", "127.0.0.1:8080")) else {
            panic!()
        };
        let csp = &r
            .kopf
            .iter()
            .find(|(k, _)| *k == "Content-Security-Policy")
            .unwrap()
            .1;
        assert!(csp.contains("default-src 'none'") && !csp.contains("script-src"));
        let Ergebnis::Fertig(r) = a.route(&Info {
            methode: "POST",
            url: "/",
            quelle: Some("127.0.0.1".parse().unwrap()),
            host: Some("localhost"),
        }) else {
            panic!()
        };
        assert_eq!(r.status, 405);
    }
}
