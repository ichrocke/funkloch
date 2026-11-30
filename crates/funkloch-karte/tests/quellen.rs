//! Eingebettete Fremddateien: Prüfsummen und Lizenztexte vollständig.

use std::path::Path;

use sha2::{Digest, Sha256};

#[derive(serde::Deserialize)]
struct Quellen {
    datei: Vec<Datei>,
}

#[derive(serde::Deserialize)]
struct Datei {
    pfad: String,
    groesse: u64,
    sha256: String,
    lizenz: String,
    herkunft: String,
}

fn assets() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets"))
}

#[test]
fn quellen_pruefsummen() {
    let text = std::fs::read_to_string(assets().join("QUELLEN.toml")).unwrap();
    let q: Quellen = toml::from_str(&text).unwrap();
    assert!(q.datei.len() >= 10);
    for d in &q.datei {
        let data = std::fs::read(assets().join(&d.pfad)).unwrap();
        assert_eq!(data.len() as u64, d.groesse, "{}", d.pfad);
        assert_eq!(hex::encode(Sha256::digest(&data)), d.sha256, "{}", d.pfad);
        assert!(!d.herkunft.is_empty());
        for bad in ["GPL", "proprietary"] {
            assert!(!d.lizenz.contains(bad), "{}: {}", d.pfad, d.lizenz);
        }
    }
    // Jede Datei unter assets/ ist erfasst.
    let mut stack = vec![assets().to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let rel = p
                .strip_prefix(assets())
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if matches!(
                rel.as_str(),
                "QUELLEN.toml" | "THIRD-PARTY.txt" | ".gitattributes"
            ) {
                continue;
            }
            assert!(
                q.datei.iter().any(|d| d.pfad == rel),
                "{rel} fehlt in QUELLEN.toml"
            );
        }
    }
}

#[test]
fn third_party_enthaelt_alle_lizenztexte() {
    let tp = std::fs::read_to_string(assets().join("THIRD-PARTY.txt")).unwrap();
    for f in [
        "maplibre-gl/LICENSE.txt",
        "pmtiles/LICENSE.txt",
        "pmtiles/LICENSE-fflate.txt",
        "schriften/OFL.txt",
    ] {
        let text = std::fs::read_to_string(assets().join(f)).unwrap();
        assert!(tp.contains(text.trim()), "{f} fehlt in THIRD-PARTY.txt");
    }
}
