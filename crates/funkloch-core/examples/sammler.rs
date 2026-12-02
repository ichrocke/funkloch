//! Sammler von Hand ausprobieren (ohne Oberfläche):
//!
//! `cargo run -p funkloch-core --example sammler -- <suchtext> <modul>=<adresse> …`
//!
//! Beispiel: `… -- wasser funkloch-notizen=http://127.0.0.1:53412/`.
//! Die Adresse ist die aus der `ready`-Zeile des laufenden Moduls.

use funkloch_core::sammler::{sammeln, Ergebnis, Klient, Ziel};

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(q) = args.next() else {
        eprintln!("Aufruf: sammler <suchtext> <modul>=<adresse> …");
        std::process::exit(2);
    };
    let ziele: Vec<Ziel> = args
        .filter_map(|a| {
            let (modul, basis) = a.split_once('=')?;
            Some(Ziel {
                modul: modul.into(),
                basis: basis.into(),
            })
        })
        .collect();
    let start = std::time::Instant::now();
    let gruppen = sammeln(&Klient::default(), &ziele, &q, 20);
    println!("{} Gruppen in {:?}", gruppen.len(), start.elapsed());
    for g in gruppen {
        match &g.ergebnis {
            Ergebnis::Treffer { treffer, verworfen } => {
                println!(
                    "{}: {} Treffer ({verworfen} verworfen)",
                    g.modul,
                    treffer.len()
                );
                for t in treffer {
                    let art = t.art.as_deref().unwrap_or("-");
                    println!("  [{art}] {} – {} → {}", t.titel, t.auszug, t.adresse);
                }
            }
            anderes => println!("{}: {anderes:?}", g.modul),
        }
    }
}
