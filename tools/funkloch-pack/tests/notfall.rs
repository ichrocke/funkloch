//! `funkloch-pack zim` mit dem echten Notfall-Paket (inhalte/notfall) – gelesen
//! mit dem ZIM-Leser von Funkloch Wiki.

use std::path::{Path, PathBuf};
use std::process::Command;

use funkloch_wiki::zim::{Archive, Target};

fn quelle() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../inhalte/notfall")
}

fn bauen(dir: &Path, name: &str) -> (PathBuf, PathBuf) {
    let zim = dir.join(name);
    let druck = dir.join(format!("{name}.html"));
    let out = Command::new(env!("CARGO_BIN_EXE_funkloch-pack"))
        .arg("zim")
        .arg("--quelle")
        .arg(quelle())
        .arg("--aus")
        .arg(&zim)
        .arg("--druck")
        .arg(&druck)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    (zim, druck)
}

fn text(a: &Archive, idx: u32) -> String {
    let d = a.resolve(idx).unwrap();
    String::from_utf8(a.content(&d).unwrap().to_vec(1 << 20).unwrap()).unwrap()
}

#[test]
fn notfall_paket() {
    let dir = tempfile::tempdir().unwrap();
    let (zim, druck) = bauen(dir.path(), "a.zim");
    let (zim2, _) = bauen(dir.path(), "b.zim");
    // Reproduzierbar.
    assert_eq!(std::fs::read(&zim).unwrap(), std::fs::read(&zim2).unwrap());

    let a = Archive::open(&zim).unwrap();
    assert_eq!(a.metadata("Language").as_deref(), Some("deu"));
    assert_eq!(a.metadata("License").as_deref(), Some("CC BY 4.0"));
    assert_eq!(
        a.metadata("Creator").as_deref(),
        Some("Funkloch / Chaosinstitut")
    );
    assert!(a.metadata("Title").unwrap().contains("Entwurf"));
    let png = a.metadata_bytes("Illustration_48x48@1", 1 << 16).unwrap();
    assert_eq!(&png[..4], b"\x89PNG");
    assert_eq!(a.main_page().unwrap().unwrap().path, "index");

    // Jede Seite: Entwurfs-Kasten oben, Stand, Lizenz, Quellen-Link; alle
    // relativen Links zeigen auf vorhandene Einträge; kein Skript, nichts von außen.
    let mut seiten = 0;
    for i in 0..a.entry_count() {
        let d = a.dirent(i).unwrap();
        if d.namespace != b'C' || !matches!(d.target, Target::Content { .. }) {
            continue;
        }
        if a.mime(&d) != "text/html" {
            continue;
        }
        seiten += 1;
        let h = text(&a, i);
        let body = &h[h.find("<body>").unwrap()..];
        assert!(
            body.starts_with("<body><div class=\"seite")
                && body.contains("<div class=\"entwurf\" role=\"note\"><p><strong>Entwurf – fachlich noch nicht geprüft.</strong>"),
            "{}: Hinweis fehlt oben",
            d.path
        );
        assert!(body.find("class=\"entwurf\"").unwrap() < body.find("<h1>").unwrap());
        assert!(h.contains("Stand: 01.12.2026"), "{}", d.path);
        assert!(h.contains("Im Notfall: 112."), "{}", d.path);
        assert!(h.contains("Lizenz: CC BY 4.0"), "{}", d.path);
        assert!(h.contains("Funkloch / Chaosinstitut"), "{}", d.path);
        assert!(h.contains("<a href=\"quellen\">"), "{}", d.path);
        let klein = h.to_ascii_lowercase();
        assert!(!klein.contains("<script"), "{}", d.path);
        assert!(!klein.contains("http://") && !klein.contains("https://") || d.path == "quellen");
        for teil in h.split("href=\"").skip(1) {
            let ziel = &teil[..teil.find('"').unwrap()];
            assert!(
                !ziel.contains(':') && !ziel.starts_with('/'),
                "{}: {ziel}",
                d.path
            );
            let pfad = ziel.split('#').next().unwrap();
            assert!(
                a.find(b'C', pfad).unwrap().is_some(),
                "{}: Link auf {ziel} ins Leere",
                d.path
            );
        }
        // Privates bleibt draußen.
        for privat in [
            "offene-fragen",
            "pruefliste",
            "technik",
            "Nicht veröffentlichen",
        ] {
            assert!(!h.contains(privat), "{}: {privat}", d.path);
        }
    }
    assert_eq!(seiten, 47);

    // Titelsuche.
    let titel = |q: &str| -> Vec<String> {
        a.title_search(q, 20)
            .unwrap()
            .into_iter()
            .map(|h| h.title)
            .collect()
    };
    assert!(titel("Verbr").contains(&"Verbrennung und Verbrühung".to_string()));
    assert!(titel("strom").contains(&"Stromausfall".to_string()));
    assert!(titel("Herz").contains(&"Herzdruckmassage".to_string()));
    for (q, ziel) in [
        ("Herzdruckmassage", "Wiederbelebung Erwachsene"),
        ("Reanimation", "Wiederbelebung Erwachsene"),
        ("Blackout", "Stromausfall"),
        ("Seitenlage", "Bewusstlos, atmet aber – Seitenlage"),
    ] {
        let h = &a.title_search(q, 1).unwrap()[0];
        assert_eq!(h.redirect_to.as_deref(), Some(ziel), "{q}");
    }

    // Druckfassung: alle Teile, Pflichthinweis, keine Links nach außen.
    let d = std::fs::read_to_string(&druck).unwrap();
    assert!(d.contains("Teil 46 von 46"));
    assert!(d.contains("ENTWURF – fachlich noch nicht geprüft"));
    assert!(!d.contains("<script"));
    assert!(!d.contains("href=\"http"));
}
