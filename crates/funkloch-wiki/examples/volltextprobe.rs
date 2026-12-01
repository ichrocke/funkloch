//! Nur für Entwicklung: Volltextindex eines ZIM-Archivs öffnen und Zeiten messen.
//! `cargo run --release -p funkloch-wiki --example volltextprobe -- <datei.zim> <suche> [suche …]`

use std::time::{Duration, Instant};

use funkloch_wiki::volltext::{self, State};
use funkloch_wiki::zim::Archive;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.first() else {
        eprintln!("volltextprobe <datei.zim> <suche> [suche …]");
        std::process::exit(2);
    };
    let t = Instant::now();
    let archive = match Archive::open(path) {
        Ok(a) => a,
        Err(e) => {
            println!("FEHLER: {e}");
            return;
        }
    };
    println!("Archiv geöffnet in {:?}", t.elapsed());
    let t = Instant::now();
    let state = volltext::open(&archive);
    println!("Index geöffnet in {:?}: {state:?}", t.elapsed());
    let State::Ready(index) = state else {
        return;
    };
    for (round, q) in args[1..].iter().chain(args[1..].iter()).enumerate() {
        let t = Instant::now();
        match index.search(q, 0, 20, Duration::from_secs(5)) {
            Ok(r) => {
                let search = t.elapsed();
                let t = Instant::now();
                let mut titles = Vec::new();
                let mut snippets = 0;
                for h in &r.hits {
                    if let Some(d) = volltext::entry_for(&archive, &h.data) {
                        if let Ok(blob) = archive.content(&d) {
                            if let Ok(html) = blob.to_vec(funkloch_wiki::snippet::MAX_HTML_BYTES)
                            {
                                let text = funkloch_wiki::snippet::html_to_text(
                                    &html,
                                    funkloch_wiki::snippet::MAX_TEXT_CHARS,
                                    true,
                                );
                                let p = funkloch_wiki::snippet::excerpt(
                                    &text,
                                    &r.terms,
                                    funkloch_wiki::snippet::EXCERPT_CHARS,
                                );
                                snippets += usize::from(!p.is_empty());
                            }
                        }
                        titles.push(d.title);
                    }
                }
                println!(
                    "{} {q:?}: ~{} Treffer (alle Wörter: {}), Suche {search:?}, 20 Auszüge {:?} ({snippets}), Begriffe {:?}\n   {}",
                    if round < args.len() - 1 { "erste " } else { "wieder" },
                    r.estimate,
                    !r.partial,
                    t.elapsed(),
                    r.terms,
                    titles.iter().take(6).cloned().collect::<Vec<_>>().join(" | ")
                );
            }
            Err(e) => println!("{q:?}: FEHLER {e}"),
        }
    }
}
