//! „Auf USB-Stick weitergeben …“: Funkloch samt ausgewählten Programmen und
//! Inhalten in einen Ordner (USB-Stick) schreiben, von dem andere es ohne
//! Internet installieren (Kern: `funkloch_core::stick`, Aufbau: `docs/stick.md`).
//!
//! Ablauf: Ordner wählen → Auswahl (vorbelegt: alles Installierte) mit
//! laufender Summe → Schreiben im Hintergrund (Fortschritt, Abbrechen) →
//! Zusammenfassung. Außerdem: Startet Funkloch selbst von einem Stick, bietet
//! ein Hinweis an, ihn als Quelle hinzuzufügen.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;
use funkloch_core::catalog::{Catalog, VerifiedCatalog};
use funkloch_core::i18n::Arg;
use funkloch_core::install::Progress;
use funkloch_core::paths::FAT_MAX_FILE;
use funkloch_core::selfupdate::Target;
use funkloch_core::state::Source;
use funkloch_core::stick::{self, Kind, Outcome, Plan, Report, Selection, TargetCheck};
use funkloch_core::{mirror, Error};

use super::{display_name, error_label, FunklochApp, Message, NetStatus, View};
use crate::format;
use crate::outline;
use crate::style;

/// Zustand der Ansicht „Auf USB-Stick weitergeben“.
#[derive(Default)]
pub(super) struct StickState {
    /// Gewählter Zielordner.
    target: Option<PathBuf>,
    /// Der offene Ordner-Dialog gilt dem Zielordner.
    pub picking: bool,
    modules: BTreeSet<String>,
    packs: BTreeSet<String>,
    launcher: bool,
    /// Aufgeklappte Abschnitte der Auswahl.
    open: HashMap<String, bool>,
    /// Plan und Prüfung des Ziels; `None` = neu berechnen.
    checked: Option<Checked>,
    job: Option<Job>,
    result: Option<Finished>,
    /// Größe der Zwischendateien zum Aufteilen, die nach dem Schreiben noch auf
    /// diesem Rechner liegen (0: keine).
    leftover: u64,
    /// Spiegel neben dem laufenden Programm (Start vom Stick).
    pub found: Option<PathBuf>,
    found_dismissed: bool,
}

impl StickState {
    /// Wird gerade ein Stick geschrieben?
    pub(super) fn beschaeftigt(&self) -> bool {
        self.job.is_some()
    }
}

struct Checked {
    plan: Plan,
    /// Prüfung des Ziels (nur mit gewähltem Ordner).
    check: Option<TargetCheck>,
}

/// Platz, den Funkloch vorübergehend auf diesem Rechner braucht, um große Dateien
/// aus dem Netz für einen FAT-Stick aufzuteilen: die größte solche Datei (der Kern
/// lädt eine nach der anderen und löscht die Zwischendatei danach). 0: nichts.
fn temp_space_needed(plan: &Plan, check: &TargetCheck) -> u64 {
    check
        .split
        .iter()
        .filter_map(|&i| plan.items.get(i))
        .filter(|item| item.installed.is_none())
        .map(|item| item.file.size)
        .max()
        .unwrap_or(0)
}

/// Ist auf dem Rechner (dort, wo die Zwischendateien liegen) sicher zu wenig frei?
/// Unbekannter freier Platz zählt als „genug“.
fn temp_space_missing(plan: &Plan, needed: u64) -> bool {
    let dir = plan.downloads.clone().unwrap_or_else(std::env::temp_dir);
    funkloch_core::paths::available_space(&dir).is_some_and(|free| free < needed)
}

/// Rückmeldungen des Hintergrund-Threads.
enum Ev {
    Progress(u64, u64),
    Step(usize, usize, String),
    Done(Result<Report, Error>),
}

struct Job {
    rx: Receiver<Ev>,
    cancel: Arc<AtomicBool>,
    cancel_requested: bool,
    done: u64,
    total: u64,
    step: (usize, usize, String),
    plan: Plan,
    target: PathBuf,
    catalog: Catalog,
}

enum Finished {
    // Plan und Katalog geboxt: sonst ist diese Variante je nach Plattform (Windows)
    // so groß, dass clippy `large_enum_variant` meldet.
    Done {
        plan: Box<Plan>,
        report: Report,
        target: PathBuf,
        catalog: Box<Catalog>,
    },
    Cancelled,
    Failed(Message),
}

struct Sink {
    tx: Sender<Ev>,
    ctx: egui::Context,
    cancel: Arc<AtomicBool>,
    last: Instant,
}

impl Progress for Sink {
    fn update(&mut self, done: u64, total: u64) {
        if done == total || self.last.elapsed() >= Duration::from_millis(100) {
            self.last = Instant::now();
            let _ = self.tx.send(Ev::Progress(done, total));
            self.ctx.request_repaint();
        }
    }
    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    fn step(&mut self, index: usize, count: usize, label: &str) {
        let _ = self.tx.send(Ev::Step(index, count, label.to_string()));
        self.ctx.request_repaint();
    }
}

/// Betriebssysteme zu Plattform-Kennungen, z. B. „Windows, macOS und Linux“.
fn systems<'a>(
    loc: &funkloch_core::i18n::Localizer,
    platforms: impl Iterator<Item = &'a str>,
) -> String {
    let mut names: Vec<&str> = Vec::new();
    for p in platforms {
        let n = match p.split('-').next() {
            Some("windows") => "Windows",
            Some("macos") => "macOS",
            Some("linux") => "Linux",
            _ => continue,
        };
        if !names.contains(&n) {
            names.push(n);
        }
    }
    match names.as_slice() {
        [] => String::new(),
        [one] => (*one).to_string(),
        [rest @ .., last] => loc.tr_args(
            "stick-list-and",
            &[
                ("list", Arg::from(rest.join(", "))),
                ("last", Arg::from(*last)),
            ],
        ),
    }
}

/// Ordner, in dem das laufende Programm (bzw. das macOS-Bündel) liegt.
pub(super) fn program_dir(target: &Target) -> Option<&Path> {
    match target {
        Target::Binary(p) => p.parent(),
        Target::MacBundle { bundle, .. } => bundle.parent(),
    }
}

impl FunklochApp {
    /// Sucht beim Start einen Stick-Spiegel neben dem Programm.
    pub(super) fn detect_stick(&mut self) {
        self.stick.found = self
            .target
            .as_ref()
            .and_then(program_dir)
            .and_then(|d| mirror::find_near(d, 3));
    }

    /// Der Katalog, aus dem der Stick entsteht: die offizielle Quelle, sonst
    /// eine mit Launcher, sonst die erste.
    fn stick_catalog(&self) -> Option<(&VerifiedCatalog, &Source)> {
        let with: Vec<_> = self
            .sources
            .iter()
            .filter_map(|s| s.status.catalog().map(|c| (c, &s.source, s.builtin)))
            .collect();
        with.iter()
            .find(|(_, _, b)| *b)
            .or_else(|| with.iter().find(|(c, _, _)| c.catalog.launcher.is_some()))
            .or(with.first())
            .map(|(c, s, _)| (*c, *s))
    }

    /// Öffnet die Ansicht; die Auswahl ist mit allem Installierten vorbelegt.
    pub(super) fn stick_open(&mut self) {
        self.view = View::Stick;
        if self.stick.job.is_some() {
            return;
        }
        self.stick.result = None;
        let (modules, packs) = match self.stick_catalog() {
            Some((vc, _)) => (
                self.state
                    .modules
                    .keys()
                    .filter(|id| vc.catalog.module(id).is_some())
                    .cloned()
                    .collect(),
                self.state
                    .packs
                    .keys()
                    .filter(|id| vc.catalog.pack(id).is_some())
                    .cloned()
                    .collect(),
            ),
            None => Default::default(),
        };
        self.stick.modules = modules;
        self.stick.packs = packs;
        self.stick.launcher = true;
        self.stick.checked = None;
    }

    /// Zielordner aus dem Dialog übernehmen.
    pub(super) fn stick_target_picked(&mut self, path: PathBuf) {
        self.stick.target = Some(path);
        self.stick.checked = None;
    }

    fn stick_selection(&self) -> Selection {
        Selection {
            modules: self.stick.modules.iter().cloned().collect(),
            packs: self.stick.packs.iter().cloned().collect(),
            launcher: self.stick.launcher,
        }
    }

    /// Plan und Ziel neu prüfen, wenn sich etwas geändert hat.
    fn stick_recheck(&mut self) {
        if self.stick.checked.is_some() {
            return;
        }
        let Some((vc, _)) = self.stick_catalog() else {
            return;
        };
        let installed = self.installer.as_ref().map(|i| (i.data(), &self.state));
        let plan = stick::plan(&vc.catalog, &self.stick_selection(), installed).unwrap_or_default();
        let check = self
            .stick
            .target
            .as_ref()
            .map(|t| stick::check_target(&plan, t));
        // Auf FAT32 gehen Dateien über 4 GB in Teilen; nur was auch dann nicht
        // passt (über 1000 Teile), wird abgewählt.
        if let Some(fs) = check.as_ref().map(|c| c.filesystem.clone()) {
            let catalog = vc.catalog.clone();
            let before = self.stick.packs.len();
            self.stick.packs.retain(|id| {
                catalog
                    .pack(id)
                    .is_none_or(|p| stick::target_accepts(fs.as_deref(), p.largest_file()))
            });
            if self.stick.packs.len() != before {
                // Mit der kleineren Auswahl neu rechnen (endet: jetzt passt alles).
                return self.stick_recheck();
            }
        }
        self.stick.checked = Some(Checked { plan, check });
    }

    /// Hintergrund-Thread abfragen (blockiert nie).
    pub(super) fn poll_stick(&mut self) {
        let Some(job) = &mut self.stick.job else {
            return;
        };
        let mut finished = None;
        for ev in job.rx.try_iter() {
            match ev {
                Ev::Progress(d, t) => {
                    job.done = d;
                    job.total = t;
                }
                Ev::Step(i, n, l) => job.step = (i, n, l),
                Ev::Done(r) => finished = Some(r),
            }
        }
        let Some(result) = finished else {
            return;
        };
        let Some(job) = self.stick.job.take() else {
            return;
        };
        self.stick.checked = None;
        self.stick.leftover = self.installer.as_ref().map_or(0, |i| i.split_temp_size());
        self.stick.result = Some(match result {
            Ok(report) => Finished::Done {
                plan: Box::new(job.plan),
                report,
                target: job.target,
                catalog: Box::new(job.catalog),
            },
            Err(Error::Cancelled) => Finished::Cancelled,
            Err(e) => Finished::Failed(Message::from_error(&self.loc, &e)),
        });
    }

    fn stick_start(&mut self, ctx: &egui::Context) {
        let (Some(target), Some((vc, _)), Some(checked)) = (
            self.stick.target.clone(),
            self.stick_catalog(),
            self.stick.checked.as_ref(),
        ) else {
            return;
        };
        let vc = vc.clone();
        let plan = checked.plan.clone();
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let mut sink = Sink {
            tx: tx.clone(),
            ctx: ctx.clone(),
            cancel: Arc::clone(&cancel),
            last: Instant::now(),
        };
        let net = self.net_cfg.net.clone();
        let (plan_bg, target_bg, vc_bg) = (plan.clone(), target.clone(), vc.clone());
        let ctx_bg = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("funkloch-stick".into())
            .spawn(move || {
                let r = stick::write(&net, &vc_bg, &plan_bg, &target_bg, &mut sink);
                let _ = tx.send(Ev::Done(r));
                ctx_bg.request_repaint();
            });
        if let Err(e) = spawned {
            let err = Error::io(&target, e);
            self.stick.result = Some(Finished::Failed(Message::from_error(&self.loc, &err)));
            return;
        }
        self.stick.result = None;
        self.stick.job = Some(Job {
            rx,
            cancel,
            cancel_requested: false,
            done: 0,
            total: plan.total_size(),
            step: (0, plan.items.len(), String::new()),
            plan,
            target,
            catalog: vc.catalog,
        });
    }

    // ------------------------------------------------------------------
    // Oberfläche

    /// Hinweis, wenn Funkloch von einem Stick mit Spiegel gestartet wurde.
    pub(super) fn stick_found_banner(&mut self, ui: &mut egui::Ui) {
        let Some(path) = self.stick.found.clone() else {
            return;
        };
        let source = Source::LocalFolder { path: path.clone() };
        if self.stick.found_dismissed || self.state.sources.contains(&source) {
            return;
        }
        let (mut add, mut dismiss) = (false, false);
        style::notice(ui, style::Tone::Normal, |ui| {
            style::row(
                ui,
                style::one_action(),
                |ui| {
                    ui.label(style::dialog_title(self.loc.tr("stick-found-title")));
                    ui.add(egui::Label::new(self.loc.tr("stick-found")).wrap());
                    ui.add(egui::Label::new(style::value(path.display().to_string())).wrap());
                    if ui.link(self.loc.tr("stick-found-dismiss")).clicked() {
                        dismiss = true;
                    }
                },
                |ui| {
                    add = style::primary(ui, true, &self.loc.tr("stick-found-add")).clicked();
                },
            );
        });
        if add {
            self.add_source(path);
            self.view = View::Catalog;
        }
        self.stick.found_dismissed |= dismiss || add;
    }

    pub(super) fn stick_view(&mut self, ui: &mut egui::Ui) {
        // Knopf zuerst (rechts), damit der Titel links davon umbricht statt darunter zu laufen.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            if self.stick.job.is_none()
                && style::secondary(ui, true, &self.loc.tr("stick-back")).clicked()
            {
                self.view = View::Library;
            }
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                style::page_title(ui, &self.loc.tr("stick-title"), None);
            });
        });
        ui.add(egui::Label::new(style::note(self.loc.tr("stick-intro"))).wrap());
        ui.add_space(style::space(2.0));
        if self.stick.job.is_some() {
            self.stick_progress(ui);
            return;
        }
        if self.stick.result.is_some() {
            self.stick_result(ui);
            return;
        }
        let Some((vc, source)) = self.stick_catalog() else {
            ui.add(egui::Label::new(self.loc.tr("stick-no-catalog")).wrap());
            return;
        };
        let (catalog_name, source_text) = (vc.catalog.name.clone(), super::source_label(source));
        self.stick_recheck();
        self.stick_target_ui(ui);
        ui.add_space(style::space(2.0));
        style::section_label(ui, &self.loc.tr("stick-select-title"));
        // Eine Zeile, am Ende gekürzt; der ganze Text (mit Adresse) im Hinweis.
        let catalog_line = self.loc.tr_args(
            "stick-catalog",
            &[
                ("name", Arg::from(catalog_name)),
                ("source", Arg::from(source_text)),
            ],
        );
        ui.add(egui::Label::new(style::value(&catalog_line)).truncate())
            .on_hover_text(&catalog_line);
        ui.add_space(style::space(1.0));
        self.stick_list(ui);
    }

    /// Wird gerade ausgewählt (dann steht unten die Leiste mit Summe und Aktion)?
    pub(super) fn stick_selecting(&self) -> bool {
        self.view == View::Stick
            && self.stick.job.is_none()
            && self.stick.result.is_none()
            && self.stick_catalog().is_some()
    }

    /// Leiste unten: laufende Summe, Hinweise und „Auf den Stick schreiben“ –
    /// immer sichtbar, auch bei einer langen Auswahlliste.
    pub(super) fn stick_bottom(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.stick_recheck();
        if self.stick_summary(ui) {
            self.stick_start(&ctx);
        }
    }

    fn stick_target_ui(&mut self, ui: &mut egui::Ui) {
        style::section_label(ui, &self.loc.tr("stick-target-title"));
        let picking = self.picker.is_some();
        style::card(ui, |ui| {
            style::row(
                ui,
                style::one_action(),
                |ui| match &self.stick.target {
                    Some(t) => {
                        ui.add(egui::Label::new(style::value(t.display().to_string())).wrap());
                    }
                    None => {
                        ui.add(
                            egui::Label::new(style::note(self.loc.tr("stick-target-none"))).wrap(),
                        );
                    }
                },
                |ui| {
                    let key = if picking {
                        "stick-target-pick-busy"
                    } else {
                        "stick-target-pick"
                    };
                    if style::secondary(ui, !picking, &self.loc.tr(key)).clicked() {
                        self.stick.picking = true;
                        self.picker = Some(crate::picker::Picker::open(
                            &self.loc.tr("stick-target-pick-title"),
                            ui.ctx().clone(),
                        ));
                    }
                },
            )
        });
    }

    /// Auswahlliste, gegliedert nach Programm wie Katalog und Bibliothek.
    fn stick_list(&mut self, ui: &mut egui::Ui) {
        let Some((vc, _)) = self.stick_catalog() else {
            return;
        };
        let catalog = vc.catalog.clone();
        let lang = self.loc.lang().to_string();
        let fs = self
            .stick
            .checked
            .as_ref()
            .and_then(|c| c.check.as_ref())
            .and_then(|c| c.filesystem.clone());
        let installed_text = self.loc.tr("stick-installed");
        let mut changed = false;
        ui.spacing_mut().item_spacing.y = 0.0;

        if let Some(l) = &catalog.launcher {
            let size: u64 = l.builds.values().map(|f| f.size).sum();
            let sub = self.loc.tr_args(
                "stick-launcher-sub",
                &[(
                    "systems",
                    Arg::from(systems(&self.loc, l.builds.keys().map(String::as_str))),
                )],
            );
            changed |= style::check_row(
                ui,
                &style::CheckRow {
                    key: "stick-launcher",
                    name: &self.loc.tr("stick-launcher"),
                    program: true,
                    sub: Some((&sub, false)),
                    size: &format::size(&self.loc, size),
                    enabled: true,
                },
                &mut self.stick.launcher,
            );
            ui.add_space(style::space(1.0));
        }

        let progs: Vec<outline::Prog> = catalog
            .modules
            .iter()
            .map(|m| outline::module_prog(m, &lang))
            .collect();
        let items: Vec<outline::Item> = catalog
            .packs
            .iter()
            .map(|p| outline::pack_item(p, &lang))
            .collect();
        let outline = outline::build(&progs, &items, "");
        let mut open_map = std::mem::take(&mut self.stick.open);
        for section in &outline.sections {
            let module = section.module.map(|i| &catalog.modules[i]);
            let key = module.map_or(String::new(), |m| m.id.clone());
            if let Some(m) = module {
                let size: u64 = m.builds.values().map(|f| f.size).sum();
                let mut on = self.stick.modules.contains(&m.id);
                let mut sub = self.loc.tr_args(
                    "stick-module-sub",
                    &[(
                        "systems",
                        Arg::from(systems(&self.loc, m.builds.keys().map(String::as_str))),
                    )],
                );
                if self.state.modules.contains_key(&m.id) {
                    sub = format!("{sub} · {installed_text}");
                }
                if style::check_row(
                    ui,
                    &style::CheckRow {
                        key: &format!("stick-m:{}", m.id),
                        name: &display_name(&m.name, &m.id, &lang),
                        program: true,
                        sub: Some((&sub, false)),
                        size: &format::size(&self.loc, size),
                        enabled: true,
                    },
                    &mut on,
                ) {
                    changed = true;
                    if on {
                        self.stick.modules.insert(m.id.clone());
                    } else {
                        self.stick.modules.remove(&m.id);
                    }
                }
            }
            if section.packs.is_empty() {
                ui.add_space(style::space(1.0));
                continue;
            }
            let chosen = section
                .packs
                .iter()
                .filter(|&&i| self.stick.packs.contains(&catalog.packs[i].id))
                .count();
            let size: u64 = section
                .packs
                .iter()
                .map(|&i| catalog.packs[i].total_size())
                .sum();
            let args = [
                ("chosen", Arg::from(chosen)),
                ("count", Arg::from(section.packs.len())),
                ("size", Arg::from(format::size(&self.loc, size))),
            ];
            let title = match module {
                Some(m) => {
                    let mut a = args.to_vec();
                    a.push(("name", Arg::from(display_name(&m.name, &m.id, &lang))));
                    self.loc.tr_args("stick-packs-for", &a)
                }
                None => self.loc.tr_args("stick-packs-other", &args),
            };
            let default_open = chosen > 0
                || module.is_some_and(|m| self.state.modules.contains_key(&m.id))
                || module.is_none();
            #[cfg(feature = "screenshot")]
            let default_open = self.shot_open.unwrap_or(default_open);
            let open = open_map.get(&key).copied().unwrap_or(default_open);
            ui.spacing_mut().item_spacing.y = style::space(1.0);
            if style::disclosure(ui, open, &title).clicked() {
                open_map.insert(key.clone(), !open);
            }
            if !open {
                continue;
            }
            style::nested(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                // Dieselben Gruppen wie im Katalog, hier als schlichte Zwischenzeilen.
                let groups = outline::groups(&items, &section.packs);
                for (pi, group_start) in groups.iter().flat_map(|g| {
                    g.items.iter().enumerate().map(move |(n, &pi)| {
                        (
                            pi,
                            (n == 0 && !g.name.is_empty()).then_some(g.name.as_str()),
                        )
                    })
                }) {
                    if let Some(name) = group_start {
                        ui.add_space(style::space(1.0));
                        ui.label(style::note(name));
                    }
                    let p = &catalog.packs[pi];
                    let fits = stick::target_accepts(fs.as_deref(), p.largest_file());
                    let in_parts = fits && !stick::target_holds(fs.as_deref(), p.largest_file());
                    let mut on = self.stick.packs.contains(&p.id);
                    let sub = if !fits {
                        Some((self.loc.tr("stick-too-large-sub"), true))
                    } else if in_parts {
                        Some((self.loc.tr("stick-split-sub"), false))
                    } else if self.state.packs.contains_key(&p.id) {
                        Some((installed_text.clone(), false))
                    } else if p.largest_file() > FAT_MAX_FILE {
                        Some((self.loc.tr("stick-large-sub"), false))
                    } else {
                        None
                    };
                    if style::check_row(
                        ui,
                        &style::CheckRow {
                            key: &format!("stick-p:{}", p.id),
                            name: &display_name(&p.name, &p.id, &lang),
                            program: false,
                            sub: sub.as_ref().map(|(t, w)| (t.as_str(), *w)),
                            size: &format::size(&self.loc, p.total_size()),
                            enabled: fits,
                        },
                        &mut on,
                    ) {
                        changed = true;
                        if on {
                            self.stick.packs.insert(p.id.clone());
                            // Ohne Programm lässt sich der Inhalt nicht öffnen.
                            if catalog.module(&p.module).is_some() {
                                self.stick.modules.insert(p.module.clone());
                            }
                        } else {
                            self.stick.packs.remove(&p.id);
                        }
                    }
                }
            });
            ui.add_space(style::space(1.0));
        }
        self.stick.open = open_map;
        ui.spacing_mut().item_spacing.y = style::space(1.0);
        if changed {
            self.stick.checked = None;
        }
    }

    /// Summe, Hinweise und die Hauptaktion. Liefert `true`, wenn geklickt wurde.
    fn stick_summary(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(checked) = &self.stick.checked else {
            return false;
        };
        let ok = std::cell::Cell::new(!checked.plan.items.is_empty());
        let mut clicked = false;
        style::row(
            ui,
            // „Auf den Stick schreiben“ ist breiter als eine normale Hauptaktion.
            style::action_col_wide(),
            |ui| {
                ui.spacing_mut().item_spacing.y = style::space(0.5);
                ok.set(self.stick_summary_text(ui, checked) && ok.get());
            },
            |ui| {
                clicked = style::primary(ui, ok.get(), &self.loc.tr("stick-write")).clicked();
            },
        );
        clicked
    }

    /// Linke Seite der Leiste. Liefert `false`, wenn das Schreiben nicht geht.
    fn stick_summary_text(&self, ui: &mut egui::Ui, checked: &Checked) -> bool {
        let size = |b: u64| Arg::from(format::size(&self.loc, b));
        let mut ok = true;
        let wrap = |ui: &mut egui::Ui, t: egui::RichText| {
            ui.add(egui::Label::new(t).wrap());
        };
        match &checked.check {
            None => {
                wrap(
                    ui,
                    egui::RichText::new(self.loc.tr_args(
                        "stick-need-no-target",
                        &[("size", size(checked.plan.total_size()))],
                    ))
                    .strong(),
                );
                ok = false;
            }
            Some(c) => {
                let line = match c.free {
                    Some(f) => self.loc.tr_args(
                        "stick-need",
                        &[("needed", size(c.needed)), ("free", size(f))],
                    ),
                    None => self
                        .loc
                        .tr_args("stick-need-unknown-free", &[("needed", size(c.needed))]),
                };
                wrap(ui, egui::RichText::new(line).strong());
                if let Some(free) = c.free.filter(|f| *f > 0) {
                    // Platzanzeige wie der Speicherbalken der Bibliothek.
                    let w = ui.available_width().min(style::space(50.0));
                    style::storage_bar(ui, c.needed as f32 / free as f32, "", "", w);
                }
                if c.present > 0 {
                    wrap(
                        ui,
                        style::note(
                            self.loc
                                .tr_args("stick-present", &[("present", size(c.present))]),
                        ),
                    );
                }
                if !c.enough_space() {
                    let t = style::warn(ui, self.loc.tr("stick-not-enough"));
                    wrap(ui, t);
                    ok = false;
                }
                if !stick::target_holds(c.filesystem.as_deref(), FAT_MAX_FILE + 1) {
                    let t = style::note(self.loc.tr_args(
                        "stick-hint-fat",
                        &[("version", Arg::from(stick::PARTS_SINCE_LAUNCHER))],
                    ));
                    style::notice(ui, style::Tone::Normal, |ui| wrap(ui, t));
                }
                // Große Dateien aus dem Netz kommen erst ganz auf diesen Rechner.
                let temp = temp_space_needed(&checked.plan, c);
                if temp > 0 {
                    let t =
                        style::note(self.loc.tr_args("stick-hint-temp", &[("size", size(temp))]));
                    style::notice(ui, style::Tone::Normal, |ui| wrap(ui, t));
                    if temp_space_missing(&checked.plan, temp) {
                        let t = style::warn(ui, self.loc.tr("stick-hint-temp-low"));
                        wrap(ui, t);
                    }
                }
            }
        }
        // Nur Hinweis, keine Sperre: Inhalte „nicht kommerziell“ nicht verkaufen.
        if let Some((vc, _)) = self.stick_catalog() {
            let present: Vec<_> = checked.plan.items.iter().map(|i| (i, 0)).collect();
            let names = stick::non_commercial_names(&vc.catalog, &present);
            if !names.is_empty() {
                let t = style::note(self.loc.tr_args(
                    "stick-hint-noncommercial",
                    &[("names", Arg::from(names.join(", ")))],
                ));
                style::notice(ui, style::Tone::Normal, |ui| wrap(ui, t));
            }
        }
        let download: u64 = checked
            .plan
            .items
            .iter()
            .filter(|i| i.installed.is_none())
            .map(|i| i.file.size)
            .sum();
        if download > 0 {
            wrap(
                ui,
                style::note(
                    self.loc
                        .tr_args("stick-hint-internet", &[("size", size(download))]),
                ),
            );
            if self.net_status == NetStatus::Offline {
                let t = style::warn(ui, self.loc.tr("stick-hint-offline"));
                wrap(ui, t);
            }
        }
        wrap(ui, style::note(self.loc.tr("stick-hint-time")));
        ok
    }

    fn stick_progress(&mut self, ui: &mut egui::Ui) {
        let Some(job) = &mut self.stick.job else {
            return;
        };
        style::section_label(ui, &self.loc.tr("stick-running-title"));
        ui.add(egui::Label::new(style::value(job.target.display().to_string())).wrap());
        ui.add_space(style::space(1.0));
        let (i, n, name) = &job.step;
        if !name.is_empty() {
            ui.add(
                egui::Label::new(self.loc.tr_args(
                    "stick-running-file",
                    &[
                        ("index", Arg::from(i + 1)),
                        ("count", Arg::from(*n)),
                        ("name", Arg::from(name.as_str())),
                    ],
                ))
                .truncate(),
            );
        }
        let frac = if job.total > 0 {
            job.done as f32 / job.total as f32
        } else {
            0.0
        };
        let text = self.loc.tr_args(
            "job-progress",
            &[
                ("done", Arg::from(format::size(&self.loc, job.done))),
                ("total", Arg::from(format::size(&self.loc, job.total))),
            ],
        );
        style::progress(ui, frac, Some(text), job.total == 0);
        ui.add_space(style::space(1.0));
        let key = if job.cancel_requested {
            "stick-cancelling"
        } else {
            "stick-cancel"
        };
        if style::secondary(ui, !job.cancel_requested, &self.loc.tr(key)).clicked() {
            job.cancel_requested = true;
            job.cancel.store(true, Ordering::Relaxed);
        }
        ui.add(egui::Label::new(style::note(self.loc.tr("stick-hint-time"))).wrap());
    }

    fn stick_result(&mut self, ui: &mut egui::Ui) {
        let mut again = false;
        match &self.stick.result {
            Some(Finished::Done {
                plan,
                report,
                target,
                catalog,
            }) => {
                let complete = report.complete();
                let title = if complete {
                    "stick-done-title"
                } else {
                    "stick-done-partial-title"
                };
                ui.label(style::dialog_title(self.loc.tr(title)));
                ui.add_space(style::space(1.0));
                ui.label(self.loc.tr("stick-done-on-stick"));
                for line in self.stick_done_lines(plan, report, catalog) {
                    ui.add(egui::Label::new(format!("· {line}")).wrap());
                }
                if !complete {
                    ui.add_space(style::space(1.0));
                    let mut seen = HashSet::new();
                    for i in report.failed() {
                        let item = &plan.items[i];
                        let Outcome::Failed(e) = &report.outcomes[i] else {
                            continue;
                        };
                        if !seen.insert(item.name.clone()) {
                            continue;
                        }
                        let shown = match item.kind {
                            Kind::Pack => catalog.pack(&item.id).map(|p| {
                                format!(
                                    "{} ({})",
                                    display_name(&p.name, &p.id, self.loc.lang()),
                                    item.name
                                )
                            }),
                            Kind::Module => catalog.module(&item.id).map(|m| {
                                format!(
                                    "{} ({})",
                                    display_name(&m.name, &m.id, self.loc.lang()),
                                    item.name
                                )
                            }),
                            Kind::Launcher => None,
                        }
                        .unwrap_or_else(|| item.name.clone());
                        let text = self.loc.tr_args(
                            "stick-done-missing",
                            &[
                                ("name", Arg::from(shown)),
                                ("reason", Arg::from(self.loc.error(e))),
                            ],
                        );
                        ui.add(egui::Label::new(style::warn(ui, text)).wrap());
                    }
                    ui.add(
                        egui::Label::new(style::note(self.loc.tr("stick-done-missing-hint")))
                            .wrap(),
                    );
                }
                ui.add_space(style::space(2.0));
                style::section_label(ui, &self.loc.tr("stick-done-how"));
                ui.add_space(style::space(1.0));
                let path = target.display().to_string();
                for (n, key) in ["stick-done-step1", "stick-done-step2", "stick-done-step3"]
                    .iter()
                    .enumerate()
                {
                    let text = self.loc.tr_args(key, &[("path", Arg::from(path.as_str()))]);
                    ui.add(egui::Label::new(format!("{}. {text}", n + 1)).wrap());
                }
                ui.add_space(style::space(1.0));
                ui.add(egui::Label::new(style::value(path)).wrap());
            }
            Some(Finished::Cancelled) => {
                ui.add(
                    egui::Label::new(style::dialog_title(self.loc.tr("stick-cancelled"))).wrap(),
                );
            }
            Some(Finished::Failed(msg)) => {
                ui.label(style::dialog_title(self.loc.tr("stick-failed")));
                error_label(ui, &self.loc, msg);
            }
            None => {}
        }
        if self.stick.leftover > 0 {
            ui.add_space(style::space(1.0));
            let text = self.loc.tr_args(
                "stick-leftover",
                &[(
                    "size",
                    Arg::from(format::size(&self.loc, self.stick.leftover)),
                )],
            );
            style::notice(ui, style::Tone::Normal, |ui| {
                ui.add(egui::Label::new(style::note(text)).wrap());
            });
        }
        ui.add_space(style::space(2.0));
        ui.horizontal(|ui| {
            if style::secondary(ui, true, &self.loc.tr("stick-done-again")).clicked() {
                again = true;
            }
        });
        if again {
            self.stick.result = None;
            self.stick.checked = None;
        }
    }

    /// „Auf dem Stick sind: …“ – nur, was vollständig da ist.
    fn stick_done_lines(&self, plan: &Plan, report: &Report, catalog: &Catalog) -> Vec<String> {
        let lang = self.loc.lang();
        let ok = |kind: Kind, id: &str| {
            plan.items
                .iter()
                .zip(&report.outcomes)
                .filter(|(i, _)| i.kind == kind && i.id == id)
                .all(|(_, o)| o.ok())
        };
        let mut lines = Vec::new();
        let launchers: Vec<&str> = plan
            .items
            .iter()
            .zip(&report.outcomes)
            .filter(|(i, o)| i.kind == Kind::Launcher && o.ok())
            .filter_map(|(i, _)| i.platform.as_deref())
            .collect();
        if !launchers.is_empty() {
            lines.push(self.loc.tr_args(
                "stick-done-launcher",
                &[(
                    "systems",
                    Arg::from(systems(&self.loc, launchers.into_iter())),
                )],
            ));
        }
        let ids = |kind: Kind| -> Vec<String> {
            let mut seen = BTreeSet::new();
            plan.items
                .iter()
                .filter(|i| i.kind == kind && seen.insert(i.id.clone()) && ok(kind, &i.id))
                .map(|i| match kind {
                    Kind::Module => catalog
                        .module(&i.id)
                        .map_or(i.id.clone(), |m| display_name(&m.name, &m.id, lang)),
                    _ => catalog
                        .pack(&i.id)
                        .map_or(i.id.clone(), |p| display_name(&p.name, &p.id, lang)),
                })
                .collect()
        };
        let modules = ids(Kind::Module);
        let packs = ids(Kind::Pack);
        if !modules.is_empty() {
            lines.push(self.loc.tr_args(
                "stick-done-modules",
                &[("names", Arg::from(modules.join(", ")))],
            ));
        }
        if !packs.is_empty() {
            lines.push(self.loc.tr_args(
                "stick-done-packs",
                &[("names", Arg::from(packs.join(", ")))],
            ));
        }
        lines
    }
}

// ----------------------------------------------------------------------
// Nur für Bilder (`--debug-screenshot`)

#[cfg(feature = "screenshot")]
impl FunklochApp {
    /// Zustände der Stick-Ansicht vorführen: `stick-auswahl`, `stick-laeuft`,
    /// `stick-fertig`, `stick-gefunden`. Ziel ist ein Ordner unter dem
    /// Temp-Verzeichnis (für echte Platzangaben).
    pub(super) fn shot_stick(&mut self, state: &str) {
        if !state.starts_with("stick") || self.stick_catalog().is_none() {
            return;
        }
        if state == "stick-gefunden" {
            if self.stick.found.is_none() {
                self.stick.found = Some(PathBuf::from("/Volumes/FUNKLOCH"));
            }
            return;
        }
        if self.view != View::Stick && self.stick.target.is_none() {
            self.stick_open();
            let t = std::env::temp_dir().join("funkloch-stick-bild");
            let _ = std::fs::create_dir_all(&t);
            self.stick.target = Some(t);
        }
        self.view = View::Stick;
        self.stick_recheck();
        let Some(checked) = &self.stick.checked else {
            return;
        };
        let plan = checked.plan.clone();
        let Some((vc, _)) = self.stick_catalog() else {
            return;
        };
        let catalog = vc.catalog.clone();
        let target = self.stick.target.clone().unwrap_or_default();
        match state {
            "stick-laeuft" if self.stick.job.is_none() => {
                let (_tx, rx) = channel();
                let total = plan.total_size();
                let step = plan.items.len().min(3);
                let name = plan
                    .items
                    .get(step)
                    .map(|i| i.name.clone())
                    .unwrap_or_default();
                self.stick.job = Some(Job {
                    rx,
                    cancel: Arc::new(AtomicBool::new(false)),
                    cancel_requested: false,
                    done: total / 3,
                    total,
                    step: (step, plan.items.len(), name),
                    plan,
                    target,
                    catalog,
                });
            }
            "stick-fertig" if self.stick.result.is_none() => {
                let n = plan.items.len();
                let outcomes = (0..n)
                    .map(|i| {
                        // Eine Datei fehlt (kein Internet), der Rest ist da.
                        if i + 1 == n && n > 1 {
                            Outcome::Failed(Error::Offline {
                                url: "https://example.org".into(),
                                detail: "offline".into(),
                            })
                        } else {
                            Outcome::Downloaded
                        }
                    })
                    .collect();
                self.stick.result = Some(Finished::Done {
                    plan: Box::new(plan),
                    report: Report { outcomes },
                    target,
                    catalog: Box::new(catalog),
                });
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use funkloch_core::catalog::FileRef;
    use funkloch_core::stick::Item;

    fn item(size: u64, installed: bool) -> Item {
        Item {
            kind: Kind::Pack,
            id: "x".into(),
            version: "1".into(),
            platform: None,
            file: FileRef {
                url: "x.bin".into(),
                sha256: "0".repeat(64),
                size,
            },
            name: "x.bin".into(),
            dest: "x.bin".into(),
            installed: installed.then(|| PathBuf::from("/x")),
        }
    }

    fn check(split: Vec<usize>) -> TargetCheck {
        TargetCheck {
            free: None,
            filesystem: Some("vfat".into()),
            needed: 0,
            present: 0,
            too_large: Vec::new(),
            split,
        }
    }

    #[test]
    fn temp_space_is_largest_downloaded_split_file() {
        let plan = Plan {
            items: vec![
                item(5_000, false),
                item(9_000, true), // installiert: kein Download
                item(7_000, false),
                item(100, false), // wird nicht aufgeteilt
            ],
            ..Plan::default()
        };
        assert_eq!(temp_space_needed(&plan, &check(vec![0, 1, 2])), 7_000);
        assert_eq!(temp_space_needed(&plan, &check(vec![1])), 0);
        assert_eq!(temp_space_needed(&plan, &check(vec![])), 0);
    }

    #[test]
    fn fat_texts_resolve_their_arguments() {
        let loc = crate::i18n::load();
        let t = loc.tr_args(
            "stick-hint-fat",
            &[("version", Arg::from(stick::PARTS_SINCE_LAUNCHER))],
        );
        assert!(t.contains(stick::PARTS_SINCE_LAUNCHER), "{t}");
        assert!(!t.contains('{'), "{t}");
        let t = loc.tr_args("stick-hint-temp", &[("size", Arg::from("7 GB"))]);
        assert!(t.contains("7 GB") && !t.contains('{'), "{t}");
    }

    #[test]
    fn big_files_are_accepted_on_fat_in_parts() {
        let big = FAT_MAX_FILE + 1;
        assert!(!stick::target_holds(Some("vfat"), big));
        assert!(stick::target_accepts(Some("vfat"), big));
        assert!(stick::target_accepts(Some("exfat"), big));
    }
}
