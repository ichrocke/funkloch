//! Platzhalter für das Modul `funkloch-karte` (Meilenstein M3).
//!
//! Das Modul wird später PMTiles-Karten mit eingebettetem MapLibre ausliefern
//! (siehe FUNKLOCH.md §6, §7.2).

fn main() {
    if std::env::args().any(|a| a == "--version") {
        println!("funkloch-karte {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    eprintln!("funkloch-karte: not implemented yet (milestone M3)");
    std::process::exit(2);
}
