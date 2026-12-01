//! Dateien sicher auf die Platte bringen: erst unter einem vorläufigen Namen
//! (`….teil`) schreiben und festschreiben, dann umbenennen. Nach einem Abbruch
//! liegt entweder die alte oder die neue Datei da, nie eine halbe unter dem
//! richtigen Namen.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// Endung unfertiger Dateien. Sie enthalten nur verschlüsselte Daten.
pub const TEIL: &str = ".teil";

/// Pfad der vorläufigen Datei zu `ziel`.
pub fn teil_pfad(ziel: &Path) -> PathBuf {
    let mut name = ziel.file_name().unwrap_or_default().to_os_string();
    name.push(TEIL);
    ziel.with_file_name(name)
}

/// Legt eine Datei neu an (vorhandene wird geleert), unter Unix nur für den
/// Besitzer lesbar. Auf FAT/exFAT (USB-Stick) gibt es keine Rechte; der Schutz
/// kommt dort allein aus der Verschlüsselung.
pub fn neu_anlegen(pfad: &Path) -> io::Result<File> {
    let mut o = OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(pfad)
}

/// Legt einen Ordner an (unter Unix nur für den Besitzer zugänglich).
pub fn ordner_anlegen(pfad: &Path) -> io::Result<()> {
    fs::create_dir_all(pfad)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(pfad, fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

/// Ersetzt `ziel` atomar durch `daten`.
pub fn atomar_schreiben(ziel: &Path, daten: &[u8]) -> io::Result<()> {
    let teil = teil_pfad(ziel);
    let ergebnis = (|| {
        let mut f = neu_anlegen(&teil)?;
        f.write_all(daten)?;
        f.sync_all()
    })()
    .and_then(|()| fertigstellen(&teil, ziel));
    if ergebnis.is_err() {
        let _ = fs::remove_file(&teil);
    }
    ergebnis
}

/// Benennt eine fertig geschriebene, festgeschriebene `….teil`-Datei um.
pub fn fertigstellen(teil: &Path, ziel: &Path) -> io::Result<()> {
    umbenennen(teil, ziel)?;
    ordner_sync(ziel.parent().unwrap_or(Path::new(".")));
    Ok(())
}

/// Umbenennen mit kurzen Wiederholungen: Unter Windows halten Virenscanner
/// eine Datei manchmal kurz fest.
fn umbenennen(von: &Path, nach: &Path) -> io::Result<()> {
    let mut versuch = 0;
    loop {
        match fs::rename(von, nach) {
            Ok(()) => return Ok(()),
            Err(e) if versuch < 4 && e.kind() == io::ErrorKind::PermissionDenied => {
                versuch += 1;
                std::thread::sleep(std::time::Duration::from_millis(50 * versuch));
            }
            Err(e) => return Err(e),
        }
    }
}

/// Schreibt den Ordnereintrag fest (Unix; unter Windows nicht nötig/möglich).
pub fn ordner_sync(ordner: &Path) {
    #[cfg(unix)]
    if let Ok(d) = File::open(ordner) {
        let _ = d.sync_all();
    }
    #[cfg(not(unix))]
    let _ = ordner;
}

/// SHA-256 (hex) und Länge einer Datei, strömend gelesen.
pub fn datei_pruefsumme(pfad: &Path) -> io::Result<(String, u64)> {
    let mut f = File::open(pfad)?;
    let mut hash = Sha256::new();
    let mut puffer = vec![0u8; 64 * 1024];
    let mut laenge = 0u64;
    loop {
        let n = f.read(&mut puffer)?;
        if n == 0 {
            break;
        }
        hash.update(&puffer[..n]);
        laenge += n as u64;
    }
    Ok((hex::encode(hash.finalize()), laenge))
}

/// Schreiber, der nebenbei SHA-256 und Länge des Geschriebenen mitführt.
pub struct PruefSchreiber<W: Write> {
    innen: W,
    hash: Sha256,
    laenge: u64,
}

impl<W: Write> PruefSchreiber<W> {
    pub fn new(innen: W) -> Self {
        Self {
            innen,
            hash: Sha256::new(),
            laenge: 0,
        }
    }

    /// Gibt den inneren Schreiber, die Prüfsumme (hex) und die Länge zurück.
    pub fn fertig(self) -> (W, String, u64) {
        (self.innen, hex::encode(self.hash.finalize()), self.laenge)
    }
}

impl<W: Write> Write for PruefSchreiber<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.innen.write(buf)?;
        self.hash.update(&buf[..n]);
        self.laenge += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.innen.flush()
    }
}
