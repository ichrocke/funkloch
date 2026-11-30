//! Positionsbasiertes Lesen aus der Archivdatei.
//!
//! Kein `mmap` und kein gemeinsamer Dateizeiger: Jeder Zugriff nennt seine
//! Position selbst. So können mehrere Threads gleichzeitig lesen, und es
//! funktioniert unter Windows genauso wie unter Linux/macOS – auch bei
//! Dateien mit vielen Gigabyte.

use std::fs::File;
use std::io::{self, Read};
use std::sync::Arc;

/// Liest genau `buf.len()` Bytes ab `offset`.
pub fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        file.read_exact_at(buf, offset)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileExt;
        let mut done = 0usize;
        while done < buf.len() {
            match file.seek_read(&mut buf[done..], offset + done as u64) {
                Ok(0) => {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "failed to fill whole buffer",
                    ))
                }
                Ok(n) => done += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (file, buf, offset);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "positional reads are not supported on this platform",
        ))
    }
}

/// Liest einen Bereich der Datei als `Read` (z. B. für komprimierte Cluster
/// oder große, unkomprimierte Medien in einer HTTP-Antwort).
pub struct FileSlice {
    file: Arc<File>,
    pos: u64,
    end: u64,
}

impl FileSlice {
    /// Bereich `[start, end)`.
    pub fn new(file: Arc<File>, start: u64, end: u64) -> Self {
        Self {
            file,
            pos: start,
            end: end.max(start),
        }
    }
}

impl Read for FileSlice {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.end - self.pos;
        if left == 0 || buf.is_empty() {
            return Ok(0);
        }
        let n = (buf.len() as u64).min(left) as usize;
        read_exact_at(&self.file, &mut buf[..n], self.pos)?;
        self.pos += n as u64;
        Ok(n)
    }
}

/// Teilbereich eines Puffers im Speicher als `Read` (ohne Kopie).
pub struct SharedSlice {
    data: Arc<Vec<u8>>,
    pos: usize,
    end: usize,
}

impl SharedSlice {
    /// Bereich `[start, end)` von `data` (wird auf die Länge begrenzt).
    pub fn new(data: Arc<Vec<u8>>, start: usize, end: usize) -> Self {
        let end = end.min(data.len());
        Self {
            data,
            pos: start.min(end),
            end,
        }
    }
}

impl Read for SharedSlice {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = buf.len().min(self.end - self.pos);
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn slices_read_only_their_range() {
        let mut f = tempfile::tempfile().unwrap();
        f.write_all(b"0123456789").unwrap();
        let f = Arc::new(f);
        let mut out = String::new();
        FileSlice::new(f.clone(), 2, 6)
            .read_to_string(&mut out)
            .unwrap();
        assert_eq!(out, "2345");
        let mut buf = [0u8; 3];
        assert!(read_exact_at(&f, &mut buf, 8).is_err());

        let data = Arc::new(b"abcdef".to_vec());
        let mut out = String::new();
        SharedSlice::new(data, 1, 100)
            .read_to_string(&mut out)
            .unwrap();
        assert_eq!(out, "bcdef");
    }
}
