//! Titel-Treffer mehrerer Archive: Ein kleines Archiv (z. B. das
//! Notfall-Paket) geht zwischen Wikipedia-Titeln nicht unter.

mod common;

use common::{article, file, sample_entries, write_zim, Options};
use funkloch_wiki::library::Library;
use funkloch_wiki::server::{App, Req};

#[test]
fn small_archive_titles_come_first() {
    let dir = tempfile::tempdir().unwrap();
    // Großes Archiv: viele Titel, die mit „Herz“ und „Strom“ beginnen.
    let mut big = sample_entries(true);
    for i in 0..60 {
        big.push(article(
            b'C',
            &format!("Herz_{i:02}"),
            &format!("Herz {i:02}"),
            "<p>x</p>",
        ));
        big.push(article(
            b'C',
            &format!("Strom_{i:02}"),
            &format!("Strom {i:02}"),
            "<p>x</p>",
        ));
    }
    write_zim(&dir.path().join("gross.zim"), &big, &Options::default());
    // Kleines Archiv (ohne Volltextindex, wie das Notfall-Paket).
    let small = vec![
        article(b'C', "Start", "Start", "<p>Notfall</p>"),
        article(b'C', "Herzstillstand", "Herzstillstand", "<p>Drücken</p>"),
        article(b'C', "Stromausfall", "Stromausfall", "<p>Licht</p>"),
        file(b'M', "Title", "text/plain", b"Notfall"),
        file(b'M', "Name", "text/plain", b"notfall_de"),
        file(b'M', "Language", "text/plain", b"deu"),
    ];
    write_zim(&dir.path().join("notfall.zim"), &small, &Options::default());
    let app = App::new(
        Library::open(&[dir.path().to_path_buf()]),
        "de",
        4711,
        false,
    );
    for (q, want) in [("Herz", "Herzstillstand"), ("Strom", "Stromausfall")] {
        for url in [
            format!("/api/search?nur=titel&limit=20&q={q}"),
            format!("/api/search?limit=20&q={q}"),
            format!("/suche?q={q}&liste=1"),
        ] {
            let r = app.handle(&Req {
                method: "GET",
                url: &url,
                host: Some("127.0.0.1:4711"),
                ..Default::default()
            });
            let body = String::from_utf8(r.body.to_vec()).unwrap();
            if url.starts_with("/suche") {
                // Unter den ersten zwei Treffern der Liste.
                let first: Vec<&str> = body.split("<li><a ").skip(1).take(2).collect();
                assert!(first.iter().any(|l| l.contains(want)), "{url}: {first:?}");
                continue;
            }
            let v: serde_json::Value = serde_json::from_str(&body).unwrap();
            let titles: Vec<&str> = v
                .as_array()
                .unwrap()
                .iter()
                .map(|h| h["title"].as_str().unwrap())
                .collect();
            assert!(titles[..2].contains(&want), "{url}: {titles:?}");
        }
    }
}
