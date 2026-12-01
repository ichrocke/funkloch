//! Anfragen beantworten: Prüfungen (Quelle, Host), eigene Seiten,
//! Weitergabe an die Module.

use std::io::Read;
use std::net::IpAddr;
use std::path::Path;

use funkloch_core::i18n::{Arg, Localizer};
use funkloch_core::theme;

use crate::args::Dienst;
use crate::dateien::{self, Fund, Ordner};
use crate::netz;
use crate::proxy::{self, Anfrage, Fehler};
use crate::range::{self, Range};
use crate::seiten;
use crate::zugang::{self, Pruefung, Zugang};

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
    /// Adresse mit Namen (`http://funkloch.local:8080/`), wenn die mDNS-Anmeldung geklappt hat.
    pub name_url: Option<String>,
    /// Ordner, der nur lesend unter `/dateien/` angeboten wird.
    pub ordner: Option<Ordner>,
    /// Zugangscode (ohne: offen).
    pub zugang: Option<Zugang>,
    /// Zugangscode auch von diesem Rechner (Loopback) verlangen.
    pub code_auch_lokal: bool,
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
    /// Ein Modul (Nummer), das Ziel dort, und ob es nur lesend freigegeben ist.
    Weitergeben(usize, String, bool),
    /// Datei aus dem freigegebenen Ordner (ganz oder als Spanne).
    Datei(DateiAntwort),
    /// Code-Eingabe prüfen (Formular im Inhalt der Anfrage).
    Anmelden,
    /// Sitzung beenden.
    Abmelden,
}

/// Eine Datei (oder ein Teil davon) aus dem freigegebenen Ordner.
pub struct DateiAntwort {
    /// Status (200 oder 206).
    pub status: u16,
    /// Kopfzeilen.
    pub kopf: Vec<(&'static str, String)>,
    /// Die Datei.
    pub datei: std::fs::File,
    /// Erstes Byte.
    pub start: u64,
    /// Anzahl Bytes.
    pub laenge: u64,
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
    /// Alle Kopfzeilen.
    pub kopf: &'a [(String, String)],
}

impl Info<'_> {
    /// Wert einer Kopfzeile.
    pub fn wert(&self, name: &str) -> Option<&str> {
        self.kopf
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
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
            name_url: None,
            ordner: None,
            zugang: None,
            code_auch_lokal: false,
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

    /// Gilt für diese Anfrage kein Zugangscode? Ja, wenn sie vom eigenen Rechner
    /// kommt (Quelladresse Loopback, `Host` Loopback, kein Weiterleitungskopf):
    /// Lokal ist ohnehin alles direkt erreichbar, und „Hier öffnen“ im Launcher
    /// soll nicht nach dem Code fragen. Ein Proxy oder Tunnel auf diesem Rechner
    /// (dann kämen Fremde als Loopback an) setzt meist `X-Forwarded-For`/
    /// `Forwarded` oder einen anderen `Host` und fällt damit nicht darunter.
    /// Mit `--code-auch-lokal` abschaltbar.
    fn lokal_ohne_code(&self, a: &Info<'_>) -> bool {
        !self.code_auch_lokal && self.vom_eigenen_rechner(a)
    }

    /// Kommt die Anfrage vom eigenen Rechner (siehe [`Self::lokal_ohne_code`])?
    fn vom_eigenen_rechner(&self, a: &Info<'_>) -> bool {
        a.quelle.is_some_and(netz::ist_loopback)
            && netz::host_ist_loopback(a.host)
            && ["Forwarded", "X-Forwarded-For", "X-Real-IP"]
                .iter()
                .all(|k| a.wert(k).is_none())
    }

    /// Entscheidet, was mit der Anfrage passiert.
    pub fn route(&self, a: &Info<'_>) -> Ergebnis {
        if !self.alle_quellen && !a.quelle.is_some_and(netz::quelle_im_heimnetz) {
            let t = self.texte();
            return Ergebnis::Fertig(self.fehlerseite(
                403,
                &t.tr("fehler-abgelehnt-titel"),
                &t.tr("fehler-quelle"),
            ));
        }
        if !netz::host_erlaubt(a.host) {
            let t = self.texte();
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
            let t = self.texte();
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
            // Eingebettete Schriften: wie das Stylesheet ohne Anmeldung, nur diese festen Dateinamen.
            p if p.starts_with("/_freigabe/schriften/") => {
                let name = &p["/_freigabe/schriften/".len()..];
                return Ergebnis::Fertig(
                    match seiten::SCHRIFTEN.iter().find(|(n, _, _)| *n == name) {
                        Some((_, typ, daten)) => Antwort::neu(200, typ, daten.to_vec())
                            .mit("Cache-Control", "max-age=86400"),
                        None => self.nicht_gefunden(),
                    },
                );
            }
            _ => {}
        }

        if pfad == "/_freigabe/anmelden" {
            return match (&self.zugang, a.methode) {
                (None, _) => Ergebnis::Fertig(Antwort::weiter(303, "/")),
                (Some(_), "POST") => Ergebnis::Anmelden,
                (Some(_), "GET" | "HEAD") => {
                    let weiter = zugang::formular(abfrage.trim_start_matches('?'))
                        .into_iter()
                        .find(|(k, _)| k == "weiter")
                        .map_or_else(|| "/".to_string(), |(_, v)| zugang::weiter_ziel(&v));
                    let html = seiten::anmelden(&self.texte(), &weiter, None);
                    Ergebnis::Fertig(Antwort::seite(200, html))
                }
                _ => Ergebnis::Fertig(self.methode_falsch()),
            };
        }
        if pfad == "/_freigabe/abmelden" {
            return if a.methode == "POST" {
                Ergebnis::Abmelden
            } else {
                Ergebnis::Fertig(self.methode_falsch())
            };
        }
        if let Some(z) = self.zugang.as_ref().filter(|_| !self.lokal_ohne_code(a)) {
            if !z.angemeldet(a.wert("Cookie")) {
                let t = self.texte();
                let html = seiten::anmelden(&t, &zugang::weiter_ziel(a.url), None);
                return Ergebnis::Fertig(Antwort::seite(401, html));
            }
        }

        if pfad == "/" {
            if !lesend {
                return Ergebnis::Fertig(self.methode_falsch());
            }
            let html = seiten::start(
                &self.texte(),
                &seiten::Start {
                    dienste: &self.dienste,
                    dateien: self.ordner.is_some(),
                    rechner: self.rechner.as_deref(),
                    adressen: &self.adressen,
                    name_url: self.name_url.as_deref(),
                    abmelden: self.zugang.is_some() && !self.lokal_ohne_code(a),
                    ohne_code: self.zugang.is_none(),
                },
            );
            return Ergebnis::Fertig(Antwort::seite(200, html));
        }

        if let Some(o) = &self.ordner {
            if pfad == "/dateien" {
                return Ergebnis::Fertig(Antwort::weiter(308, &format!("/dateien/{abfrage}")));
            }
            if let Some(rest) = pfad.strip_prefix("/dateien/") {
                if !lesend {
                    return Ergebnis::Fertig(self.methode_falsch());
                }
                return self.datei(o, rest, a);
            }
        }

        let erstes = pfad[1..].split('/').next().unwrap_or("");
        if let Some(i) = self.dienste.iter().position(|d| d.pfad == erstes) {
            let praefix = format!("/{erstes}");
            if pfad == praefix {
                // `/wiki` → `/wiki/`, damit relative Adressen der Module stimmen.
                return Ergebnis::Fertig(Antwort::weiter(308, &format!("{praefix}/{abfrage}")));
            }
            // Schreibendes Modul ohne Zugangscode: andere Geräte dürfen nur lesen.
            // Vom eigenen Rechner (Loopback) bleibt alles erlaubt.
            let d = &self.dienste[i];
            let nur_lesen = d.schreibt && self.zugang.is_none() && !self.vom_eigenen_rechner(a);
            if nur_lesen && !matches!(a.methode, "GET" | "HEAD" | "OPTIONS") {
                let t = self.texte();
                return Ergebnis::Fertig(self.fehlerseite(
                    403,
                    &t.tr_args("fehler-nur-lesen-titel", &[("name", Arg::from(&d.name))]),
                    &t.tr("fehler-nur-lesen"),
                ));
            }
            return Ergebnis::Weitergeben(i, a.url[praefix.len()..].to_string(), nur_lesen);
        }
        Ergebnis::Fertig(self.nicht_gefunden())
    }

    /// `/dateien/<rest>`: Verzeichnisliste oder Datei.
    fn datei(&self, o: &Ordner, rest: &str, a: &Info<'_>) -> Ergebnis {
        let fund = match o.finden(rest) {
            Some(f) => f,
            None => return Ergebnis::Fertig(self.nicht_gefunden()),
        };
        match fund {
            Fund::Ordner(p) => {
                if !rest.is_empty() && !rest.ends_with('/') {
                    let name = rest.rsplit('/').next().unwrap_or(rest);
                    return Ergebnis::Fertig(Antwort::weiter(308, &format!("{name}/")));
                }
                let html =
                    dateien::liste_html(&self.texte(), rest, &o.liste(&p), self.zugang.is_some());
                Ergebnis::Fertig(Antwort::seite(200, html))
            }
            Fund::Datei(p) => self.datei_senden(&p, a),
        }
    }

    fn datei_senden(&self, p: &Path, a: &Info<'_>) -> Ergebnis {
        let (Ok(datei), Ok(meta)) = (std::fs::File::open(p), std::fs::metadata(p)) else {
            return Ergebnis::Fertig(self.nicht_gefunden());
        };
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("datei")
            .to_string();
        let art = dateien::art(&name);
        let etag = dateien::etag(&meta);
        let len = meta.len();
        let mut kopf: Vec<(&'static str, String)> = vec![
            ("Content-Type", art.mime.to_string()),
            ("Accept-Ranges", "bytes".into()),
            ("ETag", etag.clone()),
            ("Cache-Control", "no-cache".into()),
        ];
        if art.sandbox {
            kopf.push(("Content-Security-Policy", dateien::CSP_DATEI.into()));
        }
        if art.herunterladen {
            kopf.push(("Content-Disposition", dateien::download_kopf(&name)));
        }
        let if_range_ok = a.wert("If-Range").is_none_or(|v| v.trim() == etag);
        let spanne = a.wert("Range").filter(|_| if_range_ok);
        let (status, start, laenge) = match range::parse(spanne, len) {
            Range::Unsatisfiable => {
                let mut r = Antwort::neu(416, "text/plain; charset=utf-8", "");
                r.kopf.push(("Content-Range", format!("bytes */{len}")));
                return Ergebnis::Fertig(r);
            }
            Range::Full => {
                let passt = a
                    .wert("If-None-Match")
                    .is_some_and(|v| v.split(',').any(|t| t.trim() == etag || t.trim() == "*"));
                if spanne.is_none() && passt {
                    let mut r = Antwort::neu(304, "text/plain", "");
                    r.kopf = vec![("ETag", etag)];
                    return Ergebnis::Fertig(r);
                }
                (200, 0, len)
            }
            Range::Partial { start, end } => {
                kopf.push(("Content-Range", format!("bytes {start}-{end}/{len}")));
                (206, start, end - start + 1)
            }
        };
        Ergebnis::Datei(DateiAntwort {
            status,
            kopf,
            datei,
            start,
            laenge,
        })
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

fn tiny_kopf(kopf: &[(&'static str, String)]) -> Vec<tiny_http::Header> {
    let mut out: Vec<tiny_http::Header> = kopf
        .iter()
        .filter_map(|(k, v)| tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()).ok())
        .collect();
    for (k, v) in [
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
    ] {
        if let Ok(h) = tiny_http::Header::from_bytes(k, v) {
            out.push(h);
        }
    }
    out
}

/// Schickt eine eigene Antwort (immer mit Content-Length).
pub fn senden(req: tiny_http::Request, a: Antwort) {
    let len = a.inhalt.len();
    let antwort = tiny_http::Response::new(
        tiny_http::StatusCode(a.status),
        tiny_kopf(&a.kopf),
        std::io::Cursor::new(a.inhalt),
        Some(len),
        None,
    )
    .with_chunked_threshold(usize::MAX);
    let _ = req.respond(antwort);
}

/// Schickt eine Datei (gestreamt, mit Content-Length).
fn datei_senden(req: tiny_http::Request, mut d: DateiAntwort) {
    use std::io::{Seek, SeekFrom};
    if d.datei.seek(SeekFrom::Start(d.start)).is_err() {
        return;
    }
    let Ok(len) = usize::try_from(d.laenge) else {
        return;
    };
    let antwort = tiny_http::Response::new(
        tiny_http::StatusCode(d.status),
        tiny_kopf(&d.kopf),
        d.datei.take(d.laenge),
        Some(len),
        None,
    )
    .with_chunked_threshold(usize::MAX);
    let _ = req.respond(antwort);
}

/// Formular der Anmeldeseite auswerten.
fn anmelden(app: &App, mut req: tiny_http::Request, quelle: Option<IpAddr>) {
    let Some(z) = &app.zugang else {
        return senden(req, Antwort::weiter(303, "/"));
    };
    let mut inhalt = Vec::new();
    if req.as_reader().take(4096).read_to_end(&mut inhalt).is_err() {
        return;
    }
    let felder = zugang::formular(&String::from_utf8_lossy(&inhalt));
    let feld = |n: &str| {
        felder
            .iter()
            .find(|(k, _)| k == n)
            .map(|(_, v)| v.as_str())
            .unwrap_or("")
    };
    let weiter = zugang::weiter_ziel(feld("weiter"));
    let quelle = quelle.unwrap_or(IpAddr::from([0, 0, 0, 0]));
    let t = app.texte();
    let antwort = match z.pruefen(quelle, feld("code")) {
        Pruefung::Richtig(wert) => {
            eprintln!("funkloch-freigabe: angemeldet: {quelle}");
            Antwort::weiter(303, &weiter)
                .mit("Set-Cookie", z.cookie_setzen(&wert))
                .mit("Cache-Control", "no-store")
        }
        Pruefung::Falsch => {
            eprintln!("funkloch-freigabe: falscher Zugangscode von {quelle}");
            let html = seiten::anmelden(&t, &weiter, Some(&t.tr("anmelden-falsch")));
            Antwort::seite(401, html)
        }
        Pruefung::Gesperrt(sek) => {
            let text = t.tr_args(
                "anmelden-gesperrt",
                &[("sekunden", Arg::from(sek.to_string()))],
            );
            Antwort::seite(429, seiten::anmelden(&t, &weiter, Some(&text)))
                .mit("Retry-After", sek.to_string())
        }
    };
    senden(req, antwort);
}

/// Liest einen noch ungelesenen Anfragekörper begrenzt und verwirft ihn. Wird
/// eine Anfrage beantwortet (403, 401, 405 …) und danach die Verbindung mit
/// ungelesenen Bytes geschlossen, quittiert Windows das mit einem RST: Der
/// Browser sieht dann einen Verbindungsabbruch statt der Antwort.
fn koerper_verwerfen(req: &mut tiny_http::Request) {
    if req.body_length() != Some(0) {
        let _ = std::io::copy(&mut req.as_reader().take(1024 * 1024), &mut std::io::sink());
    }
}

/// Beantwortet eine Anfrage vollständig.
pub fn bearbeiten(app: &App, mut req: tiny_http::Request) {
    let methode = req.method().as_str().to_ascii_uppercase();
    let url = req.url().to_string();
    let kopfzeilen: Vec<(String, String)> = req
        .headers()
        .iter()
        .map(|h| (h.field.as_str().to_string(), h.value.as_str().to_string()))
        .collect();
    let host = kopfzeilen
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("host"))
        .map(|(_, v)| v.clone());
    let quelle = req.remote_addr().map(|a| a.ip());
    let info = Info {
        methode: &methode,
        url: &url,
        quelle,
        host: host.as_deref(),
        kopf: &kopfzeilen,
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
            koerper_verwerfen(&mut req);
            senden(req, a)
        }
        Ergebnis::Datei(d) => datei_senden(req, d),
        Ergebnis::Anmelden => anmelden(app, req, quelle),
        Ergebnis::Abmelden => {
            koerper_verwerfen(&mut req);
            let cookie = info.wert("Cookie").map(str::to_string);
            let mut a = Antwort::weiter(303, "/");
            if let Some(z) = &app.zugang {
                z.abmelden(cookie.as_deref());
                a = a.mit("Set-Cookie", z.cookie_loeschen());
            }
            senden(req, a.mit("Cache-Control", "no-store"));
        }
        Ergebnis::Weitergeben(i, ziel, nur_lesen) => {
            let d = &app.dienste[i];
            if req.body_length().is_some_and(|l| l > MAX_KOERPER) {
                let t = app.texte();
                koerper_verwerfen(&mut req);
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
            let anfrage = Anfrage {
                methode: &methode,
                ziel: &ziel,
                kopfzeilen: &kopfzeilen,
                koerper: &koerper,
                cookie: COOKIE,
                host: host.as_deref().unwrap_or(""),
                nur_lesen,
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
            kopf: &[],
        }
    }

    fn status(e: &Ergebnis) -> u16 {
        match e {
            Ergebnis::Fertig(a) => a.status,
            Ergebnis::Weitergeben(..) => 0,
            Ergebnis::Datei(d) => d.status,
            Ergebnis::Anmelden | Ergebnis::Abmelden => 1,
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
            Ergebnis::Weitergeben(0, ziel, false) => assert_eq!(ziel, "/suche?q=a%20b"),
            _ => panic!(),
        }
        match a.route(&info("/wiki/", q, h)) {
            Ergebnis::Weitergeben(0, ziel, false) => assert_eq!(ziel, "/"),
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
            kopf: &[],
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
            kopf: &[],
        }) else {
            panic!()
        };
        assert_eq!(r.status, 405);
    }
}
