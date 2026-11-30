//! Hauptfenster: Bibliothek, Katalog, Quellen und Einstellungen.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

use eframe::egui::{self, Color32, RichText};
use funkloch_core::catalog::{
    load_local_catalog, localized, CatalogLocation, ModuleEntry, PackEntry, VerifiedCatalog,
};
use funkloch_core::i18n::{Arg, Localizer};
use funkloch_core::install::Installer;
use funkloch_core::names::compare_versions;
use funkloch_core::paths::{available_space, dir_size, resolve_data_dir, DataDir};
use funkloch_core::selfupdate::{self, Target, UpdateOffer};
use funkloch_core::state::{Source, State};
use funkloch_core::{cache, Error, VerifyingKey};

use crate::format;
use crate::online::{self, Fetched, NetConfig};
use crate::worker::{Event, Job, Task, Worker, UPDATE_JOB_ID, VERSION};

/// Farben für Hinweise.
const GREEN: Color32 = Color32::from_rgb(60, 160, 80);
const ORANGE: Color32 = Color32::from_rgb(200, 140, 40);
const RED: Color32 = Color32::from_rgb(220, 70, 60);

/// Größe für wichtige Schaltflächen.
const BIG_BUTTON: egui::Vec2 = egui::vec2(170.0, 44.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Library,
    Catalog,
    Sources,
    Settings,
}

/// Verbindungszustand – Ergebnis des letzten Katalogabrufs aus dem Netz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NetStatus {
    /// Es gibt keine Quelle im Netz.
    LocalOnly,
    /// Noch nicht abgerufen (z. B. automatische Suche ausgeschaltet).
    Unknown,
    /// Abruf läuft.
    Checking,
    /// Der letzte Abruf hat das Netz erreicht.
    Online,
    /// Der letzte Abruf hat keine Verbindung bekommen.
    Offline,
}

/// Zustand einer Quelle.
enum SourceStatus {
    /// Katalog frisch geladen und geprüft.
    Ok(Box<VerifiedCatalog>),
    /// Quelle nicht lesbar, aber eine geprüfte Kopie ist vorhanden.
    Cached(Box<VerifiedCatalog>, Message),
    /// Quelle nicht nutzbar.
    Failed(Message),
    /// Wird gerade aus dem Netz geladen.
    Loading,
}

impl SourceStatus {
    fn catalog(&self) -> Option<&VerifiedCatalog> {
        match self {
            SourceStatus::Ok(c) | SourceStatus::Cached(c, _) => Some(c),
            SourceStatus::Failed(_) | SourceStatus::Loading => None,
        }
    }
}

struct SourceView {
    source: Source,
    status: SourceStatus,
    /// Die eingebaute Standardquelle.
    builtin: bool,
}

/// Eine Meldung für die Nutzerin/den Nutzer plus technische Einzelheiten.
#[derive(Clone)]
struct Message {
    text: String,
    detail: Option<String>,
    /// Nur „keine Verbindung“ – leise anzeigen, nicht als Fehler.
    offline: bool,
}

impl Message {
    fn from_error(loc: &Localizer, e: &Error) -> Self {
        Self {
            text: loc.error(e),
            detail: Some(e.to_string()),
            offline: e.is_offline(),
        }
    }

    fn plain(text: String) -> Self {
        Self {
            text,
            detail: None,
            offline: false,
        }
    }
}

#[derive(Clone)]
enum Notice {
    Success(String),
    Info(String),
    Error(Message),
}

/// Laufender Auftrag mit Fortschritt.
struct Running {
    job: Job,
    done: u64,
    total: u64,
    cancel_requested: bool,
}

/// Wartet auf Bestätigung durch den Nutzer.
enum Confirm {
    Install {
        label: String,
        size: u64,
        task: Task,
    },
    Remove {
        label: String,
        task: Task,
    },
}

/// Ein Eintrag aus irgendeinem Katalog, mit seiner Quelle.
enum Offer<'a> {
    Module(&'a ModuleEntry, &'a CatalogLocation),
    Pack(&'a PackEntry, &'a CatalogLocation),
}

pub struct FunklochApp {
    loc: Localizer,
    trusted: Vec<VerifyingKey>,
    installer: Option<Installer>,
    startup_error: Option<(Message, Option<PathBuf>)>,
    state: State,
    sources: Vec<SourceView>,
    sizes: HashMap<String, u64>,
    view: View,
    worker: Option<Worker>,
    queue: VecDeque<Job>,
    running: Option<Running>,
    next_job: u64,
    path_input: String,
    confirm: Option<Confirm>,
    notices: Vec<Notice>,
    // Netz und Selbstaktualisierung
    net_cfg: NetConfig,
    fetch_tx: Sender<Fetched>,
    fetch_rx: Receiver<Fetched>,
    generation: u64,
    pending: usize,
    reached: bool,
    net_status: NetStatus,
    manual_check: bool,
    target: Option<Target>,
    update: Option<UpdateOffer>,
    update_blocker: Option<Message>,
    restarting: bool,
    ctx: Option<egui::Context>,
}

impl FunklochApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        loc: Localizer,
        data_dir: Option<PathBuf>,
    ) -> Self {
        setup_style(&cc.egui_ctx);
        let net_cfg = NetConfig::from_env();
        let (fetch_tx, fetch_rx) = channel();
        let mut app = Self {
            loc,
            trusted: net_cfg.trusted.clone(),
            installer: None,
            startup_error: None,
            state: State::default(),
            sources: Vec::new(),
            sizes: HashMap::new(),
            view: View::Library,
            worker: None,
            queue: VecDeque::new(),
            running: None,
            next_job: 1,
            path_input: String::new(),
            confirm: None,
            notices: Vec::new(),
            net_cfg,
            fetch_tx,
            fetch_rx,
            generation: 0,
            pending: 0,
            reached: false,
            net_status: NetStatus::Unknown,
            manual_check: false,
            target: None,
            update: None,
            update_blocker: None,
            restarting: false,
            ctx: Some(cc.egui_ctx.clone()),
        };
        let root = match resolve_data_dir(data_dir) {
            Ok(r) => r,
            Err(e) => {
                app.startup_error = Some((Message::from_error(&app.loc, &e), None));
                return app;
            }
        };
        let data = match DataDir::open(&root) {
            Ok(d) => d,
            Err(e) => {
                app.startup_error = Some((Message::from_error(&app.loc, &e), Some(root)));
                return app;
            }
        };
        let installer = Installer::new(data, VERSION).with_net(app.net_cfg.net.clone());
        installer.clean_downloads();
        match Worker::spawn(installer.clone(), cc.egui_ctx.clone()) {
            Ok(w) => app.worker = Some(w),
            Err(e) => {
                let err = Error::io(installer.data().root(), e);
                app.startup_error = Some((Message::from_error(&app.loc, &err), Some(root)));
                return app;
            }
        }
        app.installer = Some(installer);
        app.setup_self_update();
        app.reload_state();
        // Beim Start im Hintergrund nachsehen – außer, das ist ausgeschaltet.
        app.reload_sources(app.state.settings.auto_update_check);
        if !app.state.modules.is_empty() || !app.state.packs.is_empty() {
            app.view = View::Library;
        } else if app.sources.is_empty() {
            app.view = View::Sources;
        } else {
            app.view = View::Catalog;
        }
        app
    }

    /// Ermittelt das laufende Programm, räumt Reste früherer Updates auf und
    /// prüft, ob sich Funkloch an seinem Ort selbst ersetzen darf.
    fn setup_self_update(&mut self) {
        match Target::current() {
            Ok(target) => {
                let t = target.clone();
                // Unter Windows ist die alte .exe kurz nach dem Neustart evtl.
                // noch in Benutzung – deshalb zweimal versuchen.
                let _ = std::thread::Builder::new()
                    .name("funkloch-cleanup".into())
                    .spawn(move || {
                        selfupdate::cleanup_leftovers(&t);
                        std::thread::sleep(std::time::Duration::from_secs(5));
                        selfupdate::cleanup_leftovers(&t);
                    });
                if let Err(e) = selfupdate::check_writable(&target) {
                    self.update_blocker = Some(Message::from_error(&self.loc, &e));
                }
                self.target = Some(target);
            }
            Err(e) => self.update_blocker = Some(Message::from_error(&self.loc, &e)),
        }
    }

    // ------------------------------------------------------------------
    // Daten laden

    fn reload_state(&mut self) {
        let Some(installer) = &self.installer else {
            return;
        };
        match State::load(installer.data()) {
            Ok(s) => self.state = s,
            Err(e) => {
                let msg = Message::from_error(&self.loc, &e);
                self.notices.push(Notice::Error(msg));
            }
        }
        self.sizes.clear();
        for m in self.state.modules.values() {
            if let Ok(p) = installer.module_path(m) {
                self.sizes.insert(format!("m:{}", m.id), dir_size(&p));
            }
        }
        for p in self.state.packs.values() {
            if let Ok(path) = installer.pack_path(p) {
                self.sizes.insert(format!("p:{}", p.id), dir_size(&path));
            }
        }
    }

    /// Alle Quellen: zuerst die eingebaute Standardquelle (falls an), dann die eigenen.
    fn effective_sources(&self) -> Vec<(Source, bool)> {
        let mut out = Vec::new();
        if self.state.settings.default_source {
            out.push((
                Source::Url {
                    url: self.net_cfg.default_url.clone(),
                },
                true,
            ));
        }
        for s in &self.state.sources {
            if !out.iter().any(|(x, _)| x == s) {
                out.push((s.clone(), false));
            }
        }
        out
    }

    /// Lädt alle Quellen neu. Lokale Ordner sofort, Quellen im Netz im
    /// Hintergrund – aber nur, wenn `fetch_remote` gesetzt ist. Sonst wird die
    /// zuletzt geprüfte Kopie gezeigt (kein Netzzugriff).
    fn reload_sources(&mut self, fetch_remote: bool) {
        let Some(installer) = &self.installer else {
            return;
        };
        let data = installer.data().clone();
        self.generation += 1;
        let mut urls = Vec::new();
        let mut views = Vec::new();
        for (source, builtin) in self.effective_sources() {
            let status = match &source {
                Source::LocalFolder { .. } => load_source(&self.loc, &data, &self.trusted, &source),
                Source::Url { url } if fetch_remote => {
                    urls.push(url.clone());
                    SourceStatus::Loading
                }
                Source::Url { url } => {
                    let msg = Message {
                        offline: true,
                        ..Message::plain(self.loc.tr("sources-not-fetched"))
                    };
                    match online::load_cached(&data, url, &self.trusted) {
                        Some(vc) => SourceStatus::Cached(Box::new(vc), msg),
                        None => SourceStatus::Failed(msg),
                    }
                }
            };
            views.push(SourceView {
                source,
                status,
                builtin,
            });
        }
        self.sources = views;
        let has_remote = self
            .sources
            .iter()
            .any(|v| matches!(v.source, Source::Url { .. }));
        if !urls.is_empty() {
            self.pending = urls.len();
            self.reached = false;
            self.net_status = NetStatus::Checking;
            if let Some(ctx) = self.ctx.clone() {
                online::spawn_fetch(
                    self.net_cfg.clone(),
                    data,
                    urls,
                    self.generation,
                    self.fetch_tx.clone(),
                    ctx,
                );
            }
        } else {
            self.pending = 0;
            if !has_remote {
                self.net_status = NetStatus::LocalOnly;
            } else if !matches!(self.net_status, NetStatus::Online | NetStatus::Offline) {
                self.net_status = NetStatus::Unknown;
            }
        }
        self.recompute_update();
    }

    /// Ergebnisse der Hintergrund-Abrufe übernehmen.
    fn poll_fetch(&mut self) {
        let results: Vec<Fetched> = self.fetch_rx.try_iter().collect();
        for f in results {
            if f.generation != self.generation {
                continue;
            }
            let status = match f.result {
                Ok(vc) => {
                    self.reached = true;
                    SourceStatus::Ok(Box::new(vc))
                }
                Err(e) => {
                    if !e.is_offline() {
                        self.reached = true;
                    }
                    let msg = Message::from_error(&self.loc, &e);
                    match f.cached {
                        Some(vc) => SourceStatus::Cached(Box::new(vc), msg),
                        None => SourceStatus::Failed(msg),
                    }
                }
            };
            if let Some(v) = self
                .sources
                .iter_mut()
                .find(|v| matches!(&v.source, Source::Url { url } if *url == f.url))
            {
                v.status = status;
            }
            self.pending = self.pending.saturating_sub(1);
            if self.pending == 0 {
                self.net_status = if self.reached {
                    NetStatus::Online
                } else {
                    NetStatus::Offline
                };
                self.recompute_update();
                if std::mem::take(&mut self.manual_check) {
                    self.report_manual_check();
                }
            }
        }
    }

    /// Neueste Launcher-Version aus allen geprüften Katalogen.
    fn recompute_update(&mut self) {
        self.update = match &self.target {
            Some(_) => selfupdate::find_update(
                VERSION,
                self.sources.iter().filter_map(|s| s.status.catalog()),
            ),
            None => None,
        };
    }

    /// „Nach Updates suchen“ (Schaltfläche).
    fn check_for_updates(&mut self) {
        self.manual_check = true;
        self.reload_sources(true);
        if self.pending == 0 {
            // Keine Quelle im Netz – sofort Bescheid geben.
            self.manual_check = false;
            self.report_manual_check();
        }
    }

    fn report_manual_check(&mut self) {
        if let Some(u) = &self.update {
            let text = self
                .loc
                .tr_args("update-available", &[("version", Arg::from(&u.version))]);
            self.notices.push(Notice::Info(text));
        } else if self.net_status == NetStatus::Offline {
            // Leise: kein Fehler, nur ein Hinweis.
            self.notices
                .push(Notice::Info(self.loc.tr("update-check-offline")));
        } else if self.net_status == NetStatus::LocalOnly {
            self.notices
                .push(Notice::Info(self.loc.tr("update-check-no-source")));
        } else {
            self.notices.push(Notice::Success(
                self.loc
                    .tr_args("update-up-to-date", &[("version", Arg::from(VERSION))]),
            ));
        }
    }

    fn set_settings(&mut self, change: impl FnOnce(&mut funkloch_core::state::Settings)) {
        let Some(installer) = &self.installer else {
            return;
        };
        match State::update(installer.data(), |s| change(&mut s.settings)) {
            Ok(s) => self.state = s,
            Err(e) => self
                .notices
                .push(Notice::Error(Message::from_error(&self.loc, &e))),
        }
    }

    fn start_update(&mut self) {
        let (Some(offer), Some(target)) = (self.update.clone(), self.target.clone()) else {
            return;
        };
        let label = self.loc.tr_args(
            "update-job-label",
            &[("version", Arg::from(&offer.version))],
        );
        self.enqueue(label, Task::UpdateLauncher(Box::new(offer), target));
    }

    /// Nach erfolgreichem Austausch: neue Version starten, dieses Fenster schließen.
    fn restart_after_update(&mut self, ctx: &egui::Context) {
        let Some(target) = &self.target else {
            return;
        };
        match crate::restart::restart(target) {
            Ok(()) => {
                self.restarting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => {
                let err = Error::io(target.program(), e);
                self.notices.push(Notice::Error(Message {
                    text: self.loc.tr("update-restart-manually"),
                    detail: Some(err.to_string()),
                    offline: false,
                }));
            }
        }
    }

    fn add_source_input(&mut self, input: &str) {
        let input = input.trim();
        let lower = input.to_ascii_lowercase();
        if lower.starts_with("https://") || lower.starts_with("http://") {
            self.add_url_source(input);
        } else {
            self.add_source(PathBuf::from(input));
        }
    }

    fn add_url_source(&mut self, url: &str) {
        let Some(installer) = &self.installer else {
            return;
        };
        let checked = CatalogLocation::url(url).and_then(|l| {
            self.net_cfg.net.check_url(l.catalog_url())?;
            Ok(l)
        });
        let location = match checked {
            Ok(l) => l,
            Err(e) => {
                self.notices
                    .push(Notice::Error(Message::from_error(&self.loc, &e)));
                return;
            }
        };
        let source = Source::Url {
            url: location.catalog_url().to_string(),
        };
        if self.effective_sources().iter().any(|(s, _)| *s == source) {
            self.notices
                .push(Notice::Info(self.loc.tr("sources-already-added")));
            return;
        }
        match State::update(installer.data(), |s| s.sources.push(source)) {
            Ok(s) => {
                self.state = s;
                self.path_input.clear();
                self.notices
                    .push(Notice::Success(self.loc.tr("sources-added")));
                self.reload_sources(true);
            }
            Err(e) => self
                .notices
                .push(Notice::Error(Message::from_error(&self.loc, &e))),
        }
    }

    fn add_source(&mut self, path: PathBuf) {
        let Some(installer) = &self.installer else {
            return;
        };
        if !path.is_dir() {
            self.notices
                .push(Notice::Error(Message::plain(self.loc.tr_args(
                    "sources-not-a-folder",
                    &[("path", Arg::from(path.display().to_string()))],
                ))));
            return;
        }
        let source = Source::LocalFolder { path };
        if self.state.sources.contains(&source) {
            self.notices
                .push(Notice::Info(self.loc.tr("sources-already-added")));
            return;
        }
        let new_source = source.clone();
        match State::update(installer.data(), |s| s.sources.push(new_source)) {
            Ok(s) => {
                self.state = s;
                self.reload_sources(false);
                let ok = self
                    .sources
                    .iter()
                    .find(|v| v.source == source)
                    .is_some_and(|v| matches!(v.status, SourceStatus::Ok(_)));
                if ok {
                    self.notices
                        .push(Notice::Success(self.loc.tr("sources-added")));
                }
                self.path_input.clear();
            }
            Err(e) => self
                .notices
                .push(Notice::Error(Message::from_error(&self.loc, &e))),
        }
    }

    fn remove_source(&mut self, source: &Source) {
        let Some(installer) = &self.installer else {
            return;
        };
        match State::update(installer.data(), |s| s.sources.retain(|x| x != source)) {
            Ok(s) => {
                self.state = s;
                self.sources.retain(|v| &v.source != source);
            }
            Err(e) => self
                .notices
                .push(Notice::Error(Message::from_error(&self.loc, &e))),
        }
    }

    // ------------------------------------------------------------------
    // Aufträge

    fn enqueue(&mut self, label: String, task: Task) {
        let job = Job {
            id: self.next_job,
            label,
            task,
        };
        self.next_job += 1;
        self.queue.push_back(job);
        self.start_next();
    }

    fn start_next(&mut self) {
        if self.running.is_some() {
            return;
        }
        let (Some(worker), Some(job)) = (&self.worker, self.queue.pop_front()) else {
            return;
        };
        if worker.submit(job.clone()) {
            self.running = Some(Running {
                job,
                done: 0,
                total: 0,
                cancel_requested: false,
            });
        }
    }

    fn is_busy_with(&self, id: &str) -> bool {
        self.running
            .as_ref()
            .is_some_and(|r| r.job.target_id() == id)
            || self.queue.iter().any(|j| j.target_id() == id)
    }

    fn poll_worker(&mut self) {
        let Some(worker) = &self.worker else {
            return;
        };
        let mut finished = false;
        let mut updated = false;
        for ev in worker.poll() {
            match ev {
                Event::Progress { id, done, total } => {
                    if let Some(r) = self.running.as_mut().filter(|r| r.job.id == id) {
                        r.done = done;
                        r.total = total;
                    }
                }
                Event::Finished { id } => {
                    if let Some(r) = self.running.take_if(|r| r.job.id == id) {
                        let key = match r.job.task {
                            Task::InstallModule(..) | Task::InstallPack(..) => "job-installed",
                            Task::RemoveModule(_) | Task::RemovePack(_) => "job-removed",
                            Task::UpdateLauncher(..) => {
                                updated = true;
                                "update-installed"
                            }
                        };
                        self.notices.push(Notice::Success(
                            self.loc.tr_args(key, &[("name", Arg::from(r.job.label))]),
                        ));
                    }
                    finished = true;
                }
                Event::Failed { id, error } => {
                    if let Some(r) = self.running.take_if(|r| r.job.id == id) {
                        if matches!(error, Error::Cancelled) {
                            self.notices.push(Notice::Info(
                                self.loc
                                    .tr_args("job-cancelled", &[("name", Arg::from(r.job.label))]),
                            ));
                        } else {
                            let reason = self.loc.error(&error);
                            self.notices.push(Notice::Error(Message {
                                text: self.loc.tr_args(
                                    "job-failed",
                                    &[
                                        ("name", Arg::from(r.job.label)),
                                        ("reason", Arg::from(reason)),
                                    ],
                                ),
                                detail: Some(error.to_string()),
                                offline: error.is_offline(),
                            }));
                        }
                    }
                    finished = true;
                }
            }
        }
        if finished {
            self.reload_state();
            self.start_next();
        }
        if updated {
            if let Some(ctx) = self.ctx.clone() {
                self.restart_after_update(&ctx);
            }
        }
    }

    // ------------------------------------------------------------------
    // Oberfläche

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.heading(RichText::new(self.loc.tr("app-name")).strong());
            ui.add_space(12.0);
            for (view, key) in [
                (View::Library, "nav-library"),
                (View::Catalog, "nav-catalog"),
                (View::Sources, "nav-sources"),
                (View::Settings, "nav-settings"),
            ] {
                let selected = self.view == view;
                let text = RichText::new(self.loc.tr(key)).size(20.0);
                if ui
                    .add(egui::Button::selectable(selected, text).min_size(egui::vec2(130.0, 40.0)))
                    .clicked()
                {
                    self.view = view;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Zeigt das Ergebnis des letzten Katalogabrufs aus dem Netz.
                let (key, color) = match self.net_status {
                    NetStatus::LocalOnly => ("status-offline-local", ORANGE),
                    NetStatus::Unknown => ("status-unknown", ui.visuals().weak_text_color()),
                    NetStatus::Checking => ("status-checking", ui.visuals().weak_text_color()),
                    NetStatus::Online => ("status-online", GREEN),
                    NetStatus::Offline => ("status-offline", ORANGE),
                };
                ui.label(RichText::new(self.loc.tr(key)).color(color))
                    .on_hover_text(self.loc.tr(&format!("{key}-hint")));
            });
        });
        ui.add_space(6.0);
        self.update_banner(ui);
    }

    /// Gut sichtbarer Hinweis auf eine neue Version mit EINER Schaltfläche.
    fn update_banner(&mut self, ui: &mut egui::Ui) {
        let Some(offer) = &self.update else {
            return;
        };
        let version = offer.version.clone();
        let busy = self.is_busy_with(UPDATE_JOB_ID);
        let mut clicked = false;
        egui::Frame::group(ui.style())
            .fill(ui.visuals().selection.bg_fill.gamma_multiply(0.35))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(
                            self.loc
                                .tr_args("update-available", &[("version", Arg::from(&version))]),
                        )
                        .size(20.0)
                        .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(block) = &self.update_blocker {
                            error_label(ui, &self.loc, block);
                            return;
                        }
                        let text = if busy || self.restarting {
                            "update-busy"
                        } else {
                            "update-now"
                        };
                        let button = egui::Button::new(RichText::new(self.loc.tr(text)).size(20.0))
                            .min_size(BIG_BUTTON);
                        if ui.add_enabled(!busy && !self.restarting, button).clicked() {
                            clicked = true;
                        }
                    });
                });
            });
        ui.add_space(6.0);
        if clicked {
            self.start_update();
        }
    }

    fn bottom_bar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        if let Some(r) = &mut self.running {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(
                        self.loc
                            .tr_args("job-running", &[("name", Arg::from(&r.job.label))]),
                    )
                    .strong(),
                );
                if matches!(r.job.task, Task::InstallModule(..) | Task::InstallPack(..)) {
                    let cancel = egui::Button::new(self.loc.tr("job-cancel"));
                    if ui.add_enabled(!r.cancel_requested, cancel).clicked() {
                        r.cancel_requested = true;
                        if let Some(w) = &self.worker {
                            w.cancel_current();
                        }
                    }
                }
            });
            if r.total > 0 {
                let frac = r.done as f32 / r.total as f32;
                let text = self.loc.tr_args(
                    "job-progress",
                    &[
                        ("done", Arg::from(format::size(&self.loc, r.done))),
                        ("total", Arg::from(format::size(&self.loc, r.total))),
                    ],
                );
                ui.add(egui::ProgressBar::new(frac).text(text).desired_height(26.0));
            } else {
                ui.add(
                    egui::ProgressBar::new(0.0)
                        .animate(true)
                        .desired_height(26.0),
                );
            }
            if !self.queue.is_empty() {
                ui.label(
                    self.loc
                        .tr_args("job-queued", &[("count", Arg::from(self.queue.len()))]),
                );
            }
        }
        let mut dismiss = None;
        for (i, n) in self.notices.iter().enumerate().rev().take(3) {
            ui.horizontal(|ui| {
                let (text, color, detail) = match n {
                    Notice::Success(t) => (t.as_str(), Color32::from_rgb(60, 160, 80), None),
                    Notice::Info(t) => (t.as_str(), ui.visuals().text_color(), None),
                    Notice::Error(m) => (
                        m.text.as_str(),
                        if m.offline { ORANGE } else { RED },
                        m.detail.as_deref(),
                    ),
                };
                if ui.button(self.loc.tr("notice-dismiss")).clicked() {
                    dismiss = Some(i);
                }
                let label = ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
                if let Some(d) = detail {
                    label.on_hover_text(
                        self.loc
                            .tr_args("notice-detail", &[("detail", Arg::from(d))]),
                    );
                }
            });
        }
        if let Some(i) = dismiss {
            self.notices.remove(i);
        }
        ui.add_space(4.0);
    }

    fn library_view(&mut self, ui: &mut egui::Ui) {
        let Some(installer) = &self.installer else {
            return;
        };
        ui.heading(self.loc.tr("library-title"));
        let total: u64 = self.sizes.values().sum();
        ui.label(self.loc.tr_args(
            "library-storage",
            &[
                ("used", Arg::from(format::size(&self.loc, total))),
                (
                    "path",
                    Arg::from(installer.data().root().display().to_string()),
                ),
            ],
        ));
        if let Some(free) = available_space(installer.data().root()) {
            ui.label(self.loc.tr_args(
                "library-free",
                &[("free", Arg::from(format::size(&self.loc, free)))],
            ));
        }
        ui.add_space(8.0);

        if self.state.modules.is_empty() && self.state.packs.is_empty() {
            ui.add_space(20.0);
            ui.label(RichText::new(self.loc.tr("library-empty")).size(20.0));
            ui.add_space(8.0);
            if ui
                .add(
                    egui::Button::new(RichText::new(self.loc.tr("library-go-catalog")).size(20.0))
                        .min_size(BIG_BUTTON),
                )
                .clicked()
            {
                self.view = View::Catalog;
            }
            return;
        }

        let mut remove = None;
        ui.label(
            RichText::new(self.loc.tr("library-modules"))
                .size(22.0)
                .strong(),
        );
        if self.state.modules.is_empty() {
            ui.label(self.loc.tr("library-no-modules"));
        }
        for m in self.state.modules.values() {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(display_name(&m.name, &m.id, self.loc.lang()))
                                .size(20.0)
                                .strong(),
                        );
                        ui.label(
                            self.loc
                                .tr_args("label-version", &[("version", Arg::from(&m.version))]),
                        );
                        let size = self.sizes.get(&format!("m:{}", m.id)).copied().unwrap_or(0);
                        ui.label(self.loc.tr_args(
                            "label-disk-usage",
                            &[("size", Arg::from(format::size(&self.loc, size)))],
                        ));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let busy = self.is_busy_with(&m.id);
                        if ui
                            .add_enabled(!busy, egui::Button::new(self.loc.tr("action-remove")))
                            .clicked()
                        {
                            remove = Some(Confirm::Remove {
                                label: display_name(&m.name, &m.id, self.loc.lang()),
                                task: Task::RemoveModule(m.id.clone()),
                            });
                        }
                        // Starten folgt in Meilenstein M2.
                        ui.add_enabled(
                            false,
                            egui::Button::new(
                                RichText::new(self.loc.tr("action-start")).size(20.0),
                            )
                            .min_size(BIG_BUTTON),
                        )
                        .on_disabled_hover_text(self.loc.tr("action-start-later"));
                    });
                });
            });
        }

        ui.add_space(12.0);
        ui.label(
            RichText::new(self.loc.tr("library-packs"))
                .size(22.0)
                .strong(),
        );
        if self.state.packs.is_empty() {
            ui.label(self.loc.tr("library-no-packs"));
        }
        for p in self.state.packs.values() {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(display_name(&p.name, &p.id, self.loc.lang()))
                                .size(20.0)
                                .strong(),
                        );
                        ui.label(
                            self.loc
                                .tr_args("label-version", &[("version", Arg::from(&p.version))]),
                        );
                        let size = self.sizes.get(&format!("p:{}", p.id)).copied().unwrap_or(0);
                        ui.label(self.loc.tr_args(
                            "label-disk-usage",
                            &[("size", Arg::from(format::size(&self.loc, size)))],
                        ));
                        if !self.state.modules.contains_key(&p.module) {
                            ui.label(
                                RichText::new(self.loc.tr_args(
                                    "label-needs-module",
                                    &[("module", Arg::from(&p.module))],
                                ))
                                .italics(),
                            );
                        }
                        license_block(
                            ui,
                            &self.loc,
                            &p.license,
                            p.attribution.as_deref(),
                            p.source.as_deref(),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let busy = self.is_busy_with(&p.id);
                        if ui
                            .add_enabled(!busy, egui::Button::new(self.loc.tr("action-remove")))
                            .clicked()
                        {
                            remove = Some(Confirm::Remove {
                                label: display_name(&p.name, &p.id, self.loc.lang()),
                                task: Task::RemovePack(p.id.clone()),
                            });
                        }
                    });
                });
            });
        }
        if remove.is_some() {
            self.confirm = remove;
        }
    }

    fn catalog_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading(self.loc.tr("catalog-title"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(self.loc.tr("action-reload")).clicked() {
                    self.reload_sources(true);
                }
            });
        });
        if let Some(installer) = &self.installer {
            if let Some(free) = available_space(installer.data().root()) {
                ui.label(self.loc.tr_args(
                    "library-free",
                    &[("free", Arg::from(format::size(&self.loc, free)))],
                ));
            }
        }
        if self
            .sources
            .iter()
            .any(|s| matches!(s.status, SourceStatus::Loading))
        {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(self.loc.tr("catalog-loading"));
            });
        }
        if self.sources.iter().all(|s| s.status.catalog().is_none()) {
            if self
                .sources
                .iter()
                .any(|s| matches!(s.status, SourceStatus::Loading))
            {
                return;
            }
            ui.add_space(20.0);
            ui.label(RichText::new(self.loc.tr("catalog-empty")).size(20.0));
            ui.add_space(8.0);
            if ui
                .add(
                    egui::Button::new(RichText::new(self.loc.tr("catalog-go-sources")).size(20.0))
                        .min_size(BIG_BUTTON),
                )
                .clicked()
            {
                self.view = View::Sources;
            }
            return;
        }

        let mut action: Option<Confirm> = None;
        for sv in &self.sources {
            let Some(vc) = sv.status.catalog() else {
                continue;
            };
            ui.add_space(10.0);
            ui.label(RichText::new(&vc.catalog.name).size(22.0).strong());
            ui.label(RichText::new(source_label(&sv.source)).small());
            if let SourceStatus::Cached(_, msg) = &sv.status {
                ui.label(
                    RichText::new(
                        self.loc
                            .tr_args("catalog-cached", &[("reason", Arg::from(&msg.text))]),
                    )
                    .color(ORANGE),
                );
            }
            if vc.catalog.modules.is_empty() && vc.catalog.packs.is_empty() {
                ui.label(RichText::new(self.loc.tr("catalog-no-entries")).italics());
            }
            let offers = vc
                .catalog
                .modules
                .iter()
                .map(|m| Offer::Module(m, &vc.location))
                .chain(
                    vc.catalog
                        .packs
                        .iter()
                        .map(|p| Offer::Pack(p, &vc.location)),
                );
            for offer in offers {
                card(ui, |ui| {
                    if let Some(c) = self.offer_row(ui, offer) {
                        action = Some(c);
                    }
                });
            }
        }
        if action.is_some() {
            self.confirm = action;
        }
    }

    /// Eine Zeile im Katalog. Liefert eine Bestätigungsanfrage, wenn geklickt wurde.
    fn offer_row(&self, ui: &mut egui::Ui, offer: Offer<'_>) -> Option<Confirm> {
        let lang = self.loc.lang();
        let (id, name, description, version, kind_key) = match &offer {
            Offer::Module(m, _) => (&m.id, &m.name, &m.description, &m.version, "kind-module"),
            Offer::Pack(p, _) => (&p.id, &p.name, &p.description, &p.version, "kind-pack"),
        };
        let installed_version = match &offer {
            Offer::Module(..) => self.state.modules.get(id).map(|m| m.version.as_str()),
            Offer::Pack(..) => self.state.packs.get(id).map(|p| p.version.as_str()),
        };
        let label = display_name(name, id, lang);
        let mut result = None;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&label).size(20.0).strong());
                    ui.label(RichText::new(self.loc.tr(kind_key)).small());
                });
                let desc = localized(description, lang);
                if !desc.is_empty() {
                    ui.add(egui::Label::new(desc).wrap());
                }
                ui.label(
                    self.loc
                        .tr_args("label-version", &[("version", Arg::from(version))]),
                );
                match &offer {
                    Offer::Module(m, _) => {
                        if let Some(size) = Installer::module_download_size(m) {
                            ui.label(self.loc.tr_args(
                                "label-download-size",
                                &[("size", Arg::from(format::size(&self.loc, size)))],
                            ));
                        }
                    }
                    Offer::Pack(p, _) => {
                        ui.label(self.loc.tr_args(
                            "label-download-size",
                            &[("size", Arg::from(format::size(&self.loc, p.total_size())))],
                        ));
                        if let Some(l) = &p.language {
                            ui.label(
                                self.loc
                                    .tr_args("label-language", &[("language", Arg::from(l))]),
                            );
                        }
                        if !self.state.modules.contains_key(&p.module) {
                            ui.label(
                                RichText::new(self.loc.tr_args(
                                    "label-needs-module",
                                    &[("module", Arg::from(&p.module))],
                                ))
                                .italics(),
                            );
                        }
                        license_block(
                            ui,
                            &self.loc,
                            &p.license,
                            p.attribution.as_deref(),
                            p.source.as_deref(),
                        );
                    }
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.is_busy_with(id) {
                    ui.add_enabled(
                        false,
                        egui::Button::new(RichText::new(self.loc.tr("action-busy")).size(20.0))
                            .min_size(BIG_BUTTON),
                    );
                    return;
                }
                if let Offer::Module(m, _) = &offer {
                    if let Some(installer) = &self.installer {
                        if let Err(e) = installer.check_module(m) {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(self.loc.error(&e))
                                        .color(Color32::from_rgb(220, 70, 60)),
                                )
                                .wrap(),
                            );
                            return;
                        }
                    }
                }
                let (key, newer) = match installed_version {
                    None => ("action-install", true),
                    Some(v) if compare_versions(version, v).is_gt() => ("action-update", true),
                    Some(_) => ("action-installed", false),
                };
                let button = egui::Button::new(RichText::new(self.loc.tr(key)).size(20.0))
                    .min_size(BIG_BUTTON);
                if ui.add_enabled(newer, button).clicked() {
                    result = Some(match offer {
                        Offer::Module(m, loc) => Confirm::Install {
                            label: label.clone(),
                            size: Installer::module_download_size(m).unwrap_or(0),
                            task: Task::InstallModule(loc.clone(), Box::new(m.clone())),
                        },
                        Offer::Pack(p, loc) => Confirm::Install {
                            label: label.clone(),
                            size: p.total_size(),
                            task: Task::InstallPack(loc.clone(), Box::new(p.clone())),
                        },
                    });
                }
                if let (Some(v), true) = (installed_version, newer) {
                    ui.label(
                        self.loc
                            .tr_args("label-installed-version", &[("version", Arg::from(v))]),
                    );
                }
            });
        });
        result
    }

    fn sources_view(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.loc.tr("sources-title"));
        ui.add(egui::Label::new(self.loc.tr("sources-intro")).wrap());
        ui.add_space(8.0);

        card(ui, |ui| {
            ui.label(
                RichText::new(self.loc.tr("sources-add-title"))
                    .size(20.0)
                    .strong(),
            );
            ui.label(self.loc.tr("sources-add-hint"));
            ui.horizontal(|ui| {
                let edit = egui::TextEdit::singleline(&mut self.path_input)
                    .hint_text(self.loc.tr("sources-path-placeholder"))
                    .desired_width(ui.available_width() - BIG_BUTTON.x - 20.0)
                    .min_size(egui::vec2(0.0, 40.0));
                let resp = ui.add(edit);
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let add = ui
                    .add(
                        egui::Button::new(
                            RichText::new(self.loc.tr("sources-add-button")).size(20.0),
                        )
                        .min_size(BIG_BUTTON),
                    )
                    .clicked();
                if (add || enter) && !self.path_input.trim().is_empty() {
                    let input = self.path_input.clone();
                    self.add_source_input(&input);
                }
            });
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(self.loc.tr("sources-list-title"))
                    .size(20.0)
                    .strong(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(self.loc.tr("action-reload")).clicked() {
                    self.reload_sources(true);
                }
            });
        });
        let mut toggle_builtin = None;
        if !self.state.settings.default_source {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(self.loc.tr("sources-builtin-name")).strong());
                        ui.label(RichText::new(&self.net_cfg.default_url).small());
                        ui.label(self.loc.tr("sources-builtin-off"));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(self.loc.tr("sources-builtin-enable")).clicked() {
                            toggle_builtin = Some(true);
                        }
                    });
                });
            });
        }
        if self.sources.is_empty() && self.state.settings.default_source {
            ui.label(self.loc.tr("sources-none"));
        }
        let mut to_remove = None;
        for sv in &self.sources {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        if sv.builtin {
                            ui.label(RichText::new(self.loc.tr("sources-builtin-name")).strong());
                            ui.label(RichText::new(source_label(&sv.source)).small());
                        } else {
                            ui.label(RichText::new(source_label(&sv.source)).strong());
                        }
                        match &sv.status {
                            SourceStatus::Ok(vc) => {
                                ui.label(
                                    RichText::new(self.loc.tr_args(
                                        "sources-status-ok",
                                        &[
                                            ("name", Arg::from(&vc.catalog.name)),
                                            ("modules", Arg::from(vc.catalog.modules.len())),
                                            ("packs", Arg::from(vc.catalog.packs.len())),
                                        ],
                                    ))
                                    .color(Color32::from_rgb(60, 160, 80)),
                                );
                            }
                            SourceStatus::Cached(_, msg) => {
                                error_label(ui, &self.loc, msg);
                                ui.label(self.loc.tr("sources-status-cached"));
                            }
                            SourceStatus::Failed(msg) => error_label(ui, &self.loc, msg),
                            SourceStatus::Loading => {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(self.loc.tr("sources-status-loading"));
                                });
                            }
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if sv.builtin {
                            if ui.button(self.loc.tr("sources-builtin-disable")).clicked() {
                                toggle_builtin = Some(false);
                            }
                        } else if ui.button(self.loc.tr("action-remove-source")).clicked() {
                            to_remove = Some(sv.source.clone());
                        }
                    });
                });
            });
        }
        if let Some(s) = to_remove {
            self.remove_source(&s);
        }
        if let Some(on) = toggle_builtin {
            self.set_settings(|s| s.default_source = on);
            self.reload_sources(on);
        }
    }

    fn settings_view(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.loc.tr("settings-title"));
        ui.add_space(8.0);
        card(ui, |ui| {
            ui.label(
                RichText::new(self.loc.tr("settings-updates-title"))
                    .size(20.0)
                    .strong(),
            );
            ui.label(
                self.loc
                    .tr_args("settings-version", &[("version", Arg::from(VERSION))]),
            );
            ui.add_space(4.0);
            let checking = self.net_status == NetStatus::Checking;
            let button = egui::Button::new(
                RichText::new(self.loc.tr(if checking {
                    "update-checking"
                } else {
                    "update-check"
                }))
                .size(20.0),
            )
            .min_size(egui::vec2(260.0, 44.0));
            if ui.add_enabled(!checking, button).clicked() {
                self.check_for_updates();
            }
            ui.add_space(4.0);
            let mut auto = self.state.settings.auto_update_check;
            if ui
                .checkbox(&mut auto, self.loc.tr("settings-auto-check"))
                .changed()
            {
                self.set_settings(|s| s.auto_update_check = auto);
            }
            ui.add(egui::Label::new(RichText::new(self.loc.tr("settings-privacy")).small()).wrap());
            if let Some(block) = &self.update_blocker {
                ui.add_space(4.0);
                error_label(ui, &self.loc, block);
            }
        });
        if let Some(installer) = &self.installer {
            card(ui, |ui| {
                ui.label(
                    RichText::new(self.loc.tr("settings-storage-title"))
                        .size(20.0)
                        .strong(),
                );
                ui.label(self.loc.tr_args(
                    "settings-storage-path",
                    &[(
                        "path",
                        Arg::from(installer.data().root().display().to_string()),
                    )],
                ));
                ui.add(egui::Label::new(self.loc.tr("startup-error-hint")).wrap());
            });
        }
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(confirm) = &self.confirm else {
            return;
        };
        let mut decision: Option<bool> = None;
        let free = self
            .installer
            .as_ref()
            .and_then(|i| available_space(i.data().root()));
        egui::Modal::new(egui::Id::unique("funkloch-confirm")).show(ctx, |ui| {
            ui.set_max_width(520.0);
            match confirm {
                Confirm::Install { label, size, .. } => {
                    ui.heading(
                        self.loc
                            .tr_args("confirm-install-title", &[("name", Arg::from(label))]),
                    );
                    ui.add_space(6.0);
                    ui.label(self.loc.tr_args(
                        "confirm-size",
                        &[("size", Arg::from(format::size(&self.loc, *size)))],
                    ));
                    let enough = match free {
                        Some(f) => {
                            ui.label(self.loc.tr_args(
                                "confirm-free",
                                &[("free", Arg::from(format::size(&self.loc, f)))],
                            ));
                            f >= *size
                        }
                        None => {
                            ui.label(self.loc.tr("confirm-free-unknown"));
                            true
                        }
                    };
                    if !enough {
                        ui.label(
                            RichText::new(self.loc.tr("confirm-not-enough-space"))
                                .color(Color32::from_rgb(220, 70, 60)),
                        );
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let ok = egui::Button::new(
                            RichText::new(self.loc.tr("confirm-install-yes")).size(20.0),
                        )
                        .min_size(BIG_BUTTON);
                        if ui.add_enabled(enough, ok).clicked() {
                            decision = Some(true);
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(self.loc.tr("confirm-cancel")).size(20.0),
                                )
                                .min_size(BIG_BUTTON),
                            )
                            .clicked()
                        {
                            decision = Some(false);
                        }
                    });
                }
                Confirm::Remove { label, .. } => {
                    ui.heading(
                        self.loc
                            .tr_args("confirm-remove-title", &[("name", Arg::from(label))]),
                    );
                    ui.add_space(6.0);
                    ui.label(self.loc.tr("confirm-remove-text"));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(self.loc.tr("confirm-remove-yes")).size(20.0),
                                )
                                .min_size(BIG_BUTTON),
                            )
                            .clicked()
                        {
                            decision = Some(true);
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(self.loc.tr("confirm-cancel")).size(20.0),
                                )
                                .min_size(BIG_BUTTON),
                            )
                            .clicked()
                        {
                            decision = Some(false);
                        }
                    });
                }
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                decision = Some(false);
            }
        });
        match decision {
            Some(true) => {
                if let Some(
                    Confirm::Install { label, task, .. } | Confirm::Remove { label, task },
                ) = self.confirm.take()
                {
                    self.enqueue(label, task);
                }
            }
            Some(false) => self.confirm = None,
            None => {}
        }
    }

    fn startup_error_view(&self, ui: &mut egui::Ui, msg: &Message, path: Option<&Path>) {
        ui.add_space(30.0);
        ui.heading(self.loc.tr("startup-error-title"));
        ui.add_space(10.0);
        error_label(ui, &self.loc, msg);
        if let Some(p) = path {
            ui.label(self.loc.tr_args(
                "startup-error-path",
                &[("path", Arg::from(p.display().to_string()))],
            ));
        }
        ui.add_space(10.0);
        ui.add(egui::Label::new(self.loc.tr("startup-error-hint")).wrap());
    }

    fn handle_dropped_folders(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        for p in dropped {
            // Wird die catalog.json selbst fallen gelassen, ihren Ordner nehmen.
            let dir = if p.is_file() {
                p.parent().map(Path::to_path_buf).unwrap_or(p)
            } else {
                p
            };
            self.add_source(dir);
            self.view = View::Sources;
        }
    }
}

impl eframe::App for FunklochApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some((msg, path)) = self.startup_error.clone() {
            egui::CentralPanel::default()
                .show(ui, |ui| self.startup_error_view(ui, &msg, path.as_deref()));
            return;
        }
        self.poll_fetch();
        self.poll_worker();
        self.handle_dropped_folders(&ctx);

        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("bottom").show(ui, |ui| self.bottom_bar(ui));
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| match self.view {
                    View::Library => self.library_view(ui),
                    View::Catalog => self.catalog_view(ui),
                    View::Sources => self.sources_view(ui),
                    View::Settings => self.settings_view(ui),
                });
        });
        self.confirm_dialog(&ctx);
    }
}

// ----------------------------------------------------------------------
// Hilfsfunktionen

fn load_source(
    loc: &Localizer,
    data: &DataDir,
    trusted: &[VerifyingKey],
    source: &Source,
) -> SourceStatus {
    match source {
        Source::LocalFolder { path } => match load_local_catalog(path, trusted) {
            Ok(vc) => {
                // Kopie für später (z. B. wenn der Stick fehlt). Fehler hier sind nicht schlimm.
                let _ = cache::store(data, &vc);
                SourceStatus::Ok(Box::new(vc))
            }
            Err(e) => {
                let msg = Message::from_error(loc, &e);
                match CatalogLocation::local_dir(path).and_then(|l| cache::load(data, &l, trusted))
                {
                    Ok(vc) => SourceStatus::Cached(Box::new(vc), msg),
                    Err(_) => SourceStatus::Failed(msg),
                }
            }
        },
        // Quellen im Netz lädt `reload_sources` im Hintergrund.
        Source::Url { .. } => SourceStatus::Loading,
    }
}

fn source_label(source: &Source) -> String {
    match source {
        Source::LocalFolder { path } => path.display().to_string(),
        Source::Url { url } => url.clone(),
    }
}

fn display_name(name: &funkloch_core::catalog::LocalizedText, id: &str, lang: &str) -> String {
    let n = localized(name, lang);
    if n.is_empty() {
        id.to_string()
    } else {
        n.to_string()
    }
}

fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::group(ui.style())
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
    ui.add_space(4.0);
}

fn error_label(ui: &mut egui::Ui, loc: &Localizer, msg: &Message) {
    let color = if msg.offline { ORANGE } else { RED };
    let label = ui.add(egui::Label::new(RichText::new(&msg.text).color(color)).wrap());
    if let Some(d) = &msg.detail {
        label.on_hover_text(loc.tr_args("notice-detail", &[("detail", Arg::from(d))]));
    }
}

/// Lizenz und Namensnennung – Pflicht bei CC BY-SA und ODbL.
fn license_block(
    ui: &mut egui::Ui,
    loc: &Localizer,
    license: &str,
    attribution: Option<&str>,
    source: Option<&str>,
) {
    ui.label(loc.tr_args("label-license", &[("license", Arg::from(license))]));
    if let Some(a) = attribution {
        ui.add(
            egui::Label::new(loc.tr_args("label-attribution", &[("attribution", Arg::from(a))]))
                .wrap(),
        );
    }
    if let Some(s) = source {
        ui.add(egui::Label::new(loc.tr_args("label-source", &[("source", Arg::from(s))])).wrap());
    }
}

/// Große, gut lesbare Schrift und großzügige Abstände.
fn setup_style(ctx: &egui::Context) {
    use egui::{FontFamily, FontId, TextStyle};
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (
                TextStyle::Heading,
                FontId::new(28.0, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(17.0, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(17.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Small,
                FontId::new(14.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(15.0, FontFamily::Monospace),
            ),
        ]
        .into();
        style.spacing.button_padding = egui::vec2(14.0, 8.0);
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.interact_size.y = 32.0;
    });
}
