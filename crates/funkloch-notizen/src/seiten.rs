//! HTML der Seiten. Gestaltung nur über CSS-Variablen aus `design/theme.toml`
//! (`/static/theme.css`) und `web/notizen.css`. Kein Inline-CSS, kein
//! Inline-Skript (strenge Content-Security-Policy). Alles funktioniert mit
//! normalen Links und Formularen; `web/notizen.js` ergänzt nur Komfort.

use std::time::{SystemTime, UNIX_EPOCH};

use funkloch_core::i18n::Arg;

use crate::markdown;
use crate::speicher::{Eintrag, Notiz, MAX_TITEL};
use crate::suche::Treffer;
use crate::texte::{html, kodieren, Texts};

/// Version für Adressen eigener Dateien (`?v=…`) und den Fuß.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Was jede Seite braucht.
pub struct Ctx<'a> {
    /// Texte.
    pub t: &'a Texts,
    /// Pfadpräfix ohne abschließenden Schrägstrich (`""` oder z. B. `/notizen`).
    pub basis: &'a str,
    /// Sitzungs-Token für Formulare (CSRF-Schutz).
    pub token: &'a str,
    /// Alle schreibenden Wege gesperrt?
    pub nur_lesen: bool,
}

impl Ctx<'_> {
    /// Adresse innerhalb des Moduls (mit Präfix).
    pub fn url(&self, pfad: &str) -> String {
        format!("{}{pfad}", self.basis)
    }

    /// Adresse einer Notiz (`/notiz/<id>` + Zusatz).
    pub fn notiz_url(&self, id: &str, zusatz: &str) -> String {
        self.url(&format!("/notiz/{}{zusatz}", kodieren(id)))
    }

    fn tr(&self, k: &str) -> String {
        html(&self.t.tr(k))
    }

    fn tr_args(&self, k: &str, args: &[(&str, Arg)]) -> String {
        html(&self.t.tr_args(k, args))
    }

    /// Verstecktes Feld mit dem Token.
    fn token_feld(&self) -> String {
        format!(
            "<input type=\"hidden\" name=\"token\" value=\"{}\">",
            html(self.token)
        )
    }

    /// Ein Formular mit nur einem Knopf (POST).
    fn knopf_formular(&self, aktion: &str, text: &str, klasse: &str) -> String {
        format!(
            "<form class=\"inline\" method=\"post\" action=\"{}\">{}<button type=\"submit\" class=\"{klasse}\">{}</button></form>",
            html(aktion),
            self.token_feld(),
            text
        )
    }
}

/// Art der Seite (für Kopfleiste und Skript).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Art {
    /// Liste mit Suchfeld.
    Liste,
    /// Alles andere.
    Sonst,
    /// Bearbeiten (Skript: Autospeichern).
    Bearbeiten,
}

/// Rahmen jeder Seite.
pub fn rahmen(c: &Ctx<'_>, titel: &str, art: Art, suche: &str, haupt: &str) -> String {
    let voll = if titel.is_empty() {
        c.t.tr("notizen-name")
    } else {
        c.t.tr_args("notizen-seitentitel", &[("titel", Arg::from(titel))])
    };
    let suchfeld = if art == Art::Liste {
        format!(
            "<form class=\"search\" action=\"{aktion}\" method=\"get\" role=\"search\">\
<span class=\"field\">{LENS_ICON}<input type=\"search\" name=\"q\" value=\"{q}\" placeholder=\"{ph}\" aria-label=\"{label}\" autocomplete=\"off\" enterkeyhint=\"search\"></span>\
<button type=\"submit\">{knopf}</button></form>",
            aktion = html(&c.url("/")),
            q = html(suche),
            ph = c.tr("notizen-suche-platzhalter"),
            label = c.tr("notizen-suche-label"),
            knopf = c.tr("notizen-suche-knopf"),
            LENS_ICON = LENS_ICON,
        )
    } else {
        "<span class=\"spacer\"></span>".to_string()
    };
    let neu = if c.nur_lesen {
        String::new()
    } else {
        format!(
            "<a class=\"button primary\" href=\"{}\">{}</a>",
            html(&c.url("/neu")),
            c.tr("notizen-neu")
        )
    };
    let klasse = match art {
        Art::Liste => "liste",
        Art::Sonst => "seite",
        Art::Bearbeiten => "bearbeiten",
    };
    format!(
        "<!doctype html>\n<html lang=\"{lang}\" data-base=\"{b}\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
<meta name=\"color-scheme\" content=\"light dark\">\
<meta name=\"referrer\" content=\"same-origin\">\
<title>{titel}</title>\
<link rel=\"stylesheet\" href=\"{b}/static/theme.css?v={v}\">\
<link rel=\"stylesheet\" href=\"{b}/static/notizen.css?v={v}\">\
<link rel=\"icon\" href=\"{b}/favicon.svg?v={v}\" type=\"image/svg+xml\">\
<script src=\"{b}/static/notizen.js?v={v}\" defer></script>\
</head><body class=\"{klasse}\">\
<header class=\"bar\"><div class=\"ticks\"></div><div class=\"bar-inner\">\
<a class=\"brand\" href=\"{start}\">{BRAND_ICON}<span>{name}</span></a>{suchfeld}{neu}</div></header>\
<main class=\"content\">{haupt}</main>\
<footer class=\"foot\"><p>{fuss}</p><p>{schriften} <a href=\"{b}/static/schriften/OFL-Barlow.txt\">Barlow</a> · <a href=\"{b}/static/schriften/OFL-JetBrainsMono.txt\">JetBrains Mono</a></p></footer>\
<script type=\"application/json\" id=\"texte\">{js}</script>\
</body></html>\n",
        lang = html(c.t.lang()),
        b = html(c.basis),
        titel = html(&voll),
        v = VERSION,
        start = html(&c.url("/")),
        name = c.tr("notizen-name"),
        fuss = c.tr_args("notizen-fuss", &[("version", Arg::from(VERSION))]),
        js = c.t.js_json(),
        schriften = c.tr("notizen-schriften"),
        BRAND_ICON = BRAND_ICON,
    )
}

/// Notizsymbol der Kopfleiste (Strichpfad, Farbe über CSS).
const BRAND_ICON: &str =
    "<svg class=\"icon brand-icon\" viewBox=\"0 0 24 24\" aria-hidden=\"true\">\
<path d=\"M6 3h9l4 4v14H6z M15 3v4h4 M9 12h7 M9 16h7\"/></svg>";
/// Lupe im Suchfeld.
const LENS_ICON: &str = "<svg class=\"icon lens\" viewBox=\"0 0 20 20\" aria-hidden=\"true\">\
<path d=\"M9 3a6 6 0 1 0 0 12 6 6 0 0 0 0-12z M13.5 13.5 17 17\"/></svg>";

/// Zeitpunkt als (ISO-8601 in UTC, lesbarer Text in UTC). Das Skript zeigt
/// die Zeit in der Ortszeit des Browsers an.
pub fn zeit(t: SystemTime) -> (String, String) {
    let s = t
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let tage = i64::try_from(s / 86_400).unwrap_or(0);
    let rest = s % 86_400;
    let (j, m, d) = datum_aus_tagen(tage);
    let (h, min) = (rest / 3600, rest % 3600 / 60);
    (
        format!("{j:04}-{m:02}-{d:02}T{h:02}:{min:02}:{:02}Z", rest % 60),
        format!("{d:02}.{m:02}.{j:04} {h:02}:{min:02}"),
    )
}

/// Kalenderdatum aus Tagen seit 1970-01-01 (Algorithmus von H. Hinnant).
fn datum_aus_tagen(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let j = yoe + era * 400 + i64::from(m <= 2);
    (
        j,
        u32::try_from(m).unwrap_or(1),
        u32::try_from(d).unwrap_or(1),
    )
}

fn zeit_html(c: &Ctx<'_>, t: Option<SystemTime>) -> String {
    let Some(t) = t else {
        return String::new();
    };
    let (iso, text) = zeit(t);
    format!(
        "<time datetime=\"{iso}\">{}</time>",
        c.tr_args("notizen-zeit-utc", &[("zeit", Arg::from(text))])
    )
}

/// Kurzer Hinweis oben auf der Seite (nach einer Aktion).
pub enum Hinweis {
    /// In den Papierkorb gelegt (Kennung im Papierkorb, Titel).
    Geloescht(String, String),
    /// Zurückgeholt.
    Wiederhergestellt(String),
    /// Papierkorb geleert.
    Geleert,
    /// Gespeichert.
    Gespeichert,
}

fn hinweis_html(c: &Ctx<'_>, h: Option<&Hinweis>) -> String {
    let Some(h) = h else { return String::new() };
    let inhalt = match h {
        Hinweis::Geloescht(korb_id, titel) => {
            let mut s = c.tr_args("notizen-geloescht", &[("titel", Arg::from(titel))]);
            if !c.nur_lesen {
                s.push(' ');
                s.push_str(&c.knopf_formular(
                    &c.url(&format!(
                        "/papierkorb/{}/wiederherstellen",
                        kodieren(korb_id)
                    )),
                    &c.tr("notizen-rueckgaengig"),
                    "link",
                ));
            }
            s
        }
        Hinweis::Wiederhergestellt(titel) => {
            c.tr_args("notizen-wiederhergestellt", &[("titel", Arg::from(titel))])
        }
        Hinweis::Geleert => c.tr("notizen-geleert"),
        Hinweis::Gespeichert => c.tr("notizen-gespeichert"),
    };
    format!("<div class=\"hinweis\" role=\"status\">{inhalt}</div>")
}

/// Eine Zeile der Liste. `ausschnitt = None`: von der Suche ausgeblendet.
fn zeile(c: &Ctx<'_>, e: &Eintrag, ausschnitt: Option<&str>, href: &str) -> String {
    format!(
        "<li data-url=\"{url}\"{versteckt}><a href=\"{url}\">{titel}</a>{zeit}<span class=\"ausschnitt\">{aus}</span></li>",
        url = html(href),
        versteckt = if ausschnitt.is_none() { " hidden" } else { "" },
        titel = html(&e.titel),
        zeit = zeit_html(c, e.geaendert),
        aus = html(ausschnitt.unwrap_or("")),
    )
}

/// Startseite: alle Notizen; bei einer Suche sind die übrigen Zeilen
/// ausgeblendet (`hidden`, wirkt auch ohne Skript – das Skript filtert dann
/// beim Tippen weiter, ohne die Seite neu zu laden).
pub fn liste(
    c: &Ctx<'_>,
    alle: &[Eintrag],
    treffer: Option<&[Treffer]>,
    suche: &str,
    korb: usize,
    ordner: Option<&str>,
    hinweis: Option<&Hinweis>,
) -> String {
    let mut h = hinweis_html(c, hinweis);
    if c.nur_lesen {
        h.push_str(&format!(
            "<p class=\"hinweis\">{}</p>",
            c.tr("notizen-nur-lesen-hinweis")
        ));
    }
    let kopf = match treffer {
        None => c.tr_args("notizen-anzahl", &[("anzahl", Arg::from(alle.len()))]),
        Some(tr) => c.tr_args(
            "notizen-treffer",
            &[
                ("anzahl", Arg::from(tr.len())),
                ("suche", Arg::from(suche.trim())),
            ],
        ),
    };
    h.push_str(&format!(
        "<div class=\"kopfzeile\"><h1>{}</h1><span class=\"anzahl\" id=\"anzahl\" data-gesamt=\"{}\" data-alle=\"{}\">{kopf}</span></div>",
        c.tr("notizen-liste-titel"),
        alle.len(),
        html(&c.t.tr_args("notizen-anzahl", &[("anzahl", Arg::from(alle.len()))])),
    ));
    if treffer.is_some() {
        h.push_str(&format!(
            "<p class=\"neben zuruecksetzen\"><a href=\"{}\">{}</a></p>",
            html(&c.url("/")),
            c.tr("notizen-suche-zuruecksetzen")
        ));
    }
    if alle.is_empty() {
        h.push_str(&format!(
            "<div class=\"leer\"><p><strong>{}</strong></p><p>{}</p></div>",
            c.tr("notizen-leer"),
            if c.nur_lesen {
                c.tr("notizen-leer-nur-lesen")
            } else {
                c.tr("notizen-leer-hinweis")
            }
        ));
    } else {
        h.push_str("<ul class=\"notizen\" id=\"notizen\">");
        for e in alle {
            let aus = match treffer {
                None => Some(""),
                Some(tr) => tr
                    .iter()
                    .find(|t| t.eintrag.id == e.id)
                    .map(|t| t.ausschnitt.as_str()),
            };
            h.push_str(&zeile(c, e, aus, &c.notiz_url(&e.id, "")));
        }
        h.push_str("</ul>");
        h.push_str(&format!(
            "<p class=\"nichts\" id=\"nichts\"{}>{}</p>",
            if treffer.is_some_and(<[Treffer]>::is_empty) {
                ""
            } else {
                " hidden"
            },
            c.tr("notizen-nichts-gefunden")
        ));
    }
    h.push_str("<div class=\"unten\">");
    h.push_str(&format!(
        "<p><a href=\"{}\">{}</a></p>",
        html(&c.url("/papierkorb")),
        c.tr_args("notizen-papierkorb-link", &[("anzahl", Arg::from(korb))])
    ));
    if let Some(o) = ordner {
        h.push_str(&format!(
            "<p class=\"neben\">{} <code class=\"wert\">{}</code><br>{}</p>",
            c.tr("notizen-ordner"),
            html(o),
            c.tr("notizen-ordner-hinweis")
        ));
    }
    h.push_str("</div>");
    rahmen(c, "", Art::Liste, suche, &h)
}

/// Eine Notiz lesen.
pub fn ansicht(c: &Ctx<'_>, n: &Notiz, hinweis: Option<&Hinweis>) -> String {
    let mut h = hinweis_html(c, hinweis);
    h.push_str(&format!(
        "<p class=\"zurueck\"><a href=\"{}\">{}</a></p><h1>{}</h1>",
        html(&c.url("/")),
        c.tr("notizen-zurueck"),
        html(&n.titel)
    ));
    h.push_str("<div class=\"aktionen\">");
    if let Some(t) = n.geaendert {
        h.push_str(&format!(
            "<span class=\"neben\">{} {}</span>",
            c.tr("notizen-geaendert"),
            zeit_html(c, Some(t))
        ));
    }
    if !c.nur_lesen && n.utf8 {
        h.push_str(&format!(
            "<a class=\"button primary\" href=\"{}\">{}</a>",
            html(&c.notiz_url(&n.id, "/bearbeiten")),
            c.tr("notizen-bearbeiten")
        ));
        h.push_str(&format!(
            "<a href=\"{}\">{}</a>",
            html(&c.notiz_url(&n.id, "/umbenennen")),
            c.tr("notizen-umbenennen")
        ));
    }
    h.push_str(&format!(
        "<a href=\"{}\" download>{}</a>",
        html(&c.notiz_url(&n.id, "/datei")),
        c.tr("notizen-herunterladen")
    ));
    if !c.nur_lesen {
        h.push_str(&format!(
            "<a class=\"warn\" href=\"{}\">{}</a>",
            html(&c.notiz_url(&n.id, "/loeschen")),
            c.tr("notizen-loeschen")
        ));
    }
    h.push_str("</div>");
    if !n.utf8 {
        h.push_str(&format!(
            "<p class=\"hinweis warn\">{}</p>",
            c.tr("notizen-kein-utf8")
        ));
    }
    h.push_str(&text_html(c, &n.text));
    h.push_str(&format!(
        "<p class=\"neben datei\">{} <code class=\"wert\">{}</code></p>",
        c.tr("notizen-datei"),
        html(&n.id)
    ));
    rahmen(c, &n.titel, Art::Sonst, "", &h)
}

/// Dargestellter Text einer Notiz.
fn text_html(c: &Ctx<'_>, text: &str) -> String {
    if text.trim().is_empty() {
        return format!("<p class=\"neben\">{}</p>", c.tr("notizen-leerer-text"));
    }
    let basis = c.basis.to_string();
    let link = move |ziel: &str| -> Option<String> {
        // Nur Verweise auf andere Notizen werden zu Links.
        let ziel = ziel.strip_prefix("./").unwrap_or(ziel);
        let ziel = crate::texte::dekodieren(ziel, false)?;
        crate::speicher::gueltige_id(&ziel).then(|| format!("{basis}/notiz/{}", kodieren(&ziel)))
    };
    format!(
        "<article class=\"notiz-text\">{}</article>",
        markdown::rendern(text, &link)
    )
}

/// Felder für Titel und Text.
fn felder(c: &Ctx<'_>, titel: &str, text: &str, autofokus_text: bool) -> String {
    format!(
        "<label for=\"titel\">{tl}</label>\
<input id=\"titel\" name=\"titel\" type=\"text\" value=\"{titel}\" maxlength=\"{max}\" required{af_titel}>\
<label for=\"text\">{xl}</label>\
<textarea id=\"text\" name=\"text\" rows=\"18\" spellcheck=\"true\"{af_text}>{text}</textarea>\
<p class=\"neben hilfe\">{hilfe}</p>",
        tl = c.tr("notizen-titel-label"),
        xl = c.tr("notizen-text-label"),
        titel = html(titel),
        // Ein führender Zeilenumbruch im <textarea> würde verschluckt.
        text = if text.starts_with('\n') {
            format!("\n{}", html(text))
        } else {
            html(text)
        },
        max = MAX_TITEL,
        hilfe = c.tr("notizen-text-hilfe"),
        af_titel = if autofokus_text { "" } else { " autofocus" },
        af_text = if autofokus_text { " autofocus" } else { "" },
    )
}

/// Auswahl der Vorlagen: einfache Links (`/neu?vorlage=…`), ohne Skript nutzbar.
fn vorlagen_auswahl(c: &Ctx<'_>) -> String {
    let mut h = format!(
        "<section class=\"vorlagen\" aria-labelledby=\"vorlagen-titel\"><h2 id=\"vorlagen-titel\">{}</h2><ul>",
        c.tr("notizen-vorlagen-titel")
    );
    h.push_str(&format!(
        "<li><a href=\"{}\">{}</a><span class=\"neben\">{}</span></li>",
        html(&c.url("/neu")),
        c.tr("notizen-vorlage-leer-titel"),
        c.tr("notizen-vorlage-leer-beschreibung")
    ));
    for v in crate::vorlagen::VORLAGEN {
        h.push_str(&format!(
            "<li><a href=\"{}\">{}</a><span class=\"neben\">{}</span></li>",
            html(&c.url(&format!("/neu?vorlage={}", v.kennung))),
            c.tr_args(
                &format!("notizen-vorlage-{}-titel", v.kennung),
                &[("datum", Arg::from(heute()))]
            ),
            c.tr(&format!("notizen-vorlage-{}-beschreibung", v.kennung))
        ));
    }
    h.push_str("</ul></section>");
    h
}

/// Heutiges Datum (UTC) als `JJJJ-MM-TT`.
fn heute() -> String {
    zeit(SystemTime::now()).0[..10].to_string()
}

/// Titel und Text einer Vorlage (leer bei unbekannter Kennung). Der Titel
/// kann das heutige Datum (UTC, `JJJJ-MM-TT`) enthalten.
pub fn vorlage_felder(t: &Texts, kennung: &str) -> (String, String) {
    match crate::vorlagen::finden(kennung) {
        Some(v) => {
            let datum = heute();
            (
                t.tr_args(
                    &format!("notizen-vorlage-{}-titel", v.kennung),
                    &[("datum", Arg::from(datum))],
                ),
                v.text.to_string(),
            )
        }
        None => (String::new(), String::new()),
    }
}

/// Neue Notiz.
pub fn neu(c: &Ctx<'_>, titel: &str, text: &str, fehler: Option<&str>) -> String {
    let mut h = format!(
        "<p class=\"zurueck\"><a href=\"{}\">{}</a></p><h1>{}</h1>",
        html(&c.url("/")),
        c.tr("notizen-zurueck"),
        c.tr("notizen-neu")
    );
    if let Some(f) = fehler {
        h.push_str(&format!(
            "<p class=\"hinweis warn\" role=\"alert\">{}</p>",
            html(f)
        ));
    }
    if fehler.is_none() {
        h.push_str(&vorlagen_auswahl(c));
    }
    h.push_str(&format!(
        "<form class=\"editor\" method=\"post\" action=\"{}\">{}{}\
<div class=\"knoepfe\"><button type=\"submit\" class=\"primary\">{}</button><a href=\"{}\">{}</a></div></form>",
        html(&c.url("/neu")),
        c.token_feld(),
        felder(c, titel, text, false),
        c.tr("notizen-anlegen"),
        html(&c.url("/")),
        c.tr("notizen-abbrechen")
    ));
    rahmen(c, &c.t.tr("notizen-neu"), Art::Sonst, "", &h)
}

/// Notiz bearbeiten. Bei einem Konflikt steht die eigene Fassung im Formular
/// und es gibt den Ausweg „als neue Notiz speichern“.
pub fn bearbeiten(
    c: &Ctx<'_>,
    n: &Notiz,
    eigene: Option<(&str, &str)>,
    konflikt: bool,
    fehler: Option<&str>,
) -> String {
    let (titel, text) = eigene.unwrap_or((&n.titel, &n.text));
    let mut h = format!(
        "<p class=\"zurueck\"><a href=\"{}\">{}</a></p><h1>{}</h1>",
        html(&c.notiz_url(&n.id, "")),
        c.tr("notizen-zurueck-zur-notiz"),
        c.tr_args(
            "notizen-bearbeiten-titel",
            &[("titel", Arg::from(&n.titel))]
        )
    );
    if konflikt {
        h.push_str(&format!(
            "<div class=\"hinweis warn\" role=\"alert\"><p>{}</p><p>{}</p>\
<form method=\"post\" action=\"{}\">{}\
<input type=\"hidden\" name=\"titel\" value=\"{}\"><input type=\"hidden\" name=\"text\" value=\"{}\">\
<div class=\"knoepfe\"><button type=\"submit\" class=\"primary\">{}</button><a href=\"{}\" target=\"_blank\" rel=\"noopener\">{}</a></div></form></div>",
            c.tr("notizen-konflikt"),
            c.tr("notizen-konflikt-was-tun"),
            html(&c.url("/neu")),
            c.token_feld(),
            html(&c.t.tr_args("notizen-meine-fassung", &[("titel", Arg::from(titel))])),
            html(text),
            c.tr("notizen-als-neue"),
            html(&c.notiz_url(&n.id, "")),
            c.tr("notizen-aktuelle-oeffnen"),
        ));
    } else if let Some(f) = fehler {
        h.push_str(&format!(
            "<p class=\"hinweis warn\" role=\"alert\">{}</p>",
            html(f)
        ));
    }
    h.push_str(&format!(
        "<form class=\"editor\" id=\"editor\" method=\"post\" action=\"{aktion}\" data-autospeichern=\"{auto}\">{token}\
<input type=\"hidden\" name=\"fassung\" value=\"{fassung}\">{felder}\
<div class=\"knoepfe\"><button type=\"submit\" class=\"primary\">{speichern}</button>\
<a href=\"{zurueck}\">{abbrechen}</a><span class=\"status\" id=\"status\" role=\"status\" aria-live=\"polite\"></span></div></form>",
        aktion = html(&c.notiz_url(&n.id, "/speichern")),
        auto = if konflikt { "nein" } else { "ja" },
        token = c.token_feld(),
        fassung = html(&n.fassung),
        felder = felder(c, titel, text, true),
        speichern = if konflikt {
            c.tr("notizen-trotzdem-speichern")
        } else {
            c.tr("notizen-speichern")
        },
        zurueck = html(&c.notiz_url(&n.id, "")),
        abbrechen = c.tr("notizen-abbrechen"),
    ));
    rahmen(c, &n.titel, Art::Bearbeiten, "", &h)
}

/// Umbenennen.
pub fn umbenennen(c: &Ctx<'_>, n: &Notiz) -> String {
    let h = format!(
        "<p class=\"zurueck\"><a href=\"{zur}\">{zurtext}</a></p><h1>{titel}</h1>\
<form class=\"editor\" method=\"post\" action=\"{aktion}\">{token}\
<label for=\"titel\">{tl}</label>\
<input id=\"titel\" name=\"titel\" type=\"text\" value=\"{wert}\" maxlength=\"{max}\" required autofocus>\
<p class=\"neben\">{hinweis} <code class=\"wert\">{datei}</code></p>\
<div class=\"knoepfe\"><button type=\"submit\" class=\"primary\">{knopf}</button><a href=\"{zur}\">{abbrechen}</a></div></form>",
        zur = html(&c.notiz_url(&n.id, "")),
        zurtext = c.tr("notizen-zurueck-zur-notiz"),
        titel = c.tr("notizen-umbenennen-titel"),
        aktion = html(&c.notiz_url(&n.id, "/umbenennen")),
        token = c.token_feld(),
        tl = c.tr("notizen-titel-label"),
        wert = html(&n.titel),
        max = MAX_TITEL,
        hinweis = c.tr("notizen-umbenennen-hinweis"),
        datei = html(&n.id),
        knopf = c.tr("notizen-umbenennen"),
        abbrechen = c.tr("notizen-abbrechen"),
    );
    rahmen(c, &n.titel, Art::Sonst, "", &h)
}

/// Rückfrage vor dem Löschen.
pub fn loeschen_frage(c: &Ctx<'_>, n: &Notiz) -> String {
    let h = format!(
        "<p class=\"zurueck\"><a href=\"{zur}\">{zurtext}</a></p>\
<h1>{frage}</h1><p>{hinweis}</p>\
<form method=\"post\" action=\"{aktion}\">{token}<div class=\"knoepfe\">\
<button type=\"submit\" class=\"warn-knopf\">{knopf}</button><a href=\"{zur}\">{abbrechen}</a></div></form>",
        zur = html(&c.notiz_url(&n.id, "")),
        zurtext = c.tr("notizen-zurueck-zur-notiz"),
        frage = c.tr_args("notizen-loeschen-frage", &[("titel", Arg::from(&n.titel))]),
        hinweis = c.tr("notizen-loeschen-hinweis"),
        aktion = html(&c.notiz_url(&n.id, "/loeschen")),
        token = c.token_feld(),
        knopf = c.tr("notizen-in-papierkorb"),
        abbrechen = c.tr("notizen-abbrechen"),
    );
    rahmen(c, &n.titel, Art::Sonst, "", &h)
}

/// Papierkorb.
pub fn papierkorb(c: &Ctx<'_>, eintraege: &[Eintrag], hinweis: Option<&Hinweis>) -> String {
    let mut h = hinweis_html(c, hinweis);
    h.push_str(&format!(
        "<p class=\"zurueck\"><a href=\"{}\">{}</a></p><div class=\"kopfzeile\"><h1>{}</h1><span class=\"anzahl\">{}</span></div><p class=\"neben\">{}</p>",
        html(&c.url("/")),
        c.tr("notizen-zurueck"),
        c.tr("notizen-papierkorb"),
        c.tr_args("notizen-anzahl", &[("anzahl", Arg::from(eintraege.len()))]),
        c.tr("notizen-papierkorb-hinweis"),
    ));
    if eintraege.is_empty() {
        h.push_str(&format!(
            "<div class=\"leer\"><p>{}</p></div>",
            c.tr("notizen-papierkorb-leer")
        ));
    } else {
        h.push_str("<ul class=\"notizen korb\">");
        for e in eintraege {
            let knopf = if c.nur_lesen {
                String::new()
            } else {
                c.knopf_formular(
                    &c.url(&format!("/papierkorb/{}/wiederherstellen", kodieren(&e.id))),
                    &c.tr("notizen-wiederherstellen"),
                    "link",
                )
            };
            h.push_str(&format!(
                "<li><a href=\"{url}\">{titel}</a>{zeit}{knopf}</li>",
                url = html(&c.url(&format!("/papierkorb/{}", kodieren(&e.id)))),
                titel = html(&e.titel),
                zeit = zeit_html(c, e.geaendert),
            ));
        }
        h.push_str("</ul>");
        if !c.nur_lesen {
            h.push_str(&format!(
                "<p class=\"unten\"><a class=\"warn\" href=\"{}\">{}</a></p>",
                html(&c.url("/papierkorb/leeren")),
                c.tr("notizen-leeren")
            ));
        }
    }
    rahmen(c, &c.t.tr("notizen-papierkorb"), Art::Sonst, "", &h)
}

/// Eine Notiz im Papierkorb ansehen.
pub fn korb_ansicht(c: &Ctx<'_>, n: &Notiz) -> String {
    let mut h = format!(
        "<p class=\"zurueck\"><a href=\"{}\">{}</a></p><h1>{}</h1><div class=\"aktionen\"><span class=\"neben\">{}</span>",
        html(&c.url("/papierkorb")),
        c.tr("notizen-zurueck-papierkorb"),
        html(&n.titel),
        c.tr("notizen-im-papierkorb"),
    );
    if !c.nur_lesen {
        h.push_str(&c.knopf_formular(
            &c.url(&format!("/papierkorb/{}/wiederherstellen", kodieren(&n.id))),
            &c.tr("notizen-wiederherstellen"),
            "primary",
        ));
    }
    h.push_str("</div>");
    h.push_str(&text_html(c, &n.text));
    rahmen(c, &n.titel, Art::Sonst, "", &h)
}

/// Rückfrage vor dem Leeren des Papierkorbs.
pub fn leeren_frage(c: &Ctx<'_>, anzahl: usize) -> String {
    let h = format!(
        "<p class=\"zurueck\"><a href=\"{zur}\">{zurtext}</a></p>\
<h1>{frage}</h1><p>{hinweis}</p>\
<form method=\"post\" action=\"{aktion}\">{token}<input type=\"hidden\" name=\"bestaetigt\" value=\"ja\"><div class=\"knoepfe\">\
<button type=\"submit\" class=\"warn-knopf\">{knopf}</button><a href=\"{zur}\">{abbrechen}</a></div></form>",
        zur = html(&c.url("/papierkorb")),
        zurtext = c.tr("notizen-zurueck-papierkorb"),
        frage = c.tr_args("notizen-leeren-frage", &[("anzahl", Arg::from(anzahl))]),
        hinweis = c.tr("notizen-leeren-hinweis"),
        aktion = html(&c.url("/papierkorb/leeren")),
        token = c.token_feld(),
        knopf = c.tr("notizen-endgueltig"),
        abbrechen = c.tr("notizen-abbrechen"),
    );
    rahmen(c, &c.t.tr("notizen-papierkorb"), Art::Sonst, "", &h)
}

/// Fehlerseite.
pub fn fehler(c: &Ctx<'_>, meldung: &str) -> String {
    let h = format!(
        "<h1>{}</h1><p>{}</p><p><a href=\"{}\">{}</a></p>",
        c.tr("notizen-fehler-titel"),
        html(meldung),
        html(&c.url("/")),
        c.tr("notizen-zurueck")
    );
    rahmen(c, &c.t.tr("notizen-fehler-titel"), Art::Sonst, "", &h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn datum() {
        assert_eq!(datum_aus_tagen(0), (1970, 1, 1));
        assert_eq!(datum_aus_tagen(19_723), (2024, 1, 1));
        assert_eq!(datum_aus_tagen(19_782), (2024, 2, 29));
        let t = UNIX_EPOCH + std::time::Duration::from_secs(1_796_042_700);
        let (iso, text) = zeit(t);
        assert_eq!(iso, "2026-11-30T12:45:00Z");
        assert_eq!(text, "30.11.2026 12:45");
    }
}
