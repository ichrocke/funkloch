//! Spiegel schreiben: Funkloch, ausgewählte Programme und Inhalte auf einen
//! USB-Stick (oder in einen beliebigen Ordner), damit andere sie **ohne
//! Internet** installieren können. Aufbau siehe [`crate::mirror`] und
//! `docs/stick.md`.
//!
//! Ablauf von [`write`]:
//! 1. Zielordner prüfen (eine fremde `catalog.json` wird nie überschrieben),
//!    Platz und – bei FAT32 – Dateigrößen prüfen.
//! 2. Den geprüften Katalog **unverändert** samt Signatur ablegen.
//! 3. Jede Datei einzeln: liegt sie schon gültig da (Größe und SHA-256), wird
//!    sie übersprungen (Wiederaufnahme nach Abbruch). Sonst kommt sie aus einem
//!    installierten Paket (erneut gegen die SHA-256 geprüft), aus dem Spiegel
//!    der Quelle oder per Download (mit Fortsetzen). Geschrieben wird immer erst
//!    `<name>.part`, dann umbenannt.
//! 4. Anleitung (`LIESMICH.txt`) und Übersicht schreiben.
//!
//! Gelöscht wird nichts außer eigenen, nicht mehr gültigen `.part`-Dateien.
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
use crate::error::{Error, Result};
use crate::install::{copy_local, copy_verified, locate, not_on_stick, Offset, Progress, Tracker};
use crate::mirror::{Mirror, INSTALL_DIR, MIRROR_DIR, OVERVIEW_FILE, README_FILE};
use crate::net::Net;
use crate::paths::{
    available_space, filesystem_holds_file, filesystem_name, DataDir, FAT_MAX_FILE,
};
use crate::state::{write_atomic, State};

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
    Ok(Plan { items })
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
    /// Indizes der Dateien, die das Dateisystem nicht aufnehmen kann (FAT32, über 4 GiB).
    pub too_large: Vec<usize>,
}

impl TargetCheck {
    /// Reicht der Platz? (Unbekannt → ja; das Schreiben meldet sonst „Speicher voll“.)
    pub fn enough_space(&self) -> bool {
        self.free.is_none_or(|f| f >= self.needed)
    }
}

/// Kann das Dateisystem des Ziels eine Datei dieser Größe speichern?
/// (Unbekanntes Dateisystem → ja.)
pub fn target_holds(filesystem: Option<&str>, size: u64) -> bool {
    size <= FAT_MAX_FILE || filesystem_holds_file(filesystem, size)
}

/// Prüft das Ziel: freier Platz, Dateisystem, was schon da ist.
pub fn check_target(plan: &Plan, target: &Path) -> TargetCheck {
    let filesystem = filesystem_name(target);
    let mut needed = 0;
    let mut present = 0;
    let mut too_large = Vec::new();
    for (i, item) in plan.items.iter().enumerate() {
        if !target_holds(filesystem.as_deref(), item.file.size) {
            too_large.push(i);
            continue;
        }
        let dest = target.join(&item.dest);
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
        filesystem,
        needed,
        present,
        too_large,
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
            match write_item(net, catalog, item, target, &mut tracker) {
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
                // (noch) die ganze Datei; für FAT zu große Dateien fängt
                // `check_target` vorher ab. Schreiben in Teile: Teil 2b.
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
    Ok(outcome)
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
    let present: Vec<&Item> = plan
        .items
        .iter()
        .filter(|i| std::fs::metadata(target.join(&i.dest)).is_ok_and(|m| m.len() == i.file.size))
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
/// ihn auch der Windows-Editor ordentlich zeigt).
pub fn readme_text(catalog: &Catalog, present: &[&Item], target: &Path) -> String {
    let mut s = String::new();
    s.push_str("Funkloch installieren – ohne Internet\n");
    s.push_str("=====================================\n\n");
    s.push_str(
        "Auf diesem Stick liegen Funkloch und Programme und Inhalte dafür.\n\
         Funkloch ist kostenlos, werbefrei und funktioniert ohne Internet.\n\n",
    );
    let launchers: Vec<&&Item> = present
        .iter()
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

/// Text von `dateien/UEBERSICHT.txt`: welche Datei was ist (nur zur Information).
pub fn overview_text(catalog: &Catalog, present: &[&Item]) -> String {
    let mut s = String::new();
    s.push_str("Funkloch – Dateien auf diesem Stick\r\n");
    s.push_str(
        "Nur zur Information. Funkloch liest diese Datei nicht: Es prüft jede Datei\r\n\
         über ihre SHA-256 aus dem signierten Katalog (catalog.json).\r\n\r\n",
    );
    for i in present {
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
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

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
