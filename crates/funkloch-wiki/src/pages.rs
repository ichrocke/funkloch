//! HTML der eigenen Seiten: Startseite, Trefferliste, Artikelrahmen, Fehler.
//!
//! Gestaltung nur über CSS-Variablen aus `design/theme.toml`
//! (`/_/theme.css`) und das kleine Stylesheet `assets/wiki.css`.
//! Kein Inline-CSS, kein Inline-Skript (strenge Content-Security-Policy).

use funkloch_core::i18n::{Arg, Localizer};

use crate::library::{Book, Library};
use crate::snippet::{self, Piece};
use crate::volltext::State as FulltextState;
use crate::web::{encode_path, encode_query, esc, number_text, size_text};
use crate::zim::SearchHit;

/// Version dieses Programms; auch für Adressen der eigenen Dateien (`?v=…`) und
/// den Fuß. Testbuilds setzen `FUNKLOCH_WIKI_VERSION_OVERRIDE`.
pub const VERSION: &str = funkloch_core::programm_version!("FUNKLOCH_WIKI_VERSION_OVERRIDE");

/// Rahmen jeder Seite. `base` ist das Pfadpräfix (`--base-path`, ohne
/// abschließenden Schrägstrich, leer = `/`); alle eigenen Adressen beginnen damit.
fn layout(
    loc: &Localizer,
    base: &str,
    title: &str,
    body_class: &str,
    query: &str,
    main: &str,
) -> String {
    let full_title = if title.is_empty() {
        loc.tr("wiki-name")
    } else {
        loc.tr_args("wiki-page-title", &[("title", Arg::from(title))])
    };
    let footer = if body_class == "viewer" {
        String::new()
    } else {
        format!(
            "<footer class=\"foot\"><p>{} · <a href=\"{}/lizenz\">{}</a></p></footer>",
            esc(&loc.tr_args("footer-local", &[("version", Arg::from(VERSION))])),
            esc(base),
            esc(&loc.tr("footer-license")),
        )
    };
    format!(
        "<!doctype html>\n<html lang=\"{lang}\" data-base=\"{b}\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
<meta name=\"color-scheme\" content=\"light dark\">\
<title>{title}</title>\
<link rel=\"stylesheet\" href=\"{b}/_/theme.css?v={v}\">\
<link rel=\"stylesheet\" href=\"{b}/_/wiki.css?v={v}\">\
<link rel=\"icon\" href=\"{b}/_/icon.svg?v={v}\" type=\"image/svg+xml\">\
<script src=\"{b}/_/wiki.js?v={v}\" defer></script>\
</head><body class=\"{class}\">{bar}{main}{footer}</body></html>\n",
        lang = esc(loc.lang()),
        title = esc(&full_title),
        v = VERSION,
        class = esc(body_class),
        bar = top_bar(loc, base, query),
        b = esc(base),
    )
}

/// Schmale Kopfleiste: Name · Suchfeld · Übersicht. Die Suche ist ein
/// normales Formular (funktioniert ohne JavaScript).
fn top_bar(loc: &Localizer, base: &str, query: &str) -> String {
    format!(
        "<header class=\"bar\"><div class=\"ticks\"></div><div class=\"bar-inner\">\
<a class=\"brand\" href=\"{b}/\" target=\"_top\">{BOOK_ICON}<span>{name}</span></a>\
<form class=\"search\" action=\"{b}/suche\" method=\"get\" role=\"search\" target=\"_top\">\
<span class=\"field\">{LENS_ICON}<input type=\"search\" name=\"q\" value=\"{q}\" placeholder=\"{ph}\" aria-label=\"{label}\" \
autocomplete=\"off\" enterkeyhint=\"search\">\
<ul id=\"vorschlaege\" class=\"suggest\" role=\"listbox\" aria-label=\"{sug}\" hidden></ul></span>\
<button type=\"submit\">{button}</button></form>\
<a class=\"back\" href=\"{b}/\" target=\"_top\" title=\"{back_hint}\">{back}</a>\
</div></header>",
        name = esc(&loc.tr("wiki-name")),
        q = esc(query),
        ph = esc(&loc.tr("search-placeholder")),
        label = esc(&loc.tr("search-label")),
        sug = esc(&loc.tr("search-suggestions")),
        button = esc(&loc.tr("search-button")),
        back = esc(&loc.tr("nav-overview")),
        back_hint = esc(&loc.tr("nav-overview-hint")),
        b = esc(base),
    )
}

/// Buchsymbol der Kopfleiste (Strichpfad, Farbe über CSS).
const BOOK_ICON: &str =
    "<svg class=\"icon brand-icon\" viewBox=\"0 0 24 24\" aria-hidden=\"true\">\
<path d=\"M5 4h11a3 3 0 0 1 3 3v13H8a3 3 0 0 1-3-3z M5 17a3 3 0 0 1 3-3h11\"/></svg>";
/// Lupe im Suchfeld.
const LENS_ICON: &str = "<svg class=\"icon lens\" viewBox=\"0 0 20 20\" aria-hidden=\"true\">\
<path d=\"M9 3a6 6 0 1 0 0 12 6 6 0 0 0 0-12z M13.5 13.5 17 17\"/></svg>";

/// Maßstabsbalken als Trenner (wie im Launcher).
const SCALE: &str = "<div class=\"scale\" aria-hidden=\"true\"><span></span><span></span><span></span><span></span></div>";

/// Sprachname aus dem ISO-Code.
fn language_name(loc: &Localizer, code: &str) -> String {
    let key = format!("lang-{code}");
    if loc.has(&key) {
        loc.tr(&key)
    } else {
        code.to_string()
    }
}

/// Lizenz und Namensnennung eines Archivs (Pflicht bei CC BY-SA).
pub fn license_parts(loc: &Localizer, book: &Book) -> (String, Option<String>) {
    let license = match &book.license {
        Some(l) => loc.tr_args("book-license", &[("license", Arg::from(l))]),
        None => loc.tr("book-license-unknown"),
    };
    let attribution = match (&book.wikimedia_project, &book.creator) {
        (Some(p), _) => {
            Some(loc.tr_args("book-attribution-wikimedia", &[("project", Arg::from(p))]))
        }
        (None, Some(c)) => Some(loc.tr_args("book-source", &[("source", Arg::from(c))])),
        (None, None) => None,
    };
    (license, attribution)
}

/// Startseite mit allen Archiven.
pub fn home(loc: &Localizer, base: &str, lib: &Library) -> String {
    let mut main = format!(
        "<main class=\"content\"><h1>{}</h1><p class=\"lead\">{}</p>{SCALE}",
        esc(&loc.tr("home-title")),
        esc(&loc.tr("home-intro"))
    );
    if lib.books.is_empty() {
        main.push_str(&format!(
            "<div class=\"notice\"><p><strong>{}</strong></p><p>{}</p></div>",
            esc(&loc.tr("home-empty")),
            esc(&loc.tr("home-empty-hint"))
        ));
    }
    main.push_str("<ul class=\"books\">");
    for b in &lib.books {
        let mut facts = Vec::new();
        if !b.languages.is_empty() {
            facts.push(
                b.languages
                    .iter()
                    .map(|c| language_name(loc, c))
                    .collect::<Vec<_>>()
                    .join(", "),
            );
        }
        if let Some(n) = b.articles {
            facts.push(loc.tr_args(
                "book-articles",
                &[("count", Arg::from(number_text(loc, n)))],
            ));
        }
        if let Some(d) = &b.date {
            facts.push(loc.tr_args("book-date", &[("date", Arg::from(d))]));
        }
        facts.push(size_text(loc, b.archive.file_size()));
        match &b.fulltext {
            FulltextState::Ready(_) => facts.push(loc.tr("book-fulltext")),
            FulltextState::Broken(_) => facts.push(loc.tr("book-fulltext-broken")),
            FulltextState::NoIndex | FulltextState::NotBuiltIn => {}
        }
        let (license, attribution) = license_parts(loc, b);
        let id = encode_path(&b.id);
        main.push_str(&format!(
            "<li class=\"book\"><h2><a href=\"{b}/lesen/{id}/\">{title}</a></h2>{desc}\
<p class=\"facts\">{facts}</p><p class=\"facts\">{license}{attr}</p>\
<p class=\"actions\"><a href=\"{b}/lesen/{id}/\">{open}</a> \
<a href=\"{b}/zufall?archiv={qid}\">{random}</a></p></li>",
            title = esc(&b.title),
            desc = b
                .description
                .as_deref()
                .map(|d| format!("<p>{}</p>", esc(d)))
                .unwrap_or_default(),
            facts = esc(&facts.join(" · ")),
            license = esc(&license),
            attr = attribution
                .map(|a| format!(" · {}", esc(&a)))
                .unwrap_or_default(),
            qid = encode_query(&b.id),
            open = esc(&loc.tr("book-open")),
            random = esc(&loc.tr("book-random")),
            b = esc(base),
        ));
    }
    main.push_str("</ul>");
    if !lib.failures.is_empty() {
        main.push_str(&format!(
            "<h2>{}</h2><ul class=\"failures\">",
            esc(&loc.tr("book-failed-title"))
        ));
        for f in &lib.failures {
            let file = f
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            main.push_str(&format!(
                "<li class=\"warn\">{}</li>",
                esc(&loc.tr_args(
                    "book-failed",
                    &[
                        ("file", Arg::from(file)),
                        ("reason", Arg::from(loc.tr(f.error.key()))),
                    ],
                ))
            ));
        }
        main.push_str("</ul>");
    }
    main.push_str("</main>");
    layout(loc, base, "", "page", "", &main)
}

/// Ein Treffer samt Archiv, für die Trefferliste.
pub struct Hit<'a> {
    /// Archiv.
    pub book: &'a Book,
    /// Treffer.
    pub hit: SearchHit,
    /// Adresse (`/lesen/…`).
    pub url: String,
}

/// Trefferliste.
pub fn results(
    loc: &Localizer,
    base: &str,
    query: &str,
    hits: &[Hit<'_>],
    more: bool,
    multi: bool,
    hint_key: &str,
) -> String {
    let mut main = String::from("<main class=\"content\">");
    if query.is_empty() {
        main.push_str(&format!(
            "<p class=\"lead\">{}</p>",
            esc(&loc.tr("search-empty-query"))
        ));
    } else {
        main.push_str(&format!(
            "<h1>{}</h1><p class=\"lead\">{}</p>",
            esc(&loc.tr_args("search-title", &[("query", Arg::from(query))])),
            esc(&loc.tr_args(
                if more {
                    "search-count-many"
                } else {
                    "search-count"
                },
                &[
                    ("count", Arg::from(hits.len())),
                    ("query", Arg::from(query))
                ]
            ))
        ));
        main.push_str("<ol class=\"hits\">");
        for h in hits {
            let mut meta = Vec::new();
            if let Some(t) = &h.hit.redirect_to {
                meta.push(loc.tr_args("search-redirect-short", &[("target", Arg::from(t))]));
            }
            if multi {
                meta.push(h.book.title.clone());
            }
            main.push_str(&format!(
                "<li><a href=\"{}\">{}</a>{}</li>",
                esc(&h.url),
                esc(&h.hit.title),
                if meta.is_empty() {
                    String::new()
                } else {
                    format!("<span class=\"meta\">{}</span>", esc(&meta.join(" · ")))
                }
            ));
        }
        main.push_str("</ol>");
        if more {
            main.push_str(&format!(
                "<p class=\"muted\">{}</p>",
                esc(&loc.tr("search-more"))
            ));
        }
        main.push_str(&format!(
            "<p class=\"muted\">{}</p>",
            esc(&loc.tr(hint_key))
        ));
    }
    main.push_str("</main>");
    layout(loc, base, query, "page", query, &main)
}

/// Volltext-Treffer je Seite.
pub const TEXT_PER_PAGE: usize = 20;

/// Ein Volltext-Treffer für die Trefferliste.
pub struct TextHitView<'a> {
    /// Archiv.
    pub book: &'a Book,
    /// Titel des Artikels.
    pub title: String,
    /// Adresse (`/lesen/…`).
    pub url: String,
    /// Auszug (leer, wenn keine Zeit mehr war oder der Text fehlt).
    pub snippet: Vec<Piece>,
}

/// Eine Seite Volltext-Treffer.
#[derive(Default)]
pub struct TextPage<'a> {
    /// Treffer dieser Seite.
    pub hits: Vec<TextHitView<'a>>,
    /// Geschätzte Gesamtzahl (alle Archive).
    pub estimate: u64,
    /// Kein Artikel enthält alle Wörter; Treffer mit einigen davon.
    pub partial: bool,
    /// Es gibt weitere Treffer.
    pub more: bool,
    /// Suchbegriffe laut Index (für die Hervorhebung).
    pub terms: Vec<String>,
    /// In mindestens einem Archiv schlug die Suche fehl.
    pub failed: bool,
}

/// Alles für die Trefferseite mit Volltext.
pub struct FulltextView<'a> {
    /// Eingabe.
    pub query: &'a str,
    /// Nur dieses Archiv (`archiv=`).
    pub only: Option<&'a str>,
    /// Titel-Treffer (nur auf Seite 1).
    pub titles: &'a [Hit<'a>],
    /// Es gibt mehr Titel-Treffer als gezeigt.
    pub more_titles: bool,
    /// Volltext-Treffer.
    pub text: &'a TextPage<'a>,
    /// Seite (ab 1).
    pub page: usize,
    /// Letzte erlaubte Seite erreicht.
    pub last_page: bool,
    /// Mehrere Archive geladen (Herkunft zeigen).
    pub multi: bool,
}

/// Adresse der Trefferseite mit weiteren Angaben.
fn search_url(base: &str, query: &str, only: Option<&str>, extra: &str) -> String {
    let mut url = format!("{base}/suche?q={}&liste=1", encode_query(query));
    if let Some(id) = only {
        url.push_str(&format!("&archiv={}", encode_query(id)));
    }
    url.push_str(extra);
    url
}

/// Trefferliste mit Volltext: oben „Artikel mit diesem Titel“, darunter
/// „Im Text gefunden“ mit Auszügen, unten Blättern. Ohne JavaScript nutzbar.
pub fn results_fulltext(loc: &Localizer, base: &str, v: &FulltextView<'_>) -> String {
    let q = v.query;
    let mut main = format!(
        "<main class=\"content\"><h1>{}</h1>",
        esc(&loc.tr_args("search-title", &[("query", Arg::from(q))]))
    );
    if v.page == 1 && !v.titles.is_empty() {
        main.push_str(&format!(
            "<h2 class=\"section\">{}</h2><ol class=\"hits\">",
            esc(&loc.tr("search-section-titles"))
        ));
        for h in v.titles {
            let mut meta = Vec::new();
            if let Some(t) = &h.hit.redirect_to {
                meta.push(loc.tr_args("search-redirect-short", &[("target", Arg::from(t))]));
            }
            if v.multi {
                meta.push(h.book.title.clone());
            }
            main.push_str(&format!(
                "<li><a href=\"{}\">{}</a>{}</li>",
                esc(&h.url),
                esc(&h.hit.title),
                meta_span(&meta)
            ));
        }
        main.push_str("</ol>");
        if v.more_titles {
            main.push_str(&format!(
                "<p class=\"more\"><a href=\"{}\">{}</a></p>",
                esc(&search_url(base, q, v.only, "&nur=titel")),
                esc(&loc.tr("search-all-titles"))
            ));
        }
    }
    main.push_str(&format!(
        "<h2 class=\"section\">{}</h2>",
        esc(&loc.tr("search-section-text"))
    ));
    let t = v.text;
    let count_line = if t.hits.is_empty() && v.page == 1 {
        loc.tr_args("search-text-none", &[("query", Arg::from(q))])
    } else if t.partial {
        loc.tr("search-text-partial")
    } else {
        loc.tr_args(
            "search-text-count",
            &[("count", Arg::from(number_text(loc, t.estimate)))],
        )
    };
    main.push_str(&format!("<p class=\"lead\">{}</p>", esc(&count_line)));
    if !t.hits.is_empty() {
        let first = (v.page - 1) * TEXT_PER_PAGE + 1;
        main.push_str(&format!("<ol class=\"hits text-hits\" start=\"{first}\">"));
        for h in &t.hits {
            let meta = if v.multi {
                vec![h.book.title.clone()]
            } else {
                Vec::new()
            };
            let snip = if h.snippet.is_empty() {
                String::new()
            } else {
                format!("<p class=\"snippet\">{}</p>", snippet::to_html(&h.snippet))
            };
            main.push_str(&format!(
                "<li><div class=\"hit-head\"><a href=\"{}\">{}</a>{}</div>{snip}</li>",
                esc(&h.url),
                esc(&h.title),
                meta_span(&meta)
            ));
        }
        main.push_str("</ol>");
    }
    if t.failed {
        main.push_str(&format!(
            "<p class=\"warn\">{}</p>",
            esc(&loc.tr("search-text-failed"))
        ));
    }
    let mut nav = Vec::new();
    if v.page > 1 {
        nav.push(format!(
            "<a href=\"{}\">{}</a>",
            esc(&search_url(
                base,
                q,
                v.only,
                &format!("&seite={}", v.page - 1)
            )),
            esc(&loc.tr("search-previous"))
        ));
    }
    if t.more && !v.last_page {
        nav.push(format!(
            "<a href=\"{}\" rel=\"next\">{}</a>",
            esc(&search_url(
                base,
                q,
                v.only,
                &format!("&seite={}", v.page + 1)
            )),
            esc(&loc.tr("search-next"))
        ));
    }
    if !nav.is_empty() {
        main.push_str(&format!(
            "<nav class=\"pager\" aria-label=\"{}\">{}</nav>",
            esc(&loc.tr("search-pages")),
            nav.join(" ")
        ));
    }
    main.push_str(&format!(
        "<p class=\"muted\">{}</p>",
        esc(&loc.tr("search-hint-fulltext"))
    ));
    main.push_str("</main>");
    layout(loc, base, q, "page", q, &main)
}

fn meta_span(meta: &[String]) -> String {
    if meta.is_empty() {
        String::new()
    } else {
        format!("<span class=\"meta\">{}</span>", esc(&meta.join(" · ")))
    }
}

/// Lizenz und Quellcode (GPL verlangt den Hinweis; ohne Adressen ins Internet
/// als Link – die Adresse steht als Text da).
pub fn license(loc: &Localizer, base: &str) -> String {
    // Ohne Xapian (Feature aus oder nicht baubar) gibt es keinen GPL-Anteil.
    let (lead, paras): (&str, &[&str]) = if crate::volltext::BUILT_IN {
        (
            "license-lead",
            &[
                "license-why",
                "license-own-code",
                "license-source",
                "license-others",
            ],
        )
    } else {
        ("license-lead-no-xapian", &["license-others"])
    };
    let mut main = format!(
        "<main class=\"content\"><h1>{}</h1><p class=\"lead\">{}</p>",
        esc(&loc.tr("license-title")),
        esc(&loc.tr(lead))
    );
    for key in paras {
        let text = loc.tr_args(
            key,
            &[
                ("version", Arg::from(VERSION)),
                ("xapian", Arg::from(XAPIAN_VERSION)),
                ("commit", Arg::from(SOURCE_COMMIT)),
            ],
        );
        main.push_str(&format!("<p>{}</p>", esc(&text)));
    }
    // Eingebettete Schriften (SIL OFL 1.1): Hinweis und Lizenztexte.
    main.push_str(&format!(
        "<p>{} <a href=\"{b}/_/schriften/OFL-Barlow.txt\">Barlow</a> · \
<a href=\"{b}/_/schriften/OFL-JetBrainsMono.txt\">JetBrains Mono</a></p>",
        esc(&loc.tr("license-fonts")),
        b = esc(base),
    ));
    main.push_str(&format!(
        "<p><a href=\"{}/_/LICENSE-GPL.txt\">{}</a></p></main>",
        esc(base),
        esc(&loc.tr("license-gpl-text"))
    ));
    layout(loc, base, &loc.tr("license-title"), "page", "", &main)
}

/// Stand des Quellcodes (Commit), aus dem dieses Programm gebaut ist. Die CI
/// setzt `GITHUB_SHA`; lokale Builds können `FUNKLOCH_QUELLSTAND` setzen.
pub const SOURCE_COMMIT: &str = match option_env!("FUNKLOCH_QUELLSTAND") {
    Some(c) => c,
    None => match option_env!("GITHUB_SHA") {
        Some(c) => c,
        None => "unbekannt (lokal gebaut)",
    },
};

/// Version des eingebauten Xapian (für die Lizenzseite).
#[cfg(feature = "volltext")]
const XAPIAN_VERSION: &str = funkloch_xapian::XAPIAN_VERSION;
/// Version des eingebauten Xapian (für die Lizenzseite).
#[cfg(not(feature = "volltext"))]
const XAPIAN_VERSION: &str = "-";

/// Artikelansicht: Kopfleiste, Artikel im Rahmen (iframe), Lizenzzeile.
///
/// Der Rahmen trennt das CSS der Archive sauber von der eigenen Oberfläche.
/// `sandbox` ohne `allow-scripts`: Skripte der Archive laufen nicht.
///
/// `(original, toggle)`: zeigt der Rahmen die Original-Darstellung des Archivs,
/// und die Adresse zum Umschalten (Link in der Lizenzzeile).
pub fn viewer(
    loc: &Localizer,
    base: &str,
    book: &Book,
    title: &str,
    content_url: &str,
    (original, toggle): (bool, &str),
) -> String {
    let (license, attribution) = license_parts(loc, book);
    let line = match attribution {
        Some(a) => format!("{a} · {license}"),
        None => license,
    };
    let main = format!(
        "<iframe class=\"article\" src=\"{src}\" title=\"{ftitle}\" \
sandbox=\"allow-same-origin allow-popups allow-popups-to-escape-sandbox allow-top-navigation-by-user-activation allow-downloads\"></iframe>\
<footer class=\"license-bar\"><span>{line}</span> <span class=\"book-name\">· {book}</span>\
<a class=\"darstellung\" href=\"{toggle}\" title=\"{ttitle}\">{tlabel}</a></footer>",
        src = esc(content_url),
        toggle = esc(toggle),
        tlabel = esc(&loc.tr(if original {
            "viewer-style-adapted"
        } else {
            "viewer-style-original"
        })),
        ttitle = esc(&loc.tr(if original {
            "viewer-style-adapted-title"
        } else {
            "viewer-style-original-title"
        })),
        ftitle = esc(&loc.tr("viewer-frame-title")),
        line = esc(&line),
        book = esc(&book.title),
    );
    layout(loc, base, title, "viewer", "", &main)
}

/// Einfache Hinweisseite (Fehler).
pub fn message(loc: &Localizer, base: &str, title_key: &str, text: &str) -> String {
    let main = format!(
        "<main class=\"content\"><h1>{}</h1><p class=\"lead\">{}</p><p><a class=\"button primary\" href=\"{}/\" target=\"_top\">{}</a></p></main>",
        esc(&loc.tr(title_key)),
        esc(text),
        esc(base),
        esc(&loc.tr("back-home"))
    );
    layout(loc, base, &loc.tr(title_key), "page", "", &main)
}
