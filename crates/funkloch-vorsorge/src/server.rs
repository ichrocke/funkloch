//! Die Wege des Moduls: Anfragen beantworten (ohne Netzwerkcode, gut testbar).
//!
//! Schutz (wie in `funkloch-notizen`):
//! - `Host` nur 127.0.0.1/localhost/[::1] mit eigenem Port (DNS-Rebinding).
//! - Schreibende Anfragen nur per `POST` mit Formular-Kodierung, passendem
//!   `Origin` (bzw. `Sec-Fetch-Site`) **und** dem Sitzungs-Token aus dem
//!   Formular (CSRF). Fremde Seiten können das Token nicht lesen.
//! - Strenge Content-Security-Policy, keine externen Ressourcen.
//! - `--nur-lesen` oder der Kopf `X-Funkloch-Nur-Lesen: 1` der Freigabe:
//!   Alle schreibenden Wege sind serverseitig gesperrt. Die Rechner bleiben
//!   nutzbar, weil sie nur lesen (`GET`).

use std::net::IpAddr;

use funkloch_core::i18n::Arg;
use funkloch_core::theme;
use serde_json::json;

use crate::ablage::{Ablage, Fehler, MAX_GROESSE};
use crate::datum::Datum;
use crate::energie;
use crate::http::{favicon, gleich, neues_token, Antwort, Headers};
use crate::listen::{saeubern, Checkliste, Teil};
use crate::rechnen;
use crate::seiten::{self, Ctx};
use crate::seiten_funk;
use crate::seiten_garten;
use crate::seiten_rechner::{self, Eingabe, EnergieFelder, Geraete, WasserFelder, WasserVorrat};
use crate::seiten_vorrat::{self, Ansicht, Werte, WOCHEN_MAX, WOCHEN_STANDARD};
use crate::suche;
use crate::texte::{dekodieren, paare, Texts};
use crate::vorlagen;
use crate::vorrat::{self, Sortierung};

/// Content-Security-Policy: nur eigene Dateien, Formulare nur an sich selbst.
pub const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
font-src 'self'; img-src 'self'; connect-src 'self'; form-action 'self'; base-uri 'none'; \
frame-ancestors 'none'";

/// Größter angenommener Anfrage-Inhalt.
pub const MAX_KOERPER: usize = MAX_GROESSE + 64 * 1024;

/// Kopf, mit dem die Freigabe meldet: Diese Anfrage kommt von einem anderen Gerät,
/// und das Modul ist ohne Zugangscode nur lesend freigegeben.
pub const NUR_LESEN_KOPF: &str = "X-Funkloch-Nur-Lesen";

const CSS: &str = include_str!("../web/vorsorge.css");
const JS: &str = include_str!("../web/vorsorge.js");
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
    /// Festes „heute“ (nur Tests); sonst die Systemuhr.
    heute: Option<Datum>,
}

impl App {
    /// Baut die App. `basis` ist das normalisierte Präfix (`http::normalize_base`).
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
            heute: None,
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

    fn ctx<'a>(&'a self, t: &'a Texts, nur_lesen: bool) -> Ctx<'a> {
        Ctx {
            t,
            basis: &self.basis,
            token: &self.token,
            nur_lesen,
            heute: self.heute.unwrap_or_else(Datum::heute),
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
        // Nur lesen: per Befehlszeile für alle, oder für diese Anfrage, wenn die
        // Freigabe es meldet (schreibendes Modul ohne Zugangscode, andere Geräte).
        // Die Freigabe verwirft den Kopf vom Browser und setzt ihn selbst; auf
        // Loopback kann ihn jeder setzen, hier sperrt er nur (kein Sicherheitsrisiko).
        let nur_lesen = self.nur_lesen || kopf.get(NUR_LESEN_KOPF).is_some_and(|v| v.trim() == "1");
        let c = self.ctx(t, nur_lesen);
        let (pfad, abfrage) = url.split_once('?').unwrap_or((url, ""));
        let pfad = pfad.split('#').next().unwrap_or("");
        let mut teile = Vec::new();
        for roh in pfad.split('/').skip(1) {
            match dekodieren(roh, false) {
                Some(s) if !s.chars().any(char::is_control) => teile.push(s),
                _ => return self.fehlerseite(&c, 400, "vorsorge-fehler-anfrage"),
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
        match methode {
            "GET" | "HEAD" => self.lesen(&c, &teile, &abfrage),
            "POST" => {
                if nur_lesen {
                    return self.fehlerseite(&c, 403, "vorsorge-fehler-nur-lesen");
                }
                let typ = kopf.get("Content-Type").unwrap_or_default();
                if !typ
                    .trim()
                    .to_ascii_lowercase()
                    .starts_with("application/x-www-form-urlencoded")
                {
                    return self.fehlerseite(&c, 415, "vorsorge-fehler-anfrage");
                }
                let Some(formular) = std::str::from_utf8(koerper).ok().map(paare) else {
                    return self.fehlerseite(&c, 400, "vorsorge-fehler-anfrage");
                };
                let token_ok = feld(&formular, "token").is_some_and(|tk| gleich(tk, &self.token));
                if !self.herkunft_ok(kopf) || !token_ok {
                    return self.fehlerseite(&c, 403, "vorsorge-fehler-sicherheit");
                }
                self.schreiben(&c, &teile, &formular)
            }
            _ => Antwort::text(405, "Nur GET, HEAD und POST\n").mit("Allow", "GET, HEAD, POST"),
        }
    }

    fn fehlerseite(&self, c: &Ctx<'_>, status: u16, schluessel: &str) -> Antwort {
        Antwort::html(status, seiten::fehler(c, &c.t.tr(schluessel)))
    }

    /// Fehler beim Lesen oder Schreiben als Seite.
    fn fehler_antwort(&self, c: &Ctx<'_>, e: &Fehler) -> Antwort {
        let (status, text) = match e {
            Fehler::NichtGefunden => (404, c.t.tr("vorsorge-fehler-nicht-gefunden")),
            Fehler::ZuGross => (413, c.t.tr("vorsorge-fehler-zu-gross")),
            Fehler::KeinUtf8 => (409, c.t.tr("vorsorge-fehler-kein-utf8")),
            Fehler::Konflikt => (409, c.t.tr("vorsorge-fehler-konflikt")),
            Fehler::Unlesbar(g) => return Antwort::html(409, seiten::fehler_unlesbar(c, g)),
            Fehler::Io(io) => {
                eprintln!("funkloch-vorsorge: Dateifehler: {io}");
                (
                    500,
                    c.t.tr_args(
                        "vorsorge-fehler-datei",
                        &[("grund", Arg::from(io.to_string()))],
                    ),
                )
            }
        };
        Antwort::html(status, seiten::fehler(c, &text))
    }

    /// Energie-Rechner; ist die Geräteliste nicht lesbar, steht dort der Grund.
    fn energie_seite(
        &self,
        c: &Ctx<'_>,
        felder: &EnergieFelder,
        hinweis: Option<(&str, bool)>,
        status: u16,
    ) -> Antwort {
        let kein_utf8 = c.t.tr("vorsorge-fehler-kein-utf8");
        let geladen = energie::laden(&self.ablage);
        let geraete = match &geladen {
            Ok((liste, _)) => Geraete::Liste(liste),
            Err(Fehler::Unlesbar(g)) => Geraete::Unlesbar(g),
            Err(Fehler::KeinUtf8) => Geraete::Unlesbar(&kein_utf8),
            Err(e) => return self.fehler_antwort(c, e),
        };
        Antwort::html(
            status,
            seiten_rechner::energie(c, &geraete, felder, hinweis),
        )
    }

    /// Übersicht der Vorräte; ist die Datei nicht lesbar, steht dort der Grund.
    fn vorrat_seite(
        &self,
        c: &Ctx<'_>,
        abfrage: &[(String, String)],
        hinweis: Option<(&str, bool)>,
        neu: Option<&Werte>,
        status: u16,
    ) -> Antwort {
        let sort = Sortierung::lesen(feld(abfrage, "sort").unwrap_or(""));
        let wochen = feld(abfrage, "wochen")
            .and_then(|w| w.trim().parse::<u32>().ok())
            .unwrap_or(WOCHEN_STANDARD)
            .min(WOCHEN_MAX);
        match vorrat::laden(&self.ablage) {
            Ok((v, _)) => Antwort::html(
                status,
                seiten_vorrat::uebersicht(
                    c,
                    &Ansicht {
                        vorrat: &v,
                        sort,
                        wochen,
                        hinweis,
                        neu,
                    },
                ),
            ),
            Err(Fehler::Unlesbar(g)) => Antwort::html(200, seiten_vorrat::unlesbar(c, &g)),
            Err(Fehler::KeinUtf8) => Antwort::html(
                200,
                seiten_vorrat::unlesbar(c, &c.t.tr("vorsorge-fehler-kein-utf8")),
            ),
            Err(e) => self.fehler_antwort(c, &e),
        }
    }

    fn lesen(&self, c: &Ctx<'_>, teile: &[&str], abfrage: &[(String, String)]) -> Antwort {
        let q = |name: &str| feld(abfrage, name);
        let gesperrt = || self.fehlerseite(c, 403, "vorsorge-fehler-nur-lesen");
        match teile {
            [] | [""] => {
                let ordner = self.ablage.ordner().display().to_string();
                Antwort::html(
                    200,
                    seiten::start(c, self.ordner_anzeigen.then_some(ordner.as_str())),
                )
            }
            ["health"] => Antwort::json(
                200,
                &json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION"), "suche": 1 }),
            ),
            ["api", "search"] => {
                let max = funkloch_core::suche::limit(q("limit"));
                let v: Vec<_> = suche::suchen(&self.ablage, c.t, q("q").unwrap_or(""), max)
                    .into_iter()
                    .map(|h| {
                        json!({
                            "title": h.title,
                            "snippet": h.snippet,
                            "url": c.url(&h.pfad),
                            "art": h.art,
                        })
                    })
                    .collect();
                Antwort::json(200, &serde_json::Value::Array(v))
            }
            ["static", "theme.css"] => {
                Antwort::neu(200, "text/css; charset=utf-8", self.theme_css.as_bytes())
            }
            ["static", "vorsorge.css"] => Antwort::neu(200, "text/css; charset=utf-8", CSS),
            ["static", "vorsorge.js"] => Antwort::neu(200, "text/javascript; charset=utf-8", JS),
            ["static", "schriften", name] => match FONTS.iter().find(|(n, _, _)| n == name) {
                Some((_, typ, daten)) => Antwort::neu(200, typ, daten.to_vec()),
                None => self.fehlerseite(c, 404, "vorsorge-fehler-seite"),
            },
            ["favicon.svg"] | ["favicon.ico"] => {
                Antwort::neu(200, "image/svg+xml", self.favicon.as_bytes())
            }
            ["wasser"] => {
                let feld = |name: &str, standard: Option<f64>, max: f64| {
                    Eingabe::lesen(q(name), standard, max)
                };
                let felder = WasserFelder {
                    personen: feld("personen", Some(1.0), 10_000.0),
                    tage: feld("tage", Some(rechnen::TAGE), 3650.0),
                    trinken: feld("trinken", Some(rechnen::TRINKEN_LITER), 1000.0),
                    hygiene: feld("hygiene", Some(rechnen::HYGIENE_LITER), 1000.0),
                };
                let geladen = vorrat::laden(&self.ablage);
                let lage = match &geladen {
                    Ok((v, _)) => {
                        let kategorie = c.t.tr("vorsorge-kategorie-wasser").to_lowercase();
                        let (mut liter, mut gezaehlt, mut andere) = (0.0, 0, Vec::new());
                        for e in v
                            .eintraege
                            .iter()
                            .filter(|e| e.kategorie.trim().to_lowercase() == kategorie)
                        {
                            match vorrat::liter(e) {
                                Some(menge) => {
                                    liter += menge;
                                    gezaehlt += 1;
                                }
                                None => andere.push(e),
                            }
                        }
                        WasserVorrat::Liste {
                            liter,
                            gezaehlt,
                            andere,
                        }
                    }
                    Err(_) => WasserVorrat::Unlesbar,
                };
                Antwort::html(200, seiten_rechner::wasser(c, &felder, &lage))
            }
            // Funk: nur Nachschlagen und Umsetzen; nichts wird gespeichert,
            // darum gehen diese Seiten auch im Nur-Lesen-Modus.
            ["funk"] => Antwort::html(200, seiten_funk::start(c)),
            ["funk", "buchstabieren"] => {
                Antwort::html(200, seiten_funk::buchstabieren(c, q("text").unwrap_or("")))
            }
            ["funk", "morse"] => Antwort::html(
                200,
                seiten_funk::morse(c, q("text").unwrap_or(""), q("richtung").unwrap_or("text")),
            ),
            ["funk", "frequenzen"] => Antwort::html(200, seiten_funk::frequenzen(c)),
            // Garten: nur Nachschlagen; nichts wird gespeichert (auch im Nur-Lesen-Modus).
            ["garten"] => {
                let monat = q("monat").and_then(|m| m.trim().parse::<u32>().ok());
                Antwort::html(200, seiten_garten::monat(c, monat))
            }
            ["garten", "kalender"] => Antwort::html(200, seiten_garten::kalender_seite(c)),
            ["energie"] => {
                let hinweis = if q("gespeichert").is_some() {
                    Some(c.t.tr("vorsorge-gespeichert"))
                } else if q("entfernt").is_some() {
                    Some(c.t.tr("vorsorge-energie-geraet-entfernt"))
                } else {
                    None
                };
                let hinweis = hinweis.as_deref().map(|m| (m, false));
                self.energie_seite(c, &energie_felder(abfrage), hinweis, 200)
            }
            ["energie", "geraet", nr, "loeschen"] => {
                if c.nur_lesen {
                    return gesperrt();
                }
                let Ok(nr) = nr.parse::<usize>() else {
                    return self.fehlerseite(c, 404, "vorsorge-fehler-seite");
                };
                let felder = energie_felder(abfrage);
                match energie::laden(&self.ablage) {
                    Ok((liste, fassung)) => match liste.get(nr) {
                        Some(g) => {
                            let frage = c.t.tr_args(
                                "vorsorge-energie-geraet-entfernen-frage",
                                &[("name", Arg::from(g.name.as_str()))],
                            );
                            let versteckt = format!(
                                "{}<input type=\"hidden\" name=\"abfrage\" value=\"{}\">",
                                seiten::fassung_feld(&fassung),
                                crate::texte::html(&felder.abfrage()),
                            );
                            Antwort::html(
                                200,
                                seiten::rueckfrage(
                                    c,
                                    &seiten::Rueckfrage {
                                        bereich: seiten::Bereich::Energie,
                                        titel: &c.t.tr("vorsorge-energie-geraet-entfernen-titel"),
                                        frage: &frage,
                                        hinweis: &c
                                            .t
                                            .tr("vorsorge-energie-geraet-entfernen-hinweis"),
                                        aktion: &c.url(&format!("/energie/geraet/{nr}/loeschen")),
                                        felder: &versteckt,
                                        ja: &c.t.tr("vorsorge-energie-geraet-entfernen-ja"),
                                        zurueck: &c.url(&format!("/energie?{}", felder.abfrage())),
                                    },
                                ),
                            )
                        }
                        None => self.fehlerseite(c, 404, "vorsorge-fehler-nicht-gefunden"),
                    },
                    Err(e) => self.fehler_antwort(c, &e),
                }
            }
            ["vorrat"] => {
                let hinweis = if q("gespeichert").is_some() {
                    Some(c.t.tr("vorsorge-gespeichert"))
                } else if q("entfernt").is_some() {
                    Some(c.t.tr("vorsorge-eintrag-geloescht"))
                } else {
                    None
                };
                let hinweis = hinweis.as_deref().map(|m| (m, false));
                self.vorrat_seite(c, abfrage, hinweis, None, 200)
            }
            ["vorrat", nr] => {
                if c.nur_lesen {
                    return gesperrt();
                }
                let Ok(nr) = nr.parse::<usize>() else {
                    return self.fehlerseite(c, 404, "vorsorge-fehler-seite");
                };
                match vorrat::laden(&self.ablage) {
                    Ok((v, fassung)) => match v.eintraege.get(nr) {
                        Some(e) => Antwort::html(
                            200,
                            seiten_vorrat::bearbeiten(c, nr, &Werte::aus(e), &v, &fassung, None),
                        ),
                        None => self.fehlerseite(c, 404, "vorsorge-fehler-nicht-gefunden"),
                    },
                    Err(e) => self.fehler_antwort(c, &e),
                }
            }
            ["vorrat", nr, "loeschen"] => {
                if c.nur_lesen {
                    return gesperrt();
                }
                let Ok(nr) = nr.parse::<usize>() else {
                    return self.fehlerseite(c, 404, "vorsorge-fehler-seite");
                };
                match vorrat::laden(&self.ablage) {
                    Ok((v, fassung)) => match v.eintraege.get(nr) {
                        Some(e) => {
                            let frage = c.t.tr_args(
                                "vorsorge-eintrag-loeschen-frage",
                                &[("name", Arg::from(e.name.as_str()))],
                            );
                            Antwort::html(
                                200,
                                seiten::rueckfrage(
                                    c,
                                    &seiten::Rueckfrage {
                                        bereich: seiten::Bereich::Vorrat,
                                        titel: &c.t.tr("vorsorge-eintrag-loeschen"),
                                        frage: &frage,
                                        hinweis: &c.t.tr("vorsorge-eintrag-loeschen-hinweis"),
                                        aktion: &c.url(&format!("/vorrat/{nr}/loeschen")),
                                        felder: &seiten::fassung_feld(&fassung),
                                        ja: &c.t.tr("vorsorge-eintrag-loeschen-ja"),
                                        zurueck: &c.url(&format!("/vorrat/{nr}")),
                                    },
                                ),
                            )
                        }
                        None => self.fehlerseite(c, 404, "vorsorge-fehler-nicht-gefunden"),
                    },
                    Err(e) => self.fehler_antwort(c, &e),
                }
            }
            ["liste", id, "entfernen", nr] => {
                if c.nur_lesen {
                    return gesperrt();
                }
                let Ok(nr) = nr.parse::<usize>() else {
                    return self.fehlerseite(c, 404, "vorsorge-fehler-seite");
                };
                match self.ablage.liste_lesen(id) {
                    Ok(l) => {
                        let punkt = l.liste.teile().into_iter().find_map(|t| match t {
                            Teil::Punkt(n, p) if n == nr => Some(p.text),
                            _ => None,
                        });
                        let Some(punkt) = punkt else {
                            return self.fehlerseite(c, 404, "vorsorge-fehler-nicht-gefunden");
                        };
                        let frage = c.t.tr_args(
                            "vorsorge-punkt-entfernen-frage",
                            &[
                                ("punkt", Arg::from(punkt)),
                                ("liste", Arg::from(l.titel.as_str())),
                            ],
                        );
                        Antwort::html(
                            200,
                            seiten::rueckfrage(
                                c,
                                &seiten::Rueckfrage {
                                    bereich: seiten::Bereich::Checklisten,
                                    titel: &c.t.tr("vorsorge-punkt-entfernen-titel"),
                                    frage: &frage,
                                    hinweis: &c.t.tr("vorsorge-punkt-entfernen-hinweis"),
                                    aktion: &c.liste_url(id, &format!("/entfernen/{nr}")),
                                    felder: &seiten::fassung_feld(&l.fassung),
                                    ja: &c.t.tr("vorsorge-punkt-entfernen-ja"),
                                    zurueck: &c.liste_url(id, ""),
                                },
                            ),
                        )
                    }
                    Err(e) => self.fehler_antwort(c, &e),
                }
            }
            ["checklisten"] => {
                let hinweis = q("geloescht").map(|_| c.t.tr("vorsorge-geloescht"));
                Antwort::html(
                    200,
                    seiten::checklisten(
                        c,
                        &self.ablage.listen(),
                        &vorlagen::alle(),
                        hinweis.as_deref(),
                    ),
                )
            }
            ["vorlage", kennung] => match vorlagen::finden(kennung) {
                Some(v) => Antwort::html(200, seiten::vorlage(c, &v)),
                None => self.fehlerseite(c, 404, "vorsorge-fehler-nicht-gefunden"),
            },
            ["liste", id] => match self.ablage.liste_lesen(id) {
                Ok(l) => Antwort::html(200, seiten::liste(c, &l, None)),
                Err(e @ (Fehler::KeinUtf8 | Fehler::ZuGross)) => {
                    let grund = match e {
                        Fehler::KeinUtf8 => c.t.tr("vorsorge-fehler-kein-utf8"),
                        _ => c.t.tr("vorsorge-fehler-zu-gross"),
                    };
                    Antwort::html(200, seiten::liste_unlesbar(c, id, &grund))
                }
                Err(e) => self.fehler_antwort(c, &e),
            },
            ["liste", id, "loeschen"] => {
                if c.nur_lesen {
                    return gesperrt();
                }
                match self.ablage.liste_lesen(id) {
                    Ok(l) => Antwort::html(200, seiten::liste_loeschen_frage(c, id, &l.titel)),
                    Err(Fehler::KeinUtf8 | Fehler::ZuGross) => Antwort::html(
                        200,
                        seiten::liste_loeschen_frage(c, id, crate::ablage::stamm(id)),
                    ),
                    Err(e) => self.fehler_antwort(c, &e),
                }
            }
            _ => self.fehlerseite(c, 404, "vorsorge-fehler-seite"),
        }
    }

    fn schreiben(&self, c: &Ctx<'_>, teile: &[&str], formular: &[(String, String)]) -> Antwort {
        let f = |name: &str| feld(formular, name);
        match teile {
            ["energie", "geraet"] | ["energie", "geraet", _, "loeschen"] => {
                // Die Eingaben des Rechners reisen mit, damit sie nach dem
                // Speichern wieder dastehen.
                let felder = energie_felder(&paare(f("abfrage").unwrap_or("")));
                let ergebnis = match teile {
                    [_, _, nr, _] => {
                        let Ok(nr) = nr.parse::<usize>() else {
                            return self.fehlerseite(c, 404, "vorsorge-fehler-seite");
                        };
                        energie::aendern(&self.ablage, f("fassung"), |liste| {
                            if nr >= liste.len() {
                                return Err(Fehler::NichtGefunden);
                            }
                            liste.remove(nr);
                            Ok(())
                        })
                    }
                    _ => match energie::aus_formular(|n| f(n).unwrap_or("").to_string()) {
                        Ok(g) => energie::aendern(&self.ablage, None, |liste| {
                            liste.push(g);
                            Ok(())
                        }),
                        Err(feldname) => {
                            let m = c.t.tr(match feldname {
                                "name" => "vorsorge-fehler-name",
                                "stunden" => "vorsorge-fehler-stunden",
                                _ => "vorsorge-fehler-zahl",
                            });
                            return self.energie_seite(c, &felder, Some((&m, true)), 400);
                        }
                    },
                };
                let was = if matches!(teile, [_, _, _, _]) {
                    "entfernt"
                } else {
                    "gespeichert"
                };
                match ergebnis {
                    Ok(()) => {
                        Antwort::weiter(c.url(&format!("/energie?{was}=1&{}", felder.abfrage())))
                    }
                    Err(Fehler::Konflikt) => {
                        let m = c.t.tr("vorsorge-fehler-konflikt");
                        self.energie_seite(c, &felder, Some((&m, true)), 409)
                    }
                    Err(e) => self.fehler_antwort(c, &e),
                }
            }
            ["vorrat", "neu"] => {
                let wert = |n: &str| f(n).unwrap_or("").to_string();
                let eintrag = match vorrat::aus_formular(wert) {
                    Ok(e) => e,
                    Err(feldname) => {
                        let m = feldfehler(c, feldname);
                        let werte = Werte::aus_formular(wert);
                        return self.vorrat_seite(c, &[], Some((&m, true)), Some(&werte), 400);
                    }
                };
                // Anhängen hängt nicht von der gesehenen Fassung ab.
                let ergebnis = vorrat::aendern(&self.ablage, None, |v| {
                    v.eintraege.push(eintrag);
                    Ok(())
                });
                match ergebnis {
                    Ok(()) => Antwort::weiter(c.url("/vorrat?gespeichert=1")),
                    Err(e) => self.fehler_antwort(c, &e),
                }
            }
            ["vorrat", nr, aktion @ ("speichern" | "loeschen")] => {
                let Ok(nr) = nr.parse::<usize>() else {
                    return self.fehlerseite(c, 404, "vorsorge-fehler-seite");
                };
                let fassung = f("fassung").unwrap_or("");
                let wert = |n: &str| f(n).unwrap_or("").to_string();
                let neu = if *aktion == "speichern" {
                    match vorrat::aus_formular(wert) {
                        Ok(e) => Some(e),
                        Err(feldname) => {
                            let m = feldfehler(c, feldname);
                            let v = vorrat::laden(&self.ablage)
                                .map(|(v, _)| v)
                                .unwrap_or_default();
                            let werte = Werte::aus_formular(wert);
                            return Antwort::html(
                                400,
                                seiten_vorrat::bearbeiten(c, nr, &werte, &v, fassung, Some(&m)),
                            );
                        }
                    }
                } else {
                    None
                };
                let geloescht = neu.is_none();
                let ergebnis = vorrat::aendern(&self.ablage, Some(fassung), |v| {
                    if nr >= v.eintraege.len() {
                        return Err(Fehler::NichtGefunden);
                    }
                    match neu {
                        Some(e) => v.eintraege[nr] = e,
                        None => {
                            v.eintraege.remove(nr);
                        }
                    }
                    Ok(())
                });
                match ergebnis {
                    Ok(()) if geloescht => Antwort::weiter(c.url("/vorrat?entfernt=1")),
                    Ok(()) => Antwort::weiter(c.url("/vorrat?gespeichert=1")),
                    // Inzwischen geändert: aktuelle Übersicht zeigen, nichts schreiben.
                    Err(Fehler::Konflikt) => {
                        let m = c.t.tr("vorsorge-fehler-konflikt");
                        self.vorrat_seite(c, &[], Some((&m, true)), None, 409)
                    }
                    Err(e) => self.fehler_antwort(c, &e),
                }
            }
            ["checklisten", "neu"] => {
                let vorlage = match f("vorlage").filter(|v| !v.is_empty()) {
                    Some(k) => match vorlagen::finden(k) {
                        Some(v) => Some(v),
                        None => return self.fehlerseite(c, 404, "vorsorge-fehler-nicht-gefunden"),
                    },
                    None => None,
                };
                let mut titel = saeubern(f("titel").unwrap_or(""));
                if titel.is_empty() {
                    titel = vorlage
                        .as_ref()
                        .map_or_else(|| c.t.tr("vorsorge-neue-liste"), |v| v.titel.clone());
                }
                let punkte = vorlage
                    .as_ref()
                    .map(|v| v.liste.punkte())
                    .unwrap_or_default();
                let liste = Checkliste::neu(&titel, punkte.iter().map(|p| p.text));
                match self.ablage.liste_anlegen(&titel, &liste) {
                    Ok(id) => Antwort::weiter(c.liste_url(&id, "")),
                    Err(e) => self.fehler_antwort(c, &e),
                }
            }
            ["liste", id, aktion @ ("speichern" | "ergaenzen" | "zuruecksetzen")] => {
                let fassung = f("fassung").unwrap_or("");
                let ergebnis = self.ablage.liste_aendern(id, fassung, |l| match *aktion {
                    "speichern" => {
                        let haken: Vec<usize> = formular
                            .iter()
                            .filter(|(k, _)| k == "p")
                            .filter_map(|(_, v)| v.parse().ok())
                            .collect();
                        l.haken_setzen(&haken);
                        true
                    }
                    "ergaenzen" => l.ergaenzen(f("text").unwrap_or("")),
                    _ => {
                        l.zuruecksetzen();
                        true
                    }
                });
                match ergebnis {
                    // „Entfernen“ neben einem Punkt: die Haken sind gespeichert, entfernt
                    // wird erst nach der Rückfrage.
                    Ok(()) if *aktion == "speichern" && f("entfernen").is_some() => {
                        let nr = f("entfernen").and_then(|v| v.parse::<usize>().ok());
                        match nr {
                            Some(nr) => {
                                Antwort::weiter(c.liste_url(id, &format!("/entfernen/{nr}")))
                            }
                            None => self.fehlerseite(c, 404, "vorsorge-fehler-seite"),
                        }
                    }
                    Ok(()) => Antwort::weiter(c.liste_url(id, "")),
                    // Inzwischen geändert: aktuelle Liste zeigen, nichts schreiben.
                    Err(Fehler::Konflikt) => match self.ablage.liste_lesen(id) {
                        Ok(l) => {
                            let m = c.t.tr("vorsorge-fehler-konflikt");
                            Antwort::html(409, seiten::liste(c, &l, Some((&m, true))))
                        }
                        Err(e) => self.fehler_antwort(c, &e),
                    },
                    Err(e) => self.fehler_antwort(c, &e),
                }
            }
            ["liste", id, "entfernen", nr] => {
                let Ok(nr) = nr.parse::<usize>() else {
                    return self.fehlerseite(c, 404, "vorsorge-fehler-seite");
                };
                let mut gefunden = false;
                let ergebnis = self
                    .ablage
                    .liste_aendern(id, f("fassung").unwrap_or(""), |l| {
                        gefunden = l.entfernen(nr);
                        gefunden
                    });
                match ergebnis {
                    Ok(()) if gefunden => Antwort::weiter(c.liste_url(id, "")),
                    Ok(()) => self.fehlerseite(c, 404, "vorsorge-fehler-nicht-gefunden"),
                    Err(Fehler::Konflikt) => match self.ablage.liste_lesen(id) {
                        Ok(l) => {
                            let m = c.t.tr("vorsorge-fehler-konflikt");
                            Antwort::html(409, seiten::liste(c, &l, Some((&m, true))))
                        }
                        Err(e) => self.fehler_antwort(c, &e),
                    },
                    Err(e) => self.fehler_antwort(c, &e),
                }
            }
            ["liste", id, "loeschen"] => match self.ablage.liste_loeschen(id) {
                Ok(()) => Antwort::weiter(c.url("/checklisten?geloescht=1")),
                Err(e) => self.fehler_antwort(c, &e),
            },
            _ => self.fehlerseite(c, 404, "vorsorge-fehler-seite"),
        }
    }
}

/// Felder des Energie-Rechners aus der Abfrage; fehlt ein Feld ganz, gilt
/// sein Richtwert (nur Abschlag und Zellspannung haben einen).
fn energie_felder(abfrage: &[(String, String)]) -> EnergieFelder {
    let e = |name: &str, standard: Option<f64>, max: f64| {
        Eingabe::lesen(feld(abfrage, name), standard, max)
    };
    EnergieFelder {
        wh: e("wh", None, 1.0e7),
        mah: e("mah", None, 1.0e8),
        volt: e("volt", Some(rechnen::ZELLSPANNUNG_VOLT), 1000.0),
        abschlag: e("abschlag", Some(rechnen::ABSCHLAG_PROZENT), 100.0),
        tank: e("tank", None, 1.0e5),
        verbrauch: e("verbrauch", None, 1000.0),
        betrieb: e("betrieb", None, 24.0),
    }
}

/// Meldung zu einem Formularfeld, das nicht passt.
fn feldfehler(c: &Ctx<'_>, feldname: &str) -> String {
    c.t.tr(match feldname {
        "name" => "vorsorge-fehler-name",
        "haltbar" => "vorsorge-fehler-haltbar",
        _ => "vorsorge-fehler-zahl",
    })
}

/// Wert eines Feldes aus Abfrage oder Formular.
fn feld<'a>(paare: &'a [(String, String)], name: &str) -> Option<&'a str> {
    paare
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texte::kodieren;
    use crate::{morse, tafeln};

    const HOST: (&str, &str) = ("Host", "127.0.0.1:8123");
    const FORM: (&str, &str) = ("Content-Type", "application/x-www-form-urlencoded");

    fn app(nur_lesen: bool, basis: &str) -> (tempfile::TempDir, App) {
        let d = tempfile::tempdir().unwrap();
        let ab = Ablage::oeffnen(d.path().join("v")).unwrap();
        let mut a = App::new(ab, "de", 8123, basis, nur_lesen);
        a.heute = Some(Datum {
            jahr: 2026,
            monat: 12,
            tag: 1,
        });
        (d, a)
    }

    fn body(a: &Antwort) -> String {
        String::from_utf8(a.inhalt.clone()).unwrap()
    }

    fn get(a: &App, url: &str) -> Antwort {
        a.handle(&a.texte(), "GET", url, &[HOST], b"")
    }

    /// POST mit Token; `felder` schon kodiert (`a=1&b=2`).
    fn post(a: &App, url: &str, felder: &str) -> Antwort {
        let k = format!("token={}&{felder}", a.token);
        a.handle(&a.texte(), "POST", url, &[HOST, FORM], k.as_bytes())
    }

    fn fassung(a: &App, id: &str) -> String {
        a.ablage.liste_lesen(id).unwrap().fassung
    }

    fn datei(a: &App, id: &str) -> String {
        std::fs::read_to_string(a.ablage.ordner().join("listen").join(id)).unwrap()
    }

    #[test]
    fn host_check() {
        let (_d, a) = app(false, "");
        for ok in ["127.0.0.1:8123", "localhost:8123", "[::1]:8123"] {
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
        let r = a.handle(&a.texte(), "GET", "/", &[("Host", "evil.example")], b"");
        assert_eq!(r.status, 403);
    }

    #[test]
    fn grundseiten_und_koepfe() {
        let (_d, a) = app(false, "");
        let r = get(&a, "/");
        assert_eq!(r.status, 200);
        assert_eq!(r.kopfzeile("Content-Security-Policy"), Some(CSP));
        assert_eq!(r.kopfzeile("X-Content-Type-Options"), Some("nosniff"));
        let s = body(&r);
        for teil in ["Checklisten", "Vorräte", "Wasser", "Energie", "Funk"] {
            assert!(s.contains(teil), "{teil}");
        }
        assert!(!s.contains("style=") && !s.contains("onclick"));
        let h = get(&a, "/health");
        let v: serde_json::Value = serde_json::from_slice(&h.inhalt).unwrap();
        assert_eq!(v["status"], "ok");
        assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
        for (pfad, typ) in [
            ("/static/theme.css", "text/css"),
            ("/static/vorsorge.css", "text/css"),
            ("/static/vorsorge.js", "text/javascript"),
            ("/static/schriften/barlow-400.woff2", "font/woff2"),
            ("/static/schriften/OFL-Barlow.txt", "text/plain"),
            ("/favicon.svg", "image/svg+xml"),
        ] {
            let r = get(&a, pfad);
            assert_eq!(r.status, 200, "{pfad}");
            assert!(r.kopfzeile("Content-Type").unwrap().starts_with(typ));
        }
        assert_eq!(get(&a, "/gibtsnicht").status, 404);
        assert_eq!(get(&a, "/static/schriften/x.woff2").status, 404);
        assert_eq!(get(&a, "/liste/..%2Fx.md").status, 404);
        assert_eq!(get(&a, "/%ff").status, 400);
        let r = a.handle(&a.texte(), "DELETE", "/", &[HOST], b"");
        assert_eq!(r.status, 405);
    }

    #[test]
    fn nur_ungepruefte_vorlagen_sind_als_entwurf_gekennzeichnet() {
        let (_d, a) = app(false, "");
        let s = body(&get(&a, "/checklisten"));
        assert!(s.contains("Entwurf"));
        for v in vorlagen::alle() {
            assert!(s.contains(&format!("/vorlage/{}", v.kennung)));
            let seite = body(&get(&a, &format!("/vorlage/{}", v.kennung)));
            if v.entwurf {
                assert!(seite.contains("Entwurf"), "{}", v.kennung);
                assert!(!seite.contains("bbk.bund.de"), "{}", v.kennung);
            } else {
                assert!(
                    !seite.contains("Diese Vorlage ist ein Entwurf"),
                    "{}",
                    v.kennung
                );
                assert!(seite.contains("abgerufen am 02.12.2026") && seite.contains("bbk.bund.de"));
            }
            assert!(seite.contains("Stand: 01.12.2026"));
            assert!(
                seite.contains("disabled"),
                "Vorlage lässt sich nicht abhaken"
            );
        }
        assert_eq!(get(&a, "/vorlage/nix").status, 404);
    }

    #[test]
    fn liste_anlegen_abhaken_ergaenzen_zuruecksetzen_loeschen() {
        let (_d, a) = app(false, "");
        let r = post(&a, "/checklisten/neu", "vorlage=auto&titel=Unser+Auto");
        assert_eq!(r.status, 303);
        assert_eq!(r.kopfzeile("Location"), Some("/liste/Unser%20Auto.md"));
        let id = "Unser Auto.md";
        assert!(datei(&a, id).starts_with("# Unser Auto\n\n- [ ] Warndreieck"));
        let s = body(&get(&a, "/liste/Unser%20Auto.md"));
        assert!(s.contains("0 von 12 erledigt"), "{s}");
        assert!(s.contains("name=\"p\" value=\"11\""));

        // Abhaken: genau die geschickten Punkte sind danach erledigt.
        let f = fassung(&a, id);
        let r = post(
            &a,
            "/liste/Unser%20Auto.md/speichern",
            &format!("fassung={f}&p=0&p=2"),
        );
        assert_eq!(r.status, 303);
        let text = datei(&a, id);
        assert_eq!(text.matches("- [x]").count(), 2);
        assert!(text.contains("- [x] Warndreieck"));
        assert!(body(&get(&a, "/liste/Unser%20Auto.md")).contains("2 von 12 erledigt"));

        // Alte Fassung (zweites Fenster): nichts schreiben, 409 mit Hinweis.
        let r = post(
            &a,
            "/liste/Unser%20Auto.md/speichern",
            &format!("fassung={f}"),
        );
        assert_eq!(r.status, 409);
        assert!(body(&r).contains("inzwischen geändert"));
        assert_eq!(datei(&a, id), text);

        // Eigenen Punkt ergänzen, einen entfernen.
        let f = fassung(&a, id);
        let r = post(
            &a,
            "/liste/Unser%20Auto.md/ergaenzen",
            &format!("fassung={f}&text=Kindersitz+%3Cb%3E"),
        );
        assert_eq!(r.status, 303);
        assert!(datei(&a, id).contains("- [ ] Kindersitz <b>\n"));
        let s = body(&get(&a, "/liste/Unser%20Auto.md"));
        assert!(s.contains("Kindersitz &lt;b&gt;") && !s.contains("Kindersitz <b>"));
        let f = fassung(&a, id);
        // „Entfernen“ speichert die Haken, entfernt aber noch nichts: erst Rückfrage.
        let r = post(
            &a,
            "/liste/Unser%20Auto.md/speichern",
            &format!("fassung={f}&p=0&p=2&entfernen=12"),
        );
        assert_eq!(
            r.kopfzeile("Location"),
            Some("/liste/Unser%20Auto.md/entfernen/12")
        );
        assert!(datei(&a, id).contains("Kindersitz"));
        assert_eq!(datei(&a, id).matches("- [x]").count(), 2);
        let frage = body(&get(&a, "/liste/Unser%20Auto.md/entfernen/12"));
        assert!(frage.contains("Kindersitz &lt;b&gt;") && frage.contains("Ja, entfernen"));
        assert!(frage.contains("Abbrechen"));
        assert_eq!(get(&a, "/liste/Unser%20Auto.md/entfernen/99").status, 404);
        assert_eq!(get(&a, "/liste/Unser%20Auto.md/entfernen/x").status, 404);
        // Abbrechen ist nur ein Link: die Datei bleibt, wie sie ist.
        assert!(frage.contains("href=\"/liste/Unser%20Auto.md\""));
        assert!(datei(&a, id).contains("Kindersitz"));
        // Veraltete Fassung: nichts passiert.
        let r = post(&a, "/liste/Unser%20Auto.md/entfernen/12", "fassung=alt");
        assert_eq!(r.status, 409);
        assert!(datei(&a, id).contains("Kindersitz"));
        // Bestätigt.
        let f = fassung(&a, id);
        let r = post(
            &a,
            "/liste/Unser%20Auto.md/entfernen/12",
            &format!("fassung={f}"),
        );
        assert_eq!(r.kopfzeile("Location"), Some("/liste/Unser%20Auto.md"));
        let text = datei(&a, id);
        assert!(!text.contains("Kindersitz"));
        assert_eq!(
            text.matches("- [x]").count(),
            2,
            "Haken bleiben beim Entfernen"
        );

        // Zurücksetzen.
        let f = fassung(&a, id);
        let r = post(
            &a,
            "/liste/Unser%20Auto.md/zuruecksetzen",
            &format!("fassung={f}"),
        );
        assert_eq!(r.status, 303);
        assert_eq!(datei(&a, id).matches("- [x]").count(), 0);

        // Löschen: erst Rückfrage, dann Papierkorb.
        assert!(body(&get(&a, "/liste/Unser%20Auto.md/loeschen")).contains("papierkorb"));
        let r = post(&a, "/liste/Unser%20Auto.md/loeschen", "");
        assert_eq!(r.kopfzeile("Location"), Some("/checklisten?geloescht=1"));
        assert!(a.ablage.ordner().join("papierkorb").join(id).exists());
        assert_eq!(get(&a, "/liste/Unser%20Auto.md").status, 404);

        // Leere Liste ohne Titel.
        let r = post(&a, "/checklisten/neu", "titel=");
        assert_eq!(r.kopfzeile("Location"), Some("/liste/Neue%20Liste.md"));
        assert_eq!(post(&a, "/checklisten/neu", "vorlage=nix").status, 404);
    }

    #[test]
    fn von_hand_geaenderte_und_kaputte_dateien() {
        let (_d, a) = app(false, "");
        let ordner = a.ablage.ordner().join("listen");
        std::fs::write(
            ordner.join("Hand.md"),
            "Notiz ohne Titel\n\n## Teil A\n* [X] eins\n\nfreier Text\n",
        )
        .unwrap();
        let s = body(&get(&a, "/liste/Hand.md"));
        assert!(s.contains("<h1>Hand</h1>"));
        assert!(s.contains("<h2>Teil A</h2>") && s.contains("freier Text"));
        let f = fassung(&a, "Hand.md");
        post(
            &a,
            "/liste/Hand.md/ergaenzen",
            &format!("fassung={f}&text=zwei"),
        );
        assert_eq!(
            datei(&a, "Hand.md"),
            "Notiz ohne Titel\n\n## Teil A\n* [x] eins\n* [ ] zwei\n\nfreier Text\n"
        );

        std::fs::write(ordner.join("Kaputt.md"), b"\xff\xfe").unwrap();
        let r = get(&a, "/liste/Kaputt.md");
        assert_eq!(r.status, 200);
        assert!(body(&r).contains("wird nichts überschrieben"));
        assert!(body(&get(&a, "/checklisten")).contains("nicht lesbar"));
        let r = post(&a, "/liste/Kaputt.md/ergaenzen", "fassung=x&text=a");
        assert_eq!(r.status, 409);
        assert_eq!(
            std::fs::read(ordner.join("Kaputt.md")).unwrap(),
            b"\xff\xfe"
        );
    }

    #[test]
    fn schreiben_nur_mit_token_und_herkunft() {
        let (_d, a) = app(false, "");
        let t = a.texte();
        let k = format!("token={}&titel=X", a.token);
        // Ohne Token.
        let r = a.handle(&t, "POST", "/checklisten/neu", &[HOST, FORM], b"titel=X");
        assert_eq!(r.status, 403);
        // Fremde Herkunft trotz Token.
        for fremd in [
            ("Origin", "http://evil.example"),
            ("Origin", "null"),
            ("Sec-Fetch-Site", "cross-site"),
        ] {
            let r = a.handle(
                &t,
                "POST",
                "/checklisten/neu",
                &[HOST, FORM, fremd],
                k.as_bytes(),
            );
            assert_eq!(r.status, 403, "{fremd:?}");
        }
        // Falscher Inhaltstyp.
        let r = a.handle(
            &t,
            "POST",
            "/checklisten/neu",
            &[HOST, ("Content-Type", "text/plain")],
            k.as_bytes(),
        );
        assert_eq!(r.status, 415);
        assert!(a.ablage.listen().is_empty());
        // Eigene Herkunft, auch über die Freigabe (X-Forwarded-Host).
        let r = a.handle(
            &t,
            "POST",
            "/checklisten/neu",
            &[HOST, FORM, ("Origin", "http://127.0.0.1:8123")],
            k.as_bytes(),
        );
        assert_eq!(r.status, 303);
        let r = a.handle(
            &t,
            "POST",
            "/checklisten/neu",
            &[
                HOST,
                FORM,
                ("Origin", "http://funkloch.local:8080"),
                ("X-Forwarded-Host", "funkloch.local:8080"),
            ],
            k.as_bytes(),
        );
        assert_eq!(r.status, 303);
        assert_eq!(a.ablage.listen().len(), 2);
    }

    #[test]
    fn nur_lesen_per_schalter_und_per_kopf() {
        let (_d, a) = app(false, "/vorsorge");
        post(&a, "/checklisten/neu", "vorlage=auto&titel=A");
        let t = a.texte();
        let kopf = [HOST, FORM, (NUR_LESEN_KOPF, "1")];
        // Mit dem Kopf der Freigabe: ansehen ja, ändern nein, keine Formulare.
        let r = a.handle(&t, "GET", "/vorsorge/liste/A.md", &kopf, b"");
        assert_eq!(r.status, 200);
        let s = body(&r);
        assert!(s.contains("Warndreieck") && s.contains("nur ansehen"));
        assert!(!s.contains("<form") && !s.contains("name=\"token\""));
        assert!(s.contains("href=\"/vorsorge/checklisten\""));
        assert!(!body(&a.handle(&t, "GET", "/checklisten", &kopf, b"")).contains("<form"));
        assert!(!body(&a.handle(&t, "GET", "/vorlage/auto", &kopf, b"")).contains("<form"));
        assert_eq!(
            a.handle(&t, "GET", "/liste/A.md/loeschen", &kopf, b"")
                .status,
            403
        );
        let k = format!("token={}&fassung={}&p=0", a.token, fassung(&a, "A.md"));
        let r = a.handle(&t, "POST", "/liste/A.md/speichern", &kopf, k.as_bytes());
        assert_eq!(r.status, 403);
        assert_eq!(datei(&a, "A.md").matches("[x]").count(), 0);
        // Ohne den Kopf geht es.
        let r = a.handle(
            &t,
            "POST",
            "/liste/A.md/speichern",
            &[HOST, FORM],
            k.as_bytes(),
        );
        assert_eq!(r.status, 303);
        assert_eq!(r.kopfzeile("Location"), Some("/vorsorge/liste/A.md"));

        // Schalter --nur-lesen: für alle gesperrt; der Ordner wird hinter einem
        // Präfix nicht gezeigt.
        let (_d2, b) = app(true, "");
        assert_eq!(post(&b, "/checklisten/neu", "titel=X").status, 403);
        assert!(b.ablage.listen().is_empty());
        assert!(!body(&get(&b, "/checklisten")).contains("<form"));
        let ordner = a.ablage.ordner().display().to_string();
        assert!(!body(&get(&a, "/")).contains(&ordner));
        assert!(body(&get(&b, "/")).contains(&html_text(&b.ablage.ordner().display().to_string())));
    }

    fn vorrat_datei(a: &App) -> String {
        std::fs::read_to_string(a.ablage.ordner().join(vorrat::DATEI)).unwrap()
    }

    fn vorrat_fassung(a: &App) -> String {
        vorrat::laden(&a.ablage).unwrap().1
    }

    /// Vier Einträge; „heute“ ist in den Tests der 01.12.2026.
    fn vorrat_fuellen(a: &App) {
        for felder in [
            "name=Wasser+still&menge=12&einheit=Liter&kategorie=Wasser&ort=Keller&haltbar=2027-06",
            "name=Bohnen&menge=4&einheit=Dosen&kategorie=Lebensmittel&haltbar=11%2F2026",
            "name=Zwieback&menge=2&einheit=Packungen&kategorie=Lebensmittel&haltbar=2026-12&notiz=oben+links",
            "name=Kerzen&menge=10&einheit=St%C3%BCck",
        ] {
            let r = post(a, "/vorrat/neu", felder);
            assert_eq!(r.status, 303, "{felder}");
            assert_eq!(r.kopfzeile("Location"), Some("/vorrat?gespeichert=1"));
        }
    }

    #[test]
    fn vorrat_liste_zustand_sortierung_summen() {
        let (_d, a) = app(false, "");
        assert!(body(&get(&a, "/vorrat")).contains("Noch nichts eingetragen"));
        vorrat_fuellen(&a);
        let s = body(&get(&a, "/vorrat"));
        assert!(s.contains("4 Einträge") && s.contains("Stand: 01.12.2026"));
        // Zustand als Text (und Zeichen), nicht nur Farbe.
        assert!(s.contains("Ein Eintrag ist abgelaufen."));
        assert!(s.contains("Ein Eintrag läuft in den nächsten 8 Wochen ab."));
        for text in [
            "abgelaufen</span>",
            "läuft bald ab</span>",
            "haltbar</span>",
            "ohne Angabe</span>",
        ] {
            assert!(s.contains(text), "{text}");
        }
        assert!(s.contains("11/2026") && s.contains("06/2027") && s.contains("oben links"));
        // Standard: nach Haltbarkeit, ohne Angabe am Ende.
        let reihenfolge = |s: &str, namen: &[&str]| {
            let stellen: Vec<usize> = namen
                .iter()
                .map(|n| s.find(&format!("<td class=\"name\">{n}")).unwrap())
                .collect();
            assert!(stellen.windows(2).all(|w| w[0] < w[1]), "{namen:?}");
        };
        reihenfolge(&s, &["Bohnen", "Zwieback", "Wasser still", "Kerzen"]);
        let nach_name = body(&get(&a, "/vorrat?sort=name&wochen=0"));
        reihenfolge(
            &nach_name,
            &["Bohnen", "Kerzen", "Wasser still", "Zwieback"],
        );
        // Vorwarnzeit 0: Dezember gilt bis zum 31., also noch nicht „bald“.
        assert!(!nach_name.contains("läuft bald ab</span>"));
        assert!(body(&get(&a, "/vorrat?wochen=5")).contains("in den nächsten 5 Wochen ab."));
        // Summen je Kategorie und Einheit.
        assert!(s.contains("Summen je Kategorie"));
        assert!(s.contains("4 Dosen · 2 Packungen") && s.contains("12 Liter"));
        assert!(s.contains("ohne Kategorie"));
        // Datei ist von Hand lesbar.
        let datei = vorrat_datei(&a);
        assert!(datei.contains("[[eintrag]]\nname = \"Bohnen\"\nmenge = 4\neinheit = \"Dosen\"\nkategorie = \"Lebensmittel\"\nhaltbar_bis = \"2026-11\"\n"));
    }

    #[test]
    fn vorrat_aendern_loeschen_und_fehleingaben() {
        let (_d, a) = app(false, "");
        vorrat_fuellen(&a);
        let s = body(&get(&a, "/vorrat/1"));
        assert!(s.contains("value=\"Bohnen\"") && s.contains("value=\"2026-11\""));
        assert_eq!(get(&a, "/vorrat/99").status, 404);
        assert_eq!(get(&a, "/vorrat/x").status, 404);

        let f = vorrat_fassung(&a);
        let r = post(
            &a,
            "/vorrat/1/speichern",
            &format!("fassung={f}&name=Bohnen+wei%C3%9F&menge=3%2C5&einheit=kg&haltbar="),
        );
        assert_eq!(r.status, 303);
        let datei = vorrat_datei(&a);
        assert!(datei.contains("name = \"Bohnen weiß\"\nmenge = 3.5\neinheit = \"kg\"\n\n"));
        // Alte Fassung: nichts schreiben.
        let r = post(&a, "/vorrat/1/speichern", &format!("fassung={f}&name=X"));
        assert_eq!(r.status, 409);
        assert!(body(&r).contains("inzwischen geändert"));
        assert_eq!(vorrat_datei(&a), datei);
        let r = post(&a, "/vorrat/0/loeschen", &format!("fassung={f}"));
        assert_eq!(r.status, 409);
        assert_eq!(vorrat_datei(&a), datei);

        // Fehleingaben: Meldung, Eingaben bleiben stehen, nichts geschrieben.
        let f = vorrat_fassung(&a);
        for (felder, meldung) in [
            ("name=&menge=1", "Bitte einen Namen"),
            ("name=Reis&menge=viel", "keine Zahl"),
            ("name=Reis&menge=-2", "keine Zahl"),
            ("name=Reis&haltbar=13%2F2027", "Monat und Jahr"),
        ] {
            let r = post(&a, "/vorrat/neu", felder);
            assert_eq!(r.status, 400, "{felder}");
            assert!(body(&r).contains(meldung), "{felder}");
            let r = post(&a, "/vorrat/1/speichern", &format!("fassung={f}&{felder}"));
            assert_eq!(r.status, 400, "{felder}");
            assert!(body(&r).contains(meldung), "{felder}");
        }
        assert!(body(&post(&a, "/vorrat/neu", "name=Reis&menge=viel")).contains("value=\"viel\""));
        assert_eq!(vorrat_datei(&a), datei);

        let r = post(&a, "/vorrat/1/loeschen", &format!("fassung={f}"));
        assert_eq!(r.kopfzeile("Location"), Some("/vorrat?entfernt=1"));
        assert!(!vorrat_datei(&a).contains("Bohnen"));
        assert!(body(&get(&a, "/vorrat")).contains("3 Einträge"));
        let f = vorrat_fassung(&a);
        assert_eq!(
            post(&a, "/vorrat/7/loeschen", &format!("fassung={f}")).status,
            404
        );
    }

    #[test]
    fn vorrat_kaputte_datei_und_nur_lesen() {
        let (_d, a) = app(false, "");
        vorrat_fuellen(&a);
        let t = a.texte();
        // Nur lesen: Liste ja, Formulare und Ändern nein.
        let kopf = [HOST, FORM, (NUR_LESEN_KOPF, "1")];
        let s = body(&a.handle(&t, "GET", "/vorrat", &kopf, b""));
        assert!(
            s.contains("Bohnen") && !s.contains("method=\"post\"") && !s.contains("/vorrat/1\"")
        );
        assert_eq!(a.handle(&t, "GET", "/vorrat/1", &kopf, b"").status, 403);
        let k = format!("token={}&name=X", a.token);
        assert_eq!(
            a.handle(&t, "POST", "/vorrat/neu", &kopf, k.as_bytes())
                .status,
            403
        );

        // Von Hand kaputt gemacht: Grund zeigen, nichts überschreiben.
        let pfad = a.ablage.ordner().join(vorrat::DATEI);
        let kaputt = "[[eintrag]]\nname = \"Reis\"\nmenge = \"zwei\"\n";
        std::fs::write(&pfad, kaputt).unwrap();
        let r = get(&a, "/vorrat");
        assert_eq!(r.status, 200);
        let s = body(&r);
        // Deutscher Satz, Datei genannt, technischer Grund nur klein darunter.
        assert!(s.contains("Die Datei „vorrat.toml“ lässt sich nicht lesen"));
        assert!(s.contains("Es wurde nichts verändert") && s.contains("benenne die Datei um"));
        assert!(s.contains("Technische Angabe") && s.contains("class=\"grund technik\""));
        assert!(s.contains("menge") && !s.contains("method=\"post\""));
        let s = body(&post(&a, "/vorrat/neu", "name=Neu"));
        assert!(s.contains("Eine Datei im Datenordner lässt sich nicht lesen"));
        assert!(
            s.contains("Technische Angabe") && !s.contains("Die Datei lässt sich nicht lesen:")
        );
        assert_eq!(post(&a, "/vorrat/neu", "name=Neu").status, 409);
        assert_eq!(post(&a, "/vorrat/0/loeschen", "fassung=x").status, 409);
        assert_eq!(get(&a, "/vorrat/0").status, 409);
        assert_eq!(std::fs::read_to_string(&pfad).unwrap(), kaputt);
    }

    #[test]
    fn wasser_rechner_mit_vorrat() {
        let (_d, a) = app(false, "");
        // Erster Aufruf: Richtwerte stehen in den Feldern und sind gekennzeichnet.
        let s = body(&get(&a, "/wasser"));
        assert!(
            s.contains("name=\"trinken\" value=\"2\"") && s.contains("name=\"tage\" value=\"10\"")
        );
        assert!(
            s.contains("Richtwert")
                && s.contains("Annahme")
                && s.contains("Empfehlung des BBK")
                && s.contains("bbk.bund.de")
        );
        assert!(s.contains("bkochen") && !s.to_lowercase().contains("chlor"));
        assert!(s.contains("1 × 10 × 2 l = 20 l") && s.contains("20 l + 20 l = 40 l"));
        assert!(s.contains("nichts in der Kategorie „Wasser“"));

        vorrat_fuellen(&a);
        post(
            &a,
            "/vorrat/neu",
            "name=Saft&menge=1500&einheit=ml&kategorie=wasser",
        );
        post(
            &a,
            "/vorrat/neu",
            "name=Kiste&menge=2&einheit=Kisten&kategorie=Wasser",
        );
        let s = body(&get(
            &a,
            "/wasser?personen=3&tage=10&trinken=2&hygiene=1%2C5",
        ));
        assert!(s.contains("3 × 10 × 2 l = 60 l") && s.contains("3 × 10 × 1,5 l = 45 l"));
        assert!(s.contains("60 l + 45 l = 105 l"));
        // Vorrat: 12 l + 1,5 l; die Kiste zählt nicht mit, wird aber genannt.
        assert!(s.contains("2 Einträge") && s.contains("105 l − 13,5 l = 91,5 l"));
        assert!(s.contains("fehlen noch") && s.contains("Kiste (2 Kisten)"));
        assert!(
            s.contains("13,5 l ÷ 10,5 l = 1,29 Tage") && s.contains("13,5 l ÷ 6 l = 2,25 Tage")
        );
        let s = body(&get(&a, "/wasser?personen=1&tage=3&trinken=2&hygiene=0"));
        assert!(s.contains("der Vorrat reicht") && s.contains("13,5 l − 6 l = 7,5 l"));

        // Falsche oder fehlende Eingaben: Meldung statt Ergebnis, Eingabe bleibt stehen.
        let s = body(&get(
            &a,
            "/wasser?personen=viele&tage=10&trinken=2&hygiene=2",
        ));
        assert!(
            s.contains("keine Zahl") && s.contains("value=\"viele\"") && !s.contains("Bedarf</h2>")
        );
        let s = body(&get(&a, "/wasser?personen=&tage=10&trinken=2&hygiene=2"));
        assert!(s.contains("alle Felder") && !s.contains("Bedarf</h2>"));
        // Vorratsdatei kaputt: Rechner geht weiter, Vergleich entfällt mit Hinweis.
        std::fs::write(a.ablage.ordner().join(vorrat::DATEI), "kaputt").unwrap();
        let s = body(&get(&a, "/wasser"));
        assert!(s.contains("= 40 l") && s.contains("keinen Vergleich"));
    }

    #[test]
    fn energie_rechner_mit_geraeten() {
        let (_d, a) = app(false, "");
        let s = body(&get(&a, "/energie"));
        assert!(s.contains("Noch kein Gerät") && s.contains("name=\"abschlag\" value=\"20\""));
        assert!(s.contains("name=\"volt\" value=\"3,7\"") && s.contains("Verluste oft höher"));
        // Ohne Geräte: nutzbare Energie, aber keine Tage.
        let s = body(&get(
            &a,
            "/energie?wh=&mah=20000&volt=3%2C7&abschlag=20&tank=&verbrauch=&betrieb=",
        ));
        assert!(s.contains("20000 mAh × 3,7 V ÷ 1000 = 74 Wh"));
        assert!(s.contains("74 Wh − 20 % = 59,2 Wh") && s.contains("Trag Geräte ein"));

        let abfrage = "abfrage=mah%3D20000%26volt%3D3%252C7%26abschlag%3D20";
        for geraet in [
            "name=Radio&watt=3&stunden=4",
            "name=Lampe&watt=5&stunden=5",
            "name=Telefon+laden&watt=10&stunden=1%2C5",
        ] {
            let r = post(&a, "/energie/geraet", &format!("{geraet}&{abfrage}"));
            assert_eq!(r.status, 303, "{geraet}");
            let ziel = r.kopfzeile("Location").unwrap();
            assert!(
                ziel.starts_with("/energie?gespeichert=1&wh=&mah=20000&volt=3%2C7&abschlag=20"),
                "{ziel}"
            );
        }
        let datei = std::fs::read_to_string(a.ablage.ordner().join(energie::DATEI)).unwrap();
        assert!(datei
            .contains("[[geraet]]\nname = \"Telefon laden\"\nwatt = 10\nstunden_je_tag = 1.5\n"));
        let s = body(&get(
            &a,
            "/energie?mah=20000&volt=3%2C7&abschlag=20&tank=4&verbrauch=0%2C5&betrieb=3",
        ));
        assert!(
            s.contains("3 × 4 = 12 Wh") && s.contains("10 × 1,5 = 15 Wh") && s.contains("52 Wh")
        );
        assert!(s.contains("59,2 Wh ÷ 52 Wh je Tag = 1,14 Tage"));
        assert!(s.contains("4 l ÷ 0,5 l je Stunde = 8 Stunden"));
        assert!(s.contains("8 Stunden ÷ 3 Stunden je Tag = 2,67 Tage"));
        assert!(s.contains("nur im Freien"));
        // Wh hat Vorrang vor mAh.
        let s = body(&get(&a, "/energie?wh=100&mah=20000&volt=3%2C7&abschlag=0"));
        assert!(s.contains("100 Wh − 0 % = 100 Wh") && s.contains("gerechnet wurde mit den Wh"));

        // Fehleingaben und Entfernen.
        for (geraet, meldung) in [
            ("name=&watt=1&stunden=1", "Bitte einen Namen"),
            ("name=X&watt=viel&stunden=1", "keine Zahl"),
            ("name=X&watt=1&stunden=25", "zwischen 0 und 24"),
        ] {
            let r = post(&a, "/energie/geraet", geraet);
            assert_eq!(r.status, 400, "{geraet}");
            assert!(body(&r).contains(meldung), "{geraet}");
        }
        let fassung = energie::laden(&a.ablage).unwrap().1;
        assert_eq!(
            post(&a, "/energie/geraet/0/loeschen", "fassung=alt").status,
            409
        );
        // Rückfrage zuerst: die Seite löscht nichts, die Eingaben des Rechners reisen mit.
        let frage = body(&get(&a, "/energie/geraet/0/loeschen?wh=100&abschlag=20"));
        assert!(frage.contains("Radio") && frage.contains("Ja, entfernen"));
        assert!(frage.contains("name=\"abfrage\" value=\"wh=100&amp;") && frage.contains(&fassung));
        assert!(frage.contains("abschlag=20") && frage.contains("href=\"/energie?wh=100&amp;"));
        assert_eq!(get(&a, "/energie/geraet/9/loeschen").status, 404);
        assert!(body(&get(&a, "/energie")).contains("Radio"));
        assert!(!body(&get(&a, "/energie")).contains("action=\"/energie/geraet/0/loeschen\""));
        let r = post(
            &a,
            "/energie/geraet/0/loeschen",
            &format!("fassung={fassung}"),
        );
        assert_eq!(r.status, 303);
        assert!(r
            .kopfzeile("Location")
            .unwrap()
            .starts_with("/energie?entfernt=1"));
        assert!(body(&get(&a, "/energie?entfernt=1")).contains("Das Gerät ist entfernt."));
        let s = body(&get(&a, "/energie"));
        assert!(!s.contains("Radio") && s.contains("40 Wh"));

        // Nur lesen: rechnen ja (GET), Geräte ändern nein.
        let t = a.texte();
        let kopf = [HOST, FORM, (NUR_LESEN_KOPF, "1")];
        let r = a.handle(&t, "GET", "/energie?wh=100", &kopf, b"");
        let s = body(&r);
        assert!(s.contains("Lampe") && s.contains("100 Wh") && !s.contains("method=\"post\""));
        assert!(s.contains("method=\"get\""));
        let k = format!("token={}&name=X&watt=1&stunden=1", a.token);
        assert_eq!(
            a.handle(&t, "POST", "/energie/geraet", &kopf, k.as_bytes())
                .status,
            403
        );
        assert!(body(&a.handle(&t, "GET", "/wasser", &kopf, b"")).contains("= 40 l"));

        // Kaputte Gerätedatei: Grund zeigen, nichts überschreiben, Akku-Rechnung geht weiter.
        let pfad = a.ablage.ordner().join(energie::DATEI);
        std::fs::write(&pfad, "[[geraet]]\nname = \"x\"\n").unwrap();
        let s = body(&get(&a, "/energie?wh=100"));
        assert!(s.contains("lässt sich nicht lesen") && s.contains("watt") && s.contains("100 Wh"));
        assert_eq!(
            post(&a, "/energie/geraet", "name=X&watt=1&stunden=1").status,
            409
        );
        assert_eq!(
            std::fs::read_to_string(&pfad).unwrap(),
            "[[geraet]]\nname = \"x\"\n"
        );
    }

    #[test]
    fn rueckfrage_vorrat_und_nur_lesen() {
        let (_d, a) = app(false, "");
        vorrat_fuellen(&a);
        let f = vorrat_fassung(&a);
        // Die Bearbeiten-Seite löscht nicht mehr direkt, sie verweist auf die Rückfrage.
        let s = body(&get(&a, "/vorrat/1"));
        assert!(
            s.contains("href=\"/vorrat/1/loeschen\"")
                && !s.contains("<form method=\"post\" action=\"/vorrat/1/loeschen\"")
        );
        let frage = body(&get(&a, "/vorrat/1/loeschen"));
        assert!(frage.contains("löschen?") && frage.contains("Ja, löschen") && frage.contains(&f));
        assert!(frage.contains("href=\"/vorrat/1\""));
        assert_eq!(get(&a, "/vorrat/99/loeschen").status, 404);
        assert!(body(&get(&a, "/vorrat")).contains("4 Einträge"));
        // Erst die Bestätigung schreibt.
        let r = post(&a, "/vorrat/1/loeschen", &format!("fassung={f}"));
        assert_eq!(r.kopfzeile("Location"), Some("/vorrat?entfernt=1"));
        assert!(body(&get(&a, "/vorrat")).contains("3 Einträge"));
        // Nur lesen: die Rückfragen sind gesperrt.
        let t = a.texte();
        let kopf = [HOST, FORM, (NUR_LESEN_KOPF, "1")];
        for pfad in ["/vorrat/0/loeschen", "/energie/geraet/0/loeschen"] {
            assert_eq!(a.handle(&t, "GET", pfad, &kopf, b"").status, 403, "{pfad}");
        }
    }

    #[test]
    fn garten_monatsansicht_kalender_und_kein_schreibweg() {
        let (_d, a) = app(false, "");
        // Vorgabe: der aktuelle Monat (die App rechnet in den Tests mit festem „heute“).
        let s = body(&get(&a, "/garten"));
        assert!(s.contains("Entwurf") && s.contains("Richtwerte für mildes bis mittleres Klima"));
        assert!(s.contains("maßgeblich sind die Angaben auf der Saatguttüte"));
        assert!(s.contains("Abruf: 02.12.2026") && s.contains("https://www.landwirtschaft.de/"));
        assert!(s.contains("Botulismus"));
        assert!(!s.contains("Einkochen, Einmachen, Fermentieren) geht so"));
        // Mai: Tomaten werden gepflanzt, Möhren gesät; Zeichen und Text stehen da.
        let s = body(&get(&a, "/garten?monat=5"));
        assert!(s.contains("Im Mai steht an"));
        let pflanzen = s
            .split("Pflanzen</h3>")
            .nth(1)
            .unwrap()
            .split("</section>")
            .next()
            .unwrap();
        assert!(pflanzen.contains("Tomaten") && pflanzen.contains("Kürbis"));
        assert!(!pflanzen.contains("Feldsalat"));
        let ernte = s
            .split("Ernte</h3>")
            .nth(1)
            .unwrap()
            .split("</section>")
            .next()
            .unwrap();
        assert!(ernte.contains("Spinat") && !ernte.contains("Tomaten"));
        assert!(
            s.contains("class=\"ph ph-aussaat\"") && s.contains(">A<span class=\"sr\"> Aussaat")
        );
        // Dezember: Feldsalat wird geerntet; nichts wird gesät.
        let s = body(&get(&a, "/garten?monat=12"));
        assert!(s.contains("Im Dezember steht an") && s.contains("Feldsalat"));
        assert!(s.contains("In diesem Monat nichts."));
        // Ungültiger Monat: heutiger Monat (Dezember im Test), kein Absturz.
        for m in ["0", "13", "x", "", "-1"] {
            let s = body(&get(&a, &format!("/garten?monat={m}")));
            assert!(s.contains("Im Dezember steht an"), "{m}");
        }
        // Kalender: Tabelle (Monate × Kulturen) und Liste, Legende, Quellen, Hinweis.
        let s = body(&get(&a, "/garten/kalender"));
        assert!(s.contains("<table class=\"garten-tabelle\">") && s.contains("garten-liste"));
        assert!(s.contains("Kürbis") && s.contains("Schnittlauch") && s.contains("Zeichen"));
        assert!(s.contains("März bis Mai") && s.contains("November bis März"));
        assert!(s.contains("Quellen") && s.contains("Hinweise und Quellen je Kultur"));
        assert!(s.contains("Spätfröste beachten") && s.contains("data-drucken"));
        assert!(s.contains("aria-current=\"date\""));
        // Rein lesend: auch im Nur-Lesen-Modus unverändert, ohne Formular zum Speichern.
        let t = a.texte();
        let kopf = [HOST, FORM, (NUR_LESEN_KOPF, "1")];
        for pfad in ["/garten", "/garten?monat=7", "/garten/kalender"] {
            let r = a.handle(&t, "GET", pfad, &kopf, b"");
            assert_eq!(r.status, 200, "{pfad}");
            let s = body(&r);
            assert!(
                !s.contains("method=\"post\"") && !s.contains("token"),
                "{pfad}"
            );
        }
        // Kein Schreibweg: POST auf die Seiten gibt es nicht, und es entsteht keine Datei.
        for pfad in ["/garten", "/garten/kalender", "/garten/neu"] {
            let r = post(&a, pfad, "monat=5");
            assert_eq!(r.status, 404, "{pfad}");
        }
        let namen: Vec<String> = std::fs::read_dir(a.ablage.ordner())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert!(namen.iter().all(|n| !n.contains("garten")), "{namen:?}");
        // Startseite und Kopfleiste kennen den Bereich.
        let s = body(&get(&a, "/"));
        assert!(s.contains("href=\"/garten\"") && s.contains("Sechs einfache Werkzeuge"));
    }

    #[test]
    fn einzahl_und_mehrzahl() {
        let (_d, a) = app(false, "");
        let s = body(&get(&a, "/wasser?personen=1&tage=1&trinken=2&hygiene=1"));
        assert!(s.contains("für 1 Person und 1 Tag") && !s.contains("1 Personen"));
        let s = body(&get(&a, "/wasser?personen=2&tage=1,5&trinken=2&hygiene=1"));
        assert!(s.contains("für 2 Personen und 1,5 Tage"));
        let s = body(&get(&a, "/wasser?personen=1&tage=0&trinken=2&hygiene=1"));
        assert!(s.contains("für 1 Person und 0 Tage"));
        // Energie: genau ein Tag Reichweite, eine Stunde Laufzeit.
        let s = body(&get(
            &a,
            "/energie?wh=100&abschlag=0&tank=2&verbrauch=2&betrieb=1",
        ));
        assert!(s.contains("1 Stunde") && !s.contains("1 Stunden"), "{s}");
        assert!(!s.contains("1 Tage"));
    }

    fn html_text(s: &str) -> String {
        crate::texte::html(s)
    }

    #[test]
    fn funk_seiten_und_tabellen() {
        let (_d, a) = app(false, "/vorsorge");
        for pfad in [
            "/funk",
            "/funk/buchstabieren",
            "/funk/morse",
            "/funk/frequenzen",
        ] {
            let r = get(&a, &format!("/vorsorge{pfad}"));
            assert_eq!(r.status, 200, "{pfad}");
            let s = body(&r);
            assert!(s.contains("Entwurf"), "{pfad}");
            assert!(s.contains("href=\"/vorsorge/funk\""), "{pfad}");
            assert!(!s.contains("style=") && !s.contains("onclick") && !s.contains("<script>"));
            assert_eq!(r.kopfzeile("Content-Security-Policy"), Some(CSP));
        }
        // Startseite und Kopfleiste kennen den neuen Bereich.
        let s = body(&get(&a, "/vorsorge/"));
        assert!(s.contains("href=\"/vorsorge/funk\"") && s.contains("Sechs einfache Werkzeuge"));

        // Buchstabiertafeln: alle Wörter stehen auf der Seite.
        let s = body(&get(&a, "/vorsorge/funk/buchstabieren"));
        for (_, w) in tafeln::ICAO
            .iter()
            .chain(&tafeln::ICAO_ZIFFERN)
            .chain(&tafeln::DIN_2022)
            .chain(&tafeln::POSTALISCH)
        {
            assert!(s.contains(&html_text(w)), "{w}");
        }
        assert!(s.contains("DIN 5009:2022") && s.contains("postalisch"));
        assert!(s.contains("Geprüft am 01.12.2026") && s.contains("wikipedia.org"));

        // Morsetabelle: alle Buchstaben und Ziffern mit Muster (· und −), SOS erklärt.
        let s = body(&get(&a, "/vorsorge/funk/morse"));
        let muster = |c: &str| c.replace('.', "·").replace('-', "−");
        for (z, code) in morse::BUCHSTABEN.iter().chain(&morse::ZIFFERN) {
            assert!(
                s.contains(&format!("<span class=\"z\">{z}</span>")) && s.contains(&muster(code)),
                "{z}"
            );
        }
        assert!(s.contains("M.1677-1") && s.contains("ohne Pause dazwischen"));
        assert!(s.contains("id=\"morse-trainer\"") && s.contains("hidden"));
        assert!(s.contains("data-zeichen="));
    }

    #[test]
    fn funk_buchstabieren_werkzeug() {
        let (_d, a) = app(false, "");
        let s = body(&get(&a, "/funk/buchstabieren?text=Bär+ß+7"));
        assert!(s.contains("id=\"buch-ergebnis\""));
        assert!(s.contains("Alfa Echo Romeo")); // Ä in der internationalen Tafel: AE
        assert!(s.contains("Umlaut Aachen Berlin") || s.contains("Berlin Umlaut Aachen"));
        assert!(s.contains("Eszett") && s.contains("Seven"));
        assert!(s.contains("value=\"Bär ß 7\""));
        // Unbekanntes wird genannt.
        let s = body(&get(&a, "/funk/buchstabieren?text=a%23"));
        assert!(s.contains("Dafür gibt es kein Wort") && s.contains('#'));
        // Leere Eingabe: Hinweis statt Ergebnis.
        let s = body(&get(&a, "/funk/buchstabieren?text="));
        assert!(s.contains("Gib oben einen Text ein"));
        // Kein HTML aus Eingaben.
        for pfad in [
            "/funk/buchstabieren?text=%3Cscript%3Ealert(1)%3C/script%3E%22%3E",
            "/funk/morse?text=%3Cscript%3Ealert(1)%3C/script%3E%22%3E&richtung=text",
            "/funk/morse?text=%3Cimg+src%3Dx%3E+...&richtung=morse",
        ] {
            let s = body(&get(&a, pfad));
            assert!(
                !s.contains("<script>alert") && !s.contains("<img src=x>"),
                "{pfad}"
            );
            assert!(s.contains("&lt;"), "{pfad}");
        }
    }

    #[test]
    fn funk_morse_werkzeug() {
        let (_d, a) = app(false, "");
        let s = body(&get(&a, "/funk/morse?text=SOS+Hilfe&richtung=text"));
        assert!(s.contains("id=\"morse-ergebnis\""));
        assert!(s.contains("···") && s.contains("−−−"));
        assert!(s.contains("... --- ... / .... .. .-.. ..-. ."));
        let s = body(&get(&a, "/funk/morse?text=%3CSOS%3E&richtung=text"));
        assert!(s.contains("...---..."));
        let s = body(&get(&a, "/funk/morse?text=...+---+...+/+.-&richtung=morse"));
        assert!(s.contains("SOS A"));
        let s = body(&get(&a, "/funk/morse?text=.-+.........&richtung=morse"));
        assert!(s.contains("A?") && s.contains("Das ließ sich nicht lesen"));
        let s = body(&get(&a, "/funk/morse?text=%C3%A4%C3%9F%23&richtung=text"));
        assert!(s.contains(".-.- ...--..") && s.contains("Dafür gibt es kein Morsezeichen"));
        // Fehlende oder unbekannte Richtung: Text → Morse.
        let s = body(&get(&a, "/funk/morse?text=e"));
        assert!(s.contains("selected>Text → Morse") || s.contains("value=\"text\" selected"));
    }

    #[test]
    fn funk_frequenzen_mit_quellen_und_pruefdatum() {
        let (_d, a) = app(false, "");
        let s = body(&get(&a, "/funk/frequenzen"));
        // Jede Tabelle hat Quelle und Prüfdatum.
        assert_eq!(s.matches("class=\"quelle neben\"").count(), 7);
        assert!(s.matches("Geprüft am 01.12.2026").count() >= 7);
        for teil in [
            "PMR446",
            "CB-Funk",
            "Freenet",
            "LPD und SRD 433 MHz",
            "Amateurfunk",
            "Radio im Notfall",
            "bundesnetzagentur.de",
            "Notruf 112",
            "Maßgeblich ist immer die Bundesnetzagentur",
            "446,00625",
            "446,19375",
            "26,965",
            "27,405",
            "149,0250",
            "149,1125",
            "höchstens 0,5 W",
            "höchstens 4 W",
            "höchstens 12 W",
            "höchstens 1 W",
        ] {
            assert!(s.contains(teil), "{teil}");
        }
        // Keine erfundenen Senderfrequenzen im Radio-Abschnitt.
        let radio = s.split("Radio im Notfall").last().unwrap();
        assert!(!radio.contains("MHz"));
        // Die Zahlentabellen sind vollständig.
        for (name, n) in [("pmr", 6), ("cb", 10), ("freenet", 7), ("lpd", 5)] {
            assert_eq!(seiten_funk::zeilenzahl(name), n);
            for i in 1..=n {
                let k = format!("vorsorge-freq-{name}-{i}");
                let v = a.texte().tr(&k);
                assert_ne!(v, k, "{k}");
                assert!(v.contains(" | "), "{k}");
            }
        }
        let t = a.texte();
        for k in ["ka", "ar", "bt", "ve", "sk", "hh", "sos", "k", "as"] {
            let key = format!("vorsorge-morse-bez-{k}");
            assert_ne!(t.tr(&key), key, "{key}");
        }
        // PMR446: Kanal n = 446,00625 MHz + (n − 1) · 12,5 kHz.
        for (i, f) in seiten_funk::PMR_KANAELE.iter().enumerate() {
            let khz = 446_006.25 + 12.5 * i as f64;
            assert_eq!(
                f.replace(',', "."),
                format!("{:.5}", khz / 1000.0),
                "Kanal {}",
                i + 1
            );
        }
        // CB: 40 Kanäle im 10-kHz-Raster (Kanal 23 bis 25 sind in der Zuteilung vertauscht).
        assert_eq!(seiten_funk::CB_KANAELE.len(), 40);
        assert_eq!(seiten_funk::CB_KANAELE[22], "27,255");
        assert_eq!(seiten_funk::CB_KANAELE[23], "27,235");
    }

    #[test]
    fn funk_im_nur_lesen_modus_unveraendert_nutzbar() {
        let (_d, a) = app(true, "");
        let t = a.texte();
        let kopf = [HOST, (NUR_LESEN_KOPF, "1")];
        for pfad in [
            "/funk",
            "/funk/buchstabieren?text=abc",
            "/funk/morse?text=abc&richtung=text",
            "/funk/frequenzen",
        ] {
            for r in [
                a.handle(&t, "GET", pfad, &[HOST], b""),
                a.handle(&t, "GET", pfad, &kopf, b""),
            ] {
                assert_eq!(r.status, 200, "{pfad}");
                let s = body(&r);
                assert!(s.contains("nur ansehen"), "{pfad}");
                // Kein Formular zum Schreiben: nur GET-Formulare, kein Token.
                assert!(!s.contains("name=\"token\"") && !s.contains("method=\"post\""));
            }
        }
        // Die Werkzeuge schreiben nichts: der Datenordner bleibt, wie er war.
        let vorher = std::fs::read_dir(a.ablage.ordner()).unwrap().count();
        let _ = get(&a, "/funk/morse?text=x");
        let nachher = std::fs::read_dir(a.ablage.ordner()).unwrap().count();
        assert_eq!(vorher, nachher);
        // Schreibende Anfragen an Funk gibt es nicht.
        assert_eq!(post(&a, "/funk/morse", "text=a").status, 403);
        let (_d2, b) = app(false, "");
        assert_eq!(post(&b, "/funk/morse", "text=a").status, 404);
    }

    #[test]
    fn kodieren_in_adressen() {
        let (_d, a) = app(false, "");
        let r = post(&a, "/checklisten/neu", "titel=%C3%84rger+%26+Co");
        let ziel = r.kopfzeile("Location").unwrap().to_string();
        assert_eq!(ziel, format!("/liste/{}", kodieren("Ärger & Co.md")));
        assert_eq!(get(&a, &ziel).status, 200);
    }

    fn suche(a: &App, url: &str) -> (u16, serde_json::Value) {
        let r = get(a, url);
        let v = serde_json::from_slice(&r.inhalt).unwrap_or(serde_json::Value::Null);
        (r.status, v)
    }

    fn mit_inhalt(basis: &str) -> (tempfile::TempDir, App) {
        let (d, a) = app(false, basis);
        let l = Checkliste::neu("Notgepäck für Müllers", ["Taschenlampe", "Powerbank laden"]);
        a.ablage.liste_anlegen("Notgepäck für Müllers", &l).unwrap();
        a.ablage
            .datei_schreiben(
                "vorrat.toml",
                "",
                "[[eintrag]]\nname = \"Trinkwasser\"\nmenge = 12\neinheit = \"Liter\"\n\
                 ort = \"Keller\"\nnotiz = \"6 Flaschen\"\n",
            )
            .unwrap();
        a.ablage
            .datei_schreiben(
                "energie.toml",
                "",
                "[[geraet]]\nname = \"Kurbelradio\"\nwatt = 3\nstunden_je_tag = 4\n",
            )
            .unwrap();
        (d, a)
    }

    fn titel(v: &serde_json::Value) -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|h| h["title"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn suche_findet_alle_quellen() {
        let (_d, a) = mit_inhalt("");
        // Checkliste: im Titel (Umlaut-Schreibweise egal) und in den Punkten.
        let (status, v) = suche(&a, "/api/search?q=muellers");
        assert_eq!(status, 200);
        assert_eq!(v[0]["art"], "checkliste");
        assert_eq!(v[0]["title"], "Notgepäck für Müllers");
        assert_eq!(
            v[0]["url"],
            "/liste/Notgep%C3%A4ck%20f%C3%BCr%20M%C3%BCllers.md"
        );
        let (_, v) = suche(&a, "/api/search?q=powerbank");
        assert_eq!(
            v,
            serde_json::json!([{
                "title": "Notgepäck für Müllers",
                "snippet": "Powerbank laden",
                "url": "/liste/Notgep%C3%A4ck%20f%C3%BCr%20M%C3%BCllers.md",
                "art": "checkliste",
            }])
        );
        // Vorrat: Name, Ort, Notiz.
        for q in ["trinkwasser", "keller", "flaschen"] {
            let (_, v) = suche(&a, &format!("/api/search?q={q}"));
            let h = v.as_array().unwrap().iter().find(|h| h["art"] == "vorrat");
            let h = h.unwrap_or_else(|| panic!("{q}"));
            assert_eq!(h["title"], "Trinkwasser");
            assert_eq!(h["snippet"], "12 Liter · Keller · 6 Flaschen");
            assert_eq!(h["url"], "/vorrat");
        }
        // Gerät.
        let (_, v) = suche(&a, "/api/search?q=kurbel");
        assert_eq!(v[0]["art"], "geraet");
        assert_eq!(v[0]["url"], "/energie");
        // Funk-Seiten über Stichwörter der Tabellen.
        let (_, v) = suche(&a, "/api/search?q=PMR446");
        assert_eq!(v[0]["art"], "funk");
        assert_eq!(v[0]["url"], "/funk/frequenzen");
        let (_, v) = suche(&a, "/api/search?q=icao");
        assert_eq!(v[0]["url"], "/funk/buchstabieren");
        // Garten: Kulturen mit Zeiten.
        let (_, v) = suche(&a, "/api/search?q=tomaten");
        let h = &v[0];
        assert_eq!(
            (h["art"].as_str(), h["url"].as_str()),
            (Some("garten"), Some("/garten/kalender"))
        );
        assert!(h["snippet"].as_str().unwrap().contains("Ernte"), "{h}");
    }

    #[test]
    fn suche_mehrere_woerter_und_reihenfolge() {
        let (_d, a) = mit_inhalt("");
        // Alle Wörter müssen vorkommen (hier über Name und Ort verteilt).
        assert_eq!(
            titel(&suche(&a, "/api/search?q=wasser+keller").1),
            ["Trinkwasser"]
        );
        assert!(suche(&a, "/api/search?q=wasser+dachboden")
            .1
            .as_array()
            .unwrap()
            .is_empty());
        // Treffer mit passendem Titel stehen vor Treffern nur im Text.
        let (_, v) = suche(&a, "/api/search?q=laden");
        assert_eq!(v[0]["art"], "checkliste");
        let (_, v) = suche(&a, "/api/search?q=trinkwasser");
        assert_eq!(v[0]["title"], "Trinkwasser");
    }

    #[test]
    fn suche_grenzen() {
        let (_d, a) = mit_inhalt("");
        for url in [
            "/api/search",
            "/api/search?q=",
            "/api/search?q=+%20",
            "/api/search?q=nirgendwo",
        ] {
            assert_eq!(suche(&a, url), (200, serde_json::json!([])), "{url}");
        }
        let alle = suche(&a, "/api/search?q=e&limit=50").1;
        assert!(alle.as_array().unwrap().len() > 3);
        assert_eq!(
            suche(&a, "/api/search?q=e&limit=2")
                .1
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            suche(&a, "/api/search?q=e&limit=0")
                .1
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(
            suche(&a, "/api/search?q=e&limit=99999")
                .1
                .as_array()
                .unwrap()
                .len()
                <= 50
        );
        assert_eq!(suche(&a, "/api/search?q=e&limit=abc").0, 200);
        let lang = "a".repeat(5000);
        assert_eq!(suche(&a, &format!("/api/search?q={lang}")).0, 200);
        // Host-Regel wie überall; schreibend nicht möglich.
        let t = a.texte();
        let r = a.handle(
            &t,
            "GET",
            "/api/search?q=a",
            &[("Host", "evil.example")],
            b"",
        );
        assert_eq!(r.status, 403);
        let k = format!("token={}", a.token);
        let r = a.handle(&t, "POST", "/api/search?q=a", &[HOST, FORM], k.as_bytes());
        assert_ne!(r.status, 200);
        // Eine kaputte Datei bricht die Suche nicht ab.
        std::fs::write(a.ablage.ordner().join("vorrat.toml"), "kein [toml").unwrap();
        assert_eq!(titel(&suche(&a, "/api/search?q=kurbel").1), ["Kurbelradio"]);
    }

    #[test]
    fn suche_mit_praefix_und_health() {
        let (_d, a) = mit_inhalt("/vorsorge");
        let (_, v) = suche(&a, "/api/search?q=trinkwasser");
        assert_eq!(v[0]["url"], "/vorsorge/vorrat");
        let (_, v) = suche(&a, "/vorsorge/api/search?q=morse");
        assert_eq!(v[0]["url"], "/vorsorge/funk/morse");
        let (_, v) = suche(&a, "/api/search?q=powerbank");
        assert!(v[0]["url"]
            .as_str()
            .unwrap()
            .starts_with("/vorsorge/liste/"));
        let (_, h) = suche(&a, "/health");
        assert_eq!(h["suche"], 1);
        assert_eq!(h["status"], "ok");
    }
}
