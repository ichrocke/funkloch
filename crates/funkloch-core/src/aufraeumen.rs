//! Aufräumen: Was im Datenordner gefahrlos weg kann (`docs/aufraeumen.md`).
//!
//! [`plan`] sieht nur nach und löscht nichts. Er findet:
//!
//! - **Alte Versionen** ([`Gruppe::AlteVersionen`]): Ordner
//!   `modules/<id>/<version>` und `packs/<id>/<version>` eines installierten
//!   Programms bzw. Pakets, deren Version *älter* ist als die in `state.json`
//!   eingetragene. Ein Update löscht die alte Version normalerweise selbst;
//!   liegen bleibt sie nur, wenn das nicht ging (unter Windows z. B. eine
//!   gesperrte Datei eines laufenden Programms) oder Funkloch dabei abbrach.
//! - **Reste** ([`Gruppe::Reste`]): alles in `downloads/` (angefangene
//!   Downloads, Zwischendateien für den Stick, Arbeitsordner abgebrochener
//!   Installationen) und Entpack-Ordner `moduldaten-neu-*` eines abgebrochenen
//!   Wiederherstellens – jeweils nur, wenn sich darin seit mindestens
//!   [`MIN_ALTER`] nichts geändert hat (so bleibt alles, was gerade entsteht).
//! - **Zwischenspeicher** ([`Gruppe::Zwischenspeicher`]): Ordner, die ein
//!   Programm selbst neu baut ([`crate::sicherung::AUSGELASSEN`], heute das
//!   Orts- und Straßenverzeichnis der Karte und die entpackten Sprachmodelle
//!   des Übersetzers). Standardmäßig nicht gewählt.
//! - **Unbekannt** ([`Gruppe::Unbekannt`]): Einträge in `modules/` und
//!   `packs/`, die `state.json` nicht kennt, und Versionen, die *neuer* als die
//!   eingetragene sind (so sieht eine gerade laufende Installation aus).
//!   Standardmäßig nicht gewählt – vielleicht hat dort jemand von Hand etwas
//!   abgelegt.
//!
//! Nie angefasst werden: die eingetragenen (aktiven) Versionen, alles von
//! Programmen, die gerade laufen (samt ihrer Pakete), `moduldaten/` außer den
//! Zwischenspeichern, `moduldaten-alt-*` (kann nach einem Absturz beim
//! Wiederherstellen die einzige Kopie eigener Daten sein), `sicherungen/`
//! (nur die Größe wird gemeldet), `state.json`, `catalog/` und alles außerhalb
//! des Datenordners. Symbolischen Links wird nie gefolgt: Ein Link wird
//! höchstens selbst entfernt, nie das, worauf er zeigt; liegt ein Bereich
//! (z. B. `modules/` oder `modules/<id>`) hinter einem Link, bleibt er
//! unberührt.
//!
//! [`ausfuehren`] löscht nur Einträge, die ein frisch berechneter Plan noch
//! genauso enthält (gleiche Gruppe, gleicher Grund, gleiche Größe, gleiche
//! letzte Änderung) – alles andere wird übersprungen. Fehler (etwa eine unter
//! Windows gesperrte Datei) werden je Eintrag gemeldet, die übrigen Einträge
//! laufen weiter.

use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::error::Result;
use crate::names::{compare_versions, validate_id, validate_version};
use crate::paths::DataDir;
use crate::sicherung::{AUSGELASSEN, DATEN_ORDNER, SICHERUNGEN_ORDNER};
use crate::state::State;

/// So lange muss ein Rest unverändert liegen, bevor er als Rest gilt.
pub const MIN_ALTER: Duration = Duration::from_secs(24 * 60 * 60);

/// Ab dieser Größe weist der Launcher von sich aus aufs Aufräumen hin.
pub const HINWEIS_AB: u64 = 100 * 1000 * 1000;

/// Anfang der Entpack-Ordner beim Wiederherstellen (`moduldaten-neu-<zeit>`).
const WIEDERHERSTELLEN_NEU: &str = "moduldaten-neu-";

/// Gruppen in der Reihenfolge der Anzeige.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Gruppe {
    /// Ältere Versionen installierter Programme und Pakete.
    AlteVersionen,
    /// Angefangene Downloads, Zwischendateien, Arbeitsordner.
    Reste,
    /// Zwischenspeicher, die sich von selbst neu bauen.
    Zwischenspeicher,
    /// Was `state.json` nicht kennt.
    Unbekannt,
}

impl Gruppe {
    /// Alle Gruppen in der Reihenfolge der Anzeige.
    pub const ALLE: [Gruppe; 4] = [
        Gruppe::AlteVersionen,
        Gruppe::Reste,
        Gruppe::Zwischenspeicher,
        Gruppe::Unbekannt,
    ];

    /// Ist die Gruppe von Anfang an angehakt?
    pub fn standard(self) -> bool {
        matches!(self, Gruppe::AlteVersionen | Gruppe::Reste)
    }

    /// Kurzname (für Übersetzungsschlüssel).
    pub fn name(self) -> &'static str {
        match self {
            Gruppe::AlteVersionen => "alte-versionen",
            Gruppe::Reste => "reste",
            Gruppe::Zwischenspeicher => "zwischenspeicher",
            Gruppe::Unbekannt => "unbekannt",
        }
    }
}

/// Programm oder Inhaltspaket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Art {
    /// `modules/`.
    Programm,
    /// `packs/`.
    Paket,
}

/// Warum ein Eintrag weg kann.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Grund {
    /// Ältere Version; eingetragen ist `aktiv`.
    AlteVersion {
        /// Programm oder Paket.
        art: Art,
        /// Kennung.
        id: String,
        /// Version dieses Ordners.
        version: String,
        /// In `state.json` eingetragene Version.
        aktiv: String,
    },
    /// Angefangener Download (`downloads/dl-*.part`); Fortsetzen geht danach nicht mehr.
    AngefangenerDownload,
    /// Zwischendatei zum Aufteilen für einen Stick (`downloads/stick-*.part`).
    StickZwischendatei,
    /// Sonstiger Rest in `downloads/` (Arbeitsordner einer abgebrochenen Installation).
    InstallRest,
    /// Entpack-Ordner eines abgebrochenen Wiederherstellens (`moduldaten-neu-*`).
    WiederherstellRest,
    /// Zwischenspeicher eines Programms (`moduldaten/<modul>/<ordner>`).
    Zwischenspeicher {
        /// Modul, dem der Zwischenspeicher gehört.
        modul: String,
    },
    /// Eintrag, den `state.json` nicht kennt.
    Unbekannt {
        /// Programm- oder Paketordner.
        art: Art,
        /// Name des Ordners unter `modules/` bzw. `packs/`.
        id: String,
        /// Name darunter (Version), falls der Eintrag eine Ebene tiefer liegt.
        version: Option<String>,
    },
}

/// Ein Eintrag im Plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Eintrag {
    /// Gruppe.
    pub gruppe: Gruppe,
    /// Grund.
    pub grund: Grund,
    /// Voller Pfad (liegt immer im Datenordner).
    pub pfad: PathBuf,
    /// Pfad relativ zum Datenordner, mit `/` (zur Anzeige).
    pub relativ: String,
    /// Belegter Platz in Byte (Links zählen nicht).
    pub bytes: u64,
    /// Jüngste Änderung darin (der Eintrag selbst und alles darunter).
    pub geaendert: Option<SystemTime>,
    /// Der Eintrag ist ein symbolischer Link (nur der Link wird entfernt).
    pub link: bool,
}

/// Ergebnis von [`plan`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// Alle Einträge, nach Gruppe und Pfad sortiert.
    pub eintraege: Vec<Eintrag>,
    /// Größe von `sicherungen/` (wird nie aufgeräumt; nur zur Information).
    pub sicherungen: u64,
}

impl Plan {
    /// Einträge einer Gruppe.
    pub fn gruppe(&self, g: Gruppe) -> impl Iterator<Item = &Eintrag> {
        self.eintraege.iter().filter(move |e| e.gruppe == g)
    }

    /// Summe einer Gruppe in Byte.
    pub fn summe(&self, g: Gruppe) -> u64 {
        self.gruppe(g).map(|e| e.bytes).sum()
    }

    /// Was mit der Standardauswahl frei würde.
    pub fn standard_summe(&self) -> u64 {
        Gruppe::ALLE
            .iter()
            .filter(|g| g.standard())
            .map(|g| self.summe(*g))
            .sum()
    }

    /// Nichts zu tun?
    pub fn ist_leer(&self) -> bool {
        self.eintraege.is_empty()
    }
}

/// Wie ein Eintrag beim Ausführen ausging.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ausgang {
    /// Gelöscht.
    Geloescht,
    /// Nicht angefasst: Er steht so nicht mehr im Plan (geändert, inzwischen
    /// aktiv, gerade in Benutzung, schon weg …).
    Uebersprungen,
    /// Löschen schlug fehl (ganz oder teilweise); technische Beschreibung.
    Fehler(String),
}

/// Ein Eintrag nach dem Ausführen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Posten {
    /// Der Eintrag (wie gewählt).
    pub eintrag: Eintrag,
    /// Ausgang.
    pub ausgang: Ausgang,
    /// Tatsächlich frei gewordene Byte.
    pub frei: u64,
}

/// Ergebnis von [`ausfuehren`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ergebnis {
    /// Je gewähltem Eintrag ein Posten, in der Reihenfolge der Auswahl.
    pub posten: Vec<Posten>,
}

impl Ergebnis {
    /// Insgesamt frei gewordene Byte.
    pub fn frei(&self) -> u64 {
        self.posten.iter().map(|p| p.frei).sum()
    }

    /// Posten mit Fehler.
    pub fn fehler(&self) -> impl Iterator<Item = &Posten> {
        self.posten
            .iter()
            .filter(|p| matches!(p.ausgang, Ausgang::Fehler(_)))
    }

    /// Anzahl übersprungener Posten.
    pub fn uebersprungen(&self) -> usize {
        self.posten
            .iter()
            .filter(|p| p.ausgang == Ausgang::Uebersprungen)
            .count()
    }
}

// ----------------------------------------------------------------------
// Plan

/// Sieht nach, was weg kann (löscht nichts).
///
/// `laufend` sind die Kennungen gerade laufender Programme: Von ihnen (und den
/// Paketen, die zu ihnen gehören) wird nichts vorgeschlagen. `jetzt` ist die
/// Uhrzeit für die Altersprüfung der Reste. `state.json` wird frisch gelesen;
/// ist sie nicht lesbar, gibt es einen Fehler statt eines Plans (sonst sähe
/// alles unbekannt aus).
pub fn plan(data: &DataDir, laufend: &[String], jetzt: SystemTime) -> Result<Plan> {
    let state = State::load(data)?;
    let root = data.root();
    let mut v = Vec::new();
    let laeuft = |id: &str| laufend.iter().any(|l| l == id);

    // Programme
    let aktiv_m = |id: &str| state.modules.get(id).map(|m| m.version.clone());
    versionen(root, "modules", Art::Programm, &aktiv_m, &laeuft, &mut v);
    // Pakete: geschützt, wenn das zugehörige Programm läuft.
    let aktiv_p = |id: &str| state.packs.get(id).map(|p| p.version.clone());
    let paket_laeuft = |id: &str| state.packs.get(id).is_some_and(|p| laeuft(&p.module));
    versionen(root, "packs", Art::Paket, &aktiv_p, &paket_laeuft, &mut v);

    // Reste in downloads/
    let downloads = root.join("downloads");
    if echter_ordner(&downloads) {
        for (name, pfad) in eintraege_in(&downloads) {
            let grund = if name.starts_with("dl-") && name.ends_with(".part") {
                Grund::AngefangenerDownload
            } else if name.starts_with(crate::net::SPLIT_TEMP_PREFIX) && name.ends_with(".part") {
                Grund::StickZwischendatei
            } else {
                Grund::InstallRest
            };
            if let Some(e) = eintrag(root, &pfad, Gruppe::Reste, grund) {
                if alt_genug(e.geaendert, jetzt) {
                    v.push(e);
                }
            }
        }
    }
    // Reste eines abgebrochenen Wiederherstellens (nur die Entpack-Ordner;
    // `moduldaten-alt-*` kann eigene Daten enthalten).
    for (name, pfad) in eintraege_in(root) {
        if !name.starts_with(WIEDERHERSTELLEN_NEU) {
            continue;
        }
        let ist_ordner = std::fs::symlink_metadata(&pfad).is_ok_and(|m| m.is_dir());
        if !ist_ordner {
            continue;
        }
        if let Some(e) = eintrag(root, &pfad, Gruppe::Reste, Grund::WiederherstellRest) {
            if alt_genug(e.geaendert, jetzt) {
                v.push(e);
            }
        }
    }

    // Zwischenspeicher
    let daten = root.join(DATEN_ORDNER);
    for (modul, ordner) in AUSGELASSEN {
        if laeuft(modul) || !echter_ordner(&daten) || !echter_ordner(&daten.join(modul)) {
            continue;
        }
        let pfad = daten.join(modul).join(ordner);
        if !echter_ordner(&pfad) || leer(&pfad) {
            continue;
        }
        let grund = Grund::Zwischenspeicher {
            modul: modul.to_string(),
        };
        if let Some(e) = eintrag(root, &pfad, Gruppe::Zwischenspeicher, grund) {
            v.push(e);
        }
    }

    v.sort_by(|a, b| a.gruppe.cmp(&b.gruppe).then(a.relativ.cmp(&b.relativ)));
    let sicherungen = crate::paths::dir_size(&root.join(SICHERUNGEN_ORDNER));
    Ok(Plan {
        eintraege: v,
        sicherungen,
    })
}

/// Durchsucht `modules/` bzw. `packs/`.
fn versionen(
    root: &Path,
    bereich: &str,
    art: Art,
    aktiv: &dyn Fn(&str) -> Option<String>,
    geschuetzt: &dyn Fn(&str) -> bool,
    v: &mut Vec<Eintrag>,
) {
    let basis = root.join(bereich);
    if !echter_ordner(&basis) {
        return;
    }
    for (id, pfad) in eintraege_in(&basis) {
        if geschuetzt(&id) {
            continue;
        }
        let bekannt = aktiv(&id).filter(|_| validate_id(&id).is_ok());
        let Some(aktiv) = bekannt else {
            // Ganzer Ordner (oder Datei, oder Link) unbekannt.
            let grund = Grund::Unbekannt {
                art,
                id: id.clone(),
                version: None,
            };
            v.extend(eintrag(root, &pfad, Gruppe::Unbekannt, grund));
            continue;
        };
        // Eingetragen: Liegt der Programmordner hinter einem Link (oder ist er
        // keiner), bleibt alles unberührt – dort liegt die aktive Version.
        if !echter_ordner(&pfad) {
            continue;
        }
        for (version, vpfad) in eintraege_in(&pfad) {
            if version == aktiv {
                continue;
            }
            let ist_ordner = std::fs::symlink_metadata(&vpfad).is_ok_and(|m| m.is_dir());
            let aelter = ist_ordner
                && validate_version(&version).is_ok()
                && compare_versions(&version, &aktiv).is_lt();
            let (gruppe, grund) = if aelter {
                (
                    Gruppe::AlteVersionen,
                    Grund::AlteVersion {
                        art,
                        id: id.clone(),
                        version: version.clone(),
                        aktiv: aktiv.clone(),
                    },
                )
            } else {
                (
                    Gruppe::Unbekannt,
                    Grund::Unbekannt {
                        art,
                        id: id.clone(),
                        version: Some(version.clone()),
                    },
                )
            };
            v.extend(eintrag(root, &vpfad, gruppe, grund));
        }
    }
}

/// Einträge eines Ordners als (Name, Pfad); Namen, die kein gültiges UTF-8
/// sind, und versteckte Dateien (`.DS_Store` …) werden übergangen.
fn eintraege_in(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_str()?.to_string();
                    (!name.starts_with('.')).then(|| (name, e.path()))
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Ein echter Ordner (kein Link auf einen).
fn echter_ordner(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir())
}

fn leer(p: &Path) -> bool {
    std::fs::read_dir(p).map_or(true, |mut rd| rd.next().is_none())
}

fn eintrag(root: &Path, pfad: &Path, gruppe: Gruppe, grund: Grund) -> Option<Eintrag> {
    let meta = std::fs::symlink_metadata(pfad).ok()?;
    let relativ = relativ(root, pfad)?;
    let (bytes, geaendert) = messen(pfad);
    Some(Eintrag {
        gruppe,
        grund,
        pfad: pfad.to_path_buf(),
        relativ,
        bytes,
        geaendert,
        link: meta.file_type().is_symlink(),
    })
}

/// Pfad relativ zum Datenordner mit `/`; `None`, wenn er nicht darunter liegt
/// oder `..`/`.` enthält.
fn relativ(root: &Path, pfad: &Path) -> Option<String> {
    let rel = pfad.strip_prefix(root).ok()?;
    let mut teile = Vec::new();
    for c in rel.components() {
        match c {
            Component::Normal(s) => teile.push(s.to_str()?.to_string()),
            _ => return None,
        }
    }
    (!teile.is_empty()).then(|| teile.join("/"))
}

/// Größe und jüngste Änderung (Links werden nicht verfolgt).
fn messen(p: &Path) -> (u64, Option<SystemTime>) {
    let Ok(meta) = std::fs::symlink_metadata(p) else {
        return (0, None);
    };
    let mut zeit = meta.modified().ok();
    if meta.is_file() {
        return (meta.len(), zeit);
    }
    if !meta.is_dir() {
        return (0, zeit);
    }
    let mut bytes = 0;
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            let (b, z) = messen(&e.path());
            bytes += b;
            zeit = match (zeit, z) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            };
        }
    }
    (bytes, zeit)
}

/// Seit mindestens [`MIN_ALTER`] unverändert? Unbekanntes Alter oder ein
/// Zeitstempel in der Zukunft zählt als „zu jung“.
fn alt_genug(geaendert: Option<SystemTime>, jetzt: SystemTime) -> bool {
    geaendert
        .and_then(|t| jetzt.duration_since(t).ok())
        .is_some_and(|alter| alter >= MIN_ALTER)
}

// ----------------------------------------------------------------------
// Ausführen

/// Löscht die gewählten Einträge – aber nur die, die ein jetzt frisch
/// berechneter Plan (mit denselben `laufend` und `jetzt`) unverändert enthält.
///
/// Vor jedem Löschen wird noch einmal geprüft, dass der Pfad im Datenordner
/// liegt und kein Ordner auf dem Weg dorthin ein Link ist. Ein Link wird nur
/// selbst entfernt. Fehler betreffen nur ihren Eintrag.
pub fn ausfuehren(
    data: &DataDir,
    auswahl: &[Eintrag],
    laufend: &[String],
    jetzt: SystemTime,
) -> Ergebnis {
    let frisch = match plan(data, laufend, jetzt) {
        Ok(p) => p,
        Err(e) => {
            return Ergebnis {
                posten: auswahl
                    .iter()
                    .map(|a| Posten {
                        eintrag: a.clone(),
                        ausgang: Ausgang::Fehler(e.to_string()),
                        frei: 0,
                    })
                    .collect(),
            }
        }
    };
    let root = data.root();
    let posten = auswahl
        .iter()
        .map(|a| {
            let gleich = frisch.eintraege.iter().find(|f| f.pfad == a.pfad);
            let unveraendert = gleich.is_some_and(|f| {
                f.gruppe == a.gruppe
                    && f.grund == a.grund
                    && f.bytes == a.bytes
                    && f.geaendert == a.geaendert
                    && f.link == a.link
            });
            if !unveraendert || !sicherer_weg(root, &a.pfad) {
                return Posten {
                    eintrag: a.clone(),
                    ausgang: Ausgang::Uebersprungen,
                    frei: 0,
                };
            }
            let (ausgang, frei) = match loeschen(&a.pfad) {
                Ok(()) => (Ausgang::Geloescht, a.bytes),
                Err(e) => {
                    // Teilweise gelöscht (z. B. eine gesperrte Datei): nachzählen.
                    let rest = messen(&a.pfad).0;
                    (Ausgang::Fehler(e.to_string()), a.bytes.saturating_sub(rest))
                }
            };
            Posten {
                eintrag: a.clone(),
                ausgang,
                frei,
            }
        })
        .collect();
    Ergebnis { posten }
}

/// Liegt `pfad` unter `root`, ohne `..`, und ist jeder Ordner zwischen
/// `root` und `pfad` ein echter Ordner (kein Link)?
fn sicherer_weg(root: &Path, pfad: &Path) -> bool {
    let Ok(rel) = pfad.strip_prefix(root) else {
        return false;
    };
    let teile: Vec<_> = rel.components().collect();
    if teile.is_empty() || !teile.iter().all(|c| matches!(c, Component::Normal(_))) {
        return false;
    }
    let mut weg = root.to_path_buf();
    for c in &teile[..teile.len() - 1] {
        weg.push(c);
        if !echter_ordner(&weg) {
            return false;
        }
    }
    true
}

/// Löscht eine Datei, einen Ordner samt Inhalt (ohne Links zu folgen) oder
/// nur einen Link.
fn loeschen(p: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(p)?;
    if meta.file_type().is_symlink() {
        // Unter Windows ist ein Link auf einen Ordner selbst ein Ordner-Eintrag.
        return std::fs::remove_file(p).or_else(|e| std::fs::remove_dir(p).map_err(|_| e));
    }
    if meta.is_dir() {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{InstalledModule, InstalledPack};

    const TAG: Duration = Duration::from_secs(24 * 60 * 60);

    fn schreib(p: &Path, inhalt: &[u8]) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, inhalt).unwrap();
    }

    fn modul(id: &str, version: &str) -> InstalledModule {
        InstalledModule {
            id: id.into(),
            version: version.into(),
            name: Default::default(),
            platform: "macos-aarch64".into(),
            executable: id.into(),
            accepts_packs: vec![],
            needs_packs: true,
            data_dir: false,
            installed_at: 0,
        }
    }

    fn paket(id: &str, version: &str, module: &str) -> InstalledPack {
        InstalledPack {
            id: id.into(),
            version: version.into(),
            module: module.into(),
            name: Default::default(),
            files: vec![],
            language: None,
            license: "CC0-1.0".into(),
            source: None,
            attribution: None,
            installed_at: 0,
        }
    }

    /// Künstlicher Datenordner: Wiki 0.3.0 aktiv (0.2.0 alt, 0.4.0 neuer),
    /// Karte 1.0 aktiv, Paket wiki-de 2 aktiv (1 alt), unbekanntes Programm,
    /// Reste in downloads/ und vom Wiederherstellen, Ortsverzeichnis.
    fn aufbau() -> (tempfile::TempDir, DataDir) {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDir::open(tmp.path().join("daten")).unwrap();
        State::update(&d, |s| {
            s.modules
                .insert("funkloch-wiki".into(), modul("funkloch-wiki", "0.3.0"));
            s.modules
                .insert("funkloch-karte".into(), modul("funkloch-karte", "1.0"));
            s.packs
                .insert("wiki-de".into(), paket("wiki-de", "2", "funkloch-wiki"));
        })
        .unwrap();
        let r = d.root();
        schreib(&r.join("modules/funkloch-wiki/0.3.0/wiki"), b"aktiv");
        schreib(&r.join("modules/funkloch-wiki/0.2.0/wiki"), b"alt!!");
        schreib(&r.join("modules/funkloch-wiki/0.4.0/wiki"), b"neu");
        schreib(&r.join("modules/funkloch-karte/1.0/karte"), b"k");
        schreib(&r.join("modules/fremd/1.0/x"), b"fremd");
        schreib(&r.join("modules/.DS_Store"), b"mac");
        schreib(&r.join("packs/wiki-de/2/a.zim"), b"0123456789");
        schreib(&r.join("packs/wiki-de/1/a.zim"), b"01234567");
        schreib(&r.join("downloads/dl-abc.part"), b"angefangen");
        schreib(&r.join("downloads/stick-abc.part"), b"stick");
        schreib(&r.join("downloads/module-x-1.staging/inner/f"), b"rest");
        schreib(
            &r.join("moduldaten-neu-20261201-100000/funkloch-notizen/a.md"),
            b"n",
        );
        schreib(
            &r.join("moduldaten-alt-20261201-100000/funkloch-notizen/a.md"),
            b"a",
        );
        schreib(&r.join("moduldaten/funkloch-karte/orte/de.orte"), b"cache");
        schreib(
            &r.join("moduldaten/funkloch-karte/eigene-orte.geojson"),
            b"{}",
        );
        schreib(&r.join("moduldaten/funkloch-notizen/x.md"), b"notiz");
        schreib(&r.join("sicherungen/vor-wiederherstellung-1.zip"), b"zip");
        (tmp, d)
    }

    fn morgen() -> SystemTime {
        SystemTime::now() + TAG + Duration::from_secs(60)
    }

    fn pfade(p: &Plan, g: Gruppe) -> Vec<String> {
        p.gruppe(g).map(|e| e.relativ.clone()).collect()
    }

    #[test]
    fn plan_findet_gruppen() {
        let (_t, d) = aufbau();
        let p = plan(&d, &[], morgen()).unwrap();
        assert_eq!(
            pfade(&p, Gruppe::AlteVersionen),
            ["modules/funkloch-wiki/0.2.0", "packs/wiki-de/1"]
        );
        let alt = p.gruppe(Gruppe::AlteVersionen).next().unwrap();
        assert_eq!(alt.bytes, 5);
        assert_eq!(
            alt.grund,
            Grund::AlteVersion {
                art: Art::Programm,
                id: "funkloch-wiki".into(),
                version: "0.2.0".into(),
                aktiv: "0.3.0".into()
            }
        );
        assert_eq!(
            pfade(&p, Gruppe::Reste),
            [
                "downloads/dl-abc.part",
                "downloads/module-x-1.staging",
                "downloads/stick-abc.part",
                "moduldaten-neu-20261201-100000"
            ]
        );
        assert_eq!(
            pfade(&p, Gruppe::Zwischenspeicher),
            ["moduldaten/funkloch-karte/orte"]
        );
        // Unbekannt: fremdes Programm und die neuere (in Arbeit befindliche) Version.
        assert_eq!(
            pfade(&p, Gruppe::Unbekannt),
            ["modules/fremd", "modules/funkloch-wiki/0.4.0"]
        );
        assert_eq!(p.standard_summe(), 5 + 8 + 10 + 5 + 4 + 1);
        assert_eq!(p.sicherungen, 3);
        // Aktive Versionen, eigene Daten, alt-Ordner, Sicherungen: nie.
        for e in &p.eintraege {
            for nie in [
                "0.3.0",
                "packs/wiki-de/2",
                "funkloch-karte/1.0",
                "moduldaten-alt",
                "notizen/x.md",
                "eigene-orte",
                "sicherungen",
                "state.json",
                ".DS_Store",
            ] {
                assert!(!e.relativ.contains(nie), "{} enthält {nie}", e.relativ);
            }
        }
    }

    #[test]
    fn junge_reste_bleiben() {
        let (_t, d) = aufbau();
        let p = plan(&d, &[], SystemTime::now()).unwrap();
        assert!(pfade(&p, Gruppe::Reste).is_empty());
        // Alte Versionen hängen nicht vom Alter ab.
        assert_eq!(p.gruppe(Gruppe::AlteVersionen).count(), 2);
        // Ein Rest, in dem gerade etwas entsteht, gilt als jung – auch wenn der
        // Ordner selbst alt ist (die jüngste Änderung irgendwo darunter zählt).
        let spaeter = SystemTime::now() + 2 * TAG;
        let innen = d.root().join("downloads/module-x-1.staging/inner/f");
        std::fs::File::options()
            .write(true)
            .open(&innen)
            .unwrap()
            .set_modified(spaeter - TAG / 2)
            .unwrap();
        let p = plan(&d, &[], spaeter).unwrap();
        assert_eq!(
            pfade(&p, Gruppe::Reste),
            [
                "downloads/dl-abc.part",
                "downloads/stick-abc.part",
                "moduldaten-neu-20261201-100000"
            ]
        );
        let in_zukunft = SystemTime::now() + 2 * TAG;
        assert!(!alt_genug(Some(in_zukunft), SystemTime::now()));
        assert!(!alt_genug(None, morgen()));
    }

    #[test]
    fn laufendes_programm_ist_geschuetzt() {
        let (_t, d) = aufbau();
        let laufend = vec!["funkloch-wiki".to_string(), "funkloch-karte".to_string()];
        let p = plan(&d, &laufend, morgen()).unwrap();
        assert!(pfade(&p, Gruppe::AlteVersionen).is_empty(), "{p:?}");
        assert!(pfade(&p, Gruppe::Zwischenspeicher).is_empty());
        assert_eq!(pfade(&p, Gruppe::Unbekannt), ["modules/fremd"]);
        // Auch beim Ausführen: Plan ohne laufende Programme, dann startet die Wiki.
        let (_t2, d2) = aufbau();
        let ohne = plan(&d2, &[], morgen()).unwrap();
        let wahl: Vec<Eintrag> = ohne.gruppe(Gruppe::AlteVersionen).cloned().collect();
        let erg = ausfuehren(&d2, &wahl, &["funkloch-wiki".to_string()], morgen());
        assert!(erg
            .posten
            .iter()
            .all(|p| p.ausgang == Ausgang::Uebersprungen));
        assert!(d2.root().join("modules/funkloch-wiki/0.2.0").exists());
        assert!(d2.root().join("packs/wiki-de/1").exists());
    }

    #[test]
    fn ausfuehren_loescht_nur_geplantes() {
        let (_t, d) = aufbau();
        let p = plan(&d, &[], morgen()).unwrap();
        let wahl: Vec<Eintrag> = p
            .eintraege
            .iter()
            .filter(|e| e.gruppe.standard())
            .cloned()
            .collect();
        let erg = ausfuehren(&d, &wahl, &[], morgen());
        assert!(
            erg.posten.iter().all(|p| p.ausgang == Ausgang::Geloescht),
            "{erg:?}"
        );
        assert_eq!(erg.frei(), p.standard_summe());
        let r = d.root();
        for weg in [
            "modules/funkloch-wiki/0.2.0",
            "packs/wiki-de/1",
            "downloads/dl-abc.part",
            "downloads/module-x-1.staging",
            "moduldaten-neu-20261201-100000",
        ] {
            assert!(!r.join(weg).exists(), "{weg}");
        }
        for bleibt in [
            "modules/funkloch-wiki/0.3.0/wiki",
            "modules/funkloch-wiki/0.4.0/wiki",
            "modules/fremd/1.0/x",
            "packs/wiki-de/2/a.zim",
            "moduldaten/funkloch-karte/orte/de.orte",
            "moduldaten/funkloch-karte/eigene-orte.geojson",
            "moduldaten/funkloch-notizen/x.md",
            "moduldaten-alt-20261201-100000/funkloch-notizen/a.md",
            "sicherungen/vor-wiederherstellung-1.zip",
            "state.json",
            "downloads",
        ] {
            assert!(r.join(bleibt).exists(), "{bleibt}");
        }
        // Danach ist die Standardauswahl leer.
        assert_eq!(plan(&d, &[], morgen()).unwrap().standard_summe(), 0);
    }

    #[test]
    fn geaenderter_zustand_wird_uebersprungen() {
        let (_t, d) = aufbau();
        let p = plan(&d, &[], morgen()).unwrap();
        let wahl: Vec<Eintrag> = p.eintraege.clone();
        let r = d.root();
        // Zwischen Plan und Ausführen: 0.2.0 wird wieder aktiv, im Download kommt
        // etwas dazu, das fremde Programm wird eingetragen, der Rest ist schon weg.
        State::update(&d, |s| {
            s.modules
                .insert("funkloch-wiki".into(), modul("funkloch-wiki", "0.2.0"));
            s.modules.insert("fremd".into(), modul("fremd", "1.0"));
        })
        .unwrap();
        schreib(&r.join("downloads/dl-abc.part"), b"angefangen und weiter");
        std::fs::remove_dir_all(r.join("moduldaten-neu-20261201-100000")).unwrap();
        let erg = ausfuehren(&d, &wahl, &[], morgen());
        let ausgang = |rel: &str| {
            erg.posten
                .iter()
                .find(|p| p.eintrag.relativ == rel)
                .unwrap()
                .ausgang
                .clone()
        };
        for rel in [
            "modules/funkloch-wiki/0.2.0",
            "downloads/dl-abc.part",
            "modules/fremd",
            "moduldaten-neu-20261201-100000",
        ] {
            assert_eq!(ausgang(rel), Ausgang::Uebersprungen, "{rel}");
        }
        assert!(r.join("modules/funkloch-wiki/0.2.0/wiki").exists());
        assert!(r.join("modules/fremd/1.0/x").exists());
        assert!(r.join("downloads/dl-abc.part").exists());
        // Unverändert gebliebene Einträge werden gelöscht (0.4.0 ist weiter
        // „unbekannt“, das Paket weiter alt).
        assert_eq!(ausgang("packs/wiki-de/1"), Ausgang::Geloescht);
        assert_eq!(ausgang("modules/funkloch-wiki/0.4.0"), Ausgang::Geloescht);
        assert!(!r.join("packs/wiki-de/1").exists());
        // Nie Geplantes wird nie gelöscht – auch nicht, wenn es jemand in die Auswahl schreibt.
        let mut fremd = wahl[0].clone();
        fremd.pfad = r.join("modules/funkloch-wiki/0.2.0");
        fremd.relativ = "modules/funkloch-wiki/0.2.0".into();
        let erg = ausfuehren(&d, &[fremd], &[], morgen());
        assert_eq!(erg.posten[0].ausgang, Ausgang::Uebersprungen);
        assert!(r.join("modules/funkloch-wiki/0.2.0/wiki").exists());
    }

    #[test]
    fn nichts_ausserhalb_des_datenordners() {
        let (t, d) = aufbau();
        let draussen = t.path().join("draussen");
        schreib(&draussen.join("wichtig.txt"), b"bleibt");
        let p = plan(&d, &[], morgen()).unwrap();
        let mut boese = p.eintraege[0].clone();
        boese.pfad = draussen.clone();
        let mut punkte = p.eintraege[0].clone();
        punkte.pfad = d.root().join("modules/../../draussen");
        let erg = ausfuehren(&d, &[boese, punkte], &[], morgen());
        assert!(erg
            .posten
            .iter()
            .all(|p| p.ausgang == Ausgang::Uebersprungen));
        assert!(draussen.join("wichtig.txt").exists());
        assert!(!sicherer_weg(d.root(), &draussen));
        assert!(!sicherer_weg(d.root(), d.root()));
        assert!(!sicherer_weg(
            d.root(),
            &d.root().join("modules/../../draussen")
        ));
    }

    #[test]
    fn plan_ohne_lesbare_state_json() {
        let (_t, d) = aufbau();
        let p = plan(&d, &[], morgen()).unwrap();
        std::fs::write(d.state_file(), b"{kaputt").unwrap();
        assert!(plan(&d, &[], morgen()).is_err());
        let erg = ausfuehren(&d, &p.eintraege, &[], morgen());
        assert!(erg
            .posten
            .iter()
            .all(|p| matches!(p.ausgang, Ausgang::Fehler(_))));
        assert_eq!(erg.frei(), 0);
        assert!(d.root().join("modules/funkloch-wiki/0.2.0").exists());
    }

    #[cfg(unix)]
    #[test]
    fn links_werden_nicht_verfolgt() {
        use std::os::unix::fs::symlink;
        let (t, d) = aufbau();
        let r = d.root();
        let draussen = t.path().join("draussen");
        schreib(&draussen.join("wichtig.txt"), b"bleibt");
        schreib(&draussen.join("1.0/x"), b"bleibt");
        // Alte Paketversion als Link nach draußen.
        std::fs::remove_dir_all(r.join("packs/wiki-de/1")).unwrap();
        symlink(&draussen, r.join("packs/wiki-de/1")).unwrap();
        // Unbekanntes Programm als Link nach draußen.
        symlink(&draussen, r.join("modules/link-fremd")).unwrap();
        // Ein Rest als Link nach draußen.
        symlink(
            draussen.join("wichtig.txt"),
            r.join("downloads/dl-link.part"),
        )
        .unwrap();
        // Eingetragenes Programm, dessen Ordner ein Link ist: nie anfassen.
        let karte = t.path().join("karte-woanders");
        schreib(&karte.join("1.0/karte"), b"k");
        schreib(&karte.join("0.9/karte"), b"alt");
        std::fs::remove_dir_all(r.join("modules/funkloch-karte")).unwrap();
        symlink(&karte, r.join("modules/funkloch-karte")).unwrap();

        let p = plan(&d, &[], morgen()).unwrap();
        let link = p
            .eintraege
            .iter()
            .find(|e| e.relativ == "packs/wiki-de/1")
            .unwrap();
        assert!(link.link);
        assert_eq!(link.bytes, 0);
        assert!(p
            .eintraege
            .iter()
            .all(|e| !e.relativ.starts_with("modules/funkloch-karte")));
        let erg = ausfuehren(&d, &p.eintraege, &[], morgen());
        for p in &erg.posten {
            assert!(
                matches!(p.ausgang, Ausgang::Geloescht | Ausgang::Uebersprungen),
                "{p:?}"
            );
        }
        // Die Links sind weg, das Ziel ist unberührt.
        assert!(std::fs::symlink_metadata(r.join("packs/wiki-de/1")).is_err());
        assert!(std::fs::symlink_metadata(r.join("modules/link-fremd")).is_err());
        assert!(std::fs::symlink_metadata(r.join("downloads/dl-link.part")).is_err());
        assert!(draussen.join("wichtig.txt").exists());
        assert!(draussen.join("1.0/x").exists());
        assert!(karte.join("0.9/karte").exists());
        assert!(karte.join("1.0/karte").exists());

        // Liegt `modules/` selbst hinter einem Link, wird dort nichts gefunden …
        let (t2, d2) = aufbau();
        let woanders = t2.path().join("module-woanders");
        std::fs::rename(d2.root().join("modules"), &woanders).unwrap();
        symlink(&woanders, d2.root().join("modules")).unwrap();
        let p2 = plan(&d2, &[], morgen()).unwrap();
        assert!(p2
            .eintraege
            .iter()
            .all(|e| !e.relativ.starts_with("modules")));
        // … und ein Eintrag aus einem früheren Plan wird nicht gelöscht.
        let alt = Eintrag {
            gruppe: Gruppe::AlteVersionen,
            grund: Grund::AlteVersion {
                art: Art::Programm,
                id: "funkloch-wiki".into(),
                version: "0.2.0".into(),
                aktiv: "0.3.0".into(),
            },
            pfad: d2.root().join("modules/funkloch-wiki/0.2.0"),
            relativ: "modules/funkloch-wiki/0.2.0".into(),
            bytes: 5,
            geaendert: None,
            link: false,
        };
        assert!(!sicherer_weg(d2.root(), &alt.pfad));
        let erg = ausfuehren(&d2, &[alt], &[], morgen());
        assert_eq!(erg.posten[0].ausgang, Ausgang::Uebersprungen);
        assert!(woanders.join("funkloch-wiki/0.2.0/wiki").exists());
    }
}
