//! Bettet die Web-Oberfläche ein: MapLibre, pmtiles.js, Schriften und die
//! eigenen Dateien aus `web/` werden beim Bauen mit gzip vorkomprimiert und
//! als Tabelle (`assets.rs` im `OUT_DIR`) ins Programm übernommen.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

const JS: &str = "text/javascript; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
const WOFF2: &str = "font/woff2";
const TXT: &str = "text/plain; charset=utf-8";
const PBF: &str = "application/x-protobuf";

fn main() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-changed=web");

    // (Adresse ohne führenden Schrägstrich, Quelldatei, Medientyp)
    let mut files: Vec<(String, PathBuf, &str)> = vec![
        (
            "static/maplibre-gl.mjs".into(),
            dir.join("assets/maplibre-gl/maplibre-gl.mjs"),
            JS,
        ),
        (
            "static/maplibre-gl-worker.mjs".into(),
            dir.join("assets/maplibre-gl/maplibre-gl-worker.mjs"),
            JS,
        ),
        (
            "static/maplibre-gl.css".into(),
            dir.join("assets/maplibre-gl/maplibre-gl.css"),
            CSS,
        ),
        (
            "static/pmtiles.js".into(),
            dir.join("assets/pmtiles/pmtiles.js"),
            JS,
        ),
        ("static/app.js".into(), dir.join("web/app.js"), JS),
        ("static/app.css".into(), dir.join("web/app.css"), CSS),
    ];

    // Schriften der Oberfläche (WOFF2) und ihre Lizenztexte, unter static/oberflaeche/.
    // (Nicht zu verwechseln mit den Kartenschriften unten.)
    for (name, src, mime) in [
        ("barlow-400.woff2", "barlow-latin-400-normal.woff2", WOFF2),
        ("barlow-500.woff2", "barlow-latin-500-normal.woff2", WOFF2),
        ("barlow-600.woff2", "barlow-latin-600-normal.woff2", WOFF2),
        (
            "barlow-condensed-600.woff2",
            "barlow-condensed-latin-600-normal.woff2",
            WOFF2,
        ),
        (
            "barlow-condensed-700.woff2",
            "barlow-condensed-latin-700-normal.woff2",
            WOFF2,
        ),
        (
            "jetbrains-mono-400.woff2",
            "jetbrains-mono-latin-400-normal.woff2",
            WOFF2,
        ),
        ("OFL-Barlow.txt", "OFL-Barlow.txt", TXT),
        ("OFL-JetBrainsMono.txt", "OFL-JetBrainsMono.txt", TXT),
    ] {
        files.push((
            format!("static/oberflaeche/{name}"),
            dir.join("assets/oberflaeche").join(src),
            mime,
        ));
    }

    // Schriften: assets/schriften/<Schriftname>/<von>-<bis>.pbf
    let fonts = dir.join("assets/schriften");
    let mut stacks: Vec<_> = std::fs::read_dir(&fonts)
        .expect("assets/schriften lesen")
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    stacks.sort();
    for stack in stacks {
        let name = stack.file_name().unwrap().to_string_lossy().into_owned();
        let mut ranges: Vec<_> = std::fs::read_dir(&stack)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "pbf"))
            .collect();
        ranges.sort();
        for r in ranges {
            let file = r.file_name().unwrap().to_string_lossy().into_owned();
            files.push((format!("schriften/{name}/{file}"), r, PBF));
        }
    }

    let mut table = String::from("pub static ASSETS: &[Asset] = &[\n");
    for (i, (path, src, mime)) in files.iter().enumerate() {
        let raw = std::fs::read(src).unwrap_or_else(|e| panic!("{}: {e}", src.display()));
        let gz_path = out.join(format!("asset-{i}.gz"));
        write_gzip(&gz_path, &raw);
        writeln!(
            table,
            "    Asset {{ path: {path:?}, mime: {mime:?}, gz: include_bytes!({gz:?}), len: {len}, etag: \"\\\"{hash:016x}\\\"\" }},",
            gz = gz_path.display().to_string(),
            len = raw.len(),
            hash = fnv1a(&raw),
        )
        .unwrap();
    }
    table.push_str("];\n");
    std::fs::write(out.join("assets.rs"), table).unwrap();
}

fn write_gzip(path: &Path, data: &[u8]) {
    let file = std::fs::File::create(path).unwrap();
    let mut enc = flate2::write::GzEncoder::new(file, flate2::Compression::best());
    enc.write_all(data).unwrap();
    enc.finish().unwrap();
}

/// Kurzer Fingerabdruck für das ETag (keine Sicherheitsfunktion).
fn fnv1a(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in data {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}
