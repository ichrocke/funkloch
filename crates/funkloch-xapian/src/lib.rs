//! # funkloch-xapian
//!
//! Schmale, sichere Anbindung an [Xapian](https://xapian.org) für die
//! Volltextsuche in Funkloch Wiki: Öffnet den Volltextindex eines
//! ZIM-Archivs (eine Glass-Datenbank als einzelne Datei) **direkt in der
//! ZIM-Datei** ab einer Position und sucht darin. Der Index wird nur gelesen.
//!
//! Xapian (xapian-core, GPL-2.0-or-later) wird statisch eingebunden; siehe
//! `build.rs` und `docs/volltext.md`. Fehlt Xapian beim Bauen (z. B. Windows
//! ohne vorgebaute Bibliothek), ist [`AVAILABLE`] `false` und jeder Aufruf
//! liefert [`Error::Unavailable`].
//!
//! Lizenz: GPL-2.0-or-later (wie Xapian).

#![warn(missing_docs)]

// zlib (statisch) für Xapian; nur gelinkt, nicht direkt benutzt.
use libz_sys as _;

use std::fs::File;
use std::path::Path;
use std::time::Duration;

/// Ist Xapian eingebaut?
pub const AVAILABLE: bool = cfg!(not(funkloch_xapian_fehlt));

/// Version des eingebauten xapian-core.
pub const XAPIAN_VERSION: &str = "1.4.32";

/// Fehler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Xapian ist in diesem Programm nicht eingebaut.
    Unavailable,
    /// Fehler aus Xapian (z. B. beschädigter Index), mit Beschreibung.
    Xapian(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Unavailable => f.write_str("Xapian is not available in this build"),
            Error::Xapian(e) => write!(f, "Xapian: {e}"),
        }
    }
}

impl std::error::Error for Error {}

/// Ergebnis einer Suche.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Matches {
    /// Geschätzte Gesamtzahl der Treffer.
    pub estimate: u64,
    /// Die Suchbegriffe, wie sie im Index stehen (klein, Wortstamm).
    pub terms: Vec<String>,
    /// `true`: Kein Dokument enthält alle Wörter; die Treffer enthalten
    /// nur einige davon.
    pub partial: bool,
    /// Die Treffer dieser Seite, bester zuerst.
    pub hits: Vec<Match>,
}

/// Ein Treffer.
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    /// Dokumentdaten; bei libzim der Pfad samt Namensraum (`C/Berlin`).
    pub data: String,
    /// Gewicht (BM25); größer = besser.
    pub weight: f64,
    /// Relevanz in Prozent (Xapian).
    pub percent: u32,
}

#[cfg(not(funkloch_xapian_fehlt))]
mod ffi {
    use std::os::raw::{c_char, c_int};

    #[repr(C)]
    pub struct FxDb {
        _private: [u8; 0],
    }

    extern "C" {
        pub fn fx_free(p: *mut c_char);
        pub fn fx_open(handle: i64, offset: u64, err: *mut *mut c_char) -> *mut FxDb;
        pub fn fx_close(db: *mut FxDb);
        pub fn fx_metadata(db: *mut FxDb, key: *const c_char, err: *mut *mut c_char)
            -> *mut c_char;
        pub fn fx_doccount(db: *mut FxDb, err: *mut *mut c_char) -> i64;
        pub fn fx_set_stemmer(
            db: *mut FxDb,
            language: *const c_char,
            err: *mut *mut c_char,
        ) -> c_int;
        pub fn fx_search(
            db: *mut FxDb,
            text: *const c_char,
            first: u32,
            max: u32,
            time_limit: f64,
            out: *mut *mut c_char,
            out_len: *mut usize,
            err: *mut *mut c_char,
        ) -> c_int;
        #[allow(clippy::too_many_arguments)]
        pub fn fx_build_test_index(
            work_dir: *const c_char,
            out_file: *const c_char,
            language: *const c_char,
            stemmer: *const c_char,
            data: *const *const c_char,
            title: *const *const c_char,
            text: *const *const c_char,
            n: usize,
            err: *mut *mut c_char,
        ) -> c_int;
    }
}

/// Text für C: Nullbytes entfernen (dürfen in C-Texten nicht vorkommen).
#[cfg(not(funkloch_xapian_fehlt))]
fn cstring(s: &str) -> std::ffi::CString {
    std::ffi::CString::new(s.replace('\0', "")).unwrap_or_default()
}

/// Übernimmt einen Fehlertext aus C (und gibt ihn frei).
#[cfg(not(funkloch_xapian_fehlt))]
fn take_err(err: *mut std::os::raw::c_char) -> Error {
    if err.is_null() {
        return Error::Xapian("unknown error".into());
    }
    // SAFETY: `err` stammt aus dup_string in glue.cc (nullterminiert, malloc).
    let s = unsafe { std::ffi::CStr::from_ptr(err) }
        .to_string_lossy()
        .into_owned();
    // SAFETY: einmalig freigegeben, danach nicht mehr benutzt.
    unsafe { ffi::fx_free(err) };
    Error::Xapian(s)
}

/// Ein geöffneter Index. Nicht für gleichzeitige Benutzung aus mehreren
/// Threads (Xapian-Datenbanken sind das nicht); bei Bedarf in einen `Mutex`.
pub struct Index {
    #[cfg(not(funkloch_xapian_fehlt))]
    raw: std::ptr::NonNull<ffi::FxDb>,
}

// SAFETY: Ein Xapian::Database-Objekt darf zwischen Threads weitergereicht
// werden, solange es nicht gleichzeitig benutzt wird (&mut self bzw. Mutex).
unsafe impl Send for Index {}

impl std::fmt::Debug for Index {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Index")
    }
}

#[cfg(not(funkloch_xapian_fehlt))]
impl Index {
    /// Öffnet den Index, der ab `offset` in `file` liegt. `file` sollte eigens
    /// für diesen Index geöffnet sein (Xapian setzt die Dateiposition).
    pub fn open(file: File, offset: u64) -> Result<Index, Error> {
        #[cfg(unix)]
        let handle = {
            use std::os::unix::io::IntoRawFd;
            i64::from(file.into_raw_fd())
        };
        #[cfg(windows)]
        let handle = {
            use std::os::windows::io::IntoRawHandle;
            file.into_raw_handle() as isize as i64
        };
        let mut err = std::ptr::null_mut();
        // SAFETY: Der Handle gehört ab hier glue.cc (wird dort geschlossen).
        let raw = unsafe { ffi::fx_open(handle, offset, &mut err) };
        std::ptr::NonNull::new(raw)
            .map(|raw| Index { raw })
            .ok_or_else(|| take_err(err))
    }

    /// Metadatum des Index (leer, wenn nicht gesetzt).
    pub fn metadata(&self, key: &str) -> Result<String, Error> {
        let key = cstring(key);
        let mut err = std::ptr::null_mut();
        // SAFETY: gültiger Zeiger, nullterminierter Schlüssel.
        let p = unsafe { ffi::fx_metadata(self.raw.as_ptr(), key.as_ptr(), &mut err) };
        if p.is_null() {
            return Err(take_err(err));
        }
        // SAFETY: wie take_err.
        let s = unsafe { std::ffi::CStr::from_ptr(p) }
            .to_string_lossy()
            .into_owned();
        // SAFETY: einmalig freigegeben.
        unsafe { ffi::fx_free(p) };
        Ok(s)
    }

    /// Anzahl der Dokumente.
    pub fn doc_count(&self) -> Result<u64, Error> {
        let mut err = std::ptr::null_mut();
        // SAFETY: gültiger Zeiger.
        let n = unsafe { ffi::fx_doccount(self.raw.as_ptr(), &mut err) };
        u64::try_from(n).map_err(|_| take_err(err))
    }

    /// Setzt die Sprache für das Stemming (z. B. `de`). `Ok(false)`: Xapian
    /// kennt die Sprache nicht, gesucht wird dann ohne Stemming.
    pub fn set_stemmer(&mut self, language: &str) -> Result<bool, Error> {
        let l = cstring(language);
        let mut err = std::ptr::null_mut();
        // SAFETY: gültiger Zeiger, nullterminierter Text.
        match unsafe { ffi::fx_set_stemmer(self.raw.as_ptr(), l.as_ptr(), &mut err) } {
            1 => Ok(true),
            0 => Ok(false),
            _ => Err(take_err(err)),
        }
    }

    /// Sucht `text` (schon klein geschrieben und ohne Akzente, siehe
    /// `funkloch-wiki`). Liefert die Treffer `first .. first + max`.
    /// `time_limit` begrenzt die Suche (danach die bis dahin besten Treffer).
    pub fn search(
        &mut self,
        text: &str,
        first: u32,
        max: u32,
        time_limit: Duration,
    ) -> Result<Matches, Error> {
        let t = cstring(text);
        let mut out = std::ptr::null_mut();
        let mut len = 0usize;
        let mut err = std::ptr::null_mut();
        // SAFETY: gültige Zeiger; `out` wird unten freigegeben.
        let rc = unsafe {
            ffi::fx_search(
                self.raw.as_ptr(),
                t.as_ptr(),
                first,
                max,
                time_limit.as_secs_f64(),
                &mut out,
                &mut len,
                &mut err,
            )
        };
        if rc != 0 || out.is_null() {
            return Err(take_err(err));
        }
        // SAFETY: glue.cc liefert `len` gültige Bytes ab `out`.
        let bytes = unsafe { std::slice::from_raw_parts(out as *const u8, len) }.to_vec();
        // SAFETY: einmalig freigegeben.
        unsafe { ffi::fx_free(out) };
        parse_matches(&bytes).ok_or_else(|| Error::Xapian("malformed search result".into()))
    }
}

#[cfg(funkloch_xapian_fehlt)]
impl Index {
    /// Ohne Xapian: immer [`Error::Unavailable`].
    pub fn open(_file: File, _offset: u64) -> Result<Index, Error> {
        Err(Error::Unavailable)
    }

    /// Ohne Xapian: immer [`Error::Unavailable`].
    pub fn metadata(&self, _key: &str) -> Result<String, Error> {
        Err(Error::Unavailable)
    }

    /// Ohne Xapian: immer [`Error::Unavailable`].
    pub fn doc_count(&self) -> Result<u64, Error> {
        Err(Error::Unavailable)
    }

    /// Ohne Xapian: immer [`Error::Unavailable`].
    pub fn set_stemmer(&mut self, _language: &str) -> Result<bool, Error> {
        Err(Error::Unavailable)
    }

    /// Ohne Xapian: immer [`Error::Unavailable`].
    pub fn search(
        &mut self,
        _text: &str,
        _first: u32,
        _max: u32,
        _time_limit: Duration,
    ) -> Result<Matches, Error> {
        Err(Error::Unavailable)
    }
}

#[cfg(not(funkloch_xapian_fehlt))]
impl Drop for Index {
    fn drop(&mut self) {
        // SAFETY: einmalig geschlossen; schließt auch die Datei.
        unsafe { ffi::fx_close(self.raw.as_ptr()) };
    }
}

/// Liest die Antwort von `fx_search` (Aufbau siehe glue.cc).
#[cfg_attr(funkloch_xapian_fehlt, allow(dead_code))]
fn parse_matches(b: &[u8]) -> Option<Matches> {
    let mut at = 0usize;
    let mut take = |n: usize| -> Option<&[u8]> {
        let s = b.get(at..at.checked_add(n)?)?;
        at += n;
        Some(s)
    };
    let u32_ = |s: &[u8]| u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
    let u64_ = |s: &[u8]| {
        let mut a = [0u8; 8];
        a.copy_from_slice(s);
        u64::from_le_bytes(a)
    };
    let flags = u32_(take(4)?);
    let estimate = u64_(take(8)?);
    let nterms = u32_(take(4)?) as usize;
    let mut terms = Vec::with_capacity(nterms.min(64));
    for _ in 0..nterms {
        let len = u32_(take(4)?) as usize;
        terms.push(String::from_utf8_lossy(take(len)?).into_owned());
    }
    let nhits = u32_(take(4)?) as usize;
    let mut hits = Vec::with_capacity(nhits.min(1024));
    for _ in 0..nhits {
        let len = u32_(take(4)?) as usize;
        let data = String::from_utf8_lossy(take(len)?).into_owned();
        let weight = f64::from_bits(u64_(take(8)?));
        let percent = u32_(take(4)?);
        hits.push(Match {
            data,
            weight,
            percent,
        });
    }
    Some(Matches {
        estimate,
        terms,
        partial: flags & 1 != 0,
        hits,
    })
}

/// Ein Dokument für [`build_test_index`].
#[derive(Debug, Clone)]
pub struct TestDoc<'a> {
    /// Dokumentdaten (Pfad samt Namensraum, z. B. `C/Berlin`).
    pub data: &'a str,
    /// Titel (Wert 0).
    pub title: &'a str,
    /// Text, schon klein geschrieben und ohne Akzente.
    pub text: &'a str,
}

/// Nur für Tests: schreibt einen Volltextindex so, wie libzim ihn anlegt
/// (Glass, eine Datei) nach `out_file`. `work_dir` muss leer sein oder fehlen.
pub fn build_test_index(
    work_dir: &Path,
    out_file: &Path,
    language: &str,
    stemmer: &str,
    docs: &[TestDoc<'_>],
) -> Result<(), Error> {
    #[cfg(funkloch_xapian_fehlt)]
    {
        let _ = (work_dir, out_file, language, stemmer, docs);
        Err(Error::Unavailable)
    }
    #[cfg(not(funkloch_xapian_fehlt))]
    {
        let path = |p: &Path| cstring(&p.to_string_lossy());
        let (w, o, l, s) = (
            path(work_dir),
            path(out_file),
            cstring(language),
            cstring(stemmer),
        );
        let data: Vec<_> = docs.iter().map(|d| cstring(d.data)).collect();
        let title: Vec<_> = docs.iter().map(|d| cstring(d.title)).collect();
        let text: Vec<_> = docs.iter().map(|d| cstring(d.text)).collect();
        let ptrs = |v: &[std::ffi::CString]| v.iter().map(|c| c.as_ptr()).collect::<Vec<_>>();
        let (dp, tp, xp) = (ptrs(&data), ptrs(&title), ptrs(&text));
        let mut err = std::ptr::null_mut();
        // SAFETY: alle Zeiger gültig, solange die Vektoren leben.
        let rc = unsafe {
            ffi::fx_build_test_index(
                w.as_ptr(),
                o.as_ptr(),
                l.as_ptr(),
                s.as_ptr(),
                dp.as_ptr(),
                tp.as_ptr(),
                xp.as_ptr(),
                docs.len(),
                &mut err,
            )
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(take_err(err))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_rejects_truncated() {
        let mut b = Vec::new();
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&7u64.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(b"abc");
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&8u32.to_le_bytes());
        b.extend_from_slice(b"C/Berlin");
        b.extend_from_slice(&1.5f64.to_bits().to_le_bytes());
        b.extend_from_slice(&42u32.to_le_bytes());
        let m = parse_matches(&b).unwrap();
        assert!(m.partial);
        assert_eq!(m.estimate, 7);
        assert_eq!(m.terms, vec!["abc"]);
        assert_eq!(m.hits[0].data, "C/Berlin");
        assert_eq!(m.hits[0].percent, 42);
        for cut in 0..b.len() {
            assert!(parse_matches(&b[..cut]).is_none());
        }
    }

    #[test]
    fn test_index_roundtrip() {
        if !AVAILABLE {
            eprintln!("Xapian nicht eingebaut – Test übersprungen");
            return;
        }
        let dir = std::env::temp_dir().join(format!("fx-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("index.glass");
        build_test_index(
            &dir.join("work"),
            &out,
            "deu",
            "de",
            &[
                TestDoc {
                    data: "C/Paris",
                    title: "Paris",
                    text: "paris ist die hauptstadt von frankreich",
                },
                TestDoc {
                    data: "C/Berlin",
                    title: "Berlin",
                    text: "berlin ist die hauptstadt von deutschland",
                },
            ],
        )
        .unwrap();
        // Mit Vorspann, wie im ZIM-Archiv.
        let mut bytes = vec![0xAAu8; 1000];
        bytes.extend(std::fs::read(&out).unwrap());
        let embedded = dir.join("embedded.bin");
        std::fs::write(&embedded, &bytes).unwrap();
        let mut idx = Index::open(File::open(&embedded).unwrap(), 1000).unwrap();
        assert_eq!(idx.doc_count().unwrap(), 2);
        assert_eq!(idx.metadata("language").unwrap(), "deu");
        assert_eq!(idx.metadata("fehlt").unwrap(), "");
        assert!(idx.set_stemmer("de").unwrap());
        let m = idx
            .search("hauptstadte frankreichs", 0, 10, Duration::from_secs(1))
            .unwrap();
        assert!(!m.partial);
        assert_eq!(m.hits.len(), 1);
        assert_eq!(m.hits[0].data, "C/Paris");
        let m = idx
            .search("hauptstadt spanien", 0, 10, Duration::from_secs(1))
            .unwrap();
        assert!(m.partial);
        assert_eq!(m.hits.len(), 2);
        // Sonderzeichen sind keine Abfragesyntax.
        let m = idx
            .search("\"(paris OR -berlin* ", 0, 10, Duration::from_secs(1))
            .unwrap();
        assert!(!m.hits.is_empty());
        assert!(!idx.set_stemmer("klingonisch").unwrap());
        // Kein Index an dieser Stelle → Fehler, keine Panik.
        assert!(Index::open(File::open(&embedded).unwrap(), 10).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
