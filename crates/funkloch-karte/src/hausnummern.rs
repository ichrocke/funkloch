//! Hausnummernsuche: Adresspakete (`.adressen`, Format in [`crate::adressen`])
//! finden und im Hintergrund öffnen.
//!
//! Der Launcher übergibt alle Dateien eines Pakets, deren Endung das Modul
//! annimmt (`accepts_packs = ["pmtiles", "adressen"]`), als `--pack <datei>`.
//! Dateien mit der Endung `.adressen` sind keine Karten: [`trennen`] nimmt sie
//! aus der Liste, [`Adressbestand::laden`] öffnet sie (die Prüfsumme liest die
//! ganze Datei, deshalb im Hintergrund). Eine unbrauchbare Datei fehlt nur der
//! Hausnummernsuche; sie wird protokolliert, sonst läuft alles weiter.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{RwLock, RwLockReadGuard};
use std::time::Instant;

use crate::adressen::{Adressen, Kopf};

/// Dateiendung der Adresspakete (ohne Punkt).
pub const ENDUNG: &str = "adressen";

/// Ist das (dem Namen nach) ein Adresspaket?
pub fn ist_adressdatei(p: &Path) -> bool {
    p.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ENDUNG))
}

/// Teilt die `--pack`-Angaben in Kartenpakete und Adresspakete. Ordner bleiben
/// bei den Karten (die `packs` selbst nach `.pmtiles` durchsucht); ihre
/// `.adressen`-Dateien kommen zusätzlich zu den Adresspaketen.
pub fn trennen(pfade: &[PathBuf]) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut karten, mut adressen) = (Vec::new(), Vec::new());
    for p in pfade {
        if p.is_dir() {
            if let Ok(rd) = std::fs::read_dir(p) {
                let mut found: Vec<PathBuf> = rd
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|f| f.is_file() && ist_adressdatei(f))
                    .collect();
                found.sort();
                adressen.extend(found);
            }
            karten.push(p.clone());
        } else if ist_adressdatei(p) {
            adressen.push(p.clone());
        } else {
            karten.push(p.clone());
        }
    }
    (karten, adressen)
}

/// Ein geöffnetes Adresspaket.
pub struct Quelle {
    /// Dateiname (für Protokoll und Lizenzseite).
    pub datei: String,
    /// Der Leser.
    pub adressen: Adressen,
}

/// Alle Adresspakete. Bis [`Adressbestand::laden`] fertig ist, gibt es nur die
/// schon geöffneten (die Suche liefert solange ggf. keine Hausnummern).
#[derive(Default)]
pub struct Adressbestand {
    fertig: AtomicBool,
    quellen: RwLock<Vec<Quelle>>,
}

impl Adressbestand {
    /// Ein fertiger Bestand (für Tests).
    pub fn mit(quellen: Vec<Quelle>) -> Self {
        let b = Self::default();
        *b.quellen.write().unwrap_or_else(|e| e.into_inner()) = quellen;
        b.fertig.store(true, Ordering::Release);
        b
    }

    /// Öffnet die Dateien nacheinander (im aufrufenden Thread). Doppelt
    /// angegebene Dateien werden einmal geöffnet; Fehler landen nur im Protokoll.
    pub fn laden(&self, pfade: &[PathBuf], log: &mut dyn FnMut(String)) {
        let mut gesehen = std::collections::HashSet::new();
        for p in pfade {
            let canon = std::fs::canonicalize(p).unwrap_or_else(|_| p.clone());
            if !gesehen.insert(canon) {
                continue;
            }
            let datei = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.display().to_string());
            let t = Instant::now();
            match Adressen::oeffnen(p) {
                Ok(a) => {
                    let k = a.kopf();
                    log(format!(
                        "Adresspaket „{datei}“: {} Adressen in {} Gruppen, Gebiet „{}“, Stand {} ({} ms)",
                        a.anzahl(),
                        a.gruppen_anzahl(),
                        k.gebiet,
                        k.stand,
                        t.elapsed().as_millis()
                    ));
                    self.quellen
                        .write()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(Quelle { datei, adressen: a });
                }
                Err(e) => log(format!(
                    "Adresspaket „{datei}“ übersprungen, Hausnummernsuche dafür nicht möglich: {e}"
                )),
            }
        }
        self.fertig.store(true, Ordering::Release);
    }

    /// Ist das Laden abgeschlossen?
    pub fn fertig(&self) -> bool {
        self.fertig.load(Ordering::Acquire)
    }

    /// Die geöffneten Adresspakete.
    pub fn quellen(&self) -> RwLockReadGuard<'_, Vec<Quelle>> {
        self.quellen.read().unwrap_or_else(|e| e.into_inner())
    }

    /// Dateiname und Kopf aller geöffneten Pakete (für die Lizenzseite).
    pub fn koepfe(&self) -> Vec<(String, Kopf)> {
        self.quellen()
            .iter()
            .map(|q| (q.datei.clone(), q.adressen.kopf().clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adressen::{schreiben, Adresse, Quelle as Herkunft, Sammler, LIZENZ_OSM};

    pub(crate) fn paket(adressen: &[(&str, &str, &str, &str, f64, f64)]) -> Vec<u8> {
        let mut s = Sammler::new();
        for &(strasse, nummer, plz, ort, lon, lat) in adressen {
            s.hinzufuegen(&Adresse {
                strasse,
                nummer,
                plz,
                ort,
                lon,
                lat,
                quelle: Herkunft::Punkt,
            })
            .unwrap();
        }
        let kopf = Kopf {
            gebiet: "test".into(),
            stand: "2026-11-30T21:21:02Z".into(),
            quelle: "test.osm.pbf".into(),
            lizenz: LIZENZ_OSM.into(),
            werkzeug: "tests".into(),
        };
        let mut out = Vec::new();
        schreiben(&mut out, &kopf, s).unwrap();
        out
    }

    #[test]
    fn trennt_adresspakete_von_karten() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.adressen"), b"x").unwrap();
        std::fs::write(dir.path().join("a.ADRESSEN"), b"x").unwrap();
        std::fs::write(dir.path().join("k.pmtiles"), b"x").unwrap();
        let (k, a) = trennen(&[
            PathBuf::from("stadt.pmtiles"),
            PathBuf::from("stadt.adressen"),
            dir.path().to_path_buf(),
        ]);
        assert_eq!(
            k,
            vec![PathBuf::from("stadt.pmtiles"), dir.path().to_path_buf()]
        );
        assert_eq!(
            a,
            vec![
                PathBuf::from("stadt.adressen"),
                dir.path().join("a.ADRESSEN"),
                dir.path().join("b.adressen"),
            ]
        );
    }

    #[test]
    fn laedt_mehrere_und_ueberspringt_kaputte() {
        let dir = tempfile::tempdir().unwrap();
        let gut = dir.path().join("gut.adressen");
        std::fs::write(
            &gut,
            paket(&[("Hauptstraße", "1", "33602", "Bielefeld", 8.53, 52.02)]),
        )
        .unwrap();
        let mut kaputt = paket(&[("Weg", "2", "", "", 8.6, 52.1)]);
        let n = kaputt.len();
        kaputt[n - 3] ^= 0xff; // Prüfsumme stimmt nicht mehr
        let k = dir.path().join("kaputt.adressen");
        std::fs::write(&k, kaputt).unwrap();
        let fehlt = dir.path().join("fehlt.adressen");
        let b = Adressbestand::default();
        assert!(!b.fertig());
        let mut log = Vec::new();
        b.laden(&[gut.clone(), k, fehlt, gut], &mut |m| log.push(m));
        assert!(b.fertig());
        assert_eq!(b.quellen().len(), 1, "{log:?}");
        assert_eq!(b.koepfe()[0].0, "gut.adressen");
        assert_eq!(b.koepfe()[0].1.gebiet, "test");
        assert_eq!(log.len(), 3, "{log:?}");
        assert!(log[1].contains("kaputt.adressen") && log[1].contains("übersprungen"));
        assert!(log[2].contains("fehlt.adressen"));
    }
}
