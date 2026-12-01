//! Eingebettete Schriften: Größe, Prüfsumme und Lizenz wie in `QUELLEN.toml`.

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

fn dir() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/schriften"))
}

#[test]
fn schriften_pruefsummen() {
    let text = std::fs::read_to_string(dir().join("QUELLEN.toml")).unwrap();
    let q: Quellen = toml::from_str(&text).unwrap();
    for d in &q.datei {
        let data = std::fs::read(dir().join(&d.pfad)).unwrap();
        assert_eq!(data.len() as u64, d.groesse, "{}", d.pfad);
        assert_eq!(hex::encode(Sha256::digest(&data)), d.sha256, "{}", d.pfad);
        assert_eq!(d.lizenz, "OFL-1.1", "{}", d.pfad);
        assert!(!d.herkunft.is_empty());
    }
    // Jede Datei im Ordner ist erfasst.
    for e in std::fs::read_dir(dir()).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().into_owned();
        if name == "QUELLEN.toml" {
            continue;
        }
        assert!(
            q.datei.iter().any(|d| d.pfad == name),
            "{name} fehlt in QUELLEN.toml"
        );
    }
}
