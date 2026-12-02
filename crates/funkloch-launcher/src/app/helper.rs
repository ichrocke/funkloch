//! Helfer-Module (`uses` in `module.toml`, FUNKLOCH.md §6): Ein Modul kann
//! ein anderes mitnutzen, etwa die KI das Wiki zum Nachschlagen. Läuft der
//! Helfer beim Start, hängt der Launcher `<option> <ready-Adresse>` an.
//!
//! Startet oder stoppt der Helfer später, läuft das Modul unverändert weiter
//! (ein Neustart der KI lädt das Sprachmodell neu und wäre teuer). Die
//! Bibliothekszeile sagt, woran es ist; der Info-Bereich bietet bei Bedarf
//! „Neu starten“ an.
//!
//! Leichte Helfer (`launch::start_alongside`, z. B. Funkloch Sprache für den
//! Übersetzer) startet der Launcher beim Start des Moduls ohne Browserfenster
//! mit, wenn sie installiert sind und Pakete haben: erst den Helfer, nach
//! seiner `ready`-Zeile (oder seinem Scheitern) das Modul.

use std::collections::{HashMap, HashSet};

use eframe::egui;
use funkloch_core::i18n::Arg;
use funkloch_core::launch::{self, LaunchPlan};
use funkloch_core::manifest::Helper;
use funkloch_core::state::InstalledModule;

use super::{FunklochApp, LibraryActions};
use crate::modules::ModState;
use crate::style;

/// Modul-ID des Wiki (für die besonderen Texte „Wikipedia“).
const WIKI: &str = "funkloch-wiki";

/// Gemerkte Helfer-Angaben.
#[derive(Default)]
pub(super) struct HelperState {
    /// Helfer je installiertem Modul (aus `module.toml` bzw. eingebaut).
    declared: HashMap<String, Vec<Helper>>,
    /// Womit ein laufendes Modul gestartet wurde: Modul → (Helfer → Adresse).
    coupled: HashMap<String, HashMap<String, String>>,
    /// Mitgestartete Helfer, auf die Module warten: Helfer → Module.
    waiting: HashMap<String, Vec<String>>,
    /// Ohne Browserfenster mitgestartete Helfer (bis zu ihrer ready-Zeile).
    silent: HashSet<String>,
}

/// Wie ein laufendes Modul zu einem installierten Helfer steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Link {
    /// Der Helfer lief beim Start und läuft noch unter derselben Adresse.
    Using,
    /// Der Helfer läuft nicht.
    Missing,
    /// Der Helfer läuft, aber das Modul wurde ohne ihn (oder mit einer
    /// anderen Adresse) gestartet: erst ein Neustart koppelt sie.
    Restart,
}

impl FunklochApp {
    /// Helfer-Angaben der installierten Module neu lesen (nach Installation/Entfernen).
    pub(super) fn refresh_helpers(&mut self) {
        let Some(installer) = &self.installer else {
            return;
        };
        self.helpers.declared = self
            .state
            .modules
            .values()
            .map(|m| (m.id.clone(), launch::installed_helpers(installer.data(), m)))
            .filter(|(_, h)| !h.is_empty())
            .collect();
    }

    /// Startet ein Modul auf Knopfdruck: leichte Helfer, die es nutzt und die
    /// noch nicht laufen, zuerst (ohne Browserfenster); das Modul folgt, sobald
    /// sie bereit oder gescheitert sind ([`Self::helper_settled`]).
    pub(super) fn start_module_with_helpers(&mut self, id: &str) {
        let mut wait = false;
        let declared = self.helpers.declared.get(id).cloned().unwrap_or_default();
        for h in declared {
            let Some(hm) = self.state.modules.get(&h.module) else {
                continue;
            };
            if !launch::start_alongside(hm, self.state.packs.values()) {
                continue;
            }
            match self.runner.state(&h.module) {
                None => {
                    self.helpers.silent.insert(h.module.clone());
                    self.start_module(&h.module);
                    if self.runner.state(&h.module).is_none() {
                        self.helpers.silent.remove(&h.module);
                        continue;
                    }
                }
                // Startet schon für ein anderes Modul: mitwarten.
                Some(ModState::Starting) if self.helpers.waiting.contains_key(&h.module) => {}
                _ => continue,
            }
            let w = self.helpers.waiting.entry(h.module.clone()).or_default();
            if !w.iter().any(|m| m == id) {
                w.push(id.to_string());
            }
            wait = true;
        }
        if !wait {
            self.start_module(id);
        }
    }

    /// Ein Helfer ist bereit, gescheitert oder beendet: Module, die auf ihn
    /// warten, jetzt starten (mit ihm, falls er läuft).
    pub(super) fn helper_settled(&mut self, helper: &str) {
        let Some(modules) = self.helpers.waiting.remove(helper) else {
            return;
        };
        for m in modules {
            let still_waiting = self.helpers.waiting.values().any(|v| v.contains(&m));
            if !still_waiting && self.runner.state(&m).is_none() {
                self.start_module(&m);
            }
        }
    }

    /// Wurde das Modul als Helfer ohne Browserfenster gestartet? (Einmalig.)
    pub(super) fn helper_started_silently(&mut self, id: &str) -> bool {
        self.helpers.silent.remove(id)
    }

    /// Hängt dem Plan die Adressen der gerade laufenden Helfer an und merkt sich,
    /// womit das Modul gekoppelt ist.
    pub(super) fn couple_helpers(&mut self, id: &str, mut plan: LaunchPlan) -> LaunchPlan {
        let mut coupled = HashMap::new();
        for h in self.helpers.declared.get(id).into_iter().flatten() {
            if let Some(ModState::Running(p)) = self.runner.state(&h.module) {
                plan = plan.with_helper(&h.arg, p.url());
                coupled.insert(h.module.clone(), p.url().to_string());
            }
        }
        self.helpers.coupled.insert(id.to_string(), coupled);
        plan
    }

    /// Stand der Helfer eines laufenden Moduls (nur installierte Helfer).
    pub(super) fn helper_links(&self, id: &str) -> Vec<(String, Link)> {
        let mine = self.helpers.coupled.get(id);
        self.helpers
            .declared
            .get(id)
            .into_iter()
            .flatten()
            .filter(|h| self.state.modules.contains_key(&h.module))
            .map(|h| {
                let link = match self.runner.state(&h.module) {
                    Some(ModState::Running(p)) => {
                        if mine.and_then(|c| c.get(&h.module)).map(String::as_str) == Some(p.url())
                        {
                            Link::Using
                        } else {
                            Link::Restart
                        }
                    }
                    _ => Link::Missing,
                };
                (h.module.clone(), link)
            })
            .collect()
    }

    /// Text zu einem Helfer: besondere Texte für das Wiki („Wikipedia“), sonst allgemeine.
    fn helper_text(&self, kind: &str, helper: &str, module: &str) -> String {
        if helper == WIKI {
            return self.loc.tr(&format!("helper-wiki-{kind}"));
        }
        self.loc.tr_args(
            &format!("helper-{kind}"),
            &[
                ("helper", Arg::from(self.module_label(helper))),
                ("name", Arg::from(self.module_label(module))),
            ],
        )
    }

    /// Kurzer Hinweis für die Bibliothekszeile eines laufenden Moduls.
    pub(super) fn helper_hint(&self, id: &str) -> Option<String> {
        let links = self.helper_links(id);
        // Fehlt ein Helfer, ist das wichtiger als ein laufender.
        let (helper, link) = links
            .iter()
            .find(|(_, l)| *l == Link::Missing)
            .or_else(|| links.first())?;
        Some(match link {
            Link::Using => self.helper_text("using", helper, id),
            Link::Missing => self.helper_text("missing", helper, id),
            // Der Neustart steht im Info-Bereich; die Zeile nennt den Zustand.
            Link::Restart => self.helper_text("restart", helper, id),
        })
    }

    /// Info-Bereich eines laufenden Moduls: Schaltfläche „Neu starten, um … zu nutzen“.
    pub(super) fn helper_restart_buttons(
        &self,
        ui: &mut egui::Ui,
        m: &InstalledModule,
        acts: &mut LibraryActions,
    ) {
        let Some((helper, _)) = self
            .helper_links(&m.id)
            .into_iter()
            .find(|(_, l)| *l == Link::Restart)
        else {
            return;
        };
        ui.add(
            egui::Label::new(style::note(self.helper_text(
                "restart-note",
                &helper,
                &m.id,
            )))
            .wrap(),
        );
        if style::secondary(ui, true, &self.helper_text("restart", &helper, &m.id)).clicked() {
            acts.restart = Some(m.id.clone());
        }
    }

    /// Das Modul mit der jetzt gewünschten Befehlszeile neu starten.
    pub(super) fn restart_module(&mut self, id: &str) {
        let (Some(Ok(plan)), Some(ctx)) = (self.module_plan(id), self.ctx.clone()) else {
            return;
        };
        self.runner.restart(plan, ctx);
    }
}
