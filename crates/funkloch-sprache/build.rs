//! Schutz für das Feature `tts`: Der Crate `sherpa-onnx-sys` lädt ohne
//! `SHERPA_ONNX_LIB_DIR` fertige Bibliotheken von GitHub – ohne Prüfsumme.
//! Wir verlangen deshalb die Variable (gesetzt von
//! `packaging/sprache/sherpa-holen.sh`, SHA-256 aus `pins.sh`) und brechen
//! sonst mit einer verständlichen Meldung ab. Ohne Feature passiert nichts.

fn main() {
    println!("cargo:rerun-if-env-changed=SHERPA_ONNX_LIB_DIR");
    if std::env::var_os("CARGO_FEATURE_TTS").is_none() {
        return;
    }
    match std::env::var_os("SHERPA_ONNX_LIB_DIR") {
        Some(d) if std::path::Path::new(&d).is_dir() => {}
        _ => panic!(
            "\n\nfunkloch-sprache: Das Feature „tts“ braucht SHERPA_ONNX_LIB_DIR.\n\
             Bibliotheken mit geprüfter SHA-256 holen und dann bauen:\n\
             \x20 packaging/sprache/sherpa-holen.sh <plattform> <ordner>\n\
             \x20 SHERPA_ONNX_LIB_DIR=<ordner>/lib cargo build -p funkloch-sprache --features tts --locked\n\
             (Windows zusätzlich RUSTFLAGS=\"-C target-feature=+crt-static\", siehe docs/sprache.md)\n\n"
        ),
    }
}
