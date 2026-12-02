//! HTML der beiden Rechner (Regeln wie in `seiten.rs`). Hier wird nichts
//! ausgerechnet, was nicht aus `rechnen.rs` kommt; jede Zahl steht mit ihrer
//! Rechnung da („So wurde gerechnet“).

use funkloch_core::i18n::Arg;

use crate::listen::MAX_TEXT;
use crate::rechnen::{self, Geraet, WasserEingabe};
use crate::seiten::{datei_unlesbar, drucken, meldung, rahmen, Bereich, Ctx};
use crate::texte::html;
use crate::vorrat::Eintrag;
use crate::zahl;

/// Ein Zahlenfeld eines Rechners: der Text, wie er im Feld steht, und der
/// gelesene Wert.
#[derive(Debug, Clone, PartialEq)]
pub struct Eingabe {
    /// Text im Feld.
    pub text: String,
    /// Gelesener Wert; `None`, wenn das Feld leer oder falsch ist.
    pub wert: Option<f64>,
    /// Steht etwas im Feld, das keine brauchbare Zahl ist?
    pub falsch: bool,
}

impl Eingabe {
    /// Liest ein Feld der Abfrage. Fehlt es ganz (erster Aufruf der Seite),
    /// gilt der Richtwert `standard`. Werte über `max` gelten als falsch.
    pub fn lesen(roh: Option<&str>, standard: Option<f64>, max: f64) -> Self {
        match roh.map(str::trim) {
            None => Eingabe {
                text: standard.map(|s| zahl::text(s, 3)).unwrap_or_default(),
                wert: standard,
                falsch: false,
            },
            Some("") => Eingabe {
                text: String::new(),
                wert: None,
                falsch: false,
            },
            Some(s) => {
                let wert = zahl::lesen(s).filter(|z| *z <= max);
                Eingabe {
                    text: s.chars().take(20).collect(),
                    falsch: wert.is_none(),
                    wert,
                }
            }
        }
    }
}

/// Marke eines Zahlenfelds.
#[derive(Clone, Copy)]
enum Marke {
    /// Keine Marke.
    Keine,
    /// Richtwert, durch eine amtliche Quelle belegt.
    Richtwert,
    /// Eigene Annahme ohne amtliche Quelle.
    Annahme,
}

/// Ein Zahlenfeld mit Beschriftung und der Marke „Richtwert“ oder „Annahme“.
fn zahlfeld(c: &Ctx<'_>, name: &str, e: &Eingabe, marke: Marke) -> String {
    let marke = match marke {
        Marke::Keine => String::new(),
        Marke::Richtwert => format!(
            " <span class=\"marke\">{}</span>",
            c.tr("vorsorge-richtwert")
        ),
        Marke::Annahme => format!(" <span class=\"marke\">{}</span>", c.tr("vorsorge-annahme")),
    };
    format!(
        "<div class=\"feld{}\"><label for=\"r-{name}\">{}{marke}</label>\
<input type=\"text\" inputmode=\"decimal\" id=\"r-{name}\" name=\"{name}\" value=\"{}\" maxlength=\"20\" autocomplete=\"off\"{}></div>",
        if e.falsch { " falsch" } else { "" },
        c.tr(&format!("vorsorge-rechner-{name}")),
        html(&e.text),
        if e.falsch { " aria-invalid=\"true\"" } else { "" },
    )
}

/// Eine Zeile der Rechnung: links wofür, rechts die Rechnung mit Ergebnis.
fn zeile(name: &str, rechnung: &str) -> String {
    format!(
        "<li><span class=\"name\">{name}</span><span class=\"wert\">{}</span></li>",
        html(rechnung)
    )
}

/// Hervorgehobenes Ergebnis.
fn ergebnis_zahl(wert: &str, text: &str) -> String {
    format!(
        "<p class=\"ergebnis\"><span class=\"zahl\">{}</span> <span>{text}</span></p>",
        html(wert)
    )
}

fn l(z: f64) -> String {
    format!("{} l", zahl::kurz(z))
}

// ---------------------------------------------------------------------------
// Wasser

/// Felder des Wasser-Rechners.
pub struct WasserFelder {
    /// Personen.
    pub personen: Eingabe,
    /// Tage.
    pub tage: Eingabe,
    /// Liter je Person und Tag: Trinken und Kochen.
    pub trinken: Eingabe,
    /// Liter je Person und Tag: Hygiene.
    pub hygiene: Eingabe,
}

/// Was die Vorratsliste zum Wasser sagt.
pub enum WasserVorrat<'a> {
    /// Die Vorratsdatei lässt sich nicht lesen.
    Unlesbar,
    /// Einträge der Kategorie „Wasser“.
    Liste {
        /// Summe der Einträge in Litern oder Millilitern.
        liter: f64,
        /// Zahl der mitgerechneten Einträge.
        gezaehlt: usize,
        /// Einträge mit anderer Einheit (nicht mitgerechnet).
        andere: Vec<&'a Eintrag>,
    },
}

fn wasser_ergebnis(c: &Ctx<'_>, f: &WasserFelder, vorrat: &WasserVorrat<'_>) -> String {
    let mut h = String::from("<div id=\"wasser-ergebnis\">");
    let felder = [&f.personen, &f.tage, &f.trinken, &f.hygiene];
    let (Some(personen), Some(tage), Some(trinken), Some(hygiene)) =
        (f.personen.wert, f.tage.wert, f.trinken.wert, f.hygiene.wert)
    else {
        let schluessel = if felder.iter().any(|e| e.falsch) {
            "vorsorge-fehler-zahl"
        } else {
            "vorsorge-rechner-unvollstaendig"
        };
        h.push_str(&meldung(&c.t.tr(schluessel), true));
        h.push_str("</div>");
        return h;
    };
    let b = rechnen::wasser(WasserEingabe {
        personen,
        tage,
        trinken,
        hygiene,
    });
    let z = zahl::kurz;
    h.push_str(&format!(
        "<h2>{}</h2>{}<h3>{}</h3><ul class=\"zeilen rechnung\">{}{}{}</ul>",
        c.tr("vorsorge-wasser-bedarf"),
        ergebnis_zahl(
            &l(b.gesamt),
            &c.tr_args(
                "vorsorge-wasser-bedarf-text",
                &[
                    ("personen", Arg::from(z(personen))),
                    ("personen_anzahl", angezeigt(personen)),
                    ("tage", Arg::from(z(tage))),
                    ("tage_anzahl", angezeigt(tage))
                ]
            )
        ),
        c.tr("vorsorge-rechnung"),
        zeile(
            &c.tr("vorsorge-rechner-trinken"),
            &format!(
                "{} × {} × {} = {}",
                z(personen),
                z(tage),
                l(trinken),
                l(b.trinken)
            )
        ),
        zeile(
            &c.tr("vorsorge-rechner-hygiene"),
            &format!(
                "{} × {} × {} = {}",
                z(personen),
                z(tage),
                l(hygiene),
                l(b.hygiene)
            )
        ),
        zeile(
            &c.tr("vorsorge-wasser-zusammen"),
            &format!("{} + {} = {}", l(b.trinken), l(b.hygiene), l(b.gesamt))
        ),
    ));
    h.push_str(&format!(
        "<p class=\"neben\">{}</p>",
        c.tr("vorsorge-wasser-rechnung-text")
    ));

    h.push_str(&format!("<h2>{}</h2>", c.tr("vorsorge-wasser-vergleich")));
    match vorrat {
        WasserVorrat::Unlesbar => {
            h.push_str(&meldung(&c.t.tr("vorsorge-wasser-vorrat-unlesbar"), true));
        }
        WasserVorrat::Liste {
            gezaehlt: 0,
            andere,
            ..
        } if andere.is_empty() => {
            h.push_str(&format!(
                "<p>{} <a class=\"kein-druck\" href=\"{}\">{}</a></p>",
                c.tr("vorsorge-wasser-kein-vorrat"),
                html(&c.url("/vorrat")),
                c.tr("vorsorge-zu-den-vorraeten"),
            ));
        }
        WasserVorrat::Liste {
            liter,
            gezaehlt,
            andere,
        } => {
            let v = rechnen::wasser_vergleich(&b, *liter);
            let urteil = if v.fehlt > 0.0 {
                ergebnis_zahl(&l(v.fehlt), &c.tr("vorsorge-wasser-fehlt"))
            } else {
                ergebnis_zahl(&l(v.uebrig), &c.tr("vorsorge-wasser-reicht"))
            };
            h.push_str(&urteil);
            h.push_str(&format!(
                "<h3>{}</h3><ul class=\"zeilen rechnung\">{}",
                c.tr("vorsorge-rechnung"),
                zeile(
                    &c.tr_args(
                        "vorsorge-wasser-im-vorrat",
                        &[("anzahl", Arg::from(*gezaehlt))]
                    ),
                    &l(*liter)
                ),
            ));
            if v.fehlt > 0.0 {
                h.push_str(&zeile(
                    &c.tr("vorsorge-wasser-fehlt-zeile"),
                    &format!("{} − {} = {}", l(b.gesamt), l(*liter), l(v.fehlt)),
                ));
            } else {
                h.push_str(&zeile(
                    &c.tr("vorsorge-wasser-reicht-zeile"),
                    &format!("{} − {} = {}", l(*liter), l(b.gesamt), l(v.uebrig)),
                ));
            }
            let tage_text = |t: f64| einheit(c, "vorsorge-tage", t);
            if let Some(t) = v.tage {
                h.push_str(&zeile(
                    &c.tr("vorsorge-wasser-reichweite"),
                    &format!("{} ÷ {} = {}", l(*liter), l(b.je_tag), tage_text(t)),
                ));
            }
            if let Some(t) = v.tage_trinken.filter(|_| hygiene > 0.0) {
                h.push_str(&zeile(
                    &c.tr("vorsorge-wasser-reichweite-trinken"),
                    &format!("{} ÷ {} = {}", l(*liter), l(b.trinken_je_tag), tage_text(t)),
                ));
            }
            h.push_str("</ul>");
            if !andere.is_empty() {
                let namen: Vec<String> = andere
                    .iter()
                    .map(|e| format!("{} ({} {})", e.name, zahl::text(e.menge, 3), e.einheit))
                    .collect();
                h.push_str(&format!(
                    "<p class=\"neben\">{} {}</p>",
                    c.tr("vorsorge-wasser-andere"),
                    html(&namen.join(", "))
                ));
            }
        }
    }
    h.push_str("</div>");
    h
}

/// Der Wasser-Rechner.
pub fn wasser(c: &Ctx<'_>, f: &WasserFelder, vorrat: &WasserVorrat<'_>) -> String {
    let h = format!(
        "<h1>{}</h1><p class=\"einleitung\">{}</p>\
<form class=\"rechner kein-druck\" method=\"get\" action=\"{}\" data-sofort=\"wasser-ergebnis\">\
<div class=\"formular\">{}{}{}{}</div>\
<p class=\"knoepfe ohne-js\"><button type=\"submit\" class=\"primary\">{}</button></p></form>\
{}\
<div class=\"hinweis\"><p>{}</p><p>{}</p></div>\
<p class=\"quelle neben\">{}</p>\
<div class=\"unten kein-druck\"><p class=\"knoepfe\">{}</p></div><p class=\"stand nur-druck\">{}</p>",
        c.tr("vorsorge-bereich-wasser"),
        c.tr("vorsorge-wasser-text"),
        html(&c.url("/wasser")),
        zahlfeld(c, "personen", &f.personen, Marke::Keine),
        zahlfeld(c, "tage", &f.tage, Marke::Richtwert),
        zahlfeld(c, "trinken", &f.trinken, Marke::Richtwert),
        zahlfeld(c, "hygiene", &f.hygiene, Marke::Annahme),
        c.tr("vorsorge-rechnen"),
        wasser_ergebnis(c, f, vorrat),
        c.tr("vorsorge-wasser-richtwert-text"),
        c.tr("vorsorge-wasser-abkochen"),
        c.tr("vorsorge-wasser-quellen"),
        drucken(c),
        c.stand_zeile(),
    );
    rahmen(c, &c.t.tr("vorsorge-bereich-wasser"), Bereich::Wasser, &h)
}

// ---------------------------------------------------------------------------
// Energie

/// Felder des Energie-Rechners.
pub struct EnergieFelder {
    /// Akku: Kapazität in Wattstunden.
    pub wh: Eingabe,
    /// Akku: Kapazität in Milliamperestunden.
    pub mah: Eingabe,
    /// Akku: Spannung in Volt (zur mAh-Angabe).
    pub volt: Eingabe,
    /// Abschlag für Verluste in Prozent.
    pub abschlag: Eingabe,
    /// Stromerzeuger: Tankinhalt in Litern.
    pub tank: Eingabe,
    /// Stromerzeuger: Verbrauch in Litern je Stunde.
    pub verbrauch: Eingabe,
    /// Stromerzeuger: Betrieb in Stunden je Tag.
    pub betrieb: Eingabe,
}

impl EnergieFelder {
    fn alle(&self) -> [(&'static str, &Eingabe); 7] {
        [
            ("wh", &self.wh),
            ("mah", &self.mah),
            ("volt", &self.volt),
            ("abschlag", &self.abschlag),
            ("tank", &self.tank),
            ("verbrauch", &self.verbrauch),
            ("betrieb", &self.betrieb),
        ]
    }

    /// Die Felder als Abfrage (`wh=…&mah=…`), um nach dem Speichern eines
    /// Geräts mit denselben Eingaben zurückzukommen.
    pub fn abfrage(&self) -> String {
        self.alle()
            .iter()
            .map(|(n, e)| format!("{n}={}", crate::texte::kodieren(&e.text)))
            .collect::<Vec<_>>()
            .join("&")
    }
}

/// Die Geräteliste, wie die Seite sie braucht.
pub enum Geraete<'a> {
    /// Die Datei lässt sich nicht lesen (mit Grund).
    Unlesbar(&'a str),
    /// Die Geräte.
    Liste(&'a [Geraet]),
}

/// Zahl mit Einheit in der richtigen Einzahl oder Mehrzahl („1 Tag“, „1,5 Tage“).
/// `anzahl` wählt die Form, `text` ist die Zahl, wie man sie im Deutschen schreibt.
fn einheit(c: &Ctx<'_>, schluessel: &str, wert: f64) -> String {
    c.t.tr_args(
        schluessel,
        &[
            ("anzahl", angezeigt(wert)),
            ("text", Arg::from(zahl::kurz(wert))),
        ],
    )
}

/// Der Wert so gerundet, wie er angezeigt wird: 1,004 steht als „1“ da und
/// bekommt darum auch die Einzahl.
fn angezeigt(wert: f64) -> Arg {
    Arg::Num(zahl::kurz(wert).replace(',', ".").parse().unwrap_or(wert))
}

fn wh(z: f64) -> String {
    format!("{} Wh", zahl::kurz(z))
}

fn energie_ergebnis(c: &Ctx<'_>, bedarf: Option<f64>, f: &EnergieFelder) -> String {
    let mut h = String::from("<div id=\"energie-ergebnis\">");
    if f.alle().iter().any(|(_, e)| e.falsch) {
        h.push_str(&meldung(&c.t.tr("vorsorge-fehler-zahl"), true));
    }
    let z = zahl::kurz;
    let tage_text = |t: f64| einheit(c, "vorsorge-tage", t);
    let stunden_text = |s: f64| einheit(c, "vorsorge-stunden", s);

    // Akku oder Powerbank
    h.push_str(&format!("<h2>{}</h2>", c.tr("vorsorge-energie-akku")));
    let kapazitaet = match (f.wh.wert, f.mah.wert, f.volt.wert) {
        (Some(w), _, _) => Some((w, None)),
        (None, Some(mah), Some(volt)) => Some((rechnen::wh_aus_mah(mah, volt), Some((mah, volt)))),
        _ => None,
    };
    match kapazitaet {
        None => h.push_str(&format!(
            "<p class=\"nichts\">{}</p>",
            c.tr("vorsorge-energie-akku-leer")
        )),
        Some((kap, aus_mah)) => {
            let abschlag = f.abschlag.wert.unwrap_or(0.0).clamp(0.0, 100.0);
            let nutzbar = rechnen::nutzbar(kap, abschlag);
            let mut zeilen = String::new();
            if let Some((mah, volt)) = aus_mah {
                zeilen.push_str(&zeile(
                    &c.tr("vorsorge-energie-kapazitaet"),
                    &format!("{} mAh × {} V ÷ 1000 = {}", z(mah), z(volt), wh(kap)),
                ));
            } else {
                zeilen.push_str(&zeile(&c.tr("vorsorge-energie-kapazitaet"), &wh(kap)));
            }
            zeilen.push_str(&zeile(
                &c.tr("vorsorge-energie-nutzbar"),
                &format!("{} − {} % = {}", wh(kap), z(abschlag), wh(nutzbar)),
            ));
            match bedarf.and_then(|b| rechnen::teilen(nutzbar, b).map(|t| (b, t))) {
                Some((b, tage)) => {
                    h.push_str(&ergebnis_zahl(
                        &tage_text(tage),
                        &c.tr("vorsorge-energie-reicht"),
                    ));
                    zeilen.push_str(&zeile(
                        &c.tr("vorsorge-energie-reichweite"),
                        &format!(
                            "{} ÷ {} = {}",
                            wh(nutzbar),
                            c.t.tr_args("vorsorge-wh-je-tag", &[("wh", Arg::from(z(b)))]),
                            tage_text(tage)
                        ),
                    ));
                }
                None => {
                    h.push_str(&ergebnis_zahl(
                        &wh(nutzbar),
                        &c.tr("vorsorge-energie-nutzbar-text"),
                    ));
                    h.push_str(&format!(
                        "<p class=\"neben\">{}</p>",
                        c.tr("vorsorge-energie-ohne-geraete")
                    ));
                }
            }
            h.push_str(&format!(
                "<h3>{}</h3><ul class=\"zeilen rechnung\">{zeilen}</ul>",
                c.tr("vorsorge-rechnung")
            ));
            if f.wh.wert.is_some() && f.mah.wert.is_some() {
                h.push_str(&format!(
                    "<p class=\"neben\">{}</p>",
                    c.tr("vorsorge-energie-wh-vorrang")
                ));
            }
        }
    }

    // Stromerzeuger
    h.push_str(&format!("<h2>{}</h2>", c.tr("vorsorge-energie-erzeuger")));
    let laufzeit = match (f.tank.wert, f.verbrauch.wert) {
        (Some(tank), Some(verbrauch)) => {
            rechnen::laufzeit_stunden(tank, verbrauch).map(|s| (tank, verbrauch, s))
        }
        _ => None,
    };
    match laufzeit {
        None => h.push_str(&format!(
            "<p class=\"nichts\">{}</p>",
            c.tr("vorsorge-energie-erzeuger-leer")
        )),
        Some((tank, verbrauch, stunden)) => {
            h.push_str(&ergebnis_zahl(
                &stunden_text(stunden),
                &c.tr("vorsorge-energie-laufzeit-text"),
            ));
            let mut zeilen = zeile(
                &c.tr("vorsorge-energie-laufzeit"),
                &format!(
                    "{} ÷ {} l je Stunde = {}",
                    l(tank),
                    z(verbrauch),
                    stunden_text(stunden)
                ),
            );
            if let Some((betrieb, tage)) = f
                .betrieb
                .wert
                .and_then(|b| rechnen::teilen(stunden, b).map(|t| (b, t)))
            {
                zeilen.push_str(&zeile(
                    &c.tr("vorsorge-energie-erzeuger-tage"),
                    &format!(
                        "{} ÷ {} = {}",
                        stunden_text(stunden),
                        einheit(c, "vorsorge-stunden-je-tag", betrieb),
                        tage_text(tage)
                    ),
                ));
            }
            h.push_str(&format!(
                "<h3>{}</h3><ul class=\"zeilen rechnung\">{zeilen}</ul>",
                c.tr("vorsorge-rechnung")
            ));
        }
    }
    h.push_str("</div>");
    h
}

/// Der Energie-Rechner.
pub fn energie(
    c: &Ctx<'_>,
    geraete: &Geraete<'_>,
    f: &EnergieFelder,
    hinweis: Option<(&str, bool)>,
) -> String {
    let mut h = format!(
        "<h1>{}</h1><p class=\"einleitung\">{}</p>",
        c.tr("vorsorge-bereich-energie"),
        c.tr("vorsorge-energie-text"),
    );
    if let Some((m, warn)) = hinweis {
        h.push_str(&meldung(m, warn));
    }
    let abfrage = format!(
        "<input type=\"hidden\" name=\"abfrage\" value=\"{}\">",
        html(&f.abfrage())
    );

    // Geräte
    h.push_str(&format!("<h2>{}</h2>", c.tr("vorsorge-energie-geraete")));
    let mut bedarf = None;
    match geraete {
        Geraete::Unlesbar(grund) => {
            h.push_str(&datei_unlesbar(c, Some(crate::energie::DATEI), grund));
        }
        Geraete::Liste(liste) => {
            if liste.is_empty() {
                h.push_str(&format!(
                    "<p class=\"nichts\">{}</p>",
                    c.tr("vorsorge-energie-geraete-leer")
                ));
            } else {
                let summe = rechnen::wh_je_tag(liste);
                bedarf = Some(summe);
                let z = zahl::kurz;
                h.push_str(&format!(
                    "<table class=\"tabelle\"><thead><tr><th>{}</th><th class=\"rechts\">{}</th><th class=\"rechts\">{}</th><th class=\"rechts\">{}</th>{}</tr></thead><tbody>",
                    c.tr("vorsorge-energie-geraet"),
                    c.tr("vorsorge-energie-watt"),
                    c.tr("vorsorge-energie-stunden"),
                    c.tr("vorsorge-energie-wh"),
                    if c.nur_lesen { "" } else { "<th class=\"kein-druck\"></th>" },
                ));
                for (nr, g) in liste.iter().enumerate() {
                    let entfernen = if c.nur_lesen {
                        String::new()
                    } else {
                        format!(
                            "<td class=\"kein-druck aktion\"><a class=\"link entfernen\" href=\"{}\" aria-label=\"{}\">{}</a></td>",
                            html(&c.url(&format!("/energie/geraet/{nr}/loeschen?{}", f.abfrage()))),
                            c.tr_args("vorsorge-entfernen-label", &[("punkt", Arg::from(g.name.as_str()))]),
                            c.tr("vorsorge-entfernen"),
                        )
                    };
                    h.push_str(&format!(
                        "<tr><td class=\"name\">{}</td><td class=\"wert rechts\" data-spalte=\"{}\">{} W</td><td class=\"wert rechts\" data-spalte=\"{}\">{} h</td><td class=\"wert rechts\" data-spalte=\"{}\">{} × {} = {}</td>{entfernen}</tr>",
                        html(&g.name),
                        c.tr("vorsorge-energie-watt"),
                        z(g.watt),
                        c.tr("vorsorge-energie-stunden"),
                        z(g.stunden),
                        c.tr("vorsorge-energie-wh"),
                        z(g.watt),
                        z(g.stunden),
                        wh(g.wh_je_tag()),
                    ));
                }
                h.push_str(&format!(
                    "</tbody></table>{}",
                    ergebnis_zahl(&wh(summe), &c.tr("vorsorge-energie-bedarf-text")),
                ));
            }
            if !c.nur_lesen {
                h.push_str(&format!(
                    "<form class=\"eintrag kein-druck\" method=\"post\" action=\"{}\">{}{abfrage}\
<div class=\"formular drei\">\
<div class=\"feld\"><label for=\"g-name\">{}</label><input type=\"text\" id=\"g-name\" name=\"name\" maxlength=\"{MAX_TEXT}\" required autocomplete=\"off\"></div>\
<div class=\"feld\"><label for=\"g-watt\">{}</label><input type=\"text\" inputmode=\"decimal\" id=\"g-watt\" name=\"watt\" maxlength=\"20\" required autocomplete=\"off\"></div>\
<div class=\"feld\"><label for=\"g-stunden\">{}</label><input type=\"text\" inputmode=\"decimal\" id=\"g-stunden\" name=\"stunden\" maxlength=\"20\" required autocomplete=\"off\"></div>\
</div><p class=\"knoepfe\"><button type=\"submit\">{}</button><span class=\"neben\">{}</span></p></form>",
                    html(&c.url("/energie/geraet")),
                    c.token_feld(),
                    c.tr("vorsorge-energie-geraet"),
                    c.tr("vorsorge-energie-watt"),
                    c.tr("vorsorge-energie-stunden"),
                    c.tr("vorsorge-energie-geraet-neu"),
                    c.tr("vorsorge-energie-watt-hilfe"),
                ));
            }
        }
    }

    // Akku und Stromerzeuger: Eingaben
    h.push_str(&format!(
        "<form class=\"rechner kein-druck\" method=\"get\" action=\"{}\" data-sofort=\"energie-ergebnis\">\
<h2>{}</h2><div class=\"formular\">{}{}{}{}</div><p class=\"neben\">{}</p>\
<h2>{}</h2><div class=\"formular drei\">{}{}{}</div>\
<p class=\"knoepfe ohne-js\"><button type=\"submit\" class=\"primary\">{}</button></p></form>",
        html(&c.url("/energie")),
        c.tr("vorsorge-energie-eingabe-akku"),
        zahlfeld(c, "wh", &f.wh, Marke::Keine),
        zahlfeld(c, "abschlag", &f.abschlag, Marke::Annahme),
        zahlfeld(c, "mah", &f.mah, Marke::Keine),
        zahlfeld(c, "volt", &f.volt, Marke::Annahme),
        c.tr("vorsorge-energie-mah-hilfe"),
        c.tr("vorsorge-energie-eingabe-erzeuger"),
        zahlfeld(c, "tank", &f.tank, Marke::Keine),
        zahlfeld(c, "verbrauch", &f.verbrauch, Marke::Keine),
        zahlfeld(c, "betrieb", &f.betrieb, Marke::Keine),
        c.tr("vorsorge-rechnen"),
    ));
    h.push_str(&energie_ergebnis(c, bedarf, f));
    h.push_str(&format!(
        "<div class=\"hinweis\"><p>{}</p><p>{}</p></div>\
<p class=\"quelle neben\">{}</p>\
<div class=\"unten kein-druck\"><p class=\"knoepfe\">{}</p><p class=\"neben\">{} <span class=\"wert\">{}</span></p></div><p class=\"stand nur-druck\">{}</p>",
        c.tr("vorsorge-energie-verluste"),
        c.tr("vorsorge-energie-erzeuger-hinweis"),
        c.tr("vorsorge-energie-quellen"),
        drucken(c),
        c.tr("vorsorge-datei"),
        crate::energie::DATEI,
        c.stand_zeile(),
    ));
    rahmen(c, &c.t.tr("vorsorge-bereich-energie"), Bereich::Energie, &h)
}
