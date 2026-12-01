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
    /// Wird gerade beendet (im Hintergrund). Wer es beenden ließ, während es
    /// noch startete, steht ebenfalls hier: das fertig gestartete Modul wird
    /// dann sofort wieder beendet.
    Stopping,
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
    done_tx: Sender<String>,
    done_rx: Receiver<String>,
    ctx: Option<egui::Context>,
}

impl Default for Runner {
    fn default() -> Self {
        let (tx, rx) = channel();
        let (done_tx, done_rx) = channel();
        Self {
            mods: BTreeMap::new(),
            tx,
            rx,
            stopping: Vec::new(),
            done_tx,
            done_rx,
            ctx: None,
        }
    }
}

impl Runner {
    /// Merkt sich den Zeichenkontext, damit fertig beendete Module sofort
    /// ein neues Bild auslösen.
    pub fn set_context(&mut self, ctx: &egui::Context) {
        if self.ctx.is_none() {
            self.ctx = Some(ctx.clone());
        }
    }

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
            Some(other @ (ModState::Starting | ModState::Stopping)) => {
                // Ein Start oder Ende läuft schon: nicht dazwischenfunken.
                self.mods.insert(plan.module.clone(), other);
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
        let results: Vec<_> = self.rx.try_iter().collect();
        for (id, result) in results {
            match result {
                // Inzwischen beenden lassen: das fertig gestartete Modul gleich wieder beenden.
                Ok(p) if matches!(self.mods.get(&id), Some(ModState::Stopping)) => {
                    self.finish_stop(&id, p);
                }
                Err(_) if matches!(self.mods.get(&id), Some(ModState::Stopping)) => {
                    self.mods.remove(&id);
                }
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
        for id in self.done_rx.try_iter().collect::<Vec<_>>() {
            if matches!(self.mods.get(&id), Some(ModState::Stopping)) {
                self.mods.remove(&id);
            }
        }
        let exited: Vec<String> = self
            .mods
            .iter_mut()
            .filter_map(|(id, s)| match s {
                ModState::Running(p) => (!p.is_running()).then(|| id.clone()),
                ModState::Starting | ModState::Stopping => None,
            })
            .collect();
        for id in exited {
            self.mods.remove(&id);
            events.push(ModEvent::Exited { id });
        }
        self.stopping.retain(|h| !h.is_finished());
        events
    }

    /// Beendet ein Modul im Hintergrund. Der Zustand wechselt sofort auf
    /// [`ModState::Stopping`] und verschwindet, sobald der Prozess weg ist.
    /// Startet das Modul noch, wird es nach dem Start sofort beendet.
    pub fn stop(&mut self, id: &str) {
        match self.mods.remove(id) {
            Some(ModState::Running(p)) => self.finish_stop(id, p),
            Some(ModState::Starting) => {
                self.mods.insert(id.to_string(), ModState::Stopping);
            }
            Some(ModState::Stopping) => {
                self.mods.insert(id.to_string(), ModState::Stopping);
            }
            None => {}
        }
    }

    /// Beendet den Prozess in einem eigenen Thread und meldet danach das Ende.
    fn finish_stop(&mut self, id: &str, mut p: ModuleProcess) {
        self.mods.insert(id.to_string(), ModState::Stopping);
        let done = self.done_tx.clone();
        let ctx = self.ctx.clone();
        let name = id.to_string();
        let spawned = std::thread::Builder::new()
            .name(format!("stop-{id}"))
            .spawn(move || {
                p.stop();
                let _ = done.send(name);
                if let Some(ctx) = ctx {
                    ctx.request_repaint();
                }
            });
        match spawned {
            Ok(h) => self.stopping.push(h),
            // Kein Thread: hier beenden lässt sich nicht mehr; Zustand aufräumen.
            Err(_) => {
                self.mods.remove(id);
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

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    /// Skript als Modul: meldet sich nach `delay` Sekunden, endet bei geschlossenem stdin.
    fn plan(dir: &std::path::Path, delay: &str) -> LaunchPlan {
        let script = dir.join("fake.sh");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\necho $$ > \"{}/pid\"\nsleep {delay}\n\
                 echo '{{\"event\":\"ready\",\"url\":\"http://127.0.0.1:4711/\"}}'\ncat >/dev/null\n",
                dir.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        LaunchPlan {
            module: "fake".into(),
            program: script,
            args: Vec::new(),
            working_dir: dir.to_path_buf(),
            env: Default::default(),
        }
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("funkloch-modtest-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn wait_until(r: &mut Runner, what: &str, mut ok: impl FnMut(&Runner) -> bool) {
        let t = Instant::now();
        while !ok(r) {
            assert!(t.elapsed() < Duration::from_secs(10), "{what}");
            r.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn alive(dir: &std::path::Path) -> bool {
        let pid = std::fs::read_to_string(dir.join("pid")).unwrap_or_default();
        std::process::Command::new("kill")
            .args(["-0", pid.trim()])
            .output()
            .is_ok_and(|o| o.status.success())
    }

    #[test]
    fn stop_shows_state_and_ends_process() {
        let tmp = scratch("stop");
        let mut r = Runner::default();
        for _ in 0..2 {
            r.start(plan(&tmp, "0"), egui::Context::default());
            wait_until(&mut r, "läuft", |r| {
                matches!(r.state("fake"), Some(ModState::Running(_)))
            });
            r.stop("fake");
            assert!(matches!(r.state("fake"), Some(ModState::Stopping)));
            wait_until(&mut r, "beendet", |r| r.state("fake").is_none());
            assert!(!alive(&tmp));
        }
    }

    #[test]
    fn stop_while_starting_leaves_nothing_behind() {
        let tmp = scratch("starting");
        let mut r = Runner::default();
        r.start(plan(&tmp, "1"), egui::Context::default());
        std::thread::sleep(Duration::from_millis(200));
        r.stop("fake");
        assert!(matches!(r.state("fake"), Some(ModState::Stopping)));
        wait_until(&mut r, "beendet", |r| r.state("fake").is_none());
        // Gleich danach neu starten ist möglich und läuft normal.
        r.start(plan(&tmp, "0"), egui::Context::default());
        wait_until(&mut r, "läuft", |r| {
            matches!(r.state("fake"), Some(ModState::Running(_)))
        });
        r.stop_all();
        assert!(!alive(&tmp));
    }
}
