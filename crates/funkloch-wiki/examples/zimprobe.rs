//! Nur für Entwicklung: Informationen über ein ZIM-Archiv ausgeben.
//! `cargo run -p funkloch-wiki --example zimprobe -- <datei.zim> [suche] [pfad]`

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.first() else {
        eprintln!("zimprobe <datei.zim> [suche] [pfad]");
        std::process::exit(2);
    };
    let t = std::time::Instant::now();
    if args.get(1).map(String::as_str) == Some("--scan") {
        match funkloch_wiki::zim::Archive::open(path) {
            Ok(a) => println!("scan: {:?}", scan(&a)),
            Err(e) => println!("open: {e}"),
        }
        return;
    }
    let a = match funkloch_wiki::zim::Archive::open(path) {
        Ok(a) => a,
        Err(e) => {
            println!("FEHLER: {e} ({})", e.key());
            return;
        }
    };
    println!("geöffnet in {:?}: {:?}", t.elapsed(), a.header());
    println!(
        "Titelindex: {} Artikel: {:?}",
        a.has_title_index(),
        a.article_count()
    );
    for m in [
        "Title",
        "Name",
        "Language",
        "Date",
        "Creator",
        "Publisher",
        "Description",
        "Flavour",
        "Source",
        "License",
        "Scraper",
    ] {
        println!("M/{m}: {:?}", a.metadata(m));
    }
    match a.main_page() {
        Ok(Some(d)) => println!(
            "Hauptseite: {} {:?} {}",
            d.namespace as char,
            d.path,
            a.mime(&d)
        ),
        other => println!("Hauptseite: {other:?}"),
    }
    if let Some(q) = args.get(1) {
        let t = std::time::Instant::now();
        match a.title_search(q, 20) {
            Ok(hits) => {
                println!("Suche {q:?}: {} Treffer in {:?}", hits.len(), t.elapsed());
                for h in hits {
                    println!(
                        "  {:?} -> {:?} exact={} redirect={:?}",
                        h.title, h.path, h.exact, h.redirect_to
                    );
                }
            }
            Err(e) => println!("Suche: FEHLER {e}"),
        }
    }
    if let Some(p) = args.get(2) {
        let ns = a.content_namespace();
        let t = std::time::Instant::now();
        match a.find(ns, p) {
            Ok(Some(i)) => {
                let d = a.resolve(i).unwrap();
                let b = a.content(&d).unwrap();
                let v = b.to_vec(64 << 20).unwrap();
                println!(
                    "{p}: {} Bytes, {} in {:?}",
                    v.len(),
                    a.mime(&d),
                    t.elapsed()
                );
                match std::env::var_os("ZIMPROBE_DUMP") {
                    Some(out) => std::fs::write(out, &v).unwrap(),
                    None => println!("{}", String::from_utf8_lossy(&v[..v.len().min(4000)])),
                }
            }
            other => println!("{p}: {other:?}"),
        }
    }
    for i in 0..3 {
        println!(
            "Zufall: {:?}",
            a.random_article(0x9E37_79B9_7F4A_7C15 ^ i)
                .map(|d| d.map(|d| d.title))
        );
    }
}

/// Liest jeden Eintrag einmal (für den Robustheitstest mit kaputten Dateien).
#[allow(dead_code)]
pub fn scan(a: &funkloch_wiki::zim::Archive) -> (u32, u32) {
    let (mut ok, mut err) = (0, 0);
    for i in 0..a.entry_count() {
        let r = a
            .dirent(i)
            .and_then(|_| a.resolve(i))
            .and_then(|d| a.content(&d))
            .and_then(|b| b.to_vec(64 << 20));
        if r.is_ok() {
            ok += 1
        } else {
            err += 1
        }
    }
    for q in ["a", "M", "Т", "z"] {
        let _ = a.title_search(q, 50);
    }
    (ok, err)
}
