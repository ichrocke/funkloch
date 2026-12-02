//! Zwischenspeicher der entpackten Modelle: `<daten>/modelle/<von>-<nach>/`.
//!
//! Die Sprachpakete enthalten die unveränderten `.zst`-Dateien von Mozilla. Der
//! Worker braucht sie entpackt (Marian liest die Modelle ganz in ausgerichteten
//! Speicher; zstd im C++-Teil wäre eine weitere Bibliothek im Bau). Entpackt wird
//! hier, in reinem Rust (`ruzstd`), beim ersten Bedarf einer Richtung:
//!
//! - in einen neuen Ordner `.neu-<von>-<nach>-…`, dann per Umbenennen an seinen
//!   Platz (der alte Stand wird vorher zur Seite gelegt und danach gelöscht);
//! - eine Stempeldatei `.quelle` hält fest, woraus entpackt wurde (Pfad, Größe und
//!   Änderungszeit jeder `.zst`) und wie groß jede entpackte Datei ist. Stimmt
//!   etwas nicht mehr (neue Paketversion, abgeschnittene Datei), wird neu entpackt.
//!   Den Inhalt der `.zst` hat der Launcher beim Laden per SHA-256 geprüft.
//! - [`Speicher::aufraeumen`] entfernt beim Start Richtungen, deren Paket nicht
//!   mehr da ist, und Reste abgebrochener Läufe.
//!
//! Der Ordner ist ein Zwischenspeicher: Sicherungen lassen ihn aus, das Aufräumen
//! im Launcher darf ihn löschen (`funkloch_core::sicherung::AUSGELASSEN`).

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

use crate::pakete::{self, Richtung};

/// Name der Stempeldatei in jedem Richtungsordner.
const STEMPEL: &str = ".quelle";
/// Höchstgröße einer entpackten Datei (die größten Mozilla-Modelle haben ~70 MB).
pub const MAX_ENTPACKT: u64 = 1 << 30;

/// Der Zwischenspeicher.
#[derive(Debug, Clone)]
pub struct Speicher {
    wurzel: PathBuf,
}

impl Speicher {
    /// Zwischenspeicher unter `wurzel` (wird bei Bedarf angelegt).
    pub fn new(wurzel: PathBuf) -> Self {
        Speicher { wurzel }
    }

    /// Ordner, den der Worker als `--modelle` bekommt.
    pub fn wurzel(&self) -> &Path {
        &self.wurzel
    }

    /// Sorgt dafür, dass die Richtung entpackt und aktuell ist.
    pub fn bereitstellen(&self, r: &Richtung) -> Result<(), String> {
        let soll = stempel(r)?;
        let ziel = self.wurzel.join(r.ordner());
        if aktuell(&ziel, &soll) {
            return Ok(());
        }
        std::fs::create_dir_all(&self.wurzel)
            .map_err(|e| format!("{}: {e}", self.wurzel.display()))?;
        static ZAEHLER: AtomicU64 = AtomicU64::new(0);
        let n = ZAEHLER.fetch_add(1, Ordering::Relaxed);
        let kennung = format!("{}-{}-{n}", r.ordner(), std::process::id());
        let neu = self.wurzel.join(format!(".neu-{kennung}"));
        let alt = self.wurzel.join(format!(".alt-{kennung}"));
        entfernen(&neu);
        let ergebnis = (|| {
            std::fs::create_dir(&neu).map_err(|e| format!("{}: {e}", neu.display()))?;
            let mut zeilen = Vec::new();
            for d in &r.dateien {
                let n = entpacken(&d.quelle, &neu.join(&d.name))?;
                zeilen.push(format!("{}\t{n}", d.name));
            }
            // Stempel zuletzt: Ein Ordner ohne passenden Stempel gilt nie als fertig.
            let text = format!("{soll}{}\n", zeilen.join("\n"));
            std::fs::write(neu.join(STEMPEL), text).map_err(|e| format!("Stempel: {e}"))?;
            if std::fs::symlink_metadata(&ziel).is_ok() {
                std::fs::rename(&ziel, &alt).map_err(|e| format!("{}: {e}", ziel.display()))?;
            }
            std::fs::rename(&neu, &ziel).map_err(|e| format!("{}: {e}", ziel.display()))
        })();
        entfernen(&alt);
        if ergebnis.is_err() {
            entfernen(&neu);
        }
        ergebnis
    }

    /// Entfernt Richtungsordner, die nicht in `behalten` stehen, und Reste
    /// (`.neu-*`, `.alt-*`). Andere Dateien bleiben liegen.
    pub fn aufraeumen(&self, behalten: &BTreeSet<String>) {
        let Ok(rd) = std::fs::read_dir(&self.wurzel) else {
            return;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let rest = name.starts_with(".neu-") || name.starts_with(".alt-");
            let richtung = !name.starts_with('.')
                && pakete::zerlege(&format!("{name}.x.zst")).is_some()
                && !behalten.contains(&name);
            if rest || richtung {
                entfernen(&e.path());
            }
        }
    }
}

/// Erwarteter Stempelanfang: je Quelldatei Name, Pfad, Größe, Änderungszeit.
fn stempel(r: &Richtung) -> Result<String, String> {
    let mut s = String::from("funkloch-uebersetzer 1\n");
    for d in &r.dateien {
        let m = std::fs::metadata(&d.quelle).map_err(|e| format!("{}: {e}", d.quelle.display()))?;
        let zeit = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        s.push_str(&format!(
            "{}\t{}\t{}\t{zeit}\n",
            d.name,
            d.quelle.display(),
            m.len()
        ));
    }
    s.push_str("--\n");
    Ok(s)
}

/// Passt der Ordner zum Stempel, und haben alle entpackten Dateien ihre Größe?
fn aktuell(ordner: &Path, soll: &str) -> bool {
    let Ok(ist) = std::fs::read_to_string(ordner.join(STEMPEL)) else {
        return false;
    };
    let Some(groessen) = ist.strip_prefix(soll) else {
        return false;
    };
    let mut n = 0;
    for zeile in groessen.lines().filter(|l| !l.is_empty()) {
        let Some((name, groesse)) = zeile.split_once('\t') else {
            return false;
        };
        let passt = std::fs::symlink_metadata(ordner.join(name))
            .is_ok_and(|m| m.is_file() && Some(m.len()) == groesse.parse().ok());
        if !passt {
            return false;
        }
        n += 1;
    }
    n == soll.lines().count() - 2
}

/// Entpackt eine `.zst`-Datei (auch mit mehreren Frames) nach `ziel`; liefert die Größe.
pub fn entpacken(quelle: &Path, ziel: &Path) -> Result<u64, String> {
    let fehler = |e: &dyn std::fmt::Display| format!("{}: {e}", quelle.display());
    let f = std::fs::File::open(quelle).map_err(|e| fehler(&e))?;
    let mut ein = BufReader::new(f);
    let mut aus = std::io::BufWriter::new(std::fs::File::create(ziel).map_err(|e| fehler(&e))?);
    let mut gesamt: u64 = 0;
    let mut frames = 0;
    while !ein.fill_buf().map_err(|e| fehler(&e))?.is_empty() {
        let dec = ruzstd::decoding::StreamingDecoder::new(&mut ein)
            .map_err(|e| fehler(&format!("zstd: {e}")))?;
        let rest = MAX_ENTPACKT.saturating_sub(gesamt) + 1;
        let n = std::io::copy(&mut dec.take(rest), &mut aus)
            .map_err(|e| fehler(&format!("zstd: {e}")))?;
        gesamt += n;
        if gesamt > MAX_ENTPACKT {
            return Err(fehler(&"entpackt größer als erlaubt"));
        }
        frames += 1;
    }
    if frames == 0 {
        return Err(fehler(&"leere Datei"));
    }
    aus.flush().map_err(|e| fehler(&e))?;
    aus.into_inner()
        .map_err(|e| fehler(&e.error()))?
        .sync_all()
        .map_err(|e| fehler(&e))?;
    Ok(gesamt)
}

/// Löscht Datei oder Ordner; folgt keinen Links (ein Link wird selbst entfernt).
fn entfernen(p: &Path) {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => {
            let _ = std::fs::remove_dir_all(p);
        }
        Ok(_) => {
            let _ = std::fs::remove_file(p);
        }
        Err(_) => {}
    }
}

/// Liest eine Datei ganz (für Tests).
#[cfg(test)]
fn lies(p: &Path) -> Vec<u8> {
    let mut v = Vec::new();
    std::fs::File::open(p).unwrap().read_to_end(&mut v).unwrap();
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pakete::einlesen;

    fn zst(daten: &[u8]) -> Vec<u8> {
        ruzstd::encoding::compress_to_vec(daten, ruzstd::encoding::CompressionLevel::Fastest)
    }

    fn paket(dir: &Path, von: &str, nach: &str, inhalt: &str) -> Vec<PathBuf> {
        let k = format!("{von}{nach}");
        [
            "model.K.intgemm.alphas.bin",
            "lex.50.50.K.s2t.bin",
            "vocab.K.spm",
        ]
        .iter()
        .map(|n| {
            let name = format!("{von}-{nach}.{}.zst", n.replace('K', &k));
            let p = dir.join(name);
            std::fs::write(&p, zst(format!("{inhalt}:{n}").as_bytes())).unwrap();
            p
        })
        .collect()
    }

    #[test]
    fn entpackt_einmal_und_bei_aenderung_neu() {
        let t = tempfile::tempdir().unwrap();
        let src = t.path().join("packs");
        std::fs::create_dir(&src).unwrap();
        let pfade = paket(&src, "de", "en", "eins");
        let p = einlesen(&pfade);
        let r = &p.richtungen[&("de".into(), "en".into())];
        let s = Speicher::new(t.path().join("modelle"));
        s.bereitstellen(r).unwrap();
        let modell = s.wurzel().join("de-en/model.deen.intgemm.alphas.bin");
        assert_eq!(lies(&modell), b"eins:model.K.intgemm.alphas.bin");
        // Zweiter Aufruf: nichts zu tun (Datei bleibt dieselbe).
        let vorher = std::fs::metadata(&modell).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        s.bereitstellen(r).unwrap();
        assert_eq!(
            std::fs::metadata(&modell).unwrap().modified().unwrap(),
            vorher
        );
        // Abgeschnittene entpackte Datei → neu entpacken.
        std::fs::write(&modell, b"kaputt").unwrap();
        s.bereitstellen(r).unwrap();
        assert_eq!(lies(&modell), b"eins:model.K.intgemm.alphas.bin");
        // Neue Paketfassung (andere Größe) → neu entpacken, keine Reste.
        let pfade = paket(&src, "de", "en", "zwei-neu");
        let p = einlesen(&pfade);
        s.bereitstellen(&p.richtungen[&("de".into(), "en".into())])
            .unwrap();
        assert_eq!(lies(&modell), b"zwei-neu:model.K.intgemm.alphas.bin");
        let namen: Vec<String> = std::fs::read_dir(s.wurzel())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(namen, ["de-en"]);
    }

    #[test]
    fn mehrere_frames_und_kaputte_dateien() {
        let t = tempfile::tempdir().unwrap();
        let q = t.path().join("x.zst");
        let mut d = zst(b"Hallo ");
        d.extend(zst(b"Welt"));
        std::fs::write(&q, &d).unwrap();
        let z = t.path().join("x");
        assert_eq!(entpacken(&q, &z).unwrap(), 10);
        assert_eq!(lies(&z), b"Hallo Welt");
        std::fs::write(&q, b"kein zstd").unwrap();
        assert!(entpacken(&q, &z).is_err());
        std::fs::write(&q, b"").unwrap();
        assert!(entpacken(&q, &z).is_err());
        let mut halb = zst(&vec![7u8; 100_000]);
        halb.truncate(halb.len() / 2);
        std::fs::write(&q, &halb).unwrap();
        assert!(entpacken(&q, &z).is_err());
    }

    #[test]
    fn fehler_hinterlassen_nichts() {
        let t = tempfile::tempdir().unwrap();
        let pfade = paket(t.path(), "de", "en", "a");
        std::fs::write(&pfade[0], b"kaputt").unwrap();
        let p = einlesen(&pfade);
        let s = Speicher::new(t.path().join("modelle"));
        assert!(s
            .bereitstellen(&p.richtungen[&("de".into(), "en".into())])
            .is_err());
        assert_eq!(std::fs::read_dir(s.wurzel()).unwrap().count(), 0);
    }

    #[test]
    fn aufraeumen_laesst_fremdes_liegen() {
        let t = tempfile::tempdir().unwrap();
        let w = t.path().join("modelle");
        for d in ["de-en", "en-fr", ".neu-de-en-1-0", ".alt-x"] {
            std::fs::create_dir_all(w.join(d)).unwrap();
        }
        std::fs::write(w.join("notiz.txt"), b"x").unwrap();
        let s = Speicher::new(w.clone());
        s.aufraeumen(&BTreeSet::from(["de-en".to_string()]));
        let mut namen: Vec<String> = std::fs::read_dir(&w)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        namen.sort();
        assert_eq!(namen, ["de-en", "notiz.txt"]);
    }
}
