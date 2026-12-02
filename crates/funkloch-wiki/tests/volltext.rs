//! Volltextsuche mit einem echten Xapian-Index: zur Testlaufzeit mit Xapian
//! erzeugt (wie libzim: Text ohne Akzente, Stemming, `data = C/<Pfad>`) und
//! als `X/fulltext/xapian` in ein Test-Archiv eingebettet.

#![cfg(feature = "volltext")]

mod common;

use std::path::Path;

use common::{article, file, sample_entries, write_zim, Entry, Kind, Options};
use funkloch_wiki::library::Library;
use funkloch_wiki::server::{App, Req};
use funkloch_wiki::snippet::html_to_text;
use funkloch_wiki::volltext::{normalize, State};

fn xapian() -> bool {
    if !funkloch_xapian::AVAILABLE {
        eprintln!("Xapian ist nicht eingebaut – Volltext-Tests übersprungen");
    }
    funkloch_xapian::AVAILABLE
}

/// Weitere Artikel mit Text, der nur im Artikel steht.
fn text_entries() -> Vec<Entry> {
    let mut e = vec![
        article(
            b'C',
            "Paris",
            "Paris",
            "<html><head><title>Paris</title></head><body><h1>Paris</h1>\
<table class=\"infobox\"><tr><td>Staat Frankreich</td></tr></table>\
<p>Paris ist die Hauptstadt von Frankreich und liegt an der Seine.</p></body></html>",
        ),
        article(
            b'C',
            "Photosynthese",
            "Photosynthese",
            "<html><body><p>Bei der Photosynthese wandeln Pflanzen mit Chlorophyll \
Lichtenergie in chemische Energie um.</p></body></html>",
        ),
        article(
            b'C',
            "Quastenflosser",
            "Quastenflosser",
            "<html><body><p>Der Quastenflosser gilt als lebendes Fossil. Das Wort \
Zwergquastenflosserei steht nur hier.</p></body></html>",
        ),
        article(
            b'C',
            "Muenze",
            "Münze",
            "<html><body><p>Eine Münze ist ein Zahlungsmittel. Viele Hauptstädte \
haben eine Münzstätte.</p></body></html>",
        ),
    ];
    // Viele Artikel mit einem gemeinsamen Wort (zum Blättern).
    for i in 0..30 {
        e.push(article(
            b'C',
            &format!("Leuchtturm_{i:02}"),
            &format!("Leuchtturm {i:02}"),
            &format!("<html><body><p>Ein Leuchtturm an der Küste, Nummer {i}.</p></body></html>"),
        ));
    }
    e
}

/// Index wie libzim aus den HTML-Artikeln des Archivs.
fn index_for(dir: &Path, entries: &[Entry], language: &str, data_with_ns: bool) -> Vec<u8> {
    let mut docs = Vec::new();
    for e in entries {
        if let Kind::Content { mime, data } = &e.kind {
            if e.ns == b'C' && mime == "text/html" {
                let text = normalize(&format!(
                    "{} {}",
                    e.title,
                    html_to_text(data, 100_000, false)
                ));
                let path = if data_with_ns {
                    format!("C/{}", e.path)
                } else {
                    e.path.clone()
                };
                docs.push((path, e.title.clone(), text));
            }
        }
    }
    let docs: Vec<funkloch_xapian::TestDoc<'_>> = docs
        .iter()
        .map(|(d, t, x)| funkloch_xapian::TestDoc {
            data: d,
            title: t,
            text: x,
        })
        .collect();
    let out = dir.join(format!("index-{language}-{data_with_ns}.glass"));
    let work = dir.join(format!("work-{language}-{data_with_ns}"));
    funkloch_xapian::build_test_index(
        &work,
        &out,
        language,
        funkloch_wiki::volltext::stemmer_language(language),
        &docs,
    )
    .unwrap();
    std::fs::read(&out).unwrap()
}

/// Schreibt ein Archiv mit Volltextindex (oder mit `index` als Indexdaten).
fn zim_with_index(dir: &Path, name: &str, title: &str, index: Option<Vec<u8>>) {
    let mut entries = sample_entries(true);
    entries.extend(text_entries());
    for e in entries.iter_mut() {
        if e.ns == b'M' && e.path == "Title" {
            e.kind = Kind::Content {
                mime: "text/plain".into(),
                data: title.as_bytes().to_vec(),
            };
        }
        if e.ns == b'M' && e.path == "Name" {
            e.kind = Kind::Content {
                mime: "text/plain".into(),
                data: name.as_bytes().to_vec(),
            };
        }
    }
    let index = index.unwrap_or_else(|| index_for(dir, &entries, "deu", true));
    entries.push(file(
        b'X',
        "fulltext/xapian",
        "application/octet-stream+xapian",
        &index,
    ));
    write_zim(
        &dir.join(format!("{name}.zim")),
        &entries,
        &Options::default(),
    );
}

fn get(app: &App, url: &str) -> (u16, String) {
    let r = app.handle(&Req {
        method: "GET",
        url,
        host: Some("127.0.0.1:4711"),
        ..Default::default()
    });
    (r.status, String::from_utf8(r.body.to_vec()).unwrap())
}

fn api(app: &App, url: &str) -> Vec<serde_json::Value> {
    let (status, body) = get(app, url);
    assert_eq!(status, 200, "{url}");
    serde_json::from_str::<serde_json::Value>(&body)
        .unwrap()
        .as_array()
        .unwrap()
        .clone()
}

fn one_archive() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    zim_with_index(dir.path(), "lexikon", "Lexikon", None);
    let lib = Library::open(&[dir.path().join("lexikon.zim")]);
    assert!(
        matches!(lib.books[0].fulltext, State::Ready(_)),
        "{:?}",
        lib.books[0].fulltext
    );
    (dir, App::new(lib, "de", 4711, false))
}

#[test]
fn search_page_shows_titles_and_text_hits() {
    if !xapian() {
        return;
    }
    let (_d, app) = one_archive();
    let (status, html) = get(&app, "/suche?q=Hauptstadt+von+Frankreich");
    assert_eq!(status, 200);
    assert!(html.contains("Im Text gefunden"), "{html}");
    assert!(html.contains(">Paris</a>"), "{html}");
    // Auszug aus dem Fließtext, nicht aus der Infobox; Suchwörter hervorgehoben.
    assert!(
        html.contains("<mark>Hauptstadt</mark> <mark>von</mark> <mark>Frankreich</mark>"),
        "{html}"
    );
    assert!(!html.contains("Staat Frankreich"), "{html}");
    // Stemming und Umlaute: „Hauptstädte“ findet „Hauptstadt“, „Münze“ auch „Münzstätte“.
    let (_, html) = get(&app, "/suche?q=hauptst%C3%A4dte&liste=1");
    assert!(
        html.contains(">Paris</a>") && html.contains(">Münze</a>"),
        "{html}"
    );
    let (_, html) = get(&app, "/suche?q=Hauptstaedte&liste=1");
    assert!(html.contains(">Münze</a>"), "ae statt ä: {html}");
    // Ein Wort, das nur im Text steht.
    let (_, html) = get(&app, "/suche?q=zwergquastenflosserei");
    assert!(html.contains(">Quastenflosser</a>"), "{html}");
    assert!(
        html.contains("<mark>Zwergquastenflosserei</mark>"),
        "{html}"
    );
    // Titel-Treffer stehen getrennt darüber.
    let (_, html) = get(&app, "/suche?q=Quastenflosser&liste=1");
    let titles = html.find("Artikel mit diesem Titel").unwrap();
    let text = html.find("Im Text gefunden").unwrap();
    assert!(titles < text);
    // Nicht alle Wörter gefunden → Treffer mit einigen, mit Hinweis.
    let (_, html) = get(&app, "/suche?q=Chlorophyll+Raumschiff");
    assert!(html.contains("Kein Artikel enthält alle Wörter"), "{html}");
    assert!(html.contains(">Photosynthese</a>"), "{html}");
    // Gar nichts gefunden.
    let (_, html) = get(&app, "/suche?q=xyzzyqq");
    assert!(html.contains("Kein Artikel enthält „xyzzyqq“"), "{html}");
}

#[test]
fn special_characters_are_not_query_syntax() {
    if !xapian() {
        return;
    }
    let (_d, app) = one_archive();
    for q in [
        "%22Paris",
        "Paris+AND+OR+NOT",
        "-Paris+%2B",
        "Pa*",
        "%28%28%28",
        "%5B%5D%7B%7D%3A%3B",
        "%3Cscript%3Ealert(1)%3C%2Fscript%3E",
        "%00Paris",
        "%E2%80%8B",
    ] {
        let (status, html) = get(&app, &format!("/suche?q={q}&liste=1"));
        assert_eq!(status, 200, "{q}");
        assert!(!html.contains("<script>alert"), "{q}");
        let _ = api(&app, &format!("/api/search?q={q}"));
    }
    let long = "Paris+".repeat(500);
    let (status, _) = get(&app, &format!("/suche?q={long}&liste=1"));
    assert_eq!(status, 200);
}

#[test]
fn paging_through_text_hits() {
    if !xapian() {
        return;
    }
    let (_d, app) = one_archive();
    let (_, p1) = get(&app, "/suche?q=leuchtturm+k%C3%BCste&liste=1");
    assert_eq!(p1.matches("class=\"snippet\"").count(), 20, "{p1}");
    assert!(p1.contains("Weitere Treffer"), "{p1}");
    assert!(p1.contains("seite=2"), "{p1}");
    let (_, p2) = get(&app, "/suche?q=leuchtturm+k%C3%BCste&liste=1&seite=2");
    assert_eq!(p2.matches("class=\"snippet\"").count(), 10, "{p2}");
    assert!(!p2.contains("Weitere Treffer") && p2.contains("Vorige Treffer"));
    assert!(!p2.contains("Artikel mit diesem Titel"));
    // Seiten 1 und 2 überschneiden sich nicht.
    for i in 0..30 {
        let t = format!(">Leuchtturm {i:02}</a>");
        assert!(p1.contains(&t) ^ p2.contains(&t), "{t}");
    }
    // Absurd hohe Seite: begrenzt, kein Fehler.
    let (status, _) = get(&app, "/suche?q=leuchtturm&liste=1&seite=999999999999");
    assert_eq!(status, 200);
    // Nur Titel.
    let (_, t) = get(&app, "/suche?q=leuchtturm&liste=1&nur=titel");
    assert!(!t.contains("Im Text gefunden") && t.contains(">Leuchtturm 00</a>"));
}

#[test]
fn api_search_returns_exact_title_then_text_hits() {
    if !xapian() {
        return;
    }
    let (_d, app) = one_archive();
    let list = api(&app, "/api/search?limit=5&q=Paris");
    assert_eq!(list[0]["title"], "Paris");
    assert_eq!(list[0]["url"], "/lesen/lexikon/Paris");
    let list = api(&app, "/api/search?limit=5&q=Lichtenergie");
    assert_eq!(list[0]["title"], "Photosynthese");
    let s = list[0]["snippet"].as_str().unwrap();
    assert!(s.contains("Lichtenergie") && !s.contains('<'), "{s}");
    for v in &list {
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["art", "snippet", "title", "url"]);
        assert_eq!(v["art"], "artikel");
    }
    // Höchstens limit Treffer, keine doppelten.
    let list = api(&app, "/api/search?limit=7&q=leuchtturm");
    assert_eq!(list.len(), 7);
    let mut urls: Vec<&str> = list.iter().map(|v| v["url"].as_str().unwrap()).collect();
    urls.sort();
    urls.dedup();
    assert_eq!(urls.len(), 7);
    // Vorschläge beim Tippen: nur Titel.
    let list = api(&app, "/api/search?nur=titel&q=Lichtenergie");
    assert!(list.is_empty());
}

#[test]
fn two_archives_are_searched_together() {
    if !xapian() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    zim_with_index(dir.path(), "erstes", "Erstes Lexikon", None);
    zim_with_index(dir.path(), "zweites", "Zweites Lexikon", None);
    let app = App::new(
        Library::open(&[dir.path().to_path_buf()]),
        "de",
        4711,
        false,
    );
    let (_, html) = get(&app, "/suche?q=Lichtenergie");
    assert!(html.contains("/lesen/erstes/Photosynthese"), "{html}");
    assert!(html.contains("/lesen/zweites/Photosynthese"), "{html}");
    assert!(html.contains("Erstes Lexikon") && html.contains("Zweites Lexikon"));
    // Nur ein Archiv.
    let (_, html) = get(&app, "/suche?q=Lichtenergie&archiv=zweites");
    assert!(!html.contains("/lesen/erstes/Photosynthese"), "{html}");
}

#[test]
fn old_index_data_without_namespace() {
    if !xapian() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut entries = sample_entries(true);
    entries.extend(text_entries());
    let index = index_for(dir.path(), &entries, "deu", false);
    zim_with_index(dir.path(), "alt", "Alt", Some(index));
    let app = App::new(
        Library::open(&[dir.path().to_path_buf()]),
        "de",
        4711,
        false,
    );
    let list = api(&app, "/api/search?q=Lichtenergie");
    assert_eq!(list[0]["url"], "/lesen/alt/Photosynthese");
}

#[test]
fn damaged_index_falls_back_to_title_search() {
    if !xapian() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    // Müll statt Index.
    zim_with_index(dir.path(), "muell", "Müll", Some(vec![0x5A; 64 * 1024]));
    // Echter Index, aber abgeschnitten.
    let mut entries = sample_entries(true);
    entries.extend(text_entries());
    let mut index = index_for(dir.path(), &entries, "deu", true);
    index.truncate(index.len() / 2);
    zim_with_index(dir.path(), "halb", "Halb", Some(index));
    // Echter Index mit zerstörten Blöcken in der Mitte.
    let mut index = index_for(dir.path(), &entries, "deu", true);
    let n = index.len();
    for b in &mut index[n / 3..n / 3 + 8192.min(n / 3)] {
        *b = !*b;
    }
    zim_with_index(dir.path(), "kaputt", "Kaputt", Some(index));
    // Zerstörte Blöcke weiter hinten (fallen erst beim Suchen auf).
    for (name, at) in [("spaet1", 2), ("spaet2", 3), ("spaet3", 4)] {
        let mut index = index_for(dir.path(), &entries, "deu", true);
        let n = index.len();
        let start = n * at / 5;
        for b in &mut index[start..(start + 8192).min(n)] {
            *b = b.wrapping_mul(31).wrapping_add(7);
        }
        zim_with_index(dir.path(), name, name, Some(index));
    }

    let lib = Library::open(&[dir.path().to_path_buf()]);
    assert_eq!(lib.books.len(), 6);
    for b in &lib.books {
        eprintln!("{}: {:?}", b.id, b.fulltext);
    }
    let muell = lib.book("muell").unwrap();
    assert!(matches!(muell.fulltext, State::Broken(_)));
    let app = App::new(lib, "de", 4711, false);
    // Keine Panik, Seite antwortet; Titel werden weiter gefunden.
    for q in ["Paris", "Lichtenergie", "leuchtturm+kueste", "Hauptstadt"] {
        let (status, html) = get(&app, &format!("/suche?q={q}&liste=1"));
        assert_eq!(status, 200, "{q}");
        assert!(html.contains("</main>"), "{q}");
        let _ = api(&app, &format!("/api/search?q={q}"));
    }
    let (_, html) = get(&app, "/suche?q=Paris&liste=1&archiv=muell");
    assert!(html.contains(">Paris</a>"), "{html}");
    assert!(
        html.contains("Suchindex des Archivs lässt sich nicht lesen"),
        "{html}"
    );
    let (_, home) = get(&app, "/");
    assert!(home.contains("Suchindex nicht lesbar"));
}

#[test]
fn archive_without_index_keeps_title_search() {
    let dir = tempfile::tempdir().unwrap();
    common::sample_zim(&dir.path().join("a.zim"), &Options::default());
    let lib = Library::open(&[dir.path().to_path_buf()]);
    assert!(matches!(lib.books[0].fulltext, State::NoIndex));
    let app = App::new(lib, "de", 4711, false);
    let (_, html) = get(&app, "/suche?q=ber");
    assert!(!html.contains("Im Text gefunden"));
    assert!(html.contains("fehlt diesem Archiv der Suchindex"), "{html}");
    let list = api(&app, "/api/search?q=ber");
    assert_eq!(list.len(), 3);
}

#[test]
fn base_path_in_fulltext_results() {
    if !xapian() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    zim_with_index(dir.path(), "lexikon", "Lexikon", None);
    let app = App::new(
        Library::open(&[dir.path().to_path_buf()]),
        "de",
        4711,
        false,
    )
    .with_base_path("/wiki");
    let (_, html) = get(&app, "/suche?q=leuchtturm&liste=1");
    for (attr, quote) in [("href=\"", '"'), ("src=\"", '"'), ("action=\"", '"')] {
        let mut rest = html.as_str();
        while let Some(p) = rest.find(attr) {
            rest = &rest[p + attr.len()..];
            let end = rest.find(quote).unwrap();
            let a = &rest[..end];
            assert!(
                a.starts_with("/wiki/") || a.starts_with('#'),
                "ohne Präfix: {a}"
            );
        }
    }
    assert!(
        html.contains("/wiki/suche?q=leuchtturm&amp;liste=1&amp;seite=2"),
        "{html}"
    );
    let list = api(&app, "/api/search?q=Lichtenergie");
    assert_eq!(list[0]["url"], "/wiki/lesen/lexikon/Photosynthese");
    let (_, lic) = get(&app, "/lizenz");
    assert!(lic.contains("GPL") && lic.contains("/wiki/_/LICENSE-GPL.txt"));
    let (status, gpl) = get(&app, "/_/LICENSE-GPL.txt");
    assert_eq!(status, 200);
    assert!(gpl.contains("GNU GENERAL PUBLIC LICENSE"));
}
