//! Der lokale HTTP-Server (FUNKLOCH.md §6).
//!
//! Adressen:
//! - `/` Startseite, `/suche?q=` Trefferliste (Titel und Volltext, `seite=`
//!   blättert, `nur=titel` nur Titel), `/zufall[?archiv=]` Zufallsartikel,
//!   `/lizenz` Lizenz und Quellcode
//! - `/lesen/<archiv>/<pfad>` Artikelansicht (Kopfleiste + Rahmen)
//! - `/inhalt/<archiv>/<pfad>` Inhalt aus dem Archiv (HTML, Bilder, CSS …)
//! - `/health`, `/api/search?q=` (JSON), `/_/…` eigene, eingebettete Dateien
//!
//! Sicherheit: nur GET/HEAD; `Host` wird geprüft (DNS-Rebinding); Inhalte
//! der Archive bekommen eine Content-Security-Policy, die jeden Abruf von
//! außerhalb dieses Servers verbietet und ihre Skripte abschaltet.

use std::io::Read;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use funkloch_core::i18n::{Arg, Localizer};

use crate::library::{Book, Library};
use crate::pages::{self, Hit, TextHitView, TextPage, TEXT_PER_PAGE, VERSION};
use crate::snippet;
use crate::volltext;
use crate::web::{self, encode_path, RangeResult};
use crate::zim::{Blob, Dirent, MAX_SEARCH_RESULTS};

/// Eingebettete Dateien.
const WIKI_CSS: &str = include_str!("../assets/wiki.css");
const WIKI_JS: &str = include_str!("../assets/wiki.js");
/// Angleichung der Archivseiten (Regeln; Farben stellt [`artikel_css`] davor).
const ARTIKEL_CSS: &str = include_str!("../assets/artikel.css");
const ICON_SVG: &[u8] = include_bytes!("../../../packaging/icon/funkloch.svg");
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
/// GPL-Text (Funkloch Wiki steht wegen Xapian unter GPL-3.0-or-later).
const LICENSE_GPL: &str = include_str!("../../../LICENSE-GPL");

/// Content-Security-Policy der eigenen Seiten.
pub const CSP_UI: &str =
    "default-src 'none'; style-src 'self'; script-src 'self'; font-src 'self'; \
img-src 'self' data:; frame-src 'self'; connect-src 'self'; form-action 'self'; \
base-uri 'none'; frame-ancestors 'self'";

/// Content-Security-Policy der Archivinhalte: nichts von außerhalb, keine Skripte,
/// Inline-Stile erlaubt (sonst zerfallen die Artikel).
pub const CSP_CONTENT: &str = "default-src 'none'; img-src 'self' data:; media-src 'self'; \
style-src 'self' 'unsafe-inline'; font-src 'self' data:; script-src 'none'; \
connect-src 'none'; frame-src 'self'; form-action 'none'; base-uri 'self'; \
frame-ancestors 'self'";

/// Cookie „Original-Darstellung“: Archivseiten ohne eigenes Stylesheet zeigen.
pub const COOKIE_ORIGINAL: &str = "funkloch_wiki_original";
/// Größte HTML-Seite, in die das Stylesheet eingehängt wird (größere: unverändert).
const MAX_INJECT_BYTES: usize = 32 << 20;
/// Linkfarben in Archivseiten (hell, dunkel), je (Link, besuchter Link) –
/// Link wie `--link` in wiki.css, besuchte violett abgesetzt; alle ≥ 4,5:1 (Test).
pub const LINK_COLORS: [(&str, &str); 2] = [("#0F5C56", "#5B4A86"), ("#9FD6CE", "#C9BCEB")];

/// Treffer in der Liste (die Suche liefert höchstens so viele je Archiv).
const RESULTS_PER_PAGE: usize = MAX_SEARCH_RESULTS;

/// Version des einheitlichen Suchformats (`/health` → `"suche"`, docs/suche.md).
const SUCHE_FORMAT: u32 = 1;

/// Kürzt auf höchstens `max` Zeichen (Suchformat 1: Titel 200, Auszug 300).
fn kuerzen(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        text.chars().take(max - 1).collect::<String>() + "…"
    }
}
/// Größte Anfrage-Länge, die ausgewertet wird.
const MAX_QUERY_CHARS: usize = 200;
/// Titel-Treffer über den Volltext-Treffern.
const TITLES_ABOVE_TEXT: usize = 8;
/// Weiter blättern als bis Seite … geht nicht (begrenzt den Aufwand).
const MAX_TEXT_PAGE: usize = 25;
/// Zeit für die Suche im Index (je Archiv); danach die bis dahin besten Treffer.
const INDEX_TIME_LIMIT: Duration = Duration::from_millis(800);
/// Zeit für Textauszüge je Anfrage; danach Treffer ohne Auszug.
const SNIPPET_BUDGET: Duration = Duration::from_millis(1500);

/// Eine Anfrage – unabhängig von der HTTP-Bibliothek (für Tests).
#[derive(Debug, Default, Clone)]
pub struct Req<'a> {
    /// Methode (`GET`, `HEAD`, …).
    pub method: &'a str,
    /// Pfad samt Abfrage, z. B. `/suche?q=x`.
    pub url: &'a str,
    /// `Host`.
    pub host: Option<&'a str>,
    /// `Range`.
    pub range: Option<&'a str>,
    /// `If-None-Match`.
    pub if_none_match: Option<&'a str>,
    /// `Sec-Fetch-Dest` (Browser: `document`, `iframe`, `image` …).
    pub fetch_dest: Option<&'a str>,
    /// `Cookie`.
    pub cookie: Option<&'a str>,
}

/// Inhalt einer Antwort.
pub enum Body {
    /// Leer.
    Empty,
    /// Bytes im Speicher.
    Bytes(Vec<u8>),
    /// Eingebettete Bytes.
    Static(&'static [u8]),
    /// Teil eines Archiv-Eintrags `[from, to)`.
    Blob(Blob, u64, u64),
}

impl Body {
    /// Länge in Bytes.
    pub fn len(&self) -> u64 {
        match self {
            Body::Empty => 0,
            Body::Bytes(b) => b.len() as u64,
            Body::Static(b) => b.len() as u64,
            Body::Blob(_, from, to) => to - from,
        }
    }

    /// Leer?
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Als `Read` (für den Versand).
    pub fn into_reader(self) -> Box<dyn Read + Send> {
        match self {
            Body::Empty => Box::new(std::io::empty()),
            Body::Bytes(b) => Box::new(std::io::Cursor::new(b)),
            Body::Static(b) => Box::new(b),
            Body::Blob(blob, from, to) => blob.reader(from, to),
        }
    }

    /// Ganzer Inhalt (für Tests).
    pub fn to_vec(self) -> Vec<u8> {
        let mut v = Vec::new();
        let _ = self.into_reader().read_to_end(&mut v);
        v
    }
}

/// Eine Antwort.
pub struct Reply {
    /// Statuscode.
    pub status: u16,
    /// Kopfzeilen.
    pub headers: Vec<(&'static str, String)>,
    /// Inhalt.
    pub body: Body,
}

impl Reply {
    fn new(status: u16, content_type: &str, body: Body) -> Self {
        Self {
            status,
            headers: vec![("Content-Type", content_type.to_string())],
            body,
        }
    }

    fn html(status: u16, html: String) -> Self {
        Self::new(
            status,
            "text/html; charset=utf-8",
            Body::Bytes(html.into_bytes()),
        )
        .header("Content-Security-Policy", CSP_UI)
        .header("Cache-Control", "no-store")
    }

    fn json(value: &serde_json::Value) -> Self {
        Self::new(
            200,
            "application/json",
            Body::Bytes(value.to_string().into_bytes()),
        )
        .header("Cache-Control", "no-store")
        .header("Content-Security-Policy", "default-src 'none'")
    }

    fn redirect(to: &str) -> Self {
        Self::new(302, "text/plain; charset=utf-8", Body::Empty)
            .header("Location", to)
            .header("Cache-Control", "no-store")
    }

    fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    /// Wert einer Kopfzeile (für Tests).
    pub fn get(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Die Anwendung: Archive, Texte, Adresse.
pub struct App {
    lib: Library,
    lang: String,
    /// Pfadpräfix (`--base-path`) ohne abschließenden Schrägstrich, leer = `/`.
    base: String,
    theme_css: String,
    artikel_css: String,
    port: u16,
    lan: bool,
}

impl App {
    /// Neue Anwendung. `port` und `lan` dienen der Host-Prüfung.
    pub fn new(lib: Library, lang: &str, port: u16, lan: bool) -> Self {
        Self {
            lib,
            lang: lang.to_string(),
            base: String::new(),
            theme_css: funkloch_core::theme::css(funkloch_core::theme::builtin()),
            artikel_css: artikel_css(funkloch_core::theme::builtin()),
            port,
            lan,
        }
    }

    /// Pfadpräfix setzen (`--base-path`, z. B. `/wiki`), unter dem ein
    /// Reverse-Proxy das Modul anbietet. Der Server selbst antwortet weiter
    /// unter `/`; nur die erzeugten Adressen bekommen das Präfix.
    pub fn with_base_path(mut self, base: &str) -> Self {
        self.base = normalize_base(base);
        self
    }

    /// Port nachträglich setzen (bei `--port 0` erst nach dem Binden bekannt).
    pub fn set_port(&mut self, port: u16) {
        self.port = port;
    }

    /// Texte. Fluent-Bündel sind nicht `Sync`; deshalb hat jeder
    /// Arbeits-Thread sein eigenes (einmal angelegt, lebt bis Programmende).
    fn loc(&self) -> &'static Localizer {
        thread_local! {
            static LOC: std::cell::OnceCell<&'static Localizer> = const { std::cell::OnceCell::new() };
        }
        LOC.with(|c| *c.get_or_init(|| Box::leak(Box::new(crate::localizer(&self.lang)))))
    }

    /// Die Archive.
    pub fn library(&self) -> &Library {
        &self.lib
    }

    /// Beantwortet eine Anfrage.
    pub fn handle(&self, req: &Req<'_>) -> Reply {
        let reply = self.route(req);
        with_common_headers(reply)
    }

    fn route(&self, req: &Req<'_>) -> Reply {
        if !web::host_allowed(req.host, self.port, self.lan) {
            return Reply::html(
                403,
                pages::message(
                    self.loc(),
                    &self.base,
                    "bad-host-title",
                    &self.loc().tr("bad-host-text"),
                ),
            );
        }
        if req.method != "GET" && req.method != "HEAD" {
            return Reply::new(405, "text/plain; charset=utf-8", Body::Empty)
                .header("Allow", "GET, HEAD");
        }
        let (raw_path, query) = req.url.split_once('?').unwrap_or((req.url, ""));
        let raw_path = raw_path.split('#').next().unwrap_or("");
        let Some(mut path) = web::decode(raw_path, false) else {
            return self.bad_request();
        };
        // Mit Pfadpräfix: Der Proxy entfernt es normalerweise. Kommt eine Anfrage
        // trotzdem mit Präfix an (direkter Aufruf ohne Proxy, die eigenen Links
        // tragen das Präfix), wird es hier entfernt.
        if !self.base.is_empty() {
            if let Some(base) = web::decode(&self.base, false) {
                if path == base {
                    path = "/".into();
                } else if let Some(rest) = path.strip_prefix(&format!("{base}/")) {
                    path = format!("/{rest}");
                }
            }
        }
        match path.as_str() {
            "/" => Reply::html(200, pages::home(self.loc(), &self.base, &self.lib)),
            "/health" => Reply::json(
                &serde_json::json!({"status": "ok", "version": VERSION, "suche": SUCHE_FORMAT}),
            ),
            "/suche" => self.search_page(query),
            "/api/search" => self.api_search(query),
            "/zufall" => self.random(query),
            "/lizenz" => Reply::html(200, pages::license(self.loc(), &self.base)),
            "/_/LICENSE-GPL.txt" => {
                static_file("text/plain; charset=utf-8", LICENSE_GPL.as_bytes().to_vec())
            }
            "/_/theme.css" => static_file(
                "text/css; charset=utf-8",
                self.theme_css.as_bytes().to_vec(),
            ),
            "/_/artikel.css" => static_file(
                "text/css; charset=utf-8",
                self.artikel_css.as_bytes().to_vec(),
            ),
            "/_/darstellung" => self.toggle_original(query),
            "/_/wiki.css" => static_file("text/css; charset=utf-8", WIKI_CSS.as_bytes().to_vec()),
            "/_/wiki.js" => static_file(
                "text/javascript; charset=utf-8",
                WIKI_JS.as_bytes().to_vec(),
            ),
            "/_/icon.svg" | "/favicon.ico" => static_file("image/svg+xml", ICON_SVG.to_vec()),
            p => {
                if let Some(name) = p.strip_prefix("/_/schriften/") {
                    match FONTS.iter().find(|(n, _, _)| *n == name) {
                        Some((_, typ, data)) => static_file(typ, data.to_vec()),
                        None => self.not_found(),
                    }
                } else if let Some(rest) = p.strip_prefix("/lesen/") {
                    self.viewer(req, rest)
                } else if let Some(rest) = p.strip_prefix("/inhalt/") {
                    self.content(req, rest)
                } else {
                    self.not_found()
                }
            }
        }
    }

    fn not_found(&self) -> Reply {
        Reply::html(
            404,
            pages::message(
                self.loc(),
                &self.base,
                "not-found-title",
                &self.loc().tr("not-found-text"),
            ),
        )
    }

    fn bad_request(&self) -> Reply {
        Reply::html(
            400,
            pages::message(
                self.loc(),
                &self.base,
                "bad-request-title",
                &self.loc().tr("bad-request-text"),
            ),
        )
    }

    fn server_error(&self, e: &crate::zim::ZimError) -> Reply {
        log(&format!("error: {e}"));
        let text = self.loc().tr_args(
            "server-error-text",
            &[("reason", Arg::from(self.loc().tr(e.key())))],
        );
        Reply::html(
            500,
            pages::message(self.loc(), &self.base, "server-error-title", &text),
        )
    }

    /// `archiv/rest` → (Archiv, Eintrag oder `None` = Hauptseite).
    fn lookup<'a>(&'a self, rest: &str) -> Result<(&'a Book, Option<Dirent>), Reply> {
        let (id, entry) = rest.split_once('/').unwrap_or((rest, ""));
        let Some(book) = self.lib.book(id) else {
            return Err(self.not_found());
        };
        if entry.is_empty() {
            return Ok((book, None));
        }
        let Some((ns, path)) = book.split_url_path(entry) else {
            return Err(self.not_found());
        };
        match book.archive.find(ns, path) {
            Ok(Some(i)) => match book.archive.dirent(i) {
                Ok(d) => Ok((book, Some(d))),
                Err(e) => Err(self.server_error(&e)),
            },
            Ok(None) => Err(self.not_found()),
            Err(e) => Err(self.server_error(&e)),
        }
    }

    fn reader_url(&self, book: &Book, d: &Dirent) -> String {
        format!(
            "{}/lesen/{}/{}",
            self.base,
            encode_path(&book.id),
            encode_path(&book.entry_url_path(d))
        )
    }

    fn content_url(&self, book: &Book, d: &Dirent) -> String {
        format!(
            "{}/inhalt/{}/{}",
            self.base,
            encode_path(&book.id),
            encode_path(&book.entry_url_path(d))
        )
    }

    /// Artikelansicht.
    fn viewer(&self, req: &Req<'_>, rest: &str) -> Reply {
        let (book, entry) = match self.lookup(rest) {
            Ok(x) => x,
            Err(r) => return r,
        };
        let d = match entry {
            Some(d) => d,
            None => match book.archive.main_page() {
                Ok(Some(d)) => return Reply::redirect(&self.reader_url(book, &d)),
                Ok(None) => return self.not_found(),
                Err(e) => return self.server_error(&e),
            },
        };
        if d.is_redirect() {
            return match book.archive.resolve(d.index) {
                Ok(t) => Reply::redirect(&self.reader_url(book, &t)),
                Err(e) => self.server_error(&e),
            };
        }
        let original = wants_original(req.cookie);
        let toggle = format!(
            "{}/_/darstellung?original={}&zurueck={}",
            self.base,
            if original { 0 } else { 1 },
            web::encode_query(&self.reader_url(book, &d))
        );
        Reply::html(
            200,
            pages::viewer(
                self.loc(),
                &self.base,
                book,
                &d.title,
                &self.content_url(book, &d),
                (original, &toggle),
            ),
        )
    }

    /// `/_/darstellung?original=1|0&zurueck=…`: merkt die Wahl im Browser (Cookie)
    /// und kehrt zur Artikelansicht zurück. Funktioniert auch ohne Skript.
    fn toggle_original(&self, query: &str) -> Reply {
        let original = web::query_param(query, "original").as_deref() == Some("1");
        // Nur zurück in die eigene Artikelansicht (keine offene Weiterleitung).
        let back = web::query_param(query, "zurueck")
            .filter(|z| {
                z.starts_with(&format!("{}/lesen/", self.base))
                    && z.bytes().all(|b| b.is_ascii_graphic() && b != b'\\')
            })
            .unwrap_or_else(|| format!("{}/", self.base));
        let path = if self.base.is_empty() {
            "/"
        } else {
            &self.base
        };
        let cookie = if original {
            format!("{COOKIE_ORIGINAL}=1; Path={path}; Max-Age=31536000; SameSite=Strict; HttpOnly")
        } else {
            format!("{COOKIE_ORIGINAL}=; Path={path}; Max-Age=0; SameSite=Strict; HttpOnly")
        };
        Reply::redirect(&back).header("Set-Cookie", cookie)
    }

    /// Inhalt aus dem Archiv – mit ETag, Range und strenger CSP.
    fn content(&self, req: &Req<'_>, rest: &str) -> Reply {
        let (book, entry) = match self.lookup(rest) {
            Ok(x) => x,
            Err(r) => return r,
        };
        let Some(d) = entry else {
            return match book.archive.main_page() {
                Ok(Some(d)) => Reply::redirect(&self.content_url(book, &d)),
                Ok(None) => self.not_found(),
                Err(e) => self.server_error(&e),
            };
        };
        if d.is_redirect() {
            // Weiterleiten statt ausliefern, damit relative Links im Ziel stimmen.
            return match book.archive.resolve(d.index) {
                Ok(t) => Reply::redirect(&self.content_url(book, &t)),
                Err(e) => self.server_error(&e),
            };
        }
        let mime = book.archive.mime(&d).to_string();
        // Artikel direkt im Browser geöffnet (z. B. „Link in neuem Tab“):
        // lieber mit Kopfleiste zeigen.
        if req.fetch_dest == Some("document") && mime.starts_with("text/html") {
            return Reply::redirect(&self.reader_url(book, &d));
        }
        // HTML bekommt das eigene Stylesheet (außer „Original-Darstellung“);
        // eigenes ETag, damit der Browser beide Fassungen auseinanderhält.
        let inject = mime.starts_with("text/html") && !wants_original(req.cookie);
        let etag = format!(
            "\"{}-{}{}\"",
            &book.archive.uuid_hex()[..16],
            d.index,
            if inject { "-fl" } else { "" }
        );
        if req
            .if_none_match
            .is_some_and(|v| v.split(',').any(|t| t.trim() == etag || t.trim() == "*"))
        {
            return Reply::new(304, &mime, Body::Empty)
                .header("ETag", etag)
                .header("Cache-Control", "no-cache");
        }
        let blob = match book.archive.content(&d) {
            Ok(b) => b,
            Err(e) => return self.server_error(&e),
        };
        let injected = if inject {
            // Zu groß oder nicht lesbar → unverändert ausliefern.
            blob.to_vec(MAX_INJECT_BYTES).ok().map(|html| {
                let tag = format!(
                    "<link rel=\"stylesheet\" href=\"{}/_/artikel.css\" data-funkloch=\"angleichung\">",
                    self.base
                );
                inject_stylesheet(&html, &tag)
            })
        } else {
            None
        };
        let len = injected.as_ref().map_or(blob.len(), |v| v.len() as u64);
        let part = |from: u64, to: u64| match &injected {
            Some(v) => Body::Bytes(v[from as usize..to as usize].to_vec()),
            None => Body::Blob(blob.clone(), from, to),
        };
        let content_type = if mime.is_empty() {
            "application/octet-stream".to_string()
        } else {
            mime
        };
        let base = |status: u16, body: Body| {
            Reply::new(status, &content_type, body)
                .header("ETag", etag.clone())
                .header("Cache-Control", "no-cache")
                .header("Accept-Ranges", "bytes")
                .header("Content-Security-Policy", CSP_CONTENT)
                .header("X-Frame-Options", "SAMEORIGIN")
        };
        match web::parse_range(req.range, len) {
            RangeResult::Full => base(200, part(0, len)),
            RangeResult::Part(from, to) => base(206, part(from, to))
                .header("Content-Range", format!("bytes {from}-{}/{len}", to - 1)),
            RangeResult::Unsatisfiable => {
                base(416, Body::Empty).header("Content-Range", format!("bytes */{len}"))
            }
        }
    }

    /// Sucht in allen Archiven (oder in einem). Liefert Treffer und „es gibt mehr“.
    fn search(&self, q: &str, only: Option<&str>, limit: usize) -> (Vec<Hit<'_>>, bool) {
        let q: String = q.chars().take(MAX_QUERY_CHARS).collect();
        let mut groups: Vec<(u64, Vec<Hit<'_>>)> = Vec::new();
        let mut more = false;
        for book in self
            .lib
            .books
            .iter()
            .filter(|b| only.is_none_or(|id| b.id == id))
        {
            match book.archive.title_search(&q, limit) {
                Ok(found) => {
                    more |= found.len() >= limit;
                    let mut group = Vec::new();
                    for hit in found {
                        let url = match book.archive.dirent(hit.index) {
                            Ok(d) => self.reader_url(book, &d),
                            Err(_) => continue,
                        };
                        group.push(Hit { book, hit, url });
                    }
                    let size = book
                        .articles
                        .unwrap_or_else(|| u64::from(book.archive.entry_count()));
                    groups.push((size, group));
                }
                Err(e) => log(&format!("search in {}: {e}", book.id)),
            }
        }
        // Kleine Archive zuerst (z. B. 38 Notfall-Seiten neben Wikipedia), dann
        // abwechselnd je Archiv – sonst gehen sie alphabetisch gemischt unter.
        groups.sort_by_key(|(size, _)| *size);
        let mut hits = interleave(groups.into_iter().map(|(_, g)| g).collect(), |h| {
            h.hit.exact
        });
        if hits.len() > limit {
            hits.truncate(limit);
            more = true;
        }
        (hits, more)
    }

    /// Volltextsuche in allen Archiven mit Index (oder in einem). `None`:
    /// kein Archiv hat einen benutzbaren Index.
    fn text_search(
        &self,
        q: &str,
        only: Option<&str>,
        offset: usize,
        count: usize,
        snippet_budget: Duration,
    ) -> Option<TextPage<'_>> {
        let books: Vec<&Book> = self
            .lib
            .books
            .iter()
            .filter(|b| only.is_none_or(|id| b.id == id))
            .filter(|b| b.fulltext().is_some())
            .collect();
        if books.is_empty() {
            return None;
        }
        let q: String = q.chars().take(MAX_QUERY_CHARS).collect();
        let started = Instant::now();
        let want = u32::try_from(offset + count + 1).unwrap_or(u32::MAX);
        let mut page = TextPage::default();
        let mut found = Vec::new();
        let mut all_partial = true;
        for book in books {
            let Some(index) = book.fulltext() else {
                continue;
            };
            match index.search(&q, 0, want, INDEX_TIME_LIMIT) {
                Ok(r) => {
                    page.estimate += r.estimate;
                    if !r.hits.is_empty() {
                        all_partial &= r.partial;
                    }
                    for t in r.terms {
                        if !page.terms.contains(&t) {
                            page.terms.push(t);
                        }
                    }
                    found.extend(r.hits.into_iter().map(|h| (book, h, r.partial)));
                }
                Err(e) => {
                    log(&format!("full text search in {}: {e}", book.id));
                    page.failed = true;
                }
            }
        }
        // Treffer mit allen Wörtern zuerst, dann nach Gewicht (Archive gemischt).
        found.sort_by(|a, b| {
            a.2.cmp(&b.2)
                .then_with(|| b.1.weight.total_cmp(&a.1.weight))
        });
        page.partial = !found.is_empty() && all_partial;
        page.more = found.len() > offset + count;
        for (book, hit, _) in found.into_iter().skip(offset).take(count) {
            let Some(d) = volltext::entry_for(&book.archive, &hit.data) else {
                continue;
            };
            let snippet = if started.elapsed() < snippet_budget {
                self.snippet(book, &d, &page.terms)
            } else {
                Vec::new()
            };
            page.hits.push(TextHitView {
                book,
                title: d.title.clone(),
                url: self.reader_url(book, &d),
                snippet,
            });
        }
        Some(page)
    }

    /// Textauszug aus dem Artikel (begrenzt; leer, wenn nicht lesbar).
    fn snippet(&self, book: &Book, d: &Dirent, terms: &[String]) -> Vec<snippet::Piece> {
        if !book.archive.mime(d).starts_with("text/html") {
            return Vec::new();
        }
        let Ok(blob) = book.archive.content(d) else {
            return Vec::new();
        };
        let mut html = Vec::new();
        let len = blob.len().min(snippet::MAX_HTML_BYTES as u64);
        if blob.reader(0, len).read_to_end(&mut html).is_err() {
            return Vec::new();
        }
        // Erst nur Fließtext (ohne Infobox); steht dort kein Suchwort, alles.
        let prose = snippet::html_to_text(&html, snippet::MAX_TEXT_CHARS, true);
        let pieces = snippet::excerpt(&prose, terms, snippet::EXCERPT_CHARS);
        if pieces.iter().any(|p| p.hit) {
            return pieces;
        }
        let all = snippet::html_to_text(&html, snippet::MAX_TEXT_CHARS, false);
        let full = snippet::excerpt(&all, terms, snippet::EXCERPT_CHARS);
        if full.iter().any(|p| p.hit) || pieces.is_empty() {
            full
        } else {
            pieces
        }
    }

    fn search_page(&self, query: &str) -> Reply {
        let q = web::query_param(query, "q").unwrap_or_default();
        let q = q.trim();
        let only = web::query_param(query, "archiv");
        let titles_only = web::query_param(query, "nur").as_deref() == Some("titel");
        let page_no = web::query_param(query, "seite")
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(1)
            .clamp(1, MAX_TEXT_PAGE);
        let (hits, more) = self.search(q, only.as_deref(), RESULTS_PER_PAGE);
        // Wie bei Wikipedia: Passt ein Titel genau, gleich dorthin.
        if web::query_param(query, "liste").is_none() {
            if let Some(h) = hits.iter().find(|h| h.hit.exact) {
                return Reply::redirect(&h.url);
            }
        }
        let text = if titles_only || q.is_empty() {
            None
        } else {
            self.text_search(
                q,
                only.as_deref(),
                (page_no - 1) * TEXT_PER_PAGE,
                TEXT_PER_PAGE,
                SNIPPET_BUDGET,
            )
        };
        let multi = self.lib.books.len() > 1;
        let html = match text {
            Some(text) => {
                let more_titles = more || hits.len() > TITLES_ABOVE_TEXT;
                let titles: &[Hit<'_>] = if page_no == 1 {
                    &hits[..hits.len().min(TITLES_ABOVE_TEXT)]
                } else {
                    &[]
                };
                pages::results_fulltext(
                    self.loc(),
                    &self.base,
                    &pages::FulltextView {
                        query: q,
                        only: only.as_deref(),
                        titles,
                        more_titles,
                        text: &text,
                        page: page_no,
                        last_page: page_no >= MAX_TEXT_PAGE,
                        multi,
                    },
                )
            }
            None => pages::results(
                self.loc(),
                &self.base,
                q,
                &hits,
                more,
                multi,
                self.fulltext_hint(titles_only),
            ),
        };
        Reply::html(200, html)
    }

    /// Hinweis unter der reinen Titelliste: warum es keine Volltextsuche gibt.
    fn fulltext_hint(&self, titles_only: bool) -> &'static str {
        if titles_only {
            "search-hint-titles-only"
        } else if self
            .lib
            .books
            .iter()
            .any(|b| matches!(b.fulltext, volltext::State::NotBuiltIn))
        {
            "search-hint-not-built-in"
        } else if self
            .lib
            .books
            .iter()
            .any(|b| matches!(b.fulltext, volltext::State::Broken(_)))
        {
            "search-hint-index-broken"
        } else {
            "search-hint"
        }
    }

    fn api_search(&self, query: &str) -> Reply {
        let q = web::query_param(query, "q").unwrap_or_default();
        // Suchformat 1 (docs/suche.md): Anfrage höchstens 200 Zeichen.
        let q: String = q.trim().chars().take(200).collect();
        let q = q.trim();
        let limit = web::query_param(query, "limit")
            .and_then(|l| l.parse::<usize>().ok())
            .unwrap_or(20)
            .clamp(1, MAX_SEARCH_RESULTS);
        // nur=titel: schnelle Vorschläge beim Tippen (wiki.js).
        let titles_only = web::query_param(query, "nur").as_deref() == Some("titel");
        let (hits, _) = self.search(q, None, limit);
        let title_entry = |h: &Hit<'_>| {
            let snippet = match &h.hit.redirect_to {
                Some(t) => self
                    .loc()
                    .tr_args("search-redirect", &[("target", Arg::from(t))]),
                None => h.book.title.clone(),
            };
            // Pfad ohne Rechner (beginnt mit --base-path): stimmt direkt
            // und hinter einem Proxy, der das Präfix entfernt.
            (h.hit.title.clone(), snippet, h.url.clone())
        };
        let text = if titles_only || q.is_empty() {
            None
        } else {
            self.text_search(q, None, 0, limit, SNIPPET_BUDGET)
        };
        let mut list: Vec<(String, String, String)> = Vec::new();
        match text {
            None => list.extend(hits.iter().map(title_entry)),
            Some(text) => {
                // Genau passende Titel zuerst, dann Titel aus Archiven ohne
                // Suchindex (z. B. Notfall-Paket – sie hätten sonst keine
                // Chance), dann Volltext, dann übrige Titel.
                list.extend(hits.iter().filter(|h| h.hit.exact).map(title_entry));
                list.extend(
                    hits.iter()
                        .filter(|h| !h.hit.exact && h.book.fulltext().is_none())
                        .map(title_entry),
                );
                for t in &text.hits {
                    let snippet = if t.snippet.is_empty() {
                        t.book.title.clone()
                    } else {
                        snippet::to_plain(&t.snippet)
                    };
                    list.push((t.title.clone(), snippet, t.url.clone()));
                }
                list.extend(hits.iter().filter(|h| !h.hit.exact).map(title_entry));
                let mut seen = std::collections::BTreeSet::new();
                list.retain(|(_, _, url)| seen.insert(url.clone()));
            }
        }
        list.truncate(limit);
        let list: Vec<serde_json::Value> = list
            .into_iter()
            .map(|(title, snippet, url)| {
                // `art` (Format 1): in der Wiki-Suche immer ein Artikel.
                serde_json::json!({
                    "title": kuerzen(&title, 200),
                    "snippet": kuerzen(&snippet, 300),
                    "url": url,
                    "art": "artikel",
                })
            })
            .collect();
        Reply::json(&serde_json::Value::Array(list))
    }

    fn random(&self, query: &str) -> Reply {
        let only = web::query_param(query, "archiv");
        let books: Vec<&Book> = self
            .lib
            .books
            .iter()
            .filter(|b| only.as_deref().is_none_or(|id| b.id == id))
            .collect();
        if books.is_empty() {
            return self.not_found();
        }
        let mut seed = random_seed();
        for _ in 0..books.len().max(1) * 2 {
            let book = books[(seed % books.len() as u64) as usize];
            seed = seed.rotate_left(17) ^ 0x9E37_79B9_7F4A_7C15;
            match book.archive.random_article(seed) {
                Ok(Some(d)) => return Reply::redirect(&self.reader_url(book, &d)),
                Ok(None) => continue,
                Err(e) => return self.server_error(&e),
            }
        }
        Reply::html(
            404,
            pages::message(
                self.loc(),
                &self.base,
                "not-found-title",
                &self.loc().tr("random-none"),
            ),
        )
    }
}

/// Mischt Treffer mehrerer Archive: erst alle genau passenden (Archive in
/// der gegebenen Reihenfolge), dann abwechselnd je ein Treffer je Archiv.
pub fn interleave<T>(groups: Vec<Vec<T>>, exact: impl Fn(&T) -> bool) -> Vec<T> {
    let mut first = Vec::new();
    let mut rest: Vec<std::collections::VecDeque<T>> = Vec::new();
    for g in groups {
        let (e, r): (Vec<T>, Vec<T>) = g.into_iter().partition(|t| exact(t));
        first.extend(e);
        rest.push(r.into());
    }
    loop {
        let mut any = false;
        for q in rest.iter_mut() {
            if let Some(t) = q.pop_front() {
                first.push(t);
                any = true;
            }
        }
        if !any {
            return first;
        }
    }
}

/// `"/"`, `""` → `""`; `"wiki/"` → `"/wiki"`. Nur sichere Zeichen.
pub fn normalize_base(base: &str) -> String {
    let parts: Vec<&str> = base.split('/').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return String::new();
    }
    format!("/{}", encode_path(&parts.join("/")))
}

fn static_file(content_type: &str, data: Vec<u8>) -> Reply {
    Reply::new(200, content_type, Body::Bytes(data)).header("Cache-Control", "max-age=86400")
}

/// Hat der Browser „Original-Darstellung“ gewählt (Cookie)?
fn wants_original(cookie: Option<&str>) -> bool {
    cookie.is_some_and(|c| {
        c.split(';')
            .any(|p| p.trim().strip_prefix(COOKIE_ORIGINAL) == Some("=1"))
    })
}

/// Hängt `tag` in eine HTML-Seite ein: vor `</head>` (also nach dem CSS des
/// Archivs), ohne `</head>` vor `<body`, sonst am Ende.
pub fn inject_stylesheet(html: &[u8], tag: &str) -> Vec<u8> {
    let find = |needle: &[u8]| {
        html.windows(needle.len())
            .position(|w| w.eq_ignore_ascii_case(needle))
    };
    let at = find(b"</head")
        .or_else(|| find(b"<body"))
        .unwrap_or(html.len());
    let mut out = Vec::with_capacity(html.len() + tag.len());
    out.extend_from_slice(&html[..at]);
    out.extend_from_slice(tag.as_bytes());
    out.extend_from_slice(&html[at..]);
    out
}

/// Das Stylesheet für Archivseiten: Farbvariablen aus dem Design, dann die Regeln.
/// Dunkel nur für Archive, die selbst ein dunkles Schema haben (siehe artikel.css).
pub fn artikel_css(t: &funkloch_core::theme::Theme) -> String {
    // Wikimedia-Archive (Codex-Variablen): so färben sich Infoboxen, Tabellen
    // und Links mit, ohne dass ihr Aufbau angefasst wird.
    const WIKIMEDIA: &str = "--background-color-base: var(--fl-bg); \
--background-color-neutral-subtle: var(--fl-surface); \
--background-color-neutral: var(--fl-bg); \
--background-color-interactive-subtle: var(--fl-surface); \
--color-base: var(--fl-text); --color-emphasized: var(--fl-text); \
--color-subtle: var(--fl-muted); \
--color-progressive: var(--fl-link); --color-progressive--hover: var(--fl-link); \
--color-progressive--active: var(--fl-link); \
--color-visited: var(--fl-visited); --color-visited--hover: var(--fl-visited); \
--border-color-base: var(--fl-line); --border-color-subtle: var(--fl-line); \
--border-color-muted: var(--fl-line);";
    let vars = |p: &funkloch_core::theme::Palette, (link, visited): (&str, &str)| {
        format!(
            "--fl-bg: {}; --fl-surface: {}; --fl-text: {}; --fl-muted: {}; --fl-line: {}; \
--fl-link: {link}; --fl-visited: {visited}; {WIKIMEDIA}",
            p.bg, p.surface, p.text, p.muted, p.line
        )
    };
    let dark = vars(&t.dark, LINK_COLORS[1]);
    // Zwei getrennte Regeln: Kennt ein Browser :has() nicht, fällt nur die zweite weg.
    format!(
        "/* Farben erzeugt aus design/theme.toml. */\n\
html:root {{ --fl-sans: \"Barlow\", {sans}; \
--fl-display: \"Barlow Condensed\", \"Arial Narrow\", {sans}; \
--fl-mono: \"JetBrains Mono\", {mono}; {light} }}\n\
@media (prefers-color-scheme: dark) {{\n\
  html:root.skin-theme-clientpref-os {{ color-scheme: dark; {dark} }}\n\
  html:root:has(meta[name=\"color-scheme\" i][content~=\"dark\" i]) {{ color-scheme: dark; {dark} }}\n\
}}\n{ARTIKEL_CSS}",
        sans = t.font.sans,
        mono = t.font.mono,
        light = vars(&t.light, LINK_COLORS[0]),
    )
}

/// Kopfzeilen für jede Antwort.
fn with_common_headers(r: Reply) -> Reply {
    r.header("X-Content-Type-Options", "nosniff")
        .header("Referrer-Policy", "no-referrer")
        .header("Cross-Origin-Resource-Policy", "same-origin")
}

/// Zufallszahl ohne zusätzliche Abhängigkeit (aus dem zufälligen Hash-Schlüssel der Standardbibliothek).
fn random_seed() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default(),
    );
    h.finish() | 1
}

/// Protokollzeile nach stderr (stdout gehört allein der `ready`-Zeile).
/// Schreibfehler werden ignoriert (z. B. wenn der Launcher schon weg ist).
pub fn log(msg: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "funkloch-wiki: {msg}");
}

// ----------------------------------------------------------------------
// Anbindung an tiny_http

/// Ein laufender Server.
pub struct Running {
    server: Arc<tiny_http::Server>,
    /// Tatsächliche Adresse (Port bei `--port 0` frei gewählt).
    pub addr: SocketAddr,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl Running {
    /// Adresse für die `ready`-Zeile. Bei `0.0.0.0` wird `127.0.0.1` genannt
    /// (der Launcher öffnet die Seite auf demselben Gerät).
    pub fn url(&self) -> String {
        let ip = match self.addr.ip() {
            IpAddr::V4(v4) if v4.is_unspecified() => "127.0.0.1".to_string(),
            IpAddr::V6(v6) if v6.is_unspecified() => "127.0.0.1".to_string(),
            IpAddr::V4(v4) => v4.to_string(),
            IpAddr::V6(v6) => format!("[{v6}]"),
        };
        format!("http://{ip}:{}/", self.addr.port())
    }

    /// Server anhalten und auf die Arbeits-Threads warten.
    pub fn stop(self) {
        for _ in &self.threads {
            self.server.unblock();
        }
        for t in self.threads {
            let _ = t.join();
        }
    }
}

/// Bindet den Server und startet `workers` Arbeits-Threads.
/// `make_app` bekommt den tatsächlichen Port (für die Host-Prüfung).
pub fn start(
    bind: IpAddr,
    port: u16,
    workers: usize,
    make_app: impl FnOnce(u16) -> App,
) -> Result<Running, String> {
    let server = tiny_http::Server::http(SocketAddr::new(bind, port)).map_err(|e| e.to_string())?;
    let addr = server
        .server_addr()
        .to_ip()
        .ok_or_else(|| "no IP address".to_string())?;
    let app = Arc::new(make_app(addr.port()));
    let server = Arc::new(server);
    let mut threads = Vec::new();
    for i in 0..workers.max(1) {
        let server = Arc::clone(&server);
        let app = Arc::clone(&app);
        let t = std::thread::Builder::new()
            .name(format!("http-{i}"))
            .spawn(move || {
                while let Ok(request) = server.recv() {
                    serve(&app, request);
                }
            })
            .map_err(|e| e.to_string())?;
        threads.push(t);
    }
    Ok(Running {
        server,
        addr,
        threads,
    })
}

fn serve(app: &App, request: tiny_http::Request) {
    let header = |name: &'static str| {
        request
            .headers()
            .iter()
            .find(|h| h.field.equiv(name))
            .map(|h| h.value.as_str().to_string())
    };
    let (host, range, inm, dest, cookie) = (
        header("Host"),
        header("Range"),
        header("If-None-Match"),
        header("Sec-Fetch-Dest"),
        header("Cookie"),
    );
    let method = request.method().as_str().to_string();
    let url = request.url().to_string();
    let reply = app.handle(&Req {
        method: &method,
        url: &url,
        host: host.as_deref(),
        range: range.as_deref(),
        if_none_match: inm.as_deref(),
        fetch_dest: dest.as_deref(),
        cookie: cookie.as_deref(),
    });
    let len = reply.body.len();
    let headers: Vec<tiny_http::Header> = reply
        .headers
        .iter()
        .filter_map(|(n, v)| tiny_http::Header::from_bytes(n.as_bytes(), v.as_bytes()).ok())
        .chain(tiny_http::Header::from_bytes(&b"Server"[..], &b"funkloch-wiki"[..]).ok())
        .collect();
    let response = tiny_http::Response::new(
        tiny_http::StatusCode(reply.status),
        headers,
        reply.body.into_reader(),
        Some(len as usize),
        None,
    )
    // Immer mit Content-Length antworten (nicht „chunked“), auch bei großen Medien.
    .with_chunked_threshold(usize::MAX);
    // Abgebrochene Verbindungen (z. B. Bild nicht mehr gebraucht) sind normal.
    let _ = request.respond(response);
}

/// Kurzbeschreibung für Protokolle.
pub fn describe(lib: &Library) -> String {
    let mut parts: Vec<String> = lib
        .books
        .iter()
        .map(|b| {
            let fulltext = match &b.fulltext {
                volltext::State::Ready(f) => format!(
                    "full text: {} documents, language {:?}, stemmer {:?}",
                    f.documents, f.language, f.stemmer
                ),
                volltext::State::Broken(e) => format!("full text index unusable: {e}"),
                other => format!("full text: {}", other.label()),
            };
            format!("{} ({}; {fulltext})", b.id, b.archive.path().display())
        })
        .collect();
    for f in &lib.failures {
        parts.push(format!("FAILED {}: {}", f.path.display(), f.error));
    }
    if parts.is_empty() {
        "no archives".into()
    } else {
        parts.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::interleave;

    #[test]
    fn interleave_puts_exact_first_then_alternates() {
        let small = vec![
            ("Herz-Lungen-Wiederbelebung", false),
            ("Herzinfarkt", false),
        ];
        let big = vec![
            ("Herz", true),
            ("Herzberg", false),
            ("Herzegowina", false),
            ("Herzog", false),
        ];
        let got: Vec<&str> = interleave(vec![small, big], |t| t.1)
            .into_iter()
            .map(|t| t.0)
            .collect();
        assert_eq!(
            got,
            [
                "Herz",
                "Herz-Lungen-Wiederbelebung",
                "Herzberg",
                "Herzinfarkt",
                "Herzegowina",
                "Herzog"
            ]
        );
        assert!(interleave(Vec::<Vec<u8>>::new(), |_| false).is_empty());
    }
}
