//! Die eigenen Seiten der Freigabe (ohne Skripte, Texte aus
//! `i18n/freigabe.<sprache>.ftl`).

use funkloch_core::i18n::{Arg, Localizer};

use crate::args::Dienst;

/// Eingebettete Sprachdateien: (Sprachkürzel, Inhalt).
pub const SPRACHEN: &[(&str, &str)] = &[("de", include_str!("../../../i18n/freigabe.de.ftl"))];

/// Eigenes Stylesheet (Theme-Variablen werden davor gesetzt).
pub const CSS: &str = include_str!("../assets/freigabe.css");

/// Symbol (dasselbe wie im Launcher und im Wiki).
pub const SYMBOL: &[u8] = include_bytes!("../../../packaging/icon/funkloch.svg");

/// Eingebettete Schriften (SIL OFL 1.1) und ihre Lizenztexte: (Dateiname, Typ, Inhalt).
/// Ausgeliefert unter `/_freigabe/schriften/<Dateiname>` (ohne Anmeldung, wie das Stylesheet).
pub const SCHRIFTEN: &[(&str, &str, &[u8])] = &[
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

/// Content-Security-Policy der eigenen Seiten: keine Skripte, nichts von außen.
pub const CSP: &str = "default-src 'none'; style-src 'self'; font-src 'self'; img-src 'self'; \
form-action 'self'; base-uri 'none'; frame-ancestors 'none'";

/// Lädt die Sprache (fehlt sie: Deutsch, mit Warnung).
pub fn texte(lang: &str) -> (Localizer, Option<String>) {
    let (code, ftl, warnung) = match SPRACHEN.iter().find(|(l, _)| *l == lang) {
        Some((l, f)) => (*l, *f, None),
        None => (
            SPRACHEN[0].0,
            SPRACHEN[0].1,
            Some(format!(
                "Sprache „{lang}“ gibt es noch nicht, nehme „{}“",
                SPRACHEN[0].0
            )),
        ),
    };
    let loc = Localizer::new(code, ftl).expect("Sprachdatei ist gültig (siehe Tests)");
    (loc, warnung)
}

/// Maskiert Text für HTML.
pub fn html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Symbol der Kopfleiste (Strichpfad, Farbe über CSS).
const LOGO: &str = "<svg class=\"icon logo\" viewBox=\"0 0 24 24\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M3 10a13 13 0 0 1 18 0 M6.5 13.5a8 8 0 0 1 11 0 M12 18h.01\"/></svg>";

/// Symbol des Dateiordners.
const DATEIEN_SYMBOL: &str = "<svg class=\"icon dsym\" viewBox=\"0 0 24 24\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M3 6h6l2 2h10v11H3z\"/></svg>";

/// Symbol eines Dienstes, am Pfad erkannt; sonst ein neutrales Kästchen.
fn dienst_symbol(pfad: &str) -> &'static str {
    match pfad {
        "wiki" => "<svg class=\"icon dsym\" viewBox=\"0 0 24 24\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M5 4h11a3 3 0 0 1 3 3v13H8a3 3 0 0 1-3-3z M5 17a3 3 0 0 1 3-3h11\"/></svg>",
        "karte" => "<svg class=\"icon dsym\" viewBox=\"0 0 24 24\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M9 4 3 6v14l6-2 6 2 6-2V4l-6 2-6-2z M9 4v14 M15 6v14\"/></svg>",
        "notizen" => "<svg class=\"icon dsym\" viewBox=\"0 0 24 24\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M6 3h9l4 4v14H6z M15 3v4h4 M9 12h7 M9 16h7\"/></svg>",
        "brett" => "<svg class=\"icon dsym\" viewBox=\"0 0 24 24\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M4 6h16v14H4z M12 3v5 M8 12h8 M8 16h5\"/></svg>",
        "vorsorge" => "<svg class=\"icon dsym\" viewBox=\"0 0 24 24\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M3 9h18v11H3z M3 9l3-5h12l3 5 M10 13h4\"/></svg>",
        "ki" => "<svg class=\"icon dsym\" viewBox=\"0 0 24 24\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M4 5h16v11H10l-6 4z M8 9h8 M8 12h5\"/></svg>",
        "uebersetzer" => "<svg class=\"icon dsym\" viewBox=\"0 0 24 24\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M3 5h9 M7.5 3v2 M5 5c1 4 4 7 7 8 M10 5c-1 4-4 7-6 8 M12 21l4.5-10 4.5 10 M13.5 18h6\"/></svg>",
        "sprache" => "<svg class=\"icon dsym\" viewBox=\"0 0 24 24\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M9 3.5a3 3 0 0 1 6 0v7a3 3 0 0 1-6 0z M6 11a6 6 0 0 0 12 0 M12 17v3.5 M9 20.5h6 M3.5 8a5 5 0 0 0 0 6 M20.5 8a5 5 0 0 1 0 6\"/></svg>",
        _ => "<svg class=\"icon dsym\" viewBox=\"0 0 24 24\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M5 5h14v14H5z\"/></svg>",
    }
}

/// Rahmen jeder Seite. `abmelden`: Knopf zum Abmelden zeigen.
pub fn seite(t: &Localizer, titel: &str, inhalt: &str, abmelden: bool) -> String {
    let marke = t.tr("freigabe-marke");
    let knopf = if abmelden {
        format!(
            "<form method=\"post\" action=\"/_freigabe/abmelden\"><button class=\"knopf klein\" type=\"submit\">{}</button></form>",
            html(&t.tr("abmelden"))
        )
    } else {
        String::new()
    };
    let haupt = t.tr("freigabe-titel");
    let titel = if titel == haupt {
        html(&haupt)
    } else {
        format!("{} – {}", html(titel), html(&haupt))
    };
    format!(
        "<!doctype html>\n<html lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<meta name=\"color-scheme\" content=\"light dark\">\n<title>{titel}</title>\n\
<link rel=\"icon\" type=\"image/svg+xml\" href=\"/_freigabe/symbol.svg\">\n\
<link rel=\"stylesheet\" href=\"/_freigabe/stil.css\">\n</head>\n<body>\n\
<header class=\"kopf\"><a class=\"marke\" href=\"/\">{LOGO}<span>{marke}</span></a>{knopf}</header>\n\
<main class=\"text\">\n{inhalt}\n</main>\n</body>\n</html>\n",
        lang = html(t.lang()),
        marke = html(&marke),
    )
}

/// Daten für die Startseite.
pub struct Start<'a> {
    /// Freigegebene Module.
    pub dienste: &'a [Dienst],
    /// Gibt es einen Dateiordner?
    pub dateien: bool,
    /// Name dieses Rechners.
    pub rechner: Option<&'a str>,
    /// Adressen im Heimnetz.
    pub adressen: &'a [String],
    /// Adresse mit Namen (mDNS), falls angemeldet.
    pub name_url: Option<&'a str>,
    /// Abmelden-Knopf zeigen.
    pub abmelden: bool,
    /// Es ist kein Zugangscode gesetzt (schreibende Module sind dann nur lesbar).
    pub ohne_code: bool,
}

/// Startseite „Funkloch im Netz“.
pub fn start(t: &Localizer, s: &Start<'_>) -> String {
    let mut inhalt = format!(
        "<h1>{}</h1>\n<p>{}</p>\n",
        html(&t.tr("freigabe-titel")),
        html(&t.tr("start-intro"))
    );
    if s.dienste.is_empty() && !s.dateien {
        inhalt.push_str(&format!(
            "<p class=\"warnung\"><strong>{}</strong><br>{}</p>\n",
            html(&t.tr("start-leer")),
            html(&t.tr("start-leer-hinweis"))
        ));
    } else {
        inhalt.push_str("<ul class=\"dienste\">\n");
        for d in s.dienste {
            let neben = if d.schreibt && s.ohne_code {
                format!(
                    "<span class=\"neben\">{}</span>",
                    html(&t.tr("start-nur-lesen"))
                )
            } else {
                String::new()
            };
            inhalt.push_str(&format!(
                "<li><a href=\"/{p}/\">{sym}<span class=\"info\"><span class=\"name\">{n}</span>{neben}</span><span class=\"pfad\">/{p}/</span></a></li>\n",
                sym = dienst_symbol(&d.pfad),
                p = html(&d.pfad),
                n = html(&d.name)
            ));
        }
        if s.dateien {
            inhalt.push_str(&format!(
                "<li><a href=\"/dateien/\">{DATEIEN_SYMBOL}<span class=\"info\"><span class=\"name\">{}</span><span class=\"neben\">{}</span></span></a></li>\n",
                html(&t.tr("start-dateien")),
                html(&t.tr("start-dateien-hinweis"))
            ));
        }
        inhalt.push_str("</ul>\n");
    }
    inhalt.push_str(&format!(
        "<section>\n<h2>{}</h2>\n<p>{}</p>\n",
        html(&t.tr("start-geraet-titel")),
        html(&match s.rechner {
            Some(n) => t.tr_args("start-geraet", &[("name", Arg::from(n))]),
            None => t.tr("start-geraet-ohne-name"),
        })
    ));
    if let Some(n) = s.name_url {
        inhalt.push_str(&format!(
            "<p>{}</p>\n<ul class=\"adressen\"><li>{}</li></ul>\n",
            html(&t.tr("start-adressen")),
            html(n)
        ));
    }
    if !s.adressen.is_empty() {
        let kopf = if s.name_url.is_some() {
            "start-adressen-ip"
        } else {
            "start-adressen"
        };
        inhalt.push_str(&format!(
            "<p>{}</p>\n<ul class=\"adressen\">",
            html(&t.tr(kopf))
        ));
        for a in s.adressen {
            inhalt.push_str(&format!("<li>{}</li>", html(a)));
        }
        inhalt.push_str("</ul>\n");
    }
    inhalt.push_str(&format!(
        "<p class=\"neben\">{}</p>\n</section>\n\
<p class=\"neben schriften\">{} <a href=\"/_freigabe/schriften/OFL-Barlow.txt\">Barlow</a> · \
<a href=\"/_freigabe/schriften/OFL-JetBrainsMono.txt\">JetBrains Mono</a></p>",
        html(&t.tr("start-hinweis-netz")),
        html(&t.tr("start-schriften"))
    ));
    seite(t, &t.tr("freigabe-titel"), &inhalt, s.abmelden)
}

/// Fehlerseite mit Titel, Text und Link zur Übersicht.
pub fn fehler(t: &Localizer, titel: &str, text: &str, abmelden: bool) -> String {
    let inhalt = format!(
        "<h1>{}</h1>\n<p>{}</p>\n<p><a href=\"/\">{}</a></p>",
        html(titel),
        html(text),
        html(&t.tr("zur-uebersicht"))
    );
    seite(t, titel, &inhalt, abmelden)
}

/// Anmeldeseite. `weiter`: Adresse, zu der es danach geht.
pub fn anmelden(t: &Localizer, weiter: &str, meldung: Option<&str>) -> String {
    let meldung = meldung
        .map(|m| format!("<p class=\"warnung\" role=\"alert\">{}</p>\n", html(m)))
        .unwrap_or_default();
    let inhalt = format!(
        "<h1>{titel}</h1>\n<p>{text}</p>\n{meldung}\
<form class=\"anmelden\" method=\"post\" action=\"/_freigabe/anmelden\">\
<label for=\"code\">{feld}</label>\
<input id=\"code\" name=\"code\" type=\"password\" autocomplete=\"current-password\" autocapitalize=\"off\" autocorrect=\"off\" spellcheck=\"false\" required autofocus>\
<input type=\"hidden\" name=\"weiter\" value=\"{weiter}\">\
<button class=\"knopf haupt\" type=\"submit\">{knopf}</button></form>",
        titel = html(&t.tr("anmelden-titel")),
        text = html(&t.tr("anmelden-text")),
        feld = html(&t.tr("anmelden-feld")),
        knopf = html(&t.tr("anmelden-knopf")),
        weiter = html(weiter),
    );
    seite(t, &t.tr("anmelden-titel"), &inhalt, false)
}

/// Größe verständlich („1,5 MB“, Dezimal-Einheiten).
pub fn groesse(t: &Localizer, bytes: u64) -> String {
    const EINHEITEN: [&str; 5] = ["size-bytes", "size-kb", "size-mb", "size-gb", "size-tb"];
    if bytes < 1000 {
        return t.tr_args("size-bytes", &[("value", Arg::Str(bytes.to_string()))]);
    }
    let mut wert = bytes as f64;
    let mut i = 0;
    while wert >= 1000.0 && i < EINHEITEN.len() - 1 {
        wert /= 1000.0;
        i += 1;
    }
    let zahl = if wert < 10.0 {
        format!("{wert:.1}").replace('.', ",")
    } else {
        format!("{wert:.0}")
    };
    t.tr_args(EINHEITEN[i], &[("value", Arg::Str(zahl))])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::IpAddr;

    #[test]
    fn texts_complete() {
        let (t, warn) = texte("de");
        assert!(warn.is_none());
        assert_eq!(t.tr("freigabe-titel"), "Funkloch im Netz");
        // Jeder im Code benutzte Schlüssel existiert.
        let quellen = [include_str!("seiten.rs"), include_str!("server.rs")];
        let praefixe = [
            "freigabe-",
            "start-",
            "anmelden-",
            "dateien-",
            "fehler-",
            "size-",
        ];
        for src in quellen {
            for teil in src.split(['"', '\'', '(', ')', ' ', '[', ']', ',']) {
                if praefixe
                    .iter()
                    .any(|p| teil.starts_with(p) && teil.len() > p.len())
                    && teil.chars().all(|c| c.is_ascii_lowercase() || c == '-')
                    && !teil.ends_with('-')
                {
                    assert!(t.has(teil), "Schlüssel fehlt in freigabe.de.ftl: {teil}");
                }
            }
        }
        let (t, warn) = texte("xx");
        assert_eq!(t.lang(), "de");
        assert!(warn.is_some());
    }

    #[test]
    fn start_page() {
        let (t, _) = texte("de");
        let dienste = [Dienst {
            pfad: "wiki".into(),
            name: "Wiki <b>".into(),
            ziel: IpAddr::from([127, 0, 0, 1]),
            port: 1,
            host: "127.0.0.1:1".into(),
            schreibt: false,
        }];
        let adressen = ["http://192.168.1.2:8080/".to_string()];
        let s = start(
            &t,
            &Start {
                dienste: &dienste,
                dateien: true,
                rechner: Some("Küche"),
                adressen: &adressen,
                name_url: Some("http://funkloch.local:8080/"),
                abmelden: true,
                ohne_code: false,
            },
        );
        assert!(s.contains("href=\"/wiki/\""));
        assert!(s.contains("Wiki &lt;b&gt;"));
        assert!(s.contains("href=\"/dateien/\""));
        assert!(s.contains("„Küche“"));
        assert!(s.contains("http://192.168.1.2:8080/"));
        assert!(s.contains("http://funkloch.local:8080/"));
        assert!(s.contains(&t.tr("start-adressen-ip")));
        assert!(s.contains("/_freigabe/abmelden"));
        assert!(!s.contains("<script"));
        let leer = start(
            &t,
            &Start {
                dienste: &[],
                dateien: false,
                rechner: None,
                adressen: &[],
                name_url: None,
                abmelden: false,
                ohne_code: false,
            },
        );
        assert!(leer.contains(&t.tr("start-leer")));
        assert!(!leer.contains("abmelden"));
    }

    #[test]
    fn sizes_and_escaping() {
        let (t, _) = texte("de");
        assert_eq!(groesse(&t, 999), "999 Byte");
        assert_eq!(groesse(&t, 1500), "1,5 KB");
        assert_eq!(groesse(&t, 25_000_000), "25 MB");
        assert_eq!(
            html("<a href=\"x\">&'"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
        );
        assert!(anmelden(&t, "/x\"y", None).contains("value=\"/x&quot;y\""));
    }

    #[test]
    fn dienste_haben_eigene_symbole() {
        let quadrat = dienst_symbol("unbekannt");
        for pfad in [
            "wiki",
            "karte",
            "notizen",
            "brett",
            "vorsorge",
            "ki",
            "uebersetzer",
            "sprache",
        ] {
            assert_ne!(dienst_symbol(pfad), quadrat, "{pfad}");
        }
        assert!(dienst_symbol("uebersetzer").contains("M12 21l4.5-10 4.5 10"));
    }
}
