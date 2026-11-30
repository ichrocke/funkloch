//! Platzhalter für das Modul `funkloch-wiki` (Meilenstein M2).
//!
//! Das Modul wird später ZIM-Dateien per HTTP ausliefern (siehe FUNKLOCH.md §6, §7.1).

fn main() {
    if std::env::args().any(|a| a == "--version") {
        println!("funkloch-wiki {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    eprintln!("funkloch-wiki: not implemented yet (milestone M2)");
    std::process::exit(2);
}
