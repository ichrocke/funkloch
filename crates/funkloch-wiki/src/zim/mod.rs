//! Eigener, schlanker Leser für ZIM-Archive (openZIM-Format, z. B. Kiwix-Wikipedia).
//!
//! Warum selbst geschrieben? Siehe `docs/zim.md`: libzim und Xapian sind GPL,
//! die übrigen Rust-Crates sind GPL oder hängen an C-Bibliotheken.
//!
//! Unterstützt:
//! - Header v5 und v6 (alle Unterversionen), Namensräume alt (`A`, `I`, `M`, `-`)
//!   und neu (`C`, `M`, `W`, `X`, ab v6.1)
//! - Cluster unkomprimiert, zlib, xz/LZMA2 und zstd, auch „extended“ (64-Bit-Offsets)
//! - Weiterleitungen, Hauptseite, MIME-Typen, Metadaten (`M/…`)
//! - Titelindex: `X/listing/titleOrdered/v1` (nur Artikel) oder der alte
//!   Index aus dem Header
//!
//! Robust gegen kaputte Dateien: Alle Positionen und Längen aus der Datei
//! werden geprüft, bevor sie benutzt werden; es gibt keine Allokation, deren
//! Größe ungeprüft aus der Datei stammt (Obergrenzen siehe Konstanten).
//! Die Datei wird nie ganz geladen, nur die gerade benötigten Teile.

mod cluster;
mod error;
pub mod io;
mod title;

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub use cluster::{CACHE_BYTES, CACHE_ENTRIES, MAX_CLUSTER_BYTES};
pub use error::{Result, ZimError};
pub use title::{SearchHit, MAX_SEARCH_RESULTS};

use cluster::{blob_range, decompress, parse_info, Cache, Compression};
use io::{read_exact_at, FileSlice, SharedSlice};

/// Kennung am Dateianfang („ZIM\x04“).
pub const MAGIC: u32 = 0x044D_495A;
/// Länge des Headers.
pub const HEADER_LEN: u64 = 80;
/// Kein Eintrag (z. B. keine Hauptseite).
pub const NO_ENTRY: u32 = u32::MAX;
/// Größte erlaubte Länge eines Verzeichniseintrags (Pfad + Titel).
const MAX_DIRENT_BYTES: usize = 64 * 1024;
/// Größte Länge der MIME-Typ-Liste.
const MAX_MIME_LIST_BYTES: usize = 64 * 1024;
/// Größte Länge eines Metadatums, das als Text gelesen wird.
const MAX_METADATA_BYTES: usize = 256 * 1024;
/// Höchstzahl verketteter Weiterleitungen.
const MAX_REDIRECTS: usize = 16;

/// MIME-Kennung einer Weiterleitung.
const MIME_REDIRECT: u16 = 0xFFFF;
/// Veraltet: Linkziel.
const MIME_LINKTARGET: u16 = 0xFFFE;
/// Veraltet: gelöschter Eintrag.
const MIME_DELETED: u16 = 0xFFFD;

/// Die festen 80 Bytes am Dateianfang.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    /// Hauptversion (5 oder 6).
    pub major: u16,
    /// Unterversion (ab 6.1 neue Namensräume).
    pub minor: u16,
    /// Eindeutige Kennung des Archivs.
    pub uuid: [u8; 16],
    /// Anzahl der Verzeichniseinträge.
    pub entry_count: u32,
    /// Anzahl der Cluster.
    pub cluster_count: u32,
    /// Position der nach Pfad sortierten Zeigerliste.
    pub path_ptr_pos: u64,
    /// Position der nach Titel sortierten Liste (`u64::MAX` = keine).
    pub title_ptr_pos: u64,
    /// Position der Cluster-Zeigerliste.
    pub cluster_ptr_pos: u64,
    /// Position der MIME-Typ-Liste.
    pub mime_list_pos: u64,
    /// Index der Hauptseite ([`NO_ENTRY`] = keine).
    pub main_page: u32,
    /// Veraltet.
    pub layout_page: u32,
    /// Position der MD5-Prüfsumme (= Ende der Daten).
    pub checksum_pos: u64,
}

impl Header {
    /// Liest den Header aus 80 Bytes.
    pub fn parse(b: &[u8; HEADER_LEN as usize]) -> Result<Self> {
        let u16_at = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
        let u32_at = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let u64_at = |o: usize| {
            let mut a = [0u8; 8];
            a.copy_from_slice(&b[o..o + 8]);
            u64::from_le_bytes(a)
        };
        if u32_at(0) != MAGIC {
            return Err(ZimError::NotZim);
        }
        let major = u16_at(4);
        if major != 5 && major != 6 {
            return Err(ZimError::UnsupportedVersion(major));
        }
        let mut uuid = [0u8; 16];
        uuid.copy_from_slice(&b[8..24]);
        Ok(Self {
            major,
            minor: u16_at(6),
            uuid,
            entry_count: u32_at(24),
            cluster_count: u32_at(28),
            path_ptr_pos: u64_at(32),
            title_ptr_pos: u64_at(40),
            cluster_ptr_pos: u64_at(48),
            mime_list_pos: u64_at(56),
            main_page: u32_at(64),
            layout_page: u32_at(68),
            checksum_pos: u64_at(72),
        })
    }

    /// Neue Namensräume (`C` für alle Inhalte) ab Version 6.1.
    pub fn new_namespaces(&self) -> bool {
        self.major >= 6 && self.minor >= 1
    }
}

/// Art eines Verzeichniseintrags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Inhalt in Cluster `cluster`, Blob `blob`.
    Content {
        /// Cluster-Nummer.
        cluster: u32,
        /// Blob-Nummer im Cluster.
        blob: u32,
    },
    /// Weiterleitung auf den Eintrag mit diesem Index.
    Redirect(u32),
    /// Veralteter oder gelöschter Eintrag ohne Inhalt.
    Nothing,
}

/// Ein Verzeichniseintrag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirent {
    /// Index in der Pfadliste.
    pub index: u32,
    /// Index in der MIME-Liste (bzw. Sonderwert).
    pub mime: u16,
    /// Namensraum (z. B. `b'C'`).
    pub namespace: u8,
    /// Pfad innerhalb des Namensraums.
    pub path: String,
    /// Titel (leer im Archiv → gleich dem Pfad).
    pub title: String,
    /// Inhalt oder Weiterleitung.
    pub target: Target,
}

impl Dirent {
    /// Ist das eine Weiterleitung?
    pub fn is_redirect(&self) -> bool {
        matches!(self.target, Target::Redirect(_))
    }
}

/// Inhalt eines Eintrags: im Speicher (aus einem entpackten Cluster) oder
/// als Bereich der Datei (unkomprimierter Cluster, z. B. Bilder und Videos).
#[derive(Clone)]
pub enum Blob {
    /// Teil eines entpackten Clusters.
    Memory {
        /// Entpackte Cluster-Daten.
        data: Arc<Vec<u8>>,
        /// Anfang.
        start: usize,
        /// Ende (exklusiv).
        end: usize,
    },
    /// Bereich der Archivdatei.
    File {
        /// Die Datei.
        file: Arc<File>,
        /// Anfang.
        start: u64,
        /// Länge.
        len: u64,
    },
}

impl Blob {
    /// Länge in Bytes.
    pub fn len(&self) -> u64 {
        match self {
            Blob::Memory { start, end, .. } => (end - start) as u64,
            Blob::File { len, .. } => *len,
        }
    }

    /// Leer?
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Lesbarer Teilbereich `[from, to)` (relativ zum Blob, wird begrenzt).
    pub fn reader(&self, from: u64, to: u64) -> Box<dyn std::io::Read + Send> {
        let len = self.len();
        let (from, to) = (from.min(len), to.min(len).max(from.min(len)));
        match self {
            Blob::Memory { data, start, .. } => Box::new(SharedSlice::new(
                data.clone(),
                start + from as usize,
                start + to as usize,
            )),
            Blob::File { file, start, .. } => {
                Box::new(FileSlice::new(file.clone(), start + from, start + to))
            }
        }
    }

    /// Ganzer Inhalt, höchstens `limit` Bytes (sonst Fehler).
    pub fn to_vec(&self, limit: usize) -> Result<Vec<u8>> {
        if self.len() > limit as u64 {
            return Err(ZimError::corrupt("entry too large"));
        }
        let mut out = Vec::with_capacity(self.len() as usize);
        std::io::Read::read_to_end(&mut self.reader(0, self.len()), &mut out)?;
        Ok(out)
    }
}

/// Wo die nach Titel sortierte Liste liegt.
#[derive(Clone)]
enum TitleList {
    /// `u32`-Indizes in der Datei.
    File { start: u64, count: u32 },
    /// `u32`-Indizes im Speicher (aus einem komprimierten Cluster).
    Memory {
        data: Arc<Vec<u8>>,
        start: usize,
        count: u32,
    },
}

/// Ein geöffnetes ZIM-Archiv. Kann von mehreren Threads gleichzeitig benutzt werden.
pub struct Archive {
    path: PathBuf,
    file: Arc<File>,
    size: u64,
    header: Header,
    mimes: Vec<String>,
    cache: Mutex<Cache>,
    titles: Option<TitleList>,
    /// Nur Artikel (`titleOrdered/v1`) statt aller Einträge.
    titles_articles_only: bool,
}

impl std::fmt::Debug for Archive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Archive")
            .field("path", &self.path)
            .field("header", &self.header)
            .finish()
    }
}

impl Archive {
    /// Öffnet ein Archiv und prüft Header, Listen und Grenzen.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let file = File::open(&path)?;
        let size = file.metadata()?.len();
        if size < HEADER_LEN {
            return Err(ZimError::corrupt("file is smaller than the header"));
        }
        let mut hb = [0u8; HEADER_LEN as usize];
        read_exact_at(&file, &mut hb, 0)?;
        let header = Header::parse(&hb)?;

        let fits = |pos: u64, count: u32, width: u64| {
            pos >= HEADER_LEN
                && pos
                    .checked_add(u64::from(count) * width)
                    .is_some_and(|end| end <= size)
        };
        if !fits(header.path_ptr_pos, header.entry_count, 8) {
            return Err(ZimError::corrupt("path pointer list out of bounds"));
        }
        if !fits(header.cluster_ptr_pos, header.cluster_count, 8) {
            return Err(ZimError::corrupt("cluster pointer list out of bounds"));
        }
        if header.checksum_pos < HEADER_LEN || header.checksum_pos > size {
            return Err(ZimError::corrupt("checksum position out of bounds"));
        }
        if header.mime_list_pos < HEADER_LEN || header.mime_list_pos >= size {
            return Err(ZimError::corrupt("MIME list position out of bounds"));
        }
        if header.main_page != NO_ENTRY && header.main_page >= header.entry_count {
            return Err(ZimError::corrupt("main page index out of range"));
        }
        let mimes = read_mime_list(&file, header.mime_list_pos, size)?;

        let mut archive = Self {
            path,
            file: Arc::new(file),
            size,
            header,
            mimes,
            cache: Mutex::new(Cache::default()),
            titles: None,
            titles_articles_only: false,
        };
        archive.check_first_pointers()?;
        archive.setup_title_list()?;
        Ok(archive)
    }

    /// Prüft stichprobenartig die ersten/letzten Zeiger, damit grob
    /// beschädigte Dateien gleich beim Öffnen auffallen.
    fn check_first_pointers(&self) -> Result<()> {
        let n = self.header.entry_count;
        if n > 0 {
            self.dirent(0)?;
            self.dirent(n - 1)?;
        }
        if self.header.cluster_count > 0 {
            self.cluster_bounds(0)?;
            self.cluster_bounds(self.header.cluster_count - 1)?;
        }
        if self.header.title_ptr_pos != u64::MAX && n > 0 {
            for i in [0, n - 1] {
                let idx = self.read_u32(self.header.title_ptr_pos + u64::from(i) * 4)?;
                if idx >= n {
                    return Err(ZimError::corrupt("title index entry out of range"));
                }
            }
        }
        Ok(())
    }

    /// Bestimmt den Titelindex: bevorzugt nur Artikel (`v1`), sonst den alten Index.
    fn setup_title_list(&mut self) -> Result<()> {
        let n = self.header.entry_count;
        for (name, articles_only) in [
            ("listing/titleOrdered/v1", true),
            ("listing/titleOrdered/v0", false),
        ] {
            let Some(idx) = self.find(b'X', name)? else {
                continue;
            };
            let d = self.dirent(idx)?;
            let Target::Content { cluster, blob } = d.target else {
                continue;
            };
            let blob = self.blob(cluster, blob)?;
            let count = blob.len() / 4;
            if count > u64::from(n) {
                return Err(ZimError::corrupt(
                    "title listing is larger than the archive",
                ));
            }
            self.titles = Some(match blob {
                Blob::File { start, .. } => TitleList::File {
                    start,
                    count: count as u32,
                },
                Blob::Memory { data, start, .. } => TitleList::Memory {
                    data,
                    start,
                    count: count as u32,
                },
            });
            self.titles_articles_only = articles_only;
            return Ok(());
        }
        if self.header.title_ptr_pos != u64::MAX {
            let ok = self.header.title_ptr_pos >= HEADER_LEN
                && self
                    .header
                    .title_ptr_pos
                    .checked_add(u64::from(n) * 4)
                    .is_some_and(|e| e <= self.size);
            if !ok {
                return Err(ZimError::corrupt("title pointer list out of bounds"));
            }
            self.titles = Some(TitleList::File {
                start: self.header.title_ptr_pos,
                count: n,
            });
        }
        Ok(())
    }

    // ------------------------------------------------------------------
    // Grundlagen

    /// Pfad der Datei.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Größe der Datei in Bytes.
    pub fn file_size(&self) -> u64 {
        self.size
    }

    /// Der Header.
    pub fn header(&self) -> &Header {
        &self.header
    }

    /// UUID als Hex-Text.
    pub fn uuid_hex(&self) -> String {
        self.header
            .uuid
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Namensraum der Artikel: `C` (neu) oder `A` (alt).
    pub fn content_namespace(&self) -> u8 {
        if self.header.new_namespaces() {
            b'C'
        } else {
            b'A'
        }
    }

    /// Anzahl der Einträge.
    pub fn entry_count(&self) -> u32 {
        self.header.entry_count
    }

    /// MIME-Typ eines Eintrags (leer bei Weiterleitungen).
    pub fn mime(&self, d: &Dirent) -> &str {
        self.mimes
            .get(usize::from(d.mime))
            .map(String::as_str)
            .unwrap_or("")
    }

    fn read_u32(&self, pos: u64) -> Result<u32> {
        let mut b = [0u8; 4];
        read_exact_at(&self.file, &mut b, pos)?;
        Ok(u32::from_le_bytes(b))
    }

    fn read_u64(&self, pos: u64) -> Result<u64> {
        let mut b = [0u8; 8];
        read_exact_at(&self.file, &mut b, pos)?;
        Ok(u64::from_le_bytes(b))
    }

    /// Liest bis zu `len` Bytes ab `pos` (am Dateiende weniger).
    fn read_up_to(&self, pos: u64, len: usize) -> Result<Vec<u8>> {
        if pos >= self.size {
            return Err(ZimError::corrupt("read beyond end of file"));
        }
        let len = (len as u64).min(self.size - pos) as usize;
        let mut buf = vec![0u8; len];
        read_exact_at(&self.file, &mut buf, pos)?;
        Ok(buf)
    }

    // ------------------------------------------------------------------
    // Verzeichnis

    /// Liest den Verzeichniseintrag Nummer `index` (Pfadreihenfolge).
    pub fn dirent(&self, index: u32) -> Result<Dirent> {
        if index >= self.header.entry_count {
            return Err(ZimError::corrupt(format!("entry {index} out of range")));
        }
        let pos = self.read_u64(self.header.path_ptr_pos + u64::from(index) * 8)?;
        if pos < HEADER_LEN || pos >= self.size {
            return Err(ZimError::corrupt(format!(
                "entry {index} pointer out of bounds"
            )));
        }
        let mut want = 512usize;
        loop {
            let buf = self.read_up_to(pos, want)?;
            match parse_dirent(&buf, index)? {
                Some(d) => {
                    if let Target::Redirect(t) = d.target {
                        if t >= self.header.entry_count {
                            return Err(ZimError::corrupt("redirect target out of range"));
                        }
                    }
                    return Ok(d);
                }
                None if buf.len() == want && want < MAX_DIRENT_BYTES => {
                    want = (want * 4).min(MAX_DIRENT_BYTES);
                }
                None => return Err(ZimError::corrupt(format!("entry {index} is truncated"))),
            }
        }
    }

    /// Sucht einen Eintrag nach Namensraum und Pfad (binäre Suche).
    pub fn find(&self, namespace: u8, path: &str) -> Result<Option<u32>> {
        let key = (namespace, path.as_bytes());
        let (mut lo, mut hi) = (0u32, self.header.entry_count);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let d = self.dirent(mid)?;
            match (d.namespace, d.path.as_bytes()).cmp(&key) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return Ok(Some(mid)),
            }
        }
        Ok(None)
    }

    /// Folgt Weiterleitungen bis zu einem Inhalt.
    pub fn resolve(&self, index: u32) -> Result<Dirent> {
        let mut d = self.dirent(index)?;
        for _ in 0..MAX_REDIRECTS {
            match d.target {
                Target::Redirect(t) => d = self.dirent(t)?,
                Target::Content { .. } => return Ok(d),
                Target::Nothing => return Err(ZimError::NotFound),
            }
        }
        Err(ZimError::corrupt("too many redirects"))
    }

    /// Die Hauptseite (Weiterleitungen aufgelöst), falls vorhanden.
    pub fn main_page(&self) -> Result<Option<Dirent>> {
        let idx = if self.header.main_page != NO_ENTRY {
            Some(self.header.main_page)
        } else {
            self.find(b'W', "mainPage")?
        };
        match idx {
            Some(i) => Ok(Some(self.resolve(i)?)),
            None => Ok(None),
        }
    }

    // ------------------------------------------------------------------
    // Inhalte

    /// Anfang und Ende eines Clusters in der Datei.
    fn cluster_bounds(&self, cluster: u32) -> Result<(u64, u64)> {
        if cluster >= self.header.cluster_count {
            return Err(ZimError::corrupt(format!("cluster {cluster} out of range")));
        }
        let start = self.read_u64(self.header.cluster_ptr_pos + u64::from(cluster) * 8)?;
        let end = if cluster + 1 < self.header.cluster_count {
            self.read_u64(self.header.cluster_ptr_pos + u64::from(cluster + 1) * 8)?
        } else {
            self.header.checksum_pos
        };
        if start < HEADER_LEN || start >= end || end > self.size {
            return Err(ZimError::corrupt(format!(
                "cluster {cluster} out of bounds"
            )));
        }
        Ok((start, end))
    }

    /// Inhalt von Blob `blob` in Cluster `cluster`.
    pub fn blob(&self, cluster: u32, blob: u32) -> Result<Blob> {
        let (start, end) = self.cluster_bounds(cluster)?;
        let mut info = [0u8; 1];
        read_exact_at(&self.file, &mut info, start)?;
        let (comp, extended) = parse_info(info[0])?;
        let data_start = start + 1;
        if comp == Compression::None {
            return self.uncompressed_blob(data_start, end, extended, blob);
        }
        let cached = self.cache.lock().ok().and_then(|mut c| c.get(cluster));
        let data = match cached {
            Some(d) => d,
            None => {
                let input = FileSlice::new(self.file.clone(), data_start, end);
                let d = Arc::new(decompress(comp, input)?);
                if let Ok(mut c) = self.cache.lock() {
                    c.put(cluster, d.clone());
                }
                d
            }
        };
        let (s, e) = blob_range(&data, extended, blob)?;
        Ok(Blob::Memory {
            data,
            start: s,
            end: e,
        })
    }

    /// Blob aus einem unkomprimierten Cluster – nur die Offsets werden gelesen.
    fn uncompressed_blob(
        &self,
        data_start: u64,
        end: u64,
        extended: bool,
        blob: u32,
    ) -> Result<Blob> {
        let size: u64 = if extended { 8 } else { 4 };
        let read_off = |i: u64| -> Result<u64> {
            let pos = data_start + i * size;
            if pos + size > end {
                return Err(ZimError::corrupt("blob offset outside of cluster"));
            }
            if extended {
                self.read_u64(pos)
            } else {
                self.read_u32(pos).map(u64::from)
            }
        };
        let first = read_off(0)?;
        let cluster_len = end - data_start;
        if first < size * 2 || first % size != 0 || first > cluster_len {
            return Err(ZimError::corrupt("invalid first blob offset"));
        }
        let count = first / size - 1;
        if u64::from(blob) >= count {
            return Err(ZimError::corrupt(format!("blob {blob} not in cluster")));
        }
        let s = read_off(u64::from(blob))?;
        let e = read_off(u64::from(blob) + 1)?;
        if s < first || e < s || e > cluster_len {
            return Err(ZimError::corrupt("blob offsets out of range"));
        }
        Ok(Blob::File {
            file: self.file.clone(),
            start: data_start + s,
            len: e - s,
        })
    }

    /// Inhalt eines Eintrags (Weiterleitungen werden nicht verfolgt).
    pub fn content(&self, d: &Dirent) -> Result<Blob> {
        match d.target {
            Target::Content { cluster, blob } => self.blob(cluster, blob),
            _ => Err(ZimError::NotFound),
        }
    }

    /// Metadatum `M/<name>` als Text (falls vorhanden und nicht zu groß).
    pub fn metadata(&self, name: &str) -> Option<String> {
        let idx = self.find(b'M', name).ok()??;
        let d = self.resolve(idx).ok()?;
        let bytes = self.content(&d).ok()?.to_vec(MAX_METADATA_BYTES).ok()?;
        let text = String::from_utf8_lossy(&bytes).trim().to_string();
        (!text.is_empty()).then_some(text)
    }

    /// Metadatum `M/<name>` als Bytes (z. B. das Symbol `Illustration_48x48@1`).
    pub fn metadata_bytes(&self, name: &str, limit: usize) -> Option<Vec<u8>> {
        let idx = self.find(b'M', name).ok()??;
        let d = self.resolve(idx).ok()?;
        self.content(&d).ok()?.to_vec(limit).ok()
    }

    /// Anzahl der Artikel: HTML-Seiten laut `M/Counter`, sonst die Länge des
    /// Artikel-Titelindex (der auch Weiterleitungen enthält).
    pub fn article_count(&self) -> Option<u64> {
        let from_counter = self.metadata("Counter").and_then(|counter| {
            let n: u64 = counter
                .split(';')
                .filter_map(|part| part.split_once('='))
                .filter(|(mime, _)| mime.trim().starts_with("text/html"))
                .filter_map(|(_, n)| n.trim().parse::<u64>().ok())
                .sum();
            (n > 0).then_some(n)
        });
        from_counter.or_else(|| {
            (self.titles_articles_only && self.title_count() > 0)
                .then(|| u64::from(self.title_count()))
        })
    }

    /// Eintrag Nummer `i` der Titelliste (Index in der Pfadliste).
    fn title_entry(&self, i: u32) -> Result<u32> {
        let idx = match self.titles.as_ref() {
            Some(TitleList::File { start, count }) if i < *count => {
                self.read_u32(start + u64::from(i) * 4)?
            }
            Some(TitleList::Memory { data, start, count }) if i < *count => {
                let at = start + i as usize * 4;
                let b = data
                    .get(at..at + 4)
                    .ok_or_else(|| ZimError::corrupt("title listing truncated"))?;
                u32::from_le_bytes([b[0], b[1], b[2], b[3]])
            }
            _ => return Err(ZimError::NotFound),
        };
        if idx >= self.header.entry_count {
            return Err(ZimError::corrupt("title index entry out of range"));
        }
        Ok(idx)
    }

    /// Länge der Titelliste.
    fn title_count(&self) -> u32 {
        match &self.titles {
            Some(TitleList::File { count, .. } | TitleList::Memory { count, .. }) => *count,
            None => 0,
        }
    }

    /// Gibt es einen Titelindex (für die Suche)?
    pub fn has_title_index(&self) -> bool {
        self.title_count() > 0
    }

    /// Ist der Eintrag ein Artikel (HTML im Artikel-Namensraum oder Weiterleitung dorthin)?
    pub fn is_article(&self, d: &Dirent) -> bool {
        d.namespace == self.content_namespace()
            && (d.is_redirect() || self.mime(d).starts_with("text/html"))
    }
}

/// Liest die MIME-Typ-Liste (nullterminierte Texte, Ende = leerer Text).
fn read_mime_list(file: &File, pos: u64, size: u64) -> Result<Vec<String>> {
    let len = (MAX_MIME_LIST_BYTES as u64).min(size - pos) as usize;
    let mut buf = vec![0u8; len];
    read_exact_at(file, &mut buf, pos)?;
    let mut out = Vec::new();
    let mut rest = &buf[..];
    loop {
        let Some(end) = rest.iter().position(|&b| b == 0) else {
            return Err(ZimError::corrupt("MIME list is not terminated"));
        };
        if end == 0 {
            break;
        }
        let s = std::str::from_utf8(&rest[..end])
            .map_err(|_| ZimError::corrupt("MIME type is not text"))?;
        if !s.bytes().all(|b| (0x20..0x7F).contains(&b)) {
            return Err(ZimError::corrupt("MIME type contains invalid characters"));
        }
        out.push(s.to_string());
        rest = &rest[end + 1..];
    }
    Ok(out)
}

/// Zerlegt einen Verzeichniseintrag. `Ok(None)` = Puffer zu kurz.
fn parse_dirent(b: &[u8], index: u32) -> Result<Option<Dirent>> {
    if b.len() < 8 {
        return Ok(None);
    }
    let mime = u16::from_le_bytes([b[0], b[1]]);
    let param_len = usize::from(b[2]);
    let namespace = b[3];
    let u32_at = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let (target, mut at) = match mime {
        MIME_REDIRECT => {
            if b.len() < 12 {
                return Ok(None);
            }
            (Target::Redirect(u32_at(8)), 12)
        }
        MIME_LINKTARGET | MIME_DELETED => (Target::Nothing, 8),
        _ => {
            if b.len() < 16 {
                return Ok(None);
            }
            (
                Target::Content {
                    cluster: u32_at(8),
                    blob: u32_at(12),
                },
                16,
            )
        }
    };
    let take_str = |at: &mut usize| -> Option<String> {
        let rest = b.get(*at..)?;
        let end = rest.iter().position(|&c| c == 0)?;
        let s = String::from_utf8_lossy(&rest[..end]).into_owned();
        *at += end + 1;
        Some(s)
    };
    let Some(path) = take_str(&mut at) else {
        return Ok(None);
    };
    let Some(title) = take_str(&mut at) else {
        return Ok(None);
    };
    if b.len() < at + param_len {
        return Ok(None);
    }
    let title = if title.is_empty() {
        path.clone()
    } else {
        title
    };
    Ok(Some(Dirent {
        index,
        mime,
        namespace,
        path,
        title,
        target,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirent_parsing() {
        let mut b = vec![2u8, 0, 0, b'C', 0, 0, 0, 0];
        b.extend_from_slice(&7u32.to_le_bytes());
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(b"Berlin\0\0");
        let d = parse_dirent(&b, 5).unwrap().unwrap();
        assert_eq!(d.path, "Berlin");
        assert_eq!(d.title, "Berlin");
        assert_eq!(
            d.target,
            Target::Content {
                cluster: 7,
                blob: 3
            }
        );
        // Abgeschnitten → None (mehr lesen), nicht Panik.
        for cut in 0..b.len() {
            assert!(parse_dirent(&b[..cut], 5).unwrap().is_none());
        }
        let mut r = vec![0xFF, 0xFF, 0, b'C', 0, 0, 0, 0];
        r.extend_from_slice(&9u32.to_le_bytes());
        r.extend_from_slice(b"BRD\0Bundesrepublik\0");
        let d = parse_dirent(&r, 1).unwrap().unwrap();
        assert_eq!(d.target, Target::Redirect(9));
        assert_eq!(d.title, "Bundesrepublik");
    }

    #[test]
    fn header_rejects_garbage() {
        let mut b = [0u8; 80];
        assert!(matches!(Header::parse(&b), Err(ZimError::NotZim)));
        b[..4].copy_from_slice(&MAGIC.to_le_bytes());
        b[4] = 4;
        assert!(matches!(
            Header::parse(&b),
            Err(ZimError::UnsupportedVersion(4))
        ));
        b[4] = 6;
        b[6] = 1;
        assert!(Header::parse(&b).unwrap().new_namespaces());
    }
}
