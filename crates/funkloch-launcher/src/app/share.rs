//! Freigabe im Heimnetz: das Modul `funkloch-freigabe` starten, beenden und
//! mit der aktuellen Liste laufender Module neu starten; Anzeige der Adresse
//! samt QR-Code; Abschnitt in den Einstellungen.
//!
//! Ablauf: „Im Heimnetz freigeben“ (beim ersten Mal mit Erklärung) → Start mit
//! `--dienst` für jedes laufende freigebbare Modul. [`FunklochApp::sync_share`]
//! vergleicht in jedem Bild die gewünschte Befehlszeile mit der, mit der die
//! Freigabe läuft, und startet sie bei Abweichung neu (gleicher Port).

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;

use eframe::egui;
use funkloch_core::i18n::Arg;
use funkloch_core::launch::EnvVars;
use funkloch_core::manifest::ShareSpec;
use funkloch_core::share::{self, Held, Service, SHARE_MODULE};
use funkloch_core::state::InstalledModule;
use funkloch_core::Error;

use super::{Confirm, FunklochApp, Message, Notice};
use crate::modules::ModState;
use crate::qr::Qr;
use crate::style;

/// Zustand der Freigabe im Launcher.
#[derive(Default)]
pub(super) struct ShareState {
    /// Freigabe ist eingeschaltet (gewünscht).
    pub on: bool,
    /// Befehlszeile und Umgebung, mit der die Freigabe gerade läuft oder startet.
    /// Der Zugangscode steckt (ab Freigabe 0.1.1) in der Umgebung – deshalb
    /// vergleicht der Neustart beides; `EnvVars` gibt keine Werte aus.
    pub args: Option<(Vec<OsString>, EnvVars)>,
    /// Adressen im Heimnetz aus der ready-Zeile (Hauptadresse zuerst).
    pub addresses: Vec<String>,
    /// Adresse mit mDNS-Namen (`http://funkloch.local:8080/`), wenn die Freigabe
    /// sie meldet (ab Freigabe 0.1.2); sonst `None`.
    name_url: Option<String>,
    /// Adresse auf diesem Rechner (zum Öffnen hier).
    local: Option<String>,
    /// Der gewählte Port war belegt.
    port_busy: Option<u16>,
    /// QR-Code der Adresse mit IP (zwischengespeichert).
    qr: Option<(String, Qr)>,
    /// Freigabe-Angaben der installierten Module (aus `module.toml`).
    pub specs: HashMap<String, ShareSpec>,
    /// Module, die mit `--base-path` gestartet wurden.
    pub with_base: HashSet<String>,
    /// Eingabefelder der Einstellungen.
    port_input: String,
    code_input: String,
    inputs_loaded: bool,
    port_invalid: bool,
    /// Der offene Ordner-Dialog gilt dem Freigabe-Ordner.
    pub picking_folder: bool,
}

/// Warum ein laufendes Modul nicht in der Freigabe erscheint (zur Anzeige).
enum NotShared {
    Held(Held),
    /// Läuft ohne `--base-path` oder ist zu alt.
    Old(String),
}

impl FunklochApp {
    /// Das installierte Freigabe-Modul.
    pub(super) fn share_module(&self) -> Option<&InstalledModule> {
        self.state.modules.get(SHARE_MODULE)
    }

    /// Freigabe-Angaben neu lesen (nach Installation/Entfernen).
    pub(super) fn refresh_share_specs(&mut self) {
        let Some(installer) = &self.installer else {
            return;
        };
        self.share.specs = self
            .state
            .modules
            .values()
            .filter_map(|m| {
                share::installed_share_spec(installer.data(), m).map(|s| (m.id.clone(), s))
            })
            .collect();
    }

    /// Laufende Module, die freigegeben werden, und die, die nicht freigegeben werden.
    fn share_services(&self) -> (Vec<Service>, Vec<NotShared>) {
        let mut mods: Vec<&InstalledModule> = self.state.modules.values().collect();
        // Bei gleichem Pfad gewinnt das zuerst installierte Modul.
        mods.sort_by(|a, b| (a.installed_at, &a.id).cmp(&(b.installed_at, &b.id)));
        let mut candidates = Vec::new();
        let mut old = Vec::new();
        for m in mods {
            if m.id == SHARE_MODULE {
                continue;
            }
            let Some(ModState::Running(p)) = self.runner.state(&m.id) else {
                continue;
            };
            match self.share.specs.get(&m.id) {
                Some(spec) if self.share.with_base.contains(&m.id) => candidates.push(Service {
                    spec: spec.clone(),
                    url: p.url().to_string(),
                }),
                Some(_) => old.push(NotShared::Old(self.module_label(&m.id))),
                None if share::has_builtin(&m.id) => {
                    old.push(NotShared::Old(self.module_label(&m.id)))
                }
                None => {}
            }
        }
        let code_set = self.state.settings.freigabe.code().is_some();
        let nur_lesen = self
            .share_module()
            .is_some_and(|m| share::kann_nur_lesen(&m.version));
        let (services, held) = share::select(candidates, code_set, nur_lesen);
        let mut not_shared: Vec<NotShared> = held.into_iter().map(NotShared::Held).collect();
        not_shared.extend(old);
        (services, not_shared)
    }

    /// Gewünschte Befehlszeile der Freigabe (ohne Programm).
    fn share_plan(&self) -> Option<funkloch_core::launch::LaunchPlan> {
        let (installer, m) = (self.installer.as_ref()?, self.share_module()?);
        let (services, _) = self.share_services();
        share::plan(
            installer.data(),
            m,
            &self.state.settings.freigabe,
            &services,
            self.loc.lang(),
        )
        .ok()
    }

    /// „Im Heimnetz freigeben“: beim ersten Mal erst erklären.
    pub(super) fn share_turn_on(&mut self) {
        if self.state.settings.freigabe.explained {
            self.share_start();
        } else {
            self.confirm = Some(Confirm::Share);
        }
    }

    /// Nach der Rückfrage: merken und starten.
    pub(super) fn share_confirmed(&mut self) {
        self.set_settings(|s| s.freigabe.explained = true);
        self.share_start();
    }

    pub(super) fn share_start(&mut self) {
        // Läuft noch das Ende der vorigen Freigabe, ist der Port noch belegt.
        if matches!(self.runner.state(SHARE_MODULE), Some(ModState::Stopping)) {
            return;
        }
        let port = self.state.settings.freigabe.port;
        self.share.port_busy = None;
        if !share::port_available(port) {
            self.share.port_busy = Some(port);
            return;
        }
        let (Some(plan), Some(ctx)) = (self.share_plan(), self.ctx.clone()) else {
            return;
        };
        self.share.on = true;
        self.share.args = Some((plan.args.clone(), plan.env.clone()));
        self.runner.start(plan, ctx);
    }

    /// „Freigabe beenden“.
    pub(super) fn share_stop(&mut self) {
        self.share.on = false;
        self.share.args = None;
        self.share.addresses.clear();
        self.share.name_url = None;
        self.share.local = None;
        // Die Zeile und der Kasten oben zeigen den Zustand; keine Meldung nötig.
        self.runner.stop(SHARE_MODULE);
    }

    /// „Freien Port nehmen“: einen freien Port suchen, merken, einschalten.
    fn share_take_free_port(&mut self) {
        if let Some(p) = share::free_port() {
            self.set_settings(|s| s.freigabe.port = p);
            self.share.port_input = p.to_string();
            self.share_start();
        }
    }

    /// Jedes Bild: Läuft die Freigabe mit einer anderen Befehlszeile, als sie
    /// jetzt haben sollte (Module gestartet/beendet, Einstellungen geändert),
    /// wird sie neu gestartet.
    pub(super) fn sync_share(&mut self) {
        if !self.share.on {
            return;
        }
        if self.share_module().is_none() {
            self.share_stop();
            return;
        }
        if !matches!(self.runner.state(SHARE_MODULE), Some(ModState::Running(_))) {
            return;
        }
        let Some(plan) = self.share_plan() else {
            return;
        };
        if self
            .share
            .args
            .as_ref()
            .is_some_and(|(args, env)| *args == plan.args && *env == plan.env)
        {
            return;
        }
        if let Some(ctx) = self.ctx.clone() {
            self.share.args = Some((plan.args.clone(), plan.env.clone()));
            self.runner.restart(plan, ctx);
        }
    }

    /// Ereignis der Freigabe (statt der allgemeinen Behandlung).
    pub(super) fn share_started(&mut self) {
        if !self.share.on {
            // Inzwischen ausgeschaltet.
            self.runner.stop(SHARE_MODULE);
            return;
        }
        if let Some(ModState::Running(p)) = self.runner.state(SHARE_MODULE) {
            self.share.addresses = p.addresses().to_vec();
            self.share.name_url = p.name_url().map(str::to_string);
            self.share.local = Some(p.url().to_string());
        }
    }

    pub(super) fn share_failed(&mut self, error: &Error) {
        self.share.on = false;
        self.share.args = None;
        self.share.addresses.clear();
        self.share.name_url = None;
        let log = match error {
            Error::ModuleExited { log, .. } | Error::ModuleNotReady { log, .. } => log.as_str(),
            _ => "",
        };
        if log.contains("belegt") || log.to_ascii_lowercase().contains("in use") {
            self.share.port_busy = Some(self.state.settings.freigabe.port);
            return;
        }
        let reason = self.loc.error(error);
        let text = match log.lines().rev().find(|l| !l.trim().is_empty()) {
            Some(l) => self.loc.tr_args(
                "module-failed",
                &[("reason", Arg::from(reason)), ("log", Arg::from(l))],
            ),
            None => reason,
        };
        self.notices.push(Notice::Error(Message {
            text,
            detail: Some(error.to_string()),
            offline: false,
        }));
    }

    pub(super) fn share_exited(&mut self) {
        let was_on = self.share.on;
        self.share.on = false;
        self.share.args = None;
        self.share.addresses.clear();
        self.share.name_url = None;
        if was_on {
            self.notices
                .push(Notice::Error(Message::plain(self.loc.tr("share-exited"))));
        }
    }

    // ------------------------------------------------------------------
    // Anzeige

    /// Unterzeile der Programmzeile „Funkloch Freigabe“.
    pub(super) fn share_row_sub(&self) -> String {
        match self.runner.state(SHARE_MODULE) {
            Some(ModState::Running(_)) if self.share.on => self.loc.tr("share-row-on"),
            Some(ModState::Starting) if !self.share.addresses.is_empty() => {
                self.loc.tr("share-row-restarting")
            }
            Some(ModState::Starting) => self.loc.tr("action-starting"),
            Some(ModState::Stopping) => self.loc.tr("action-stopping"),
            _ => self.loc.tr("share-row-off"),
        }
    }

    /// Kasten oben in der Bibliothek, solange die Freigabe läuft (oder der Port belegt ist).
    pub(super) fn share_panel(&mut self, ui: &mut egui::Ui) {
        if self.share_module().is_none() {
            return;
        }
        if let Some(port) = self.share.port_busy {
            let mut take = false;
            style::notice(ui, style::Tone::Error, |ui| {
                style::row(
                    ui,
                    style::one_action(),
                    |ui| {
                        ui.add(
                            egui::Label::new(self.loc.tr_args(
                                "share-port-busy",
                                &[("port", Arg::from(port.to_string()))],
                            ))
                            .wrap(),
                        );
                    },
                    |ui| {
                        take = style::secondary(ui, true, &self.loc.tr("share-port-take-free"))
                            .clicked();
                    },
                );
            });
            if take {
                self.share_take_free_port();
            }
        }
        if !self.share.on || self.share.addresses.is_empty() && self.share.local.is_none() {
            return;
        }
        // Hauptadresse: der Name (leichter zu merken und zu tippen), sonst die IP-Adresse.
        // QR-Code: immer die IP-Adresse. Nicht jedes Android-Gerät löst `.local` auf
        // (erst ab Android 12 im System, je nach Gerät und Update unzuverlässig); der
        // QR-Code soll ohne Tippen und ohne Überlegen auf jedem Handy klappen.
        let ip = self
            .share
            .addresses
            .first()
            .or(self.share.local.as_ref())
            .cloned()
            .unwrap_or_default();
        let main = self.share.name_url.clone().unwrap_or_else(|| ip.clone());
        if self.share.qr.as_ref().map(|(u, _)| u) != Some(&ip) {
            self.share.qr = Qr::encode(&ip).map(|q| (ip.clone(), q));
        }
        let (services, not_shared) = self.share_services();
        let mut copy = None;
        let mut open_here = None;
        style::notice(ui, style::Tone::Normal, |ui| {
            style::row(
                ui,
                style::qr_side(),
                |ui| {
                    ui.label(style::h2(self.loc.tr("share-title")).strong());
                    ui.add(egui::Label::new(style::address(&main)).selectable(true));
                    if self.share.name_url.is_some() {
                        ui.add(
                            egui::Label::new(style::note(
                                self.loc
                                    .tr_args("share-fallback", &[("url", Arg::from(ip.as_str()))]),
                            ))
                            .selectable(true),
                        );
                    }
                    ui.horizontal(|ui| {
                        if style::primary(ui, true, &self.loc.tr("share-copy")).clicked() {
                            copy = Some(main.clone());
                        }
                        if let Some(local) = &self.share.local {
                            if style::secondary(ui, true, &self.loc.tr("share-open-here"))
                                .on_hover_text(local)
                                .clicked()
                            {
                                open_here = Some(local.clone());
                            }
                        }
                    });
                    ui.add(egui::Label::new(style::note(self.loc.tr("share-scan"))).wrap());
                    let more: Vec<&String> = self.share.addresses.iter().skip(1).collect();
                    if !more.is_empty() {
                        ui.label(style::note(self.loc.tr("share-more-addresses")));
                        for a in more {
                            ui.add(egui::Label::new(style::value(a)).selectable(true));
                        }
                    }
                    ui.add_space(style::space(1.0));
                    if services.is_empty() {
                        ui.add(egui::Label::new(self.loc.tr("share-no-services")).wrap());
                    } else {
                        let names: Vec<String> = services
                            .iter()
                            .map(|s| format!("{} (/{}/)", s.spec.name, s.spec.pfad))
                            .collect();
                        ui.add(
                            egui::Label::new(self.loc.tr_args(
                                "share-services",
                                &[("names", Arg::from(names.join(", ")))],
                            ))
                            .wrap(),
                        );
                    }
                    if self.state.settings.freigabe.code().is_none() {
                        for s in services.iter().filter(|s| s.spec.schreibt) {
                            ui.add(
                                egui::Label::new(style::warn(
                                    ui,
                                    self.loc.tr_args(
                                        "share-read-only",
                                        &[("name", Arg::from(&s.spec.name))],
                                    ),
                                ))
                                .wrap(),
                            );
                        }
                    }
                    for n in &not_shared {
                        let text = match n {
                            NotShared::Held(Held::WritesWithoutCode(s)) => self
                                .loc
                                .tr_args("share-held-writes", &[("name", Arg::from(&s.name))]),
                            NotShared::Held(Held::DuplicatePath(s)) => self.loc.tr_args(
                                "share-held-duplicate",
                                &[("name", Arg::from(&s.name)), ("path", Arg::from(&s.pfad))],
                            ),
                            NotShared::Old(name) => self
                                .loc
                                .tr_args("share-held-old", &[("name", Arg::from(name))]),
                        };
                        ui.add(egui::Label::new(style::warn(ui, text)).wrap());
                    }
                    let settings = &self.state.settings.freigabe;
                    if let Some(dir) = &settings.ordner {
                        ui.label(self.loc.tr("share-folder-on"));
                        ui.add(egui::Label::new(style::value(dir.display().to_string())).wrap());
                    }
                    let code_key = if settings.code().is_some() {
                        "share-code-on"
                    } else {
                        "share-code-off"
                    };
                    ui.add(egui::Label::new(style::note(self.loc.tr(code_key))).wrap());
                    if cfg!(windows) {
                        ui.add(
                            egui::Label::new(style::note(self.loc.tr("share-firewall-windows")))
                                .wrap(),
                        );
                    }
                },
                |ui| {
                    if let Some((_, q)) = &self.share.qr {
                        style::qr(ui, q.size(), |x, y| q.dark(x, y)).on_hover_text(&ip);
                    }
                },
            );
        });
        if let Some(url) = copy {
            ui.ctx().copy_text(url.clone());
            self.notices.push(Notice::Success(
                self.loc.tr_args("share-copied", &[("url", Arg::from(url))]),
            ));
        }
        if let Some(url) = open_here {
            self.open_browser(&url);
        }
    }

    /// Abschnitt „Freigabe im Heimnetz“ in den Einstellungen (nur wenn installiert).
    pub(super) fn share_settings(&mut self, ui: &mut egui::Ui) {
        if self.share_module().is_none() {
            return;
        }
        if !self.share.inputs_loaded {
            let s = &self.state.settings.freigabe;
            self.share.port_input = s.port.to_string();
            self.share.code_input = s.code.clone().unwrap_or_default();
            self.share.inputs_loaded = true;
        }
        let mut apply = false;
        let mut pick = false;
        let mut remove_folder = false;
        style::card(ui, |ui| {
            ui.label(style::h2(self.loc.tr("settings-share-title")).strong());
            let label_w = style::space(16.0);
            let field_h = style::big_button().y;
            ui.horizontal(|ui| {
                field_label(ui, label_w, field_h, &self.loc.tr("settings-share-port"));
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.share.port_input)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(style::space(10.0))
                        .min_size(egui::vec2(0.0, field_h)),
                );
                apply |= r.lost_focus();
            });
            if self.share.port_invalid {
                ui.label(style::warn(ui, self.loc.tr("settings-share-port-invalid")));
            } else {
                ui.label(style::note(self.loc.tr("settings-share-port-hint")));
            }
            ui.add_space(style::space(1.0));
            ui.horizontal(|ui| {
                field_label(ui, label_w, field_h, &self.loc.tr("settings-share-code"));
                let w = ui.available_width() - style::space(19.0);
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.share.code_input)
                        .font(egui::TextStyle::Monospace)
                        .hint_text(self.loc.tr("settings-share-code-placeholder"))
                        .desired_width(w.max(style::space(20.0)))
                        .min_size(egui::vec2(0.0, field_h)),
                );
                apply |= r.lost_focus();
                apply |= style::secondary(ui, true, &self.loc.tr("settings-share-apply")).clicked();
            });
            ui.add(egui::Label::new(style::note(self.loc.tr("settings-share-code-hint"))).wrap());
            ui.add_space(style::space(1.0));
            ui.label(self.loc.tr("settings-share-folder"));
            match &self.state.settings.freigabe.ordner {
                Some(dir) => ui.add(
                    egui::Label::new(style::value(self.loc.tr_args(
                        "settings-share-folder-path",
                        &[("path", Arg::from(dir.display().to_string()))],
                    )))
                    .wrap(),
                ),
                None => ui.label(style::note(self.loc.tr("settings-share-folder-none"))),
            };
            ui.horizontal(|ui| {
                let picking = self.picker.is_some();
                let text = self.loc.tr(if picking {
                    "sources-pick-busy"
                } else {
                    "settings-share-folder-pick"
                });
                pick = style::secondary(ui, !picking, &text).clicked();
                if self.state.settings.freigabe.ordner.is_some() {
                    remove_folder =
                        style::secondary(ui, true, &self.loc.tr("settings-share-folder-remove"))
                            .clicked();
                }
            });
            ui.add(egui::Label::new(style::note(self.loc.tr("settings-share-folder-hint"))).wrap());
            ui.add_space(style::space(1.0));
            ui.add(
                egui::Label::new(style::note(self.loc.tr("settings-share-restart-note"))).wrap(),
            );
        });
        if apply {
            self.share_apply_inputs();
        }
        if pick {
            self.share.picking_folder = true;
            self.picker = Some(crate::picker::Picker::open(
                &self.loc.tr("settings-share-folder-pick"),
                ui.ctx().clone(),
            ));
        }
        if remove_folder {
            self.set_settings(|s| s.freigabe.ordner = None);
        }
    }

    /// Port und Code aus den Eingabefeldern übernehmen (nur bei Änderung speichern).
    fn share_apply_inputs(&mut self) {
        let port = self
            .share
            .port_input
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|p| *p >= 1024);
        self.share.port_invalid = port.is_none();
        let code = Some(self.share.code_input.trim().to_string()).filter(|c| !c.is_empty());
        let current = &self.state.settings.freigabe;
        let port = port.unwrap_or(current.port);
        if port != current.port || code != current.code {
            if port != current.port {
                self.share.port_busy = None;
            }
            self.set_settings(|s| {
                s.freigabe.port = port;
                s.freigabe.code = code;
            });
        }
    }

    /// Ordner aus dem Dialog übernehmen.
    pub(super) fn share_folder_picked(&mut self, dir: std::path::PathBuf) {
        self.set_settings(|s| s.freigabe.ordner = Some(dir));
    }
}

/// Beschriftung links vor einem Eingabefeld (feste Breite, linksbündig, mittig zur Feldhöhe).
fn field_label(ui: &mut egui::Ui, w: f32, h: f32, text: &str) {
    ui.allocate_ui_with_layout(
        egui::vec2(w, h),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_size(egui::vec2(w, h));
            ui.label(text);
        },
    );
}
