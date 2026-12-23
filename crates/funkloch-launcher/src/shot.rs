//! Nur mit Cargo-Feature `screenshot`: Oberfläche ohne Bildschirmfreigabe als PNG rendern.
//!
//! `funkloch --debug-screenshot <datei.png> [--theme hell|dunkel] [--ansicht bibliothek|katalog|quellen|einstellungen|stick|bereit]
//! [--suche <text>] [--aufklappen|--zuklappen] [--info <kennung>]
//! [--groesse BxH] [--programm <modul-id>|alle|weitere] [--gruppe <name>] [--zustand bestaetigen|laden|meldung|fehler|fehler-mehrere|fehler-offen|laden-meldung|laden-fehler|update|modul|freigabe|freigabe-erklaerung|helfer|fat32|
//! stick-auswahl|stick-laeuft|stick-fertig|stick-gefunden|ueberfluessig|
//! sicherung-wiederherstellen|sicherung-gesichert|aufraeumen|aufraeumen-offen|aufraeumen-fragen|aufraeumen-fertig|
//! suche-treffer|suche-nicht-gestartet|suche-keine|suche-leer]`
//!
//! Rendert einige Bilder, holt das Bild über `ViewportCommand::Screenshot`,
//! speichert es und beendet das Programm. Das PNG schreiben wir selbst
//! (flate2 ist ohnehin im Kern; keine weitere Abhängigkeit).

use std::io::Write;
use std::path::PathBuf;

use eframe::egui::{self, ColorImage};
use funkloch_core::state::ThemeChoice;

/// Befehlszeilen-Angaben.
pub struct Args {
    pub path: PathBuf,
    pub theme: Option<ThemeChoice>,
    pub view: Option<String>,
    /// Suchbegriff im Katalog vorbelegen.
    pub search: Option<String>,
    /// `Some(true)`: alle Abschnitte auf, `Some(false)`: alle zu (ohne Suche).
    pub open: Option<bool>,
    /// Detailbereich dieser Kennung von Anfang an öffnen.
    pub info: Option<String>,
    /// Fenstergröße (Breite × Höhe in Punkten).
    pub size: Option<[f32; 2]>,
    /// Programm links wählen (Modul-ID, `alle` oder `weitere`).
    pub program: Option<String>,
    /// Diese Gruppe aufklappen (Name, z. B. `Bundesländer`).
    pub group: Option<String>,
    /// Vorgeführter Zustand: `bestaetigen`, `laden`, `meldung`, `update`, `modul`,
    /// `freigabe` (startet Wiki, Karte und Freigabe echt), `freigabe-erklaerung`.
    pub state: Option<String>,
}

/// Liest die Schalter; `None`, wenn `--debug-screenshot` fehlt.
pub fn parse(args: &[std::ffi::OsString]) -> Option<Args> {
    let mut it = args.iter().map(|a| a.to_string_lossy().into_owned());
    let (mut path, mut theme, mut view, mut search, mut open, mut info) =
        (None, None, None, None, None, None);
    let (mut size, mut state, mut program, mut group) = (None, None, None, None);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--debug-screenshot" => path = it.next().map(PathBuf::from),
            "--theme" => {
                theme = match it.next().as_deref() {
                    Some("hell") => Some(ThemeChoice::Light),
                    Some("dunkel") => Some(ThemeChoice::Dark),
                    _ => None,
                }
            }
            "--ansicht" => view = it.next(),
            "--suche" => search = it.next(),
            "--info" => info = it.next(),
            "--zustand" => state = it.next(),
            "--programm" => program = it.next(),
            "--gruppe" => group = it.next(),
            "--groesse" => {
                size = it.next().and_then(|v| {
                    let (w, h) = v.split_once('x')?;
                    Some([w.parse().ok()?, h.parse().ok()?])
                })
            }
            "--aufklappen" => open = Some(true),
            "--zuklappen" => open = Some(false),
            _ => {}
        }
    }
    path.map(|path| Args {
        path,
        theme,
        view,
        search,
        open,
        info,
        size,
        program,
        group,
        state,
    })
}

/// Zustand der Aufnahme.
pub struct Shot {
    path: PathBuf,
    frame: u32,
    held: u32,
    tx: std::sync::mpsc::Sender<std::sync::Arc<ColorImage>>,
    rx: std::sync::mpsc::Receiver<std::sync::Arc<ColorImage>>,
}

impl Shot {
    pub fn new(path: PathBuf) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        Self {
            path,
            frame: 0,
            held: 0,
            tx,
            rx,
        }
    }

    /// Noch nicht aufnehmen (der vorgeführte Zustand ist noch nicht fertig,
    /// z. B. weil Module starten). Nach 1500 Bildern wird trotzdem aufgenommen.
    pub fn hold(&mut self) {
        self.held += 1;
        if self.held < 1500 {
            self.frame = self.frame.min(5);
        }
    }

    /// Einmal pro Bild aufrufen.
    pub fn step(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        ctx.request_repaint();
        if self.frame == 12 {
            let tx = self.tx.clone();
            ctx.request_screenshot(move |img| {
                let _ = tx.send(img);
            });
        }
        if let Ok(image) = self.rx.try_recv() {
            match write_png(&self.path, &image) {
                Ok(()) => eprintln!("Bild gespeichert: {}", self.path.display()),
                Err(e) => eprintln!("Bild nicht gespeichert: {e}"),
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if self.frame > 300 {
            eprintln!("Kein Bild erhalten.");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
}

fn write_png(path: &std::path::Path, img: &ColorImage) -> std::io::Result<()> {
    let [w, h] = img.resolution();
    let mut raw = Vec::with_capacity((w * 4 + 1) * h);
    for row in img.pixels().chunks(w) {
        raw.push(0);
        for p in row {
            raw.extend_from_slice(&[p.r(), p.g(), p.b(), p.a()]);
        }
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    z.write_all(&raw)?;
    let compressed = z.finish()?;
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &compressed);
    chunk(&mut out, b"IEND", &[]);
    std::fs::write(path, out)
}
