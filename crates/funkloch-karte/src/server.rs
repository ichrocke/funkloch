//! Der HTTP-Teil: Anfragen beantworten (ohne Netzwerkcode, gut testbar)
//! und die Anbindung an `tiny_http`.

use std::borrow::Cow;
use std::net::IpAddr;
use std::sync::Arc;

use funkloch_core::i18n::Arg;
use funkloch_core::theme::{self, Palette, Theme};
use serde_json::json;

use crate::assets::{self, Asset};
use crate::eigene_orte::{self, EigeneOrte};
use crate::hausnummern::{self, AdressTreffer, Adressbestand, Zeile};
use crate::koordinaten;
use crate::messen;
use crate::orte::{self, Kind, Orte};
use crate::packs::{Pack, RangeReader};
use crate::range::{self, Range};
use crate::stil::{self, MapColorSet, Mode};
use crate::strassen::{self, Strassen, StreetHit};
use crate::texte::{html, Texts};

/// Content-Security-Policy: nichts aus dem Internet, nur eigene Dateien.
/// `worker-src`/`child-src blob:` erlaubt den Notweg von MapLibre, falls der
/// Browser keine Modul-Worker kann; `img-src data: blob:` braucht MapLibre intern.
pub const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
img-src 'self' data: blob:; font-src 'self'; connect-src 'self'; \
worker-src 'self' blob:; child-src 'self' blob:; manifest-src 'self'; \
base-uri 'self'; form-action 'none'; frame-ancestors 'none'";

/// Leere Glyphen-Datei (gültiges, leeres Protobuf) für nicht mitgelieferte
/// Unicode-Bereiche: Diese Zeichen fehlen dann, statt dass Fehler entstehen.
/// Version dieses Programms (Testbuilds: `FUNKLOCH_KARTE_VERSION_OVERRIDE`).
pub const VERSION: &str = funkloch_core::programm_version!("FUNKLOCH_KARTE_VERSION_OVERRIDE");

const EMPTY_PBF: &[u8] = b"";

/// Kopf, mit dem die Freigabe meldet: andere Geräte, ohne Zugangscode nur lesen.
pub const NUR_LESEN_KOPF: &str = "X-Funkloch-Nur-Lesen";

/// Größter angenommener Anfrage-Inhalt (GPX-Import plus Luft).
pub const MAX_KOERPER: usize = eigene_orte::MAX_GPX + 64 * 1024;

/// Zufälliges Sitzungs-Token (48 Hex-Zeichen).
fn neues_token() -> String {
    let mut b = [0u8; 24];
    getrandom::fill(&mut b).expect("Zufallszahlen des Betriebssystems");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Vergleich ohne frühen Abbruch (Token).
fn gleich(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

const INDEX_TEMPLATE: &str = include_str!("../web/index.html");
const LIZENZEN_TEMPLATE: &str = include_str!("../web/lizenzen.html");

/// Alles, was zum Beantworten nötig ist.
pub struct App {
    /// Geladene Kartenpakete.
    pub packs: Vec<Pack>,
    /// Port, auf dem der Server lauscht (für die Host-Prüfung).
    pub port: u16,
    /// Gebunden an eine Adresse außerhalb dieses Rechners?
    pub lan: bool,
    /// Pfadpräfix (`/` oder z. B. `/karte/`).
    base: String,
    theme: Theme,
    colors: MapColorSet,
    index_html: String,
    lizenzen_html: String,
    karten_json: Vec<u8>,
    theme_css: String,
    favicon: String,
    /// Ortsverzeichnis (wird im Hintergrund aufgebaut, siehe `main`).
    pub orte: Orte,
    /// Straßenverzeichnis (danach im Hintergrund aufgebaut).
    pub strassen: Strassen,
    /// Adresspakete für die Hausnummernsuche (im Hintergrund geöffnet).
    pub adressen: Adressbestand,
    /// Eigene Orte (im Datenordner; ohne Ordner nicht verfügbar).
    pub eigene: EigeneOrte,
    /// Sitzungs-Token für schreibende Anfragen (steht in der Seite).
    token: String,
    /// Bezeichnungen der Ortsarten (Reihenfolge wie [`Kind::ALL`]).
    kind_labels: Vec<String>,
    /// Vorlagen „{$art} bei {$ort}“ und „{$art} von {$ort}“.
    near_template: String,
    part_template: String,
    /// „Straße“, „Straße in {$ort}“, „{$ort}-{$teil}“.
    street_label: String,
    street_in_template: String,
    street_in_short_template: String,
    district_template: String,
    /// „Adresse“, „Adresse in {$ort}“, „in {$ort}“, Ausweichtreffer.
    address_label: String,
    address_in_template: String,
    address_in_short_template: String,
    address_other_template: String,
    address_other_in_template: String,
    /// Lizenzseite: Abschnitt über die Adresspakete (Titel, Text, Angabe je Datei).
    lizenz_adressen: [String; 3],
    /// Koordinaten: Zusatz in der Trefferliste je Form (Dezimal, GMS, UTM, MGRS)
    /// und Hinweis für Polargebiete.
    koord_texte: [String; 5],
    /// Eigene Orte: Meldungen (siehe `App::new`).
    eigene_texte: Vec<String>,
}

/// So viele Plätze in der Trefferliste bleiben für Straßen frei, wenn es
/// mehr passende Orte gibt (Orte stehen immer vorn).
const STREET_SLOTS: usize = 5;

/// Inhalt einer Antwort.
pub enum Body {
    /// Feste Bytes.
    Bytes(Cow<'static, [u8]>),
    /// Ausschnitt einer Datei.
    File(RangeReader, u64),
}

/// Eine Antwort.
pub struct Reply {
    /// HTTP-Status.
    pub status: u16,
    /// Zusätzliche Kopfzeilen.
    pub headers: Vec<(&'static str, String)>,
    /// Inhalt.
    pub body: Body,
}

impl Reply {
    fn bytes(status: u16, mime: &str, body: impl Into<Cow<'static, [u8]>>) -> Self {
        Reply {
            status,
            headers: vec![("Content-Type", mime.to_string())],
            body: Body::Bytes(body.into()),
        }
    }

    fn text(status: u16, text: String) -> Self {
        Self::bytes(status, "text/plain; charset=utf-8", text.into_bytes())
    }

    fn json(v: &serde_json::Value) -> Self {
        Self::bytes(
            200,
            "application/json",
            serde_json::to_vec(v).expect("JSON"),
        )
    }

    fn with_status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }

    fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    /// Länge des Inhalts.
    pub fn len(&self) -> u64 {
        match &self.body {
            Body::Bytes(b) => b.len() as u64,
            Body::File(_, len) => *len,
        }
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

/// Normalisiert das Pfadpräfix: `/`, `/karte` → `/karte/`.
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

impl App {
    /// Baut die App und bereitet die festen Seiten vor.
    pub fn new(packs: Vec<Pack>, texts: &Texts, port: u16, lan: bool, base: &str) -> Self {
        let theme = theme::builtin().clone();
        let colors = MapColorSet::builtin();
        let karten = json!({
            "version": VERSION,
            "debug": cfg!(debug_assertions),
            "karten": packs.iter().map(|p| {
                let h = &p.header;
                json!({
                    "id": p.id,
                    "name": p.name,
                    "typ": h.tile_type.as_str(),
                    "minzoom": h.min_zoom,
                    "maxzoom": h.max_zoom,
                    "bounds": h.bounds,
                    "center": h.center,
                    "center_zoom": h.center_zoom,
                    "welt": h.is_world(),
                })
            }).collect::<Vec<_>>(),
        });
        let texte_json = serde_json::to_string(&texts.json())
            .expect("JSON")
            .replace('<', "\\u003c");
        let token = neues_token();
        let index_html = fill(INDEX_TEMPLATE, texts, base)
            .replace("{{texte}}", &texte_json)
            .replace("{{token}}", &token);
        let lizenzen_html = lizenzen(texts, base, &packs);
        let theme_css = theme_css(&theme);
        let favicon = favicon(&theme.light, &theme.dark);
        let kind_labels = Kind::ALL.iter().map(|k| texts.tr(k.text_key())).collect();
        App {
            orte: Orte::default(),
            strassen: Strassen::default(),
            adressen: Adressbestand::default(),
            eigene: EigeneOrte::oeffnen(None),
            token,
            kind_labels,
            near_template: texts.tr("karte-ort-bei"),
            part_template: texts.tr("karte-ort-von"),
            street_label: texts.tr("karte-art-strasse"),
            street_in_template: texts.tr("karte-strasse-in"),
            street_in_short_template: texts.tr("karte-strasse-in-kurz"),
            district_template: texts.tr("karte-ortsteil-name"),
            address_label: texts.tr("karte-art-adresse"),
            address_in_template: texts.tr("karte-adresse-in"),
            address_in_short_template: texts.tr("karte-adresse-in-kurz"),
            address_other_template: texts.tr("karte-adresse-ausweich"),
            address_other_in_template: texts.tr("karte-adresse-ausweich-in"),
            lizenz_adressen: [
                texts.tr("lizenzen-adressen-titel"),
                texts.tr("lizenzen-adressen-text"),
                texts.tr("lizenzen-adressen-angabe"),
            ],
            eigene_texte: [
                "karte-eigene-kaputt",
                "karte-eigene-nur-lesen",
                "karte-eigene-sicherheit",
                "karte-eigene-kein-ordner",
                "karte-eigene-gpx-zu-gross",
                "karte-eigene-zu-viele",
                "karte-eigene-gpx-ungueltig",
                "karte-eigene-anfrage",
                "karte-eigene-name-fehlt",
                "karte-eigene-nicht-gefunden",
                "karte-eigene-schreibfehler",
                "karte-art-eigen",
            ]
            .iter()
            .map(|k| texts.tr(k))
            .collect(),
            koord_texte: [
                texts.tr("karte-koord-form-dezimal"),
                texts.tr("karte-koord-form-gms"),
                texts.tr("karte-koord-form-utm"),
                texts.tr("karte-koord-form-mgrs"),
                texts.tr("karte-koord-polar"),
            ],
            packs,
            port,
            lan,
            base: base.to_string(),
            theme,
            colors,
            index_html,
            lizenzen_html,
            karten_json: serde_json::to_vec(&karten).expect("JSON"),
            theme_css,
            favicon,
        }
    }

    /// Ist der Host-Kopf erlaubt? Schutz vor DNS-Rebinding: Webseiten aus dem
    /// Internet können sonst über einen eigenen Domainnamen auf 127.0.0.1 zugreifen.
    pub fn host_allowed(&self, host: Option<&str>) -> bool {
        let Some(host) = host else {
            return false;
        };
        let host = host.trim();
        let (name, port) = if let Some(rest) = host.strip_prefix('[') {
            // [IPv6]:port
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
            // Nur dieser Rechner: nur Loopback. Im lokalen Netz (--bind 0.0.0.0)
            // zusätzlich jede IP-Adresse, aber nie ein Name.
            Ok(ip) => ip.is_loopback() || self.lan,
            Err(_) => false,
        }
    }

    /// Beantwortet eine Anfrage.
    pub fn handle(&self, method: &str, url: &str, headers: &dyn Headers) -> Reply {
        self.handle_body(method, url, headers, &[])
    }

    /// Beantwortet eine Anfrage mit Inhalt (POST).
    pub fn handle_body(
        &self,
        method: &str,
        url: &str,
        headers: &dyn Headers,
        body: &[u8],
    ) -> Reply {
        let reply = self.route(method, url, headers, body);
        let mut reply = reply
            .header("Content-Security-Policy", CSP)
            .header("X-Content-Type-Options", "nosniff")
            .header("Referrer-Policy", "no-referrer")
            .header("X-Frame-Options", "DENY")
            .header("Cross-Origin-Resource-Policy", "same-origin");
        if !reply.headers.iter().any(|(k, _)| *k == "Cache-Control") {
            reply.headers.push(("Cache-Control", "no-cache".into()));
        }
        reply
    }

    fn route(&self, method: &str, url: &str, headers: &dyn Headers, body: &[u8]) -> Reply {
        if !self.host_allowed(headers.get("Host").as_deref()) {
            return Reply::text(403, "Host nicht erlaubt / host not allowed\n".into());
        }
        let path = url.split(['?', '#']).next().unwrap_or("/");
        let Some(mut path) = percent_decode(path) else {
            return Reply::text(400, "Ungültige Adresse\n".into());
        };
        // Mit Pfadpräfix: Der Proxy entfernt es normalerweise. Kommt eine Anfrage
        // trotzdem mit Präfix an (z. B. direkter Aufruf der ready-URL, deren Seite
        // per <base> auf das Präfix verweist), wird es hier entfernt.
        if self.base != "/" {
            if let Some(rest) = path.strip_prefix(self.base.as_str()) {
                path = format!("/{rest}");
            } else if path == self.base.trim_end_matches('/') {
                path = "/".into();
            }
        }
        if method == "POST" {
            return self.schreiben(&path, headers, body);
        }
        if method != "GET" && method != "HEAD" {
            return Reply::text(405, "Nur GET, HEAD und POST\n".into())
                .header("Allow", "GET, HEAD, POST");
        }
        match path.as_str() {
            "/" | "/index.html" => Reply::bytes(
                200,
                "text/html; charset=utf-8",
                self.index_html.clone().into_bytes(),
            ),
            "/lizenzen" => Reply::bytes(
                200,
                "text/html; charset=utf-8",
                self.lizenzen_html
                    .replace("<!--adressen-->", &self.lizenzen_adressen())
                    .into_bytes(),
            ),
            "/lizenzen.txt" => Reply::bytes(
                200,
                "text/plain; charset=utf-8",
                assets::THIRD_PARTY.as_bytes(),
            ),
            "/health" => Reply::json(&json!({ "status": "ok", "version": VERSION, "suche": 1 }))
                .header("Cache-Control", "no-store"),
            "/api/karten" => Reply::bytes(200, "application/json", self.karten_json.clone()),
            "/api/search" => self.search(url, true),
            "/api/orte" => self.search(url, false),
            "/api/koordinaten" => self.koordinaten(url),
            "/api/messen" => messen_antwort(url),
            "/api/eigene-orte" => self.eigene_liste(headers),
            "/api/eigene-orte.gpx" => self.eigene_gpx(),
            "/theme.css" => Reply::bytes(
                200,
                "text/css; charset=utf-8",
                self.theme_css.clone().into_bytes(),
            ),
            "/favicon.svg" | "/favicon.ico" => {
                Reply::bytes(200, "image/svg+xml", self.favicon.clone().into_bytes())
            }
            _ => {
                if let Some(rest) = path.strip_prefix("/karten/") {
                    if let Some(id) = rest.strip_suffix(".pmtiles") {
                        if let Some(p) = self.packs.iter().find(|p| p.id == id) {
                            return serve_pack(p, headers);
                        }
                    }
                } else if let Some(rest) = path.strip_prefix("/stil/") {
                    if let Some(r) = self.style(rest) {
                        return r;
                    }
                } else if let Some(rest) = path.strip_prefix("/schriften/") {
                    return serve_glyphs(rest, headers);
                } else if let Some(a) = path.strip_prefix('/').and_then(assets::find) {
                    return serve_asset(a, headers);
                }
                Reply::text(404, "Nicht gefunden / not found\n".into())
            }
        }
    }

    /// Beschreibung eines Treffers: „Dorf bei Bielefeld“, „Stadtteil von Köln“,
    /// ggf. mit dem Hauptnamen („Großstadt · Bruxelles - Brussel“).
    fn snippet(&self, hit: &orte::Hit<'_>) -> String {
        let i = Kind::ALL.iter().position(|k| *k == hit.kind).unwrap_or(0);
        let art = self.kind_labels.get(i).cloned().unwrap_or_default();
        let mut s = match hit.parent {
            Some(parent) => {
                let t = if hit.kind.is_part() {
                    &self.part_template
                } else {
                    &self.near_template
                };
                t.replace("{$art}", &art).replace("{$ort}", parent)
            }
            None => art,
        };
        if let Some(alt) = hit.alt {
            s.push_str(" · ");
            s.push_str(alt);
        }
        s
    }

    /// Adresse der Kartenansicht für einen Ort (mit Pfadpräfix): Position im
    /// Hash (wie MapLibre ihn schreibt), `ziel` für die kurze Markierung.
    fn place_url(&self, h: &orte::Hit<'_>) -> String {
        format!(
            "{}?ziel={:.5},{:.5}#{}/{:.5}/{:.5}",
            self.base, h.lat, h.lon, h.zoom, h.lat, h.lon
        )
    }

    /// Ort einer Straße: „Bielefeld“, „Berlin-Schöneberg“.
    fn street_place(&self, h: &StreetHit) -> Option<String> {
        Some(match (&h.place, &h.part) {
            // „Bielefeld-Mitte“ statt „Bielefeld-Bielefeld-Mitte“,
            // „Schloß Holte-Stukenbrock“ statt „…-Stukenbrock-Stukenbrock“.
            (Some(p), Some(t)) if t.contains(p.as_str()) => t.clone(),
            (Some(p), Some(t)) if p.contains(t.as_str()) => p.clone(),
            (Some(p), Some(t)) => self
                .district_template
                .replace("{$ort}", p)
                .replace("{$teil}", t),
            (Some(p), None) => p.clone(),
            (None, _) => return None,
        })
    }

    /// Beschreibung einer Straße: „Straße in Bielefeld“, „Straße in Berlin-Schöneberg“.
    fn street_snippet(&self, h: &StreetHit) -> String {
        match self.street_place(h) {
            Some(ort) => self.street_in_template.replace("{$ort}", &ort),
            None => self.street_label.clone(),
        }
    }

    /// Kurzform für schmale Bildschirme: „in Bielefeld-Sieker“.
    fn street_snippet_short(&self, h: &StreetHit) -> String {
        match self.street_place(h) {
            Some(ort) => self.street_in_short_template.replace("{$ort}", &ort),
            None => self.street_label.clone(),
        }
    }

    /// Adresse für eine Straße: Ansicht auf die Mitte der Ausdehnung, Markierung
    /// auf dem Punkt der Straße.
    fn street_url(&self, h: &StreetHit) -> String {
        let [w, s, e, n] = h.bbox;
        format!(
            "{}?ziel={:.5},{:.5}#{}/{:.5}/{:.5}",
            self.base,
            h.lat,
            h.lon,
            h.zoom(),
            (s + n) / 2.0,
            (w + e) / 2.0
        )
    }

    /// Ort einer Adresse: „33602 Bielefeld“ (PLZ und Ort aus dem Adresspaket;
    /// ohne Ort der Ort der Straße).
    fn address_place(&self, a: &AdressTreffer) -> Option<String> {
        let ort = if a.ort.is_empty() {
            self.street_place(&a.strasse)
        } else {
            Some(a.ort.clone())
        };
        match (a.plz.is_empty(), ort) {
            (false, Some(o)) => Some(format!("{} {o}", a.plz)),
            (false, None) => Some(a.plz.clone()),
            (true, o) => o,
        }
    }

    /// Beschreibung einer Adresse: „Adresse in 33602 Bielefeld“ bzw. beim
    /// Ausweichtreffer „Nr. 12 nicht gefunden – nächste: 10, 33602 Bielefeld“.
    fn address_snippet(&self, a: &AdressTreffer) -> String {
        let ort = self.address_place(a);
        if a.ausweich() {
            let t = match &ort {
                Some(o) => self.address_other_in_template.replace("{$ort}", o),
                None => self.address_other_template.clone(),
            };
            return t
                .replace("{$gesucht}", &a.gesucht)
                .replace("{$nummer}", &a.nummer);
        }
        match ort {
            Some(o) => self.address_in_template.replace("{$ort}", &o),
            None => self.address_label.clone(),
        }
    }

    /// Kurzform für schmale Bildschirme („in 33602 Bielefeld“); Ausweichtreffer
    /// behalten den ganzen Hinweis.
    fn address_snippet_short(&self, a: &AdressTreffer) -> Option<String> {
        if a.ausweich() {
            return None;
        }
        self.address_place(a)
            .map(|o| self.address_in_short_template.replace("{$ort}", &o))
    }

    /// Adresse der Kartenansicht für eine Adresse: Mitte und Markierung auf dem Haus.
    fn address_url(&self, a: &AdressTreffer) -> String {
        format!(
            "{}?ziel={:.5},{:.5}#{}/{:.5}/{:.5}",
            self.base,
            a.lat,
            a.lon,
            a.zoom(),
            a.lat,
            a.lon
        )
    }

    /// Abschnitt der Lizenzseite über die geöffneten Adresspakete (leer ohne).
    fn lizenzen_adressen(&self) -> String {
        let koepfe = self.adressen.koepfe();
        if koepfe.is_empty() {
            return String::new();
        }
        let [titel, text, angabe] = &self.lizenz_adressen;
        let mut out = format!(
            "<section>\n<h2>{}</h2>\n<p>{}</p>\n<ul class=\"liste\">",
            html(titel),
            html(text)
        );
        for (datei, k) in koepfe {
            let a = angabe
                .replace("{$gebiet}", &k.gebiet)
                .replace("{$stand}", &datum(&k.stand))
                .replace("{$lizenz}", &k.lizenz);
            out.push_str(&format!(
                "<li><span class=\"wert\">{}</span><br><span class=\"neben\">{}</span></li>",
                html(&datei),
                html(&a)
            ));
        }
        out.push_str("</ul>\n</section>");
        out
    }

    /// `/api/search?q=…` (einheitliches Format, §6) und `/api/orte?q=…` (für
    /// die eigene Oberfläche, mit Koordinaten und Zoomstufe). Orte stehen vorn,
    /// Straßen dahinter; `bei=breite,länge` (Kartenmitte) ordnet Straßen nach Nähe.
    fn search(&self, url: &str, unified: bool) -> Reply {
        let q = query_param(url, "q").unwrap_or_default();
        let limit = query_param(url, "limit")
            .and_then(|l| l.parse::<usize>().ok())
            .unwrap_or(orte::DEFAULT_HITS)
            .clamp(1, orte::MAX_HITS);
        let center = query_param(url, "bei").and_then(|b| {
            let (lat, lon) = b.split_once(',')?;
            let (lat, lon) = (
                lat.trim().parse::<f64>().ok()?,
                lon.trim().parse::<f64>().ok()?,
            );
            ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)).then_some((lon, lat))
        });
        // Koordinaten („52.0215, 8.535“, GMS, UTM, MGRS) springen direkt dorthin,
        // auch solange die Verzeichnisse noch im Aufbau sind.
        if let Some(k) = koordinaten::lesen(&q) {
            return self.koordinaten_treffer(&k, unified);
        }
        let Some(index) = self.orte.get() else {
            // Noch im Aufbau: einheitliche Suche antwortet „später nochmal“,
            // die Oberfläche zeigt „Ortsverzeichnis wird vorbereitet …“.
            let reply = if unified {
                Reply::bytes(503, "application/json", &b"[]"[..]).header("Retry-After", "2")
            } else {
                Reply::json(&json!({ "bereit": false, "strassen": "aufbau", "treffer": [] }))
            };
            return reply.header("Cache-Control", "no-store");
        };
        let q: String = q.chars().take(100).collect();
        let places = index.search(&q, limit);
        let streets = self.strassen.search(&q, center, limit);
        // Hausnummern (nur mit Adresspaket und Zahl in der Eingabe); ohne
        // Treffer bleibt die Liste wie ohne Hausnummernsuche.
        let adr = self.adressen.suchen(&self.strassen, &q, center);
        let zeilen = hausnummern::zusammenstellen(places, streets, adr, limit, STREET_SLOTS);
        let ready = match self.strassen.status() {
            strassen::Status::Ready => "bereit",
            strassen::Status::Building => "aufbau",
            strassen::Status::Partial => "teilweise",
        };
        // Eigene Orte stehen vorn (höchstens fünf), der Rest wie bisher.
        let eigene = self.eigene.suchen(&q, 5);
        let eigen_url = |o: &eigene_orte::Ort| {
            format!(
                "{}?ziel={:.5},{:.5}#16/{:.5}/{:.5}",
                self.base, o.lat, o.lon, o.lat, o.lon
            )
        };
        let eigen_zusatz = |o: &eigene_orte::Ort| {
            let art = &self.eigene_texte[11];
            if o.notiz.is_empty() {
                art.clone()
            } else {
                let n: String = o.notiz.chars().take(60).collect();
                format!("{art} · {}", n.replace('\n', " "))
            }
        };
        let body = if unified {
            let v: Vec<serde_json::Value> = zeilen
                .iter()
                .map(|z| match z {
                    Zeile::Ort(h) => json!({
                        "title": h.name,
                        "snippet": self.snippet(h),
                        "url": self.place_url(h),
                        "art": "ort",
                    }),
                    Zeile::Strasse(h) => json!({
                        "title": h.name,
                        "snippet": self.street_snippet(h),
                        "url": self.street_url(h),
                        "art": "strasse",
                    }),
                    Zeile::Adresse(a) => json!({
                        "title": a.titel(),
                        "snippet": self.address_snippet(a),
                        "url": self.address_url(a),
                        "art": "adresse",
                    }),
                })
                .collect();
            let mut v: Vec<serde_json::Value> = eigene
                .iter()
                .map(
                    |o| json!({ "title": o.name, "snippet": eigen_zusatz(o), "url": eigen_url(o), "art": "eigener-ort" }),
                )
                .chain(v)
                .collect();
            v.truncate(limit);
            json!(v)
        } else {
            let r5 = |x: f64| (x * 1e5).round() / 1e5;
            let v: Vec<serde_json::Value> = zeilen
                .iter()
                .map(|z| match z {
                    Zeile::Ort(h) => json!({
                        "art": "ort",
                        "name": h.name,
                        "zusatz": self.snippet(h),
                        "lon": r5(h.lon),
                        "lat": r5(h.lat),
                        "zoom": h.zoom,
                        "url": self.place_url(h),
                    }),
                    Zeile::Strasse(h) => json!({
                        "art": "strasse",
                        "name": h.name,
                        "zusatz": self.street_snippet(h),
                        "kurz": self.street_snippet_short(h),
                        "lon": r5(h.lon),
                        "lat": r5(h.lat),
                        "zoom": h.zoom(),
                        "zmax": h.zmax,
                        "bbox": h.bbox.map(r5),
                        "url": self.street_url(h),
                    }),
                    Zeile::Adresse(a) => {
                        let mut o = json!({
                            "art": "adresse",
                            "name": a.titel(),
                            "zusatz": self.address_snippet(a),
                            "lon": r5(a.lon),
                            "lat": r5(a.lat),
                            "zoom": a.zoom(),
                            "zmax": a.strasse.zmax,
                            "url": self.address_url(a),
                            "strasse": a.name,
                            "nummer": a.nummer,
                            "gesucht": a.gesucht,
                            "guete": guete_name(a.guete),
                        });
                        if let Some(k) = self.address_snippet_short(a) {
                            o["kurz"] = k.into();
                        }
                        o
                    }
                })
                .collect();
            let mut v: Vec<serde_json::Value> = eigene
                .iter()
                .map(|o| {
                    json!({
                        "art": "eigen",
                        "id": o.id,
                        "name": o.name,
                        "zusatz": eigen_zusatz(o),
                        "lat": o.lat,
                        "lon": o.lon,
                        "zoom": 16,
                        "url": eigen_url(o),
                    })
                })
                .chain(v)
                .collect();
            v.truncate(limit);
            json!({ "bereit": true, "strassen": ready, "treffer": v })
        };
        Reply::json(&body).header("Cache-Control", "no-store")
    }

    /// Nur lesen? Die Freigabe setzt den Kopf bei schreibenden Modulen ohne
    /// Zugangscode für andere Geräte (sie verwirft ihn vom Browser). Auf Loopback
    /// kann ihn jeder setzen – er sperrt nur, das ist kein Risiko.
    fn nur_lesen(headers: &dyn Headers) -> bool {
        headers.get(NUR_LESEN_KOPF).is_some_and(|v| v.trim() == "1")
    }

    /// Kommt eine schreibende Anfrage von dieser Seite? `Origin` gegen `Host`
    /// bzw. `X-Forwarded-Host` (Freigabe); ohne `Origin` muss `Sec-Fetch-Site`
    /// (falls vorhanden) „same-origin“ sein. Wie in Funkloch Notizen.
    fn herkunft_ok(headers: &dyn Headers) -> bool {
        if let Some(origin) = headers.get("Origin") {
            let origin = origin.trim();
            let passt = |h: &str| {
                let h = h.trim();
                !h.is_empty()
                    && (origin.eq_ignore_ascii_case(&format!("http://{h}"))
                        || origin.eq_ignore_ascii_case(&format!("https://{h}")))
            };
            let host = headers.get("Host");
            let weiter = headers
                .get("X-Forwarded-Host")
                .map(|v| v.split(',').next().unwrap_or("").to_string());
            return host.as_deref().is_some_and(passt) || weiter.as_deref().is_some_and(passt);
        }
        match headers.get("Sec-Fetch-Site") {
            Some(s) => matches!(s.trim(), "same-origin" | "none"),
            None => true,
        }
    }

    /// `GET /api/eigene-orte`: alle eigenen Orte und ob hier geschrieben werden darf.
    fn eigene_liste(&self, headers: &dyn Headers) -> Reply {
        let (orte, kaputt) = self.eigene.alle();
        let v: Vec<serde_json::Value> = orte
            .iter()
            .map(|o| json!({ "id": o.id, "name": o.name, "notiz": o.notiz, "lat": o.lat, "lon": o.lon }))
            .collect();
        let mut body = json!({
            "verfuegbar": self.eigene.verfuegbar(),
            "schreiben": self.eigene.verfuegbar() && kaputt.is_none() && !Self::nur_lesen(headers),
            "orte": v,
        });
        if kaputt.is_some() {
            body["kaputt"] = self.eigene_texte[0]
                .replace("{$datei}", eigene_orte::DATEI)
                .into();
        }
        Reply::json(&body).header("Cache-Control", "no-store")
    }

    /// `GET /api/eigene-orte.gpx`: Export als Download.
    fn eigene_gpx(&self) -> Reply {
        let (orte, _) = self.eigene.alle();
        Reply::bytes(
            200,
            "application/gpx+xml; charset=utf-8",
            eigene_orte::gpx(&orte).into_bytes(),
        )
        .header(
            "Content-Disposition",
            "attachment; filename=\"eigene-orte.gpx\"",
        )
        .header("Cache-Control", "no-store")
    }

    /// Schreibende Anfragen (nur eigene Orte). Schutz: Nur-Lesen-Kopf der
    /// Freigabe → 403; `Origin`/`Sec-Fetch-Site` und Sitzungs-Token im Kopf
    /// `X-Funkloch-Token` (fremde Seiten können es weder lesen noch – ohne
    /// CORS-Freigabe – als eigenen Kopf mitschicken).
    fn schreiben(&self, path: &str, headers: &dyn Headers, body: &[u8]) -> Reply {
        if path != "/api/eigene-orte" && path != "/api/eigene-orte/gpx" {
            return Reply::text(405, "Nur GET, HEAD und POST\n".into())
                .header("Allow", "GET, HEAD");
        }
        let fehler = |status: u16, text: &str| {
            Reply::json(&json!({ "fehler": text }))
                .with_status(status)
                .header("Cache-Control", "no-store")
        };
        if Self::nur_lesen(headers) {
            return fehler(403, &self.eigene_texte[1]);
        }
        let token_ok = headers
            .get("X-Funkloch-Token")
            .is_some_and(|t| gleich(t.trim(), &self.token));
        if !Self::herkunft_ok(headers) || !token_ok {
            return fehler(403, &self.eigene_texte[2]);
        }
        if !self.eigene.verfuegbar() {
            return fehler(404, &self.eigene_texte[3]);
        }
        let ergebnis = if path == "/api/eigene-orte/gpx" {
            match eigene_orte::gpx_lesen(body) {
                Ok(w) => self
                    .eigene
                    .importieren(&w)
                    .map(|(neu, weg)| json!({ "neu": neu, "uebersprungen": weg })),
                Err(e) => {
                    let (status, i) = match e {
                        eigene_orte::GpxFehler::ZuGross => (413, 4),
                        eigene_orte::GpxFehler::ZuViele => (413, 5),
                        _ => (400, 6),
                    };
                    return fehler(status, &self.eigene_texte[i]);
                }
            }
        } else {
            let typ = headers
                .get("Content-Type")
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !typ.trim().starts_with("application/json") {
                return fehler(415, &self.eigene_texte[7]);
            }
            let Ok(v) = serde_json::from_slice::<serde_json::Value>(body) else {
                return fehler(400, &self.eigene_texte[7]);
            };
            let s = |k: &str| v[k].as_str().unwrap_or("");
            let id = v["id"].as_u64().unwrap_or(0);
            match s("aktion") {
                "neu" => {
                    let (Some(lat), Some(lon)) = (v["lat"].as_f64(), v["lon"].as_f64()) else {
                        return fehler(400, &self.eigene_texte[7]);
                    };
                    self.eigene
                        .neu(s("name"), s("notiz"), lat, lon)
                        .map(|o| json!({ "id": o.id }))
                }
                "aendern" => self
                    .eigene
                    .aendern(id, s("name"), s("notiz"))
                    .map(|o| json!({ "id": o.id })),
                "entfernen" => self.eigene.entfernen(id).map(|()| json!({ "id": id })),
                _ => return fehler(400, &self.eigene_texte[7]),
            }
        };
        match ergebnis {
            Ok(v) => Reply::json(&v).header("Cache-Control", "no-store"),
            Err(e) => {
                let (status, i) = match e {
                    eigene_orte::Fehler::KeinOrdner => (404, 3),
                    eigene_orte::Fehler::DateiKaputt(_) => (409, 0),
                    eigene_orte::Fehler::Ungueltig(_) => (400, 8),
                    eigene_orte::Fehler::NichtGefunden => (404, 9),
                    eigene_orte::Fehler::ZuViele => (413, 5),
                    eigene_orte::Fehler::Schreiben(ref m) => {
                        eprintln!("funkloch-karte: eigene Orte nicht gespeichert: {m}");
                        (500, 10)
                    }
                };
                fehler(
                    status,
                    &self.eigene_texte[i].replace("{$datei}", eigene_orte::DATEI),
                )
            }
        }
    }

    /// Suchtreffer für eine eingegebene Koordinate.
    fn koordinaten_treffer(&self, k: &koordinaten::Eingabe, unified: bool) -> Reply {
        let name = koordinaten::dezimal_text(k.lat, k.lon);
        let zusatz = self.koord_texte[match k.form {
            koordinaten::Form::Dezimal => 0,
            koordinaten::Form::Gms => 1,
            koordinaten::Form::Utm => 2,
            koordinaten::Form::Mgrs => 3,
        }]
        .clone();
        let zoom = 15;
        let url = format!(
            "{}?ziel={:.5},{:.5}#{zoom}/{:.5}/{:.5}",
            self.base, k.lat, k.lon, k.lat, k.lon
        );
        let body = if unified {
            json!([{ "title": name, "snippet": zusatz, "url": url, "art": "ort" }])
        } else {
            let r6 = |x: f64| (x * 1e6).round() / 1e6;
            json!({ "bereit": true, "strassen": "bereit", "treffer": [{
                "art": "koordinate",
                "name": name,
                "zusatz": zusatz,
                "lat": r6(k.lat),
                "lon": r6(k.lon),
                "zoom": zoom,
                "url": url,
            }]})
        };
        Reply::json(&body).header("Cache-Control", "no-store")
    }

    /// `/api/koordinaten?lat=…&lon=…`: ein Punkt in allen Schreibweisen.
    /// Außerhalb von UTM (Polargebiete) fehlen `utm`/`mgrs`, dafür steht `hinweis` da.
    fn koordinaten(&self, url: &str) -> Reply {
        let zahl = |n: &str| query_param(url, n).and_then(|v| v.trim().parse::<f64>().ok());
        let (Some(lat), Some(lon)) = (zahl("lat"), zahl("lon")) else {
            return Reply::text(400, "lat und lon fehlen\n".into());
        };
        if !lat.is_finite() || !lon.is_finite() || lat.abs() > 90.0 || lon.abs() > 180.0 {
            return Reply::text(400, "Ungültige Koordinate\n".into());
        }
        let mut v = json!({
            "lat": (lat * 1e6).round() / 1e6,
            "lon": (lon * 1e6).round() / 1e6,
            "dezimal": koordinaten::dezimal_text(lat, lon),
            "gms": koordinaten::gms_text(lat, lon),
        });
        match koordinaten::nach_utm(lat, lon) {
            Ok(u) => {
                v["utm"] = koordinaten::utm_text(&u).into();
                v["mgrs10"] = koordinaten::mgrs_lesbar(&koordinaten::mgrs_aus_utm(&u, 4)).into();
                v["mgrs1"] = koordinaten::mgrs_lesbar(&koordinaten::mgrs_aus_utm(&u, 5)).into();
            }
            Err(_) => v["hinweis"] = self.koord_texte[4].clone().into(),
        }
        Reply::json(&v).header("Cache-Control", "no-store")
    }

    /// `/stil/<paket|alle|leer>/<hell|dunkel>.json`
    fn style(&self, rest: &str) -> Option<Reply> {
        let (id, file) = rest.split_once('/')?;
        let mode = Mode::from_name(file.strip_suffix(".json")?)?;
        let packs: Vec<&Pack> = match id {
            "alle" => self.packs.iter().collect(),
            "leer" => Vec::new(),
            id => vec![self.packs.iter().find(|p| p.id == id)?],
        };
        Some(Reply::json(&stil::build(
            &self.theme,
            &self.colors,
            mode,
            &packs,
        )))
    }
}

/// `/api/messen?punkte=lat,lon;lat,lon;…`: Teilstrecken (Entfernung, Richtung)
/// und Summe. Rechnung und Formeln in [`messen`].
fn messen_antwort(url: &str) -> Reply {
    let Some(punkte) = query_param(url, "punkte").and_then(|p| messen::punkte_lesen(&p)) else {
        return Reply::text(400, "Ungültige Punkte\n".into());
    };
    let mut summe = 0.0;
    let teile: Vec<serde_json::Value> = punkte
        .windows(2)
        .map(|w| {
            let m = messen::entfernung(w[0], w[1]);
            summe += m;
            let t = messen::peilung(w[0], w[1]);
            json!({
                "m": (m * 10.0).round() / 10.0,
                "text": messen::entfernung_text(m),
                "grad": messen::peilung_grad(t),
                "richtung": messen::himmelsrichtung(t),
            })
        })
        .collect();
    Reply::json(&json!({
        "teile": teile,
        "summe": { "m": (summe * 10.0).round() / 10.0, "text": messen::entfernung_text(summe) },
    }))
    .header("Cache-Control", "no-store")
}

fn accepts_gzip(headers: &dyn Headers) -> bool {
    headers.get("Accept-Encoding").is_some_and(|v| {
        v.split(',').any(|e| {
            let mut parts = e.split(';');
            let name = parts.next().unwrap_or("").trim();
            let q0 = parts.any(|p| {
                p.trim()
                    .strip_prefix("q=")
                    .and_then(|q| q.trim().parse::<f32>().ok())
                    == Some(0.0)
            });
            name.eq_ignore_ascii_case("gzip") && !q0
        })
    })
}

fn not_modified(etag: &str, headers: &dyn Headers) -> bool {
    headers
        .get("If-None-Match")
        .is_some_and(|v| v.split(',').any(|t| t.trim() == etag || t.trim() == "*"))
}

fn serve_asset(a: &'static Asset, headers: &dyn Headers) -> Reply {
    if not_modified(a.etag, headers) {
        return Reply {
            status: 304,
            headers: vec![("ETag", a.etag.into())],
            body: Body::Bytes(Cow::Borrowed(b"")),
        };
    }
    let reply = if accepts_gzip(headers) {
        Reply::bytes(200, a.mime, a.gz).header("Content-Encoding", "gzip")
    } else {
        Reply::bytes(200, a.mime, a.raw())
    };
    reply
        .header("ETag", a.etag)
        .header("Vary", "Accept-Encoding")
}

fn serve_glyphs(rest: &str, headers: &dyn Headers) -> Reply {
    if let Some(a) = assets::find(&format!("schriften/{rest}")) {
        return serve_asset(a, headers);
    }
    // Bekannte Schrift, aber nicht mitgelieferter Unicode-Bereich (z. B. Chinesisch,
    // das MapLibre ohnehin mit der Systemschrift zeichnet): leere Antwort.
    let known = rest.split_once('/').is_some_and(|(stack, range)| {
        stack
            .split(',')
            .any(|s| s == assets::FONT_REGULAR || s == assets::FONT_MEDIUM)
            && range.ends_with(".pbf")
    });
    if known {
        Reply::bytes(200, "application/x-protobuf", EMPTY_PBF)
    } else {
        Reply::text(404, "Schrift nicht vorhanden\n".into())
    }
}

/// Liefert eine PMTiles-Datei ganz oder als Byte-Spanne aus.
fn serve_pack(p: &Pack, headers: &dyn Headers) -> Reply {
    let base = |status: u16| Reply {
        status,
        headers: vec![
            ("Content-Type", "application/vnd.pmtiles".into()),
            ("Accept-Ranges", "bytes".into()),
            ("ETag", p.etag.clone()),
        ],
        body: Body::Bytes(Cow::Borrowed(b"")),
    };
    // If-Range: Nur wenn die Datei unverändert ist, gilt die Spanne.
    let if_range_ok = headers.get("If-Range").is_none_or(|v| v.trim() == p.etag);
    let range_header = headers.get("Range").filter(|_| if_range_ok);
    match range::parse(range_header.as_deref(), p.len) {
        Range::Unsatisfiable => base(416).header("Content-Range", format!("bytes */{}", p.len)),
        Range::Full => {
            if range_header.is_none() && not_modified(&p.etag, headers) {
                return base(304);
            }
            let mut r = base(200);
            r.body = Body::File(RangeReader::new(Arc::clone(&p.file), 0, p.len), p.len);
            r
        }
        Range::Partial { start, end } => {
            let len = end - start + 1;
            let mut r = base(206).header("Content-Range", format!("bytes {start}-{end}/{}", p.len));
            r.body = Body::File(RangeReader::new(Arc::clone(&p.file), start, end + 1), len);
            r
        }
    }
}

/// Dekodiert `%XX` in einem Pfad. `None` bei ungültigem UTF-8, Steuerzeichen
/// oder `..`-Segmenten.
pub fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    let text = String::from_utf8(out).ok()?;
    if text.chars().any(char::is_control) || text.split('/').any(|seg| seg == "..") {
        return None;
    }
    Some(text)
}

/// Wert eines Parameters aus dem Abfrageteil einer Adresse (`+` = Leerzeichen).
pub fn query_param(url: &str, name: &str) -> Option<String> {
    let query = url.split_once('?')?.1.split('#').next()?;
    let raw = query.split('&').find_map(|kv| match kv.split_once('=') {
        Some((k, v)) if k == name => Some(v),
        None if kv == name => Some(""),
        _ => None,
    })?;
    let b = raw.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' => {
                let hex = raw.get(i + 1..i + 3)?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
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
            "token" => out.push_str("{{token}}"),
            k => out.push_str(&html(&texts.tr(k))),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

/// Bestandteile für die Lizenzseite: (Name, Version, Lizenz, Zweck).
pub const COMPONENTS: &[(&str, &str, &str, &str)] = &[
    (
        "MapLibre GL JS",
        "6.19.0",
        "BSD-3-Clause",
        "zeichnet die Karte",
    ),
    ("pmtiles.js", "4.5.0", "BSD-3-Clause", "liest Kartenpakete"),
    ("fflate (in pmtiles.js)", "0.8", "MIT", "entpackt Daten"),
    (
        "Noto Sans (Glyphen)",
        "basemaps-assets 028c18f",
        "OFL-1.1",
        "Schrift der Beschriftung",
    ),
    (
        "Barlow, Barlow Condensed",
        "latin",
        "OFL-1.1",
        "Schrift der Oberfläche",
    ),
    (
        "JetBrains Mono",
        "latin",
        "OFL-1.1",
        "Schrift für Werte und Koordinaten",
    ),
    (
        "Funkloch Karte",
        VERSION,
        "MIT OR Apache-2.0",
        "dieses Programm",
    ),
];

/// Güte eines Adresstreffers für die Oberfläche.
fn guete_name(g: crate::adressen::Guete) -> &'static str {
    use crate::adressen::Guete;
    match g {
        Guete::Genau => "genau",
        Guete::GleicheZahl => "gleiche-zahl",
        Guete::Enthalten => "enthalten",
        Guete::Naechste(_) => "naechste",
    }
}

/// „2026-11-30T21:21:02Z“ → „30.11.2026“; anderes unverändert.
fn datum(stand: &str) -> String {
    let b = stand.as_bytes();
    let ok = b.len() >= 10
        && b[4] == b'-'
        && b[7] == b'-'
        && [0, 1, 2, 3, 5, 6, 8, 9]
            .iter()
            .all(|&i| b[i].is_ascii_digit());
    if ok {
        format!("{}.{}.{}", &stand[8..10], &stand[5..7], &stand[..4])
    } else {
        stand.to_string()
    }
}

fn lizenzen(texts: &Texts, base: &str, packs: &[Pack]) -> String {
    let mut pakete = String::new();
    if packs.is_empty() {
        pakete.push_str(&format!(
            "<p>{}</p>",
            html(&texts.tr("lizenzen-keine-pakete"))
        ));
    } else {
        pakete.push_str("<ul class=\"liste\">");
        for p in packs {
            pakete.push_str(&format!(
                "<li><span class=\"wert\">{}</span>",
                html(&p.name)
            ));
            if let Some(a) = &p.attribution {
                let t = texts.tr_args("lizenzen-paket-angabe", &[("angabe", Arg::from(a))]);
                pakete.push_str(&format!("<br><span class=\"neben\">{}</span>", html(&t)));
            }
            pakete.push_str("</li>");
        }
        pakete.push_str("</ul>");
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
    teile.push_str("</ul>");
    fill(LIZENZEN_TEMPLATE, texts, base)
        .replace("<!--pakete-->", &pakete)
        .replace("<!--teile-->", &teile)
        .replace("<!--volltexte-->", &html(assets::THIRD_PARTY))
}

/// CSS-Variablen aus dem Design (dieselbe Funktion wie für die Webseite) plus
/// erzwungene Modi über `data-schema` (nur zum Prüfen in Debug-Builds benutzt).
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
        // Inhalt nur bei POST und begrenzt lesen (GPX-Import); zu Großes wird
        // begrenzt verworfen, damit der Browser keinen Verbindungsabbruch sieht.
        let mut body = Vec::new();
        let mut zu_gross = false;
        if method == "POST" {
            let mut r = std::io::Read::take(req.as_reader(), MAX_KOERPER as u64 + 1);
            if std::io::Read::read_to_end(&mut r, &mut body).is_err() {
                continue;
            }
            if body.len() > MAX_KOERPER {
                zu_gross = true;
                let _ = std::io::copy(
                    &mut std::io::Read::take(req.as_reader(), MAX_KOERPER as u64 * 2),
                    &mut std::io::sink(),
                );
            }
        }
        let reply = if zu_gross {
            Reply::json(&json!({ "fehler": app.eigene_texte[4] }))
                .with_status(413)
                .header("Content-Security-Policy", CSP)
                .header("X-Content-Type-Options", "nosniff")
                .header("Cache-Control", "no-store")
        } else {
            let url = req.url().to_string();
            app.handle_body(&method, &url, &TinyHeaders(req.headers()), &body)
        };
        let status = tiny_http::StatusCode(reply.status);
        let len = reply.len();
        let headers: Vec<tiny_http::Header> = reply
            .headers
            .iter()
            .filter_map(|(k, v)| tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()).ok())
            .collect();
        let len_usize = usize::try_from(len).ok();
        // Immer mit Content-Length antworten, nie „chunked“ (tiny_http würde
        // ab 32 KiB sonst chunked senden) – wichtig für Range-Abrufe über Proxys.
        let result = match reply.body {
            Body::Bytes(b) => req.respond(
                tiny_http::Response::new(status, headers, std::io::Cursor::new(b), len_usize, None)
                    .with_chunked_threshold(usize::MAX),
            ),
            Body::File(reader, _) => req.respond(
                tiny_http::Response::new(status, headers, reader, len_usize, None)
                    .with_chunked_threshold(usize::MAX),
            ),
        };
        if let Err(e) = result {
            // Abgebrochene Verbindungen sind normal (Browser bricht Kachelabrufe ab).
            if e.kind() != std::io::ErrorKind::BrokenPipe
                && e.kind() != std::io::ErrorKind::ConnectionReset
            {
                eprintln!("funkloch-karte: Antwort fehlgeschlagen: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn app(lan: bool) -> App {
        let (t, _) = Texts::load("de");
        App::new(Vec::new(), &t, 8123, lan, "/")
    }

    #[test]
    fn host_check() {
        let a = app(false);
        for ok in [
            "127.0.0.1:8123",
            "localhost:8123",
            "LOCALHOST:8123",
            "[::1]:8123",
        ] {
            assert!(a.host_allowed(Some(ok)), "{ok}");
        }
        for bad in [
            "evil.example:8123",
            "127.0.0.1:9999",
            "127.0.0.1",
            "192.168.1.5:8123",
            "localhost.evil.example:8123",
            "[::1]",
            "",
        ] {
            assert!(!a.host_allowed(Some(bad)), "{bad}");
        }
        assert!(!a.host_allowed(None));
        let lan = app(true);
        assert!(lan.host_allowed(Some("192.168.1.5:8123")));
        assert!(!lan.host_allowed(Some("funkloch.example:8123")));
    }

    #[test]
    fn base_paths() {
        assert_eq!(normalize_base("/").unwrap(), "/");
        assert_eq!(normalize_base("").unwrap(), "/");
        assert_eq!(normalize_base("/karte").unwrap(), "/karte/");
        assert_eq!(normalize_base("karte/").unwrap(), "/karte/");
        assert_eq!(normalize_base("/a/b").unwrap(), "/a/b/");
        assert!(normalize_base("/../x").is_err());
        assert!(normalize_base("/a b").is_err());
        assert!(normalize_base("/\"><script>").is_err());
    }

    #[test]
    fn pages_use_relative_urls_and_base() {
        let (t, _) = Texts::load("de");
        let a = App::new(Vec::new(), &t, 8123, false, "/karte/");
        for page in [&a.index_html, &a.lizenzen_html] {
            assert!(page.contains("<base href=\"/karte/\">"));
            let rest = page.replace("<base href=\"/karte/\">", "");
            for attr in ["href=\"/", "src=\"/"] {
                assert!(!rest.contains(attr), "absolute Adresse in Seite: {attr}");
            }
            assert!(!page.contains("{{"), "nicht ersetzter Platzhalter");
        }
        assert!(!a.index_html.contains("http://") && !a.index_html.contains("https://"));
        assert!(a.lizenzen_html.contains("openstreetmap.org/copyright"));
        assert!(a.lizenzen_html.contains("ODbL"));
    }

    #[test]
    fn prefix_is_accepted_directly_too() {
        let (t, _) = Texts::load("de");
        let a = App::new(Vec::new(), &t, 8123, false, "/karte/");
        let h = [("Host", "127.0.0.1:8123")];
        for url in [
            "/static/app.css",
            "/karte/static/app.css",
            "/karte",
            "/karte/",
            "/health",
            "/karte/health",
        ] {
            assert_eq!(a.handle("GET", url, &h).status, 200, "{url}");
        }
        assert_eq!(a.handle("GET", "/kartex/static/app.css", &h).status, 404);
    }

    #[test]
    fn decoding() {
        assert_eq!(
            percent_decode("/schriften/Noto%20Sans%20Regular/0-255.pbf").unwrap(),
            "/schriften/Noto Sans Regular/0-255.pbf"
        );
        assert!(percent_decode("/%2e%2e/geheim").is_none());
        assert!(percent_decode("/%zz").is_none());
        assert!(percent_decode("/%0a").is_none());
    }

    #[test]
    fn glyphs_and_assets() {
        let a = app(false);
        let h = &[("Host", "127.0.0.1:8123"), ("Accept-Encoding", "gzip, br")];
        let r = a.handle("GET", "/schriften/Noto%20Sans%20Regular/0-255.pbf", h);
        assert_eq!(r.status, 200);
        assert!(r
            .headers
            .iter()
            .any(|(k, v)| *k == "Content-Encoding" && v == "gzip"));
        // Nicht mitgelieferter Bereich: leere, gültige Antwort.
        let r = a.handle("GET", "/schriften/Noto%20Sans%20Regular/19968-20223.pbf", h);
        assert_eq!((r.status, r.len()), (200, 0));
        let r = a.handle("GET", "/schriften/Comic%20Sans/0-255.pbf", h);
        assert_eq!(r.status, 404);
        // Ohne gzip: unkomprimiert.
        let h2 = &[("Host", "127.0.0.1:8123")];
        let r = a.handle("GET", "/static/app.js", h2);
        assert_eq!(r.status, 200);
        assert!(!r.headers.iter().any(|(k, _)| *k == "Content-Encoding"));
        let etag = r
            .headers
            .iter()
            .find(|(k, _)| *k == "ETag")
            .unwrap()
            .1
            .clone();
        let Body::Bytes(b) = r.body else { panic!() };
        assert!(std::str::from_utf8(&b).unwrap().contains("maplibre"));
        let h3 = &[("Host", "127.0.0.1:8123"), ("If-None-Match", &etag)];
        assert_eq!(a.handle("GET", "/static/app.js", h3).status, 304);
        // Worker-Adresse mit Versions-Parameter.
        assert_eq!(
            a.handle("GET", "/static/maplibre-gl-worker.mjs?v=6.19.0", h2)
                .status,
            200
        );
    }

    #[test]
    fn security_headers_everywhere() {
        let a = app(false);
        let h = &[("Host", "localhost:8123")];
        for url in [
            "/",
            "/health",
            "/lizenzen",
            "/gibtsnicht",
            "/static/app.css",
        ] {
            let r = a.handle("GET", url, h);
            let csp = &r
                .headers
                .iter()
                .find(|(k, _)| *k == "Content-Security-Policy")
                .unwrap()
                .1;
            assert!(csp.contains("connect-src 'self'"));
            assert!(csp.contains("default-src 'none'"));
            assert!(!csp.contains("http"), "keine fremden Quellen");
            assert!(r
                .headers
                .iter()
                .any(|(k, v)| *k == "X-Content-Type-Options" && v == "nosniff"));
        }
        let r = a.handle("POST", "/", h);
        assert_eq!(r.status, 405);
        let r = a.handle("GET", "/", &[("Host", "evil.example:8123")]);
        assert_eq!(r.status, 403);
    }

    #[test]
    fn health_and_styles() {
        let a = app(false);
        let h = &[("Host", "127.0.0.1:8123")];
        let r = a.handle("GET", "/health", h);
        let Body::Bytes(b) = r.body else { panic!() };
        let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
        assert_eq!(v["status"], "ok");
        assert_eq!(v["version"], VERSION);
        assert_eq!(v["suche"], 1, "Suchformat 1 (docs/suche.md)");
        for m in ["hell", "dunkel"] {
            let r = a.handle("GET", &format!("/stil/leer/{m}.json"), h);
            assert_eq!(r.status, 200);
        }
        assert_eq!(a.handle("GET", "/stil/leer/bunt.json", h).status, 404);
        assert_eq!(a.handle("GET", "/stil/x/hell.json", h).status, 404);
    }

    #[test]
    fn theme_css_has_forced_modes() {
        let css = theme_css(theme::builtin());
        assert!(css.starts_with(&theme::css(theme::builtin())));
        assert!(css.contains(":root[data-schema=hell]"));
        assert!(css.contains(":root[data-schema=dunkel]"));
    }

    #[test]
    fn reply_file_body_reads() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("k.pmtiles");
        let mut data = crate::pmtiles::test_header(1, 300);
        data.resize(300, 7);
        std::fs::write(&p, &data).unwrap();
        let pack = crate::packs::open(&p, "k".into()).unwrap();
        let r = serve_pack(&pack, &[("Range", "bytes=127-129")]);
        assert_eq!(r.status, 206);
        let Body::File(mut rd, len) = r.body else {
            panic!()
        };
        let mut out = Vec::new();
        rd.read_to_end(&mut out).unwrap();
        assert_eq!((len, out), (3, vec![7, 7, 7]));
    }

    #[test]
    fn query_params() {
        assert_eq!(
            query_param("/api/search?q=bad+oeyn&limit=3", "q").unwrap(),
            "bad oeyn"
        );
        assert_eq!(query_param("/api/search?q=K%C3%B6ln", "q").unwrap(), "Köln");
        assert_eq!(query_param("/api/search?x=1&q=", "q").unwrap(), "");
        assert_eq!(
            query_param("/api/search?q=a%2F..%2Fb#x", "q").unwrap(),
            "a/../b"
        );
        assert!(query_param("/api/search?q=%zz", "q").is_none());
        assert!(query_param("/api/search?q=%ff", "q").is_none());
        assert!(query_param("/api/search", "q").is_none());
    }

    fn body_json(r: Reply) -> (u16, serde_json::Value) {
        let status = r.status;
        let Body::Bytes(b) = r.body else { panic!() };
        (status, serde_json::from_slice(&b).unwrap())
    }

    fn sample_index() -> orte::Index {
        let p = |name: &str, kind, lon, lat, zmax| orte::Place {
            name: name.into(),
            alt: None,
            kind,
            population: 0,
            lon,
            lat,
            zoom: 13,
            zmax,
        };
        orte::Index::new(vec![
            p("Bielefeld", Kind::City, 8.531, 52.0191, 15),
            p("Brackwede", Kind::Suburb, 8.5163, 51.9875, 15),
            p("Paris", Kind::City, 2.35, 48.85, 6),
        ])
    }

    #[test]
    fn search_api_while_building_and_after() {
        let (t, _) = Texts::load("de");
        let mut a = App::new(Vec::new(), &t, 8123, false, "/karte/");
        let h = [("Host", "127.0.0.1:8123")];
        // Während des Aufbaus: 503 mit Retry-After (einheitlich), „bereit: false“ (Oberfläche).
        let r = a.handle("GET", "/api/search?q=Biele", &h);
        assert_eq!(r.status, 503);
        assert!(r
            .headers
            .iter()
            .any(|(k, v)| *k == "Retry-After" && v == "2"));
        assert_eq!(body_json(r).1, json!([]));
        let (s, v) = body_json(a.handle("GET", "/karte/api/orte?q=Biele", &h));
        assert_eq!((s, &v["bereit"]), (200, &json!(false)));

        a.orte = Orte::ready(sample_index());
        let (s, v) = body_json(a.handle("GET", "/api/search?q=biele", &h));
        assert_eq!(s, 200);
        assert_eq!(
            v,
            json!([{
                "title": "Bielefeld",
                "snippet": "Großstadt",
                "url": "/karte/?ziel=52.01910,8.53100#11/52.01910/8.53100",
                "art": "ort",
            }])
        );
        let (_, v) = body_json(a.handle("GET", "/karte/api/search?q=brack", &h));
        assert_eq!(v[0]["snippet"], "Stadtteil von Bielefeld");
        // Zoom auf vorhandene Daten begrenzt (Paris nur in der Weltübersicht bis z6).
        let (_, v) = body_json(a.handle("GET", "/api/orte?q=Paris", &h));
        assert_eq!(v["bereit"], true);
        let t0 = &v["treffer"][0];
        assert_eq!(
            (t0["name"].as_str(), t0["zoom"].as_u64()),
            (Some("Paris"), Some(6))
        );
        assert_eq!(t0["lon"], 2.35);
        assert_eq!(
            t0["url"],
            "/karte/?ziel=48.85000,2.35000#6/48.85000/2.35000"
        );
        // Grenzen: leere Anfrage, limit.
        assert_eq!(
            body_json(a.handle("GET", "/api/search?q=", &h)).1,
            json!([])
        );
        assert_eq!(body_json(a.handle("GET", "/api/search", &h)).1, json!([]));
        let (_, v) = body_json(a.handle("GET", "/api/search?q=b&limit=1", &h));
        assert_eq!(v.as_array().unwrap().len(), 1);
        let (_, v) = body_json(a.handle("GET", "/api/search?q=b&limit=0", &h));
        assert_eq!(v.as_array().unwrap().len(), 1, "mindestens 1");
        let long = format!("/api/search?q={}", "a".repeat(5000));
        assert_eq!(a.handle("GET", &long, &h).status, 200);
        // Ohne Pfadpräfix beginnt die Adresse mit „/“.
        let mut b = App::new(Vec::new(), &t, 8123, false, "/");
        b.orte = Orte::ready(sample_index());
        let (_, v) = body_json(b.handle("GET", "/api/search?q=Biele", &h));
        assert_eq!(v[0]["url"], "/?ziel=52.01910,8.53100#11/52.01910/8.53100");
    }

    #[test]
    fn search_art_eigener_ort() {
        let (t, _) = Texts::load("de");
        let dir = tempfile::tempdir().unwrap();
        let mut a = App::new(Vec::new(), &t, 8123, false, "/karte/");
        a.orte = Orte::ready(sample_index());
        a.eigene = EigeneOrte::oeffnen(Some(dir.path()));
        a.eigene.neu("Biele-Hütte", "", 52.0, 8.5).unwrap();
        let h = [("Host", "127.0.0.1:8123")];
        let (_, v) = body_json(a.handle("GET", "/api/search?q=biele", &h));
        assert_eq!(v[0]["title"], "Biele-Hütte");
        assert_eq!(v[0]["art"], "eigener-ort");
        assert_eq!(v[1]["art"], "ort");
    }

    #[test]
    fn streets_in_search_while_building_and_after() {
        let (t, _) = Texts::load("de");
        let mut a = App::new(Vec::new(), &t, 8123, false, "/karte/");
        let h = [("Host", "127.0.0.1:8123")];
        a.orte = Orte::ready(sample_index());
        // Orte fertig, Straßen im Aufbau: Orte kommen, Hinweis „aufbau“.
        let (s, v) = body_json(a.handle("GET", "/api/orte?q=Biele", &h));
        assert_eq!(
            (s, &v["bereit"], &v["strassen"]),
            (200, &json!(true), &json!("aufbau"))
        );
        assert_eq!(v["treffer"][0]["name"], "Bielefeld");
        assert_eq!(v["treffer"][0]["art"], "ort");
        let (s, v) = body_json(a.handle("GET", "/api/search?q=Biele", &h));
        assert_eq!((s, v.as_array().unwrap().len()), (200, 1));
        // Straßen fertig.
        let streets = crate::strassen::test_index(
            &sample_index(),
            &[
                ("Bielefelder Straße", &[(8.528, 52.021), (8.534, 52.021)]),
                (
                    "Detmolder Straße",
                    &[(8.535, 52.015), (8.56, 52.01), (8.58, 52.005)],
                ),
                ("Hauptstraße", &[(8.515, 51.986), (8.517, 51.988)]),
            ],
            15,
        );
        a.strassen = Strassen::ready(vec![streets]);
        let (_, v) = body_json(a.handle("GET", "/karte/api/orte?q=Biele&bei=52.0,8.5", &h));
        assert_eq!(v["strassen"], "bereit");
        let tr = v["treffer"].as_array().unwrap();
        let arten: Vec<_> = tr
            .iter()
            .map(|x| (x["art"].as_str(), x["name"].as_str()))
            .collect();
        assert_eq!(
            arten,
            [
                (Some("ort"), Some("Bielefeld")),
                (Some("strasse"), Some("Bielefelder Straße"))
            ],
            "Orte zuerst, dann Straßen"
        );
        let st = &tr[1];
        assert_eq!(st["zusatz"], "Straße in Bielefeld");
        assert_eq!(st["kurz"], "in Bielefeld");
        assert_eq!(st["zmax"], 15);
        assert_eq!(st["bbox"], json!([8.528, 52.021, 8.534, 52.021]));
        assert!(st["url"]
            .as_str()
            .unwrap()
            .starts_with("/karte/?ziel=52.02100,8.53400#"));
        // Stadtteil im Zusatz.
        let (_, v) = body_json(a.handle("GET", "/api/orte?q=hauptstr", &h));
        assert_eq!(v["treffer"][0]["zusatz"], "Straße in Bielefeld-Brackwede");
        // Einheitliches Format mit Pfadpräfix, Eingrenzung auf einen Ort.
        let (s, v) = body_json(a.handle("GET", "/karte/api/search?q=detmolder+str", &h));
        assert_eq!(s, 200);
        assert_eq!(v.as_array().unwrap().len(), 1);
        assert_eq!(v[0]["title"], "Detmolder Straße");
        assert_eq!(v[0]["art"], "strasse");
        assert_eq!(v[0]["snippet"], "Straße in Bielefeld");
        let url = v[0]["url"].as_str().unwrap();
        assert!(url.starts_with("/karte/?ziel=52.01000,8.56000#"), "{url}");
        let (_, v) = body_json(a.handle("GET", "/api/search?q=Hauptstra%C3%9Fe%2C+Bielefeld", &h));
        assert_eq!(v[0]["title"], "Hauptstraße");
        let (_, v) = body_json(a.handle("GET", "/api/search?q=hauptstr+paris", &h));
        assert_eq!(v, json!([]));
        // limit gilt für Orte und Straßen zusammen, Orte zuerst.
        let titles = |url: &str| -> Vec<serde_json::Value> {
            let (_, v) = body_json(a.handle("GET", url, &h));
            v.as_array()
                .unwrap()
                .iter()
                .map(|x| x["title"].clone())
                .collect()
        };
        assert_eq!(titles("/api/search?q=biele&limit=1"), [json!("Bielefeld")]);
        assert_eq!(
            titles("/api/search?q=biele&limit=2"),
            [json!("Bielefeld"), json!("Bielefelder Straße")]
        );
        // Ungültige Kartenmitte wird ignoriert.
        assert_eq!(a.handle("GET", "/api/orte?q=haupt&bei=x,y", &h).status, 200);
        assert_eq!(
            a.handle("GET", "/api/orte?q=haupt&bei=99,500", &h).status,
            200
        );
    }

    #[test]
    fn addresses_in_search_and_license_page() {
        use crate::adressen::{schreiben, Adresse, Adressen, Kopf, Quelle, Sammler};
        use crate::hausnummern::{Adressbestand, Quelle as Paket};
        let (t, _) = Texts::load("de");
        let mut a = App::new(Vec::new(), &t, 8123, false, "/karte/");
        let h = [("Host", "127.0.0.1:8123")];
        a.orte = Orte::ready(sample_index());
        a.strassen = Strassen::ready(vec![crate::strassen::test_index(
            &sample_index(),
            &[("Hauptstraße", &[(8.515, 51.986), (8.517, 51.988)])],
            15,
        )]);
        let ohne = |a: &App, q: &str| body_json(a.handle("GET", q, &h)).1;
        let vorher = ohne(&a, "/api/orte?q=Hauptstra%C3%9Fe+3");
        let mut s = Sammler::new();
        for (nr, plz, ort, lon) in [
            ("1", "33647", "Bielefeld", 8.5155),
            ("3", "33647", "Bielefeld", 8.516),
            ("3", "", "", 8.5169),
        ] {
            s.hinzufuegen(&Adresse {
                strasse: "Hauptstraße",
                nummer: nr,
                plz,
                ort,
                lon,
                lat: 51.987,
                quelle: Quelle::Punkt,
            })
            .unwrap();
        }
        let kopf = Kopf {
            gebiet: "detmold-regbez".into(),
            stand: "2026-11-30T21:21:02Z".into(),
            lizenz: crate::adressen::LIZENZ_OSM.into(),
            ..Kopf::default()
        };
        let mut b = Vec::new();
        schreiben(&mut b, &kopf, s).unwrap();
        // Ohne Adresspaket: Straße wie bisher (auch mit Nummer nichts anderes).
        assert!(!a.lizenzen_adressen().contains("detmold"));
        a.adressen = Adressbestand::mit(vec![Paket {
            datei: "detmold.adressen".into(),
            adressen: Adressen::aus_bytes(b).unwrap(),
        }]);
        let (_, v) = body_json(a.handle("GET", "/api/orte?q=Hauptstr.+3", &h));
        let tr = v["treffer"].as_array().unwrap();
        assert_eq!(tr.len(), 2, "{v}");
        // Gruppe ohne PLZ steht im Adresspaket vorn; für den Test die mit PLZ zuerst.
        let mut tr = tr.clone();
        tr.sort_by_key(|x| x["zusatz"].as_str().unwrap().len());
        assert_eq!(tr[0]["art"], "adresse");
        assert_eq!(tr[0]["name"], "Hauptstraße 3");
        assert_eq!(tr[0]["zusatz"], "Adresse in 33647 Bielefeld");
        assert_eq!(tr[0]["kurz"], "in 33647 Bielefeld");
        assert_eq!(tr[0]["guete"], "genau");
        assert_eq!(tr[0]["zoom"], 17);
        assert_eq!(
            tr[0]["url"],
            "/karte/?ziel=51.98700,8.51600#17/51.98700/8.51600"
        );
        // Ohne PLZ und Ort: Ort der Straße.
        assert_eq!(tr[1]["zusatz"], "Adresse in Bielefeld-Brackwede");
        assert_eq!(tr[1]["kurz"], "in Bielefeld-Brackwede");
        // Ausweichtreffer klar gekennzeichnet.
        let (_, v) = body_json(a.handle("GET", "/api/search?q=Hauptstra%C3%9Fe+2", &h));
        assert_eq!(
            v,
            json!([{
                "title": "Hauptstraße 1",
                "snippet": "Nr. 2 nicht gefunden – nächste: 1, 33647 Bielefeld",
                "url": "/karte/?ziel=51.98700,8.51550#17/51.98700/8.51550",
                "art": "adresse",
            }])
        );
        // Ohne Hausnummer in der Eingabe: wie vorher.
        assert_eq!(ohne(&a, "/api/orte?q=Hauptstra%C3%9Fe"), {
            let mut b = App::new(Vec::new(), &t, 8123, false, "/karte/");
            b.orte = Orte::ready(sample_index());
            b.strassen = Strassen::ready(vec![crate::strassen::test_index(
                &sample_index(),
                &[("Hauptstraße", &[(8.515, 51.986), (8.517, 51.988)])],
                15,
            )]);
            ohne(&b, "/api/orte?q=Hauptstra%C3%9Fe")
        });
        assert_eq!(
            vorher["treffer"],
            json!([]),
            "bisher kein Treffer mit Nummer"
        );
        // Lizenzseite nennt Gebiet und Datenstand.
        let r = a.handle("GET", "/lizenzen", &h);
        let Body::Bytes(b) = r.body else { panic!() };
        let seite = String::from_utf8(b.to_vec()).unwrap();
        assert!(seite.contains("detmold.adressen"));
        assert!(seite.contains("Gebiet detmold-regbez · Datenstand 30.11.2026"));
        assert!(!seite.contains("<!--adressen-->"));
        assert_eq!(datum("kaputt"), "kaputt");
    }

    #[test]
    fn koordinaten_schnittstelle() {
        let a = app(false);
        let h = [("Host", "127.0.0.1:8123")];
        // Referenz V1 (Eiffelturm): 31N 448251.898 5411943.794
        let (s, v) = body_json(a.handle("GET", "/api/koordinaten?lat=48.8583&lon=2.2945", &h));
        assert_eq!(s, 200);
        assert_eq!(v["utm"], "31U 448251 5411943");
        assert_eq!(v["mgrs1"], "31U DQ 48251 11943");
        assert_eq!(v["mgrs10"], "31U DQ 4825 1194");
        assert_eq!(v["dezimal"], "48,85830° N  2,29450° O");
        assert_eq!(v["gms"], "48° 51′ 29,9″ N  2° 17′ 40,2″ O");
        assert!(v.get("hinweis").is_none());
        // Polargebiet: kein UTM, verständlicher Hinweis
        let (s, v) = body_json(a.handle("GET", "/api/koordinaten?lat=85&lon=10", &h));
        assert_eq!(s, 200);
        assert!(v.get("utm").is_none() && v.get("mgrs1").is_none());
        assert!(v["hinweis"].as_str().unwrap().contains("UPS"));
        for q in [
            "",
            "?lat=91&lon=0",
            "?lat=1",
            "?lat=x&lon=1",
            "?lat=NaN&lon=1",
        ] {
            let r = a.handle("GET", &format!("/api/koordinaten{q}"), &h);
            assert_eq!(r.status, 400, "{q}");
        }
    }

    #[test]
    fn messen_schnittstelle() {
        let a = app(false);
        let h = [("Host", "127.0.0.1:8123")];
        // Veness: Cambridge → Paris 404 km, 156,2° (SSO); zurück 337,9° (NNW)
        let (s, v) = body_json(a.handle(
            "GET",
            "/api/messen?punkte=52.205,0.119%3B48.857,2.351%3B52.205,0.119",
            &h,
        ));
        assert_eq!(s, 200);
        assert_eq!(v["teile"][0]["text"], "404 km");
        assert_eq!(v["teile"][0]["grad"], 156);
        assert_eq!(v["teile"][0]["richtung"], "SSO");
        assert_eq!(v["teile"][1]["grad"], 338);
        assert_eq!(v["teile"][1]["richtung"], "NNW");
        assert_eq!(v["summe"]["text"], "809 km");
        // Ein Punkt: keine Teilstrecke
        let (_, v) = body_json(a.handle("GET", "/api/messen?punkte=52,8", &h));
        assert_eq!(v["teile"], json!([]));
        assert_eq!(v["summe"]["text"], "0 m");
        for q in ["", "?punkte=95,1", "?punkte=a,b"] {
            assert_eq!(a.handle("GET", &format!("/api/messen{q}"), &h).status, 400);
        }
    }

    #[test]
    fn koordinaten_in_der_suche() {
        // Auch während das Ortsverzeichnis noch aufgebaut wird.
        let (t, _) = Texts::load("de");
        let a = App::new(Vec::new(), &t, 8123, false, "/karte/");
        let h = [("Host", "127.0.0.1:8123")];
        for (q, form) in [
            ("52.0215%2C+8.5350", "Dezimalgrad"),
            ("52%2C0215+8%2C5350", "Dezimalgrad"),
            ("52%C2%B001%2717.4%22N+8%C2%B032%2706%22E", "Grad"),
        ] {
            let (s, v) = body_json(a.handle("GET", &format!("/api/orte?q={q}"), &h));
            assert_eq!(s, 200, "{q}");
            let t = &v["treffer"][0];
            assert_eq!(t["art"], "koordinate", "{q}");
            assert!(t["zusatz"].as_str().unwrap().contains(form), "{q}: {t}");
            assert!((t["lat"].as_f64().unwrap() - 52.0215).abs() < 1e-6);
            assert!((t["lon"].as_f64().unwrap() - 8.535).abs() < 1e-6);
        }
        // UTM und MGRS (Rundreise über die Referenz Bergen, 32V)
        let (_, v) = body_json(a.handle("GET", "/api/orte?q=32V+297508+6700645", &h));
        let t = &v["treffer"][0];
        assert_eq!(t["art"], "koordinate");
        assert!((t["lat"].as_f64().unwrap() - 60.39135).abs() < 2e-5, "{t}");
        assert!((t["lon"].as_f64().unwrap() - 5.3249).abs() < 2e-5, "{t}");
        let (_, v) = body_json(a.handle("GET", "/api/search?q=33UXP0500444997", &h));
        assert_eq!(v[0]["snippet"], "Koordinate (MGRS, Mitte des Rasterfelds)");
        assert_eq!(v[0]["art"], "ort");
        assert!(v[0]["url"]
            .as_str()
            .unwrap()
            .starts_with("/karte/?ziel=48.24949,16.41450#15/"));
        // Kein Koordinaten-Text: normale Suche (hier noch im Aufbau)
        let (_, v) = body_json(a.handle("GET", "/api/orte?q=Bielefeld", &h));
        assert_eq!(v["bereit"], false);
    }
}
