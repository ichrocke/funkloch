//! HTML der Seiten. Gestaltung nur über CSS-Variablen aus `design/theme.toml`
//! (`/static/theme.css`) und `web/vorsorge.css`. Kein Inline-CSS, kein
//! Inline-Skript (strenge Content-Security-Policy). Alles funktioniert mit
//! normalen Links und Formularen; `web/vorsorge.js` ergänzt nur Komfort.

use funkloch_core::i18n::Arg;

use crate::ablage::{Liste, ListenEintrag};
use crate::datum::Datum;
use crate::listen::{Checkliste, Teil, MAX_TEXT};
use crate::texte::{html, kodieren, Texts};
use crate::vorlagen::Vorlage;

/// Version für Adressen eigener Dateien (`?v=…`) und den Fuß.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Was jede Seite braucht.
pub struct Ctx<'a> {
    /// Texte.
    pub t: &'a Texts,
    /// Pfadpräfix ohne abschließenden Schrägstrich (`""` oder z. B. `/vorsorge`).
    pub basis: &'a str,
    /// Sitzungs-Token für Formulare (CSRF-Schutz).
    pub token: &'a str,
    /// Alle schreibenden Wege gesperrt?
    pub nur_lesen: bool,
    /// Heutiges Datum (für „Stand“ und die Haltbarkeit).
    pub heute: Datum,
}

impl Ctx<'_> {
    /// Adresse innerhalb des Moduls (mit Präfix).
    pub fn url(&self, pfad: &str) -> String {
        format!("{}{pfad}", self.basis)
    }

    /// Adresse einer Checkliste (`/liste/<id>` + Zusatz).
    pub fn liste_url(&self, id: &str, zusatz: &str) -> String {
        self.url(&format!("/liste/{}{zusatz}", kodieren(id)))
    }

    pub(crate) fn tr(&self, k: &str) -> String {
        html(&self.t.tr(k))
    }

    pub(crate) fn tr_args(&self, k: &str, args: &[(&str, Arg)]) -> String {
        html(&self.t.tr_args(k, args))
    }

    /// Verstecktes Feld mit dem Token.
    pub(crate) fn token_feld(&self) -> String {
        format!(
            "<input type=\"hidden\" name=\"token\" value=\"{}\">",
            html(self.token)
        )
    }

    /// Zeile „Stand: TT.MM.JJJJ“ (wichtig auf Papier).
    pub(crate) fn stand_zeile(&self) -> String {
        self.tr_args("vorsorge-stand", &[("datum", Arg::from(self.heute.text()))])
    }
}

/// Die Bereiche.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Bereich {
    /// Startseite.
    Start,
    /// Checklisten.
    Checklisten,
    /// Vorräte.
    Vorrat,
    /// Wasser-Rechner.
    Wasser,
    /// Energie-Rechner.
    Energie,
    /// Funk: Buchstabieren, Morsezeichen, Frequenzen.
    Funk,
    /// Garten: Aussaat- und Erntekalender.
    Garten,
}

/// (Bereich, Pfad, Schlüssel-Stamm, Symbolpfad)
const BEREICHE: &[(Bereich, &str, &str, &str)] = &[
    (
        Bereich::Checklisten,
        "/checklisten",
        "checklisten",
        "M5 4h14v17H5z M9 2.5h6v3H9z M8.5 12.5l2.5 2.5 4.5-5",
    ),
    (
        Bereich::Vorrat,
        "/vorrat",
        "vorrat",
        "M4 8l8-4 8 4v10l-8 4-8-4z M4 8l8 4 8-4 M12 12v10",
    ),
    (
        Bereich::Wasser,
        "/wasser",
        "wasser",
        "M12 3c3.5 4.5 6 7.6 6 11a6 6 0 0 1-12 0c0-3.4 2.5-6.5 6-11z",
    ),
    (
        Bereich::Energie,
        "/energie",
        "energie",
        "M13 2L5 13.5h6l-1 8.5 8-11.5h-6z",
    ),
    (
        Bereich::Funk,
        "/funk",
        "funk",
        "M12 11.2v10 M8 21.5h8 M8.2 7.2a5.4 5.4 0 0 0 0 7.6 M15.8 7.2a5.4 5.4 0 0 1 0 7.6 M5.2 4.2a9.6 9.6 0 0 0 0 13.6 M18.8 4.2a9.6 9.6 0 0 1 0 13.6",
    ),
    (
        Bereich::Garten,
        "/garten",
        "garten",
        "M12 21.5v-10 M12 13c0-4.5 3-7.5 8-7.5 0 5-3 8-8 7.5 M12 15.5c0-3.4-2.2-5.5-6.5-5.5 0 4 2.2 6 6.5 5.5",
    ),
];

fn symbol(pfad: &str, klasse: &str) -> String {
    format!("<svg class=\"icon {klasse}\" viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"{pfad}\"/></svg>")
}

/// Zeichen der Kopfleiste (Schild mit Haken).
const BRAND_ICON: &str =
    "M12 2.5l8 3v6c0 5-3.4 8.6-8 10-4.6-1.4-8-5-8-10v-6z M8.5 12l2.5 2.5 4.5-5";

/// Rahmen jeder Seite.
pub fn rahmen(c: &Ctx<'_>, titel: &str, aktiv: Bereich, haupt: &str) -> String {
    let voll = if titel.is_empty() {
        c.t.tr("vorsorge-name")
    } else {
        c.t.tr_args("vorsorge-seitentitel", &[("titel", Arg::from(titel))])
    };
    let mut nav = String::new();
    for (b, pfad, stamm, _) in BEREICHE {
        nav.push_str(&format!(
            "<a href=\"{}\"{}>{}</a>",
            html(&c.url(pfad)),
            if *b == aktiv {
                " aria-current=\"page\""
            } else {
                ""
            },
            c.tr(&format!("vorsorge-nav-{stamm}")),
        ));
    }
    let nur_lesen = if c.nur_lesen {
        format!(
            "<p class=\"hinweis kein-druck\">{}</p>",
            c.tr("vorsorge-nur-lesen")
        )
    } else {
        String::new()
    };
    format!(
        "<!doctype html>\n<html lang=\"{lang}\" data-base=\"{b}\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
<meta name=\"color-scheme\" content=\"light dark\">\
<meta name=\"referrer\" content=\"same-origin\">\
<title>{titel}</title>\
<link rel=\"stylesheet\" href=\"{b}/static/theme.css?v={v}\">\
<link rel=\"stylesheet\" href=\"{b}/static/vorsorge.css?v={v}\">\
<link rel=\"icon\" href=\"{b}/favicon.svg?v={v}\" type=\"image/svg+xml\">\
<script src=\"{b}/static/vorsorge.js?v={v}\" defer></script>\
</head><body>\
<header class=\"bar\"><div class=\"bar-inner\">\
<a class=\"brand\" href=\"{start}\">{icon}<span>{name}</span></a>\
<nav class=\"nav\" aria-label=\"{navlabel}\">{nav}</nav></div></header>\
<main class=\"content\">{nur_lesen}{haupt}</main>\
<footer class=\"foot\"><p>{fuss}</p><p class=\"kein-druck\">{schriften} <a href=\"{b}/static/schriften/OFL-Barlow.txt\">Barlow</a> · <a href=\"{b}/static/schriften/OFL-JetBrainsMono.txt\">JetBrains Mono</a></p></footer>\
</body></html>\n",
        lang = html(c.t.lang()),
        b = html(c.basis),
        titel = html(&voll),
        v = VERSION,
        start = html(&c.url("/")),
        icon = symbol(BRAND_ICON, "brand-icon"),
        name = c.tr("vorsorge-name"),
        navlabel = c.tr("vorsorge-nav-label"),
        fuss = c.tr_args("vorsorge-fuss", &[("version", Arg::from(VERSION))]),
        schriften = c.tr("vorsorge-schriften"),
    )
}

/// Fehlerseite.
pub fn fehler(c: &Ctx<'_>, text: &str) -> String {
    let haupt = format!(
        "<h1>{}</h1><div class=\"hinweis warn\"><p>{}</p></div><p><a href=\"{}\">{}</a></p>",
        c.tr("vorsorge-fehler-titel"),
        html(text),
        html(&c.url("/")),
        c.tr("vorsorge-zur-startseite"),
    );
    rahmen(c, &c.t.tr("vorsorge-fehler-titel"), Bereich::Start, &haupt)
}

/// Kasten mit einer Meldung (`warn` = Fehler/Warnung).
pub(crate) fn meldung(text: &str, warn: bool) -> String {
    format!(
        "<div class=\"hinweis{}\" role=\"status\"><p>{}</p></div>",
        if warn { " warn" } else { "" },
        html(text)
    )
}

/// Knopf „Drucken“ (erscheint nur mit Skript) samt Hinweis für ohne.
pub(crate) fn drucken(c: &Ctx<'_>) -> String {
    format!(
        "<button type=\"button\" data-drucken hidden>{}</button><span class=\"neben ohne-js\">{}</span>",
        c.tr("vorsorge-drucken"),
        c.tr("vorsorge-drucken-ohne-js"),
    )
}

// ---------------------------------------------------------------------------
// Startseite

/// Startseite mit den vier Bereichen.
pub fn start(c: &Ctx<'_>, ordner: Option<&str>) -> String {
    let mut karten = String::new();
    for (_, pfad, stamm, icon) in BEREICHE {
        let kopf = format!(
            "{}<h2>{}</h2>",
            symbol(icon, "karten-icon"),
            c.tr(&format!("vorsorge-bereich-{stamm}"))
        );
        let text = c.tr(&format!("vorsorge-bereich-{stamm}-text"));
        karten.push_str(&format!(
            "<li><a class=\"karte\" href=\"{}\">{kopf}<p>{text}</p></a></li>",
            html(&c.url(pfad))
        ));
    }
    let ordner = ordner.map_or_else(String::new, |o| {
        format!(
            "<p class=\"neben\">{} <span class=\"wert\">{}</span></p>",
            c.tr("vorsorge-ordner"),
            html(o)
        )
    });
    let haupt = format!(
        "<h1>{}</h1><p class=\"einleitung\">{}</p><ul class=\"karten\">{karten}</ul>\
<div class=\"unten\"><p class=\"neben\">{}</p>{ordner}</div>",
        c.tr("vorsorge-start-titel"),
        c.tr("vorsorge-start-text"),
        c.tr("vorsorge-start-daten"),
    );
    rahmen(c, "", Bereich::Start, &haupt)
}

// ---------------------------------------------------------------------------
// Checklisten

/// Übersicht: eigene Listen und Vorlagen.
pub fn checklisten(
    c: &Ctx<'_>,
    eigene: &[ListenEintrag],
    vorlagen: &[Vorlage],
    hinweis: Option<&str>,
) -> String {
    let mut h = format!("<h1>{}</h1>", c.tr("vorsorge-checklisten-titel"));
    if let Some(m) = hinweis {
        h.push_str(&meldung(m, false));
    }
    h.push_str(&format!("<h2>{}</h2>", c.tr("vorsorge-eigene-listen")));
    if eigene.is_empty() {
        h.push_str(&format!(
            "<p class=\"nichts\">{}</p>",
            c.tr("vorsorge-keine-listen")
        ));
    } else {
        h.push_str("<ul class=\"zeilen\">");
        for e in eigene {
            let stand = match e.stand {
                Some((erledigt, gesamt)) => format!(
                    "<span class=\"wert\">{}</span>",
                    c.tr_args(
                        "vorsorge-stand-kurz",
                        &[
                            ("erledigt", Arg::from(erledigt)),
                            ("gesamt", Arg::from(gesamt))
                        ]
                    )
                ),
                None => format!(
                    "<span class=\"wert warn\">{}</span>",
                    c.tr("vorsorge-nicht-lesbar-kurz")
                ),
            };
            h.push_str(&format!(
                "<li><a href=\"{}\">{}</a>{stand}</li>",
                html(&c.liste_url(&e.id, "")),
                html(&e.titel)
            ));
        }
        h.push_str("</ul>");
    }
    if !c.nur_lesen {
        h.push_str(&format!(
            "<form class=\"zeile-formular\" method=\"post\" action=\"{}\">{}\
<label for=\"neu-titel\">{}</label>\
<span class=\"felder\"><input type=\"text\" id=\"neu-titel\" name=\"titel\" maxlength=\"{MAX_TEXT}\" required>\
<button type=\"submit\">{}</button></span></form>",
            html(&c.url("/checklisten/neu")),
            c.token_feld(),
            c.tr("vorsorge-leere-liste"),
            c.tr("vorsorge-anlegen"),
        ));
    }
    h.push_str(&format!(
        "<h2>{}</h2><p class=\"neben\">{}</p><ul class=\"zeilen\">",
        c.tr("vorsorge-vorlagen"),
        c.tr("vorsorge-vorlagen-text"),
    ));
    for v in vorlagen {
        h.push_str(&format!(
            "<li><a href=\"{}\">{}</a>{}<span class=\"wert\">{}</span></li>",
            html(&c.url(&format!("/vorlage/{}", v.kennung))),
            html(&v.titel),
            if v.entwurf {
                format!(" {}", entwurf(c))
            } else {
                String::new()
            },
            c.tr_args(
                "vorsorge-punkte-anzahl",
                &[("anzahl", Arg::from(v.liste.punkte().len()))]
            ),
        ));
    }
    h.push_str("</ul>");
    rahmen(
        c,
        &c.t.tr("vorsorge-checklisten-titel"),
        Bereich::Checklisten,
        &h,
    )
}

/// Marke „Entwurf“ (Text in einem Rahmen, nicht nur Farbe).
pub(crate) fn entwurf(c: &Ctx<'_>) -> String {
    format!("<span class=\"marke\">{}</span>", c.tr("vorsorge-entwurf"))
}

fn zurueck(c: &Ctx<'_>) -> String {
    format!(
        "<p class=\"zurueck kein-druck\"><a href=\"{}\">← {}</a></p>",
        html(&c.url("/checklisten")),
        c.tr("vorsorge-alle-checklisten")
    )
}

/// Punkte einer Liste als HTML. `formular`: mit Kästchen zum Abhaken (Name
/// `p`) und Knöpfen zum Entfernen; sonst sind die Kästchen gesperrt.
fn punkte_html(c: &Ctx<'_>, liste: &Checkliste, formular: bool) -> String {
    let mut h = String::new();
    let mut offen = false;
    let zu = |h: &mut String, offen: &mut bool| {
        if *offen {
            h.push_str("</ul>");
            *offen = false;
        }
    };
    for teil in liste.teile() {
        match teil {
            Teil::Punkt(nr, p) => {
                if !offen {
                    h.push_str("<ul class=\"punkte\">");
                    offen = true;
                }
                let entfernen = if formular {
                    format!(
                        "<button type=\"submit\" class=\"link entfernen kein-druck\" name=\"entfernen\" value=\"{nr}\" aria-label=\"{}\">{}</button>",
                        c.tr_args("vorsorge-entfernen-label", &[("punkt", Arg::from(p.text))]),
                        c.tr("vorsorge-entfernen"),
                    )
                } else {
                    String::new()
                };
                h.push_str(&format!(
                    "<li class=\"punkt{}\"><label><input type=\"checkbox\" name=\"p\" value=\"{nr}\"{}{}><span>{}</span></label>{entfernen}</li>",
                    if p.erledigt { " erledigt" } else { "" },
                    if p.erledigt { " checked" } else { "" },
                    if formular { "" } else { " disabled" },
                    html(p.text),
                ));
            }
            Teil::Ueberschrift(u) => {
                zu(&mut h, &mut offen);
                h.push_str(&format!("<h2>{}</h2>", html(u)));
            }
            Teil::Text(t) => {
                zu(&mut h, &mut offen);
                h.push_str(&format!("<p class=\"anmerkung\">{}</p>", html(t)));
            }
        }
    }
    zu(&mut h, &mut offen);
    h
}

/// Eine Vorlage ansehen, drucken, als eigene Liste übernehmen.
pub fn vorlage(c: &Ctx<'_>, v: &Vorlage) -> String {
    let mut h = zurueck(c);
    let (marke, hinweis) = if v.entwurf {
        (
            format!("{} ", entwurf(c)),
            format!(
                "<div class=\"hinweis\"><p>{}</p></div>",
                c.tr("vorsorge-vorlage-hinweis")
            ),
        )
    } else {
        (
            String::new(),
            format!(
                "<div class=\"hinweis\"><p>{}</p></div>",
                c.tr("vorsorge-vorlage-geprueft")
            ),
        )
    };
    h.push_str(&format!(
        "<h1>{}</h1><p class=\"stand\">{marke}{} · {}</p>{hinweis}",
        html(&v.titel),
        c.tr("vorsorge-vorlage"),
        c.stand_zeile(),
    ));
    h.push_str(&punkte_html(c, &v.liste, false));
    if !v.entwurf {
        h.push_str(&format!(
            "<p class=\"quelle neben\">{}</p>",
            c.tr("vorsorge-vorlage-quellen")
        ));
    }
    h.push_str("<div class=\"unten kein-druck\">");
    if !c.nur_lesen {
        h.push_str(&format!(
            "<form class=\"zeile-formular\" method=\"post\" action=\"{}\">{}\
<input type=\"hidden\" name=\"vorlage\" value=\"{}\">\
<label for=\"neu-titel\">{}</label>\
<span class=\"felder\"><input type=\"text\" id=\"neu-titel\" name=\"titel\" value=\"{}\" maxlength=\"{MAX_TEXT}\" required>\
<button type=\"submit\" class=\"primary\">{}</button></span></form>",
            html(&c.url("/checklisten/neu")),
            c.token_feld(),
            v.kennung,
            c.tr("vorsorge-aus-vorlage"),
            html(&v.titel),
            c.tr("vorsorge-anlegen"),
        ));
    }
    h.push_str(&format!("<p class=\"knoepfe\">{}</p></div>", drucken(c)));
    rahmen(c, &v.titel, Bereich::Checklisten, &h)
}

/// Eine eigene Liste: abhaken, ergänzen, zurücksetzen, drucken, löschen.
pub fn liste(c: &Ctx<'_>, l: &Liste, hinweis: Option<(&str, bool)>) -> String {
    let (erledigt, gesamt) = l.liste.stand();
    let mut h = zurueck(c);
    h.push_str(&format!(
        "<h1>{}</h1><p class=\"stand\"><span class=\"wert\">{}</span> · {}</p>",
        html(&l.titel),
        c.tr_args(
            "vorsorge-stand-lang",
            &[
                ("erledigt", Arg::from(erledigt)),
                ("gesamt", Arg::from(gesamt))
            ]
        ),
        c.stand_zeile(),
    ));
    if let Some((m, warn)) = hinweis {
        h.push_str(&meldung(m, warn));
    }
    let fassung = format!(
        "<input type=\"hidden\" name=\"fassung\" value=\"{}\">",
        html(&l.fassung)
    );
    if gesamt == 0 {
        h.push_str(&format!(
            "<p class=\"nichts\">{}</p>",
            c.tr("vorsorge-keine-punkte")
        ));
    }
    if c.nur_lesen {
        h.push_str(&punkte_html(c, &l.liste, false));
    } else {
        h.push_str(&format!(
            "<form class=\"haken\" method=\"post\" action=\"{}\">{}{fassung}{}\
<p class=\"knoepfe kein-druck ohne-js\"><button type=\"submit\" class=\"primary\">{}</button></p></form>",
            html(&c.liste_url(&l.id, "/speichern")),
            c.token_feld(),
            punkte_html(c, &l.liste, true),
            c.tr("vorsorge-haken-speichern"),
        ));
        h.push_str(&format!(
            "<form class=\"zeile-formular kein-druck\" method=\"post\" action=\"{}\">{}{fassung}\
<label for=\"punkt-neu\">{}</label>\
<span class=\"felder\"><input type=\"text\" id=\"punkt-neu\" name=\"text\" maxlength=\"{MAX_TEXT}\" required>\
<button type=\"submit\">{}</button></span></form>",
            html(&c.liste_url(&l.id, "/ergaenzen")),
            c.token_feld(),
            c.tr("vorsorge-punkt-neu"),
            c.tr("vorsorge-ergaenzen"),
        ));
    }
    h.push_str(&format!(
        "<div class=\"unten kein-druck\"><div class=\"knoepfe\">{}",
        drucken(c)
    ));
    if !c.nur_lesen {
        h.push_str(&format!(
            "<form class=\"inline\" method=\"post\" action=\"{}\">{}{fassung}<button type=\"submit\">{}</button></form>\
<a class=\"button warn-knopf\" href=\"{}\">{}</a>",
            html(&c.liste_url(&l.id, "/zuruecksetzen")),
            c.token_feld(),
            c.tr("vorsorge-zuruecksetzen"),
            html(&c.liste_url(&l.id, "/loeschen")),
            c.tr("vorsorge-liste-loeschen"),
        ));
    }
    h.push_str(&format!(
        "</div><p class=\"neben\">{} <span class=\"wert\">listen/{}</span></p></div>",
        c.tr("vorsorge-datei"),
        html(&l.id)
    ));
    rahmen(c, &l.titel, Bereich::Checklisten, &h)
}

/// Eine Liste, die sich nicht lesen lässt: sagen, was los ist, nichts anfassen.
pub fn liste_unlesbar(c: &Ctx<'_>, id: &str, grund: &str) -> String {
    let mut h = zurueck(c);
    h.push_str(&format!(
        "<h1>{}</h1><div class=\"hinweis warn\"><p>{}</p><p>{}</p></div>\
<p class=\"neben\">{} <span class=\"wert\">listen/{}</span></p>",
        html(crate::ablage::stamm(id)),
        html(grund),
        c.tr("vorsorge-nicht-lesbar-text"),
        c.tr("vorsorge-datei"),
        html(id),
    ));
    rahmen(c, crate::ablage::stamm(id), Bereich::Checklisten, &h)
}

/// Rückfrage vor dem Löschen einer Liste.
pub fn liste_loeschen_frage(c: &Ctx<'_>, id: &str, titel: &str) -> String {
    let h = format!(
        "<h1>{}</h1><p>{}</p><p class=\"neben\">{}</p>\
<form method=\"post\" action=\"{}\">{}<p class=\"knoepfe\">\
<button type=\"submit\" class=\"warn-knopf\">{}</button><a class=\"button\" href=\"{}\">{}</a></p></form>",
        c.tr("vorsorge-liste-loeschen"),
        c.tr_args("vorsorge-loeschen-frage", &[("titel", Arg::from(titel))]),
        c.tr("vorsorge-loeschen-papierkorb"),
        html(&c.liste_url(id, "/loeschen")),
        c.token_feld(),
        c.tr("vorsorge-loeschen-ja"),
        html(&c.liste_url(id, "")),
        c.tr("vorsorge-abbrechen"),
    );
    rahmen(c, titel, Bereich::Checklisten, &h)
}

// ---------------------------------------------------------------------------
// Gemeinsame Bausteine: nicht lesbare Dateien und Rückfragen

/// Kasten für eine Datei, die sich nicht lesen lässt: ein deutscher Satz (was
/// passiert ist, dass nichts verändert wurde), was man tun kann, und der
/// Grund des Einlesens nur klein darunter als „Technische Angabe“.
pub(crate) fn datei_unlesbar(c: &Ctx<'_>, datei: Option<&str>, grund: &str) -> String {
    let satz = match datei {
        Some(d) => c.tr_args("vorsorge-datei-unlesbar", &[("datei", Arg::from(d))]),
        None => c.tr("vorsorge-datei-unlesbar-allgemein"),
    };
    format!(
        "<div class=\"hinweis warn\"><p>{satz}</p><p>{}</p>\
<p class=\"technik\">{}</p><pre class=\"grund technik\">{}</pre></div>",
        c.tr("vorsorge-datei-unlesbar-hilfe"),
        c.tr("vorsorge-technische-angabe"),
        html(grund),
    )
}

/// Fehlerseite mit technischer Angabe (klein unter dem deutschen Satz).
pub fn fehler_unlesbar(c: &Ctx<'_>, grund: &str) -> String {
    let haupt = format!(
        "<h1>{}</h1>{}<p><a href=\"{}\">{}</a></p>",
        c.tr("vorsorge-fehler-titel"),
        datei_unlesbar(c, None, grund),
        html(&c.url("/")),
        c.tr("vorsorge-zur-startseite"),
    );
    rahmen(c, &c.t.tr("vorsorge-fehler-titel"), Bereich::Start, &haupt)
}

/// Rückfrage „Wirklich entfernen?“ ohne JavaScript: eine Seite mit Bestätigen
/// (schreibt per `POST`) und Abbrechen (Link zurück).
pub struct Rueckfrage<'a> {
    /// Bereich der Seite (für die Kopfleiste).
    pub bereich: Bereich,
    /// Überschrift.
    pub titel: &'a str,
    /// Die Frage.
    pub frage: &'a str,
    /// Kleiner Hinweis darunter.
    pub hinweis: &'a str,
    /// Adresse für `POST`.
    pub aktion: &'a str,
    /// Weitere versteckte Felder (fertiges HTML, z. B. `fassung`).
    pub felder: &'a str,
    /// Beschriftung des Bestätigen-Knopfs.
    pub ja: &'a str,
    /// Adresse für „Abbrechen“.
    pub zurueck: &'a str,
}

/// Seite „Wirklich entfernen?“ für Listenpunkt, Vorratseintrag und Gerät.
pub fn rueckfrage(c: &Ctx<'_>, r: &Rueckfrage<'_>) -> String {
    let h = format!(
        "<h1>{}</h1><p>{}</p><p class=\"neben\">{}</p>\
<form method=\"post\" action=\"{}\">{}{}<p class=\"knoepfe\">\
<button type=\"submit\" class=\"warn-knopf\">{}</button><a class=\"button\" href=\"{}\">{}</a></p></form>",
        html(r.titel),
        html(r.frage),
        html(r.hinweis),
        html(r.aktion),
        c.token_feld(),
        r.felder,
        html(r.ja),
        html(r.zurueck),
        c.tr("vorsorge-abbrechen"),
    );
    rahmen(c, r.titel, r.bereich, &h)
}

/// Verstecktes Feld `fassung`.
pub(crate) fn fassung_feld(fassung: &str) -> String {
    format!(
        "<input type=\"hidden\" name=\"fassung\" value=\"{}\">",
        html(fassung)
    )
}
