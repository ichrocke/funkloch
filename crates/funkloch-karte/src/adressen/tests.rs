use super::*;

fn adr<'a>(
    strasse: &'a str,
    nummer: &'a str,
    plz: &'a str,
    ort: &'a str,
    lon: f64,
    lat: f64,
) -> Adresse<'a> {
    Adresse {
        strasse,
        nummer,
        plz,
        ort,
        lon,
        lat,
        quelle: Quelle::Weg,
    }
}

fn kopf() -> Kopf {
    Kopf {
        gebiet: "test".into(),
        stand: "2026-12-01T00:00:00Z".into(),
        quelle: "test.osm.pbf".into(),
        lizenz: LIZENZ_OSM.into(),
        werkzeug: "tests".into(),
    }
}

fn bauen(a: &[Adresse]) -> (Vec<u8>, Geschrieben) {
    let mut s = Sammler::new();
    for x in a {
        s.hinzufuegen(x).unwrap();
    }
    let mut out = Vec::new();
    let w = schreiben(&mut out, &kopf(), s).unwrap();
    assert_eq!(w.bytes, out.len() as u64);
    (out, w)
}

fn nummern(a: &Adressen, g: &Gruppe) -> Vec<String> {
    a.adressen(g)
        .unwrap()
        .iter()
        .map(|e| e.nummer.to_string())
        .collect()
}

/// Berechnet die Prüfsumme neu (für Tests mit absichtlich falschen Feldern).
fn neu_pruefen(b: &mut [u8]) {
    let mut head = [0u64; H_FIELDS];
    for (i, h) in head.iter_mut().enumerate() {
        let at = MAGIC.len() + i * 8;
        *h = u64::from_le_bytes(b[at..at + 8].try_into().unwrap());
    }
    let mut crc = flate2::Crc::new();
    for s in 0..5 {
        let (o, l) = (head[2 * s] as usize, head[2 * s + 1] as usize);
        if let Some(sec) = o.checked_add(l).and_then(|e| b.get(o..e)) {
            crc.update(sec);
        }
    }
    head[H_CRC] = u64::from(head_crc(crc, &head));
    let at = MAGIC.len() + H_CRC * 8;
    b[at..at + 8].copy_from_slice(&head[H_CRC].to_le_bytes());
}

fn feld(b: &mut [u8], i: usize, v: u64) {
    let at = MAGIC.len() + i * 8;
    b[at..at + 8].copy_from_slice(&v.to_le_bytes());
}

#[test]
fn hausnummern_lesen() {
    use Hausnummer::*;
    assert_eq!(Hausnummer::lesen("12"), Some(Zahl(12)));
    assert_eq!(Hausnummer::lesen(" 12a "), Some(Zusatz(12, "a".into())));
    assert_eq!(Hausnummer::lesen("69A"), Some(Zusatz(69, "A".into())));
    assert_eq!(Hausnummer::lesen("12 a"), Some(Zusatz(12, "a".into())));
    for t in [
        "61 - 63",
        "1;3",
        "58/59",
        "Anleger 1",
        "50a-c",
        "4-6",
        "12  a",
        "1234567",
        "(7)",
        "29b3",
    ] {
        assert_eq!(Hausnummer::lesen(t), Some(Text(t.into())), "{t}");
    }
    assert_eq!(Hausnummer::lesen(""), None);
    assert_eq!(Hausnummer::lesen(&"9".repeat(41)), None);
    assert!(enthaelt("61 - 63", 62, None));
    assert!(enthaelt("10-14", 12, None));
    assert!(!enthaelt("10-14", 15, None));
    assert!(enthaelt("1;3", 3, None));
    assert!(!enthaelt("1;3", 2, None));
    assert!(enthaelt("58/59", 59, None));
    assert!(enthaelt("Anleger 1", 1, None));
    assert!(enthaelt("50a-c", 50, Some("b")));
    assert!(!enthaelt("50a-c", 50, Some("d")));
    assert!(enthaelt("192; 193", 193, None));
    assert!(enthaelt("(7)", 7, None));
}

#[test]
fn rundreise() {
    let (b, w) = bauen(&[
        adr("Musterstraße", "12", "33602", "Bielefeld", 8.53, 52.02),
        adr("Мира улица", "3", "", "Київ", 30.5, 50.4),
        adr("Musterstraße", "10", "33602", "Bielefeld", 8.5301, 52.0201),
        adr("Musterstraße", "12a", "33602", "Bielefeld", 8.5302, 52.0202),
        adr("Anderer Weg", "1", "33602", "Bielefeld", 8.54, 52.03),
    ]);
    assert_eq!(w.adressen, 5);
    assert_eq!(w.gruppen, 3);
    assert_eq!(w.namen, 3);
    let a = Adressen::aus_bytes(b).unwrap();
    assert_eq!(a.kopf(), &kopf());
    assert_eq!(a.anzahl(), 5);
    let g = a.gruppen("Мира улица", None).unwrap();
    assert_eq!(
        (g[0].name.as_str(), g[0].ort.as_str()),
        ("Мира улица", "Київ")
    );
    // Gleiche Vereinheitlichung wie die Straßensuche: „Musterstr.“ findet „Musterstraße“.
    let g = a.gruppen("Musterstr.", None).unwrap();
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].name, "Musterstraße");
    assert_eq!(g[0].plz, "33602");
    assert_eq!(g[0].ort, "Bielefeld");
    assert_eq!(g[0].anzahl, 3);
    assert_eq!(g[0].ausdehnung, [8.53, 52.02, 8.5302, 52.0202]);
    let e = a.adressen(&g[0]).unwrap();
    assert_eq!(
        e.iter().map(|e| e.nummer.to_string()).collect::<Vec<_>>(),
        ["10", "12", "12a"]
    );
    assert_eq!((e[1].lon, e[1].lat), (8.53, 52.02));
    assert!(a.gruppen("Gibtsnicht", None).unwrap().is_empty());
    assert!(a.gruppen("", None).unwrap().is_empty());
}

#[test]
fn deterministisch() {
    let mut v = vec![
        adr("A-Straße", "1", "11111", "X", 8.0, 50.0),
        adr("A-Straße", "1", "11111", "X", 8.0001, 50.0),
        adr("B-Straße", "2", "", "Y", 8.1, 50.1),
        adr("B-Straße", "3", "", "Z", 9.1, 51.1),
        adr("C-Weg", "4-6", "22222", "", 8.2, 50.2),
    ];
    let (b1, _) = bauen(&v);
    v.reverse();
    let (b2, _) = bauen(&v);
    assert_eq!(b1, b2);
}

#[test]
fn dubletten() {
    let mut p = adr("Hauptstraße", "5", "33602", "Bielefeld", 8.5, 52.0);
    p.quelle = Quelle::Punkt;
    let (b, w) = bauen(&[
        // Gebäude zuerst, der Punkt gewinnt trotzdem.
        adr("Hauptstraße", "5", "33602", "Bielefeld", 8.5003, 52.0003),
        p,
        // „5 A“ und „5a“ sind dieselbe Nummer.
        adr("Hauptstraße", "5a", "33602", "", 8.5, 52.0),
        adr("Hauptstraße", "5 A", "33602", "", 8.5, 52.0),
        // Gleiche Nummer, aber 7 km entfernt: bleibt.
        adr("Hauptstraße", "5", "33602", "Bielefeld", 8.6, 52.0),
    ]);
    assert_eq!(w.dubletten, 2);
    assert_eq!(w.adressen, 3);
    let a = Adressen::aus_bytes(b).unwrap();
    let g = a.gruppen("Hauptstraße", None).unwrap();
    assert_eq!(g.len(), 1);
    let e = a.adressen(&g[0]).unwrap();
    assert_eq!(e.len(), 3);
    assert_eq!((e[0].lon, e[0].lat), (8.5, 52.0), "Punkt bevorzugt");
    assert_eq!(e[2].nummer, Hausnummer::Zusatz(5, "A".into()));
}

#[test]
fn alle_formen_und_rangfolge() {
    let formen = [
        "12",
        "12a",
        "10-14",
        "61 - 63",
        "1;3",
        "58/59",
        "Anleger 1",
        "50a-c",
        "11;12",
        "13",
        "69A",
    ];
    let v: Vec<Adresse> = formen
        .iter()
        .enumerate()
        .map(|(i, n)| {
            adr(
                "Teststraße",
                n,
                "28195",
                "Bremen",
                8.8 + i as f64 * 1e-4,
                53.07,
            )
        })
        .collect();
    let (b, w) = bauen(&v);
    assert_eq!(w.rohtexte, 7);
    let a = Adressen::aus_bytes(b).unwrap();
    let g = a.gruppen("Teststraße", None).unwrap();
    let mut got = nummern(&a, &g[0]);
    got.sort();
    let mut want: Vec<String> = formen.iter().map(|s| s.to_string()).collect();
    want.sort();
    assert_eq!(got, want);

    let t = a.suchen(&g, "12", None).unwrap();
    let s: Vec<(String, Guete)> = t
        .iter()
        .map(|t| (t.eintrag.nummer.to_string(), t.guete))
        .collect();
    assert_eq!(
        s,
        [
            ("12".into(), Guete::Genau),
            ("12a".into(), Guete::GleicheZahl),
            ("10-14".into(), Guete::Enthalten),
            ("11;12".into(), Guete::Enthalten),
        ]
    );
    let t = a.suchen(&g, "12 A", None).unwrap();
    assert_eq!(t[0].eintrag.nummer.to_string(), "12a");
    assert_eq!(t[0].guete, Guete::Genau);
    assert_eq!(t[1].guete, Guete::GleicheZahl);
    for (q, n) in [
        ("62", "61 - 63"),
        ("3", "1;3"),
        ("59", "58/59"),
        ("1", "Anleger 1"),
        ("50b", "50a-c"),
    ] {
        let t = a.suchen(&g, q, None).unwrap();
        assert!(
            t.iter()
                .any(|t| t.eintrag.nummer.to_string() == n && t.guete == Guete::Enthalten),
            "{q}: {t:?}"
        );
    }
    // Rohtext genau gesucht.
    let t = a.suchen(&g, "61-63", None).unwrap();
    assert_eq!(t[0].guete, Guete::Genau);
    // Ausweich: 20 fehlt → 12 (Abstand 8, gleiche Straßenseite) vor 13 (7 + 1 für die andere Seite).
    let t = a.suchen(&g, "20", None).unwrap();
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].guete, Guete::Naechste(8));
    assert_eq!(t[0].eintrag.nummer.to_string(), "12");
    // 68 → 69A (Abstand 1, andere Seite).
    let t = a.suchen(&g, "68", None).unwrap();
    assert_eq!(t[0].eintrag.nummer.to_string(), "69A");
    // Bereich schließt Adressen außerhalb aus.
    let t = a.suchen(&g, "12", Some([0.0, 0.0, 1.0, 1.0])).unwrap();
    assert!(t.is_empty());
    assert!(a.suchen(&g, "", None).unwrap().is_empty());
}

#[test]
fn fehlende_plz() {
    let (b, w) = bauen(&[
        adr("Am Deich", "1", "", "Bremen", 8.80, 53.07),
        adr("Am Deich", "2", "", "Bremen", 8.801, 53.07),
        adr("Am Deich", "1", "", "Bremerhaven", 8.58, 53.55),
        adr("Am Deich", "3", "", "", 8.802, 53.07),
    ]);
    assert_eq!(w.dubletten, 0);
    let a = Adressen::aus_bytes(b).unwrap();
    let g = a.gruppen("am deich", None).unwrap();
    // Ohne PLZ nach Ort getrennt: Bremen, Bremerhaven, ohne Ort.
    assert_eq!(g.len(), 3);
    assert!(g.iter().all(|g| g.plz.is_empty()));
    let orte: Vec<&str> = g.iter().map(|g| g.ort.as_str()).collect();
    assert_eq!(orte, ["", "Bremen", "Bremerhaven"]);
}

#[test]
fn orte_mit_umlauten() {
    // Gemeinsamer Anfang endet mitten in „ö“/„ü“ (gleiches erstes Byte).
    let orte = [
        "Löhne",
        "Lügde",
        "Lübbecke",
        "Ölde",
        "Örlinghausen",
        "Ürdingen",
    ];
    let v: Vec<Adresse> = orte
        .iter()
        .enumerate()
        .map(|(i, o)| adr("Weg", "1", "", o, 8.0 + i as f64, 52.0))
        .collect();
    let (b, _) = bauen(&v);
    let a = Adressen::aus_bytes(b).unwrap();
    let mut got: Vec<String> = a
        .gruppen("Weg", None)
        .unwrap()
        .into_iter()
        .map(|g| g.ort)
        .collect();
    got.sort();
    let mut want: Vec<String> = orte.iter().map(|s| s.to_string()).collect();
    want.sort();
    assert_eq!(got, want);
}

#[test]
fn gleicher_name_zwei_orte() {
    let (b, _) = bauen(&[
        adr("Hauptstraße", "1", "33602", "Bielefeld", 8.53, 52.02),
        adr("Hauptstraße", "3", "33602", "Bielefeld", 8.531, 52.021),
        adr("Hauptstraße", "1", "32756", "Detmold", 8.88, 51.94),
        adr("Hauptstr.", "7", "32756", "Detmold", 8.881, 51.941),
    ]);
    let a = Adressen::aus_bytes(b).unwrap();
    let g = a.gruppen("Hauptstraße", None).unwrap();
    // „Hauptstr.“ und „Hauptstraße“ vereinheitlicht gleich, aber eigene Gruppen.
    assert_eq!(g.len(), 3);
    let um_bielefeld = erweitert([8.53, 52.02, 8.531, 52.021], 100.0);
    let g = a.gruppen("Hauptstraße", Some(um_bielefeld)).unwrap();
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].ort, "Bielefeld");
    let t = a.suchen(&g, "1", Some(um_bielefeld)).unwrap();
    assert_eq!(t.len(), 1);
    assert_eq!((t[0].eintrag.lon, t[0].eintrag.lat), (8.53, 52.02));
}

#[test]
fn viele_gruppen_ueber_bloecke() {
    let plz: Vec<String> = (0..100).map(|i| format!("{:05}", 10000 + i)).collect();
    let mut v: Vec<Adresse> = plz
        .iter()
        .enumerate()
        .map(|(i, p)| adr("Hauptstraße", "1", p, "", 8.0 + i as f64 * 0.01, 50.0))
        .collect();
    let namen: Vec<String> = (0..80).map(|i| format!("Weg {i:03}")).collect();
    for n in &namen {
        v.push(adr(n, "2", "10000", "", 8.0, 50.0));
    }
    let (b, w) = bauen(&v);
    assert_eq!(w.gruppen, 180);
    let a = Adressen::aus_bytes(b).unwrap();
    assert_eq!(a.gruppen("Hauptstraße", None).unwrap().len(), 100);
    for n in &namen {
        let g = a.gruppen(n, None).unwrap();
        assert_eq!(g.len(), 1, "{n}");
        assert_eq!(nummern(&a, &g[0]), ["2"]);
    }
    assert!(a.gruppen("Weg 999", None).unwrap().is_empty());
    assert!(a.gruppen("aaa", None).unwrap().is_empty());
    assert!(a.gruppen("zzz", None).unwrap().is_empty());
}

#[test]
fn ablehnungen() {
    let mut s = Sammler::new();
    assert_eq!(
        s.hinzufuegen(&adr("", "1", "", "", 8.0, 50.0)),
        Err(Ablehnung::Strasse)
    );
    assert_eq!(
        s.hinzufuegen(&adr(" - ", "1", "", "", 8.0, 50.0)),
        Err(Ablehnung::Strasse)
    );
    assert_eq!(
        s.hinzufuegen(&adr("A", " ", "", "", 8.0, 50.0)),
        Err(Ablehnung::Nummer)
    );
    assert_eq!(
        s.hinzufuegen(&adr("A", "1", "", "", f64::NAN, 50.0)),
        Err(Ablehnung::Position)
    );
    assert_eq!(
        s.hinzufuegen(&adr("A", "1", "", "", 8.0, 91.0)),
        Err(Ablehnung::Position)
    );
    assert!(s.is_empty());
}

#[test]
fn leer() {
    // Datei ohne Adressen: gültig, findet nichts.
    let (b, w) = bauen(&[]);
    assert_eq!(w.adressen, 0);
    let a = Adressen::aus_bytes(b).unwrap();
    assert!(a.gruppen("Hauptstraße", None).unwrap().is_empty());
    assert!(a.suchen(&[], "1", None).unwrap().is_empty());
    // Leere Datei: Fehler.
    assert!(Adressen::aus_bytes(Vec::new()).is_err());
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("leer.adressen");
    std::fs::write(&p, b"").unwrap();
    assert!(Adressen::oeffnen(&p).is_err());
}

fn beispiel() -> Vec<u8> {
    bauen(&[
        adr("Musterstraße", "12", "33602", "Bielefeld", 8.53, 52.02),
        adr("Musterstraße", "12a", "33602", "Bielefeld", 8.5302, 52.0202),
        adr("Musterstraße", "10-14", "", "", 8.5303, 52.0203),
        adr("Weg", "1", "", "Bielefeld", 8.54, 52.03),
    ])
    .0
}

#[test]
fn datei_oeffnen() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("x.adressen");
    std::fs::write(&p, beispiel()).unwrap();
    let a = Adressen::oeffnen(&p).unwrap();
    let g = a.gruppen("musterstrasse", None).unwrap();
    assert_eq!(g.len(), 2);
    assert_eq!(a.suchen(&g, "12", None).unwrap().len(), 3);
    assert!(a.speicher() < 1000);
}

#[test]
fn beschaedigt() {
    let gut = beispiel();
    // Kennung falsch.
    let mut b = gut.clone();
    b[0] = b'X';
    assert!(Adressen::aus_bytes(b).err().unwrap().contains("Format"));
    // Andere Formatversion.
    let mut b = gut.clone();
    b[18] = b'2';
    assert!(Adressen::aus_bytes(b).is_err());
    // Abgeschnitten (jede Länge).
    for n in 0..gut.len() {
        assert!(Adressen::aus_bytes(gut[..n].to_vec()).is_err(), "{n}");
    }
    // Angehängt.
    let mut b = gut.clone();
    b.push(0);
    assert!(Adressen::aus_bytes(b).is_err());
    // Prüfsumme: jedes Byte hinter der Kennung verändert.
    for i in MAGIC.len()..gut.len() {
        let mut b = gut.clone();
        b[i] ^= 0x41;
        assert!(Adressen::aus_bytes(b).is_err(), "Byte {i}");
    }
    // Absurde Längen und Anzahlen (mit passender Prüfsumme).
    for (i, v) in [
        (1, u64::MAX),
        (3, u64::MAX / 2),
        (5, 1 << 40),
        (7, 0),
        (9, 1 << 62),
        (10, u64::MAX),
        (11, u64::MAX / 3),
        (12, 1 << 50),
        (13, u64::MAX),
        (15, 1 << 60),
    ] {
        let mut b = gut.clone();
        feld(&mut b, i, v);
        neu_pruefen(&mut b);
        assert!(Adressen::aus_bytes(b).is_err(), "Feld {i}");
    }
    assert!(Adressen::aus_bytes(gut).is_ok());
}

/// Jedes Byte der Abschnitte verändert und die Prüfsumme angepasst: Öffnen und
/// Abfragen dürfen scheitern, aber nie abstürzen.
#[test]
fn beschaedigt_ohne_absturz() {
    let gut = beispiel();
    let start = MAGIC.len() + H_LEN;
    for i in start..gut.len() {
        for x in [0x00, 0xff, 0x80, 0x7f] {
            let mut b = gut.clone();
            b[i] = x;
            neu_pruefen(&mut b);
            let Ok(a) = Adressen::aus_bytes(b) else {
                continue;
            };
            for name in ["Musterstraße", "Weg", "x"] {
                if let Ok(g) = a.gruppen(name, None) {
                    for g in &g {
                        let _ = a.adressen(g);
                    }
                    let _ = a.suchen(&g, "12", None);
                }
            }
        }
    }
}

#[test]
fn erweitert_um_meter() {
    let b = erweitert([8.0, 52.0, 8.0, 52.0], 100.0);
    assert!((b[3] - 52.0 - 100.0 / 111_320.0).abs() < 1e-9);
    assert!(b[2] - 8.0 > b[3] - 52.0, "Längengrade sind schmaler");
}
