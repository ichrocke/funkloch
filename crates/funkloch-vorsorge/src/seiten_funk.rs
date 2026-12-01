//! HTML des Bereichs „Funk“ (Regeln wie in `seiten.rs`): Übersicht,
//! Buchstabieren, Morsezeichen, Frequenzen. Alle Seiten sind Lesen-Seiten
//! (GET), schreiben nichts und gehen daher auch im Nur-Lesen-Modus. Alles ist
//! als ENTWURF gekennzeichnet.

use funkloch_core::i18n::Arg;

use crate::morse::{self, Dekodiert, Kodiert};
use crate::seiten::{drucken, entwurf, rahmen, Bereich, Ctx};
use crate::tafeln::{self, Buchstabiert, Tafel};
use crate::texte::html;

/// Kanäle 1 bis 16 von PMR446 (analog, Mittenfrequenz in MHz).
pub const PMR_KANAELE: [&str; 16] = [
    "446,00625",
    "446,01875",
    "446,03125",
    "446,04375",
    "446,05625",
    "446,06875",
    "446,08125",
    "446,09375",
    "446,10625",
    "446,11875",
    "446,13125",
    "446,14375",
    "446,15625",
    "446,16875",
    "446,18125",
    "446,19375",
];

/// Kanäle 1 bis 40 des CB-Funks (Mittenfrequenz in MHz).
pub const CB_KANAELE: [&str; 40] = [
    "26,965", "26,975", "26,985", "27,005", "27,015", "27,025", "27,035", "27,055", "27,065",
    "27,075", "27,085", "27,105", "27,115", "27,125", "27,135", "27,155", "27,165", "27,175",
    "27,185", "27,205", "27,215", "27,225", "27,255", "27,235", "27,245", "27,265", "27,275",
    "27,285", "27,295", "27,305", "27,315", "27,325", "27,335", "27,345", "27,355", "27,365",
    "27,375", "27,385", "27,395", "27,405",
];

/// Die 6 Freenet-Kanäle mit 12,5 kHz (Mittenfrequenz in MHz).
pub const FREENET_KANAELE: [&str; 6] = [
    "149,0250", "149,0375", "149,0500", "149,0875", "149,1000", "149,1125",
];

/// Anzahl der Tabellenzeilen je Frequenzbereich (Schlüssel `vorsorge-freq-<name>-<n>`).
const ZEILEN: [(&str, usize); 4] = [("pmr", 6), ("cb", 10), ("freenet", 7), ("lpd", 5)];

/// Anzahl Zeilen einer Faktentabelle.
pub fn zeilenzahl(name: &str) -> usize {
    ZEILEN
        .iter()
        .find(|(n, _)| *n == name)
        .map_or(0, |(_, z)| *z)
}

/// Untermenü des Bereichs.
fn untermenue(c: &Ctx<'_>, aktiv: &str) -> String {
    let mut s = format!(
        "<nav class=\"unternav kein-druck\" aria-label=\"{}\">",
        c.tr("vorsorge-funk-nav-label")
    );
    for (name, pfad) in [
        ("start", "/funk"),
        ("buchstabieren", "/funk/buchstabieren"),
        ("morse", "/funk/morse"),
        ("frequenzen", "/funk/frequenzen"),
    ] {
        s.push_str(&format!(
            "<a href=\"{}\"{}>{}</a>",
            html(&c.url(pfad)),
            if name == aktiv {
                " aria-current=\"page\""
            } else {
                ""
            },
            c.tr(&format!("vorsorge-funk-nav-{name}")),
        ));
    }
    s.push_str("</nav>");
    s
}

fn kopf(c: &Ctx<'_>, titel_schluessel: &str) -> String {
    format!("<h1>{} {}</h1>", c.tr(titel_schluessel), entwurf(c))
}

fn notruf(c: &Ctx<'_>) -> String {
    format!(
        "<div class=\"hinweis warn\"><p>{}</p></div>",
        c.tr("vorsorge-funk-notruf")
    )
}

/// Quellenzeile unter einer Tabelle (steht auch auf Papier).
fn quelle(c: &Ctx<'_>, text: &str) -> String {
    format!(
        "<p class=\"quelle neben\"><strong>{}</strong> {} {}</p>",
        c.tr("vorsorge-funk-quelle"),
        html(text),
        c.tr("vorsorge-funk-geprueft"),
    )
}

/// Morsemuster als Zeichen (· und −), mit Text für Vorleseprogramme.
fn muster(c: &Ctx<'_>, code: &str) -> String {
    let zeichen: String = code
        .chars()
        .map(|z| if z == '.' { '·' } else { '−' })
        .collect();
    let lesen: Vec<String> = code
        .chars()
        .map(|z| {
            c.tr(if z == '.' {
                "vorsorge-morse-kurz"
            } else {
                "vorsorge-morse-lang"
            })
        })
        .collect();
    format!(
        "<span class=\"morse\" role=\"img\" aria-label=\"{}\">{zeichen}</span>",
        lesen.join(", ")
    )
}

// ---------------------------------------------------------------------------
// Übersicht

/// Übersicht des Bereichs Funk.
pub fn start(c: &Ctx<'_>) -> String {
    let mut karten = String::new();
    for (name, pfad) in [
        ("buchstabieren", "/funk/buchstabieren"),
        ("morse", "/funk/morse"),
        ("frequenzen", "/funk/frequenzen"),
    ] {
        karten.push_str(&format!(
            "<li><a class=\"karte\" href=\"{}\"><h2>{}</h2><p>{}</p></a></li>",
            html(&c.url(pfad)),
            c.tr(&format!("vorsorge-funk-karte-{name}")),
            c.tr(&format!("vorsorge-funk-karte-{name}-text")),
        ));
    }
    let h = format!(
        "{}{}<p class=\"einleitung\">{}</p>{}<ul class=\"karten karten-drei\">{karten}</ul>",
        untermenue(c, "start"),
        kopf(c, "vorsorge-funk-titel"),
        c.tr("vorsorge-funk-text"),
        notruf(c),
    );
    rahmen(c, &c.t.tr("vorsorge-funk-titel"), Bereich::Funk, &h)
}

// ---------------------------------------------------------------------------
// Buchstabieren

fn wort(w: &Option<String>, c: &Ctx<'_>) -> String {
    match w {
        Some(w) => html(w),
        None => c.tr("vorsorge-buch-kein-wort"),
    }
}

fn buch_ergebnis(c: &Ctx<'_>, text: &str, r: &Buchstabiert) -> String {
    let mut h = String::from("<div id=\"buch-ergebnis\" class=\"kein-druck\">");
    if text.trim().is_empty() {
        h.push_str(&format!(
            "<p class=\"nichts\">{}</p></div>",
            c.tr("vorsorge-buch-leer")
        ));
        return h;
    }
    h.push_str(&format!(
        "<h2>{}</h2><h3>{}</h3>",
        c.tr("vorsorge-buch-ergebnis"),
        c.tr("vorsorge-buch-vorlesen")
    ));
    for (schluessel, tafel) in [
        ("vorsorge-buch-spalte-icao", Tafel::Icao),
        ("vorsorge-buch-spalte-din", Tafel::Din),
        ("vorsorge-buch-spalte-post", Tafel::Post),
    ] {
        h.push_str(&format!(
            "<p class=\"vorlesen\"><span class=\"neben\">{}</span><br>{}</p>",
            c.tr(schluessel),
            html(&r.vorlesen(tafel))
        ));
    }
    h.push_str(&format!(
        "<p class=\"neben\">{}</p>",
        c.tr("vorsorge-buch-wortgrenze")
    ));
    h.push_str(&format!(
        "<table class=\"tabelle tafel\"><thead><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>",
        c.tr("vorsorge-buch-spalte-zeichen"),
        c.tr("vorsorge-buch-spalte-icao"),
        c.tr("vorsorge-buch-spalte-din"),
        c.tr("vorsorge-buch-spalte-post"),
    ));
    for z in r.zeilen.iter().flatten() {
        h.push_str(&format!(
            "<tr><td class=\"name\">{}</td><td data-spalte=\"{}\">{}</td><td data-spalte=\"{}\">{}</td><td data-spalte=\"{}\">{}</td></tr>",
            html(&z.zeichen.to_string()),
            c.tr("vorsorge-buch-spalte-icao"),
            wort(&z.icao, c),
            c.tr("vorsorge-buch-spalte-din"),
            wort(&z.din, c),
            c.tr("vorsorge-buch-spalte-post"),
            wort(&z.post, c),
        ));
    }
    h.push_str("</tbody></table>");
    if !r.unbekannt.is_empty() {
        let liste: Vec<String> = r.unbekannt.iter().map(|z| z.to_string()).collect();
        h.push_str(&format!(
            "<p class=\"neben\">{} <span class=\"wert\">{}</span></p>",
            c.tr("vorsorge-buch-unbekannt"),
            html(&liste.join(" "))
        ));
    }
    if r.gekuerzt {
        h.push_str(&format!(
            "<p class=\"neben\">{}</p>",
            c.tr("vorsorge-buch-gekuerzt")
        ));
    }
    h.push_str("</div>");
    h
}

/// Seite „Buchstabieren“ mit dem Text aus der Abfrage.
pub fn buchstabieren(c: &Ctx<'_>, text: &str) -> String {
    let text: String = text.chars().take(tafeln::MAX_ZEICHEN * 2).collect();
    let r = tafeln::buchstabieren(&text);
    let mut tafel = format!(
        "<h2>{}</h2><p class=\"neben kein-druck\">{}</p>\
<table class=\"tabelle tafel\"><thead><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>",
        c.tr("vorsorge-buch-tafeln"),
        c.tr("vorsorge-buch-tafeln-text"),
        c.tr("vorsorge-buch-spalte-zeichen"),
        c.tr("vorsorge-buch-spalte-icao"),
        c.tr("vorsorge-buch-spalte-din"),
        c.tr("vorsorge-buch-spalte-post"),
    );
    // Zeilen: A–Z (mit Ä, Ö, Ü, ß an ihrer Stelle wie in der Norm), dann Ziffern.
    let such = |t: &[(char, &'static str)], z: char| {
        t.iter()
            .find(|(c, _)| *c == z)
            .map(|(_, w)| html(w))
            .unwrap_or_else(|| c.tr("vorsorge-buch-kein-wort"))
    };
    for (z, _) in tafeln::DIN_2022 {
        let icao = match z {
            'Ä' => "(AE)".to_string(),
            'Ö' => "(OE)".to_string(),
            'Ü' => "(UE)".to_string(),
            'ß' => "(SS)".to_string(),
            _ => such(&tafeln::ICAO, z),
        };
        tafel.push_str(&format!(
            "<tr><td class=\"name\">{z}</td><td data-spalte=\"{}\">{icao}</td><td data-spalte=\"{}\">{}</td><td data-spalte=\"{}\">{}</td></tr>",
            c.tr("vorsorge-buch-spalte-icao"),
            c.tr("vorsorge-buch-spalte-din"),
            such(&tafeln::DIN_2022, z),
            c.tr("vorsorge-buch-spalte-post"),
            such(&tafeln::POSTALISCH, z),
        ));
    }
    for (z, w) in tafeln::ICAO_ZIFFERN {
        tafel.push_str(&format!(
            "<tr class=\"ziffer\"><td class=\"name\">{z}</td><td data-spalte=\"{}\">{w}</td><td data-spalte=\"{}\">{k}</td><td data-spalte=\"{}\">{k}</td></tr>",
            c.tr("vorsorge-buch-spalte-icao"),
            c.tr("vorsorge-buch-spalte-din"),
            c.tr("vorsorge-buch-spalte-post"),
            k = c.tr("vorsorge-buch-kein-wort"),
        ));
    }
    tafel.push_str("</tbody></table>");
    tafel.push_str(&format!(
        "<p class=\"neben\">{}</p><p class=\"neben\">{}</p>",
        c.tr("vorsorge-buch-ziffern-text"),
        c.tr("vorsorge-buch-umlaute"),
    ));
    // Folgen (Ch, Qu, Sch) nur zum Nachschlagen.
    tafel.push_str(&format!(
        "<h3>{}</h3><table class=\"tabelle tafel\"><tbody>",
        c.tr("vorsorge-buch-folgen")
    ));
    for (f, din, post) in tafeln::FOLGEN {
        tafel.push_str(&format!(
            "<tr><td class=\"name\">{f}</td><td data-spalte=\"{}\">{}</td><td data-spalte=\"{}\">{}</td></tr>",
            c.tr("vorsorge-buch-spalte-din"),
            html(din),
            c.tr("vorsorge-buch-spalte-post"),
            html(post),
        ));
    }
    tafel.push_str(&format!(
        "</tbody></table><p class=\"neben\">{}</p>",
        c.tr("vorsorge-buch-folgen-text")
    ));
    let h = format!(
        "{}{}<p class=\"einleitung kein-druck\">{}</p>\
<form class=\"rechner kein-druck\" method=\"get\" action=\"{}\" data-sofort=\"buch-ergebnis\">\
<div class=\"feld\"><label for=\"b-text\">{}</label>\
<input type=\"text\" id=\"b-text\" name=\"text\" value=\"{}\" maxlength=\"{}\" autocomplete=\"off\" autocapitalize=\"off\" spellcheck=\"false\"></div>\
<p class=\"knoepfe ohne-js\"><button type=\"submit\" class=\"primary\">{}</button></p></form>\
{}<section class=\"tafel-seite\">{}{}</section>\
<div class=\"unten kein-druck\"><p class=\"knoepfe\">{}</p></div><p class=\"stand nur-druck\">{}</p>",
        untermenue(c, "buchstabieren"),
        kopf(c, "vorsorge-buch-titel"),
        c.tr("vorsorge-buch-text"),
        html(&c.url("/funk/buchstabieren")),
        c.tr("vorsorge-buch-feld"),
        html(&text),
        tafeln::MAX_ZEICHEN,
        c.tr("vorsorge-buch-knopf"),
        buch_ergebnis(c, &text, &r),
        tafel,
        quelle_tafel(c),
        drucken(c),
        c.stand_zeile(),
    );
    rahmen(c, &c.t.tr("vorsorge-buch-titel"), Bereich::Funk, &h)
}

fn quelle_tafel(c: &Ctx<'_>) -> String {
    quelle(
        c,
        &format!(
            "{} ({})",
            c.t.tr("vorsorge-buch-quelle"),
            c.t.tr("vorsorge-buch-quelle-url")
        ),
    )
}

// ---------------------------------------------------------------------------
// Morse

fn morse_ergebnis(
    c: &Ctx<'_>,
    text: &str,
    zu_morse: bool,
    kod: &Kodiert,
    dek: &Dekodiert,
) -> String {
    let mut h = String::from("<div id=\"morse-ergebnis\" class=\"kein-druck\">");
    if text.trim().is_empty() {
        h.push_str(&format!(
            "<p class=\"nichts\">{}</p></div>",
            c.tr("vorsorge-morse-leer")
        ));
        return h;
    }
    h.push_str(&format!("<h2>{}</h2>", c.tr("vorsorge-morse-ergebnis")));
    if zu_morse {
        h.push_str("<div class=\"morse-ausgabe\">");
        for w in &kod.woerter {
            h.push_str("<p>");
            let teile: Vec<String> = w.iter().map(|code| muster(c, code)).collect();
            h.push_str(&teile.join(" "));
            h.push_str("</p>");
        }
        h.push_str(&format!(
            "</div><p class=\"neben\">{} <span class=\"wert\">{}</span></p>",
            c.tr("vorsorge-morse-zum-kopieren"),
            html(&kod.text())
        ));
        if !kod.unbekannt.is_empty() {
            let liste: Vec<String> = kod.unbekannt.iter().map(|z| z.to_string()).collect();
            h.push_str(&format!(
                "<p class=\"neben\">{} <span class=\"wert\">{}</span></p>",
                c.tr("vorsorge-morse-unbekannt-text"),
                html(&liste.join(" "))
            ));
        }
        if kod.gekuerzt {
            h.push_str(&format!(
                "<p class=\"neben\">{}</p>",
                c.tr("vorsorge-morse-gekuerzt")
            ));
        }
    } else {
        h.push_str(&format!(
            "<p class=\"ergebnis\"><span class=\"zahl\">{}</span></p>",
            html(&dek.text)
        ));
        if !dek.unbekannt.is_empty() {
            h.push_str(&format!(
                "<p class=\"neben\">{} <span class=\"wert\">{}</span></p>",
                c.tr("vorsorge-morse-unbekannt-morse"),
                html(&dek.unbekannt.join(" "))
            ));
        }
        if dek.gekuerzt {
            h.push_str(&format!(
                "<p class=\"neben\">{}</p>",
                c.tr("vorsorge-morse-gekuerzt")
            ));
        }
    }
    h.push_str("</div>");
    h
}

/// Liste „Zeichen – Muster“ in Spalten.
fn raster(c: &Ctx<'_>, titel: &str, eintraege: &[(String, String)]) -> String {
    let mut s = format!("<h3>{titel}</h3><ul class=\"morse-raster\">");
    for (z, code) in eintraege {
        s.push_str(&format!(
            "<li><span class=\"z\">{}</span>{}</li>",
            html(z),
            muster(c, code)
        ));
    }
    s.push_str("</ul>");
    s
}

fn trainer(c: &Ctx<'_>) -> String {
    let paare = |t: &[(char, &str)]| -> Vec<(String, String)> {
        t.iter()
            .map(|(z, k)| (z.to_string(), k.to_string()))
            .collect()
    };
    let daten = serde_json::json!({
        "buchstaben": paare(&morse::BUCHSTABEN),
        "ziffern": paare(&morse::ZIFFERN),
    });
    let auswahl = |id: &str, label: &str, optionen: &[(&str, &str, bool)]| {
        let mut s = format!(
            "<div class=\"feld\"><label for=\"{id}\">{}</label><select id=\"{id}\">",
            c.tr(label)
        );
        for (wert, text, gewaehlt) in optionen {
            s.push_str(&format!(
                "<option value=\"{wert}\"{}>{}</option>",
                if *gewaehlt { " selected" } else { "" },
                c.tr(text)
            ));
        }
        s.push_str("</select></div>");
        s
    };
    format!(
        "<section id=\"morse-trainer\" class=\"trainer kein-druck\" hidden data-zeichen=\"{}\" \
data-text-richtig=\"{}\" data-text-falsch=\"{}\" data-text-leer=\"{}\" data-text-stand=\"{}\" \
data-text-start=\"{}\" data-text-kein-ton=\"{}\" \
data-aufgabe-hoeren=\"{}\" data-aufgabe-lesen=\"{}\" data-aufgabe-morsen=\"{}\">\
<h2>{}</h2><p class=\"neben\">{}</p>\
<div class=\"formular drei\">{}{}{}</div>\
<p class=\"knoepfe\"><label class=\"haken-label\"><input type=\"checkbox\" id=\"t-ton\" checked> {}</label></p>\
<div class=\"buehne\"><span id=\"t-lampe\" class=\"lampe\" aria-hidden=\"true\"></span>\
<div><p id=\"t-aufgabe\" class=\"aufgabe\" aria-live=\"polite\">{}</p><p id=\"t-muster\" class=\"morse gross\"></p></div></div>\
<p class=\"knoepfe\"><button type=\"button\" id=\"t-weiter\" class=\"primary\">{}</button><button type=\"button\" id=\"t-nochmal\">{}</button></p>\
<div class=\"felder\"><input type=\"text\" id=\"t-antwort\" maxlength=\"12\" autocomplete=\"off\" autocapitalize=\"off\" spellcheck=\"false\" aria-label=\"{}\">\
<button type=\"button\" id=\"t-pruefen\">{}</button></div>\
<p id=\"t-meldung\" class=\"meldung-zeile\" role=\"status\"></p><p id=\"t-stand\" class=\"neben\"></p></section>",
        html(&daten.to_string()),
        c.tr("vorsorge-trainer-richtig"),
        html(&c.t.tr_args("vorsorge-trainer-falsch", &[("z", Arg::from("%z")), ("muster", Arg::from("%m"))])),
        c.tr("vorsorge-trainer-leer"),
        html(&c.t.tr_args("vorsorge-trainer-stand", &[("richtig", Arg::from("%r")), ("gesamt", Arg::from("%g"))])),
        c.tr("vorsorge-trainer-start"),
        c.tr("vorsorge-trainer-kein-ton"),
        c.tr("vorsorge-trainer-aufgabe-hoeren"),
        c.tr("vorsorge-trainer-aufgabe-lesen"),
        c.tr("vorsorge-trainer-aufgabe-morsen"),
        c.tr("vorsorge-trainer-titel"),
        c.tr("vorsorge-trainer-text"),
        auswahl(
            "t-modus",
            "vorsorge-trainer-uebung",
            &[
                ("hoeren", "vorsorge-trainer-hoeren", true),
                ("lesen", "vorsorge-trainer-lesen", false),
                ("morsen", "vorsorge-trainer-morsen", false),
            ]
        ),
        auswahl(
            "t-menge",
            "vorsorge-trainer-menge",
            &[
                ("buchstaben", "vorsorge-trainer-buchstaben", true),
                ("ziffern", "vorsorge-trainer-ziffern", false),
                ("beides", "vorsorge-trainer-beides", false),
            ]
        ),
        auswahl(
            "t-tempo",
            "vorsorge-trainer-tempo",
            &[
                ("5", "vorsorge-trainer-tempo-langsam", true),
                ("8", "vorsorge-trainer-tempo-mittel", false),
                ("12", "vorsorge-trainer-tempo-schnell", false),
            ]
        ),
        c.tr("vorsorge-trainer-ton"),
        c.tr("vorsorge-trainer-start"),
        c.tr("vorsorge-trainer-weiter"),
        c.tr("vorsorge-trainer-nochmal"),
        c.tr("vorsorge-trainer-antwort"),
        c.tr("vorsorge-trainer-pruefen"),
    )
}

fn morse_tabelle(c: &Ctx<'_>) -> String {
    let paare = |t: &[(char, &str)]| -> Vec<(String, String)> {
        t.iter()
            .map(|(z, k)| (z.to_string(), k.to_string()))
            .collect()
    };
    let mut umlaute = paare(&morse::UMLAUTE);
    umlaute.insert(4, ("CH".to_string(), morse::CH.to_string()));
    let mut s = format!(
        "<section class=\"morse-seite\"><h2>{}</h2>",
        c.tr("vorsorge-morse-tabelle")
    );
    s.push_str(&raster(
        c,
        &c.tr("vorsorge-morse-buchstaben"),
        &paare(&morse::BUCHSTABEN),
    ));
    s.push_str(&raster(
        c,
        &c.tr("vorsorge-morse-ziffern"),
        &paare(&morse::ZIFFERN),
    ));
    s.push_str(&raster(c, &c.tr("vorsorge-morse-umlaute"), &umlaute));
    // Satzzeichen mit Namen.
    s.push_str(&format!(
        "<h3>{}</h3><ul class=\"morse-raster breit\">",
        c.tr("vorsorge-morse-satz")
    ));
    for (z, code, name) in morse::SATZZEICHEN {
        s.push_str(&format!(
            "<li><span class=\"z\">{}</span>{}<span class=\"neben\">{}</span></li>",
            html(&z.to_string()),
            muster(c, code),
            html(name)
        ));
    }
    s.push_str("</ul>");
    // Betriebszeichen mit Bedeutung.
    s.push_str(&format!(
        "<h3>{}</h3><table class=\"tabelle\"><thead><tr><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>",
        c.tr("vorsorge-morse-betrieb"),
        c.tr("vorsorge-morse-zeichen"),
        c.tr("vorsorge-morse-code"),
        c.tr("vorsorge-morse-bedeutung"),
    ));
    for (name, code, _) in morse::BETRIEBSZEICHEN {
        s.push_str(&format!(
            "<tr><td class=\"name\">{name}</td><td data-spalte=\"{}\">{}</td><td data-spalte=\"{}\">{}</td></tr>",
            c.tr("vorsorge-morse-code"),
            muster(c, code),
            c.tr("vorsorge-morse-bedeutung"),
            c.tr(&format!("vorsorge-morse-bez-{}", name.to_lowercase())),
        ));
    }
    for (code, schluessel) in [
        (morse::WEITERE[0].0, "vorsorge-morse-bez-k"),
        (morse::WEITERE[1].0, "vorsorge-morse-bez-as"),
    ] {
        s.push_str(&format!(
            "<tr><td class=\"name\">–</td><td data-spalte=\"{}\">{}</td><td data-spalte=\"{}\">{}</td></tr>",
            c.tr("vorsorge-morse-code"),
            muster(c, code),
            c.tr("vorsorge-morse-bedeutung"),
            c.tr(schluessel),
        ));
    }
    s.push_str(&format!(
        "</tbody></table><p class=\"neben\">{}</p>\
<h3>{}</h3><p>{}</p><h3>{}</h3><p>{}</p>",
        c.tr("vorsorge-morse-betriebszeichen-hinweis"),
        c.tr("vorsorge-morse-sos-titel"),
        c.tr("vorsorge-morse-sos-text"),
        c.tr("vorsorge-morse-zeiten"),
        c.tr("vorsorge-morse-zeiten-text"),
    ));
    s.push_str(&quelle(
        c,
        &format!(
            "{} ({})",
            c.t.tr("vorsorge-morse-quelle"),
            c.t.tr("vorsorge-morse-quelle-url")
        ),
    ));
    s.push_str("</section>");
    s
}

/// Seite „Morsezeichen“; `richtung` ist `"morse"` für Morse → Text, sonst Text → Morse.
pub fn morse(c: &Ctx<'_>, text: &str, richtung: &str) -> String {
    let zu_morse = richtung != "morse";
    let text: String = text.chars().take(morse::MAX_ZEICHEN * 2).collect();
    let (kod, dek) = if zu_morse {
        (morse::zu_morse(&text), Dekodiert::default())
    } else {
        (Kodiert::default(), morse::zu_text(&text))
    };
    let h = format!(
        "{}{}<p class=\"einleitung kein-druck\">{}</p>\
<h2 class=\"kein-druck\">{}</h2>\
<form class=\"rechner kein-druck\" method=\"get\" action=\"{}\" data-sofort=\"morse-ergebnis\">\
<div class=\"formular\"><div class=\"feld breit\"><label for=\"m-text\">{}</label>\
<input type=\"text\" id=\"m-text\" name=\"text\" value=\"{}\" maxlength=\"{}\" autocomplete=\"off\" autocapitalize=\"off\" spellcheck=\"false\"></div>\
<div class=\"feld\"><label for=\"m-richtung\">{}</label><select id=\"m-richtung\" name=\"richtung\">\
<option value=\"text\"{}>{}</option><option value=\"morse\"{}>{}</option></select></div></div>\
<p class=\"neben\">{}</p><p class=\"neben\">{}</p>\
<p class=\"knoepfe ohne-js\"><button type=\"submit\" class=\"primary\">{}</button></p></form>\
{}{}{}\
<div class=\"unten kein-druck\"><p class=\"knoepfe\">{}</p></div><p class=\"stand nur-druck\">{}</p>",
        untermenue(c, "morse"),
        kopf(c, "vorsorge-morse-titel"),
        c.tr("vorsorge-morse-text"),
        c.tr("vorsorge-morse-umsetzer"),
        html(&c.url("/funk/morse")),
        c.tr("vorsorge-morse-feld"),
        html(&text),
        morse::MAX_ZEICHEN,
        c.tr("vorsorge-morse-richtung"),
        if zu_morse { " selected" } else { "" },
        c.tr("vorsorge-morse-zu-morse"),
        if zu_morse { "" } else { " selected" },
        c.tr("vorsorge-morse-zu-text"),
        c.tr("vorsorge-morse-hilfe-text"),
        c.tr("vorsorge-morse-hilfe-morse"),
        c.tr("vorsorge-morse-knopf"),
        morse_ergebnis(c, &text, zu_morse, &kod, &dek),
        trainer(c),
        morse_tabelle(c),
        drucken(c),
        c.stand_zeile(),
    );
    rahmen(c, &c.t.tr("vorsorge-morse-titel"), Bereich::Funk, &h)
}

// ---------------------------------------------------------------------------
// Frequenzen

fn fakten(c: &Ctx<'_>, name: &str) -> String {
    let mut s = format!(
        "<table class=\"tabelle fakten\"><thead><tr><th>{}</th><th>{}</th></tr></thead><tbody>",
        c.tr("vorsorge-freq-angabe"),
        c.tr("vorsorge-freq-wert")
    );
    for n in 1..=zeilenzahl(name) {
        let roh = c.t.tr(&format!("vorsorge-freq-{name}-{n}"));
        let (a, w) = roh.split_once('|').unwrap_or((&roh, ""));
        s.push_str(&format!(
            "<tr><td class=\"name\">{}</td><td>{}</td></tr>",
            html(a.trim()),
            html(w.trim())
        ));
    }
    s.push_str("</tbody></table>");
    s
}

fn kanalliste(titel: &str, start: usize, frequenzen: &[&str]) -> String {
    let mut s = format!(
        "<h3>{}</h3><ul class=\"morse-raster kanaele\">",
        html(titel)
    );
    for (i, f) in frequenzen.iter().enumerate() {
        s.push_str(&format!(
            "<li><span class=\"z\">{}</span><span class=\"wert\">{f}</span></li>",
            start + i
        ));
    }
    s.push_str("</ul>");
    s
}

fn abschnitt(c: &Ctx<'_>, name: &str, mitte: &str, quellen: &[String]) -> String {
    let mut s = format!(
        "<section class=\"freq\"><h2>{}</h2><p>{}</p>{}{mitte}",
        c.tr(&format!("vorsorge-freq-{name}-titel")),
        c.tr(&format!("vorsorge-freq-{name}-intro")),
        fakten(c, name),
    );
    for q in quellen {
        s.push_str(&quelle(c, q));
    }
    s.push_str("</section>");
    s
}

/// Seite „Frequenzen und Regeln“.
pub fn frequenzen(c: &Ctx<'_>) -> String {
    let t = |k: &str| c.t.tr(k);
    let mut h = format!(
        "{}{}<p class=\"einleitung\">{}</p>{}<div class=\"hinweis\"><p>{}</p><p>{}</p></div>",
        untermenue(c, "frequenzen"),
        kopf(c, "vorsorge-freq-titel"),
        c.tr("vorsorge-freq-text"),
        notruf(c),
        c.tr("vorsorge-freq-hinweis-recht"),
        c.tr("vorsorge-funk-aenderbar"),
    );
    h.push_str(&abschnitt(
        c,
        "pmr",
        &kanalliste(&t("vorsorge-freq-pmr-kanaele"), 1, &PMR_KANAELE),
        &[
            t("vorsorge-freq-pmr-quelle"),
            t("vorsorge-freq-pmr-quelle-kanaele"),
        ],
    ));
    h.push_str(&abschnitt(
        c,
        "cb",
        &format!(
            "{}<p class=\"neben\">{}</p>",
            kanalliste(&t("vorsorge-freq-cb-kanaele"), 1, &CB_KANAELE),
            c.tr("vorsorge-freq-cb-brauch")
        ),
        &[
            t("vorsorge-freq-cb-quelle"),
            t("vorsorge-freq-cb-quelle-brauch"),
        ],
    ));
    h.push_str(&abschnitt(
        c,
        "freenet",
        &format!(
            "{}<p class=\"neben\">{}</p>",
            kanalliste(&t("vorsorge-freq-freenet-kanaele"), 1, &FREENET_KANAELE),
            c.tr("vorsorge-freq-freenet-zaehlung")
        ),
        &[t("vorsorge-freq-freenet-quelle")],
    ));
    h.push_str(&abschnitt(c, "lpd", "", &[t("vorsorge-freq-lpd-quelle")]));
    h.push_str(&format!(
        "<section class=\"freq\"><h2>{}</h2><p>{}</p>{}</section>",
        c.tr("vorsorge-freq-ama-titel"),
        c.tr("vorsorge-freq-ama-text"),
        quelle(c, &t("vorsorge-freq-ama-quelle")),
    ));
    h.push_str(&format!(
        "<section class=\"freq\"><h2>{}</h2><p>{}</p></section>",
        c.tr("vorsorge-freq-radio-titel"),
        c.tr("vorsorge-freq-radio-text"),
    ));
    h.push_str(&format!(
        "<div class=\"unten kein-druck\"><p class=\"knoepfe\">{}</p></div><p class=\"stand nur-druck\">{}</p>",
        drucken(c),
        c.stand_zeile()
    ));
    rahmen(c, &c.t.tr("vorsorge-freq-titel"), Bereich::Funk, &h)
}
