//! Tests des Tresor-Kerns. Die Schlüsselableitung läuft hier mit einem
//! winzigen Arbeitsfaktor, damit die Tests schnell sind; der echte Wert wird
//! nur in `schluesselableitung_messen` (ignoriert) benutzt.

use super::*;
use std::io::Cursor;

const PW: &str = "korrekt pferd batterie klammer";
const SCHNELL: u8 = 2;

fn neu() -> (tempfile::TempDir, Tresor) {
    let tmp = tempfile::tempdir().unwrap();
    let t = Tresor::anlegen_mit(tmp.path().join("tresor"), PW, SCHNELL).unwrap();
    (tmp, t)
}

/// Öffnet den Ordner neu und entsperrt ihn (wie ein Neustart des Programms).
fn neu_oeffnen(t: &Tresor, passwort: &str) -> Ergebnis<Tresor> {
    let mut n = Tresor::oeffnen(t.ordner())?;
    n.arbeitsfaktor_setzen(SCHNELL);
    n.entsperren(passwort)?;
    Ok(n)
}

/// Unregelmäßige Testdaten (kein Muster, das zufällig im Geheimtext stünde).
fn daten(laenge: usize, saat: u32) -> Vec<u8> {
    let mut x = saat.wrapping_mul(2_654_435_761).max(1);
    (0..laenge)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x >> 8) as u8
        })
        .collect()
}

fn dazu(t: &mut Tresor, name: &str, inhalt: &[u8]) -> Eintrag {
    t.hinzufuegen(name, None, &mut Cursor::new(inhalt)).unwrap()
}

fn holen(t: &Tresor, id: &str) -> Ergebnis<Vec<u8>> {
    let mut aus = Vec::new();
    t.lesen(id, &mut aus)?;
    Ok(aus)
}

/// Alle Dateien unter `ordner` (rekursiv) mit Inhalt.
fn alle_dateien(ordner: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut aus = Vec::new();
    for e in fs::read_dir(ordner).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            aus.extend(alle_dateien(&p));
        } else {
            let inhalt = fs::read(&p).unwrap();
            aus.push((p, inhalt));
        }
    }
    aus.sort();
    aus
}

fn enthaelt(heuhaufen: &[u8], nadel: &[u8]) -> bool {
    heuhaufen.windows(nadel.len()).any(|w| w == nadel)
}

#[test]
fn rundlauf_anlegen_hinzufuegen_auflisten_lesen_sperren() {
    let (_tmp, mut t) = neu();
    assert!(t.ist_offen());
    assert!(Tresor::vorhanden(t.ordner()));
    assert!(t.auflisten().unwrap().is_empty());

    // Mehrere age-Blöcke (64 KiB), dazu ein leeres und ein blockgenaues Dokument.
    let gross = daten(200_000, 1);
    let genau = daten(64 * 1024, 2);
    let a = t
        .hinzufuegen(
            "  Ausweis.pdf ",
            Some("gültig bis 2031"),
            &mut Cursor::new(&gross),
        )
        .unwrap();
    let b = dazu(&mut t, "leer.txt", b"");
    let c = dazu(&mut t, "block.bin", &genau);
    assert_eq!(a.name, "Ausweis.pdf");
    assert_eq!(a.groesse, 200_000);
    assert_eq!(a.notiz.as_deref(), Some("gültig bis 2031"));
    assert!(a.hinzugefuegt > 1_700_000_000);

    let liste = t.auflisten().unwrap();
    assert_eq!(liste.len(), 3);
    assert!(liste.contains(&a) && liste.contains(&b) && liste.contains(&c));
    assert_eq!(holen(&t, &a.id).unwrap(), gross);
    assert_eq!(holen(&t, &b.id).unwrap(), b"");
    assert_eq!(holen(&t, &c.id).unwrap(), genau);
    assert!(t.pruefen().unwrap().in_ordnung());

    // Gesperrt geht nichts mehr.
    t.sperren();
    assert!(!t.ist_offen());
    assert!(matches!(t.auflisten(), Err(Fehler::Gesperrt)));
    assert!(matches!(holen(&t, &a.id), Err(Fehler::Gesperrt)));
    assert!(matches!(
        t.hinzufuegen("x", None, &mut Cursor::new(b"x")),
        Err(Fehler::Gesperrt)
    ));
    assert!(matches!(t.entfernen(&a.id), Err(Fehler::Gesperrt)));
    assert!(matches!(t.pruefen(), Err(Fehler::Gesperrt)));

    // Falsches Passwort: klarer Fehler, Tresor bleibt gesperrt.
    assert!(matches!(
        t.entsperren("korrekt pferd batterie klammeR"),
        Err(Fehler::FalschesPasswort)
    ));
    assert!(matches!(t.entsperren(""), Err(Fehler::FalschesPasswort)));
    assert!(!t.ist_offen());
    t.entsperren(PW).unwrap();
    assert_eq!(holen(&t, &a.id).unwrap(), gross);

    // Wie nach einem Neustart.
    let n = neu_oeffnen(&t, PW).unwrap();
    assert_eq!(n.auflisten().unwrap().len(), 3);
    assert_eq!(holen(&n, &c.id).unwrap(), genau);
}

#[test]
fn auf_der_platte_steht_weder_klartext_noch_name() {
    let (_tmp, mut t) = neu();
    let name = "Personalausweis-Mustermann.pdf";
    let notiz = "Ausweisnummer L01X00T471";
    let marke = b"GEHEIMER-INHALT-4711-";
    let inhalt: Vec<u8> = marke.iter().copied().cycle().take(300_000).collect();
    let e = t
        .hinzufuegen(name, Some(notiz), &mut Cursor::new(&inhalt))
        .unwrap();
    t.umbenennen(&e.id, "Reisepass-Mustermann.pdf").unwrap();
    t.sperren();

    let dateien = alle_dateien(t.ordner());
    assert!(dateien.len() >= 4, "{dateien:?}");
    for (pfad, bytes) in &dateien {
        for nadel in [
            &marke[..],
            b"GEHEIMER",
            name.as_bytes(),
            b"Mustermann",
            b"Reisepass",
            notiz.as_bytes(),
            b"L01X00T471",
            PW.as_bytes(),
            b"AGE-SECRET-KEY",
        ] {
            assert!(
                !enthaelt(bytes, nadel),
                "{} enthält {:?}",
                pfad.display(),
                String::from_utf8_lossy(nadel)
            );
        }
        let dateiname = pfad.file_name().unwrap().to_string_lossy().to_lowercase();
        assert!(!dateiname.contains("ausweis") && !dateiname.contains("mustermann"));
    }
    // Was sichtbar bleibt (und in docs/tresor.md gesagt wird): Anzahl und
    // ungefähre Größe der Dokumente.
    let dok = dateien
        .iter()
        .find(|(p, _)| p.parent().unwrap().ends_with(DOKUMENTE))
        .unwrap();
    assert!(dok.1.len() >= inhalt.len());
}

#[test]
fn zwei_tresore_mit_gleichem_passwort_und_inhalt_sind_verschieden() {
    let (_a, mut a) = neu();
    let (_b, mut b) = neu();
    let inhalt = daten(70_000, 3);
    let ea = dazu(&mut a, "gleich.pdf", &inhalt);
    let eb = dazu(&mut b, "gleich.pdf", &inhalt);
    assert_ne!(ea.id, eb.id);
    assert_ne!(ea.sha256, eb.sha256);
    for datei in [SCHLUESSELDATEI, VERZEICHNISDATEI] {
        let (x, y) = (
            fs::read(a.ordner().join(datei)).unwrap(),
            fs::read(b.ordner().join(datei)).unwrap(),
        );
        assert_ne!(x, y, "{datei}");
        // Auch kein gemeinsames längeres Stück jenseits des age-Kopfs.
        assert_ne!(x[x.len() - 32..], y[y.len() - 32..], "{datei}");
    }
    let (x, y) = (
        fs::read(a.dokument_pfad(&ea.id)).unwrap(),
        fs::read(b.dokument_pfad(&eb.id)).unwrap(),
    );
    assert_ne!(x[x.len() - 64..], y[y.len() - 64..]);

    // Dasselbe Dokument zweimal im selben Tresor: ebenfalls verschieden.
    let ea2 = dazu(&mut a, "gleich.pdf", &inhalt);
    assert_ne!(ea.sha256, ea2.sha256);
}

/// Der wichtigste Grund für age: Die Dokumente lassen sich ohne den Kern
/// entschlüsseln. Dieser Test benutzt nur die öffentliche age-Bibliothek –
/// so, wie es das Programm `age -d -i schluessel.age …` tut.
#[test]
fn dateien_lassen_sich_unabhaengig_mit_age_entschluesseln() {
    let (_tmp, mut t) = neu();
    let inhalt = daten(150_000, 4);
    let e = dazu(&mut t, "Impfpass.pdf", &inhalt);
    let ordner = t.ordner().to_path_buf();
    drop(t);

    // 1. Schlüsseldatei mit dem Passwort öffnen (age -p).
    let roh = fs::read(ordner.join("schluessel.age")).unwrap();
    let passwort = age::scrypt::Identity::new(SecretString::from(PW.to_owned()));
    let mut text = String::new();
    age::Decryptor::new_buffered(&roh[..])
        .unwrap()
        .decrypt(iter::once(&passwort as &dyn age::Identity))
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    // 2. Ihr Inhalt ist eine gewöhnliche age-Schlüsseldatei.
    let identitaeten = age::IdentityFile::from_buffer(text.as_bytes())
        .unwrap()
        .into_identities()
        .unwrap();
    assert_eq!(identitaeten.len(), 1);
    let ident = || {
        identitaeten
            .iter()
            .map(|i| i.as_ref() as &dyn age::Identity)
    };

    // 3. Dokument und Verzeichnis damit entschlüsseln.
    let datei = File::open(ordner.join("dokumente").join(format!("{}.age", e.id))).unwrap();
    let mut klar = Vec::new();
    age::Decryptor::new_buffered(BufReader::new(datei))
        .unwrap()
        .decrypt(ident())
        .unwrap()
        .read_to_end(&mut klar)
        .unwrap();
    assert_eq!(klar, inhalt);

    let roh = fs::read(ordner.join("verzeichnis.age")).unwrap();
    let mut verzeichnis = String::new();
    age::Decryptor::new_buffered(&roh[..])
        .unwrap()
        .decrypt(ident())
        .unwrap()
        .read_to_string(&mut verzeichnis)
        .unwrap();
    assert!(verzeichnis.contains("Impfpass.pdf") && verzeichnis.contains(&e.id));

    // Die Anleitung dazu liegt im Klartext im Ordner.
    let liesmich = fs::read_to_string(ordner.join("LIESMICH.txt")).unwrap();
    assert!(liesmich.contains("age -d -i schluessel.age"));
}

#[test]
fn umbenennen_notiz_und_entfernen() {
    let (_tmp, mut t) = neu();
    let a = dazu(&mut t, "a.pdf", b"aaa");
    let b = dazu(&mut t, "b.pdf", b"bbb");

    let a2 = t.umbenennen(&a.id, "Führerschein.pdf").unwrap();
    assert_eq!(a2.name, "Führerschein.pdf");
    assert_eq!(a2.sha256, a.sha256);
    let a3 = t.notiz_setzen(&a.id, Some("Klasse B")).unwrap();
    assert_eq!(a3.notiz.as_deref(), Some("Klasse B"));
    assert_eq!(t.notiz_setzen(&a.id, Some("  ")).unwrap().notiz, None);
    assert_eq!(holen(&t, &a.id).unwrap(), b"aaa");

    t.entfernen(&b.id).unwrap();
    assert!(!t.dokument_pfad(&b.id).exists());
    assert!(matches!(holen(&t, &b.id), Err(Fehler::UnbekanntesDokument)));
    assert!(matches!(
        t.entfernen(&b.id),
        Err(Fehler::UnbekanntesDokument)
    ));
    assert!(matches!(
        t.umbenennen("0".repeat(32).as_str(), "x"),
        Err(Fehler::UnbekanntesDokument)
    ));
    let liste = neu_oeffnen(&t, PW).unwrap().auflisten().unwrap();
    assert_eq!(liste.len(), 1);
    assert_eq!(liste[0].name, "Führerschein.pdf");
    assert!(t.pruefen().unwrap().in_ordnung());
}

#[test]
fn ungueltige_namen_und_notizen() {
    let (_tmp, mut t) = neu();
    for schlecht in [
        "",
        "   ",
        "a/b.pdf",
        "..\\x",
        "zeile\numbruch",
        &"x".repeat(MAX_NAME + 1),
    ] {
        assert!(
            matches!(
                t.hinzufuegen(schlecht, None, &mut Cursor::new(b"x")),
                Err(Fehler::UngueltigeEingabe(_))
            ),
            "{schlecht:?}"
        );
    }
    assert!(matches!(
        t.hinzufuegen(
            "ok",
            Some(&"n".repeat(MAX_NOTIZ + 1)),
            &mut Cursor::new(b"x")
        ),
        Err(Fehler::UngueltigeEingabe(_))
    ));
    assert!(t.auflisten().unwrap().is_empty());
    assert!(fs::read_dir(t.ordner().join(DOKUMENTE))
        .unwrap()
        .next()
        .is_none());
    // Sonderbare, aber erlaubte Namen stehen nur im Verzeichnis.
    let e = dazu(&mut t, "..", b"x");
    assert_eq!(holen(&t, &e.id).unwrap(), b"x");
}

#[test]
fn passwort_aendern() {
    let (_tmp, mut t) = neu();
    let inhalt = daten(10_000, 5);
    let e = dazu(&mut t, "police.pdf", &inhalt);
    let neues = "Zwiebel-Laterne-Moos-Kachel-Wolke";
    let alte_schluesseldatei = fs::read(t.ordner().join(SCHLUESSELDATEI)).unwrap();
    let dokument_vorher = fs::read(t.dokument_pfad(&e.id)).unwrap();

    // Falsches altes Passwort, schwaches neues: nichts ändert sich.
    assert!(matches!(
        t.passwort_aendern("falsch falsch falsch", neues),
        Err(Fehler::FalschesPasswort)
    ));
    assert!(matches!(
        t.passwort_aendern(PW, "kurz"),
        Err(Fehler::PasswortZuSchwach(_))
    ));
    assert_eq!(
        fs::read(t.ordner().join(SCHLUESSELDATEI)).unwrap(),
        alte_schluesseldatei
    );

    t.passwort_aendern(PW, neues).unwrap();
    assert_ne!(
        fs::read(t.ordner().join(SCHLUESSELDATEI)).unwrap(),
        alte_schluesseldatei
    );
    // Dokumente werden nicht neu geschrieben (Schlüssel-Umschlag).
    assert_eq!(fs::read(t.dokument_pfad(&e.id)).unwrap(), dokument_vorher);
    assert!(!ablage::teil_pfad(&t.ordner().join(SCHLUESSELDATEI)).exists());
    // Die laufende Sitzung bleibt offen.
    assert_eq!(holen(&t, &e.id).unwrap(), inhalt);

    assert!(matches!(neu_oeffnen(&t, PW), Err(Fehler::FalschesPasswort)));
    let n = neu_oeffnen(&t, neues).unwrap();
    assert_eq!(holen(&n, &e.id).unwrap(), inhalt);

    // Auch im gesperrten Zustand möglich; danach weiter gesperrt.
    let mut g = Tresor::oeffnen(t.ordner()).unwrap();
    g.arbeitsfaktor_setzen(SCHNELL);
    g.passwort_aendern(neues, PW).unwrap();
    assert!(!g.ist_offen());

    // Ehrlich dokumentierte Grenze: Eine ALTE Kopie der Schlüsseldatei öffnet
    // mit dem ALTEN Passwort weiterhin alles (der Tresorschlüssel bleibt gleich).
    fs::write(t.ordner().join(SCHLUESSELDATEI), &alte_schluesseldatei).unwrap();
    let alt = neu_oeffnen(&t, PW).unwrap();
    assert_eq!(holen(&alt, &e.id).unwrap(), inhalt);
}

#[test]
fn beschaedigte_abgeschnittene_vertauschte_und_fehlende_dokumente() {
    let (_tmp, mut t) = neu();
    let a = dazu(&mut t, "a.pdf", &daten(100_000, 6));
    let b = dazu(&mut t, "b.pdf", &daten(100_000, 7));
    let c = dazu(&mut t, "c.pdf", &daten(100_000, 8));
    let d = dazu(&mut t, "d.pdf", &daten(100_000, 9));
    let (pa, pb, pc, pd) = (
        t.dokument_pfad(&a.id),
        t.dokument_pfad(&b.id),
        t.dokument_pfad(&c.id),
        t.dokument_pfad(&d.id),
    );

    // a: ein Bit mitten im Geheimtext gekippt.
    let mut roh = fs::read(&pa).unwrap();
    let mitte = roh.len() / 2;
    roh[mitte] ^= 0x01;
    fs::write(&pa, &roh).unwrap();
    // b: abgeschnitten (genau an einer Blockgrenze wäre es am heikelsten).
    let roh = fs::read(&pb).unwrap();
    fs::write(&pb, &roh[..roh.len() - 30_000]).unwrap();
    // c und d: vertauscht.
    let tmp = pc.with_extension("tausch");
    fs::rename(&pc, &tmp).unwrap();
    fs::rename(&pd, &pc).unwrap();
    fs::rename(&tmp, &pd).unwrap();

    for id in [&a.id, &b.id, &c.id, &d.id] {
        let mut aus = Vec::new();
        let r = t.lesen(id, &mut aus);
        assert!(
            matches!(&r, Err(Fehler::DokumentBeschaedigt(x)) if x == id),
            "{r:?}"
        );
        assert!(aus.is_empty(), "es wurde trotz Fehler etwas ausgegeben");
    }
    let befund = t.pruefen().unwrap();
    assert_eq!(befund.beschaedigt.len(), 4);
    assert!(!befund.in_ordnung());

    fs::remove_file(&pa).unwrap();
    assert!(matches!(holen(&t, &a.id), Err(Fehler::DokumentFehlt(x)) if x == a.id));
    assert_eq!(t.pruefen().unwrap().fehlend, vec![a.id.clone()]);
    // Auflisten geht weiter; ein kaputtes Dokument lässt sich entfernen.
    assert_eq!(t.auflisten().unwrap().len(), 4);
    t.entfernen(&a.id).unwrap();
    t.entfernen(&b.id).unwrap();
    assert_eq!(t.auflisten().unwrap().len(), 2);
}

#[test]
fn untergeschobene_gueltige_age_datei_wird_erkannt() {
    // Jemand ersetzt ein Dokument durch eine andere, für denselben Schlüssel
    // gültig verschlüsselte Datei. age allein würde sie entschlüsseln; die
    // Prüfsumme im Verzeichnis verhindert es.
    let (_tmp, mut t) = neu();
    let e = dazu(&mut t, "echt.pdf", b"echter Inhalt");
    let empfaenger = t.offen().unwrap().identitaet.to_public();
    let mut strom = verschluesseln(&empfaenger, Vec::new()).unwrap();
    strom.write_all(b"gefaelschter Inhalt").unwrap();
    fs::write(t.dokument_pfad(&e.id), strom.finish().unwrap()).unwrap();
    assert!(matches!(
        holen(&t, &e.id),
        Err(Fehler::DokumentBeschaedigt(_))
    ));
}

#[test]
fn verzeichnis_fehlt_beschaedigt_fremd_gefaelscht_oder_zurueckgesetzt() {
    let (_tmp, mut t) = neu();
    let inhalt = daten(50_000, 10);
    let a = dazu(&mut t, "a.pdf", &inhalt);
    let pfad = t.ordner().join(VERZEICHNISDATEI);
    let gut = fs::read(&pfad).unwrap();

    // Beschädigt (ein Bit).
    let mut roh = gut.clone();
    let n = roh.len() - 5;
    roh[n] ^= 0x80;
    fs::write(&pfad, &roh).unwrap();
    assert!(matches!(t.auflisten(), Err(Fehler::VerzeichnisBeschaedigt)));
    // Nichts wird in diesem Zustand geschrieben.
    assert!(matches!(
        t.hinzufuegen("x.pdf", None, &mut Cursor::new(b"x")),
        Err(Fehler::VerzeichnisBeschaedigt)
    ));
    assert_eq!(fs::read_dir(t.ordner().join(DOKUMENTE)).unwrap().count(), 1);

    // Abgeschnitten und leer.
    fs::write(&pfad, &gut[..gut.len() / 2]).unwrap();
    assert!(matches!(t.auflisten(), Err(Fehler::VerzeichnisBeschaedigt)));
    fs::write(&pfad, b"").unwrap();
    assert!(matches!(t.auflisten(), Err(Fehler::VerzeichnisBeschaedigt)));

    // Verzeichnis eines anderen Tresors (gleiches Passwort, anderer Schlüssel).
    let (_tmp2, mut fremd) = neu();
    dazu(&mut fremd, "fremd.pdf", b"fremd");
    fs::copy(fremd.ordner().join(VERZEICHNISDATEI), &pfad).unwrap();
    assert!(matches!(t.auflisten(), Err(Fehler::VerzeichnisBeschaedigt)));

    // Gefälscht: richtig an den Tresorschlüssel verschlüsselt (das könnte,
    // wer den öffentlichen Schlüssel kennt), aber ohne gültige Prüfsumme.
    let empfaenger = t.offen().unwrap().identitaet.to_public();
    let json = format!(
        r#"{{"format":1,"zaehler":99,"dokumente":[{{"id":"{}","name":"gefaelscht","groesse":1,"hinzugefuegt":1,"sha256":"00"}}]}}"#,
        a.id
    );
    for mac in ["0".repeat(64), "keinhex".to_string(), String::new()] {
        let mut strom = verschluesseln(&empfaenger, Vec::new()).unwrap();
        strom
            .write_all(format!("{mac}\n{json}").as_bytes())
            .unwrap();
        fs::write(&pfad, strom.finish().unwrap()).unwrap();
        assert!(matches!(t.auflisten(), Err(Fehler::VerzeichnisBeschaedigt)));
    }

    // Fehlt.
    fs::remove_file(&pfad).unwrap();
    assert!(matches!(t.auflisten(), Err(Fehler::VerzeichnisFehlt)));
    assert!(matches!(holen(&t, &a.id), Err(Fehler::VerzeichnisFehlt)));

    // Zurückgesetzt: älterer, echter Stand des Verzeichnisses.
    fs::write(&pfad, &gut).unwrap();
    assert_eq!(t.auflisten().unwrap().len(), 1);
    let b = dazu(&mut t, "b.pdf", b"neu");
    fs::write(&pfad, &gut).unwrap();
    assert!(matches!(
        t.auflisten(),
        Err(Fehler::VerzeichnisZurueckgesetzt)
    ));
    // Nach einem Neustart ist das nicht mehr erkennbar (kein Gedächtnis
    // außerhalb des Tresors) – das neuere Dokument erscheint als verwaist.
    let n = neu_oeffnen(&t, PW).unwrap();
    assert_eq!(n.auflisten().unwrap().len(), 1);
    assert_eq!(n.pruefen().unwrap().verwaist, vec![b.id.clone()]);
}

#[test]
fn wiederherstellen_ohne_verzeichnis() {
    let (_tmp, mut t) = neu();
    let ia = daten(80_000, 11);
    let a = dazu(&mut t, "a.pdf", &ia);
    let b = dazu(&mut t, "b.pdf", b"bbb");
    let pfad = t.ordner().join(VERZEICHNISDATEI);

    // Eine Datei, die nicht zu diesem Tresor gehört, und eine kaputte.
    let (_tmp2, mut fremd) = neu();
    let f = dazu(&mut fremd, "fremd.pdf", b"fremd");
    let fremd_id = "f".repeat(32);
    fs::copy(fremd.dokument_pfad(&f.id), t.dokument_pfad(&fremd_id)).unwrap();
    let kaputt_id = "e".repeat(32);
    let roh = fs::read(t.dokument_pfad(&a.id)).unwrap();
    fs::write(t.dokument_pfad(&kaputt_id), &roh[..roh.len() - 100]).unwrap();

    // Verzeichnis beschädigt: wird beiseitegelegt, nicht gelöscht.
    fs::write(&pfad, b"Datenmuell").unwrap();
    let gerettet = t.wiederherstellen().unwrap();
    assert_eq!(gerettet.len(), 2);
    assert!(gerettet
        .iter()
        .all(|e| e.name.starts_with("Wiederhergestellt ")));
    assert_eq!(holen(&t, &a.id).unwrap(), ia);
    assert_eq!(holen(&t, &b.id).unwrap(), b"bbb");
    let befund = t.pruefen().unwrap();
    assert_eq!(befund.verwaist, vec![kaputt_id.clone(), fremd_id.clone()]);
    assert_eq!(befund.fremd.len(), 1);
    assert!(befund.fremd[0].starts_with("verzeichnis.age.beschaedigt-"));

    // Verzeichnis fehlt ganz.
    fs::remove_file(&pfad).unwrap();
    let mut n = neu_oeffnen(&t, PW).unwrap();
    assert!(matches!(n.auflisten(), Err(Fehler::VerzeichnisFehlt)));
    assert_eq!(n.wiederherstellen().unwrap().len(), 2);
    assert_eq!(n.auflisten().unwrap().len(), 2);
    // Zweiter Aufruf: nichts mehr zu tun.
    assert!(n.wiederherstellen().unwrap().is_empty());
    assert_eq!(n.auflisten().unwrap().len(), 2);
}

#[test]
fn fremde_und_halb_geschriebene_dateien() {
    let (_tmp, mut t) = neu();
    let a = dazu(&mut t, "a.pdf", b"aaa");
    let o = t.ordner().to_path_buf();
    fs::write(o.join("Einkaufszettel.txt"), b"Milch").unwrap();
    fs::write(o.join(".DS_Store"), b"\0").unwrap();
    fs::create_dir(o.join("Urlaub")).unwrap();
    fs::write(o.join(DOKUMENTE).join("bild.jpg"), b"jpg").unwrap();
    fs::write(o.join(DOKUMENTE).join("kurz.age"), b"keine Kennung").unwrap();
    // Reste eines Abbruchs: halbe Dokumentdatei, halbes Verzeichnis.
    let halb = format!("{}.age.teil", "a".repeat(32));
    fs::write(
        o.join(DOKUMENTE).join(&halb),
        b"age-encryption.org/v1\n-> X2",
    )
    .unwrap();
    fs::write(o.join("verzeichnis.age.teil"), b"halb").unwrap();
    fs::write(o.join("schluessel.age.teil"), b"halb").unwrap();

    // Alles funktioniert weiter.
    assert_eq!(t.auflisten().unwrap().len(), 1);
    assert_eq!(holen(&t, &a.id).unwrap(), b"aaa");

    let befund = t.pruefen().unwrap();
    assert_eq!(
        befund.fremd,
        vec![
            ".DS_Store",
            "Einkaufszettel.txt",
            "Urlaub",
            "dokumente/bild.jpg",
            "dokumente/kurz.age"
        ]
    );
    assert_eq!(
        befund.unfertig,
        vec![
            format!("dokumente/{halb}"),
            "schluessel.age.teil".to_string(),
            "verzeichnis.age.teil".to_string()
        ]
    );
    assert!(befund.verwaist.is_empty() && befund.fehlend.is_empty());
    assert!(!befund.in_ordnung());

    // Schreiben geht trotz der Reste; die vorläufigen Dateien von Verzeichnis
    // und Schlüsseldatei werden dabei ersetzt und verbraucht.
    let b = dazu(&mut t, "b.pdf", b"bbb");
    t.passwort_aendern(PW, PW).unwrap();
    assert_eq!(
        t.pruefen().unwrap().unfertig,
        vec![format!("dokumente/{halb}")]
    );
    fs::write(o.join("verzeichnis.age.teil"), b"halb").unwrap();

    assert_eq!(t.aufraeumen().unwrap(), 2);
    let befund = t.pruefen().unwrap();
    assert!(befund.in_ordnung());
    assert_eq!(befund.fremd.len(), 5);
    assert_eq!(fs::read(o.join("Einkaufszettel.txt")).unwrap(), b"Milch");
    assert_eq!(holen(&t, &b.id).unwrap(), b"bbb");
}

/// Liefert einige Bytes und bricht dann ab (gezogener Stick, abgebrochenes Hochladen).
struct BrichtAb(usize);

impl Read for BrichtAb {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.0 == 0 {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "Abbruch"));
        }
        let n = buf.len().min(self.0);
        buf[..n].fill(0x5a);
        self.0 -= n;
        Ok(n)
    }
}

/// Nimmt einige Bytes an und meldet dann „Datenträger voll“.
struct Voll(usize);

impl Write for Voll {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.0 < buf.len() {
            return Err(io::Error::new(io::ErrorKind::StorageFull, "voll"));
        }
        self.0 -= buf.len();
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn abbruch_beim_hinzufuegen_hinterlaesst_nichts() {
    let (_tmp, mut t) = neu();
    let a = dazu(&mut t, "a.pdf", b"aaa");
    let vorher = alle_dateien(t.ordner());
    let r = t.hinzufuegen("gross.pdf", None, &mut BrichtAb(300_000));
    assert!(matches!(r, Err(Fehler::EinAusgabe(_))), "{r:?}");
    assert_eq!(alle_dateien(t.ordner()), vorher);
    assert_eq!(t.auflisten().unwrap(), vec![a]);
    assert!(t.pruefen().unwrap().in_ordnung());
}

#[test]
fn voller_datentraeger_beim_lesen_ist_kein_beschaedigtes_dokument() {
    let (_tmp, mut t) = neu();
    let a = dazu(&mut t, "a.pdf", &daten(200_000, 12));
    let r = t.lesen(&a.id, &mut Voll(100_000));
    assert!(
        matches!(&r, Err(Fehler::EinAusgabe(e)) if e.kind() == io::ErrorKind::StorageFull),
        "{r:?}"
    );
    assert_eq!(holen(&t, &a.id).unwrap().len(), 200_000);
}

/// Schreiben scheitert (hier: Ordner schreibgeschützt; für den Kern dasselbe
/// wie ein voller Datenträger): Der Tresor bleibt, wie er war.
#[cfg(unix)]
#[test]
fn schreibfehler_lassen_den_tresor_unveraendert() {
    use std::os::unix::fs::PermissionsExt;
    let (_tmp, mut t) = neu();
    let a = dazu(&mut t, "a.pdf", b"aaa");
    let vorher = alle_dateien(t.ordner());
    let sperre = |p: &Path, modus: u32| {
        fs::set_permissions(p, fs::Permissions::from_mode(modus)).unwrap();
    };
    let dokumente = t.ordner().join(DOKUMENTE);
    let wurzel = t.ordner().to_path_buf();

    // Dokumentordner nicht beschreibbar: Hinzufügen scheitert.
    sperre(&dokumente, 0o500);
    if fs::write(dokumente.join("probe"), b"x").is_ok() {
        // Als root greifen Dateirechte nicht; dann lässt sich das hier nicht prüfen.
        fs::remove_file(dokumente.join("probe")).unwrap();
        sperre(&dokumente, 0o700);
        return;
    }
    let r = t.hinzufuegen("b.pdf", None, &mut Cursor::new(b"bbb"));
    assert!(matches!(r, Err(Fehler::EinAusgabe(_))), "{r:?}");
    sperre(&dokumente, 0o700);

    // Tresorordner nicht beschreibbar: Das Dokument wird noch geschrieben, das
    // Verzeichnis nicht – die Dokumentdatei wird wieder entfernt. Umbenennen,
    // Entfernen und Passwortwechsel scheitern, ohne etwas zu verändern.
    sperre(&wurzel, 0o500);
    let r = t.hinzufuegen("b.pdf", None, &mut Cursor::new(b"bbb"));
    assert!(matches!(r, Err(Fehler::EinAusgabe(_))), "{r:?}");
    assert!(matches!(
        t.umbenennen(&a.id, "neu.pdf"),
        Err(Fehler::EinAusgabe(_))
    ));
    assert!(matches!(t.entfernen(&a.id), Err(Fehler::EinAusgabe(_))));
    assert!(matches!(
        t.passwort_aendern(PW, "Zwiebel-Laterne-Moos-Kachel-Wolke"),
        Err(Fehler::EinAusgabe(_))
    ));
    sperre(&wurzel, 0o700);

    assert_eq!(alle_dateien(t.ordner()), vorher);
    let n = neu_oeffnen(&t, PW).unwrap();
    assert_eq!(n.auflisten().unwrap(), vec![a.clone()]);
    assert_eq!(holen(&n, &a.id).unwrap(), b"aaa");
}

#[test]
fn schluesseldatei_fehlt_oder_ist_beschaedigt() {
    let (_tmp, t) = neu();
    let pfad = t.ordner().join(SCHLUESSELDATEI);
    let gut = fs::read(&pfad).unwrap();
    let versuch = |bytes: &[u8]| {
        fs::write(&pfad, bytes).unwrap();
        neu_oeffnen(&t, PW).err()
    };

    assert!(matches!(
        versuch(b"kein age"),
        Some(Fehler::SchluesseldateiBeschaedigt)
    ));
    assert!(matches!(
        versuch(b""),
        Some(Fehler::SchluesseldateiBeschaedigt)
    ));
    assert!(matches!(
        versuch(&gut[..gut.len() / 3]),
        Some(Fehler::SchluesseldateiBeschaedigt)
    ));
    // Abgeschnittener Inhalt bei heilem Kopf.
    assert!(matches!(
        versuch(&gut[..gut.len() - 10]),
        Some(Fehler::SchluesseldateiBeschaedigt)
    ));
    // Jedes einzelne gekippte Bit wird bemerkt (als falsches Passwort oder
    // als Beschädigung – nie als Erfolg).
    for i in (0..gut.len()).step_by(7) {
        let mut roh = gut.clone();
        roh[i] ^= 0x04;
        let f = versuch(&roh);
        assert!(
            matches!(
                f,
                Some(Fehler::SchluesseldateiBeschaedigt | Fehler::FalschesPasswort)
            ),
            "Byte {i}: {f:?}"
        );
    }
    // Manipulierter Arbeitsfaktor: wird abgelehnt, bevor gerechnet wird.
    let text = String::from_utf8_lossy(&gut).into_owned();
    let kopfende = text.find("\n---").unwrap();
    let zeile = text[..kopfende].find("-> scrypt ").unwrap();
    let zeilenende = zeile + text[zeile..].find('\n').unwrap();
    assert!(text[zeile..zeilenende].ends_with(&format!(" {SCHNELL}")));
    let mut roh = gut[..zeilenende - 1].to_vec();
    roh.extend_from_slice(b"40");
    roh.extend_from_slice(&gut[zeilenende..]);
    let start = std::time::Instant::now();
    assert!(matches!(versuch(&roh), Some(Fehler::ZuVielRechenarbeit)));
    assert!(start.elapsed().as_secs() < 5);

    // Eine age-Datei ohne Passwort (an einen Schlüssel verschlüsselt).
    let fremd = fs::read(t.ordner().join(VERZEICHNISDATEI)).unwrap();
    assert!(matches!(
        versuch(&fremd),
        Some(Fehler::SchluesseldateiBeschaedigt)
    ));

    fs::remove_file(&pfad).unwrap();
    assert!(matches!(
        Tresor::oeffnen(t.ordner()),
        Err(Fehler::KeinTresor)
    ));
    assert!(!Tresor::vorhanden(t.ordner()));

    // Heile Datei: geht wieder.
    assert!(versuch(&gut).is_none());
}

#[test]
fn neueres_format_wird_abgelehnt_statt_falsch_gelesen() {
    let (_tmp, t) = neu();
    let offen = t.offen().unwrap();
    let text = schluessel_text(offen).replace(
        &format!("{KOPF_FORMAT}{FORMAT}"),
        &format!("{KOPF_FORMAT}{}", FORMAT + 1),
    );
    assert!(matches!(
        schluessel_auswerten(&text),
        Err(Fehler::FormatZuNeu(2))
    ));
    assert!(matches!(
        schluessel_auswerten("AGE-SECRET-KEY-1QQQ"),
        Err(Fehler::SchluesseldateiBeschaedigt)
    ));

    let mut strom = verschluesseln(&offen.identitaet.to_public(), Vec::new()).unwrap();
    let json = br#"{"format":7,"zaehler":1,"dokumente":[],"neu":true}"#;
    let mac = hex::encode(verzeichnis_mac(&offen.pruef, json).finalize().into_bytes());
    strom.write_all(mac.as_bytes()).unwrap();
    strom.write_all(b"\n").unwrap();
    strom.write_all(json).unwrap();
    fs::write(t.ordner().join(VERZEICHNISDATEI), strom.finish().unwrap()).unwrap();
    assert!(matches!(t.auflisten(), Err(Fehler::FormatZuNeu(7))));
}

#[test]
fn anlegen_ueberschreibt_nichts_und_lehnt_schwache_passwoerter_ab() {
    let (tmp, t) = neu();
    assert!(matches!(
        Tresor::anlegen_mit(t.ordner(), PW, SCHNELL),
        Err(Fehler::SchonVorhanden)
    ));

    // Schlüsseldatei weg, Dokumente noch da: auch dann nichts überschreiben.
    let mut t = t;
    dazu(&mut t, "a.pdf", b"aaa");
    fs::remove_file(t.ordner().join(SCHLUESSELDATEI)).unwrap();
    assert!(matches!(
        Tresor::anlegen_mit(t.ordner(), PW, SCHNELL),
        Err(Fehler::SchonVorhanden)
    ));

    let leer = tmp.path().join("neu");
    for schwach in ["", "kurz", "passwort1234", "aaaaaaaaaaaaaaaa"] {
        assert!(matches!(
            Tresor::anlegen_mit(&leer, schwach, SCHNELL),
            Err(Fehler::PasswortZuSchwach(_))
        ));
    }
    assert!(!leer.exists());
    assert!(matches!(Tresor::oeffnen(&leer), Err(Fehler::KeinTresor)));

    // In einem vorhandenen Ordner mit fremden Dateien geht es; sie bleiben.
    fs::create_dir(&leer).unwrap();
    fs::write(leer.join("notiz.txt"), b"bleibt").unwrap();
    let n = Tresor::anlegen_mit(&leer, PW, SCHNELL).unwrap();
    assert_eq!(fs::read(leer.join("notiz.txt")).unwrap(), b"bleibt");
    assert!(n.pruefen().unwrap().in_ordnung());
}

/// Misst die echte Schlüsselableitung auf diesem Rechner. Aufruf:
/// `cargo test -p funkloch-tresor --release -- --ignored --nocapture messen`
#[test]
#[ignore = "Messung, dauert einige Sekunden"]
fn schluesselableitung_messen() {
    let tmp = tempfile::tempdir().unwrap();
    for log_n in [15u8, 16, 17, ARBEITSFAKTOR, 19, 20] {
        let ordner = tmp.path().join(format!("t{log_n}"));
        Tresor::anlegen_mit(&ordner, PW, log_n).unwrap();
        let mut t = Tresor::oeffnen(&ordner).unwrap();
        let mut zeiten = Vec::new();
        for _ in 0..3 {
            let start = std::time::Instant::now();
            t.entsperren(PW).unwrap();
            zeiten.push(start.elapsed().as_millis());
            t.sperren();
        }
        let start = std::time::Instant::now();
        assert!(t.entsperren("falsches passwort hier").is_err());
        let falsch = start.elapsed().as_millis();
        println!(
            "log_n {log_n:2} ({:4} MiB): entsperren {zeiten:?} ms, falsches Passwort {falsch} ms",
            (1u64 << log_n) / 1024
        );
    }
}
