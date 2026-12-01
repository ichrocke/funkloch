//! Große Dateien in Teile aufteilen und wieder zusammensetzen – für den
//! Transport auf FAT32-Sticks (höchstens 4 GiB − 1 Byte je Datei, siehe
//! [`FAT_MAX_FILE`]). Format siehe `docs/stick.md`.
//!
//! Die Teile einer Datei `dateien/<sha256>` heißen `dateien/<sha256>.000`,
//! `.001`, … (immer drei Ziffern, also sortierbar; gültig auf FAT32). Alle Teile
//! außer dem letzten haben dieselbe Größe; die Teilgröße steht nirgends, sie
//! ergibt sich aus dem ersten Teil. Geprüft wird beim Zusammensetzen wie bei
//! jeder anderen Datei: Gesamtgröße und SHA-256 aus dem signierten Katalog.
//!
//! Die Teile sind nur ein Transportformat: Installiert wird immer die ganze
//! Datei; Module lesen nie Teile.
//!
//! Gelesen werden Teile beim Installieren von einem Stick
//! ([`crate::mirror::Mirror::find`], [`crate::mirror::Mirror::scan`]).
//! Geschrieben werden sie beim Schreiben eines Sticks auf ein erkanntes FAT
//! ([`crate::stick::write`]).

use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::catalog::FileRef;
use crate::error::{Error, Result, StickProblem};
use crate::install::Progress;
use crate::paths::{filesystem_holds_file, FAT_MAX_FILE};

/// Standard-Teilgröße: 4 GiB − 1 MiB (knapp unter der FAT32-Grenze, auf MiB
/// ausgerichtet).
pub const PART_SIZE: u64 = FAT_MAX_FILE + 1 - 1024 * 1024;

/// Höchstzahl der Teile (drei Ziffern: `.000` bis `.999`).
pub const MAX_PARTS: usize = 1000;

const BUF_SIZE: usize = 256 * 1024;

/// Pfad des Teils `index` (ab 0) zu `whole`: `<whole>.000`, `<whole>.001`, …
pub fn part_path(whole: &Path, index: usize) -> PathBuf {
    let mut name = whole.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{index:03}"));
    whole.with_file_name(name)
}

/// Arbeitsdatei eines Teils (`<whole>.000.part`), umbenannt erst nach Prüfung.
fn work_path(whole: &Path, index: usize) -> PathBuf {
    let mut p = part_path(whole, index).into_os_string();
    p.push(".part");
    PathBuf::from(p)
}

/// Anzahl der Teile für eine Datei dieser Größe (leere Datei: ein leerer Teil).
pub fn part_count(size: u64, part_size: u64) -> usize {
    if size == 0 {
        1
    } else {
        usize::try_from(size.div_ceil(part_size.max(1))).unwrap_or(usize::MAX)
    }
}

/// Muss eine Datei dieser Größe für ein Ziel mit diesem Dateisystem (Name wie
/// [`crate::paths::filesystem_name`] ihn liefert) aufgeteilt werden?
///
/// Nur bei erkanntem FAT/FAT32 und mehr als [`FAT_MAX_FILE`] Bytes. Ein
/// unbekanntes Dateisystem wird nicht aufgeteilt – wie bei
/// [`crate::stick::target_holds`] soll die Erkennung nie grundlos etwas
/// verändern (ältere Launcher können Teile nicht lesen).
pub fn needs_split(filesystem: Option<&str>, size: u64) -> bool {
    !filesystem_holds_file(filesystem, size)
}

/// Ein vorhandener Teil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// Nummer (aus der Endung `.000` …).
    pub index: usize,
    /// Pfad.
    pub path: PathBuf,
    /// Größe in Bytes.
    pub len: u64,
}

/// Wie eine Datei vorliegt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Layout {
    /// Weder ganz noch in Teilen.
    Missing,
    /// Als ganze Datei (Größe in Bytes). Hat Vorrang vor Teilen daneben.
    Whole(u64),
    /// In Teilen, nach Nummer sortiert (ob vollständig, prüft [`check_parts`]).
    Parts(Vec<Part>),
}

impl Layout {
    /// Summe der vorhandenen Bytes (ganz oder alle Teile).
    pub fn present_size(&self) -> u64 {
        match self {
            Layout::Missing => 0,
            Layout::Whole(len) => *len,
            Layout::Parts(parts) => parts.iter().map(|p| p.len).sum(),
        }
    }
}

/// Liegt `whole` als ganze Datei, in Teilen oder gar nicht vor?
/// Arbeitsdateien (`.part`) zählen nicht.
pub fn layout(whole: &Path) -> Result<Layout> {
    match std::fs::metadata(whole) {
        Ok(m) if m.is_file() => return Ok(Layout::Whole(m.len())),
        Ok(_) => return Ok(Layout::Missing),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(Error::io(whole, e)),
    }
    let parts = list_parts(whole)?;
    Ok(if parts.is_empty() {
        Layout::Missing
    } else {
        Layout::Parts(parts)
    })
}

/// Alle Dateien `<whole>.NNN` (genau drei Ziffern), nach Nummer sortiert.
fn list_parts(whole: &Path) -> Result<Vec<Part>> {
    let Some(stem) = whole.file_name().and_then(|n| n.to_str()) else {
        return Ok(Vec::new());
    };
    let dir = match whole.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::io(dir, e)),
    };
    let mut parts = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name();
        let Some(index) = name
            .to_str()
            .and_then(parse_part_name)
            .filter(|(s, _)| *s == stem)
            .map(|(_, i)| i)
        else {
            continue;
        };
        if let Ok(m) = entry.metadata() {
            if m.is_file() {
                parts.push(Part {
                    index,
                    path: entry.path(),
                    len: m.len(),
                });
            }
        }
    }
    parts.sort_by_key(|p| p.index);
    Ok(parts)
}

/// Zerlegt einen Teilnamen `<stamm>.NNN` (genau drei Ziffern) in Stamm und
/// Nummer. Arbeitsdateien (`.part`) und ähnliche Namen ergeben `None`.
pub(crate) fn parse_part_name(name: &str) -> Option<(&str, usize)> {
    let (stem, suffix) = name.rsplit_once('.')?;
    if stem.is_empty() || suffix.len() != 3 || !suffix.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((stem, suffix.parse().ok()?))
}

fn part_label(label: &str, index: usize) -> String {
    format!("{label}.{index:03}")
}

/// Prüft, ob die Teile eine Datei von `expected_size` Bytes vollständig
/// ergeben (lückenlos ab `.000`, gleich große Teile, passender letzter Teil,
/// kein überzähliger). Die Teilgröße ergibt sich aus dem ersten Teil.
///
/// Fehler: fehlender oder überzähliger Teil → [`Error::NotOnStick`] (die Datei
/// ist nicht vollständig auf dem Stick), falsche Teilgröße → [`Error::SizeMismatch`].
pub fn check_parts(parts: &[Part], expected_size: u64, label: &str) -> Result<()> {
    let missing = |index: usize| Error::NotOnStick {
        file: label.to_string(),
        detail: format!("Teil {} fehlt", part_label(label, index)),
        problem: StickProblem::MissingPart(part_label(label, index)),
    };
    for (i, p) in parts.iter().enumerate() {
        if p.index != i {
            return Err(missing(i));
        }
    }
    let first = parts.first().ok_or_else(|| missing(0))?.len;
    if first == 0 && expected_size > 0 {
        return Err(Error::SizeMismatch {
            file: part_label(label, 0),
            expected: expected_size.min(PART_SIZE),
            actual: 0,
        });
    }
    let count = part_count(expected_size, first);
    if parts.len() < count {
        return Err(missing(parts.len()));
    }
    if parts.len() > count {
        return Err(Error::NotOnStick {
            file: label.to_string(),
            detail: format!("überzähliger Teil {}", part_label(label, count)),
            problem: StickProblem::ExtraPart(part_label(label, count)),
        });
    }
    for p in parts {
        let want = if p.index + 1 == count {
            expected_size - first * (count as u64 - 1)
        } else {
            first
        };
        if p.len != want {
            return Err(Error::SizeMismatch {
                file: part_label(label, p.index),
                expected: want,
                actual: p.len,
            });
        }
    }
    Ok(())
}

/// Entfernt die Arbeitsdateien, solange sie nicht ausdrücklich behalten werden.
struct Cleanup(Vec<PathBuf>);

impl Drop for Cleanup {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Teilt `src` in Teile zu höchstens `part_size` Bytes auf: `<whole>.000`, …
/// Gibt die Anzahl der Teile zurück.
///
/// - Gestreamt; Größe und SHA-256 der ganzen Datei werden gegen `expected`
///   geprüft. Fortschritt: `progress.update(bytes, expected.size)`.
/// - Erst entstehen alle Teile als `<whole>.NNN.part`; umbenannt wird erst,
///   wenn die ganze Datei geprüft ist. Abbruch, Fehler oder falsche Prüfsumme
///   → die Arbeitsdateien werden gelöscht, es bleiben keine neuen Teile.
/// - Alte Teile mit höherer Nummer (aus einem früheren Aufteilen) werden
///   entfernt. Eine ganze Datei `whole` bleibt unberührt.
pub fn split(
    src: &Path,
    whole: &Path,
    expected: &FileRef,
    part_size: u64,
    label: &str,
    progress: &mut dyn Progress,
) -> Result<usize> {
    let input = File::open(src).map_err(|e| Error::io(src, e))?;
    let len = input.metadata().map_err(|e| Error::io(src, e))?.len();
    if len != expected.size {
        return Err(Error::SizeMismatch {
            file: label.to_string(),
            expected: expected.size,
            actual: len,
        });
    }
    split_reader(input, src, whole, expected, part_size, label, progress)
}

/// Wie [`split`], aber die Quelle liegt selbst in Teilen (`<src_whole>.000`, …,
/// etwa auf einem anderen Stick): Die Teile werden ohne Umweg über eine ganze
/// Datei neu aufgeteilt. Vorher [`check_parts`]; danach dieselbe Prüfung von
/// Größe und SHA-256 der ganzen Datei.
pub fn split_parts(
    src_whole: &Path,
    whole: &Path,
    expected: &FileRef,
    part_size: u64,
    label: &str,
    progress: &mut dyn Progress,
) -> Result<usize> {
    let parts = list_parts(src_whole)?;
    check_parts(&parts, expected.size, label)?;
    let input = open_chain(&parts)?;
    split_reader(
        input, src_whole, whole, expected, part_size, label, progress,
    )
}

/// Liest alle Teile hintereinander (Teile vorher mit [`check_parts`] prüfen).
fn open_chain(parts: &[Part]) -> Result<Box<dyn Read>> {
    let mut input: Box<dyn Read> = Box::new(std::io::empty());
    for p in parts {
        let f = File::open(&p.path).map_err(|e| Error::io(&p.path, e))?;
        input = Box::new(input.chain(f));
    }
    Ok(input)
}

/// Gemeinsamer Kern von [`split`] und [`split_parts`]. Lesefehler werden
/// `src` zugeordnet.
fn split_reader(
    input: impl Read,
    src: &Path,
    whole: &Path,
    expected: &FileRef,
    part_size: u64,
    label: &str,
    progress: &mut dyn Progress,
) -> Result<usize> {
    let part_size = part_size.max(1);
    let count = part_count(expected.size, part_size);
    if count > MAX_PARTS {
        return Err(Error::TooLargeForFat {
            file: label.to_string(),
        });
    }
    let mut input = BufReader::with_capacity(BUF_SIZE, input);
    let mut work = Cleanup(Vec::with_capacity(count));
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; BUF_SIZE];
    let mut done = 0u64;
    progress.update(0, expected.size);
    for index in 0..count {
        let tmp = work_path(whole, index);
        work.0.push(tmp.clone());
        let mut out = File::create(&tmp).map_err(|e| Error::io(&tmp, e))?;
        let mut left = part_size.min(expected.size - done);
        while left > 0 {
            if progress.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let want = buf.len().min(usize::try_from(left).unwrap_or(usize::MAX));
            let n = input
                .read(&mut buf[..want])
                .map_err(|e| Error::io(src, e))?;
            if n == 0 {
                return Err(Error::SizeMismatch {
                    file: label.to_string(),
                    expected: expected.size,
                    actual: done,
                });
            }
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n]).map_err(|e| Error::io(&tmp, e))?;
            left -= n as u64;
            done += n as u64;
            progress.update(done, expected.size);
        }
        out.sync_all().map_err(|e| Error::io(&tmp, e))?;
    }
    // Die Quelle darf nicht während des Lesens gewachsen sein.
    if input.read(&mut buf[..1]).map_err(|e| Error::io(src, e))? != 0 {
        return Err(Error::SizeMismatch {
            file: label.to_string(),
            expected: expected.size,
            actual: done + 1,
        });
    }
    if !hex::encode(hasher.finalize()).eq_ignore_ascii_case(expected.sha256.trim()) {
        return Err(Error::HashMismatch {
            file: label.to_string(),
        });
    }
    for old in list_parts(whole)?.into_iter().filter(|p| p.index >= count) {
        std::fs::remove_file(&old.path).map_err(|e| Error::io(&old.path, e))?;
    }
    for (index, tmp) in work.0.iter().enumerate() {
        let dst = part_path(whole, index);
        std::fs::rename(tmp, &dst).map_err(|e| Error::io(&dst, e))?;
    }
    work.0.clear();
    Ok(count)
}

/// Löscht alle Teile von `whole` (`<whole>.NNN`); die ganze Datei und
/// Arbeitsdateien bleiben. Gibt die Anzahl der gelöschten Teile zurück.
pub fn remove_parts(whole: &Path) -> Result<usize> {
    let parts = list_parts(whole)?;
    for p in &parts {
        std::fs::remove_file(&p.path).map_err(|e| Error::io(&p.path, e))?;
    }
    Ok(parts.len())
}

/// Setzt die Teile von `whole` (`<whole>.000`, …) zu `dst` zusammen.
///
/// Vorher: [`check_parts`] (fehlend, überzählig, falsche Größe). Beim Lesen:
/// Gesamtgröße und SHA-256 gegen `expected`. Fortschritt:
/// `progress.update(bytes, expected.size)`. Bei jedem Fehler und bei Abbruch
/// wird `dst` gelöscht – `dst` sollte eine Arbeitsdatei sein (wie bei
/// `copy_verified`), die der Aufrufer danach umbenennt.
pub fn assemble(
    whole: &Path,
    dst: &Path,
    expected: &FileRef,
    label: &str,
    progress: &mut dyn Progress,
) -> Result<()> {
    let result = assemble_inner(whole, dst, expected, label, progress);
    if result.is_err() {
        let _ = std::fs::remove_file(dst);
    }
    result
}

fn assemble_inner(
    whole: &Path,
    dst: &Path,
    expected: &FileRef,
    label: &str,
    progress: &mut dyn Progress,
) -> Result<()> {
    let mut out = File::create(dst).map_err(|e| Error::io(dst, e))?;
    read_parts(whole, &mut out, dst, expected, label, progress)?;
    out.sync_all().map_err(|e| Error::io(dst, e))
}

/// Prüft die Teile von `whole` vollständig, ohne etwas zu schreiben:
/// [`check_parts`], dann Gesamtgröße und SHA-256 gegen `expected` (mit
/// Fortschritt und Abbrechen). `Ok(())` heißt: Die Teile ergeben genau die
/// Datei aus dem Katalog.
pub fn verify_parts(
    whole: &Path,
    expected: &FileRef,
    label: &str,
    progress: &mut dyn Progress,
) -> Result<()> {
    read_parts(
        whole,
        &mut std::io::sink(),
        whole,
        expected,
        label,
        progress,
    )
}

/// Liest alle Teile nach `out` (Fehler beim Schreiben werden `out_path`
/// zugeordnet) und prüft Größe und SHA-256.
fn read_parts(
    whole: &Path,
    out: &mut dyn Write,
    out_path: &Path,
    expected: &FileRef,
    label: &str,
    progress: &mut dyn Progress,
) -> Result<()> {
    let parts = list_parts(whole)?;
    check_parts(&parts, expected.size, label)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; BUF_SIZE];
    let mut done = 0u64;
    progress.update(0, expected.size);
    for part in &parts {
        let mut input = File::open(&part.path).map_err(|e| Error::io(&part.path, e))?;
        loop {
            if progress.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let n = input.read(&mut buf).map_err(|e| Error::io(&part.path, e))?;
            if n == 0 {
                break;
            }
            done += n as u64;
            if done > expected.size {
                return Err(Error::SizeMismatch {
                    file: label.to_string(),
                    expected: expected.size,
                    actual: done,
                });
            }
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n])
                .map_err(|e| Error::io(out_path, e))?;
            progress.update(done, expected.size);
        }
    }
    if done != expected.size {
        return Err(Error::SizeMismatch {
            file: label.to_string(),
            expected: expected.size,
            actual: done,
        });
    }
    if !hex::encode(hasher.finalize()).eq_ignore_ascii_case(expected.sha256.trim()) {
        return Err(Error::HashMismatch {
            file: label.to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Silent;
    impl Progress for Silent {}

    /// Bricht nach `after` Fortschrittsmeldungen ab.
    struct CancelAfter {
        after: usize,
        seen: usize,
    }
    impl Progress for CancelAfter {
        fn update(&mut self, _done: u64, _total: u64) {
            self.seen += 1;
        }
        fn is_cancelled(&self) -> bool {
            self.seen > self.after
        }
    }

    fn file_ref(data: &[u8]) -> FileRef {
        FileRef {
            url: "https://example.org/x.zim".into(),
            sha256: hex::encode(Sha256::digest(data)),
            size: data.len() as u64,
        }
    }

    /// Schreibt `data` als Quelle, teilt sie mit `part_size` auf; liefert
    /// (Ordner, Pfad der ganzen Datei im Spiegel, FileRef, Anzahl Teile).
    fn setup(data: &[u8], part_size: u64) -> (tempfile::TempDir, PathBuf, FileRef, usize) {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("quelle");
        std::fs::write(&src, data).unwrap();
        std::fs::create_dir(tmp.path().join("dateien")).unwrap();
        let fr = file_ref(data);
        let whole = tmp.path().join("dateien").join(&fr.sha256);
        let n = split(&src, &whole, &fr, part_size, "x.zim", &mut Silent).unwrap();
        (tmp, whole, fr, n)
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn part_names_sort_and_fit_fat() {
        let w = Path::new("/s/dateien/abc");
        assert_eq!(part_path(w, 0), PathBuf::from("/s/dateien/abc.000"));
        assert_eq!(part_path(w, 12), PathBuf::from("/s/dateien/abc.012"));
        assert_eq!(work_path(w, 3), PathBuf::from("/s/dateien/abc.003.part"));
        const { assert!(PART_SIZE <= FAT_MAX_FILE && PART_SIZE.is_multiple_of(1024 * 1024)) };
    }

    #[test]
    fn counts() {
        assert_eq!(part_count(0, 4), 1);
        assert_eq!(part_count(1, 4), 1);
        assert_eq!(part_count(4, 4), 1);
        assert_eq!(part_count(5, 4), 2);
        assert_eq!(part_count(18_585_337_585, PART_SIZE), 5);
    }

    #[test]
    fn needs_split_only_on_fat() {
        assert!(!needs_split(Some("msdos"), FAT_MAX_FILE));
        assert!(needs_split(Some("msdos"), FAT_MAX_FILE + 1));
        assert!(needs_split(Some("FAT32"), FAT_MAX_FILE + 1));
        assert!(!needs_split(Some("exfat"), FAT_MAX_FILE + 1));
        assert!(!needs_split(None, FAT_MAX_FILE + 1));
    }

    #[test]
    fn round_trip() {
        let data: Vec<u8> = (0..10u8).collect();
        let (tmp, whole, fr, n) = setup(&data, 4);
        assert_eq!(n, 3);
        let dir = whole.parent().unwrap();
        let s = &fr.sha256;
        assert_eq!(
            names(dir),
            vec![format!("{s}.000"), format!("{s}.001"), format!("{s}.002")]
        );
        let Layout::Parts(parts) = layout(&whole).unwrap() else {
            panic!("Teile erwartet");
        };
        assert_eq!(
            parts.iter().map(|p| p.len).collect::<Vec<_>>(),
            vec![4, 4, 2]
        );
        let out = tmp.path().join("ganz.part");
        assemble(&whole, &out, &fr, "x.zim", &mut Silent).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), data);
    }

    #[test]
    fn exact_multiple_of_part_size() {
        let data = b"abcdefgh".to_vec();
        let (tmp, whole, fr, n) = setup(&data, 4);
        assert_eq!(n, 2);
        assert_eq!(layout(&whole).unwrap().present_size(), 8);
        let out = tmp.path().join("ganz");
        assemble(&whole, &out, &fr, "x.zim", &mut Silent).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), data);
    }

    #[test]
    fn single_part_when_small() {
        let (_tmp, whole, _fr, n) = setup(b"abc", 4);
        assert_eq!(n, 1);
        assert!(part_path(&whole, 0).is_file());
    }

    #[test]
    fn empty_file() {
        let (tmp, whole, fr, n) = setup(b"", 4);
        assert_eq!(n, 1);
        assert_eq!(std::fs::metadata(part_path(&whole, 0)).unwrap().len(), 0);
        let out = tmp.path().join("ganz");
        assemble(&whole, &out, &fr, "x.zim", &mut Silent).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"");
    }

    #[test]
    fn layout_whole_and_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let whole = tmp.path().join("abc");
        assert_eq!(layout(&whole).unwrap(), Layout::Missing);
        // Arbeitsdateien zählen nicht.
        std::fs::write(work_path(&whole, 0), b"xx").unwrap();
        assert_eq!(layout(&whole).unwrap(), Layout::Missing);
        // Ähnliche Namen auch nicht.
        std::fs::write(tmp.path().join("abc.0001"), b"x").unwrap();
        std::fs::write(tmp.path().join("abcd.000"), b"x").unwrap();
        assert_eq!(layout(&whole).unwrap(), Layout::Missing);
        std::fs::write(&whole, b"12345").unwrap();
        assert_eq!(layout(&whole).unwrap(), Layout::Whole(5));
    }

    #[test]
    fn missing_part_is_reported() {
        let data: Vec<u8> = (0..10u8).collect();
        let (tmp, whole, fr, _) = setup(&data, 4);
        let out = tmp.path().join("ganz");
        // Mittlerer Teil fehlt.
        let p1 = part_path(&whole, 1);
        let saved = std::fs::read(&p1).unwrap();
        std::fs::remove_file(&p1).unwrap();
        let e = assemble(&whole, &out, &fr, "x.zim", &mut Silent).unwrap_err();
        assert!(
            matches!(&e, Error::NotOnStick { detail, .. } if detail.contains("x.zim.001")),
            "{e:?}"
        );
        assert!(!out.exists());
        std::fs::write(&p1, saved).unwrap();
        // Letzter Teil fehlt.
        std::fs::remove_file(part_path(&whole, 2)).unwrap();
        let e = assemble(&whole, &out, &fr, "x.zim", &mut Silent).unwrap_err();
        assert!(
            matches!(&e, Error::NotOnStick { detail, .. } if detail.contains("x.zim.002")),
            "{e:?}"
        );
    }

    #[test]
    fn short_and_extra_parts_are_reported() {
        let data: Vec<u8> = (0..10u8).collect();
        let (tmp, whole, fr, _) = setup(&data, 4);
        let out = tmp.path().join("ganz");
        // Zu kurzer letzter Teil.
        std::fs::write(part_path(&whole, 2), b"\x08").unwrap();
        let e = assemble(&whole, &out, &fr, "x.zim", &mut Silent).unwrap_err();
        assert!(
            matches!(&e, Error::SizeMismatch { file, expected: 2, actual: 1 } if file == "x.zim.002"),
            "{e:?}"
        );
        std::fs::write(part_path(&whole, 2), [8u8, 9]).unwrap();
        // Überzähliger Teil.
        std::fs::write(part_path(&whole, 3), b"zz").unwrap();
        let e = assemble(&whole, &out, &fr, "x.zim", &mut Silent).unwrap_err();
        assert!(
            matches!(&e, Error::NotOnStick { detail, .. } if detail.contains("überzählig")),
            "{e:?}"
        );
        assert!(!out.exists());
    }

    #[test]
    fn changed_part_fails_checksum() {
        let data: Vec<u8> = (0..10u8).collect();
        let (tmp, whole, fr, _) = setup(&data, 4);
        std::fs::write(part_path(&whole, 1), b"XXXX").unwrap();
        let out = tmp.path().join("ganz");
        let e = assemble(&whole, &out, &fr, "x.zim", &mut Silent).unwrap_err();
        assert!(matches!(e, Error::HashMismatch { .. }), "{e:?}");
        assert!(!out.exists());
    }

    #[test]
    fn wrong_source_leaves_no_parts() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("quelle");
        std::fs::write(&src, b"0123456789").unwrap();
        let mut fr = file_ref(b"0123456789");
        fr.sha256 = "0".repeat(64);
        let whole = tmp.path().join("ziel");
        let e = split(&src, &whole, &fr, 4, "x.zim", &mut Silent).unwrap_err();
        assert!(matches!(e, Error::HashMismatch { .. }), "{e:?}");
        assert_eq!(names(tmp.path()), vec!["quelle".to_string()]);
    }

    #[test]
    fn cancel_leaves_no_parts() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("quelle");
        let data: Vec<u8> = (0..10u8).collect();
        std::fs::write(&src, &data).unwrap();
        let fr = file_ref(&data);
        let whole = tmp.path().join("ziel");
        // Abbruch nach dem ersten Teil (Meldungen: Start, Teil 1).
        let mut p = CancelAfter { after: 1, seen: 0 };
        let e = split(&src, &whole, &fr, 4, "x.zim", &mut p).unwrap_err();
        assert!(matches!(e, Error::Cancelled), "{e:?}");
        assert_eq!(names(tmp.path()), vec!["quelle".to_string()]);

        // Abbruch beim Zusammensetzen: keine halbe Datei.
        split(&src, &whole, &fr, 4, "x.zim", &mut Silent).unwrap();
        let out = tmp.path().join("ganz.part");
        let mut p = CancelAfter { after: 1, seen: 0 };
        let e = assemble(&whole, &out, &fr, "x.zim", &mut p).unwrap_err();
        assert!(matches!(e, Error::Cancelled), "{e:?}");
        assert!(!out.exists());
    }

    #[test]
    fn resplit_removes_stale_higher_parts() {
        let data: Vec<u8> = (0..10u8).collect();
        let (tmp, whole, fr, _) = setup(&data, 2);
        assert!(part_path(&whole, 4).is_file());
        let src = tmp.path().join("quelle");
        assert_eq!(
            split(&src, &whole, &fr, 4, "x.zim", &mut Silent).unwrap(),
            3
        );
        assert!(!part_path(&whole, 3).exists());
        assert!(!part_path(&whole, 4).exists());
        let out = tmp.path().join("ganz");
        assemble(&whole, &out, &fr, "x.zim", &mut Silent).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), data);
    }

    #[test]
    fn verify_parts_checks_without_writing() {
        let data: Vec<u8> = (0..10u8).collect();
        let (tmp, whole, fr, _) = setup(&data, 4);
        let before = names(whole.parent().unwrap());
        verify_parts(&whole, &fr, "x.zim", &mut Silent).unwrap();
        assert_eq!(names(whole.parent().unwrap()), before);
        std::fs::write(part_path(&whole, 1), b"XXXX").unwrap();
        let e = verify_parts(&whole, &fr, "x.zim", &mut Silent).unwrap_err();
        assert!(matches!(e, Error::HashMismatch { .. }), "{e:?}");
        std::fs::remove_file(part_path(&whole, 2)).unwrap();
        let e = verify_parts(&whole, &fr, "x.zim", &mut Silent).unwrap_err();
        assert!(matches!(e, Error::NotOnStick { .. }), "{e:?}");
        drop(tmp);
    }

    #[test]
    fn split_parts_resplits_from_parts() {
        let data: Vec<u8> = (0..10u8).collect();
        let (tmp, src_whole, fr, _) = setup(&data, 4);
        std::fs::create_dir(tmp.path().join("ziel")).unwrap();
        let whole = tmp.path().join("ziel").join(&fr.sha256);
        assert_eq!(
            split_parts(&src_whole, &whole, &fr, 3, "x.zim", &mut Silent).unwrap(),
            4
        );
        let out = tmp.path().join("ganz");
        assemble(&whole, &out, &fr, "x.zim", &mut Silent).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), data);
        // Veränderter Quellteil → keine Teile auf dem Ziel.
        let other = tmp.path().join("ziel").join("b");
        std::fs::write(part_path(&src_whole, 0), b"XXXX").unwrap();
        let e = split_parts(&src_whole, &other, &fr, 3, "x.zim", &mut Silent).unwrap_err();
        assert!(matches!(e, Error::HashMismatch { .. }), "{e:?}");
        assert!(matches!(layout(&other).unwrap(), Layout::Missing));
        assert_eq!(remove_parts(&whole).unwrap(), 4);
        assert_eq!(layout(&whole).unwrap(), Layout::Missing);
    }
}
