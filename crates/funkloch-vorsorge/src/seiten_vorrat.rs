//! HTML der Vorratsseiten (Regeln wie in `seiten.rs`).

use funkloch_core::i18n::Arg;

use crate::datum::{zustand, Zustand};
use crate::listen::MAX_TEXT;
use crate::seiten::{drucken, meldung, rahmen, Bereich, Ctx};
use crate::texte::html;
use crate::vorrat::{sortiert, summen, Eintrag, Sortierung, Vorrat, DATEI};
use crate::zahl;

/// Vorwarnzeit, wenn nichts eingestellt ist (Richtwert, einstellbar).
pub const WOCHEN_STANDARD: u32 = 8;
/// Größte einstellbare Vorwarnzeit.
pub const WOCHEN_MAX: u32 = 520;

/// Inhalt der Formularfelder (als Text, damit auch Falsches wieder erscheint).
#[derive(Debug, Clone, Default)]
pub struct Werte {
    /// Name.
    pub name: String,
    /// Menge.
    pub menge: String,
    /// Einheit.
    pub einheit: String,
    /// Kategorie.
    pub kategorie: String,
    /// Ort.
    pub ort: String,
    /// Haltbar bis (`JJJJ-MM`).
    pub haltbar: String,
    /// Notiz.
    pub notiz: String,
}

impl Werte {
    /// Felder eines vorhandenen Eintrags.
    pub fn aus(e: &Eintrag) -> Self {
        Werte {
            name: e.name.clone(),
            menge: zahl::text(e.menge, 3),
            einheit: e.einheit.clone(),
            kategorie: e.kategorie.clone(),
            ort: e.ort.clone(),
            haltbar: e.haltbar.map(|m| m.iso()).unwrap_or_default(),
            notiz: e.notiz.clone(),
        }
    }

    /// Felder aus einem abgeschickten Formular.
    pub fn aus_formular(feld: impl Fn(&str) -> String) -> Self {
        Werte {
            name: feld("name"),
            menge: feld("menge"),
            einheit: feld("einheit"),
            kategorie: feld("kategorie"),
            ort: feld("ort"),
            haltbar: feld("haltbar"),
            notiz: feld("notiz"),
        }
    }
}

/// Was die Übersicht zeigt.
pub struct Ansicht<'a> {
    /// Die Vorräte.
    pub vorrat: &'a Vorrat,
    /// Reihenfolge.
    pub sort: Sortierung,
    /// Vorwarnzeit in Wochen.
    pub wochen: u32,
    /// Meldung nach einer Aktion: (Text, Warnung?).
    pub hinweis: Option<(&'a str, bool)>,
    /// Formular „Neuer Eintrag“ mit früheren Eingaben (nach einem Fehler).
    pub neu: Option<&'a Werte>,
}

/// Zeichen je Zustand: jede Lage hat eine eigene Form (nicht nur eine Farbe).
fn zustand_html(c: &Ctx<'_>, z: Zustand) -> String {
    let (klasse, pfad, schluessel) = match z {
        Zustand::Abgelaufen => (
            "abgelaufen",
            "M4 4h16v16H4z M8.5 8.5l7 7 M15.5 8.5l-7 7",
            "vorsorge-zustand-abgelaufen",
        ),
        Zustand::Bald => (
            "bald",
            "M12 3.5L21.5 20h-19z M12 10v4.5 M12 17.2v.3",
            "vorsorge-zustand-bald",
        ),
        Zustand::Haltbar => (
            "haltbar",
            "M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17z M8 12.3l2.7 2.7L16 9.5",
            "vorsorge-zustand-haltbar",
        ),
        Zustand::Ohne => ("ohne", "M7 12h10", "vorsorge-zustand-ohne"),
    };
    format!(
        "<span class=\"zustand {klasse}\"><svg class=\"icon\" viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"{pfad}\"/></svg><span>{}</span></span>",
        c.tr(schluessel)
    )
}

fn menge_text(menge: f64, einheit: &str) -> String {
    if einheit.is_empty() {
        zahl::text(menge, 3)
    } else {
        format!("{} {einheit}", zahl::text(menge, 3))
    }
}

/// Vorschlagsliste für ein Textfeld (`<datalist>`).
fn vorschlaege(id: &str, werte: &[String]) -> String {
    let mut s = format!("<datalist id=\"{id}\">");
    for w in werte {
        s.push_str(&format!("<option value=\"{}\">", html(w)));
    }
    s.push_str("</datalist>");
    s
}

/// Kategorien: Vorschläge aus den Texten, dazu alle schon benutzten.
fn kategorien(c: &Ctx<'_>, v: &Vorrat) -> Vec<String> {
    let mut alle: Vec<String> =
        c.t.tr("vorsorge-kategorien")
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
    alle.insert(0, c.t.tr("vorsorge-kategorie-wasser"));
    for e in &v.eintraege {
        if !e.kategorie.is_empty() && !alle.contains(&e.kategorie) {
            alle.push(e.kategorie.clone());
        }
    }
    alle
}

/// Die Felder eines Eintrags (für „Neu“ und „Bearbeiten“).
fn felder(c: &Ctx<'_>, w: &Werte, v: &Vorrat) -> String {
    let einheiten: Vec<String> =
        c.t.tr("vorsorge-einheiten")
            .split(',')
            .map(|s| s.trim().to_string())
            .collect();
    let feld = |name: &str, wert: &str, zusatz: &str, klasse: &str| {
        format!(
            "<div class=\"feld {klasse}\"><label for=\"f-{name}\">{}</label>\
<input type=\"text\" id=\"f-{name}\" name=\"{name}\" value=\"{}\" maxlength=\"{MAX_TEXT}\" autocomplete=\"off\"{zusatz}></div>",
            c.tr(&format!("vorsorge-feld-{name}")),
            html(wert),
        )
    };
    format!(
        "<div class=\"formular\">{}{}{}{}{}\
<div class=\"feld\"><label for=\"f-haltbar\">{}</label>\
<input type=\"month\" id=\"f-haltbar\" name=\"haltbar\" value=\"{}\" placeholder=\"{}\"></div>{}</div>{}{}",
        feld("name", &w.name, " required", "breit"),
        feld("menge", &w.menge, " inputmode=\"decimal\"", ""),
        feld("einheit", &w.einheit, " list=\"l-einheiten\"", ""),
        feld("kategorie", &w.kategorie, " list=\"l-kategorien\"", ""),
        feld("ort", &w.ort, "", ""),
        c.tr("vorsorge-feld-haltbar"),
        html(&w.haltbar),
        c.tr("vorsorge-feld-haltbar-muster"),
        feld("notiz", &w.notiz, "", "breit"),
        vorschlaege("l-einheiten", &einheiten),
        vorschlaege("l-kategorien", &kategorien(c, v)),
    )
}

/// Tabelle, Hinweise und Summen (wird beim Sofort-Sortieren ausgetauscht).
fn ergebnis(c: &Ctx<'_>, a: &Ansicht<'_>) -> String {
    let v = a.vorrat;
    let mut h = String::from("<div id=\"vorrat-ergebnis\">");
    if v.eintraege.is_empty() {
        h.push_str(&format!(
            "<p class=\"nichts\">{}</p></div>",
            c.tr("vorsorge-vorrat-leer")
        ));
        return h;
    }
    let zustaende: Vec<Zustand> = v
        .eintraege
        .iter()
        .map(|e| zustand(e.haltbar, c.heute, a.wochen))
        .collect();
    let abgelaufen = zustaende
        .iter()
        .filter(|z| **z == Zustand::Abgelaufen)
        .count();
    let bald = zustaende.iter().filter(|z| **z == Zustand::Bald).count();
    if abgelaufen + bald > 0 {
        h.push_str("<div class=\"hinweis\" role=\"status\">");
        if abgelaufen > 0 {
            h.push_str(&format!(
                "<p>{}</p>",
                c.tr_args(
                    "vorsorge-vorrat-abgelaufen",
                    &[("anzahl", Arg::from(abgelaufen))]
                )
            ));
        }
        if bald > 0 {
            h.push_str(&format!(
                "<p>{}</p>",
                c.tr_args(
                    "vorsorge-vorrat-bald",
                    &[
                        ("anzahl", Arg::from(bald)),
                        ("wochen", Arg::from(a.wochen as usize))
                    ]
                )
            ));
        }
        h.push_str("</div>");
    }
    let kopf = |k: &str| c.tr(k);
    h.push_str(&format!(
        "<table class=\"tabelle\"><thead><tr><th>{}</th><th>{}</th><th class=\"rechts\">{}</th><th>{}</th><th>{}</th><th>{}</th>{}</tr></thead><tbody>",
        kopf("vorsorge-spalte-zustand"),
        kopf("vorsorge-feld-name"),
        kopf("vorsorge-feld-menge"),
        kopf("vorsorge-feld-kategorie"),
        kopf("vorsorge-feld-ort"),
        kopf("vorsorge-feld-haltbar"),
        if c.nur_lesen { "" } else { "<th class=\"kein-druck\"></th>" },
    ));
    for (nr, e) in sortiert(v, a.sort) {
        let notiz = if e.notiz.is_empty() {
            String::new()
        } else {
            format!("<span class=\"neben notiz\">{}</span>", html(&e.notiz))
        };
        let zelle = |schluessel: &str, klasse: &str, inhalt: &str| {
            format!(
                "<td class=\"{klasse}\" data-spalte=\"{}\">{inhalt}</td>",
                c.tr(schluessel)
            )
        };
        let aendern = if c.nur_lesen {
            String::new()
        } else {
            format!(
                "<td class=\"kein-druck aktion\"><a href=\"{}\">{}</a></td>",
                html(&c.url(&format!("/vorrat/{nr}"))),
                c.tr("vorsorge-aendern")
            )
        };
        h.push_str(&format!(
            "<tr>{}<td class=\"name\">{}{notiz}</td>{}{}{}{}{aendern}</tr>",
            zelle(
                "vorsorge-spalte-zustand",
                "",
                &zustand_html(c, zustaende[nr])
            ),
            html(&e.name),
            zelle(
                "vorsorge-feld-menge",
                "wert rechts",
                &html(&menge_text(e.menge, &e.einheit))
            ),
            zelle("vorsorge-feld-kategorie", "", &html(&e.kategorie)),
            zelle("vorsorge-feld-ort", "", &html(&e.ort)),
            zelle(
                "vorsorge-feld-haltbar",
                "wert",
                &e.haltbar.map(|m| m.text()).unwrap_or_default()
            ),
        ));
    }
    h.push_str("</tbody></table>");

    h.push_str(&format!(
        "<h2>{}</h2><ul class=\"zeilen summen\">",
        c.tr("vorsorge-summen")
    ));
    for s in summen(v) {
        let name = if s.kategorie.is_empty() {
            c.tr("vorsorge-ohne-kategorie")
        } else {
            html(&s.kategorie)
        };
        let mengen: Vec<String> = s
            .mengen
            .iter()
            .map(|(einheit, menge)| html(&menge_text(*menge, einheit)))
            .collect();
        h.push_str(&format!(
            "<li><span class=\"name\">{name} <span class=\"neben\">{}</span></span><span class=\"wert\">{}</span></li>",
            c.tr_args("vorsorge-eintraege", &[("anzahl", Arg::from(s.anzahl))]),
            mengen.join(" · "),
        ));
    }
    h.push_str(&format!(
        "</ul><p class=\"neben\">{}</p></div>",
        c.tr("vorsorge-summen-hinweis")
    ));
    h
}

/// Übersicht der Vorräte.
pub fn uebersicht(c: &Ctx<'_>, a: &Ansicht<'_>) -> String {
    let mut h = format!(
        "<h1>{}</h1><p class=\"stand\"><span class=\"wert\">{}</span> · {}</p>",
        c.tr("vorsorge-vorrat-titel"),
        c.tr_args(
            "vorsorge-eintraege",
            &[("anzahl", Arg::from(a.vorrat.eintraege.len()))]
        ),
        c.stand_zeile(),
    );
    if let Some((m, warn)) = a.hinweis {
        h.push_str(&meldung(m, warn));
    }
    if !a.vorrat.eintraege.is_empty() {
        let mut wahl = String::new();
        for s in [
            Sortierung::Haltbar,
            Sortierung::Name,
            Sortierung::Kategorie,
            Sortierung::Ort,
        ] {
            wahl.push_str(&format!(
                "<option value=\"{}\"{}>{}</option>",
                s.wert(),
                if s == a.sort { " selected" } else { "" },
                c.tr(&format!("vorsorge-sort-{}", s.wert())),
            ));
        }
        h.push_str(&format!(
            "<form class=\"filter kein-druck\" method=\"get\" action=\"{}\" data-sofort=\"vorrat-ergebnis\">\
<div class=\"feld\"><label for=\"sort\">{}</label><select id=\"sort\" name=\"sort\">{wahl}</select></div>\
<div class=\"feld\"><label for=\"wochen\">{} <span class=\"marke\">{}</span></label>\
<input type=\"number\" id=\"wochen\" name=\"wochen\" value=\"{}\" min=\"0\" max=\"{WOCHEN_MAX}\" step=\"1\"></div>\
<button type=\"submit\" class=\"ohne-js\">{}</button></form>",
            html(&c.url("/vorrat")),
            c.tr("vorsorge-sortieren"),
            c.tr("vorsorge-vorwarnzeit"),
            c.tr("vorsorge-richtwert"),
            a.wochen,
            c.tr("vorsorge-anzeigen"),
        ));
    }
    h.push_str(&ergebnis(c, a));
    if !c.nur_lesen {
        let leer = Werte::default();
        h.push_str(&format!(
            "<form class=\"eintrag kein-druck\" method=\"post\" action=\"{}\"><h2>{}</h2>{}{}\
<p class=\"knoepfe\"><button type=\"submit\" class=\"primary\">{}</button></p></form>",
            html(&c.url("/vorrat/neu")),
            c.tr("vorsorge-vorrat-neu"),
            c.token_feld(),
            felder(c, a.neu.unwrap_or(&leer), a.vorrat),
            c.tr("vorsorge-eintragen"),
        ));
    }
    h.push_str(&format!(
        "<div class=\"unten kein-druck\"><p class=\"knoepfe\">{}</p><p class=\"neben\">{} <span class=\"wert\">{DATEI}</span></p></div>",
        drucken(c),
        c.tr("vorsorge-datei"),
    ));
    rahmen(c, &c.t.tr("vorsorge-vorrat-titel"), Bereich::Vorrat, &h)
}

/// Die Datei lässt sich nicht lesen: Grund nennen, nichts anfassen.
pub fn unlesbar(c: &Ctx<'_>, grund: &str) -> String {
    let h = format!(
        "<h1>{}</h1><div class=\"hinweis warn\"><p>{}</p><pre class=\"grund\">{}</pre><p>{}</p></div>\
<p class=\"neben\">{} <span class=\"wert\">{DATEI}</span></p>",
        c.tr("vorsorge-vorrat-titel"),
        c.tr("vorsorge-vorrat-unlesbar"),
        html(grund),
        c.tr("vorsorge-vorrat-unlesbar-text"),
        c.tr("vorsorge-datei"),
    );
    rahmen(c, &c.t.tr("vorsorge-vorrat-titel"), Bereich::Vorrat, &h)
}

/// Einen Eintrag ändern oder löschen.
pub fn bearbeiten(
    c: &Ctx<'_>,
    nr: usize,
    w: &Werte,
    v: &Vorrat,
    fassung: &str,
    fehler: Option<&str>,
) -> String {
    let fassung = format!(
        "<input type=\"hidden\" name=\"fassung\" value=\"{}\">",
        html(fassung)
    );
    let mut h = format!(
        "<p class=\"zurueck\"><a href=\"{}\">← {}</a></p><h1>{}</h1>",
        html(&c.url("/vorrat")),
        c.tr("vorsorge-alle-vorraete"),
        c.tr("vorsorge-vorrat-aendern"),
    );
    if let Some(m) = fehler {
        h.push_str(&meldung(m, true));
    }
    h.push_str(&format!(
        "<form class=\"eintrag\" method=\"post\" action=\"{}\">{}{fassung}{}\
<p class=\"knoepfe\"><button type=\"submit\" class=\"primary\">{}</button><a class=\"button\" href=\"{}\">{}</a></p></form>\
<div class=\"unten\"><form method=\"post\" action=\"{}\">{}{fassung}\
<button type=\"submit\" class=\"warn-knopf\">{}</button></form></div>",
        html(&c.url(&format!("/vorrat/{nr}/speichern"))),
        c.token_feld(),
        felder(c, w, v),
        c.tr("vorsorge-speichern"),
        html(&c.url("/vorrat")),
        c.tr("vorsorge-abbrechen"),
        html(&c.url(&format!("/vorrat/{nr}/loeschen"))),
        c.token_feld(),
        c.tr("vorsorge-eintrag-loeschen"),
    ));
    rahmen(c, &c.t.tr("vorsorge-vorrat-aendern"), Bereich::Vorrat, &h)
}
