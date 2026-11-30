//! Hintergrund-Thread für Installationen, damit die Oberfläche nie blockiert.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;
use funkloch_core::catalog::{CatalogLocation, ModuleEntry, PackEntry};
use funkloch_core::install::{Installer, Progress};
use funkloch_core::selfupdate::{self, ApplyOptions, Target, UpdateOffer};
use funkloch_core::Error;

/// Eigene Version (für die Selbstaktualisierung).
///
/// Normal die Version aus `Cargo.toml`. Lokale Testbuilds
/// (`scripts/test-release-mac.sh`) setzen beim Bauen `FUNKLOCH_VERSION_OVERRIDE`
/// auf z. B. `0.1.1.3` – größer als 0.1.1, kleiner als das nächste echte Release.
pub const VERSION: &str = match option_env!("FUNKLOCH_VERSION_OVERRIDE") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// Kennung des Update-Auftrags (kollidiert nicht mit Modul-IDs, die keine
/// Doppelpunkte enthalten dürfen).
pub const UPDATE_JOB_ID: &str = "funkloch:update";

/// Was getan werden soll.
#[derive(Debug, Clone)]
pub enum Task {
    InstallModule(CatalogLocation, Box<ModuleEntry>),
    InstallPack(CatalogLocation, Box<PackEntry>),
    RemoveModule(String),
    RemovePack(String),
    /// Den Launcher selbst aktualisieren.
    UpdateLauncher(Box<UpdateOffer>, Target),
}

/// Ein Auftrag mit Nummer und Anzeigename.
#[derive(Debug, Clone)]
pub struct Job {
    pub id: u64,
    pub label: String,
    pub task: Task,
}

impl Job {
    /// ID des Moduls/Pakets, um das es geht.
    pub fn target_id(&self) -> &str {
        match &self.task {
            Task::InstallModule(_, m) => &m.id,
            Task::InstallPack(_, p) => &p.id,
            Task::RemoveModule(id) | Task::RemovePack(id) => id,
            Task::UpdateLauncher(..) => UPDATE_JOB_ID,
        }
    }
}

/// Rückmeldungen aus dem Hintergrund.
#[derive(Debug)]
pub enum Event {
    Progress { id: u64, done: u64, total: u64 },
    Finished { id: u64 },
    Failed { id: u64, error: Error },
}

/// Verbindung zum Hintergrund-Thread.
pub struct Worker {
    tx: Sender<Job>,
    rx: Receiver<Event>,
    cancel: Arc<AtomicBool>,
}

struct Sink<'a> {
    id: u64,
    tx: &'a Sender<Event>,
    ctx: &'a egui::Context,
    cancel: &'a AtomicBool,
    last: Instant,
}

impl Progress for Sink<'_> {
    fn update(&mut self, done: u64, total: u64) {
        // Höchstens ~10 Meldungen pro Sekunde, damit die Oberfläche flüssig bleibt.
        if done == total || done == 0 || self.last.elapsed() >= Duration::from_millis(100) {
            self.last = Instant::now();
            let _ = self.tx.send(Event::Progress {
                id: self.id,
                done,
                total,
            });
            self.ctx.request_repaint();
        }
    }

    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

impl Worker {
    /// Startet den Hintergrund-Thread. Er endet, wenn der `Worker` verworfen wird.
    pub fn spawn(installer: Installer, ctx: egui::Context) -> std::io::Result<Self> {
        let (job_tx, job_rx) = channel::<Job>();
        let (ev_tx, ev_rx) = channel::<Event>();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_bg = Arc::clone(&cancel);
        std::thread::Builder::new()
            .name("funkloch-install".into())
            .spawn(move || {
                for job in job_rx {
                    cancel_bg.store(false, Ordering::Relaxed);
                    let mut sink = Sink {
                        id: job.id,
                        tx: &ev_tx,
                        ctx: &ctx,
                        cancel: &cancel_bg,
                        last: Instant::now(),
                    };
                    let result = match &job.task {
                        Task::InstallModule(loc, m) => {
                            installer.install_module(loc, m, &mut sink).map(|_| ())
                        }
                        Task::InstallPack(loc, p) => {
                            installer.install_pack(loc, p, &mut sink).map(|_| ())
                        }
                        Task::RemoveModule(id) => installer.uninstall_module(id),
                        Task::RemovePack(id) => installer.uninstall_pack(id),
                        Task::UpdateLauncher(offer, target) => selfupdate::apply(
                            &installer,
                            offer,
                            VERSION,
                            target,
                            ApplyOptions::default(),
                            &mut sink,
                        ),
                    };
                    let event = match result {
                        Ok(()) => Event::Finished { id: job.id },
                        Err(error) => Event::Failed { id: job.id, error },
                    };
                    let _ = ev_tx.send(event);
                    ctx.request_repaint();
                }
            })?;
        Ok(Self {
            tx: job_tx,
            rx: ev_rx,
            cancel,
        })
    }

    /// Auftrag an den Hintergrund-Thread geben.
    pub fn submit(&self, job: Job) -> bool {
        self.tx.send(job).is_ok()
    }

    /// Laufenden Auftrag abbrechen.
    pub fn cancel_current(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Neue Rückmeldungen abholen (blockiert nicht).
    pub fn poll(&self) -> Vec<Event> {
        self.rx.try_iter().collect()
    }
}
