//! HTML der Seiten. Gestaltung nur über CSS-Variablen aus `design/theme.toml`
//! (`/static/theme.css`) und `web/brett.css`. Kein Inline-CSS, kein Skript
//! (strenge Content-Security-Policy); alles geht mit Links und Formularen.
//! Nutzertexte werden immer maskiert und nie zu Links.

use std::time::SystemTime;

use funkloch_core::i18n::Arg;

use crate::ablage::{groesse, Datei};
use crate::args::Grenzen;
use crate::speicher::{Aushang, MAX_NAME};
use crate::texte::{html, kodieren, Texts};
use crate::zeit;

/// Version für Adressen eigener Dateien (`?v=…`) und den Fuß.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Was jede Seite braucht.
pub struct Ctx<'a> {
    /// Texte.
    pub t: &'a Texts,
    /// Pfadpräfix ohne abschließenden Schrägstrich (`""` oder z. B. `/brett`).
    pub basis: &'a str,
    /// Sitzungs-Token für Formulare (CSRF-Schutz).
    pub token: &'a str,
    /// Schreiben gesperrt (Befehlszeile oder Kopf der Freigabe)?
    pub nur_lesen: bool,
    /// Anfrage direkt vom eigenen Rechner (nicht über die Freigabe): Entfernen erlaubt.
    pub lokal: bool,
    /// Grenzen (für Hinweise und `maxlength`).
    pub grenzen: &'a Grenzen,
}

impl Ctx<'_> {
    /// Adresse innerhalb des Moduls (mit Präfix).
    pub fn url(&self, pfad: &str) -> String {
        format!("{}{pfad}", self.basis)
    }

    fn tr(&self, k: &str) -> String {
        html(&self.t.tr(k))
    }

    fn tr_args(&self, k: &str, args: &[(&str, Arg)]) -> String {
        html(&self.t.tr_args(k, args))
    }

    /// Verstecktes Feld mit dem Token.
    pub fn token_feld(&self) -> String {
        format!(
            "<input type=\"hidden\" name=\"token\" value=\"{}\">",
            html(self.token)
        )
    }

    /// Ein Formular mit nur einem Knopf (POST).
    pub fn knopf_formular(&self, aktion: &str, text: &str, klasse: &str) -> String {
        format!(
            "<form class=\"inline\" method=\"post\" action=\"{}\">{}<button type=\"submit\" class=\"{klasse}\">{}</button></form>",
            html(aktion),
            self.token_feld(),
            text
        )
    }

    /// Darf diese Anfrage entfernen?
    pub fn darf_entfernen(&self) -> bool {
        self.lokal && !self.nur_lesen
    }
}

/// Welche Seite (für die Navigation).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Art {
    /// Schwarzes Brett.
    Brett,
    /// Dateiablage.
    Ablage,
    /// Fehler und Sonstiges.
    Sonst,
}

/// Rahmen jeder Seite.
pub fn rahmen(c: &Ctx<'_>, titel: &str, art: Art, haupt: &str) -> String {
    let voll = if titel.is_empty() {
        c.t.tr("brett-name")
    } else {
        c.t.tr_args("brett-seitentitel", &[("titel", Arg::from(titel))])
    };
    let nav = [
        (Art::Brett, "/", "brett-nav-brett"),
        (Art::Ablage, "/ablage", "brett-nav-ablage"),
    ]
    .iter()
    .map(|(a, ziel, k)| {
        format!(
            "<a href=\"{}\"{}>{}</a>",
            html(&c.url(ziel)),
            if *a == art {
                " aria-current=\"page\""
            } else {
                ""
            },
            c.tr(k)
        )
    })
    .collect::<String>();
    format!(
        "<!doctype html>\n<html lang=\"{lang}\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
<meta name=\"color-scheme\" content=\"light dark\">\
<meta name=\"referrer\" content=\"same-origin\">\
<title>{titel}</title>\
<link rel=\"stylesheet\" href=\"{b}/static/theme.css?v={v}\">\
<link rel=\"stylesheet\" href=\"{b}/static/brett.css?v={v}\">\
<link rel=\"icon\" href=\"{b}/favicon.svg?v={v}\" type=\"image/svg+xml\">\
</head><body>\
<header class=\"bar\"><div class=\"bar-inner\">\
<a class=\"brand\" href=\"{start}\">{BRAND_ICON}<span>{name}</span></a><nav class=\"nav\">{nav}</nav></div></header>\
<main class=\"content\">{haupt}</main>\
<footer class=\"foot\"><p>{fuss}</p><p>{schriften} <a href=\"{b}/static/schriften/OFL-Barlow.txt\">Barlow</a> · <a href=\"{b}/static/schriften/OFL-JetBrainsMono.txt\">JetBrains Mono</a></p></footer>\
</body></html>\n",
        lang = html(c.t.lang()),
        b = html(c.basis),
        titel = html(&voll),
        v = VERSION,
        start = html(&c.url("/")),
        name = c.tr("brett-name"),
        fuss = c.tr_args("brett-fuss", &[("version", Arg::from(VERSION))]),
        schriften = c.tr("brett-schriften"),
        BRAND_ICON = BRAND_ICON,
    )
}

/// Symbol der Kopfleiste: Brett mit Reißzwecke (Strichpfad, Farbe über CSS).
pub const BRAND_ICON: &str =
    "<svg class=\"icon brand-icon\" viewBox=\"0 0 24 24\" aria-hidden=\"true\">\
<path d=\"M4 5h16v14H4z M12 5V3 M8 10h8 M8 14h5\"/></svg>";

/// Zeitpunkt als `<time>`.
pub fn zeit_html(c: &Ctx<'_>, t: SystemTime) -> String {
    let u = zeit::utc(t);
    format!(
        "<time datetime=\"{}\">{}</time>",
        u.iso(),
        c.tr_args("brett-zeit-utc", &[("zeit", Arg::from(u.lesbar()))])
    )
}

/// Kasten „alle können mitlesen“ (auf jeder Seite mit Inhalt).
pub fn privat_hinweis(c: &Ctx<'_>) -> String {
    format!(
        "<p class=\"hinweis offen\">{}</p>",
        c.tr("brett-hinweis-offen")
    )
}

/// Hinweis, wenn nur gelesen werden darf: auf anderen Geräten (Freigabe ohne
/// Zugangscode) mit Erklärung, am Rechner selbst (`--nur-lesen`) kurz.
pub fn nur_lesen_hinweis(c: &Ctx<'_>) -> String {
    if c.nur_lesen {
        format!(
            "<p class=\"hinweis\">{}</p>",
            c.tr(if c.lokal {
                "brett-nur-lesen-modus"
            } else {
                "brett-nur-lesen-hinweis"
            })
        )
    } else {
        String::new()
    }
}

/// Kurze Meldung oben (nach einer Aktion oder bei einem Fehler).
pub fn meldung(text: &str, warn: bool) -> String {
    format!(
        "<div class=\"hinweis{}\" role=\"status\">{}</div>",
        if warn { " warn" } else { "" },
        html(text)
    )
}

/// Startseite: Formular und Aushänge.
pub fn brett(c: &Ctx<'_>, alle: &[Aushang], meldung_html: &str, entwurf: (&str, &str)) -> String {
    let mut h = String::new();
    h.push_str(&format!(
        "<div class=\"kopfzeile\"><h1>{}</h1><span class=\"anzahl\">{}</span></div>",
        c.tr("brett-titel"),
        c.tr_args("brett-anzahl", &[("anzahl", Arg::from(alle.len()))])
    ));
    h.push_str(&privat_hinweis(c));
    h.push_str(&nur_lesen_hinweis(c));
    h.push_str(meldung_html);
    if !c.nur_lesen {
        let (von, text) = entwurf;
        h.push_str(&format!(
            "<form class=\"schreiben\" method=\"post\" action=\"{aktion}\">{token}\
<label for=\"text\">{l_text}</label>\
<textarea id=\"text\" name=\"text\" rows=\"4\" maxlength=\"{max}\" required>{text}</textarea>\
<p class=\"neben hilfe\">{hilfe}</p>\
<div class=\"knoepfe\"><label class=\"name\" for=\"von\">{l_von}</label>\
<input type=\"text\" id=\"von\" name=\"von\" maxlength=\"{max_name}\" value=\"{von}\" autocomplete=\"nickname\">\
<button type=\"submit\" class=\"primary\">{knopf}</button></div></form>",
            aktion = html(&c.url("/aushang")),
            token = c.token_feld(),
            l_text = c.tr("brett-feld-text"),
            max = c.grenzen.max_zeichen,
            text = html(text),
            hilfe = c.tr_args(
                "brett-hilfe-text",
                &[("zeichen", Arg::from(c.grenzen.max_zeichen))]
            ),
            l_von = c.tr("brett-feld-von"),
            max_name = MAX_NAME,
            von = html(von),
            knopf = c.tr("brett-aushaengen"),
        ));
    }
    if alle.is_empty() {
        h.push_str(&format!(
            "<div class=\"leer\"><p><strong>{}</strong></p><p>{}</p></div>",
            c.tr("brett-leer"),
            if c.nur_lesen {
                c.tr("brett-leer-nur-lesen")
            } else {
                c.tr("brett-leer-hinweis")
            }
        ));
    } else {
        h.push_str("<ol class=\"aushaenge\">");
        for a in alle {
            let von = if a.von.is_empty() {
                format!("<span class=\"ohne\">{}</span>", c.tr("brett-ohne-namen"))
            } else {
                format!("<strong>{}</strong>", html(&a.von))
            };
            let entfernen = if c.darf_entfernen() {
                c.knopf_formular(
                    &c.url(&format!("/aushang/{}/entfernen", kodieren(&a.id))),
                    &c.tr("brett-entfernen"),
                    "link warn",
                )
            } else {
                String::new()
            };
            h.push_str(&format!(
                "<li><div class=\"meta\">{von}{zeit}{entfernen}</div><p class=\"text\">{text}</p></li>",
                zeit = zeit_html(c, a.zeit),
                text = html(&a.text),
            ));
        }
        h.push_str("</ol>");
    }
    let mut unten = Vec::new();
    if c.grenzen.tage > 0 {
        unten.push(c.tr_args(
            "brett-altern",
            &[("tage", Arg::from(c.grenzen.tage as usize))],
        ));
    }
    if c.darf_entfernen() {
        unten.push(c.tr("brett-entfernen-hinweis"));
    } else if !c.lokal {
        unten.push(c.tr("brett-entfernen-nur-lokal"));
    }
    if !unten.is_empty() {
        h.push_str(&format!("<p class=\"neben unten\">{}</p>", unten.join(" ")));
    }
    rahmen(c, "", Art::Brett, &h)
}

/// Dateiablage: Hochladen und Liste.
pub fn ablage(c: &Ctx<'_>, dateien: &[Datei], meldung_html: &str) -> String {
    let belegt: u64 = dateien.iter().map(|d| d.groesse).sum();
    let mut h = String::new();
    h.push_str(&format!(
        "<div class=\"kopfzeile\"><h1>{}</h1><span class=\"anzahl\">{}</span></div>",
        c.tr("brett-ablage-titel"),
        c.tr_args(
            "brett-ablage-anzahl",
            &[
                ("anzahl", Arg::from(dateien.len())),
                ("belegt", Arg::from(groesse(belegt))),
                ("max", Arg::from(groesse(c.grenzen.max_ablage))),
            ]
        )
    ));
    h.push_str(&privat_hinweis(c));
    h.push_str(&nur_lesen_hinweis(c));
    h.push_str(meldung_html);
    if !c.nur_lesen {
        // Token in der Adresse: Der Server prüft es, bevor er den Körper liest.
        h.push_str(&format!(
            "<form class=\"hochladen\" method=\"post\" enctype=\"multipart/form-data\" action=\"{aktion}\">\
<label for=\"datei\">{l_datei}</label>\
<div class=\"knoepfe\"><input type=\"file\" id=\"datei\" name=\"datei\" required>\
<button type=\"submit\" class=\"primary\">{knopf}</button></div>\
<p class=\"neben hilfe\">{hilfe}</p></form>",
            aktion = html(&c.url(&format!("/ablage/hochladen?token={}", kodieren(c.token)))),
            l_datei = c.tr("brett-feld-datei"),
            knopf = c.tr("brett-hochladen"),
            hilfe = c.tr_args(
                "brett-hilfe-datei",
                &[("groesse", Arg::from(groesse(c.grenzen.max_datei)))]
            ),
        ));
    }
    if dateien.is_empty() {
        h.push_str(&format!(
            "<div class=\"leer\"><p><strong>{}</strong></p><p>{}</p></div>",
            c.tr("brett-ablage-leer"),
            c.tr("brett-ablage-leer-hinweis")
        ));
    } else {
        h.push_str("<ul class=\"dateien\">");
        for d in dateien {
            let entfernen = if c.darf_entfernen() {
                c.knopf_formular(
                    &c.url(&format!("/ablage/{}/entfernen", kodieren(&d.name))),
                    &c.tr("brett-entfernen"),
                    "link warn",
                )
            } else {
                String::new()
            };
            h.push_str(&format!(
                "<li><a href=\"{url}\" download>{name}</a><span class=\"groesse\">{gr}</span>{zeit}{entfernen}</li>",
                url = html(&c.url(&format!("/ablage/{}", kodieren(&d.name)))),
                name = html(&d.name),
                gr = html(&groesse(d.groesse)),
                zeit = d.zeit.map(|t| zeit_html(c, t)).unwrap_or_default(),
            ));
        }
        h.push_str("</ul>");
    }
    let mut unten = vec![c.tr("brett-ablage-nur-herunterladen")];
    if c.darf_entfernen() {
        unten.push(c.tr("brett-entfernen-hinweis"));
    } else if !c.lokal {
        unten.push(c.tr("brett-entfernen-nur-lokal"));
    }
    h.push_str(&format!("<p class=\"neben unten\">{}</p>", unten.join(" ")));
    rahmen(c, &c.t.tr("brett-ablage-titel"), Art::Ablage, &h)
}

/// Fehlerseite.
pub fn fehler(c: &Ctx<'_>, text: &str) -> String {
    let h = format!(
        "<h1>{}</h1><p>{}</p><p><a href=\"{}\">{}</a></p>",
        c.tr("brett-fehler-titel"),
        html(text),
        html(&c.url("/")),
        c.tr("brett-zurueck")
    );
    rahmen(c, &c.t.tr("brett-fehler-titel"), Art::Sonst, &h)
}
