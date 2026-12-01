//! Rundlauf: mit funkloch-zim schreiben, mit dem Leser von Funkloch Wiki lesen.
//!
//! Die Gegenprobe mit der Referenzimplementierung (libzim/zimcheck) steht in
//! docs/zim.md („ZIM schreiben“).

use funkloch_wiki::zim::{Archive, Target};
use funkloch_zim::{md5, ZimWriter};

fn beispiel(z: &mut ZimWriter) {
    z.add_article(
        "start",
        "Übersicht",
        "<!doctype html><title>Übersicht</title><a href=\"verbrennung\">Verbrennung</a>",
    );
    z.add_article(
        "verbrennung",
        "Verbrennung und Verbrühung",
        "<p>Kühlen.</p>",
    );
    z.add_article("stromausfall", "Stromausfall", "<p>Licht.</p>");
    z.add_article(
        "wiederbelebung",
        "Wiederbelebung Erwachsene",
        "<p>Drücken.</p>",
    );
    z.add_redirect("Herzdruckmassage", "Herzdruckmassage", "wiederbelebung");
    z.add_redirect("Blackout", "Blackout", "stromausfall");
    z.add_file("_res_/stil.css", "text/css", "body{font-size:120%}");
    z.add_file(
        "_res_/bild.png",
        "image/png",
        b"\x89PNG\r\n\x1a\nxyz".to_vec(),
    );
    z.add_metadata("Title", "Notfall-Test");
    z.add_metadata("Language", "deu");
    z.add_metadata("Creator", "Funkloch / Chaosinstitut");
    z.add_metadata("License", "CC BY 4.0");
    z.add_metadata_bytes("Illustration_48x48@1", "image/png", b"\x89PNG".to_vec());
    z.set_main_page("start");
}

fn schreiben(z: ZimWriter) -> (tempfile::TempDir, std::path::PathBuf, Vec<u8>) {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("t.zim");
    let bytes = z.finish().unwrap();
    std::fs::write(&p, &bytes).unwrap();
    (dir, p, bytes)
}

fn lesen(a: &Archive, path: &str) -> Vec<u8> {
    let i = a.find(b'C', path).unwrap().expect(path);
    let d = a.resolve(i).unwrap();
    a.content(&d).unwrap().to_vec(1 << 20).unwrap()
}

#[test]
fn leser_versteht_alles() {
    for komprimiert in [true, false] {
        let mut z = if komprimiert {
            ZimWriter::new()
        } else {
            ZimWriter::new().without_compression()
        };
        beispiel(&mut z);
        let (_d, p, bytes) = schreiben(z);
        let a = Archive::open(&p).unwrap();
        assert!(a.header().new_namespaces());
        assert_eq!(a.content_namespace(), b'C');

        // Hauptseite (Header und W/mainPage).
        let main = a.main_page().unwrap().unwrap();
        assert_eq!(main.path, "start");
        assert_eq!(a.mime(&main), "text/html");
        let w = a.find(b'W', "mainPage").unwrap().unwrap();
        assert_eq!(a.resolve(w).unwrap().path, "start");

        // Inhalte, Weiterleitungen, Metadaten.
        assert_eq!(lesen(&a, "stromausfall"), b"<p>Licht.</p>");
        assert_eq!(lesen(&a, "Blackout"), b"<p>Licht.</p>");
        assert_eq!(lesen(&a, "_res_/stil.css"), b"body{font-size:120%}");
        assert_eq!(&lesen(&a, "_res_/bild.png")[..4], b"\x89PNG");
        let r = a
            .dirent(a.find(b'C', "Herzdruckmassage").unwrap().unwrap())
            .unwrap();
        assert!(matches!(r.target, Target::Redirect(_)));
        assert_eq!(a.metadata("Title").as_deref(), Some("Notfall-Test"));
        assert_eq!(a.metadata("License").as_deref(), Some("CC BY 4.0"));
        assert_eq!(
            a.metadata_bytes("Illustration_48x48@1", 100).unwrap(),
            b"\x89PNG"
        );
        assert_eq!(
            a.metadata("Counter").as_deref(),
            Some("image/png=1;text/css=1;text/html=4")
        );
        assert_eq!(a.article_count(), Some(4));

        // Titelsuche (Präfix, Groß-/Kleinschreibung egal, Weiterleitungen).
        let titel = |q: &str| -> Vec<String> {
            a.title_search(q, 10)
                .unwrap()
                .into_iter()
                .map(|h| h.title)
                .collect()
        };
        assert_eq!(titel("verbr"), ["Verbrennung und Verbrühung"]);
        assert_eq!(titel("Herz"), ["Herzdruckmassage"]);
        assert_eq!(titel("blackout"), ["Blackout"]);
        assert_eq!(titel("über"), ["Übersicht"]);
        // CSS und Bilder sind keine Artikel.
        assert!(titel("_res_").is_empty());
        let hit = &a.title_search("Herzdruck", 1).unwrap()[0];
        assert_eq!(
            hit.redirect_to.as_deref(),
            Some("Wiederbelebung Erwachsene")
        );

        // MD5 am Ende stimmt.
        let pos = a.header().checksum_pos as usize;
        assert_eq!(pos + 16, bytes.len());
        assert_eq!(bytes[pos..], md5(&bytes[..pos]));
    }
}

#[test]
fn kleine_cluster_viele_cluster() {
    let mut z = ZimWriter::new().cluster_bytes(10);
    for i in 0..50 {
        z.add_article(
            &format!("s{i:02}"),
            &format!("Seite {i}"),
            format!("<p>{i}</p>"),
        );
    }
    z.set_main_page("s00");
    let (_d, p, _) = schreiben(z);
    let a = Archive::open(&p).unwrap();
    for i in 0..50 {
        assert_eq!(
            lesen(&a, &format!("s{i:02}")),
            format!("<p>{i}</p>").as_bytes()
        );
    }
}

#[test]
fn reproduzierbar() {
    let bau = || {
        let mut z = ZimWriter::new();
        beispiel(&mut z);
        z.finish().unwrap()
    };
    let (a, b) = (bau(), bau());
    assert_eq!(a, b);
    // Andere Inhalte → andere UUID.
    let mut z = ZimWriter::new();
    beispiel(&mut z);
    z.add_article("neu", "Neu", "x");
    let c = z.finish().unwrap();
    assert_ne!(a[8..24], c[8..24]);
}
