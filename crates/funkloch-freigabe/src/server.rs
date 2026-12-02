//! Anfragen beantworten: Prüfungen (Quelle, Host), eigene Seiten,
//! Weitergabe an die Module.

use std::io::{self, Read, Write};
use std::net::IpAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use funkloch_core::i18n::{Arg, Localizer};
use funkloch_core::theme;

use crate::args::Dienst;
use crate::dateien::{self, Fund, Ordner};
use crate::grenzen::{Grenzen, Voll, Zaehler};
use crate::http::{self, Verbindung};
use crate::netz;
use crate::proxy::{self, Anfrage, Fehler, Koerper};
use crate::range::{self, Range};
use crate::seiten;
use crate::zugang::{self, Pruefung, Zugang};

/// So viel eines Körpers, den niemand braucht (abgelehnte Anfrage), wird noch
/// gelesen und verworfen, damit die Antwort ankommt und die Verbindung
/// weiterverwendbar bleibt – und höchstens so lange.
const VERWERFEN: u64 = 1024 * 1024;
const VERWERFEN_ZEIT: Duration = Duration::from_secs(3);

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
    /// Zeitlimits und Grenzen je Gerät.
    pub grenzen: Grenzen,
    /// Belegte Plätze (Verbindungen, Anfragen) je Quelladresse.
    pub zaehler: Arc<Zaehler>,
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
            grenzen: Grenzen::default(),
            zaehler: Arc::new(Zaehler::default()),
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

    /// Antwort, wenn zu viele Anfragen gleichzeitig offen sind: 429, wenn
    /// dieses Gerät seine Plätze ausgeschöpft hat, sonst 503.
    pub fn ausgelastet(&self, voll: Voll) -> Antwort {
        let status = match voll {
            Voll::Geraet => 429,
            Voll::Gesamt => 503,
        };
        self.fehlerseite(
            status,
            &self.texte().tr("fehler-ausgelastet"),
            &self.texte().tr("fehler-ausgelastet"),
        )
        .mit("Retry-After", "2")
    }

    fn zu_gross(&self) -> Antwort {
        let t = self.texte();
        self.fehlerseite(413, &t.tr("fehler-zu-gross"), &t.tr("fehler-zu-gross"))
    }
}

// ---------------------------------------------------------------------------
// Anbindung an den eigenen HTTP-Server (`http.rs`)

/// Kopfzeilen, die jede eigene Antwort bekommt.
const IMMER: [(&str, &str); 2] = [
    ("X-Content-Type-Options", "nosniff"),
    ("Referrer-Policy", "no-referrer"),
];

fn eigener_kopf(status: u16, kopf: &[(&'static str, String)], laenge: u64, zu: bool) -> Vec<u8> {
    let mut alle: Vec<(&str, String)> = kopf.iter().map(|(k, v)| (*k, v.clone())).collect();
    alle.extend(IMMER.iter().map(|(k, v)| (*k, v.to_string())));
    http::antwort_kopf(status, &alle, laenge, zu)
}

/// Eine laufende Anfrage: Verbindung, Kopf und was sich daraus für die Antwort ergibt.
struct Lauf<'v, 'a> {
    v: &'v mut Verbindung<'a>,
    anfrage: &'v http::Anfrage,
}

impl Lauf<'_, '_> {
    fn head(&self) -> bool {
        self.anfrage.methode == "HEAD"
    }

    /// Schickt eine eigene Antwort (immer mit Content-Length). `false`: Die
    /// Verbindung ist danach zu schließen.
    fn senden(&mut self, a: Antwort) -> bool {
        let sauber = self.koerper_los();
        let weiter = sauber && !self.anfrage.schliessen;
        let mut daten = eigener_kopf(a.status, &a.kopf, a.inhalt.len() as u64, !weiter);
        if !self.head() {
            daten.extend_from_slice(&a.inhalt);
        }
        self.v.strom().write_all(&daten).is_ok() && weiter
    }

    /// Ein Körper, den niemand braucht: begrenzt lesen und verwerfen. `false`:
    /// Es ist noch etwas ungelesen, die Verbindung endet nach der Antwort.
    /// Gar nicht erst gelesen wird, wenn die Gegenstelle noch auf „100 Continue“
    /// wartet (dann kommt er nicht) oder er ohnehin zu groß zum Verwerfen ist.
    fn koerper_los(&mut self) -> bool {
        if !self.v.koerper_offen() {
            return true;
        }
        if self.anfrage.erwartet_100 || self.v.koerper_rest().is_some_and(|n| n > VERWERFEN) {
            return false;
        }
        self.v.verwerfen(VERWERFEN, VERWERFEN_ZEIT)
    }

    /// „100 Continue“, falls die Gegenstelle darauf wartet – erst wenn feststeht,
    /// dass der Körper gebraucht wird (nach Zugangsprüfung und Größenprüfung).
    fn weiter_bitte(&mut self) -> bool {
        !self.anfrage.erwartet_100
            || self
                .v
                .strom()
                .write_all(b"HTTP/1.1 100 Continue\r\n\r\n")
                .is_ok()
    }
}

/// Schickt eine Datei (gestreamt, mit Content-Length).
fn datei_senden(lauf: &mut Lauf<'_, '_>, mut d: DateiAntwort) -> bool {
    use std::io::{Seek, SeekFrom};
    let sauber = lauf.koerper_los();
    if d.datei.seek(SeekFrom::Start(d.start)).is_err() {
        return false;
    }
    let weiter = sauber && !lauf.anfrage.schliessen;
    let mut w = lauf.v.strom();
    if w.write_all(&eigener_kopf(d.status, &d.kopf, d.laenge, !weiter))
        .is_err()
    {
        return false;
    }
    if lauf.head() {
        return weiter;
    }
    // Bricht das Lesen oder Schreiben ab (auch: Leerlauf-Limit beim Schreiben),
    // endet die Verbindung; der Browser erkennt die zu kurze Antwort.
    matches!(io::copy(&mut d.datei.take(d.laenge), &mut w), Ok(n) if n == d.laenge) && weiter
}

/// Formular der Anmeldeseite auswerten.
fn anmelden(app: &App, lauf: &mut Lauf<'_, '_>, quelle: IpAddr) -> bool {
    let Some(z) = &app.zugang else {
        return lauf.senden(Antwort::weiter(303, "/"));
    };
    if lauf.anfrage.laenge.is_some_and(|l| l > VERWERFEN) {
        return lauf.senden(app.zu_gross());
    }
    if !lauf.weiter_bitte() {
        return false;
    }
    lauf.v.lese_zeit(app.grenzen.koerper);
    let mut inhalt = Vec::new();
    if (&mut *lauf.v).take(4096).read_to_end(&mut inhalt).is_err() {
        return false;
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
    lauf.senden(antwort)
}

/// Lässt höchstens `rest` Bytes durch; mehr ist ein Fehler (`zu_gross`).
struct Begrenzt<'r, R: Read> {
    innen: &'r mut R,
    rest: u64,
    zu_gross: bool,
}

impl<R: Read> Read for Begrenzt<'_, R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = self.innen.read(out)?;
        if n as u64 > self.rest {
            self.zu_gross = true;
            return Err(io::Error::other("Anfrage zu groß"));
        }
        self.rest -= n as u64;
        Ok(n)
    }
}

fn ist_zeit(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    )
}

/// Reicht eine Anfrage an ein Modul weiter. Die Zugangsprüfung ist hier schon
/// gelaufen ([`App::route`]); erst jetzt wird der Körper gelesen.
fn weitergeben(
    app: &App,
    lauf: &mut Lauf<'_, '_>,
    quelle: IpAddr,
    (i, ziel, nur_lesen): (usize, &str, bool),
) -> bool {
    let d = &app.dienste[i];
    let g = &app.grenzen;
    let anfrage = lauf.anfrage;
    // Platz je Gerät: Wer schon viele Anfragen offen hat, bekommt sofort eine
    // Antwort, statt weitere Plätze zu belegen.
    let _platz = match app.zaehler.anfrage(quelle, g) {
        Ok(p) => p,
        Err(voll) => return lauf.senden(app.ausgelastet(voll)),
    };
    if anfrage.laenge.is_some_and(|l| l > g.max_anfrage) {
        return lauf.senden(app.zu_gross());
    }
    // Körper: bis `puffer` ganz lesen (dann geht nichts ans Modul, wenn die
    // Gegenstelle mittendrin abbricht), Größeres durchreichen.
    let mut anfang = Vec::new();
    let mut sauber = true;
    if matches!(anfrage.methode.as_str(), "GET" | "HEAD") {
        // Wie bisher geht bei GET/HEAD kein Körper ans Modul.
        sauber = lauf.koerper_los();
    } else if lauf.v.koerper_offen() {
        if !lauf.weiter_bitte() {
            return false;
        }
        lauf.v.lese_zeit(g.koerper);
        let gelesen = (&mut *lauf.v)
            .take(g.puffer as u64 + 1)
            .read_to_end(&mut anfang);
        match gelesen {
            Ok(_) if anfang.len() as u64 > g.max_anfrage => return lauf.senden(app.zu_gross()),
            Ok(_) => {}
            Err(e) => return koerper_fehler(app, lauf, &e, false),
        }
    }
    let kopf = Anfrage {
        methode: &anfrage.methode,
        ziel,
        kopfzeilen: &anfrage.felder,
        cookie: COOKIE,
        host: info_wert(&anfrage.felder, "host").unwrap_or(""),
        nur_lesen,
    };
    let ergebnis = if lauf.v.koerper_offen() && sauber {
        let mut rest = Begrenzt {
            rest: g.max_anfrage.saturating_sub(anfang.len() as u64),
            innen: &mut *lauf.v,
            zu_gross: false,
        };
        let r = proxy::anfragen(
            d,
            &kopf,
            Koerper::Strom {
                anfang: &anfang,
                rest: &mut rest,
            },
            g,
        );
        if let (Err(Fehler::Gegenstelle(e)), zu_gross) = (&r, rest.zu_gross) {
            return koerper_fehler(app, lauf, e, zu_gross);
        }
        r
    } else {
        proxy::anfragen(d, &kopf, Koerper::Ganz(&anfang), g)
    };
    match ergebnis {
        Err(f) => {
            eprintln!("funkloch-freigabe: {} ({}): {f}", d.name, d.host);
            lauf.senden(app.dienst_fehler(d, &f)) && sauber
        }
        Ok(antwort) => {
            let mut w = lauf.v.strom();
            match antwort.weitergeben(&format!("/{}", d.pfad), d, anfrage.http10, &mut w) {
                Ok(nutzbar) => nutzbar && sauber && !anfrage.schliessen && !lauf.v.koerper_offen(),
                Err(e) => {
                    // Meist hat der Browser abgebrochen (Kachel nicht mehr gebraucht).
                    if !matches!(
                        e.kind(),
                        io::ErrorKind::BrokenPipe
                            | io::ErrorKind::ConnectionReset
                            | io::ErrorKind::ConnectionAborted
                    ) {
                        eprintln!("funkloch-freigabe: {}: Antwort abgebrochen: {e}", d.name);
                    }
                    false
                }
            }
        }
    }
}

/// Der Körper ließ sich nicht lesen: zu groß (413), zu langsam (408), sonst
/// abgebrochen oder ungültig gerahmt (400). Die Verbindung endet danach.
fn koerper_fehler(app: &App, lauf: &mut Lauf<'_, '_>, e: &io::Error, zu_gross: bool) -> bool {
    let a = if zu_gross {
        app.zu_gross()
    } else {
        let t = app.texte();
        let status = if ist_zeit(e) { 408 } else { 400 };
        app.fehlerseite(status, &t.tr("fehler-anfrage"), &t.tr("fehler-anfrage"))
    };
    let mut daten = eigener_kopf(a.status, &a.kopf, a.inhalt.len() as u64, true);
    daten.extend_from_slice(&a.inhalt);
    let _ = lauf.v.strom().write_all(&daten);
    false
}

fn info_wert<'a>(felder: &'a [(String, String)], name: &str) -> Option<&'a str> {
    felder
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// Beantwortet eine Anfrage vollständig. `true`: Die Verbindung taugt für die
/// nächste Anfrage; `false`: Sie ist zu schließen.
pub fn bearbeiten(
    app: &App,
    v: &mut Verbindung<'_>,
    anfrage: &http::Anfrage,
    quelle: IpAddr,
) -> bool {
    let host = info_wert(&anfrage.felder, "host");
    let info = Info {
        methode: &anfrage.methode,
        url: &anfrage.ziel,
        quelle: Some(quelle),
        host,
        kopf: &anfrage.felder,
    };
    let mut lauf = Lauf { v, anfrage };
    match app.route(&info) {
        Ergebnis::Fertig(a) => {
            if a.status == 403 {
                eprintln!("funkloch-freigabe: abgelehnt: {quelle} (Host {host:?})");
            }
            lauf.senden(a)
        }
        Ergebnis::Datei(d) => match app.zaehler.anfrage(quelle, &app.grenzen) {
            Ok(_platz) => datei_senden(&mut lauf, d),
            Err(voll) => lauf.senden(app.ausgelastet(voll)),
        },
        Ergebnis::Anmelden => anmelden(app, &mut lauf, quelle),
        Ergebnis::Abmelden => {
            let mut a = Antwort::weiter(303, "/");
            if let Some(z) = &app.zugang {
                z.abmelden(info.wert("Cookie"));
                a = a.mit("Set-Cookie", z.cookie_loeschen());
            }
            lauf.senden(a.mit("Cache-Control", "no-store"))
        }
        Ergebnis::Weitergeben(i, ziel, nur_lesen) => {
            weitergeben(app, &mut lauf, quelle, (i, &ziel, nur_lesen))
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
