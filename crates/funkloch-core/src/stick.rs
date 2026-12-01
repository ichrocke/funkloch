//! Spiegel schreiben: Funkloch, ausgewählte Programme und Inhalte auf einen
//! USB-Stick (oder in einen beliebigen Ordner), damit andere sie **ohne
//! Internet** installieren können. Aufbau siehe [`crate::mirror`] und
//! `docs/stick.md`.
//!
//! Ablauf von [`write`]:
//! 1. Zielordner prüfen (eine fremde `catalog.json` wird nie überschrieben),
//!    Platz und – bei FAT32 – Dateigrößen prüfen: Dateien über 4 GiB − 1 Byte
//!    werden dort in Teilen geschrieben ([`crate::split`]).
//! 2. Den geprüften Katalog **unverändert** samt Signatur ablegen.
//! 3. Jede Datei einzeln: liegt sie schon gültig da (Größe und SHA-256), wird
//!    sie übersprungen (Wiederaufnahme nach Abbruch). Sonst kommt sie aus einem
//!    installierten Paket (erneut gegen die SHA-256 geprüft), aus dem Spiegel
//!    der Quelle oder per Download (mit Fortsetzen). Geschrieben wird immer erst
//!    `<name>.part`, dann umbenannt. In Teilen: erst `<name>.NNN.part`, umbenannt
//!    nach geprüfter SHA-256; ein Download dafür geht über eine Zwischendatei
//!    auf der Festplatte ([`Plan::downloads`]).
//! 4. Anleitung (`LIESMICH.txt`) und Übersicht schreiben.
//!
//! Gelöscht wird nichts außer eigenen, nicht mehr gültigen `.part`-Dateien und
//! der jeweils anderen Form einer Datei: Wird sie ganz geschrieben, fallen alte
//! Teile daneben weg; wird sie in Teilen geschrieben, eine ganze Datei (bzw.
//! `.part`) gleichen Namens.
//! Fehlt eine Datei, weil es kein Netz gibt, geht es mit den übrigen weiter;
//! der Bericht nennt, was fehlt.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::catalog::{
    localized, Catalog, FileRef, Resolved, VerifiedCatalog, CATALOG_FILE, SIGNATURE_FILE,
};
use crate::error::{Error, Result, StickProblem};
use crate::install::{copy_local, copy_verified, locate, not_on_stick, Offset, Progress, Tracker};
use crate::mirror::{Mirror, INSTALL_DIR, MIRROR_DIR, OVERVIEW_FILE, README_FILE};
use crate::net::Net;
use crate::paths::{
    available_space, filesystem_holds_file, filesystem_name, DataDir, FAT_MAX_FILE,
};
use crate::split::{self, Layout};
use crate::state::{write_atomic, State};

/// Erste Launcher-Version, die Dateien in Teilen lesen kann (steht in
/// `LIESMICH.txt` auf dem Stick). **Beim Release prüfen**: Das Lesen der Teile
/// erscheint mit Launcher 0.3.3.
pub const PARTS_SINCE_LAUNCHER: &str = "0.3.3";

/// Was auf den Stick soll.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    /// Programme (Modul-IDs) – jeweils für **alle** Plattformen im Katalog.
    pub modules: Vec<String>,
    /// Inhalte (Paket-IDs).
    pub packs: Vec<String>,
    /// Den Launcher für alle Plattformen beilegen.
    pub launcher: bool,
}

/// Art eines Eintrags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Der Launcher (`Funkloch installieren/<Archiv>`).
    Launcher,
    /// Ein Programm (`dateien/<sha256>`).
    Module,
    /// Ein Inhalt (`dateien/<sha256>`).
    Pack,
}

/// Eine Datei, die auf den Stick soll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Art.
    pub kind: Kind,
    /// Modul- oder Paket-ID (beim Launcher `funkloch`).
    pub id: String,
    /// Version laut Katalog.
    pub version: String,
    /// Plattform (Launcher und Programme).
    pub platform: Option<String>,
    /// Die Datei laut signiertem Katalog.
    pub file: FileRef,
    /// Dateiname aus der Adresse (zur Anzeige).
    pub name: String,
    /// Ziel relativ zum Stick-Ordner.
    pub dest: PathBuf,
    /// Bereits installierte Kopie (wird vor dem Kopieren erneut geprüft).
    pub installed: Option<PathBuf>,
}

/// Alle Dateien für eine Auswahl (jede Datei nur einmal).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// Die Dateien in Schreibreihenfolge: Launcher, Programme, Inhalte.
    pub items: Vec<Item>,
    /// Ordner für Zwischendateien auf der Festplatte (`downloads/` im
    /// Datenverzeichnis): Eine Datei, die in Teilen auf einen FAT-Stick soll und
    /// aus dem Netz kommt, wird erst hier ganz geladen (mit Fortsetzen) und dann
    /// aufgeteilt. `None` → Ordner für temporäre Dateien des Systems.
    pub downloads: Option<PathBuf>,
    /// Nur für Tests: Ziel wie ein FAT-Laufwerk mit kleinen Grenzen behandeln.
    #[doc(hidden)]
    pub test_fat: Option<Box<TestFat>>,
}

/// Testnaht: FAT-Verhalten mit kleinen Dateien prüfen, ohne FAT-Laufwerk und
/// ohne 4-GiB-Dateien.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestFat {
    /// Größte Datei, die ganz geschrieben wird (statt 4 GiB − 1 Byte).
    pub max_file: u64,
    /// Teilgröße (statt [`split::PART_SIZE`]).
    pub part_size: u64,
    /// Freier Platz für Zwischendateien (statt ermittelt).
    pub download_free: Option<u64>,
}

/// Regeln für ein Ziel: Was wird aufgeteilt, wie groß sind die Teile?
struct Rules<'a> {
    filesystem: Option<String>,
    test: Option<&'a TestFat>,
}

impl<'a> Rules<'a> {
    fn new(plan: &'a Plan, target: &Path) -> Self {
        Rules {
            filesystem: filesystem_name(target),
            test: plan.test_fat.as_deref(),
        }
    }

    /// Wird eine Datei dieser Größe in Teilen geschrieben?
    fn split(&self, size: u64) -> bool {
        match self.test {
            Some(t) => size > t.max_file,
            None => split::needs_split(self.filesystem.as_deref(), size),
        }
    }

    fn part_size(&self) -> u64 {
        self.test.map_or(split::PART_SIZE, |t| t.part_size)
    }

    /// Passt die Datei auf das Ziel – ganz oder in höchstens [`split::MAX_PARTS`] Teilen?
    fn accepts(&self, size: u64) -> bool {
        !self.split(size) || split::part_count(size, self.part_size()) <= split::MAX_PARTS
    }

    fn download_free(&self, dir: &Path) -> Option<u64> {
        self.test
            .and_then(|t| t.download_free)
            .or_else(|| available_space(dir))
    }
}

impl Plan {
    /// Summe aller Dateigrößen.
    pub fn total_size(&self) -> u64 {
        self.items.iter().map(|i| i.file.size).sum()
    }

    /// Bytes, die heruntergeladen werden müssen, wenn nichts davon auf dem Ziel liegt.
    pub fn download_size(&self) -> u64 {
        self.items
            .iter()
            .filter(|i| i.installed.is_none())
            .map(|i| i.file.size)
            .sum()
    }
}

/// Stellt die Dateien für eine Auswahl zusammen. `installed` (Datenverzeichnis
/// und dessen `state.json`) erlaubt, schon installierte Paketdateien zu
/// verwenden, statt sie neu zu laden.
pub fn plan(
    catalog: &Catalog,
    selection: &Selection,
    installed: Option<(&DataDir, &State)>,
) -> Result<Plan> {
    let mut items = Vec::new();
    let mut seen = BTreeSet::new();
    let mut push = |item: Item| {
        if seen.insert(item.dest.clone()) {
            items.push(item);
        }
    };
    if selection.launcher {
        if let Some(l) = &catalog.launcher {
            for (platform, file) in &l.builds {
                let name = file.file_name()?;
                push(Item {
                    kind: Kind::Launcher,
                    id: crate::selfupdate::LAUNCHER_EXE.into(),
                    version: l.version.clone(),
                    platform: Some(platform.clone()),
                    file: file.clone(),
                    dest: Path::new(INSTALL_DIR).join(&name),
                    name,
                    installed: None,
                });
            }
        }
    }
    for id in &selection.modules {
        let m = catalog
            .module(id)
            .ok_or_else(|| Error::NotInCatalog { id: id.clone() })?;
        for (platform, file) in &m.builds {
            push(Item {
                kind: Kind::Module,
                id: m.id.clone(),
                version: m.version.clone(),
                platform: Some(platform.clone()),
                file: file.clone(),
                name: file.file_name().unwrap_or_else(|_| file.url.clone()),
                dest: mirror_dest(file)?,
                installed: None,
            });
        }
    }
    for id in &selection.packs {
        let p = catalog
            .pack(id)
            .ok_or_else(|| Error::NotInCatalog { id: id.clone() })?;
        for file in &p.files {
            let name = file.file_name()?;
            let copy = installed.and_then(|(data, state)| {
                let ip = state.packs.get(&p.id)?;
                ip.files.contains(&name).then_some(())?;
                let path = data.pack_dir(&ip.id, &ip.version).ok()?.join(&name);
                let len = std::fs::metadata(&path).ok()?.len();
                (len == file.size).then_some(path)
            });
            push(Item {
                kind: Kind::Pack,
                id: p.id.clone(),
                version: p.version.clone(),
                platform: None,
                file: file.clone(),
                name,
                dest: mirror_dest(file)?,
                installed: copy,
            });
        }
    }
    Ok(Plan {
        items,
        downloads: installed.map(|(data, _)| data.downloads_dir()),
        test_fat: None,
    })
}

fn mirror_dest(file: &FileRef) -> Result<PathBuf> {
    Mirror::at("")
        .file_path(file)
        .ok_or_else(|| Error::CatalogInvalid {
            detail: format!("sha256 of {}", file.url),
        })
}

/// Vorab-Prüfung des Ziels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetCheck {
    /// Freier Platz (falls ermittelbar).
    pub free: Option<u64>,
    /// Dateisystem (z. B. `msdos`, `vfat`, `FAT32`, `exfat`), falls ermittelbar.
    pub filesystem: Option<String>,
    /// Bytes, die noch geschrieben werden müssen (fertige Dateien zählen nicht).
    pub needed: u64,
    /// Bytes, die schon (in passender Größe) auf dem Ziel liegen.
    pub present: u64,
    /// Indizes der Dateien, die das Dateisystem nicht aufnehmen kann (FAT32 und
    /// selbst in 1000 Teilen zu groß – praktisch nie).
    pub too_large: Vec<usize>,
    /// Indizes der Dateien, die in Teilen geschrieben werden (FAT32, über 4 GiB).
    pub split: Vec<usize>,
}

impl TargetCheck {
    /// Reicht der Platz? (Unbekannt → ja; das Schreiben meldet sonst „Speicher voll“.)
    pub fn enough_space(&self) -> bool {
        self.free.is_none_or(|f| f >= self.needed)
    }
}

/// Kann das Dateisystem des Ziels eine Datei dieser Größe **als ganze Datei**
/// speichern? (Unbekanntes Dateisystem → ja.)
pub fn target_holds(filesystem: Option<&str>, size: u64) -> bool {
    size <= FAT_MAX_FILE || filesystem_holds_file(filesystem, size)
}

/// Kann [`write`] eine Datei dieser Größe auf das Ziel schreiben – ganz oder
/// in Teilen? (Auf FAT32 nur bei mehr als 1000 Teilen à knapp 4 GiB nicht.)
pub fn target_accepts(filesystem: Option<&str>, size: u64) -> bool {
    !split::needs_split(filesystem, size)
        || split::part_count(size, split::PART_SIZE) <= split::MAX_PARTS
}

/// Liegt `dest` als vollständiger Satz Teile für diese Datei da (nur Größen,
/// ohne SHA-256)? Liefert die Anzahl der Teile.
fn complete_parts(dest: &Path, file: &FileRef) -> Option<usize> {
    match split::layout(dest) {
        Ok(Layout::Parts(p)) if split::check_parts(&p, file.size, "").is_ok() => Some(p.len()),
        _ => None,
    }
}

/// Wie liegt die Datei auf dem Ziel (nur Größen geprüft)? `None`: gar nicht
/// oder unvollständig; `Some(0)`: ganz; `Some(n)`: in `n` Teilen.
fn present_on_target(dest: &Path, file: &FileRef) -> Option<usize> {
    match split::layout(dest) {
        Ok(Layout::Whole(len)) if len == file.size => Some(0),
        Ok(Layout::Parts(_)) => complete_parts(dest, file),
        _ => None,
    }
}

/// Prüft das Ziel: freier Platz, Dateisystem, was schon da ist.
///
/// Auf FAT32 zählen Dateien über 4 GiB als „wird aufgeteilt“ ([`TargetCheck::split`]);
/// ein vollständiger Satz Teile zählt dann als vorhanden. Der Platzbedarf
/// bleibt gleich (Summe der Teile = Dateigröße).
pub fn check_target(plan: &Plan, target: &Path) -> TargetCheck {
    let rules = Rules::new(plan, target);
    let mut needed = 0;
    let mut present = 0;
    let mut too_large = Vec::new();
    let mut split = Vec::new();
    for (i, item) in plan.items.iter().enumerate() {
        if !rules.accepts(item.file.size) {
            too_large.push(i);
            continue;
        }
        let dest = target.join(&item.dest);
        if rules.split(item.file.size) {
            split.push(i);
            // Neue Teile entstehen neben alten als Arbeitsdateien: Unvollständige
            // Sätze zählen nicht.
            if complete_parts(&dest, &item.file).is_some() {
                present += item.file.size;
            } else {
                needed += item.file.size;
            }
            continue;
        }
        match std::fs::metadata(&dest) {
            Ok(m) if m.is_file() && m.len() == item.file.size => present += item.file.size,
            _ => {
                // Angefangene Datei: nur der Rest braucht noch Platz.
                let part = std::fs::metadata(part_of(&dest)).map_or(0, |m| m.len());
                needed += item.file.size.saturating_sub(part);
            }
        }
    }
    TargetCheck {
        free: available_space(target),
        filesystem: rules.filesystem,
        needed,
        present,
        too_large,
        split,
    }
}

/// Was mit einer Datei geschehen ist.
#[derive(Debug)]
pub enum Outcome {
    /// Lag schon gültig auf dem Ziel.
    AlreadyThere,
    /// Aus einem installierten Paket kopiert.
    Copied,
    /// Aus dem Spiegel der Quelle kopiert.
    FromMirror,
    /// Heruntergeladen.
    Downloaded,
    /// Nicht geschrieben.
    Failed(Error),
}

impl Outcome {
    /// Liegt die Datei jetzt auf dem Ziel?
    pub fn ok(&self) -> bool {
        !matches!(self, Outcome::Failed(_))
    }
}

/// Ergebnis von [`write`]: für jede Datei des Plans (gleiche Reihenfolge).
#[derive(Debug, Default)]
pub struct Report {
    /// Ergebnisse in der Reihenfolge von [`Plan::items`].
    pub outcomes: Vec<Outcome>,
}

impl Report {
    /// Alle Dateien liegen auf dem Ziel.
    pub fn complete(&self) -> bool {
        self.outcomes.iter().all(Outcome::ok)
    }

    /// Indizes der fehlgeschlagenen Dateien.
    pub fn failed(&self) -> Vec<usize> {
        (0..self.outcomes.len())
            .filter(|&i| !self.outcomes[i].ok())
            .collect()
    }
}

/// Schreibt Katalog, Signatur und alle Dateien des Plans nach `target`.
///
/// - Abbrechen (`progress.is_cancelled`) → `Err(Cancelled)`; Fertiges bleibt,
///   angefangene Downloads werden beim nächsten Mal fortgesetzt.
/// - Fehler beim Schreiben auf das Ziel (voll, schreibgeschützt …) → `Err`.
/// - Datei nicht zu bekommen (kein Netz, falsche Prüfsumme …) → im Bericht.
pub fn write(
    net: &Net,
    catalog: &VerifiedCatalog,
    plan: &Plan,
    target: &Path,
    progress: &mut dyn Progress,
) -> Result<Report> {
    prepare_target(target)?;
    let check = check_target(plan, target);
    if let Some(free) = check.free.filter(|_| !check.enough_space()) {
        return Err(Error::NotEnoughSpace {
            needed: check.needed,
            free,
        });
    }
    // Erst die Signatur, dann den Katalog (wie im Cache): passt beides nicht
    // zusammen, lehnt der Launcher den Katalog ab – nie wird Ungeprüftes benutzt.
    write_atomic(
        &target.join(SIGNATURE_FILE),
        catalog.raw_signature.as_bytes(),
    )?;
    write_atomic(&target.join(CATALOG_FILE), &catalog.raw)?;

    let mut tracker = Tracker {
        sink: progress,
        done: 0,
        total: plan.total_size(),
    };
    tracker.sink.update(0, tracker.total);
    let mut report = Report::default();
    let rules = Rules::new(plan, target);
    let downloads = plan.downloads.clone().unwrap_or_else(std::env::temp_dir);
    let count = plan.items.len();
    let mut result = Ok(());
    for (i, item) in plan.items.iter().enumerate() {
        tracker.sink.step(i, count, &item.name);
        let base = tracker.done;
        let outcome = if check.too_large.contains(&i) {
            Outcome::Failed(Error::TooLargeForFat {
                file: item.name.clone(),
            })
        } else {
            let written = if check.split.contains(&i) {
                write_parts(net, catalog, &rules, &downloads, item, target, &mut tracker)
            } else {
                write_item(net, catalog, item, target, &mut tracker)
            };
            match written {
                Ok(o) => o,
                Err(e) if aborts(&e) => {
                    result = Err(e);
                    break;
                }
                Err(e) => Outcome::Failed(e),
            }
        };
        tracker.done = base + item.file.size;
        tracker.sink.update(tracker.done, tracker.total);
        report.outcomes.push(outcome);
    }
    // Anleitung und Übersicht auch nach einem Abbruch: Was da ist, ist nutzbar.
    let finished = finish(catalog, plan, target);
    result?;
    finished?;
    Ok(report)
}

/// Bricht dieser Fehler das ganze Schreiben ab (statt nur die eine Datei)?
fn aborts(e: &Error) -> bool {
    matches!(e, Error::Cancelled | Error::Io { .. })
}

/// Legt den Zielordner an und prüft, dass keine fremde `catalog.json` dort liegt.
fn prepare_target(target: &Path) -> Result<()> {
    for d in [target.join(MIRROR_DIR), target.join(INSTALL_DIR)] {
        std::fs::create_dir_all(&d).map_err(|e| Error::io(&d, e))?;
    }
    let existing = target.join(CATALOG_FILE);
    match std::fs::read(&existing) {
        Ok(raw) if Catalog::from_json(&raw).is_err() => Err(Error::StickTargetForeign {
            path: target.to_path_buf(),
        }),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::io(&existing, e)),
    }
}

fn part_of(dest: &Path) -> PathBuf {
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    dest.with_file_name(name)
}

fn write_item(
    net: &Net,
    catalog: &VerifiedCatalog,
    item: &Item,
    target: &Path,
    tracker: &mut Tracker<'_>,
) -> Result<Outcome> {
    let dest = target.join(&item.dest);
    let part = part_of(&dest);
    // Wiederaufnahme: Eine fertige Datei mit richtiger Größe wird geprüft und
    // bei Erfolg nicht erneut geschrieben.
    if std::fs::metadata(&dest).is_ok_and(|m| m.is_file() && m.len() == item.file.size)
        && verify_existing(&dest, &item.file, tracker)?
    {
        // Teile daneben (etwa von einem früher FAT-formatierten Stick) wären doppelt.
        split::remove_parts(&dest)?;
        return Ok(Outcome::AlreadyThere);
    }
    let base = tracker.done;
    let mut outcome = None;
    if let Some(src) = &item.installed {
        match copy_verified(src, &part, &item.file, &item.name, tracker) {
            Ok(()) => outcome = Some(Outcome::Copied),
            Err(e) => {
                // Abbruch oder Fehler beim Schreiben aufs Ziel → abbrechen.
                // Installierte Kopie unlesbar oder verändert → aus dem Katalog holen.
                let fatal = match &e {
                    Error::Cancelled => true,
                    Error::Io { path, .. } => path != src,
                    _ => false,
                };
                if fatal {
                    return Err(e);
                }
                tracker.done = base;
            }
        }
    }
    let outcome = match outcome {
        Some(o) => o,
        None => {
            let located = locate(&catalog.location, &item.file)?;
            match &located.source {
                // Liegt die Datei auf dem Quell-Stick in Teilen, entsteht hier
                // die ganze Datei (das Ziel braucht keine Teile).
                Resolved::Local(src) => {
                    copy_local(&located, src, &part, &item.file, &item.name, tracker)
                        .map_err(|e| source_error(e, src))?;
                    Outcome::FromMirror
                }
                Resolved::Remote(url) => {
                    let mut offset = Offset { tracker, base };
                    net.download(url, &item.file, &item.name, &part, &mut offset)
                        .map_err(|e| not_on_stick(e, &located, &item.name))?;
                    Outcome::Downloaded
                }
            }
        }
    };
    std::fs::rename(&part, &dest).map_err(|e| Error::io(&dest, e))?;
    split::remove_parts(&dest)?;
    Ok(outcome)
}

/// Schreibt eine Datei in Teilen (`<dest>.000`, …) – für FAT32-Ziele.
///
/// Quellen wie bei [`write_item`]; ein Download geht über eine Zwischendatei in
/// `downloads` (vorher Platzprüfung, sonst [`Error::NoSpaceForSplit`] nur für
/// diese Datei), die danach gelöscht wird. Nach Erfolg werden eine ganze Datei
/// und eine alte `.part`-Datei gleichen Namens entfernt (die ganze Datei hätte
/// beim Lesen Vorrang).
fn write_parts(
    net: &Net,
    catalog: &VerifiedCatalog,
    rules: &Rules<'_>,
    downloads: &Path,
    item: &Item,
    target: &Path,
    tracker: &mut Tracker<'_>,
) -> Result<Outcome> {
    let dest = target.join(&item.dest);
    let outcome = write_parts_inner(net, catalog, rules, downloads, item, &dest, tracker)?;
    for p in [dest.clone(), part_of(&dest)] {
        match std::fs::remove_file(&p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(Error::io(&p, e)),
            _ => {}
        }
    }
    Ok(outcome)
}

fn write_parts_inner(
    net: &Net,
    catalog: &VerifiedCatalog,
    rules: &Rules<'_>,
    downloads: &Path,
    item: &Item,
    dest: &Path,
    tracker: &mut Tracker<'_>,
) -> Result<Outcome> {
    let part_size = rules.part_size();
    let base = tracker.done;
    // Wiederaufnahme: Ein vollständiger Satz Teile wird über alle Teile gegen
    // die SHA-256 geprüft.
    if complete_parts(dest, &item.file).is_some() {
        let mut offset = Offset { tracker, base };
        match split::verify_parts(dest, &item.file, &item.name, &mut offset) {
            Ok(()) => return Ok(Outcome::AlreadyThere),
            Err(e @ (Error::Cancelled | Error::Io { .. })) => return Err(e),
            // Veränderter Teil: neu schreiben.
            Err(_) => tracker.done = base,
        }
    }
    if let Some(src) = &item.installed {
        let mut offset = Offset { tracker, base };
        match split::split(src, dest, &item.file, part_size, &item.name, &mut offset) {
            Ok(_) => return Ok(Outcome::Copied),
            Err(e) => {
                // Wie in `write_item`: nur eine unlesbare oder veränderte
                // installierte Kopie führt zur nächsten Quelle.
                let fatal = match &e {
                    Error::Cancelled => true,
                    Error::Io { path, .. } => path != src,
                    _ => false,
                };
                if fatal {
                    return Err(e);
                }
                tracker.done = base;
            }
        }
    }
    let located = locate(&catalog.location, &item.file)?;
    match &located.source {
        Resolved::Local(src) => {
            let mut offset = Offset { tracker, base };
            let r = if located.parts {
                split::split_parts(src, dest, &item.file, part_size, &item.name, &mut offset)
            } else {
                split::split(src, dest, &item.file, part_size, &item.name, &mut offset)
            };
            r.map_err(|e| source_error(e, src))?;
            Ok(Outcome::FromMirror)
        }
        Resolved::Remote(url) => {
            // Auf FAT kann die ganze Datei nicht als `.part` auf dem Stick
            // liegen: erst ganz auf die Festplatte, dann aufteilen.
            std::fs::create_dir_all(downloads).map_err(|e| Error::io(downloads, e))?;
            let tmp = crate::net::split_temp_path(downloads, &item.file);
            let have = std::fs::metadata(&tmp).map_or(0, |m| m.len());
            let needed = item.file.size.saturating_sub(have);
            if let Some(free) = rules.download_free(downloads).filter(|f| *f < needed) {
                return Err(Error::NoSpaceForSplit {
                    file: item.name.clone(),
                    needed,
                    free,
                });
            }
            let mut half = Halves {
                tracker,
                base,
                size: item.file.size,
                second: false,
            };
            net.download(url, &item.file, &item.name, &tmp, &mut half)
                .map_err(|e| not_on_stick(e, &located, &item.name))?;
            half.second = true;
            // Geht das Aufteilen schief, bleibt die geprüfte Zwischendatei für
            // das nächste Mal liegen (wie ein angefangener Download).
            split::split(&tmp, dest, &item.file, part_size, &item.name, &mut half)?;
            let _ = std::fs::remove_file(&tmp);
            Ok(Outcome::Downloaded)
        }
    }
}

/// Fortschritt für Laden und Aufteilen nacheinander: jeder Schritt zählt halb.
struct Halves<'a, 'b> {
    tracker: &'a mut Tracker<'b>,
    base: u64,
    size: u64,
    second: bool,
}

impl Progress for Halves<'_, '_> {
    fn update(&mut self, done: u64, _total: u64) {
        let first = if self.second { self.size / 2 } else { 0 };
        self.tracker.done = self.base + first + done / 2;
        self.tracker
            .sink
            .update(self.tracker.done, self.tracker.total);
    }
    fn is_cancelled(&self) -> bool {
        self.tracker.sink.is_cancelled()
    }
}

/// Eine fehlende oder unlesbare Quelldatei betrifft nur diese eine Datei,
/// nicht das ganze Schreiben (anders als ein Fehler auf dem Ziel).
/// Teile der Quelle (`<src>.000` …) zählen dabei wie die Quelle selbst.
fn source_error(e: Error, src: &Path) -> Error {
    let from_source = |path: &Path| {
        path == src
            || (path.parent() == src.parent()
                && crate::split::parse_part_name(
                    &path.file_name().unwrap_or_default().to_string_lossy(),
                )
                .is_some_and(|(stem, _)| src.file_name().is_some_and(|n| n == stem)))
    };
    match e {
        Error::Io { path, source } if from_source(&path) => Error::NotOnStick {
            file: path.display().to_string(),
            detail: source.to_string(),
            problem: StickProblem::Unknown,
        },
        other => other,
    }
}

/// Prüft eine vorhandene Datei gegen die SHA-256 (mit Fortschritt und Abbrechen).
fn verify_existing(path: &Path, file: &FileRef, tracker: &mut Tracker<'_>) -> Result<bool> {
    let base = tracker.done;
    let mut f = File::open(path).map_err(|e| Error::io(path, e))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        if tracker.sink.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let n = f.read(&mut buf).map_err(|e| Error::io(path, e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        tracker.done += n as u64;
        tracker.sink.update(tracker.done, tracker.total);
    }
    let ok = hex::encode(hasher.finalize()).eq_ignore_ascii_case(file.sha256.trim());
    if !ok {
        tracker.done = base;
    }
    Ok(ok)
}

/// Schreibt Anleitung und Übersicht (aus dem, was jetzt wirklich da ist).
fn finish(catalog: &VerifiedCatalog, plan: &Plan, target: &Path) -> Result<()> {
    let present: Vec<(&Item, usize)> = plan
        .items
        .iter()
        .filter_map(|i| Some((i, present_on_target(&target.join(&i.dest), &i.file)?)))
        .collect();
    let readme = readme_text(&catalog.catalog, &present, target);
    write_atomic(
        &target.join(INSTALL_DIR).join(README_FILE),
        readme.as_bytes(),
    )?;
    let overview = overview_text(&catalog.catalog, &present);
    write_atomic(
        &target.join(MIRROR_DIR).join(OVERVIEW_FILE),
        overview.as_bytes(),
    )
}

/// Anzeigename einer Plattform-Kennung für die Anleitung.
pub fn platform_name(platform: &str) -> &'static str {
    match platform {
        "windows-x86_64" => "Windows (64 Bit)",
        "windows-aarch64" => "Windows auf ARM",
        "macos-universal" => "macOS (Intel und Apple Silicon)",
        "macos-aarch64" => "macOS (Apple Silicon)",
        "macos-x86_64" => "macOS (Intel)",
        "linux-x86_64" => "Linux (64 Bit, x86)",
        "linux-aarch64" => "Linux (ARM, z. B. Raspberry Pi)",
        _ => "anderes System",
    }
}

/// Text von `Funkloch installieren/LIESMICH.txt` (Windows-Zeilenenden, damit
/// ihn auch der Windows-Editor ordentlich zeigt). `present`: was auf dem Stick
/// liegt, mit der Anzahl der Teile (0 = ganze Datei).
pub fn readme_text(catalog: &Catalog, present: &[(&Item, usize)], target: &Path) -> String {
    let mut s = String::new();
    s.push_str("Funkloch installieren – ohne Internet\n");
    s.push_str("=====================================\n\n");
    s.push_str(
        "Auf diesem Stick liegen Funkloch und Programme und Inhalte dafür.\n\
         Funkloch ist kostenlos, werbefrei und funktioniert ohne Internet.\n\n",
    );
    let launchers: Vec<&Item> = present
        .iter()
        .map(|(i, _)| *i)
        .filter(|i| i.kind == Kind::Launcher)
        .collect();
    s.push_str("1. Nimm das Archiv für dein System (in diesem Ordner):\n\n");
    if launchers.is_empty() {
        s.push_str("   (Auf diesem Stick liegt kein Funkloch-Archiv. Lade Funkloch von\n");
        s.push_str("   https://github.com/ichrocke/funkloch/releases/latest)\n");
    }
    for l in &launchers {
        let p = l.platform.as_deref().unwrap_or_default();
        s.push_str(&format!("   - {}: {}\n", platform_name(p), l.name));
    }
    s.push_str(
        "\n2. Entpacken:\n\
         \x20  - Windows: Rechtsklick auf die .zip-Datei → „Alle extrahieren“,\n\
         \x20    dann im neuen Ordner „funkloch.exe“ doppelt anklicken. Warnt\n\
         \x20    SmartScreen: „Weitere Informationen“ → „Trotzdem ausführen“.\n\
         \x20  - macOS: Die .zip-Datei doppelt anklicken. Es entsteht „Funkloch.app“.\n\
         \x20    Zieh sie in den Ordner „Programme“ und starte sie dort. Meldet macOS,\n\
         \x20    dass es die App nicht prüfen kann: Systemeinstellungen → Datenschutz\n\
         \x20    & Sicherheit → ganz unten bei Funkloch „Dennoch öffnen“.\n\
         \x20  - Linux: tar -xzf funkloch-linux-….tar.gz und dann ./funkloch starten.\n\n",
    );
    s.push_str(&format!(
        "3. In Funkloch unter „Quellen“ auf „Ordner wählen …“ klicken und diesen\n\
         \x20  Ordner wählen (darin liegt „catalog.json“):\n\
         \x20  {}\n\
         \x20  Startest du Funkloch direkt hier vom Stick, schlägt es den Stick\n\
         \x20  selbst als Quelle vor.\n\n",
        target.display()
    ));
    s.push_str(
        "4. Im Katalog steht bei allem, was auf dem Stick liegt, „Auf dem Stick“.\n\
         \x20  Installieren geht dann ohne Internet. Alles wird vorher geprüft:\n\
         \x20  Der Katalog ist signiert, jede Datei hat eine Prüfsumme. Veränderte\n\
         \x20  Dateien lehnt Funkloch ab.\n\n",
    );
    if present.iter().any(|(_, parts)| *parts > 0) {
        s.push_str(&format!(
            "Große Dateien liegen in Teilen (im Ordner „dateien“ mit den Endungen\n\
             .000, .001, …), weil dieser Stick FAT32 nutzt und keine Dateien über\n\
             4 GB speichern kann. Funkloch setzt sie beim Installieren wieder\n\
             zusammen und prüft sie; dafür braucht es Funkloch ab Version {PARTS_SINCE_LAUNCHER}.\n\
             Ältere Versionen übergehen die Teile und laden die Datei, wenn Internet\n\
             da ist. Teile nicht umbenennen oder einzeln löschen.\n\n"
        ));
    }
    if present.iter().any(|(i, _)| i.kind == Kind::Pack) {
        s.push_str(
            "Lizenzen: Die Inhalte auf diesem Stick haben eigene Lizenzen. Sie stehen\n\
             in „dateien/UEBERSICHT.txt“ und im Katalog von Funkloch. Wer Inhalte\n\
             weitergibt, muss die Namensnennung mitgeben; dieser Stick tut das mit\n\
             der Übersicht. Lass sie auf dem Stick.\n",
        );
        let nc = non_commercial_names(catalog, present);
        if !nc.is_empty() {
            s.push_str(&format!(
                "Nur nicht kommerziell: {}. Diese Inhalte darfst du nur nicht\n\
                 kommerziell nutzen und weitergeben. Verkaufe diesen Stick nicht.\n",
                nc.join(", ")
            ));
        }
        s.push('\n');
    }
    s.push_str(&format!(
        "Katalog: {} (Stand {})\n",
        catalog.name,
        if catalog.generated.is_empty() {
            "unbekannt"
        } else {
            catalog.generated.as_str()
        }
    ));
    s.push_str("Mehr: https://funkloch.chaosinstitut.de\n");
    s.replace('\n', "\r\n")
}

/// Verlangt die Lizenz „nicht kommerziell“ (Kürzel `NC` wie in `CC BY-NC-SA 3.0`)?
pub fn is_non_commercial(license: &str) -> bool {
    license
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|t| t.eq_ignore_ascii_case("NC"))
}

/// Namen der Pakete mit „nicht kommerziell“-Lizenz unter den vorhandenen
/// Dateien (jedes Paket einmal, in der Reihenfolge des Plans).
pub fn non_commercial_names(catalog: &Catalog, present: &[(&Item, usize)]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    present
        .iter()
        .filter(|(i, _)| i.kind == Kind::Pack)
        .filter_map(|(i, _)| catalog.pack(&i.id))
        .filter(|p| is_non_commercial(&p.license) && seen.insert(p.id.clone()))
        .map(|p| localized(&p.name, "de").to_string())
        .collect()
}

/// Text von `dateien/UEBERSICHT.txt`: welche Datei was ist (nur zur
/// Information). `present` wie bei [`readme_text`].
pub fn overview_text(catalog: &Catalog, present: &[(&Item, usize)]) -> String {
    let mut s = String::new();
    s.push_str("Funkloch – Dateien auf diesem Stick\r\n");
    s.push_str(
        "Nur zur Information. Funkloch liest diese Datei nicht: Es prüft jede Datei\r\n\
         über ihre SHA-256 aus dem signierten Katalog (catalog.json).\r\n\r\n",
    );
    let mut seen = std::collections::HashSet::new();
    for &(i, parts) in present {
        let name = match i.kind {
            Kind::Launcher => "Funkloch".to_string(),
            Kind::Module => catalog
                .module(&i.id)
                .map(|m| localized(&m.name, "de").to_string())
                .unwrap_or_else(|| i.id.clone()),
            Kind::Pack => catalog
                .pack(&i.id)
                .map(|p| localized(&p.name, "de").to_string())
                .unwrap_or_else(|| i.id.clone()),
        };
        let platform = i
            .platform
            .as_deref()
            .map(|p| format!(", {}", platform_name(p)))
            .unwrap_or_default();
        s.push_str(&format!(
            "{}\r\n    {name} {}{platform} – {} ({} Byte)\r\n",
            i.dest.display(),
            i.version,
            i.name,
            i.file.size
        ));
        if i.kind == Kind::Pack && seen.insert(i.id.as_str()) {
            if let Some(p) = catalog.pack(&i.id) {
                let mut line = |label: &str, value: &str| {
                    if !value.trim().is_empty() {
                        s.push_str(&format!("    {label}: {}\r\n", value.trim()));
                    }
                };
                line("Lizenz", &p.license);
                line(
                    "Namensnennung",
                    p.attribution.as_deref().unwrap_or_default(),
                );
                line("Herkunft", p.source.as_deref().unwrap_or_default());
            }
        }
        if parts > 0 {
            s.push_str(&format!(
                "    in {parts} Teilen: {}.000 bis .{:03} (Funkloch ab {PARTS_SINCE_LAUNCHER})\r\n",
                i.dest.display(),
                parts - 1
            ));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn license_fixture(licenses: &[(&str, &str)]) -> (Catalog, Vec<Item>) {
        use crate::catalog::{FileRef, LocalizedText, PackEntry};
        let mut catalog = Catalog {
            schema: 1,
            generated: String::new(),
            name: "T".into(),
            modules: vec![],
            packs: vec![],
            launcher: None,
        };
        let mut items = Vec::new();
        for (id, license) in licenses {
            let file = FileRef {
                url: format!("{id}.zim"),
                sha256: "0".repeat(64),
                size: 1,
            };
            catalog.packs.push(PackEntry {
                id: (*id).into(),
                module: "m".into(),
                name: LocalizedText::from([("de".to_string(), format!("Name {id}"))]),
                description: LocalizedText::new(),
                version: "1".into(),
                language: None,
                files: vec![file.clone()],
                license: (*license).into(),
                source: Some("https://example.org/".into()),
                attribution: Some(format!("Autoren von {id}")),
                group: LocalizedText::new(),
                order: None,
                group_note: LocalizedText::new(),
                contains: vec![],
            });
            items.push(Item {
                kind: Kind::Pack,
                id: (*id).into(),
                version: "1".into(),
                platform: None,
                file,
                name: format!("{id}.zim"),
                dest: PathBuf::from(format!("dateien/{id}.zim")),
                installed: None,
            });
        }
        (catalog, items)
    }

    #[test]
    fn texts_name_licenses_and_warn_only_for_non_commercial() {
        let (c, items) = license_fixture(&[("wiki", "CC BY-SA 4.0"), ("ifix", "CC BY-NC-SA 3.0")]);
        let present: Vec<(&Item, usize)> = items.iter().map(|i| (i, 0)).collect();
        let overview = overview_text(&c, &present);
        assert!(
            overview.contains("    Lizenz: CC BY-SA 4.0\r\n"),
            "{overview}"
        );
        assert!(
            overview.contains("    Namensnennung: Autoren von ifix\r\n"),
            "{overview}"
        );
        assert!(
            overview.contains("    Herkunft: https://example.org/\r\n"),
            "{overview}"
        );
        let readme = readme_text(&c, &present, Path::new("/x"));
        assert!(readme.contains("eigene Lizenzen"), "{readme}");
        assert!(
            readme.contains("Nur nicht kommerziell: Name ifix."),
            "{readme}"
        );
        assert!(!readme.contains("Name wiki."), "{readme}");

        let only_sa: Vec<(&Item, usize)> = vec![(&items[0], 0)];
        let readme = readme_text(&c, &only_sa, Path::new("/x"));
        assert!(readme.contains("eigene Lizenzen"), "{readme}");
        assert!(!readme.contains("nicht kommerziell"), "{readme}");
    }

    #[test]
    fn detects_non_commercial_license() {
        assert!(is_non_commercial("CC BY-NC-SA 3.0"));
        assert!(is_non_commercial("CC BY-NC 4.0"));
        assert!(!is_non_commercial("CC BY-SA 4.0"));
        assert!(!is_non_commercial("ODbL 1.0"));
        assert!(!is_non_commercial(""));
        assert!(!is_non_commercial("Unlicensed-ENCODE"));
    }

    #[test]
    fn fat_limit_only_for_fat() {
        assert!(target_holds(Some("msdos"), FAT_MAX_FILE));
        assert!(!target_holds(Some("msdos"), FAT_MAX_FILE + 1));
        assert!(target_holds(Some("exfat"), FAT_MAX_FILE + 1));
        assert!(target_holds(None, FAT_MAX_FILE + 1));
    }

    #[test]
    fn part_names() {
        assert_eq!(
            part_of(Path::new("/s/dateien/ab")),
            PathBuf::from("/s/dateien/ab.part")
        );
    }

    #[test]
    fn foreign_catalog_is_never_overwritten() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join(CATALOG_FILE), b"{\"irgendwas\": 1}").unwrap();
        assert!(matches!(
            prepare_target(tmp.path()),
            Err(Error::StickTargetForeign { .. })
        ));
        std::fs::write(
            tmp.path().join(CATALOG_FILE),
            br#"{"schema":1,"name":"Alt","modules":[],"packs":[]}"#,
        )
        .unwrap();
        prepare_target(tmp.path()).unwrap();
    }
}
