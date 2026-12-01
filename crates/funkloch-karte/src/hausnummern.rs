//! Hausnummernsuche: Adresspakete (`.adressen`, Format in [`crate::adressen`])
//! finden und im Hintergrund öffnen, Eingaben wie „Musterstraße 12, Bielefeld“
//! zerlegen ([`zerlegen`]), über die Straßensuche auflösen ([`suchen`]) und die
//! Trefferliste zusammenstellen ([`zusammenstellen`]).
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

use crate::adressen::{erweitert, Adressen, Guete, Hausnummer, Kopf};
use crate::orte::dist_km;
use crate::strassen::{self, Strassen, StreetHit};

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

    /// Sucht die Eingabe als „Straße Hausnummer“ in allen geöffneten
    /// Adresspaketen. Ohne Adresspaket oder ohne Hausnummer in der Eingabe:
    /// leeres Ergebnis (dann bleibt die Trefferliste wie ohne Hausnummernsuche).
    pub fn suchen(&self, strassen: &Strassen, q: &str, center: Option<(f64, f64)>) -> Ergebnis {
        let quellen = self.quellen();
        if quellen.is_empty() {
            return Ergebnis::default();
        }
        let Some(d) = zerlegen(q) else {
            return Ergebnis::default();
        };
        let hits = strassen.search(&d.strassenanfrage(), center, STRASSEN_JE_ANFRAGE);
        let pakete: Vec<&Adressen> = quellen.iter().map(|q| &q.adressen).collect();
        suchen(&pakete, &hits, &d)
    }
}

/// So viele Straßen fragt die Hausnummernsuche bei der Straßensuche an.
const STRASSEN_JE_ANFRAGE: usize = 8;
/// Adressen gelten bis zu diesem Abstand als dieselbe (aus zwei Straßenstücken
/// oder zwei Adresspaketen gefunden).
const GLEICH_M: f64 = 30.0;
/// Höchstens so viele gute Treffer je Straßenstück.
const JE_STRASSE: usize = 4;
/// Erweiterung der Straßenausdehnung für die Zuordnung der Adressen.
const BEREICH_M: f64 = 100.0;

// ---------------------------------------------------------------------------
// Eingabe zerlegen

/// Eine Deutung der Eingabe als Straße mit Hausnummer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deutung {
    /// Straßenteil wie eingegeben („Musterstr.“).
    pub strasse: String,
    /// Hausnummer, einheitlich geschrieben („12a“ für „12 a“).
    pub nummer: String,
    /// PLZ hinter dem Komma („…, 33602 Bielefeld“).
    pub plz: Option<String>,
    /// Ort hinter dem Komma.
    pub ort: Option<String>,
}

impl Deutung {
    /// Anfrage an die Straßensuche: „Straße“ oder „Straße, Ort“.
    pub fn strassenanfrage(&self) -> String {
        match &self.ort {
            Some(o) => format!("{}, {o}", self.strasse),
            None => self.strasse.clone(),
        }
    }
}

/// Nur Ziffern?
fn ziffern(t: &str) -> bool {
    !t.is_empty() && t.chars().all(|c| c.is_ascii_digit())
}

/// Beginnt das Stück als Hausnummer? Ziffer vorn, höchstens sechs Ziffern am
/// Stück, kein Ordnungszahl-Punkt am Ende („17.“).
fn nummer_stueck(t: &str) -> bool {
    let n = t.chars().take_while(char::is_ascii_digit).count();
    (1..=6).contains(&n) && !t.ends_with('.') && Hausnummer::lesen(t).is_some()
}

/// Zerlegt „Straße Hausnummer[, [PLZ] Ort]“. Die Hausnummer ist das letzte
/// Stück vor dem Komma (bzw. am Ende) und beginnt mit einer Ziffer: „12“,
/// „12a“, „12 a“, „3-5“, „3 - 5“, „12/1“. Davor muss ein Straßenname mit
/// Buchstaben stehen; „Nr.“ davor fällt weg. „12 Musterstraße“ wird nicht
/// umgedeutet, „Straße des 17. Juni“ hat keine Hausnummer. Straßen, deren Name
/// auf eine Zahl endet („An der B 61“, „Weg 4“), ergeben trotzdem eine
/// Deutung – die Suche mit der ganzen Eingabe läuft zusätzlich und geht vor
/// (siehe [`zusammenstellen`]).
pub fn zerlegen(q: &str) -> Option<Deutung> {
    let (vor, nach) = match q.split_once(',') {
        Some((v, n)) => (v, Some(n.trim())),
        None => (q, None),
    };
    let w: Vec<&str> = vor.split_whitespace().collect();
    let n = w.len();
    if n < 2 {
        return None;
    }
    let (nummer, rest) = if n >= 4 && ziffern(w[n - 1]) && w[n - 2] == "-" && ziffern(w[n - 3]) {
        // „3 - 5“
        (format!("{}-{}", w[n - 3], w[n - 1]), n - 3)
    } else if n >= 3
        && ziffern(w[n - 2])
        && (1..=3).contains(&w[n - 1].chars().count())
        && w[n - 1].chars().all(char::is_alphabetic)
    {
        // „12 a“
        (format!("{} {}", w[n - 2], w[n - 1]), n - 2)
    } else if nummer_stueck(w[n - 1]) {
        (w[n - 1].to_string(), n - 1)
    } else {
        return None;
    };
    let mut strasse = &w[..rest];
    if let Some((last, davor)) = strasse.split_last() {
        let l = last.to_lowercase();
        if matches!(
            l.as_str(),
            "nr" | "nr." | "hausnr" | "hausnr." | "hausnummer"
        ) {
            strasse = davor;
        }
    }
    let strasse = strasse.join(" ");
    if strasse.chars().filter(|c| c.is_alphabetic()).count() < 2 {
        return None;
    }
    let nummer = Hausnummer::lesen(&nummer)?.to_string();
    let (mut plz, mut ort) = (None, None);
    if let Some(nach) = nach.filter(|n| !n.is_empty()) {
        let (erstes, weiter) = nach.split_once(char::is_whitespace).unwrap_or((nach, ""));
        if (4..=5).contains(&erstes.len()) && ziffern(erstes) {
            plz = Some(erstes.to_string());
            let weiter = weiter.trim();
            if !weiter.is_empty() {
                ort = Some(weiter.to_string());
            }
        } else {
            ort = Some(nach.to_string());
        }
    }
    Some(Deutung {
        strasse,
        nummer,
        plz,
        ort,
    })
}

// ---------------------------------------------------------------------------
// Suchen

/// Eine gefundene Adresse.
#[derive(Debug, Clone, PartialEq)]
pub struct AdressTreffer {
    /// Die Straße aus der Straßensuche, zu der die Adresse gehört.
    pub strasse: StreetHit,
    /// Straßenname aus dem Adresspaket.
    pub name: String,
    /// Gefundene Hausnummer.
    pub nummer: String,
    /// Gesuchte Hausnummer.
    pub gesucht: String,
    /// PLZ der Adressgruppe (leer: unbekannt).
    pub plz: String,
    /// Ort der Adressgruppe (leer: unbekannt).
    pub ort: String,
    /// Lage (Länge).
    pub lon: f64,
    /// Lage (Breite).
    pub lat: f64,
    /// Wie gut die Nummer passt.
    pub guete: Guete,
}

impl AdressTreffer {
    /// Ausweichtreffer (gesuchte Nummer fehlt, nächstliegende vorhandene)?
    pub fn ausweich(&self) -> bool {
        matches!(self.guete, Guete::Naechste(_))
    }

    /// Zoomstufe, auf der das Haus zu erkennen ist: 17, aber höchstens zwei
    /// Stufen über der höchsten Zoomstufe des Pakets (Vektordaten bleiben beim
    /// Vergrößern scharf; die Oberfläche begrenzt zusätzlich auf ihr Maximum).
    pub fn zoom(&self) -> u8 {
        17.min(self.strasse.zmax.saturating_add(2))
    }

    /// Titel: „Musterstraße 12a“ (die gefundene Nummer).
    pub fn titel(&self) -> String {
        format!("{} {}", self.name, self.nummer)
    }
}

/// Was nach Orten und Straßen steht: ein Ausweichtreffer (je Straße einer)
/// oder eine Straße ohne Adressen in der Nähe.
#[derive(Debug, Clone, PartialEq)]
pub enum Nachrang {
    /// Ausweichtreffer.
    Adresse(AdressTreffer),
    /// Straße ohne Adressen.
    Strasse(StreetHit),
}

/// Ergebnis der Hausnummernsuche.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ergebnis {
    /// Treffer (genau, gleiche Zahl, enthalten) an Straßen, deren ganzer Name passt.
    pub vorn: Vec<AdressTreffer>,
    /// Treffer an Straßen, die nur mit dem Anfang passen („detmolder 12“).
    pub mitte: Vec<AdressTreffer>,
    /// Ausweichtreffer und Straßen ohne Adressen, in der Reihenfolge der Straßensuche.
    pub hinten: Vec<Nachrang>,
}

/// Sucht die Hausnummer `d.nummer` an den gefundenen Straßen `hits` (Ergebnis
/// der Straßensuche für [`Deutung::strassenanfrage`]). Passen Straßen mit
/// ganzem Namen, werden nur diese genommen. Je Straßenstück: Ausdehnung um
/// 100 m erweitern, Gruppen gleichen Namens darin (bei angegebener PLZ nur
/// passende), Hausnummer darin suchen. Ausweichtreffer nur für Straßen (gleicher
/// Name und Ort), an denen es keinen besseren Treffer gibt – dann der
/// nächstliegende. Straßen ohne jede Adresse in der Nähe kommen als Straße
/// nach hinten. Beides nur bei ganzem Namen; an nur angefangenen Namen
/// (am Wortanfang) zählen nur gute Treffer.
pub fn suchen(pakete: &[&Adressen], hits: &[StreetHit], d: &Deutung) -> Ergebnis {
    // Rang eines Ausweichtreffers wie in `Adressen::suchen`: Abstand, gleiche
    // Straßenseite (gerade/ungerade) bevorzugt, dann die kleinere Nummer.
    let qn = Hausnummer::lesen(&d.nummer).and_then(|h| h.zahl());
    let rang = |t: &AdressTreffer| {
        let m = Hausnummer::lesen(&t.nummer)
            .and_then(|h| h.zahl())
            .unwrap_or(u32::MAX);
        let abstand = match t.guete {
            Guete::Naechste(a) => a,
            _ => 0,
        };
        let p = u32::from(qn.is_some_and(|q| q % 2 != m % 2));
        (abstand.saturating_add(p), p, m)
    };
    let mut basis: Vec<&StreetHit> = hits.iter().filter(|h| h.ganzer_name()).collect();
    if basis.is_empty() {
        // Nur angefangene Namen („detmolder 12“), nicht spätere Wörter.
        basis = hits.iter().filter(|h| h.am_anfang()).collect();
    }
    // Je Straßenstück: gute Treffer und bester Ausweichtreffer.
    type Stueck<'a> = (&'a StreetHit, Vec<AdressTreffer>, Option<AdressTreffer>);
    let mut stuecke: Vec<Stueck> = Vec::new();
    for h in basis {
        let bereich = erweitert(h.bbox, BEREICH_M);
        let mut gute: Vec<AdressTreffer> = Vec::new();
        let mut ausweich: Option<AdressTreffer> = None;
        for a in pakete {
            // Lesefehler (beschädigter Block) = keine Treffer aus diesem Paket.
            let Ok(mut gruppen) = a.gruppen(&h.name, Some(bereich)) else {
                continue;
            };
            if let Some(plz) = &d.plz {
                gruppen.retain(|g| g.plz.is_empty() || g.plz == *plz);
            }
            if gruppen.is_empty() {
                continue;
            }
            let Ok(treffer) = a.suchen(&gruppen, &d.nummer, Some(bereich)) else {
                continue;
            };
            for t in treffer {
                let g = &gruppen[t.gruppe];
                let at = AdressTreffer {
                    strasse: h.clone(),
                    name: g.name.clone(),
                    nummer: t.eintrag.nummer.to_string(),
                    gesucht: d.nummer.clone(),
                    plz: g.plz.clone(),
                    ort: g.ort.clone(),
                    lon: t.eintrag.lon,
                    lat: t.eintrag.lat,
                    guete: t.guete,
                };
                if !at.ausweich() {
                    gute.push(at);
                } else if ausweich.as_ref().is_none_or(|b| rang(&at) < rang(b)) {
                    ausweich = Some(at);
                }
            }
        }
        stuecke.push((h, gute, ausweich));
    }
    let gleiche_strasse = |a: &StreetHit, b: &StreetHit| a.name == b.name && a.place == b.place;
    let doppelt = |v: &[AdressTreffer], t: &AdressTreffer| {
        v.iter().any(|o| {
            o.nummer == t.nummer && dist_km((o.lon, o.lat), (t.lon, t.lat)) * 1000.0 < GLEICH_M
        })
    };
    let mut out = Ergebnis::default();
    // Gute Treffer: nach Güte, dann Reihenfolge der Straßen.
    let mut gute: Vec<(usize, &AdressTreffer)> = Vec::new();
    for (i, (_, g, _)) in stuecke.iter().enumerate() {
        gute.extend(g.iter().take(JE_STRASSE).map(|t| (i, t)));
    }
    gute.sort_by(|a, b| a.1.guete.cmp(&b.1.guete).then(a.0.cmp(&b.0)));
    for (_, t) in gute {
        if doppelt(&out.vorn, t) || doppelt(&out.mitte, t) {
            continue;
        }
        if t.strasse.ganzer_name() {
            out.vorn.push(t.clone());
        } else {
            out.mitte.push(t.clone());
        }
    }
    // Hinten: je Straße (Name und Ort) ohne guten Treffer der beste
    // Ausweichtreffer über alle ihre Stücke; Stücke ohne jede Adresse als Straße.
    let mut erledigt: Vec<&StreetHit> = stuecke
        .iter()
        .filter(|(_, g, _)| !g.is_empty())
        .map(|(h, _, _)| *h)
        .collect();
    for (h, _, _) in &stuecke {
        // Nur bei ganzem Namen: zu „Weg 4“ keine Ausweichtreffer an „Wegskamp“
        // und keine Straßen, die nur so anfangen.
        if !h.ganzer_name() || erledigt.iter().any(|e| gleiche_strasse(e, h)) {
            continue;
        }
        let best = stuecke
            .iter()
            .filter(|(o, _, _)| gleiche_strasse(o, h))
            .filter_map(|(_, _, a)| a.as_ref())
            .min_by_key(|t| rang(t));
        match best {
            Some(b) => {
                out.hinten.push(Nachrang::Adresse(b.clone()));
                erledigt.push(h);
            }
            None => out.hinten.push(Nachrang::Strasse((*h).clone())),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Trefferliste

/// Eine Zeile der Trefferliste.
#[derive(Debug, Clone, PartialEq)]
pub enum Zeile<P> {
    /// Ort.
    Ort(P),
    /// Straße.
    Strasse(StreetHit),
    /// Adresse.
    Adresse(AdressTreffer),
}

/// Stellt die Trefferliste zusammen (höchstens `limit` Zeilen).
///
/// Ohne Adresstreffer genau wie bisher: Orte, dann Straßen; gibt es mehr Orte,
/// bleiben bis zu `strassenplaetze` (höchstens die Hälfte) für Straßen frei.
/// Mit Adressen: Straßen, deren ganzer Name der ganzen Eingabe entspricht
/// („Weg 4“ als echter Straßenname), dann Adressen an Straßen mit ganzem Namen,
/// dann wie bisher Orte und Straßen, wobei Adressen an nur angefangenen
/// Straßennamen den Straßen vorangehen. Ganz hinten Ausweichtreffer und
/// Straßen ohne Adressen (soweit nicht schon in der Liste).
pub fn zusammenstellen<P>(
    orte: Vec<P>,
    strassen: Vec<StreetHit>,
    adr: Ergebnis,
    limit: usize,
    strassenplaetze: usize,
) -> Vec<Zeile<P>> {
    let mut out: Vec<Zeile<P>> = Vec::new();
    let mut strassen = strassen;
    if !adr.vorn.is_empty() {
        let (ganz, rest): (Vec<_>, Vec<_>) = strassen.into_iter().partition(|h| h.ganzer_name());
        strassen = rest;
        out.extend(ganz.into_iter().map(Zeile::Strasse));
        out.extend(adr.vorn.into_iter().map(Zeile::Adresse));
        out.truncate(limit);
    }
    let frei = limit.saturating_sub(out.len());
    let mut block: Vec<Zeile<P>> = adr.mitte.into_iter().map(Zeile::Adresse).collect();
    block.extend(strassen.into_iter().map(Zeile::Strasse));
    let mut orte = orte;
    let reserve = block.len().min(strassenplaetze.min(frei / 2));
    orte.truncate(frei - reserve);
    block.truncate(frei - orte.len());
    out.extend(orte.into_iter().map(Zeile::Ort));
    out.extend(block);
    for n in adr.hinten {
        if out.len() >= limit {
            break;
        }
        match n {
            Nachrang::Adresse(a) => out.push(Zeile::Adresse(a)),
            Nachrang::Strasse(h) => {
                let schon = out
                    .iter()
                    .any(|z| matches!(z, Zeile::Strasse(o) if strassen::same(o, &h)));
                if !schon {
                    out.push(Zeile::Strasse(h));
                }
            }
        }
    }
    out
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

    fn d(strasse: &str, nummer: &str, plz: Option<&str>, ort: Option<&str>) -> Option<Deutung> {
        Some(Deutung {
            strasse: strasse.into(),
            nummer: nummer.into(),
            plz: plz.map(Into::into),
            ort: ort.map(Into::into),
        })
    }

    #[test]
    fn zerlegt_eingaben() {
        assert_eq!(
            zerlegen("Musterstraße 12"),
            d("Musterstraße", "12", None, None)
        );
        assert_eq!(
            zerlegen("Musterstr. 12a"),
            d("Musterstr.", "12a", None, None)
        );
        assert_eq!(
            zerlegen(" Musterstraße 12 a, Bielefeld "),
            d("Musterstraße", "12a", None, Some("Bielefeld"))
        );
        assert_eq!(
            zerlegen("Musterstraße 12, 33602 Bielefeld"),
            d("Musterstraße", "12", Some("33602"), Some("Bielefeld"))
        );
        assert_eq!(
            zerlegen("Musterstraße 12, 33602"),
            d("Musterstraße", "12", Some("33602"), None)
        );
        assert_eq!(zerlegen("Am Markt 3-5"), d("Am Markt", "3-5", None, None));
        assert_eq!(zerlegen("Am Markt 3 - 5"), d("Am Markt", "3-5", None, None));
        assert_eq!(
            zerlegen("Hauptstr. 12/1"),
            d("Hauptstr.", "12/1", None, None)
        );
        assert_eq!(zerlegen("Hauptstr. Nr. 7"), d("Hauptstr.", "7", None, None));
        assert_eq!(
            zerlegen("Musterstraße 12,"),
            d("Musterstraße", "12", None, None)
        );
        // Nicht umdeuten: Zahl vorn, Zahl mitten im Namen, Ordnungszahl, nur Zahl.
        assert_eq!(zerlegen("12 Musterstraße"), None);
        assert_eq!(zerlegen("Straße des 17. Juni"), None);
        assert_eq!(zerlegen("Straße des 17."), None);
        assert_eq!(zerlegen("12"), None);
        assert_eq!(zerlegen("Musterstraße"), None);
        assert_eq!(zerlegen("Musterstraße, Bielefeld"), None);
        assert_eq!(zerlegen("B 61"), None, "Straßenteil zu kurz");
        assert_eq!(zerlegen("Musterstraße 1234567"), None, "zu lange Zahl");
        // Straßennamen mit Zahl am Ende ergeben eine Deutung; die ganze
        // Eingabe wird trotzdem als Straße gesucht (siehe zusammenstellen).
        assert_eq!(zerlegen("An der B 61"), d("An der B", "61", None, None));
        assert_eq!(zerlegen("Weg 4"), d("Weg", "4", None, None));
        assert_eq!(
            zerlegen("Straße des 17. Juni 5"),
            d("Straße des 17. Juni", "5", None, None)
        );
        assert_eq!(
            zerlegen("Musterstraße 12, Bielefeld, Deutschland"),
            d("Musterstraße", "12", None, Some("Bielefeld, Deutschland"))
        );
        assert_eq!(
            d("Hauptstr.", "1", None, Some("Herford"))
                .unwrap()
                .strassenanfrage(),
            "Hauptstr., Herford"
        );
    }

    use crate::orte::{self, Kind};

    fn orte_index() -> orte::Index {
        let p = |name: &str, kind, lon, lat| orte::Place {
            name: name.into(),
            alt: None,
            kind,
            population: 0,
            lon,
            lat,
            zoom: 13,
            zmax: 15,
        };
        orte::Index::new(vec![
            p("Bielefeld", Kind::City, 8.531, 52.0191),
            p("Herford", Kind::Town, 8.673, 52.114),
        ])
    }

    /// Straßenverzeichnis und Adresspaket zum Testen.
    fn welt() -> (Strassen, Adressen) {
        let idx = strassen::test_index(
            &orte_index(),
            &[
                ("Hauptstraße", &[(8.52, 52.02), (8.53, 52.02)]),
                ("Hauptstraße", &[(8.67, 52.11), (8.68, 52.11)]),
                ("Detmolder Straße", &[(8.54, 52.015), (8.56, 52.01)]),
                ("Weg 4", &[(8.50, 52.03), (8.505, 52.03)]),
                ("Weg", &[(8.51, 52.04), (8.515, 52.04)]),
                ("Am Markt", &[(8.532, 52.022), (8.534, 52.022)]),
                ("Kirchweg", &[(8.49, 52.0), (8.495, 52.0)]),
            ],
            15,
        );
        let b = paket(&[
            ("Hauptstraße", "1", "33602", "Bielefeld", 8.521, 52.02),
            ("Hauptstraße", "12", "33602", "Bielefeld", 8.525, 52.02),
            ("Hauptstraße", "12a", "33602", "Bielefeld", 8.5252, 52.0201),
            ("Hauptstraße", "14", "33602", "Bielefeld", 8.526, 52.02),
            ("Hauptstraße", "10", "32052", "Herford", 8.674, 52.11),
            ("Hauptstraße", "12", "32052", "Herford", 8.675, 52.11),
            (
                "Detmolder Straße",
                "10",
                "33602",
                "Bielefeld",
                8.545,
                52.014,
            ),
            (
                "Detmolder Straße",
                "14",
                "33602",
                "Bielefeld",
                8.547,
                52.0135,
            ),
            (
                "Detmolder Straße",
                "20-24",
                "33602",
                "Bielefeld",
                8.55,
                52.012,
            ),
            ("Am Markt", "3-5", "33602", "Bielefeld", 8.533, 52.022),
            ("Weg", "4", "33602", "Bielefeld", 8.512, 52.04),
        ]);
        (Strassen::ready(vec![idx]), Adressen::aus_bytes(b).unwrap())
    }

    fn mit(a: Adressen) -> Adressbestand {
        Adressbestand::mit(vec![Quelle {
            datei: "test.adressen".into(),
            adressen: a,
        }])
    }

    fn kurz(v: &[AdressTreffer]) -> Vec<(String, String, Guete)> {
        v.iter()
            .map(|t| (t.titel(), t.ort.clone(), t.guete))
            .collect()
    }

    #[test]
    fn gleicher_strassenname_in_zwei_orten() {
        let (st, a) = welt();
        let b = mit(a);
        let e = b.suchen(&st, "Hauptstraße 12", None);
        let s = |t: &str, o: &str, g| (t.to_string(), o.to_string(), g);
        let mut v = kurz(&e.vorn);
        v[..2].sort();
        assert_eq!(
            v,
            [
                s("Hauptstraße 12", "Bielefeld", Guete::Genau),
                s("Hauptstraße 12", "Herford", Guete::Genau),
                s("Hauptstraße 12a", "Bielefeld", Guete::GleicheZahl),
            ]
        );
        assert!(e.mitte.is_empty() && e.hinten.is_empty(), "{e:?}");
        // Jede Adresse gehört zur Straße ihres Ortes.
        for t in &e.vorn {
            assert_eq!(t.strasse.place.as_deref(), Some(t.ort.as_str()));
        }
        // Mit Ort oder PLZ nur einer.
        let e = b.suchen(&st, "Hauptstr. 12, Herford", None);
        assert_eq!(
            kurz(&e.vorn),
            [s("Hauptstraße 12", "Herford", Guete::Genau)]
        );
        let e = b.suchen(&st, "Hauptstraße 12, 33602", None);
        assert_eq!(
            kurz(&e.vorn)[0],
            s("Hauptstraße 12", "Bielefeld", Guete::Genau)
        );
        assert_eq!(e.vorn.len(), 2, "12 und 12a in 33602");
        // „12 a“ genau, „12“ mit gleicher Zahl.
        let e = b.suchen(&st, "Hauptstraße 12 a, Bielefeld", None);
        assert_eq!(
            kurz(&e.vorn),
            [
                s("Hauptstraße 12a", "Bielefeld", Guete::Genau),
                s("Hauptstraße 12", "Bielefeld", Guete::GleicheZahl),
            ]
        );
        assert_eq!(e.vorn[0].gesucht, "12a");
    }

    #[test]
    fn rangfolge_und_ausweich() {
        let (st, a) = welt();
        let b = mit(a);
        // Bereich „20-24“ enthält 22.
        let e = b.suchen(&st, "Detmolder Straße 22", None);
        assert_eq!(e.vorn.len(), 1);
        assert_eq!(
            (e.vorn[0].nummer.as_str(), e.vorn[0].guete),
            ("20-24", Guete::Enthalten)
        );
        // 12 fehlt: nächste (10 und 14 gleich weit, die kleinere), nur hinten.
        let e = b.suchen(&st, "Detmolder Str. 12", None);
        assert!(e.vorn.is_empty() && e.mitte.is_empty());
        let [Nachrang::Adresse(t)] = &e.hinten[..] else {
            panic!("{e:?}")
        };
        assert_eq!(
            (t.nummer.as_str(), t.gesucht.as_str(), t.guete, t.ausweich()),
            ("10", "12", Guete::Naechste(2), true)
        );
        assert_eq!(t.zoom(), 17);
        // Gibt es an der Straße einen guten Treffer, keinen Ausweichtreffer:
        // Hauptstraße 1 gibt es nur in Bielefeld, in Herford ist 10 die nächste.
        let e = b.suchen(&st, "Hauptstraße 1", None);
        assert_eq!(kurz(&e.vorn).len(), 1);
        assert_eq!(e.vorn[0].ort, "Bielefeld");
        let [Nachrang::Adresse(t)] = &e.hinten[..] else {
            panic!("{e:?}")
        };
        assert_eq!((t.ort.as_str(), t.nummer.as_str()), ("Herford", "10"));
        // Angefangener Name: Treffer in der Mitte.
        let e = b.suchen(&st, "Detmolder 14", None);
        assert!(e.vorn.is_empty());
        assert_eq!(e.mitte.len(), 1);
        assert_eq!(e.mitte[0].titel(), "Detmolder Straße 14");
        // … dort aber keine Ausweichtreffer und keine Straßen ohne Adressen.
        assert_eq!(b.suchen(&st, "Detmolder 12", None), Ergebnis::default());
        assert_eq!(b.suchen(&st, "Kirch 3", None), Ergebnis::default());
        // Straße ohne Adressen: als Straße.
        let e = b.suchen(&st, "Kirchweg 3", None);
        assert!(e.vorn.is_empty() && e.mitte.is_empty());
        assert!(matches!(&e.hinten[..], [Nachrang::Strasse(h)] if h.name == "Kirchweg"));
        // Keine Hausnummer oder keine Straße: nichts.
        assert_eq!(b.suchen(&st, "Hauptstraße", None), Ergebnis::default());
        assert_eq!(b.suchen(&st, "Gibtsnicht 3", None), Ergebnis::default());
        // Ohne Adresspaket: nichts (Liste bleibt wie bisher).
        assert_eq!(
            Adressbestand::default().suchen(&st, "Hauptstraße 12", None),
            Ergebnis::default()
        );
    }

    /// Die Zusammenstellung vor der Hausnummernsuche (server.rs bis 0.2.3).
    fn bisher(mut orte: Vec<u32>, strassen: Vec<StreetHit>, limit: usize) -> Vec<Zeile<u32>> {
        let reserve = strassen.len().min(5.min(limit / 2));
        orte.truncate(limit - reserve);
        let strassen = &strassen[..strassen.len().min(limit - orte.len())];
        let mut v: Vec<Zeile<u32>> = orte.into_iter().map(Zeile::Ort).collect();
        v.extend(strassen.iter().cloned().map(Zeile::Strasse));
        v
    }

    #[test]
    fn ohne_adresstreffer_wie_bisher() {
        let (st, _) = welt();
        let mut alle = Vec::new();
        for q in ["Hauptstraße", "Weg", "Detmolder", "Am Markt", "Kirchweg"] {
            alle.extend(st.search(q, None, 20));
        }
        assert!(alle.len() >= 6, "{alle:?}");
        for limit in [1, 2, 3, 5, 10, 20] {
            for n_orte in [0, 1, 3, 10, 20] {
                for n_str in [0, 1, 3, alle.len()] {
                    let orte: Vec<u32> = (0..n_orte).collect();
                    let s = alle[..n_str].to_vec();
                    assert_eq!(
                        zusammenstellen(orte.clone(), s.clone(), Ergebnis::default(), limit, 5),
                        bisher(orte, s, limit),
                        "limit {limit}, {n_orte} Orte, {n_str} Straßen"
                    );
                }
            }
        }
    }

    fn zeilen(z: &[Zeile<&str>]) -> Vec<String> {
        z.iter()
            .map(|z| match z {
                Zeile::Ort(o) => format!("Ort {o}"),
                Zeile::Strasse(h) => format!("Straße {}", h.name),
                Zeile::Adresse(a) if a.ausweich() => format!("Ausweich {}", a.titel()),
                Zeile::Adresse(a) => format!("Adresse {}", a.titel()),
            })
            .collect()
    }

    #[test]
    fn liste_mit_adressen() {
        let (st, a) = welt();
        let b = mit(a);
        let liste = |q: &str, orte: Vec<&'static str>, limit| {
            let e = b.suchen(&st, q, None);
            zeilen(&zusammenstellen(
                orte,
                st.search(q, None, limit),
                e,
                limit,
                5,
            ))
        };
        // Echte Straße „Weg 4“ vor der Adresse „Weg 4“.
        assert_eq!(
            liste("Weg 4", vec![], 20),
            ["Straße Weg 4", "Adresse Weg 4"]
        );
        // Adressen vor Orten; Ausweichtreffer hinten.
        assert_eq!(
            liste("Hauptstraße 1", vec!["Hauptstadt"], 20),
            [
                "Adresse Hauptstraße 1",
                "Ort Hauptstadt",
                "Ausweich Hauptstraße 10"
            ]
        );
        // Angefangener Name: nach den Orten, vor den Straßen.
        assert_eq!(
            liste("Am Mar 4", vec!["Amerika"], 20),
            ["Ort Amerika", "Adresse Am Markt 3-5"]
        );
        // Straße ohne Adressen: als Straße; nicht doppelt.
        assert_eq!(liste("Kirchweg 3", vec![], 20), ["Straße Kirchweg"]);
        // limit gilt für alles.
        assert_eq!(liste("Hauptstraße 12", vec!["Ort1", "Ort2"], 2).len(), 2);
        assert_eq!(
            liste("Hauptstraße 12", vec!["Ort1", "Ort2"], 2)[0],
            "Adresse Hauptstraße 12"
        );
    }

    #[test]
    fn beschaedigtes_paket_stoert_die_suche_nicht() {
        let (st, a) = welt();
        // Ein Paket, dessen Verzeichnis nach dem Öffnen nicht mehr stimmt (Datei
        // auf der Platte verändert): Lesefehler = keine Treffer, kein Absturz.
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.adressen");
        let bytes = paket(&[("Hauptstraße", "12", "33602", "Bielefeld", 8.525, 52.02)]);
        std::fs::write(&p, &bytes).unwrap();
        let kaputt = Adressen::oeffnen(&p).unwrap();
        std::fs::write(&p, &bytes[..bytes.len() / 2]).unwrap();
        assert!(kaputt
            .gruppen("Hauptstraße", None)
            .and_then(|g| kaputt.suchen(&g, "12", None))
            .is_err());
        let b = Adressbestand::mit(vec![
            Quelle {
                datei: "x.adressen".into(),
                adressen: kaputt,
            },
            Quelle {
                datei: "gut.adressen".into(),
                adressen: a,
            },
        ]);
        let e = b.suchen(&st, "Hauptstraße 12, Bielefeld", None);
        assert_eq!(
            kurz(&e.vorn),
            [
                ("Hauptstraße 12".into(), "Bielefeld".into(), Guete::Genau),
                (
                    "Hauptstraße 12a".into(),
                    "Bielefeld".into(),
                    Guete::GleicheZahl
                ),
            ]
        );
    }
}
