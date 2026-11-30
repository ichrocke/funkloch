//! Tests des ZIM-Lesers mit zur Laufzeit erzeugten Archiven.

mod common;

use common::{sample_zim, Comp, Options};
use funkloch_wiki::zim::{Archive, Target, ZimError};

fn open(o: &Options) -> (tempfile::TempDir, Archive) {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("test.zim");
    sample_zim(&p, o);
    let a = Archive::open(&p).unwrap();
    (dir, a)
}

fn read(a: &Archive, ns: u8, path: &str) -> Vec<u8> {
    let i = a.find(ns, path).unwrap().expect(path);
    let d = a.resolve(i).unwrap();
    a.content(&d).unwrap().to_vec(1 << 20).unwrap()
}

#[test]
fn reads_all_variants() {
    for new_ns in [true, false] {
        for comp in [Comp::None, Comp::Zstd, Comp::Xz] {
            for extended in [false, true] {
                let o = Options {
                    new_ns,
                    comp,
                    extended,
                    ..Default::default()
                };
                let (_d, a) = open(&o);
                let ns = a.content_namespace();
                assert_eq!(ns, if new_ns { b'C' } else { b'A' }, "{o:?}");
                assert_eq!(a.header().new_namespaces(), new_ns);
                let berlin = String::from_utf8(read(&a, ns, "Berlin")).unwrap();
                assert!(berlin.contains("Hauptstadt"), "{o:?}");
                let img_ns = if new_ns { b'C' } else { b'I' };
                let img_path = if new_ns { "_res_/bild.png" } else { "bild.png" };
                assert_eq!(&read(&a, img_ns, img_path)[..4], b"\x89PNG");
                assert_eq!(a.metadata("Title").as_deref(), Some("Testlexikon"));
                assert_eq!(a.metadata("Language").as_deref(), Some("deu"));
                assert!(a.metadata("Fehlt").is_none());
                let main = a.main_page().unwrap().unwrap();
                assert_eq!(main.path, "Start");
                assert_eq!(a.mime(&main), "text/html");
            }
        }
    }
}

#[test]
fn uncompressed_blob_is_read_from_file_with_ranges() {
    let (_d, a) = open(&Options::default());
    let i = a.find(b'C', "_res_/bild.png").unwrap().unwrap();
    let d = a.dirent(i).unwrap();
    let blob = a.content(&d).unwrap();
    assert!(matches!(blob, funkloch_wiki::zim::Blob::File { .. }));
    assert_eq!(blob.len(), 14);
    let mut part = Vec::new();
    std::io::Read::read_to_end(&mut blob.reader(1, 4), &mut part).unwrap();
    assert_eq!(part, b"PNG");
    // Bereich über das Ende hinaus wird begrenzt.
    let mut tail = Vec::new();
    std::io::Read::read_to_end(&mut blob.reader(12, 100), &mut tail).unwrap();
    assert_eq!(tail, [9, 10]);
}

#[test]
fn redirects_resolve() {
    let (_d, a) = open(&Options::default());
    let i = a.find(b'C', "BRD").unwrap().unwrap();
    let d = a.dirent(i).unwrap();
    assert!(d.is_redirect());
    let t = a.resolve(i).unwrap();
    assert_eq!(t.path, "Deutschland");
    assert!(matches!(t.target, Target::Content { .. }));
    assert!(a.content(&d).is_err());
}

#[test]
fn title_search_prefix_case_and_umlauts() {
    for (v1, header) in [(true, false), (false, true), (true, true)] {
        let o = Options {
            v1_listing: v1,
            header_titles: header,
            ..Default::default()
        };
        let (_d, a) = open(&o);
        assert!(a.has_title_index());
        let titles = |q: &str| -> Vec<String> {
            a.title_search(q, 20)
                .unwrap()
                .into_iter()
                .map(|h| h.title)
                .collect()
        };
        assert_eq!(titles("Ber"), ["Berlin", "Berliner Mauer", "Bern"], "{o:?}");
        assert_eq!(titles("ber"), ["Berlin", "Berliner Mauer", "Bern"]);
        assert_eq!(titles("BERLIN"), ["Berlin", "Berliner Mauer"]);
        assert_eq!(titles("ärz"), ["Ärzte"]);
        assert_eq!(titles("Ä"), ["Äpfel", "Ärzte"]);
        assert_eq!(titles("mün"), ["München"]);
        assert_eq!(titles("hauptstadt_deutsch"), ["Hauptstadt Deutschlands"]);
        assert!(titles("Xylophon").is_empty());
        assert!(titles("").is_empty());
        // Keine Bilder oder Metadaten in den Treffern.
        assert!(titles("_res_").is_empty());
        let hits = a.title_search("berlin", 20).unwrap();
        assert!(hits[0].exact);
        assert_eq!(a.title_search("Ber", 2).unwrap().len(), 2);
        let brd = a.title_search("BRD", 5).unwrap();
        assert_eq!(brd[0].redirect_to.as_deref(), Some("Deutschland"));
    }
}

#[test]
fn random_article_is_an_article() {
    let (_d, a) = open(&Options::default());
    for seed in 1..50u64 {
        let d = a
            .random_article(seed.wrapping_mul(0x9E37_79B9))
            .unwrap()
            .unwrap();
        assert_eq!(d.namespace, b'C');
        assert_eq!(a.mime(&d), "text/html");
    }
}

#[test]
fn article_count_from_listing() {
    let (_d, a) = open(&Options::default());
    // 9 Artikel + 2 Weiterleitungen in der v1-Liste (ohne M/Counter).
    assert_eq!(a.article_count(), Some(11));
}

#[test]
fn not_a_zim_and_too_small() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("x.zim");
    std::fs::write(&p, b"hallo").unwrap();
    assert!(matches!(Archive::open(&p), Err(ZimError::Corrupt(_))));
    std::fs::write(&p, vec![0u8; 200]).unwrap();
    assert!(matches!(Archive::open(&p), Err(ZimError::NotZim)));
    assert!(matches!(
        Archive::open(dir.path().join("fehlt.zim")),
        Err(ZimError::Io(_))
    ));
}

/// Jede Verkürzung und viele veränderte Bytes: Fehler ja, Panik nie.
#[test]
fn damaged_files_never_panic() {
    let dir = tempfile::tempdir().unwrap();
    let good = dir.path().join("gut.zim");
    for comp in [Comp::Zstd, Comp::Xz, Comp::None] {
        sample_zim(
            &good,
            &Options {
                comp,
                ..Default::default()
            },
        );
        let bytes = std::fs::read(&good).unwrap();
        let bad = dir.path().join("kaputt.zim");
        let exercise = |data: &[u8]| {
            std::fs::write(&bad, data).unwrap();
            if let Ok(a) = Archive::open(&bad) {
                for i in 0..a.entry_count() {
                    if let Ok(d) = a.dirent(i) {
                        if let Ok(r) = a.resolve(d.index) {
                            if let Ok(b) = a.content(&r) {
                                let _ = b.to_vec(1 << 20);
                            }
                        }
                    }
                }
                let _ = a.title_search("Ber", 10);
                let _ = a.random_article(42);
                let _ = a.main_page();
                let _ = a.metadata("Title");
            }
        };
        for cut in (0..bytes.len()).step_by(7) {
            exercise(&bytes[..cut]);
        }
        for pos in 0..bytes.len() {
            if pos % 3 != 0 {
                continue;
            }
            let mut d = bytes.clone();
            d[pos] ^= 0xFF;
            exercise(&d);
        }
    }
}

#[test]
fn bzip2_cluster_is_reported_as_too_old() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("alt.zim");
    sample_zim(
        &p,
        &Options {
            comp: Comp::None,
            v1_listing: false,
            ..Default::default()
        },
    );
    // Info-Byte des ersten Clusters auf bzip2 (3) setzen.
    let mut bytes = std::fs::read(&p).unwrap();
    let cptr = u64::from_le_bytes(bytes[48..56].try_into().unwrap()) as usize;
    let c0 = u64::from_le_bytes(bytes[cptr..cptr + 8].try_into().unwrap()) as usize;
    bytes[c0] = 0x03;
    std::fs::write(&p, bytes).unwrap();
    let a = Archive::open(&p).unwrap();
    let i = a.find(b'C', "Berlin").unwrap().unwrap();
    let d = a.dirent(i).unwrap();
    let err = a.content(&d).err().unwrap();
    assert!(matches!(err, ZimError::TooOld(_)));
    assert_eq!(err.key(), "zim-error-too-old");
}
