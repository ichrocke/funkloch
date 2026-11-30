//! Gestartete Module: Start im Hintergrund, Zustand, Beenden.
//!
//! Die Oberfläche blockiert nie: Starten (Warten auf die ready-Zeile) und
//! Beenden (bis zu drei Sekunden Gnadenfrist) laufen in eigenen Threads.

use std::collections::BTreeMap;
use std::sync::mpsc::{channel, Receiver, Sender};

use eframe::egui;
use funkloch_core::launch::{self, LaunchPlan, ModuleProcess};
use funkloch_core::Error;

/// Zustand eines Moduls.
pub enum ModState {
    /// Wartet auf die ready-Zeile.
    Starting,
    /// Läuft.
    Running(ModuleProcess),
}

/// Was beim Abfragen passiert ist.
pub enum ModEvent {
    /// Modul ist bereit (Adresse).
    Started { id: String, url: String },
    /// Start fehlgeschlagen.
    Failed { id: String, error: Error },
    /// Modul hat sich von selbst beendet.
    Exited { id: String },
}

/// Alle gestarteten Module.
pub struct Runner {
    mods: BTreeMap<String, ModState>,
    tx: Sender<(String, Result<ModuleProcess, Error>)>,
    rx: Receiver<(String, Result<ModuleProcess, Error>)>,
    stopping: Vec<std::thread::JoinHandle<()>>,
}

impl Default for Runner {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            mods: BTreeMap::new(),
            tx,
            rx,
            stopping: Vec::new(),
        }
    }
}

impl Runner {
    /// Startet ein Modul im Hintergrund.
    pub fn start(&mut self, plan: LaunchPlan, ctx: egui::Context) {
        if self.mods.contains_key(&plan.module) {
            return;
        }
        let id = plan.module.clone();
        self.mods.insert(id.clone(), ModState::Starting);
        let tx = self.tx.clone();
        let spawned = std::thread::Builder::new()
            .name(format!("start-{id}"))
            .spawn(move || {
                let result = launch::start(&plan, launch::READY_TIMEOUT);
                let _ = tx.send((plan.module.clone(), result));
                ctx.request_repaint();
            });
        if let Err(e) = spawned {
            let _ = self.tx.send((
                id.clone(),
                Err(Error::ModuleStartFailed {
                    module: id,
                    detail: e.to_string(),
                }),
            ));
        }
    }

    /// Startet ein laufendes Modul mit neuer Befehlszeile neu (für die
    /// Freigabe, wenn sich die Liste der Dienste ändert). Das alte wird im
    /// selben Hintergrund-Thread erst beendet – so ist der Port wieder frei,
    /// bevor das neue ihn belegt. Läuft es nicht, wird es einfach gestartet.
    pub fn restart(&mut self, plan: LaunchPlan, ctx: egui::Context) {
        let old = match self.mods.remove(&plan.module) {
            Some(ModState::Running(p)) => Some(p),
            Some(ModState::Starting) => {
                // Ein Start läuft schon: nicht doppelt starten.
                self.mods.insert(plan.module.clone(), ModState::Starting);
                return;
            }
            None => None,
        };
        let id = plan.module.clone();
        self.mods.insert(id.clone(), ModState::Starting);
        let tx = self.tx.clone();
        let spawned = std::thread::Builder::new()
            .name(format!("restart-{id}"))
            .spawn(move || {
                if let Some(mut p) = old {
                    p.stop();
                }
                let result = launch::start(&plan, launch::READY_TIMEOUT);
                let _ = tx.send((plan.module.clone(), result));
                ctx.request_repaint();
            });
        match spawned {
            // Wie ein Beenden verfolgen: `stop_all` wartet darauf.
            Ok(h) => self.stopping.push(h),
            Err(e) => {
                let _ = self.tx.send((
                    id.clone(),
                    Err(Error::ModuleStartFailed {
                        module: id,
                        detail: e.to_string(),
                    }),
                ));
            }
        }
    }

    /// Zustand eines Moduls.
    pub fn state(&self, id: &str) -> Option<&ModState> {
        self.mods.get(id)
    }

    /// Läuft irgendein Modul (oder startet gerade)?
    pub fn any_active(&self) -> bool {
        !self.mods.is_empty()
    }

    /// Ergebnisse abholen und beendete Module erkennen. Blockiert nicht.
    pub fn poll(&mut self) -> Vec<ModEvent> {
        let mut events = Vec::new();
        for (id, result) in self.rx.try_iter() {
            match result {
                Ok(p) => {
                    events.push(ModEvent::Started {
                        id: id.clone(),
                        url: p.url().to_string(),
                    });
                    self.mods.insert(id, ModState::Running(p));
                }
                Err(error) => {
                    self.mods.remove(&id);
                    events.push(ModEvent::Failed { id, error });
                }
            }
        }
        let exited: Vec<String> = self
            .mods
            .iter_mut()
            .filter_map(|(id, s)| match s {
                ModState::Running(p) => (!p.is_running()).then(|| id.clone()),
                ModState::Starting => None,
            })
            .collect();
        for id in exited {
            self.mods.remove(&id);
            events.push(ModEvent::Exited { id });
        }
        self.stopping.retain(|h| !h.is_finished());
        events
    }

    /// Beendet ein Modul im Hintergrund.
    pub fn stop(&mut self, id: &str) {
        if let Some(ModState::Running(mut p)) = self.mods.remove(id) {
            if let Ok(h) = std::thread::Builder::new()
                .name(format!("stop-{id}"))
                .spawn(move || p.stop())
            {
                self.stopping.push(h);
            }
        }
    }

    /// Beendet alle Module (beim Schließen des Launchers) und wartet darauf.
    pub fn stop_all(&mut self) {
        let ids: Vec<String> = self.mods.keys().cloned().collect();
        for id in ids {
            self.stop(&id);
        }
        for h in self.stopping.drain(..) {
            let _ = h.join();
        }
        // Was ein Neustart inzwischen gestartet hat, ebenfalls beenden.
        for (_, result) in self.rx.try_iter() {
            if let Ok(mut p) = result {
                p.stop();
            }
        }
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        self.stop_all();
    }
}
