//! Installation von Modulen und Paketen (aus lokalen Ordnern oder per HTTPS).
//!
//! Ablauf – immer atomar:
//! 1. Datei(en) nach `downloads/` kopieren bzw. herunterladen und dabei SHA-256
//!    berechnen (in Blöcken, nie die ganze Datei im Arbeitsspeicher).
//!    Downloads landen erst in `downloads/dl-<sha>.part` und werden bei einem
//!    Abbruch später fortgesetzt (siehe [`crate::net`]).
//! 2. Größe und Prüfsumme vergleichen. Bei Abweichung: löschen, Fehler.
//! 3. Module: Archiv in einen Arbeitsordner in `downloads/` entpacken,
//!    `module.toml` prüfen.
//! 4. Fertigen Ordner per `rename` an den Zielort verschieben.
//! 5. Erst danach `state.json` (atomar) aktualisieren.
//!
//! Bricht etwas ab, bleibt höchstens Müll in `downloads/`, der beim nächsten
//! Versuch entfernt wird – aber nie ein halb installiertes Modul in `state.json`.

use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::catalog::{CatalogLocation, FileRef, ModuleEntry, PackEntry, Resolved};
use crate::error::{Error, Result, StickProblem};
use crate::manifest::{ModuleManifest, MANIFEST_FILE};
use crate::mirror::{Found, Mirror};
use crate::names::{compare_versions, validate_id, validate_version};
use crate::net::{part_path, Net};
use crate::paths::DataDir;
use crate::platform::{current_platform_label, executable_file_name, select_module_build};
use crate::state::{now_unix, InstalledModule, InstalledPack, State};

/// Blockgröße beim Kopieren und Prüfen.
const BUF_SIZE: usize = 256 * 1024;

/// Wie lange eine Zwischendatei zum Aufteilen für einen Stick nach ihrer letzten
/// Änderung liegen bleibt, bevor [`Installer::clean_downloads`] sie löscht.
pub const SPLIT_TEMP_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Wie lange ein angefangener Download (`dl-*.part`) nach seiner letzten
/// Änderung zum Fortsetzen liegen bleibt, bevor [`Installer::clean_downloads`]
/// ihn löscht.
pub const DOWNLOAD_PART_MAX_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// Rückmeldung über den Fortschritt und Möglichkeit zum Abbrechen.
pub trait Progress {
    /// `done` von `total` Bytes sind verarbeitet.
    fn update(&mut self, done: u64, total: u64) {
        let _ = (done, total);
    }
    /// Soll abgebrochen werden?
    fn is_cancelled(&self) -> bool {
        false
    }
    /// Beginn der Datei `index` (ab 0) von `count`, z. B. beim Schreiben eines
    /// Sticks. `label` ist der Dateiname.
    fn step(&mut self, index: usize, count: usize, label: &str) {
        let _ = (index, count, label);
    }
}

/// Fortschritt ohne Rückmeldung.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoProgress;
impl Progress for NoProgress {}

/// Zählt den Gesamtfortschritt über mehrere Dateien.
pub(crate) struct Tracker<'a> {
    pub(crate) sink: &'a mut dyn Progress,
    pub(crate) done: u64,
    pub(crate) total: u64,
}

/// Berechnet SHA-256 und Größe einer Datei (gestreamt).
pub fn hash_file(path: &Path) -> Result<(String, u64)> {
    let mut f = File::open(path).map_err(|e| Error::io(path, e))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; BUF_SIZE];
    let mut size = 0u64;
    loop {
        let n = f.read(&mut buf).map_err(|e| Error::io(path, e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        size += n as u64;
    }
    Ok((hex::encode(hasher.finalize()), size))
}

/// Kopiert `src` nach `dst` und prüft dabei Größe und SHA-256.
/// Bei jedem Fehler wird `dst` wieder gelöscht.
pub(crate) fn copy_verified(
    src: &Path,
    dst: &Path,
    expected: &FileRef,
    label: &str,
    tracker: &mut Tracker<'_>,
) -> Result<()> {
    let result = copy_verified_inner(src, dst, expected, label, tracker);
    if result.is_err() {
        let _ = std::fs::remove_file(dst);
    }
    result
}

fn copy_verified_inner(
    src: &Path,
    dst: &Path,
    expected: &FileRef,
    label: &str,
    tracker: &mut Tracker<'_>,
) -> Result<()> {
    let input = File::open(src).map_err(|e| Error::io(src, e))?;
    let len = input.metadata().map_err(|e| Error::io(src, e))?.len();
    if len != expected.size {
        return Err(Error::SizeMismatch {
            file: label.to_string(),
            expected: expected.size,
            actual: len,
        });
    }
    let mut input = BufReader::with_capacity(BUF_SIZE, input);
    let mut out = File::create(dst).map_err(|e| Error::io(dst, e))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; BUF_SIZE];
    let mut copied = 0u64;
    loop {
        if tracker.sink.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let n = input.read(&mut buf).map_err(|e| Error::io(src, e))?;
        if n == 0 {
            break;
        }
        copied += n as u64;
        if copied > expected.size {
            return Err(Error::SizeMismatch {
                file: label.to_string(),
                expected: expected.size,
                actual: copied,
            });
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| Error::io(dst, e))?;
        tracker.done += n as u64;
        tracker.sink.update(tracker.done, tracker.total);
    }
    if copied != expected.size {
        return Err(Error::SizeMismatch {
            file: label.to_string(),
            expected: expected.size,
            actual: copied,
        });
    }
    out.sync_all().map_err(|e| Error::io(dst, e))?;
    let actual = hex::encode(hasher.finalize());
    if !actual.eq_ignore_ascii_case(expected.sha256.trim()) {
        return Err(Error::HashMismatch {
            file: label.to_string(),
        });
    }
    Ok(())
}

/// Entfernt Arbeitsdateien/-ordner beim Verlassen des Gültigkeitsbereichs.
struct Cleanup(Vec<PathBuf>);

impl Drop for Cleanup {
    fn drop(&mut self) {
        for p in &self.0 {
            remove_path(p);
        }
    }
}

pub(crate) fn remove_path(p: &Path) {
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

/// Fortschritt einer einzelnen Datei in den Gesamtfortschritt umrechnen.
pub(crate) struct Offset<'a, 'b> {
    pub(crate) tracker: &'a mut Tracker<'b>,
    pub(crate) base: u64,
}

impl Progress for Offset<'_, '_> {
    fn update(&mut self, done: u64, _total: u64) {
        self.tracker.done = self.base + done;
        self.tracker
            .sink
            .update(self.tracker.done, self.tracker.total);
    }
    fn is_cancelled(&self) -> bool {
        self.tracker.sink.is_cancelled()
    }
}

/// Woher eine Datei aus dem Katalog kommt.
#[derive(Debug)]
pub(crate) struct Located {
    /// Lokale Datei (Spiegel oder relative Adresse) oder Adresse im Netz.
    /// Bei `parts` ist es der Pfad der ganzen Datei im Spiegel
    /// (`dateien/<sha256>`), die nur in Teilen daliegt.
    pub(crate) source: Resolved,
    /// Die Datei liegt im Spiegel als vollständiger Satz Teile und wird beim
    /// Kopieren zusammengesetzt ([`copy_local`]).
    pub(crate) parts: bool,
    /// Die Quelle hat einen Spiegel (Stick), in dem die Datei aber fehlt.
    pub(crate) missing_on_stick: bool,
    /// Warum Teile im Spiegel nicht reichen (fehlender, überzähliger oder zu
    /// kurzer Teil). Gemeldet nur, wenn auch das Netz nicht hilft.
    pub(crate) stick_problem: Option<Error>,
}

/// Sucht eine Datei: bei lokalen Quellen mit Spiegel zuerst dort (über die
/// SHA-256 aus dem signierten Katalog; ganz oder in Teilen), sonst über ihre
/// Adresse. Ein unvollständiger Satz Teile zählt wie eine fehlende Datei.
pub(crate) fn locate(location: &CatalogLocation, file: &FileRef) -> Result<Located> {
    let mirror = Mirror::for_location(location);
    let mut stick_problem = None;
    match mirror.as_ref().map(|m| m.find(file)) {
        Some(Found::Whole(p)) => {
            return Ok(Located {
                source: Resolved::Local(p),
                parts: false,
                missing_on_stick: false,
                stick_problem: None,
            })
        }
        Some(Found::Parts(p)) => {
            return Ok(Located {
                source: Resolved::Local(p),
                parts: true,
                missing_on_stick: false,
                stick_problem: None,
            })
        }
        Some(Found::Missing(problem)) => stick_problem = problem,
        None => {}
    }
    Ok(Located {
        source: location.resolve(&file.url)?,
        parts: false,
        missing_on_stick: mirror.is_some(),
        stick_problem,
    })
}

/// Kopiert eine lokal gefundene Datei geprüft nach `dst` – oder setzt sie aus
/// ihren Teilen zusammen ([`crate::split::assemble`]), mit derselben Prüfung
/// (Größe, SHA-256), demselben Fortschritt und Abbrechen und denselben
/// Aufräumregeln (`dst` wird bei Fehler oder Abbruch gelöscht).
pub(crate) fn copy_local(
    located: &Located,
    src: &Path,
    dst: &Path,
    expected: &FileRef,
    label: &str,
    tracker: &mut Tracker<'_>,
) -> Result<()> {
    if !located.parts {
        return copy_verified(src, dst, expected, label, tracker);
    }
    let base = tracker.done;
    let mut offset = Offset { tracker, base };
    crate::split::assemble(src, dst, expected, label, &mut offset)?;
    tracker.done = base + expected.size;
    Ok(())
}

/// Holt eine Datei aus dem Katalog nach `dst` – kopiert (lokal) oder lädt sie
/// herunter (HTTPS, mit Fortsetzen) – und prüft Größe und SHA-256.
fn fetch_verified(
    net: &Net,
    downloads: &Path,
    located: &Located,
    dst: &Path,
    expected: &FileRef,
    label: &str,
    tracker: &mut Tracker<'_>,
) -> Result<()> {
    match &located.source {
        Resolved::Local(src) => copy_local(located, src, dst, expected, label, tracker),
        Resolved::Remote(url) => {
            let part = part_path(downloads, expected);
            let base = tracker.done;
            let mut offset = Offset { tracker, base };
            net.download(url, expected, label, &part, &mut offset)
                .map_err(|e| not_on_stick(e, located, label))?;
            tracker.done = base + expected.size;
            std::fs::rename(&part, dst).map_err(|e| Error::io(dst, e))
        }
    }
}

/// Fehlt eine Datei auf dem Stick und gibt es kein Netz, sagt die Meldung das
/// deutlich („Diese Datei ist nicht auf dem Stick“) statt nur „offline“.
/// Liegen dort unvollständige Teile, wird stattdessen deren Fehler gemeldet
/// (welcher Teil fehlt oder die falsche Größe hat).
pub(crate) fn not_on_stick(e: Error, located: &Located, label: &str) -> Error {
    match e {
        Error::Offline { detail, .. } if located.missing_on_stick => match &located.stick_problem {
            Some(Error::SizeMismatch {
                file,
                expected,
                actual,
            }) => Error::SizeMismatch {
                file: file.clone(),
                expected: *expected,
                actual: *actual,
            },
            Some(Error::NotOnStick {
                file,
                detail,
                problem,
            }) => Error::NotOnStick {
                file: file.clone(),
                detail: detail.clone(),
                problem: problem.clone(),
            },
            Some(other) => Error::NotOnStick {
                file: label.to_string(),
                detail: other.to_string(),
                problem: StickProblem::Unknown,
            },
            None => Error::NotOnStick {
                file: label.to_string(),
                detail,
                problem: StickProblem::Unknown,
            },
        },
        other => other,
    }
}

/// Lädt eine einzelne Datei aus dem Katalog (lokal oder per HTTPS) geprüft
/// nach `dst`. Für die Selbstaktualisierung des Launchers.
pub(crate) fn fetch_file(
    installer: &Installer,
    location: &CatalogLocation,
    file: &FileRef,
    dst: &Path,
    progress: &mut dyn Progress,
) -> Result<()> {
    let source = locate(location, file)?;
    let label = file.file_name().unwrap_or_else(|_| file.url.clone());
    let mut tracker = Tracker {
        sink: progress,
        done: 0,
        total: file.size,
    };
    tracker.sink.update(0, file.size);
    fetch_verified(
        &installer.net,
        &installer.data.downloads_dir(),
        &source,
        dst,
        file,
        &label,
        &mut tracker,
    )
}

/// Ersetzt `target` atomar durch `new_dir`. Ein vorhandener Zielordner wird
/// erst nach `backup` verschoben und bei Erfolg gelöscht, bei Misserfolg
/// zurückgeholt.
fn replace_dir(new_dir: &Path, target: &Path, backup: &Path) -> Result<()> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    remove_path(backup);
    let had_old = target.exists();
    if had_old {
        std::fs::rename(target, backup).map_err(|e| Error::io(target, e))?;
    }
    match std::fs::rename(new_dir, target) {
        Ok(()) => {
            remove_path(backup);
            Ok(())
        }
        Err(e) => {
            if had_old {
                let _ = std::fs::rename(backup, target);
            }
            Err(Error::io(target, e))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArchiveKind {
    TarGz,
    Zip,
}

fn archive_kind(url: &str) -> Result<ArchiveKind> {
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if path.ends_with(".tar.gz") || path.ends_with(".tgz") {
        Ok(ArchiveKind::TarGz)
    } else if path.ends_with(".zip") {
        Ok(ArchiveKind::Zip)
    } else {
        Err(Error::ArchiveUnsupported {
            file: url.to_string(),
        })
    }
}

fn archive_err(detail: impl std::fmt::Display) -> Error {
    Error::ArchiveInvalid {
        detail: detail.to_string(),
    }
}

/// Entpackt ein Archiv (Art an der Endung von `url` erkannt).
pub(crate) fn extract_archive(url: &str, archive: &Path, dest: &Path) -> Result<()> {
    match archive_kind(url)? {
        ArchiveKind::TarGz => extract_tar_gz(archive, dest),
        ArchiveKind::Zip => extract_zip(archive, dest),
    }
}

/// Entpackt ein tar.gz. Nur normale Dateien und Ordner sind erlaubt
/// (keine Links), und nichts darf außerhalb von `dest` landen.
fn extract_tar_gz(archive: &Path, dest: &Path) -> Result<()> {
    let f = File::open(archive).map_err(|e| Error::io(archive, e))?;
    let gz = flate2::read::GzDecoder::new(BufReader::with_capacity(BUF_SIZE, f));
    let mut ar = tar::Archive::new(gz);
    for entry in ar.entries().map_err(archive_err)? {
        let mut entry = entry.map_err(archive_err)?;
        use tar::EntryType as T;
        match entry.header().entry_type() {
            T::Regular | T::Continuous | T::Directory => {}
            T::XGlobalHeader | T::XHeader => continue,
            other => return Err(archive_err(format!("unsupported entry type {other:?}"))),
        }
        let unpacked = entry.unpack_in(dest).map_err(archive_err)?;
        if !unpacked {
            return Err(archive_err("entry outside of target directory"));
        }
    }
    Ok(())
}

/// Entpackt ein ZIP. Keine Links, nichts außerhalb von `dest`.
fn extract_zip(archive: &Path, dest: &Path) -> Result<()> {
    let f = File::open(archive).map_err(|e| Error::io(archive, e))?;
    let mut zip =
        zip::ZipArchive::new(BufReader::with_capacity(BUF_SIZE, f)).map_err(archive_err)?;
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(archive_err)?;
        if file.is_symlink() {
            return Err(archive_err("symbolic links are not allowed"));
        }
        let rel = file
            .enclosed_name()
            .ok_or_else(|| archive_err("entry outside of target directory"))?;
        let out_path = dest.join(rel);
        if file.is_dir() {
            std::fs::create_dir_all(&out_path).map_err(|e| Error::io(&out_path, e))?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        let mut out = File::create(&out_path).map_err(|e| Error::io(&out_path, e))?;
        std::io::copy(&mut file, &mut out).map_err(archive_err)?;
        #[cfg(unix)]
        if let Some(mode) = file.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let perms = std::fs::Permissions::from_mode(mode & 0o777);
            std::fs::set_permissions(&out_path, perms).map_err(|e| Error::io(&out_path, e))?;
        }
    }
    Ok(())
}

/// Findet den Ordner mit `module.toml`: direkt im Archiv oder in genau
/// einem Unterordner.
fn manifest_root(dir: &Path) -> Result<PathBuf> {
    if dir.join(MANIFEST_FILE).is_file() {
        return Ok(dir.to_path_buf());
    }
    let entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| Error::io(dir, e))?
        .flatten()
        .collect();
    if let [only] = entries.as_slice() {
        let p = only.path();
        if p.is_dir() && p.join(MANIFEST_FILE).is_file() {
            return Ok(p);
        }
    }
    Err(Error::ManifestMissing)
}

/// Prüft ein Modul-Archiv (für Katalog-Pflegende, `funkloch-pack module`):
/// entpackt es in einen temporären Ordner, liest `module.toml` und prüft,
/// dass das Programm darin liegt. `windows` = Programm mit `.exe` erwartet.
pub fn inspect_module_archive(archive: &Path, windows: bool) -> Result<ModuleManifest> {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let work = std::env::temp_dir().join(format!("funkloch-inspect-{}-{n}", std::process::id()));
    let _cleanup = Cleanup(vec![work.clone()]);
    remove_path(&work);
    std::fs::create_dir_all(&work).map_err(|e| Error::io(&work, e))?;
    let name = archive
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    extract_archive(&name, archive, &work)?;
    let root = manifest_root(&work)?;
    let manifest = ModuleManifest::load(&root)?;
    let exe = if windows && !manifest.executable.to_ascii_lowercase().ends_with(".exe") {
        format!("{}.exe", manifest.executable)
    } else {
        manifest.executable.clone()
    };
    if !root.join(&exe).is_file() {
        return Err(Error::ExecutableMissing { name: exe });
    }
    Ok(manifest)
}

/// Stellt sicher, dass das Modulprogramm ausführbar ist.
fn ensure_executable(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = std::fs::metadata(path).map_err(|e| Error::io(path, e))?;
        let mode = meta.permissions().mode();
        if mode & 0o111 != 0o111 {
            let perms = std::fs::Permissions::from_mode((mode & 0o777) | 0o755);
            std::fs::set_permissions(path, perms).map_err(|e| Error::io(path, e))?;
        }
    }
    #[cfg(target_os = "macos")]
    remove_quarantine(path);
    #[cfg(windows)]
    {
        // Unter Windows entscheidet die Endung `.exe`, nicht ein Dateirecht.
        let _ = path;
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
    }
    Ok(())
}

/// macOS: Das Attribut `com.apple.quarantine` entfernen, falls vorhanden.
///
/// Der Launcher lädt selbst (nicht über einen Browser) und setzt es nicht;
/// es kann aber z. B. bei Modulen von einem USB-Stick anhaften, die vorher
/// mit einem Browser geladen wurden. Dann würde Gatekeeper den Start des
/// (nur ad hoc signierten) Moduls verweigern. Fehler sind unkritisch.
#[cfg(target_os = "macos")]
fn remove_quarantine(path: &Path) {
    use std::ffi::{c_char, c_int, CString};
    use std::os::unix::ffi::OsStrExt;
    extern "C" {
        fn removexattr(path: *const c_char, name: *const c_char, options: c_int) -> c_int;
    }
    let (Ok(p), Ok(name)) = (
        CString::new(path.as_os_str().as_bytes()),
        CString::new("com.apple.quarantine"),
    ) else {
        return;
    };
    // SAFETY: beide Zeichenketten sind nullterminiert und leben während des Aufrufs.
    unsafe {
        removexattr(p.as_ptr(), name.as_ptr(), 0);
    }
}

/// Führt Installationen in einem Datenverzeichnis durch.
#[derive(Debug, Clone)]
pub struct Installer {
    data: DataDir,
    launcher_version: String,
    net: Net,
}

impl Installer {
    /// Neuer Installer. `launcher_version` wird mit `min_launcher` verglichen.
    pub fn new(data: DataDir, launcher_version: impl Into<String>) -> Self {
        Self {
            data,
            launcher_version: launcher_version.into(),
            net: Net::default(),
        }
    }

    /// Anderen Netz-Client verwenden (z. B. für Tests gegen `127.0.0.1`).
    pub fn with_net(mut self, net: Net) -> Self {
        self.net = net;
        self
    }

    /// Der Netz-Client.
    pub fn net(&self) -> &Net {
        &self.net
    }

    /// Das Datenverzeichnis.
    pub fn data(&self) -> &DataDir {
        &self.data
    }

    /// Räumt Reste abgebrochener Installationen in `downloads/` auf.
    ///
    /// Nur aufrufen, wenn gerade keine Installation läuft. Angefangene
    /// Downloads (`dl-*.part`) bleiben für das Fortsetzen
    /// [`DOWNLOAD_PART_MAX_AGE`] seit der letzten Änderung erhalten und werden
    /// danach gelöscht. Zwischendateien zum Aufteilen für einen Stick
    /// (`stick-*.part`) bleiben [`SPLIT_TEMP_MAX_AGE`] liegen (ein baldiger neuer
    /// Versuch lädt nicht neu). Ist das Alter einer Datei nicht lesbar, bleibt sie.
    pub fn clean_downloads(&self) {
        self.clean_downloads_older_than(DOWNLOAD_PART_MAX_AGE, SPLIT_TEMP_MAX_AGE);
    }

    /// Wie [`Installer::clean_downloads`] mit frei wählbaren Fristen für
    /// angefangene Downloads und Zwischendateien zum Aufteilen.
    pub fn clean_downloads_older_than(&self, download_max_age: Duration, split_max_age: Duration) {
        if let Ok(rd) = std::fs::read_dir(self.data.downloads_dir()) {
            for entry in rd.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                let max_age = if name.starts_with("dl-") && name.ends_with(".part") {
                    Some(download_max_age)
                } else if name.starts_with(crate::net::SPLIT_TEMP_PREFIX) && name.ends_with(".part")
                {
                    Some(split_max_age)
                } else {
                    None
                };
                if let Some(max_age) = max_age {
                    let age = entry
                        .metadata()
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok());
                    // Alter unbekannt (oder Zeitstempel in der Zukunft): behalten.
                    if age.is_none_or(|a| a < max_age) {
                        continue;
                    }
                }
                remove_path(&entry.path());
            }
        }
    }

    /// Gesamtgröße der liegengebliebenen Zwischendateien zum Aufteilen für einen
    /// Stick (`stick-*.part`) in Bytes; 0, wenn keine da ist.
    pub fn split_temp_size(&self) -> u64 {
        self.part_size(|n| n.starts_with(crate::net::SPLIT_TEMP_PREFIX))
    }

    /// Gesamtgröße der angefangenen Downloads (`dl-*.part`) in Bytes; 0, wenn
    /// keine da ist.
    pub fn download_part_size(&self) -> u64 {
        self.part_size(|n| n.starts_with("dl-"))
    }

    fn part_size(&self, wanted: impl Fn(&str) -> bool) -> u64 {
        let Ok(rd) = std::fs::read_dir(self.data.downloads_dir()) else {
            return 0;
        };
        rd.flatten()
            .filter(|e| {
                let name = e.file_name();
                let name = name.to_string_lossy();
                wanted(&name) && name.ends_with(".part")
            })
            .filter_map(|e| e.metadata().ok())
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .sum()
    }

    /// Prüft, ob das Modul auf dieser Plattform und mit diesem Launcher installiert werden kann.
    pub fn check_module(&self, entry: &ModuleEntry) -> Result<()> {
        if let Some(min) = &entry.min_launcher {
            if compare_versions(&self.launcher_version, min).is_lt() {
                return Err(Error::LauncherTooOld {
                    module: entry.id.clone(),
                    required: min.clone(),
                });
            }
        }
        if select_module_build(&entry.builds, None).is_none() {
            return Err(Error::NoBuildForPlatform {
                module: entry.id.clone(),
                platform: current_platform_label().to_string(),
            });
        }
        Ok(())
    }

    /// Größe des Downloads für ein Modul auf dieser Plattform (ohne Rücksicht
    /// auf eine installierte Variante, daher nur zur Anzeige).
    pub fn module_download_size(entry: &ModuleEntry) -> Option<u64> {
        select_module_build(&entry.builds, None).map(|(_, f)| f.size)
    }

    /// Installiert (oder aktualisiert) ein Modul.
    pub fn install_module(
        &self,
        location: &CatalogLocation,
        entry: &ModuleEntry,
        progress: &mut dyn Progress,
    ) -> Result<InstalledModule> {
        validate_id(&entry.id)?;
        validate_version(&entry.version)?;
        self.check_module(entry)?;
        let state = State::load(&self.data)?;
        let installed = state.modules.get(&entry.id);
        // Eine installierte Vulkan-Variante bleibt beim Update erhalten
        // (siehe `platform::choose_build`).
        let (platform, file) =
            select_module_build(&entry.builds, installed.map(|m| m.platform.as_str())).ok_or_else(
                || Error::NoBuildForPlatform {
                    module: entry.id.clone(),
                    platform: current_platform_label().to_string(),
                },
            )?;
        let kind = archive_kind(&file.url)?;
        // Kein Zurückstufen: Ein älterer (z. B. vom Stick stammender) Katalog
        // darf ein installiertes Programm nicht durch eine ältere Version ersetzen.
        if let Some(installed) = installed {
            if compare_versions(&entry.version, &installed.version).is_lt() {
                return Err(Error::NotNewer {
                    current: installed.version.clone(),
                    offered: entry.version.clone(),
                });
            }
        }
        let src = locate(location, file)?;

        let downloads = self.data.downloads_dir();
        let job = format!("module-{}-{}", entry.id, entry.version);
        let archive = downloads.join(format!("{job}.part"));
        let staging = downloads.join(format!("{job}.staging"));
        let backup = downloads.join(format!("{job}.old"));
        let _cleanup = Cleanup(vec![archive.clone(), staging.clone(), backup.clone()]);
        remove_path(&archive);
        remove_path(&staging);

        let mut tracker = Tracker {
            sink: progress,
            done: 0,
            total: file.size,
        };
        tracker.sink.update(0, file.size);
        let label = file.file_name().unwrap_or_else(|_| file.url.clone());
        fetch_verified(
            &self.net,
            &downloads,
            &src,
            &archive,
            file,
            &label,
            &mut tracker,
        )?;

        std::fs::create_dir_all(&staging).map_err(|e| Error::io(&staging, e))?;
        match kind {
            ArchiveKind::TarGz => extract_tar_gz(&archive, &staging)?,
            ArchiveKind::Zip => extract_zip(&archive, &staging)?,
        }
        remove_path(&archive);

        let root = manifest_root(&staging)?;
        let manifest = ModuleManifest::load(&root)?;
        if manifest.id != entry.id {
            return Err(Error::ManifestMismatch {
                field: "id".into(),
                expected: entry.id.clone(),
                found: manifest.id,
            });
        }
        if manifest.version != entry.version {
            return Err(Error::ManifestMismatch {
                field: "version".into(),
                expected: entry.version.clone(),
                found: manifest.version,
            });
        }
        let exe_name = executable_file_name(&manifest.executable);
        let exe_path = root.join(&exe_name);
        if !exe_path.is_file() {
            return Err(Error::ExecutableMissing { name: exe_name });
        }
        ensure_executable(&exe_path)?;

        if tracker.sink.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let target = self.data.module_dir(&entry.id, &entry.version)?;
        replace_dir(&root, &target, &backup)?;

        let installed = InstalledModule {
            id: entry.id.clone(),
            version: entry.version.clone(),
            name: entry.name.clone(),
            platform: platform.to_string(),
            executable: manifest.executable,
            accepts_packs: manifest.accepts_packs,
            needs_packs: manifest.needs_packs,
            data_dir: manifest.data_dir,
            installed_at: now_unix(),
        };
        let mut previous = None;
        State::update(&self.data, |s| {
            previous = s.modules.insert(installed.id.clone(), installed.clone());
        })?;
        if let Some(prev) = previous.filter(|p| p.version != installed.version) {
            if let Ok(old) = self.data.module_dir(&prev.id, &prev.version) {
                remove_path(&old);
            }
        }
        Ok(installed)
    }

    /// Installiert (oder aktualisiert) ein Inhaltspaket.
    pub fn install_pack(
        &self,
        location: &CatalogLocation,
        entry: &PackEntry,
        progress: &mut dyn Progress,
    ) -> Result<InstalledPack> {
        validate_id(&entry.id)?;
        validate_version(&entry.version)?;
        // Erst alle Quellen auflösen, damit Fehler früh auffallen.
        let mut sources = Vec::with_capacity(entry.files.len());
        for f in &entry.files {
            sources.push((f, f.file_name()?, locate(location, f)?));
        }

        let downloads = self.data.downloads_dir();
        let job = format!("pack-{}-{}", entry.id, entry.version);
        let staging = downloads.join(format!("{job}.staging"));
        let backup = downloads.join(format!("{job}.old"));
        let _cleanup = Cleanup(vec![staging.clone(), backup.clone()]);
        remove_path(&staging);
        std::fs::create_dir_all(&staging).map_err(|e| Error::io(&staging, e))?;

        let mut tracker = Tracker {
            sink: progress,
            done: 0,
            total: entry.total_size(),
        };
        tracker.sink.update(0, tracker.total);
        let mut names = Vec::with_capacity(sources.len());
        for (file, name, src) in &sources {
            fetch_verified(
                &self.net,
                &downloads,
                src,
                &staging.join(name),
                file,
                name,
                &mut tracker,
            )?;
            names.push(name.clone());
        }
        if tracker.sink.is_cancelled() {
            return Err(Error::Cancelled);
        }

        let target = self.data.pack_dir(&entry.id, &entry.version)?;
        replace_dir(&staging, &target, &backup)?;

        let installed = InstalledPack {
            id: entry.id.clone(),
            version: entry.version.clone(),
            module: entry.module.clone(),
            name: entry.name.clone(),
            files: names,
            language: entry.language.clone(),
            license: entry.license.clone(),
            source: entry.source.clone(),
            attribution: entry.attribution.clone(),
            installed_at: now_unix(),
        };
        let mut previous = None;
        State::update(&self.data, |s| {
            previous = s.packs.insert(installed.id.clone(), installed.clone());
        })?;
        if let Some(prev) = previous.filter(|p| p.version != installed.version) {
            if let Ok(old) = self.data.pack_dir(&prev.id, &prev.version) {
                remove_path(&old);
            }
        }
        Ok(installed)
    }

    /// Entfernt ein Modul (alle Versionen). Erst aus `state.json`, dann die Dateien.
    pub fn uninstall_module(&self, id: &str) -> Result<()> {
        validate_id(id)?;
        let mut found = false;
        State::update(&self.data, |s| found = s.modules.remove(id).is_some())?;
        if !found {
            return Err(Error::NotInstalled { id: id.to_string() });
        }
        remove_path(&self.data.modules_dir().join(id));
        Ok(())
    }

    /// Entfernt ein Paket (alle Versionen). Erst aus `state.json`, dann die Dateien.
    pub fn uninstall_pack(&self, id: &str) -> Result<()> {
        validate_id(id)?;
        let mut found = false;
        State::update(&self.data, |s| found = s.packs.remove(id).is_some())?;
        if !found {
            return Err(Error::NotInstalled { id: id.to_string() });
        }
        remove_path(&self.data.packs_dir().join(id));
        Ok(())
    }

    /// Ordner eines installierten Moduls.
    pub fn module_path(&self, m: &InstalledModule) -> Result<PathBuf> {
        self.data.module_dir(&m.id, &m.version)
    }

    /// Ordner eines installierten Pakets.
    pub fn pack_path(&self, p: &InstalledPack) -> Result<PathBuf> {
        self.data.pack_dir(&p.id, &p.version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_kinds() {
        assert_eq!(archive_kind("a/b.tar.gz").unwrap(), ArchiveKind::TarGz);
        assert_eq!(archive_kind("a/b.TGZ?x").unwrap(), ArchiveKind::TarGz);
        assert_eq!(archive_kind("b.zip").unwrap(), ArchiveKind::Zip);
        assert!(archive_kind("b.rar").is_err());
    }

    #[test]
    fn hash_known_value() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("abc");
        std::fs::write(&p, b"abc").unwrap();
        let (h, s) = hash_file(&p).unwrap();
        assert_eq!(
            h,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(s, 3);
    }

    #[test]
    fn replace_dir_swaps_existing() {
        let tmp = tempfile::tempdir().unwrap();
        let new_dir = tmp.path().join("new");
        let target = tmp.path().join("t/target");
        let backup = tmp.path().join("bak");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("alt"), b"1").unwrap();
        std::fs::create_dir_all(&new_dir).unwrap();
        std::fs::write(new_dir.join("neu"), b"2").unwrap();
        replace_dir(&new_dir, &target, &backup).unwrap();
        assert!(target.join("neu").exists());
        assert!(!target.join("alt").exists());
        assert!(!backup.exists());
        assert!(!new_dir.exists());
    }

    #[test]
    fn clean_downloads_ages_out_downloads_and_split_temp() {
        let tmp = tempfile::tempdir().unwrap();
        let inst = Installer::new(DataDir::open(tmp.path()).unwrap(), "0.0.0");
        let dir = inst.data().downloads_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let old = dir.join("stick-old.part");
        let fresh = dir.join("stick-fresh.part");
        let dl = dir.join("dl-x.part");
        let dl_old = dir.join("dl-alt.part");
        let dl_mid = dir.join("dl-mitte.part");
        let junk = dir.join("rest.tmp");
        for (p, n) in [
            (&old, 5),
            (&fresh, 3),
            (&dl, 1),
            (&dl_old, 10),
            (&dl_mid, 20),
            (&junk, 1),
        ] {
            std::fs::write(p, vec![0u8; n]).unwrap();
        }
        let ago = |days: u64| std::time::SystemTime::now() - Duration::from_secs(days * 24 * 3600);
        for (p, days) in [(&old, 8), (&dl_old, 31), (&dl_mid, 29)] {
            std::fs::File::options()
                .write(true)
                .open(p)
                .unwrap()
                .set_modified(ago(days))
                .unwrap();
        }
        assert_eq!(inst.split_temp_size(), 8);
        assert_eq!(inst.download_part_size(), 31);
        inst.clean_downloads();
        assert!(!old.exists(), "alte Zwischendatei bleibt nicht liegen");
        assert!(
            fresh.exists(),
            "junge Zwischendatei bleibt für den nächsten Versuch"
        );
        assert!(dl.exists(), "frischer Download bleibt");
        assert!(dl_mid.exists(), "Download von vor 29 Tagen bleibt");
        assert!(!dl_old.exists(), "Download von vor 31 Tagen geht");
        assert!(!junk.exists());
        assert_eq!(inst.split_temp_size(), 3);
        assert_eq!(inst.download_part_size(), 21);
        // Nur die Zwischendateien mit Frist 0: Downloads bleiben.
        inst.clean_downloads_older_than(DOWNLOAD_PART_MAX_AGE, Duration::ZERO);
        assert!(!fresh.exists());
        assert!(dl.exists() && dl_mid.exists());
        assert_eq!(inst.split_temp_size(), 0);
        // Mit Frist 0 auch für Downloads.
        inst.clean_downloads_older_than(Duration::ZERO, Duration::ZERO);
        assert!(!dl.exists() && !dl_mid.exists());
    }
}
