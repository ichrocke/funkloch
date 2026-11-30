//! Selbstaktualisierung des Launchers (FUNKLOCH.md §11).
//!
//! Der Launcher steht wie ein Modul mit Archiven je Plattform im signierten
//! Katalog (Feld `launcher`). Es gelten dieselben Prüfungen: Ed25519-Signatur
//! des Katalogs, SHA-256 und Größe des Archivs.
//!
//! Ablauf von [`apply`]:
//! 1. Nur wenn die angebotene Version **neuer** ist (nie ein Downgrade).
//! 2. Prüfen, ob der Programmordner beschreibbar ist (sonst klare Meldung).
//! 3. Archiv nach `downloads/` laden (mit Fortsetzen) und prüfen.
//! 4. In `downloads/` entpacken, das neue Programm zur Probe mit `--version`
//!    starten.
//! 5. Erst dann austauschen:
//!    - **Einzelnes Programm** (Linux, Windows, Entwicklung): neue Datei neben
//!      die alte kopieren und per `rename` ersetzen (Unix: atomar). Unter
//!      Windows lässt sich ein laufendes `.exe` nicht überschreiben, aber
//!      umbenennen: alt → `funkloch.exe.old`, neu → `funkloch.exe`; die alte
//!      Datei wird beim nächsten Start gelöscht.
//!    - **macOS-Bündel** (`Funkloch.app`): das ganze Bündel wird getauscht
//!      (`renamex_np` mit `RENAME_SWAP`, also atomar), damit die Signatur des
//!      Bündels gültig bleibt.
//!
//! Schlägt irgendetwas fehl, bleibt die alte Version unverändert.
//!
//! **macOS-Quarantäne:** Dateien, die Funkloch selbst schreibt, bekommen
//! normalerweise kein `com.apple.quarantine`-Attribut (das setzen nur Browser
//! und Programme, die es ausdrücklich verlangen). Zur Sicherheit wird es nach
//! dem Kopieren trotzdem entfernt – die Datei ist zu diesem Zeitpunkt bereits
//! über Signatur und SHA-256 geprüft. Weil per `rename` getauscht wird (neue
//! Datei, neuer Inode), kommt auch der Signatur-Cache des Systems nicht
//! durcheinander, der beim Überschreiben einer laufenden, signierten Datei
//! sonst zum Absturz führt.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::catalog::{CatalogLocation, FileRef, VerifiedCatalog};
use crate::error::{Error, Result};
use crate::install::{extract_archive, fetch_file, remove_path, Installer, Progress};
use crate::names::{compare_versions, validate_version};
use crate::platform::{executable_file_name, select_build};

/// Programmname des Launchers (ohne `.exe`).
pub const LAUNCHER_EXE: &str = "funkloch";

/// Zeitlimit für den Probestart des neuen Programms.
const SMOKE_TEST_TIMEOUT: Duration = Duration::from_secs(20);

/// Ist `offered` echt neuer als `current`? (Kein Downgrade, kein Neu-Installieren.)
pub fn is_newer(offered: &str, current: &str) -> bool {
    compare_versions(offered, current).is_gt()
}

/// Eine verfügbare neue Version des Launchers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateOffer {
    /// Neue Version.
    pub version: String,
    /// Plattform-Kennung des gewählten Archivs.
    pub platform: String,
    /// Das Archiv.
    pub file: FileRef,
    /// Katalog, aus dem das Angebot stammt (für relative Adressen).
    pub location: CatalogLocation,
}

/// Sucht in geprüften Katalogen die neueste Launcher-Version, die neuer als
/// `current` ist und ein Archiv für diese Plattform hat.
pub fn find_update<'a>(
    current: &str,
    catalogs: impl IntoIterator<Item = &'a VerifiedCatalog>,
) -> Option<UpdateOffer> {
    let mut best: Option<UpdateOffer> = None;
    for vc in catalogs {
        let Some(l) = &vc.catalog.launcher else {
            continue;
        };
        if !is_newer(&l.version, current) {
            continue;
        }
        let Some((platform, file)) = select_build(&l.builds) else {
            continue;
        };
        if best
            .as_ref()
            .is_some_and(|b| !is_newer(&l.version, &b.version))
        {
            continue;
        }
        best = Some(UpdateOffer {
            version: l.version.clone(),
            platform: platform.to_string(),
            file: file.clone(),
            location: vc.location.clone(),
        });
    }
    best
}

/// Was ersetzt wird.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Ein einzelnes Programm (Linux, Windows, Entwicklung).
    Binary(PathBuf),
    /// Ein macOS-Bündel (`…/Funkloch.app`); `exe` ist der Programmname in
    /// `Contents/MacOS/`.
    MacBundle {
        /// Pfad des Bündels.
        bundle: PathBuf,
        /// Programmname in `Contents/MacOS/`.
        exe: String,
    },
}

impl Target {
    /// Erkennt, ob ein Programm in einem macOS-Bündel liegt
    /// (`X.app/Contents/MacOS/<exe>`).
    pub fn detect(exe: &Path) -> Target {
        let macos = exe.parent();
        let contents = macos.and_then(Path::parent);
        let bundle = contents.and_then(Path::parent);
        if let (Some(m), Some(c), Some(b), Some(name)) = (macos, contents, bundle, exe.file_name())
        {
            let is_app = b.extension().is_some_and(|e| e.eq_ignore_ascii_case("app"));
            if is_app
                && m.file_name() == Some("MacOS".as_ref())
                && c.file_name() == Some("Contents".as_ref())
            {
                return Target::MacBundle {
                    bundle: b.to_path_buf(),
                    exe: name.to_string_lossy().into_owned(),
                };
            }
        }
        Target::Binary(exe.to_path_buf())
    }

    /// Das laufende Programm (Symlinks aufgelöst).
    pub fn current() -> Result<Target> {
        let exe = std::env::current_exe().map_err(|e| Error::io("current_exe", e))?;
        let exe = std::fs::canonicalize(&exe).map_err(|e| Error::io(&exe, e))?;
        Ok(Target::detect(&exe))
    }

    /// Pfad des Programms, das nach dem Austausch gestartet wird.
    pub fn program(&self) -> PathBuf {
        match self {
            Target::Binary(p) => p.clone(),
            Target::MacBundle { bundle, exe } => bundle.join("Contents").join("MacOS").join(exe),
        }
    }

    /// Der Ordner, in dem getauscht wird.
    fn parent_dir(&self) -> Result<&Path> {
        let p = match self {
            Target::Binary(p) => p,
            Target::MacBundle { bundle, .. } => bundle,
        };
        p.parent().ok_or_else(|| Error::ProgramDirNotWritable {
            path: p.to_path_buf(),
        })
    }
}

/// Einstellungen für [`apply`].
#[derive(Debug, Clone, Copy)]
pub struct ApplyOptions {
    /// Das neue Programm vor dem Austausch zur Probe mit `--version` starten.
    pub smoke_test: bool,
}

impl Default for ApplyOptions {
    fn default() -> Self {
        Self { smoke_test: true }
    }
}

/// Lädt die neue Version, prüft sie und tauscht das laufende Programm aus.
/// Danach muss der Aufrufer das Programm neu starten ([`Target::program`]).
pub fn apply(
    installer: &Installer,
    offer: &UpdateOffer,
    current_version: &str,
    target: &Target,
    opts: ApplyOptions,
    progress: &mut dyn Progress,
) -> Result<()> {
    validate_version(&offer.version)?;
    if !is_newer(&offer.version, current_version) {
        return Err(Error::NotNewer {
            current: current_version.to_string(),
            offered: offer.version.clone(),
        });
    }
    check_writable(target)?;

    let downloads = installer.data().downloads_dir();
    let job = format!("launcher-{}", offer.version);
    let archive = downloads.join(format!("{job}.archive"));
    let staging = downloads.join(format!("{job}.staging"));
    let _cleanup = Cleanup(vec![archive.clone(), staging.clone()]);
    remove_path(&archive);
    remove_path(&staging);

    fetch_file(installer, &offer.location, &offer.file, &archive, progress)?;
    std::fs::create_dir_all(&staging).map_err(|e| Error::io(&staging, e))?;
    extract_archive(&offer.file.url, &archive, &staging)?;
    remove_path(&archive);

    if progress.is_cancelled() {
        return Err(Error::Cancelled);
    }
    match target {
        Target::Binary(path) => {
            let new = find_binary(&staging)?;
            make_executable(&new)?;
            if opts.smoke_test {
                smoke_test(&new, &offer.version)?;
            }
            if progress.is_cancelled() {
                return Err(Error::Cancelled);
            }
            replace_binary(&new, path)
        }
        Target::MacBundle { bundle, exe } => {
            let new_bundle = find_bundle(&staging)?;
            let new_exe = new_bundle.join("Contents").join("MacOS").join(exe);
            if !new_exe.is_file() {
                return Err(Error::ExecutableMissing { name: exe.clone() });
            }
            make_executable(&new_exe)?;
            if opts.smoke_test {
                smoke_test(&new_exe, &offer.version)?;
            }
            if progress.is_cancelled() {
                return Err(Error::Cancelled);
            }
            replace_bundle(&new_bundle, bundle)
        }
    }
}

/// Entfernt Reste früherer Aktualisierungen neben dem Programm
/// (unter Windows z. B. `funkloch.exe.old`). Fehler werden ignoriert.
pub fn cleanup_leftovers(target: &Target) {
    let (Ok(dir), Some(name)) = (
        target.parent_dir(),
        match target {
            Target::Binary(p) => p.file_name(),
            Target::MacBundle { bundle, .. } => bundle.file_name(),
        },
    ) else {
        return;
    };
    let name = name.to_string_lossy();
    let prefixes = [
        format!(".{name}.new-"),
        format!(".{name}.old-"),
        format!("{name}.old"),
    ];
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let n = entry.file_name();
            let n = n.to_string_lossy();
            if prefixes.iter().any(|p| n.starts_with(p.as_str())) {
                remove_path(&entry.path());
            }
        }
    }
}

struct Cleanup(Vec<PathBuf>);

impl Drop for Cleanup {
    fn drop(&mut self) {
        for p in &self.0 {
            remove_path(p);
        }
    }
}

/// Prüft, ob im Programmordner geschrieben werden darf.
pub fn check_writable(target: &Target) -> Result<()> {
    let dir = target.parent_dir()?;
    if cfg!(target_os = "macos") && dir.to_string_lossy().contains("/AppTranslocation/") {
        return Err(Error::AppTranslocated {
            path: target.program(),
        });
    }
    let mut dirs = vec![dir.to_path_buf()];
    if let Target::MacBundle { bundle, .. } = target {
        // Zum Verschieben eines Ordners braucht man auch Schreibrecht darin.
        dirs.push(bundle.clone());
    }
    for d in dirs {
        let probe = d.join(format!(".funkloch-write-test-{}", std::process::id()));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
        {
            Ok(_) => {
                let _ = std::fs::remove_file(&probe);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let _ = std::fs::remove_file(&probe);
            }
            Err(_) => return Err(Error::ProgramDirNotWritable { path: d }),
        }
    }
    Ok(())
}

/// Sucht das Programm im entpackten Archiv: im Wurzelordner, sonst in einem
/// `*.app`-Bündel (`X.app/Contents/MacOS/funkloch`).
fn find_binary(staging: &Path) -> Result<PathBuf> {
    let exe = executable_file_name(LAUNCHER_EXE);
    let direct = staging.join(&exe);
    if direct.is_file() {
        return Ok(direct);
    }
    if let Ok(bundle) = find_bundle(staging) {
        let inner = bundle.join("Contents").join("MacOS").join(&exe);
        if inner.is_file() {
            return Ok(inner);
        }
    }
    Err(Error::ExecutableMissing { name: exe })
}

/// Sucht genau ein `*.app`-Bündel im Wurzelordner des Archivs.
fn find_bundle(staging: &Path) -> Result<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(staging)
        .map_err(|e| Error::io(staging, e))?
        .flatten()
    {
        let p = entry.path();
        if p.is_dir() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")) {
            found.push(p);
        }
    }
    match found.as_slice() {
        [one] => Ok(one.clone()),
        _ => Err(Error::ExecutableMissing {
            name: "Funkloch.app".into(),
        }),
    }
}

fn make_executable(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| Error::io(path, e))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Startet das neue Programm mit `--version` und prüft, dass es sauber endet
/// (und – falls es etwas ausgibt – die erwartete Version nennt).
pub fn smoke_test(exe: &Path, expected_version: &str) -> Result<()> {
    use std::io::Read;
    let fail = |detail: String| Error::UpdateTestFailed { detail };
    let mut child = Command::new(exe)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| fail(format!("{}: {e}", exe.display())))?;
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < SMOKE_TEST_TIMEOUT => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(fail("timeout".into()));
            }
            Err(e) => return Err(fail(e.to_string())),
        }
    };
    if !status.success() {
        return Err(fail(format!("exit status {status}")));
    }
    let mut out = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_string(&mut out);
    }
    if !out.trim().is_empty() && !out.contains(expected_version) {
        return Err(fail(format!("unexpected version output: {}", out.trim())));
    }
    Ok(())
}

/// Ersetzt ein einzelnes Programm durch `new`. Die alte Datei bleibt bei
/// jedem Fehler unverändert.
pub fn replace_binary(new: &Path, target: &Path) -> Result<()> {
    let dir = target
        .parent()
        .ok_or_else(|| Error::ProgramDirNotWritable {
            path: target.to_path_buf(),
        })?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| LAUNCHER_EXE.to_string());
    let tmp = dir.join(format!(".{name}.new-{}", std::process::id()));
    remove_path(&tmp);
    let result = (|| {
        std::fs::copy(new, &tmp).map_err(|e| map_write_err(dir, &tmp, e))?;
        make_executable(&tmp)?;
        clear_quarantine(&tmp);
        // Schreibend öffnen: Windows verweigert das Synchronisieren über ein
        // reines Lese-Handle („Access is denied“).
        std::fs::OpenOptions::new()
            .write(true)
            .open(&tmp)
            .and_then(|f| f.sync_all())
            .map_err(|e| Error::io(&tmp, e))?;
        swap_file_into_place(&tmp, target, dir, &name)
    })();
    if result.is_err() {
        remove_path(&tmp);
    }
    result
}

#[cfg(not(windows))]
fn swap_file_into_place(tmp: &Path, target: &Path, dir: &Path, _name: &str) -> Result<()> {
    std::fs::rename(tmp, target).map_err(|e| map_write_err(dir, target, e))
}

#[cfg(windows)]
fn swap_file_into_place(tmp: &Path, target: &Path, dir: &Path, name: &str) -> Result<()> {
    // Ein laufendes .exe kann nicht überschrieben, aber umbenannt werden.
    let mut old = dir.join(format!("{name}.old"));
    if old.exists() && std::fs::remove_file(&old).is_err() {
        old = dir.join(format!("{name}.old.{}", std::process::id()));
        remove_path(&old);
    }
    let had_old = target.exists();
    if had_old {
        std::fs::rename(target, &old).map_err(|e| map_write_err(dir, target, e))?;
    }
    match std::fs::rename(tmp, target) {
        Ok(()) => {
            // Klappt nur, wenn das alte Programm nicht mehr läuft; sonst beim
            // nächsten Start (`cleanup_leftovers`).
            let _ = std::fs::remove_file(&old);
            Ok(())
        }
        Err(e) => {
            if had_old {
                let _ = std::fs::rename(&old, target);
            }
            Err(map_write_err(dir, target, e))
        }
    }
}

/// Ersetzt ein ganzes Bündel (`Funkloch.app`) durch `new_bundle`.
pub fn replace_bundle(new_bundle: &Path, target: &Path) -> Result<()> {
    let dir = target
        .parent()
        .ok_or_else(|| Error::ProgramDirNotWritable {
            path: target.to_path_buf(),
        })?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Funkloch.app".to_string());
    let tmp = dir.join(format!(".{name}.new-{}", std::process::id()));
    remove_path(&tmp);
    let result = (|| {
        copy_tree(new_bundle, &tmp).map_err(|e| match e {
            Error::Io { path, source } => map_write_err(dir, &path, source),
            other => other,
        })?;
        clear_quarantine_tree(&tmp);
        swap_dirs(&tmp, target, dir, &name)
    })();
    remove_path(&tmp);
    result
}

/// Tauscht `tmp` und `target`. Danach liegt das alte Bündel unter `tmp`
/// (und wird vom Aufrufer gelöscht).
fn swap_dirs(tmp: &Path, target: &Path, dir: &Path, name: &str) -> Result<()> {
    if !target.exists() {
        return std::fs::rename(tmp, target).map_err(|e| map_write_err(dir, target, e));
    }
    #[cfg(target_os = "macos")]
    if macos::rename_swap(tmp, target).is_ok() {
        return Ok(());
    }
    let old = dir.join(format!(".{name}.old-{}", std::process::id()));
    remove_path(&old);
    std::fs::rename(target, &old).map_err(|e| map_write_err(dir, target, e))?;
    if let Err(e) = std::fs::rename(tmp, target) {
        let _ = std::fs::rename(&old, target);
        return Err(map_write_err(dir, target, e));
    }
    // Altes Bündel nach `tmp`, damit der Aufrufer es aufräumt.
    if std::fs::rename(&old, tmp).is_err() {
        remove_path(&old);
    }
    Ok(())
}

/// Kopiert einen Ordner rekursiv (nur Ordner und normale Dateien, Rechte bleiben).
fn copy_tree(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir(dst).map_err(|e| Error::io(dst, e))?;
    for entry in std::fs::read_dir(src).map_err(|e| Error::io(src, e))? {
        let entry = entry.map_err(|e| Error::io(src, e))?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let ft = entry.file_type().map_err(|e| Error::io(&from, e))?;
        if ft.is_dir() {
            copy_tree(&from, &to)?;
        } else if ft.is_file() {
            std::fs::copy(&from, &to).map_err(|e| Error::io(&to, e))?;
        } else {
            return Err(Error::ArchiveInvalid {
                detail: format!("unsupported entry {}", from.display()),
            });
        }
    }
    #[cfg(unix)]
    {
        let perms = std::fs::metadata(src)
            .map_err(|e| Error::io(src, e))?
            .permissions();
        std::fs::set_permissions(dst, perms).map_err(|e| Error::io(dst, e))?;
    }
    Ok(())
}

fn map_write_err(dir: &Path, path: &Path, e: std::io::Error) -> Error {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => {
            Error::ProgramDirNotWritable {
                path: dir.to_path_buf(),
            }
        }
        _ => Error::io(path, e),
    }
}

fn clear_quarantine_tree(path: &Path) {
    clear_quarantine(path);
    if let Ok(rd) = std::fs::read_dir(path) {
        for entry in rd.flatten() {
            let p = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                clear_quarantine_tree(&p);
            } else {
                clear_quarantine(&p);
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn clear_quarantine(path: &Path) {
    macos::remove_quarantine(path);
}

#[cfg(not(target_os = "macos"))]
fn clear_quarantine(_path: &Path) {}

#[cfg(target_os = "macos")]
mod macos {
    //! Kleine Anbindung an zwei Funktionen der macOS-Systembibliothek.
    use std::ffi::{c_char, c_int, c_uint, CString};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    const XATTR_NOFOLLOW: c_int = 0x0001;
    const RENAME_SWAP: c_uint = 0x0000_0002;

    extern "C" {
        fn removexattr(path: *const c_char, name: *const c_char, options: c_int) -> c_int;
        fn renamex_np(from: *const c_char, to: *const c_char, flags: c_uint) -> c_int;
    }

    fn cstr(p: &Path) -> Option<CString> {
        CString::new(p.as_os_str().as_bytes()).ok()
    }

    /// Entfernt `com.apple.quarantine` (falls vorhanden; Fehler werden ignoriert).
    pub fn remove_quarantine(path: &Path) {
        if let Some(c) = cstr(path) {
            // SAFETY: Beide Zeiger zeigen auf gültige, nullterminierte Zeichenketten,
            // die während des Aufrufs leben.
            unsafe {
                removexattr(c.as_ptr(), c"com.apple.quarantine".as_ptr(), XATTR_NOFOLLOW);
            }
        }
    }

    /// Tauscht zwei Pfade atomar (beide müssen existieren).
    pub fn rename_swap(a: &Path, b: &Path) -> std::io::Result<()> {
        let (Some(ca), Some(cb)) = (cstr(a), cstr(b)) else {
            return Err(std::io::ErrorKind::InvalidInput.into());
        };
        // SAFETY: wie oben.
        let rc = unsafe { renamex_np(ca.as_ptr(), cb.as_ptr(), RENAME_SWAP) };
        if rc == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_and_no_downgrade() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
        assert!(!is_newer("0.1.0", "1.0.0"));
    }

    #[test]
    fn detects_mac_bundle() {
        let t = Target::detect(Path::new(
            "/Applications/Funkloch.app/Contents/MacOS/funkloch",
        ));
        assert_eq!(
            t,
            Target::MacBundle {
                bundle: PathBuf::from("/Applications/Funkloch.app"),
                exe: "funkloch".into()
            }
        );
        assert_eq!(
            t.program(),
            PathBuf::from("/Applications/Funkloch.app/Contents/MacOS/funkloch")
        );
        let b = Target::detect(Path::new("/usr/local/bin/funkloch"));
        assert_eq!(b, Target::Binary(PathBuf::from("/usr/local/bin/funkloch")));
        let not = Target::detect(Path::new("/x/Funkloch/Contents/MacOS/funkloch"));
        assert!(matches!(not, Target::Binary(_)));
    }

    #[test]
    fn replace_binary_in_temp_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join(executable_file_name("funkloch"));
        std::fs::write(&target, b"alt").unwrap();
        let new = tmp.path().join("neu.bin");
        std::fs::write(&new, b"neu").unwrap();
        replace_binary(&new, &target).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"neu");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&target).unwrap().permissions().mode();
            assert_eq!(mode & 0o755, 0o755);
        }
        cleanup_leftovers(&Target::Binary(target.clone()));
        let names: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names.len(), 2, "{names:?}");
    }

    #[test]
    fn replace_binary_keeps_old_on_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("funkloch");
        std::fs::write(&target, b"alt").unwrap();
        // Quelle fehlt → Fehler, alte Datei unverändert, kein Müll.
        assert!(replace_binary(&tmp.path().join("fehlt"), &target).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"alt");
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn replace_bundle_in_temp_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let mk = |root: &Path, content: &[u8]| {
            let macos = root.join("Contents/MacOS");
            std::fs::create_dir_all(&macos).unwrap();
            std::fs::write(macos.join("funkloch"), content).unwrap();
            std::fs::write(root.join("Contents/Info.plist"), b"<plist/>").unwrap();
        };
        let target = tmp.path().join("apps/Funkloch.app");
        mk(&target, b"alt");
        let new = tmp.path().join("staging/Funkloch.app");
        mk(&new, b"neu");
        replace_bundle(&new, &target).unwrap();
        assert_eq!(
            std::fs::read(target.join("Contents/MacOS/funkloch")).unwrap(),
            b"neu"
        );
        let left: Vec<_> = std::fs::read_dir(tmp.path().join("apps"))
            .unwrap()
            .flatten()
            .collect();
        assert_eq!(left.len(), 1, "nur das neue Bündel bleibt");
    }

    #[cfg(unix)]
    #[test]
    fn not_writable_is_reported() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("ro");
        std::fs::create_dir(&dir).unwrap();
        let target = dir.join("funkloch");
        std::fs::write(&target, b"alt").unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        // Als root greift der Schreibschutz nicht – dann nichts prüfen.
        let probe = std::fs::write(dir.join("x"), b"");
        if probe.is_err() {
            assert!(matches!(
                check_writable(&Target::Binary(target.clone())),
                Err(Error::ProgramDirNotWritable { .. })
            ));
        }
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}
