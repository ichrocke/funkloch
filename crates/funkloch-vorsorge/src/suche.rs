//! Suche für `GET /api/search` (Format Version 1, siehe `docs/suche.md`).
//!
//! Durchsucht, umlauttolerant und mit allen Wörtern (`funkloch_core::suche`):
//!
//! - Checklisten (Titel und Zeilen; `art` `checkliste`, `url` `/liste/<id>`),
//! - Vorräte (Name, Kategorie, Ort, Notiz; `art` `vorrat`, `url` `/vorrat`),
//! - Geräte im Energie-Rechner (`art` `geraet`, `url` `/energie`),
//! - die Seiten des Bereichs Funk samt Stichwörtern wie PMR446, CB, Freenet, ICAO
//!   (`art` `funk`, `url` `/funk/…`),
//! - Kulturen im Garten-Kalender (`art` `garten`, `url` `/garten/kalender`).
//!
//! Es wird nur gelesen. Nicht lesbare Dateien (`Unlesbar`, kein UTF-8 …) fehlen
//! einfach in den Treffern; Fehlermeldungen gehören auf die Seiten, nicht in die Suche.

use funkloch_core::suche::{kuerzen, Anfrage, MAX_TITEL};

use crate::ablage::Ablage;
use crate::garten::{self, Phase};
use crate::listen::Zeile;
use crate::texte::{kodieren, Texts};
use crate::{energie, vorrat, zahl};

/// Ein Treffer; `pfad` ist ein Pfad ohne Rechner, noch ohne Präfix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Treffer {
    /// Titel (Klartext).
    pub title: String,
    /// Auszug (Klartext, darf leer sein).
    pub snippet: String,
    /// Pfad innerhalb des Moduls (ohne `--base-path`).
    pub pfad: String,
    /// Art des Treffers.
    pub art: &'static str,
    /// Passt schon der Titel? Solche Treffer stehen vor den übrigen.
    titel_passt: bool,
}

/// Seiten des Bereichs Funk: (Pfad, Titel-Schlüssel, Text-Schlüssel, Stichwörter).
/// Die Stichwörter nennen, was auf den Seiten in Tabellen steht.
const FUNK: &[(&str, &str, &str, &str)] = &[
    (
        "/funk",
        "vorsorge-funk-titel",
        "vorsorge-funk-text",
        "Funkgerät Notruf Handy",
    ),
    (
        "/funk/buchstabieren",
        "vorsorge-buch-titel",
        "vorsorge-buch-text",
        "Buchstabiertafel Alphabet ICAO DIN 5009 NATO Alfa Bravo",
    ),
    (
        "/funk/morse",
        "vorsorge-morse-titel",
        "vorsorge-morse-text",
        "Morsecode Morsealphabet SOS Punkt Strich",
    ),
    (
        "/funk/frequenzen",
        "vorsorge-freq-titel",
        "vorsorge-freq-text",
        "Frequenz Frequenzen Kanal Kanäle PMR PMR446 CB CB-Funk Freenet LPD LPD433 \
         Amateurfunk Bundesnetzagentur MHz",
    ),
];

/// Monate als Bereich schreiben: `Mär–Mai` oder, bei mehreren Stücken, `Mär–Mai, Okt`.
fn monate_text(monate: &[bool; 12], namen: &[&str]) -> String {
    let mut teile = Vec::new();
    let mut i = 0;
    while i < 12 {
        if !monate[i] {
            i += 1;
            continue;
        }
        let von = i;
        while i + 1 < 12 && monate[i + 1] {
            i += 1;
        }
        let name = |m: usize| namen.get(m).copied().unwrap_or("");
        teile.push(if von == i {
            name(von).to_string()
        } else {
            format!("{}–{}", name(von), name(i))
        });
        i += 1;
    }
    teile.join(", ")
}

/// Nimmt einen Treffer auf, wenn alle Wörter in Titel und Text vorkommen.
fn neu(
    out: &mut Vec<Treffer>,
    a: &Anfrage,
    titel: &str,
    text: &str,
    pfad: String,
    art: &'static str,
) {
    if !a.passt(&format!("{titel}\n{text}")) {
        return;
    }
    out.push(Treffer {
        title: kuerzen(titel, MAX_TITEL),
        snippet: a.auszug(text),
        pfad,
        art,
        titel_passt: a.passt(titel),
    });
}

/// Sucht in allen Quellen, Treffer mit passendem Titel zuerst, sonst in der
/// Reihenfolge Checklisten, Vorräte, Geräte, Funk, Garten; höchstens `max`.
/// Leere Anfrage → keine Treffer.
pub fn suchen(ablage: &Ablage, t: &Texts, q: &str, max: usize) -> Vec<Treffer> {
    let Some(a) = Anfrage::neu(q) else {
        return Vec::new();
    };
    let mut out: Vec<Treffer> = Vec::new();

    // Checklisten: Titel und alle Zeilen.
    for e in ablage.listen() {
        let text = match ablage.liste_lesen(&e.id) {
            Ok(l) => l
                .liste
                .zeilen
                .iter()
                .filter_map(|z| match z {
                    Zeile::Punkt { text, .. } => Some(text.as_str()),
                    Zeile::Sonst(s) if s.starts_with("# ") => None,
                    Zeile::Sonst(s) => Some(s.trim()),
                })
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n"),
            Err(_) => String::new(),
        };
        neu(
            &mut out,
            &a,
            &e.titel,
            &text,
            format!("/liste/{}", kodieren(&e.id)),
            "checkliste",
        );
    }

    // Vorräte.
    if let Ok((v, _)) = vorrat::laden(ablage) {
        for e in &v.eintraege {
            let menge = format!("{} {}", zahl::kurz(e.menge), e.einheit);
            let teile = [menge.trim(), &e.kategorie, &e.ort, &e.notiz];
            let text = teile
                .iter()
                .filter(|s| !s.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" · ");
            neu(&mut out, &a, &e.name, &text, "/vorrat".into(), "vorrat");
        }
    }

    // Geräte des Energie-Rechners.
    if let Ok((geraete, _)) = energie::laden(ablage) {
        for g in &geraete {
            let text = format!("{} W · {} h", zahl::kurz(g.watt), zahl::kurz(g.stunden));
            neu(&mut out, &a, &g.name, &text, "/energie".into(), "geraet");
        }
    }

    // Funk: feste Seiten.
    for (pfad, titel, text, stichwoerter) in FUNK {
        let text = t.tr(text);
        // Die Stichwörter zählen für den Treffer, stehen aber nicht im Auszug.
        let ganz = format!("{text}\n{stichwoerter}");
        let titel = t.tr(titel);
        if a.passt(&format!("{titel}\n{ganz}")) {
            out.push(Treffer {
                title: kuerzen(&titel, MAX_TITEL),
                snippet: if a.stelle(&text).is_some() {
                    a.auszug(&text)
                } else {
                    kuerzen(&text, 90)
                },
                pfad: (*pfad).into(),
                art: "funk",
                titel_passt: a.passt(&titel) || a.passt(stichwoerter),
            });
        }
    }

    // Garten: Kulturen mit Aussaat- und Erntezeit.
    let namen: Vec<String> = t
        .tr("vorsorge-suche-monate")
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let namen: Vec<&str> = namen.iter().map(String::as_str).collect();
    for k in &garten::kalender().kulturen {
        let mut teile = Vec::new();
        for (phase, schluessel) in [
            (Phase::Aussaat, "vorsorge-suche-aussaat"),
            (Phase::Ernte, "vorsorge-suche-ernte"),
        ] {
            let m = monate_text(&k.monate[phase as usize], &namen);
            if !m.is_empty() {
                teile.push(format!("{} {m}", t.tr(schluessel)));
            }
        }
        let mut text = teile.join(" · ");
        if let Some(h) = &k.hinweis {
            text = format!("{text}\n{h}");
        }
        neu(
            &mut out,
            &a,
            &k.name,
            &text,
            "/garten/kalender".into(),
            "garten",
        );
    }

    // Titeltreffer zuerst (stabil: sonst bleibt die Reihenfolge der Quellen).
    out.sort_by_key(|h| !h.titel_passt);
    out.truncate(max);
    out
}
