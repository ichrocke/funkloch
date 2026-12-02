//! HTML des Bereichs „Garten“ (Regeln wie in `seiten.rs`): Monatsansicht und
//! Kalender. Beide Seiten sind Lesen-Seiten (GET), schreiben nichts und gehen
//! daher auch im Nur-Lesen-Modus. Alles ist als ENTWURF gekennzeichnet.

use crate::garten::{kalender, Kultur, Phase};
use crate::seiten::{drucken, entwurf, rahmen, Bereich, Ctx};
use crate::texte::html;

/// Monatsnamen aus den Texten (`vorsorge-monate`, mit Komma getrennt).
fn monatsnamen(c: &Ctx<'_>) -> Vec<String> {
    c.t.tr("vorsorge-monate")
        .split(',')
        .map(|s| s.trim().to_string())
        .collect()
}

/// Kurznamen der Monate (`vorsorge-monate-kurz`).
fn monatskurz(c: &Ctx<'_>) -> Vec<String> {
    c.t.tr("vorsorge-monate-kurz")
        .split(',')
        .map(|s| s.trim().to_string())
        .collect()
}

/// Monate einer Phase als Text: „März bis Mai, September“.
pub fn monatstext(c: &Ctx<'_>, k: &Kultur, phase: Phase) -> String {
    let namen = monatsnamen(c);
    let an: Vec<bool> = (1..=12).map(|m| k.hat(phase, m)).collect();
    if !an.iter().any(|b| *b) {
        return String::new();
    }
    let bis = c.t.tr("vorsorge-garten-bis");
    // Beginn eines Zeitraums: Monat an, Vormonat (zyklisch) aus.
    let mut teile = Vec::new();
    for i in 0..12 {
        if an[i] && !an[(i + 11) % 12] {
            let mut e = i;
            while an[(e + 1) % 12] && (e + 1) % 12 != i {
                e = (e + 1) % 12;
            }
            teile.push(if e == i {
                namen[i].clone()
            } else {
                format!("{} {bis} {}", namen[i], namen[e])
            });
        }
    }
    if teile.is_empty() {
        // Das ganze Jahr.
        return c.t.tr("vorsorge-garten-ganzjaehrig");
    }
    teile.join(", ")
}

/// Zeichen einer Phase (Buchstabe im Rahmen) mit Text für Vorleseprogramme.
fn marke(c: &Ctx<'_>, p: Phase) -> String {
    format!(
        "<span class=\"ph ph-{k}\" title=\"{t}\">{z}<span class=\"sr\"> {t}</span></span>",
        k = p.kennung(),
        t = c.tr(&format!("vorsorge-phase-kurz-{}", p.kennung())),
        z = p.zeichen(),
    )
}

/// Untermenü des Bereichs.
fn untermenue(c: &Ctx<'_>, aktiv: &str) -> String {
    let mut s = format!(
        "<nav class=\"unternav kein-druck\" aria-label=\"{}\">",
        c.tr("vorsorge-garten-nav-label")
    );
    for (name, pfad) in [("monat", "/garten"), ("kalender", "/garten/kalender")] {
        s.push_str(&format!(
            "<a href=\"{}\"{}>{}</a>",
            html(&c.url(pfad)),
            if name == aktiv {
                " aria-current=\"page\""
            } else {
                ""
            },
            c.tr(&format!("vorsorge-garten-nav-{name}")),
        ));
    }
    s.push_str("</nav>");
    s
}

fn kopf(c: &Ctx<'_>) -> String {
    format!("<h1>{} {}</h1>", c.tr("vorsorge-garten-titel"), entwurf(c))
}

/// Einordnung: Richtwerte, Klima, Saatguttüte (steht auch auf Papier).
fn einordnung(c: &Ctx<'_>) -> String {
    format!(
        "<div class=\"hinweis\"><p>{}</p></div>",
        c.tr("vorsorge-garten-richtwert")
    )
}

/// Legende der Zeichen.
fn legende(c: &Ctx<'_>) -> String {
    let mut s = format!(
        "<h2>{}</h2><ul class=\"legende\">",
        c.tr("vorsorge-garten-legende")
    );
    for p in Phase::ALLE {
        s.push_str(&format!(
            "<li>{} <strong>{}</strong> – {}</li>",
            marke(c, p),
            c.tr(&format!("vorsorge-phase-kurz-{}", p.kennung())),
            c.tr(&format!("vorsorge-phase-{}-text", p.kennung())),
        ));
    }
    s.push_str("</ul>");
    s
}

/// Quellenliste mit Abrufdatum, dazu der Satz zum Haltbarmachen.
fn quellen_und_haltbar(c: &Ctx<'_>) -> String {
    let mut s = format!(
        "<h2>{}</h2><p class=\"neben\">{}</p><ul class=\"quellen\">",
        c.tr("vorsorge-garten-quellen"),
        c.tr("vorsorge-garten-quellen-text"),
    );
    for (i, q) in kalender().quellen.iter().enumerate() {
        s.push_str(&format!(
            "<li><span class=\"nr\">[{}]</span> {} <span class=\"wert\">{}</span> <span class=\"neben\">{}</span></li>",
            i + 1,
            html(&q.name),
            html(&q.url),
            c.tr_args(
                "vorsorge-garten-abruf",
                &[("datum", funkloch_core::i18n::Arg::from(q.abruf.as_str()))]
            ),
        ));
    }
    s.push_str(&format!(
        "</ul><div class=\"hinweis\"><p>{}</p></div>",
        c.tr("vorsorge-garten-haltbar")
    ));
    s
}

// ---------------------------------------------------------------------------
// Dieser Monat

/// Das Ergebnis der Monatsansicht (wird bei „Sofort“ allein ausgetauscht).
fn monat_ergebnis(c: &Ctx<'_>, monat: u32) -> String {
    let namen = monatsnamen(c);
    let k = kalender();
    let mut s = format!(
        "<div id=\"garten-ergebnis\"><h2>{}</h2>",
        c.tr_args(
            "vorsorge-garten-im-monat",
            &[(
                "monat",
                funkloch_core::i18n::Arg::from(namen[(monat - 1) as usize].as_str())
            )]
        )
    );
    for p in Phase::ALLE {
        let liste = k.im_monat(p, monat);
        s.push_str(&format!(
            "<section class=\"phase\"><h3>{} {}</h3>",
            marke(c, p),
            c.tr(&format!("vorsorge-phase-{}", p.kennung())),
        ));
        if liste.is_empty() {
            s.push_str(&format!(
                "<p class=\"nichts\">{}</p>",
                c.tr("vorsorge-garten-nichts")
            ));
        } else {
            s.push_str("<ul class=\"namen\">");
            for kultur in liste {
                s.push_str(&format!("<li>{}</li>", html(&kultur.name)));
            }
            s.push_str("</ul>");
        }
        s.push_str("</section>");
    }
    s.push_str("</div>");
    s
}

/// „Was steht diesen Monat an?“: Monat wählbar, Vorgabe der heutige Monat.
pub fn monat(c: &Ctx<'_>, gewaehlt: Option<u32>) -> String {
    let monat = gewaehlt
        .filter(|m| (1..=12).contains(m))
        .unwrap_or(c.heute.monat);
    let mut optionen = String::new();
    for (i, n) in monatsnamen(c).iter().enumerate() {
        let nr = i as u32 + 1;
        optionen.push_str(&format!(
            "<option value=\"{nr}\"{}>{}</option>",
            if nr == monat { " selected" } else { "" },
            html(n)
        ));
    }
    let h = format!(
        "{}{}<p class=\"einleitung\">{}</p>{}\
<form class=\"rechner filter kein-druck\" method=\"get\" action=\"{}\" data-sofort=\"garten-ergebnis\">\
<div class=\"feld\"><label for=\"g-monat\">{}</label><select id=\"g-monat\" name=\"monat\">{optionen}</select></div>\
<p class=\"knoepfe ohne-js\"><button type=\"submit\" class=\"primary\">{}</button></p></form>\
{}{}{}\
<div class=\"unten kein-druck\"><p class=\"knoepfe\">{}</p></div><p class=\"stand nur-druck\">{}</p>",
        untermenue(c, "monat"),
        kopf(c),
        c.tr("vorsorge-garten-text"),
        einordnung(c),
        html(&c.url("/garten")),
        c.tr("vorsorge-garten-monat-feld"),
        c.tr("vorsorge-garten-anzeigen"),
        monat_ergebnis(c, monat),
        legende(c),
        quellen_und_haltbar(c),
        drucken(c),
        c.stand_zeile(),
    );
    rahmen(c, &c.t.tr("vorsorge-garten-titel"), Bereich::Garten, &h)
}

// ---------------------------------------------------------------------------
// Kalender

/// Tabelle Kulturen × Monate (breit) und Liste je Kultur (schmal).
pub fn kalender_seite(c: &Ctx<'_>) -> String {
    let k = kalender();
    let kurz = monatskurz(c);
    let namen = monatsnamen(c);
    let heute = c.heute.monat;

    let mut tabelle = String::from("<table class=\"garten-tabelle\"><thead><tr>");
    tabelle.push_str(&format!(
        "<th scope=\"col\" class=\"kultur\">{}</th>",
        c.tr("vorsorge-garten-spalte-kultur")
    ));
    for (i, n) in kurz.iter().enumerate() {
        let nr = i as u32 + 1;
        tabelle.push_str(&format!(
            "<th scope=\"col\" abbr=\"{}\"{}>{}</th>",
            html(&namen[i]),
            if nr == heute {
                " class=\"aktuell\" aria-current=\"date\""
            } else {
                ""
            },
            html(n)
        ));
    }
    tabelle.push_str("</tr></thead><tbody>");
    let mut liste = String::from("<div class=\"garten-liste\">");
    for kultur in &k.kulturen {
        tabelle.push_str(&format!(
            "<tr><th scope=\"row\" class=\"kultur\">{}</th>",
            html(&kultur.name)
        ));
        for m in 1..=12u32 {
            let phasen = kultur.phasen_im(m);
            let inhalt: String = phasen.iter().map(|p| marke(c, *p)).collect();
            tabelle.push_str(&format!(
                "<td{}>{inhalt}</td>",
                if m == heute { " class=\"aktuell\"" } else { "" }
            ));
        }
        tabelle.push_str("</tr>");

        liste.push_str(&format!(
            "<section class=\"garten-kultur\"><h3>{}</h3><dl>",
            html(&kultur.name)
        ));
        for p in Phase::ALLE {
            let t = monatstext(c, kultur, p);
            if !t.is_empty() {
                liste.push_str(&format!(
                    "<dt>{} {}</dt><dd>{}</dd>",
                    marke(c, p),
                    c.tr(&format!("vorsorge-phase-kurz-{}", p.kennung())),
                    html(&t),
                ));
            }
        }
        liste.push_str("</dl></section>");
    }
    tabelle.push_str("</tbody></table>");
    liste.push_str("</div>");

    let mut hinweise = format!(
        "<h2>{}</h2><ul class=\"zeilen hinweise\">",
        c.tr("vorsorge-garten-hinweise")
    );
    for kultur in &k.kulturen {
        // Nummern der Quellen, die für diese Kultur gelten (über alle Phasen).
        let nummern: Vec<String> = k
            .quellen
            .iter()
            .enumerate()
            .filter(|(_, q)| kultur.quellen.iter().any(|l| l.contains(&q.id)))
            .map(|(i, _)| format!("[{}]", i + 1))
            .collect();
        let hinweis = kultur.hinweis.as_deref().map(|t| format!("{} ", html(t)));
        hinweise.push_str(&format!(
            "<li><span class=\"name\">{}</span><span class=\"wert\">{}{} {}</span></li>",
            html(&kultur.name),
            hinweis.unwrap_or_default(),
            c.tr("vorsorge-garten-quellen-kurz"),
            nummern.join(" "),
        ));
    }
    hinweise.push_str("</ul>");

    let h = format!(
        "<div class=\"garten-seite\">{}{}<p class=\"einleitung\">{}</p>{}{}{tabelle}{liste}{}{}\
<div class=\"unten kein-druck\"><p class=\"knoepfe\">{}</p></div><p class=\"stand nur-druck\">{}</p></div>",
        untermenue(c, "kalender"),
        kopf(c),
        c.tr("vorsorge-garten-kalender-text"),
        einordnung(c),
        legende(c),
        hinweise,
        quellen_und_haltbar(c),
        drucken(c),
        c.stand_zeile(),
    );
    rahmen(
        c,
        &c.t.tr("vorsorge-garten-nav-kalender"),
        Bereich::Garten,
        &h,
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn monatstext_fasst_zusammen() {
        use crate::garten::{Kalender, Phase};
        use crate::seiten::Ctx;
        use crate::texte::Texts;
        let (t, _) = Texts::load("de");
        let c = Ctx {
            t: &t,
            basis: "",
            token: "x",
            nur_lesen: false,
            heute: crate::datum::Datum {
                jahr: 2026,
                monat: 12,
                tag: 1,
            },
        };
        let k = Kalender::lesen(
            "[[quelle]]\nid=\"a\"\nname=\"n\"\nurl=\"https://x\"\nabruf=\"02.12.2026\"\n\
[[kultur]]\nname=\"X\"\nernte={monate=\"11-12,1-3,5\",quellen=[\"a\"]}\n",
        )
        .unwrap();
        assert_eq!(
            super::monatstext(&c, &k.kulturen[0], Phase::Ernte),
            "Mai, November bis März"
        );
        assert_eq!(super::monatstext(&c, &k.kulturen[0], Phase::Aussaat), "");
    }
}
