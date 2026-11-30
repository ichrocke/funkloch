//! Hauptfenster: Bibliothek, Katalog, Quellen und Einstellungen.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

use std::cmp::Ordering;

use eframe::egui::{self, RichText};
use funkloch_core::catalog::{
    load_local_catalog, localized, CatalogLocation, ModuleEntry, PackEntry, VerifiedCatalog,
};
use funkloch_core::i18n::{Arg, Localizer};
use funkloch_core::install::Installer;
use funkloch_core::names::compare_versions;
use funkloch_core::paths::{available_space, dir_size, resolve_data_dir, DataDir};
use funkloch_core::selfupdate::{self, Target, UpdateOffer};
use funkloch_core::state::{Source, State, ThemeChoice};
use funkloch_core::{cache, Error, VerifyingKey};

use crate::format;
use crate::modules::{ModEvent, ModState, Runner};
use crate::online::{self, Fetched, NetConfig};
use crate::style;
use crate::worker::{Event, Job, Task, Worker, UPDATE_JOB_ID, VERSION};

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
    /// Gestartete Module (Wiki, Karte …).
    runner: Runner,
    /// Offener Ordner-Dialog.
    picker: Option<crate::picker::Picker>,
    #[cfg(feature = "screenshot")]
    shot: Option<crate::shot::Shot>,
}

impl FunklochApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        loc: Localizer,
        data_dir: Option<PathBuf>,
    ) -> Self {
        style::install(&cc.egui_ctx);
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
            runner: Runner::default(),
            picker: None,
            #[cfg(feature = "screenshot")]
            shot: None,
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
        style::apply_choice(&cc.egui_ctx, app.state.settings.theme);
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

    /// Nur mit Feature `screenshot`: Ansicht und Farbmodus vorgeben, dann ein Bild aufnehmen.
    #[cfg(feature = "screenshot")]
    pub fn debug_screenshot(&mut self, ctx: &egui::Context, a: crate::shot::Args) {
        if let Some(t) = a.theme {
            style::apply_choice(ctx, t);
        }
        self.view = match a.view.as_deref() {
            Some("bibliothek") => View::Library,
            Some("katalog") => View::Catalog,
            Some("quellen") => View::Sources,
            Some("einstellungen") => View::Settings,
            _ => self.view,
        };
        self.shot = Some(crate::shot::Shot::new(a.path));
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
    // Module starten und beenden

    /// Installierte Pakete, die das Modul anzeigen kann.
    fn packs_for(
        &self,
        m: &funkloch_core::state::InstalledModule,
    ) -> Vec<&funkloch_core::state::InstalledPack> {
        funkloch_core::launch::matching_packs(m, self.state.packs.values())
    }

    fn start_module(&mut self, id: &str) {
        let (Some(installer), Some(m)) = (&self.installer, self.state.modules.get(id)) else {
            return;
        };
        let packs = self.packs_for(m);
        let plan = funkloch_core::launch::plan(
            installer.data(),
            m,
            &packs,
            self.loc.lang(),
            funkloch_core::launch::Bind::Localhost,
        );
        match (plan, self.ctx.clone()) {
            (Ok(plan), Some(ctx)) => self.runner.start(plan, ctx),
            (Err(e), _) => self
                .notices
                .push(Notice::Error(Message::from_error(&self.loc, &e))),
            (Ok(_), None) => {}
        }
    }

    fn open_browser(&mut self, url: &str) {
        if let Err(e) = crate::browser::open(url) {
            self.notices.push(Notice::Error(Message {
                text: self
                    .loc
                    .tr_args("module-browser-failed", &[("url", Arg::from(url))]),
                detail: Some(e.to_string()),
                offline: false,
            }));
        }
    }

    fn module_label(&self, id: &str) -> String {
        match self.state.modules.get(id) {
            Some(m) => display_name(&m.name, &m.id, self.loc.lang()),
            None => id.to_string(),
        }
    }

    fn poll_modules(&mut self) {
        for ev in self.runner.poll() {
            match ev {
                ModEvent::Started { id, url } => {
                    let name = self.module_label(&id);
                    self.notices.push(Notice::Success(
                        self.loc
                            .tr_args("module-started", &[("name", Arg::from(name))]),
                    ));
                    self.open_browser(&url);
                }
                ModEvent::Failed { id, error } => {
                    let reason = self.loc.error(&error);
                    let log = match &error {
                        Error::ModuleExited { log, .. } | Error::ModuleNotReady { log, .. } => log
                            .lines()
                            .rev()
                            .find(|l| !l.trim().is_empty())
                            .map(str::to_string),
                        _ => None,
                    };
                    let text = match log {
                        Some(l) => self.loc.tr_args(
                            "module-failed",
                            &[("reason", Arg::from(reason)), ("log", Arg::from(l))],
                        ),
                        None => reason,
                    };
                    let _ = id;
                    self.notices.push(Notice::Error(Message {
                        text,
                        detail: Some(error.to_string()),
                        offline: false,
                    }));
                }
                ModEvent::Exited { id } => {
                    let name = self.module_label(&id);
                    self.notices.push(Notice::Info(
                        self.loc
                            .tr_args("module-exited", &[("name", Arg::from(name))]),
                    ));
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Oberfläche

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        style::ticks(ui);
        style::bar_frame(ui).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(style::h2(self.loc.tr("app-name")).strong());
                ui.add_space(style::space(2.0));
                ui.spacing_mut().item_spacing.x = 0.0;
                for (view, key) in [
                    (View::Library, "nav-library"),
                    (View::Catalog, "nav-catalog"),
                    (View::Sources, "nav-sources"),
                    (View::Settings, "nav-settings"),
                ] {
                    if style::tab(ui, self.view == view, &self.loc.tr(key)).clicked() {
                        self.view = view;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Zeigt das Ergebnis des letzten Katalogabrufs aus dem Netz.
                    let (key, filled, muted) = match self.net_status {
                        NetStatus::LocalOnly => ("status-offline-local", false, false),
                        NetStatus::Unknown => ("status-unknown", false, true),
                        NetStatus::Checking => ("status-checking", false, true),
                        NetStatus::Online => ("status-online", true, false),
                        NetStatus::Offline => ("status-offline", false, false),
                    };
                    style::status_badge(ui, filled, muted, &self.loc.tr(key))
                        .on_hover_text(self.loc.tr(&format!("{key}-hint")));
                });
            });
        });
    }

    /// Gut sichtbarer Hinweis auf eine neue Version mit EINER Schaltfläche.
    fn update_banner(&mut self, ui: &mut egui::Ui) {
        let Some(offer) = &self.update else {
            return;
        };
        let version = offer.version.clone();
        let busy = self.is_busy_with(UPDATE_JOB_ID);
        let mut clicked = false;
        {
            style::notice(ui, style::Tone::Normal, |ui| {
                style::row(
                    ui,
                    style::one_action(),
                    |ui| {
                        ui.label(
                            style::h2(
                                self.loc.tr_args(
                                    "update-available",
                                    &[("version", Arg::from(&version))],
                                ),
                            )
                            .strong(),
                        );
                        ui.label(style::value(
                            self.loc
                                .tr_args("update-hint", &[("current", Arg::from(VERSION))]),
                        ));
                        if let Some(block) = &self.update_blocker {
                            error_label(ui, &self.loc, block);
                        }
                    },
                    |ui| {
                        if self.update_blocker.is_some() {
                            return;
                        }
                        let text = if busy || self.restarting {
                            "update-busy"
                        } else {
                            "update-now"
                        };
                        if style::primary(ui, !busy && !self.restarting, &self.loc.tr(text))
                            .clicked()
                        {
                            clicked = true;
                        }
                    },
                );
            });
        }
        if clicked {
            self.start_update();
        }
    }

    fn bottom_bar(&mut self, ui: &mut egui::Ui) {
        style::bar_frame(ui).show(ui, |ui| {
            if let Some(r) = &mut self.running {
                ui.horizontal(|ui| {
                    ui.label(
                        style::h2(
                            self.loc
                                .tr_args("job-running", &[("name", Arg::from(&r.job.label))]),
                        )
                        .strong(),
                    );
                    if matches!(r.job.task, Task::InstallModule(..) | Task::InstallPack(..)) {
                        let cancel = self.loc.tr("job-cancel");
                        if style::secondary(ui, !r.cancel_requested, &cancel).clicked() {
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
                    style::progress(ui, frac, Some(text), false);
                } else {
                    style::progress(ui, 0.0, None, true);
                }
                if !self.queue.is_empty() {
                    ui.label(style::value(self.loc.tr_args(
                        "job-queued",
                        &[("count", Arg::from(self.queue.len()))],
                    )));
                }
                ui.add_space(style::space(1.0));
            }
            let mut dismiss = None;
            for (i, n) in self.notices.iter().enumerate().rev().take(3) {
                let (text, tone, detail) = match n {
                    Notice::Success(t) | Notice::Info(t) => (t.as_str(), style::Tone::Normal, None),
                    Notice::Error(m) => (
                        m.text.as_str(),
                        if m.offline {
                            style::Tone::Quiet
                        } else {
                            style::Tone::Error
                        },
                        m.detail.as_deref(),
                    ),
                };
                style::notice(ui, tone, |ui| {
                    style::row(
                        ui,
                        style::space(13.0),
                        |ui| {
                            let label = ui.add(egui::Label::new(text).wrap());
                            if let Some(d) = detail {
                                label.on_hover_text(
                                    self.loc
                                        .tr_args("notice-detail", &[("detail", Arg::from(d))]),
                                );
                            }
                        },
                        |ui| {
                            if style::secondary(ui, true, &self.loc.tr("notice-dismiss")).clicked()
                            {
                                dismiss = Some(i);
                            }
                        },
                    );
                });
            }
            if let Some(i) = dismiss {
                self.notices.remove(i);
            }
        });
    }

    fn library_view(&mut self, ui: &mut egui::Ui) {
        let Some(installer) = &self.installer else {
            return;
        };
        ui.heading(self.loc.tr("library-title"));
        let total: u64 = self.sizes.values().sum();
        ui.add(
            egui::Label::new(style::value(self.loc.tr_args(
                "library-storage",
                &[
                    ("used", Arg::from(format::size(&self.loc, total))),
                    (
                        "path",
                        Arg::from(installer.data().root().display().to_string()),
                    ),
                ],
            )))
            .wrap(),
        );
        if let Some(free) = available_space(installer.data().root()) {
            ui.label(style::value(self.loc.tr_args(
                "library-free",
                &[("free", Arg::from(format::size(&self.loc, free)))],
            )));
        }
        style::scale_bar(ui);

        if self.state.modules.is_empty() && self.state.packs.is_empty() {
            ui.label(style::h2(self.loc.tr("library-empty")));
            ui.add_space(style::space(1.0));
            if style::primary(ui, true, &self.loc.tr("library-go-catalog")).clicked() {
                self.view = View::Catalog;
            }
            return;
        }

        let mut remove = None;
        let mut start = None;
        let mut stop = None;
        let mut open = None;
        let mut to_catalog = false;
        ui.label(style::h2(self.loc.tr("library-modules")).strong());
        if self.state.modules.is_empty() {
            ui.label(self.loc.tr("library-no-modules"));
        }
        for m in self.state.modules.values() {
            let has_packs = !self.packs_for(m).is_empty();
            let run_state = self.runner.state(&m.id);
            style::card(ui, |ui| {
                style::row(
                    ui,
                    style::two_actions(),
                    |ui| {
                        ui.label(style::h2(display_name(&m.name, &m.id, self.loc.lang())));
                        let size = self.sizes.get(&format!("m:{}", m.id)).copied().unwrap_or(0);
                        ui.label(style::value(format!(
                            "{} · {}",
                            self.loc
                                .tr_args("label-version", &[("version", Arg::from(&m.version))]),
                            self.loc.tr_args(
                                "label-disk-usage",
                                &[("size", Arg::from(format::size(&self.loc, size)))],
                            )
                        )));
                        match run_state {
                            Some(ModState::Running(p)) => {
                                style::status_badge(
                                    ui,
                                    true,
                                    false,
                                    &self
                                        .loc
                                        .tr_args("module-running", &[("url", Arg::from(p.url()))]),
                                );
                            }
                            Some(ModState::Starting) => {
                                style::status_badge(
                                    ui,
                                    false,
                                    true,
                                    &self.loc.tr("action-starting"),
                                );
                            }
                            None if !has_packs => {
                                ui.add(egui::Label::new(self.loc.tr("module-needs-pack")).wrap());
                                if ui.link(self.loc.tr("library-go-catalog")).clicked() {
                                    to_catalog = true;
                                }
                            }
                            None => {}
                        }
                    },
                    |ui| match run_state {
                        Some(ModState::Running(p)) => {
                            if style::secondary(ui, true, &self.loc.tr("action-stop")).clicked() {
                                stop = Some(m.id.clone());
                            }
                            if style::primary(ui, true, &self.loc.tr("action-open-browser"))
                                .clicked()
                            {
                                open = Some(p.url().to_string());
                            }
                        }
                        Some(ModState::Starting) => {
                            style::primary(ui, false, &self.loc.tr("action-starting"));
                        }
                        None => {
                            let busy = self.is_busy_with(&m.id);
                            if style::secondary(ui, !busy, &self.loc.tr("action-remove")).clicked()
                            {
                                remove = Some(Confirm::Remove {
                                    label: display_name(&m.name, &m.id, self.loc.lang()),
                                    task: Task::RemoveModule(m.id.clone()),
                                });
                            }
                            if style::primary(ui, has_packs && !busy, &self.loc.tr("action-start"))
                                .on_disabled_hover_text(self.loc.tr("module-needs-pack"))
                                .clicked()
                            {
                                start = Some(m.id.clone());
                            }
                        }
                    },
                );
            });
        }
        if let Some(id) = start {
            self.start_module(&id);
        }
        if let Some(id) = stop {
            self.runner.stop(&id);
            let name = self.module_label(&id);
            self.notices.push(Notice::Info(
                self.loc
                    .tr_args("module-stopped", &[("name", Arg::from(name))]),
            ));
        }
        if let Some(url) = open {
            self.open_browser(&url);
        }
        if to_catalog {
            self.view = View::Catalog;
        }

        style::scale_bar(ui);
        ui.label(style::h2(self.loc.tr("library-packs")).strong());
        if self.state.packs.is_empty() {
            ui.label(self.loc.tr("library-no-packs"));
        }
        for p in self.state.packs.values() {
            style::card(ui, |ui| {
                style::row(
                    ui,
                    style::one_action(),
                    |ui| {
                        ui.label(style::h2(display_name(&p.name, &p.id, self.loc.lang())));
                        let size = self.sizes.get(&format!("p:{}", p.id)).copied().unwrap_or(0);
                        ui.label(style::value(format!(
                            "{} · {}",
                            self.loc
                                .tr_args("label-version", &[("version", Arg::from(&p.version))]),
                            self.loc.tr_args(
                                "label-disk-usage",
                                &[("size", Arg::from(format::size(&self.loc, size)))],
                            )
                        )));
                        if !self.state.modules.contains_key(&p.module) {
                            ui.add(
                                egui::Label::new(self.loc.tr_args(
                                    "label-needs-module",
                                    &[("module", Arg::from(&p.module))],
                                ))
                                .wrap(),
                            );
                        }
                        license_block(
                            ui,
                            &self.loc,
                            &p.license,
                            p.attribution.as_deref(),
                            p.source.as_deref(),
                        );
                    },
                    |ui| {
                        // Solange ein Modul das Paket geöffnet hat, nicht löschen
                        // (unter Windows ginge es ohnehin nicht).
                        let in_use = self.state.modules.values().any(|m| {
                            self.runner.state(&m.id).is_some()
                                && !funkloch_core::launch::pack_files(m, p).is_empty()
                        });
                        let busy = self.is_busy_with(&p.id) || in_use;
                        if style::secondary(ui, !busy, &self.loc.tr("action-remove"))
                            .on_disabled_hover_text(self.loc.tr("pack-in-use"))
                            .clicked()
                        {
                            remove = Some(Confirm::Remove {
                                label: display_name(&p.name, &p.id, self.loc.lang()),
                                task: Task::RemovePack(p.id.clone()),
                            });
                        }
                    },
                );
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
                if style::secondary(ui, true, &self.loc.tr("action-reload")).clicked() {
                    self.reload_sources(true);
                }
            });
        });
        if let Some(installer) = &self.installer {
            if let Some(free) = available_space(installer.data().root()) {
                ui.label(style::value(self.loc.tr_args(
                    "library-free",
                    &[("free", Arg::from(format::size(&self.loc, free)))],
                )));
            }
        }
        let loading = self
            .sources
            .iter()
            .any(|s| matches!(s.status, SourceStatus::Loading));
        if loading {
            ui.add_space(style::space(1.0));
            ui.label(self.loc.tr("catalog-loading"));
        }
        style::scale_bar(ui);
        if self.sources.iter().all(|s| s.status.catalog().is_none()) {
            if loading {
                return;
            }
            ui.label(style::h2(self.loc.tr("catalog-empty")));
            ui.add_space(style::space(1.0));
            if style::primary(ui, true, &self.loc.tr("catalog-go-sources")).clicked() {
                self.view = View::Sources;
            }
            return;
        }

        let mut action: Option<Confirm> = None;
        let mut first = true;
        for sv in &self.sources {
            let Some(vc) = sv.status.catalog() else {
                continue;
            };
            if !first {
                style::scale_bar(ui);
            }
            first = false;
            ui.label(style::h2(&vc.catalog.name).strong());
            ui.add(egui::Label::new(style::value(source_label(&sv.source))).wrap());
            if let SourceStatus::Cached(_, msg) = &sv.status {
                ui.add(
                    egui::Label::new(style::warn(
                        ui,
                        self.loc
                            .tr_args("catalog-cached", &[("reason", Arg::from(&msg.text))]),
                    ))
                    .wrap(),
                );
            }
            ui.add_space(style::space(1.0));
            if vc.catalog.modules.is_empty() && vc.catalog.packs.is_empty() {
                ui.label(self.loc.tr("catalog-no-entries"));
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
                style::card(ui, |ui| {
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
        // Module, die es für dieses System nicht gibt: Fehlertext statt Schaltfläche.
        let unavailable = match (&offer, &self.installer) {
            (Offer::Module(m, _), Some(installer)) => installer.check_module(m).err(),
            _ => None,
        };
        let mut result = None;
        style::row(
            ui,
            style::one_action(),
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(style::h2(&label));
                    ui.label(RichText::new(self.loc.tr(kind_key)).small().weak());
                });
                let desc = localized(description, lang);
                if !desc.is_empty() {
                    ui.add(egui::Label::new(desc).wrap());
                }
                let mut facts = vec![self
                    .loc
                    .tr_args("label-version", &[("version", Arg::from(version))])];
                match &offer {
                    Offer::Module(m, _) => {
                        if let Some(size) = Installer::module_download_size(m) {
                            facts.push(self.loc.tr_args(
                                "label-download-size",
                                &[("size", Arg::from(format::size(&self.loc, size)))],
                            ));
                        }
                    }
                    Offer::Pack(p, _) => {
                        facts.push(self.loc.tr_args(
                            "label-download-size",
                            &[("size", Arg::from(format::size(&self.loc, p.total_size())))],
                        ));
                        if let Some(l) = &p.language {
                            facts.push(
                                self.loc
                                    .tr_args("label-language", &[("language", Arg::from(l))]),
                            );
                        }
                    }
                }
                if let (Some(v), Some(Ordering::Greater)) = (
                    installed_version,
                    installed_version.map(|v| compare_versions(version, v)),
                ) {
                    facts.push(
                        self.loc
                            .tr_args("label-installed-version", &[("version", Arg::from(v))]),
                    );
                }
                ui.add(egui::Label::new(style::value(facts.join(" · "))).wrap());
                if let Offer::Pack(p, _) = &offer {
                    if !self.state.modules.contains_key(&p.module) {
                        ui.add(
                            egui::Label::new(self.loc.tr_args(
                                "label-needs-module",
                                &[("module", Arg::from(&p.module))],
                            ))
                            .wrap(),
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
                if let Some(e) = &unavailable {
                    ui.add(egui::Label::new(style::warn(ui, self.loc.error(e))).wrap());
                }
            },
            |ui| {
                if self.is_busy_with(id) {
                    style::secondary(ui, false, &self.loc.tr("action-busy"));
                    return;
                }
                if unavailable.is_some() {
                    style::secondary(ui, false, &self.loc.tr("action-unavailable"));
                    return;
                }
                let (key, newer) = match installed_version {
                    None => ("action-install", true),
                    Some(v) if compare_versions(version, v).is_gt() => ("action-update", true),
                    Some(_) => ("action-installed", false),
                };
                let text = self.loc.tr(key);
                let clicked = if newer {
                    style::primary(ui, true, &text).clicked()
                } else {
                    style::secondary(ui, false, &text);
                    false
                };
                if clicked {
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
            },
        );
        result
    }

    fn sources_view(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.loc.tr("sources-title"));
        ui.add_space(style::space(1.0));
        ui.add(egui::Label::new(self.loc.tr("sources-intro")).wrap());
        style::scale_bar(ui);

        style::card(ui, |ui| {
            ui.label(style::h2(self.loc.tr("sources-add-title")).strong());
            ui.add(egui::Label::new(self.loc.tr("sources-add-hint")).wrap());
            ui.horizontal(|ui| {
                let edit = egui::TextEdit::singleline(&mut self.path_input)
                    .hint_text(self.loc.tr("sources-path-placeholder"))
                    .desired_width(ui.available_width() - style::big_button().x - style::space(2.0))
                    .min_size(egui::vec2(0.0, style::big_button().y));
                let resp = ui.add(edit);
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let add = style::primary(ui, true, &self.loc.tr("sources-add-button")).clicked();
                if (add || enter) && !self.path_input.trim().is_empty() {
                    let input = self.path_input.clone();
                    self.add_source_input(&input);
                }
            });
            let picking = self.picker.is_some();
            let text = self.loc.tr(if picking {
                "sources-pick-busy"
            } else {
                "sources-pick-folder"
            });
            if style::secondary(ui, !picking, &text).clicked() {
                self.picker = Some(crate::picker::Picker::open(
                    &self.loc.tr("sources-pick-title"),
                    ui.ctx().clone(),
                ));
            }
        });

        style::scale_bar(ui);
        ui.horizontal(|ui| {
            ui.label(style::h2(self.loc.tr("sources-list-title")).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if style::secondary(ui, true, &self.loc.tr("action-reload")).clicked() {
                    self.reload_sources(true);
                }
            });
        });
        let mut toggle_builtin = None;
        if !self.state.settings.default_source {
            style::card(ui, |ui| {
                style::row(
                    ui,
                    style::space(13.0),
                    |ui| {
                        ui.label(style::h2(self.loc.tr("sources-builtin-name")));
                        ui.add(egui::Label::new(style::value(&self.net_cfg.default_url)).wrap());
                        ui.add(egui::Label::new(self.loc.tr("sources-builtin-off")).wrap());
                    },
                    |ui| {
                        if style::secondary(ui, true, &self.loc.tr("sources-builtin-enable"))
                            .clicked()
                        {
                            toggle_builtin = Some(true);
                        }
                    },
                );
            });
        }
        if self.sources.is_empty() && self.state.settings.default_source {
            ui.label(self.loc.tr("sources-none"));
        }
        let mut to_remove = None;
        for sv in &self.sources {
            style::card(ui, |ui| {
                style::row(
                    ui,
                    style::space(17.0),
                    |ui| {
                        if sv.builtin {
                            ui.label(style::h2(self.loc.tr("sources-builtin-name")));
                        }
                        ui.add(egui::Label::new(style::value(source_label(&sv.source))).wrap());
                        match &sv.status {
                            SourceStatus::Ok(vc) => {
                                ui.add(
                                    egui::Label::new(self.loc.tr_args(
                                        "sources-status-ok",
                                        &[
                                            ("name", Arg::from(&vc.catalog.name)),
                                            ("modules", Arg::from(vc.catalog.modules.len())),
                                            ("packs", Arg::from(vc.catalog.packs.len())),
                                        ],
                                    ))
                                    .wrap(),
                                );
                            }
                            SourceStatus::Cached(_, msg) => {
                                error_label(ui, &self.loc, msg);
                                ui.add(
                                    egui::Label::new(self.loc.tr("sources-status-cached")).wrap(),
                                );
                            }
                            SourceStatus::Failed(msg) => error_label(ui, &self.loc, msg),
                            SourceStatus::Loading => {
                                ui.label(self.loc.tr("sources-status-loading"));
                            }
                        }
                    },
                    |ui| {
                        if sv.builtin {
                            if style::secondary(ui, true, &self.loc.tr("sources-builtin-disable"))
                                .clicked()
                            {
                                toggle_builtin = Some(false);
                            }
                        } else if style::secondary(ui, true, &self.loc.tr("action-remove-source"))
                            .clicked()
                        {
                            to_remove = Some(sv.source.clone());
                        }
                    },
                );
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
        style::scale_bar(ui);
        style::card(ui, |ui| {
            ui.label(style::h2(self.loc.tr("settings-updates-title")).strong());
            ui.label(style::value(
                self.loc
                    .tr_args("settings-version", &[("version", Arg::from(VERSION))]),
            ));
            ui.add_space(style::space(1.0));
            let checking = self.net_status == NetStatus::Checking;
            let text = self.loc.tr(if checking {
                "update-checking"
            } else {
                "update-check"
            });
            if style::primary(ui, !checking, &text).clicked() {
                self.check_for_updates();
            }
            ui.add_space(style::space(1.0));
            let mut auto = self.state.settings.auto_update_check;
            if ui
                .checkbox(&mut auto, self.loc.tr("settings-auto-check"))
                .changed()
            {
                self.set_settings(|s| s.auto_update_check = auto);
            }
            ui.add(
                egui::Label::new(
                    RichText::new(self.loc.tr("settings-privacy"))
                        .small()
                        .weak(),
                )
                .wrap(),
            );
            if let Some(block) = &self.update_blocker {
                ui.add_space(style::space(1.0));
                error_label(ui, &self.loc, block);
            }
        });
        style::card(ui, |ui| {
            ui.label(style::h2(self.loc.tr("settings-look-title")).strong());
            let mut choice = self.state.settings.theme;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = style::space(3.0);
                for (c, key) in [
                    (ThemeChoice::System, "settings-look-system"),
                    (ThemeChoice::Light, "settings-look-light"),
                    (ThemeChoice::Dark, "settings-look-dark"),
                ] {
                    ui.radio_value(&mut choice, c, self.loc.tr(key));
                }
            });
            if choice != self.state.settings.theme {
                self.set_settings(|s| s.theme = choice);
                style::apply_choice(ui.ctx(), choice);
            }
        });
        if let Some(installer) = &self.installer {
            style::card(ui, |ui| {
                ui.label(style::h2(self.loc.tr("settings-storage-title")).strong());
                ui.add(
                    egui::Label::new(style::value(self.loc.tr_args(
                        "settings-storage-path",
                        &[(
                            "path",
                            Arg::from(installer.data().root().display().to_string()),
                        )],
                    )))
                    .wrap(),
                );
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
            ui.set_max_width(style::space(65.0));
            let (yes_key, enough) = match confirm {
                Confirm::Install { label, size, .. } => {
                    ui.label(
                        style::h2(
                            self.loc
                                .tr_args("confirm-install-title", &[("name", Arg::from(label))]),
                        )
                        .strong(),
                    );
                    ui.add_space(style::space(1.0));
                    ui.label(style::value(self.loc.tr_args(
                        "confirm-size",
                        &[("size", Arg::from(format::size(&self.loc, *size)))],
                    )));
                    let enough = match free {
                        Some(f) => {
                            ui.label(style::value(self.loc.tr_args(
                                "confirm-free",
                                &[("free", Arg::from(format::size(&self.loc, f)))],
                            )));
                            f >= *size
                        }
                        None => {
                            ui.label(self.loc.tr("confirm-free-unknown"));
                            true
                        }
                    };
                    if !enough {
                        ui.add(
                            egui::Label::new(style::warn(
                                ui,
                                self.loc.tr("confirm-not-enough-space"),
                            ))
                            .wrap(),
                        );
                    }
                    ("confirm-install-yes", enough)
                }
                Confirm::Remove { label, .. } => {
                    ui.label(
                        style::h2(
                            self.loc
                                .tr_args("confirm-remove-title", &[("name", Arg::from(label))]),
                        )
                        .strong(),
                    );
                    ui.add_space(style::space(1.0));
                    ui.add(egui::Label::new(self.loc.tr("confirm-remove-text")).wrap());
                    ("confirm-remove-yes", true)
                }
            };
            ui.add_space(style::space(2.0));
            ui.horizontal(|ui| {
                if style::primary(ui, enough, &self.loc.tr(yes_key)).clicked() {
                    decision = Some(true);
                }
                if style::secondary(ui, true, &self.loc.tr("confirm-cancel")).clicked() {
                    decision = Some(false);
                }
            });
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
        ui.heading(self.loc.tr("startup-error-title"));
        ui.add_space(style::space(1.0));
        error_label(ui, &self.loc, msg);
        if let Some(p) = path {
            ui.label(style::value(self.loc.tr_args(
                "startup-error-path",
                &[("path", Arg::from(p.display().to_string()))],
            )));
        }
        ui.add_space(style::space(1.0));
        ui.add(egui::Label::new(self.loc.tr("startup-error-hint")).wrap());
    }

    fn poll_picker(&mut self) {
        let Some(result) = self.picker.as_ref().and_then(|p| p.poll()) else {
            return;
        };
        self.picker = None;
        match result {
            crate::picker::Picked::Folder(path) => {
                self.path_input = path.display().to_string();
                self.add_source(path);
            }
            crate::picker::Picked::Cancelled => {}
            crate::picker::Picked::Unavailable => self
                .notices
                .push(Notice::Info(self.loc.tr("sources-pick-unavailable"))),
        }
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
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Gestartete Module mit dem Launcher beenden.
        self.runner.stop_all();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some((msg, path)) = self.startup_error.clone() {
            egui::CentralPanel::default()
                .frame(style::central_frame(ui))
                .show(ui, |ui| self.startup_error_view(ui, &msg, path.as_deref()));
            return;
        }
        self.poll_fetch();
        self.poll_worker();
        self.poll_modules();
        self.poll_picker();
        if self.runner.any_active() {
            // Beendete Module bemerken, auch ohne Mausbewegung.
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        self.handle_dropped_folders(&ctx);

        egui::Panel::top("top")
            .frame(style::panel_frame(ui))
            .show(ui, |ui| self.top_bar(ui));
        if self.running.is_some() || !self.notices.is_empty() {
            egui::Panel::bottom("bottom")
                .frame(style::panel_frame(ui))
                .show(ui, |ui| self.bottom_bar(ui));
        }
        egui::CentralPanel::default()
            .frame(style::central_frame(ui))
            .show(ui, |ui| {
                self.update_banner(ui);
                ui.add_space(style::space(1.0));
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
        #[cfg(feature = "screenshot")]
        if let Some(s) = &mut self.shot {
            s.step(&ctx);
        }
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

fn error_label(ui: &mut egui::Ui, loc: &Localizer, msg: &Message) {
    // Nur „keine Verbindung“: leise (gedämpft), alles andere als Fehler.
    let text = if msg.offline {
        RichText::new(&msg.text).weak()
    } else {
        style::warn(ui, &msg.text)
    };
    let label = ui.add(egui::Label::new(text).wrap());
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
    ui.label(style::value(
        loc.tr_args("label-license", &[("license", Arg::from(license))]),
    ));
    if let Some(a) = attribution {
        ui.add(
            egui::Label::new(style::value(
                loc.tr_args("label-attribution", &[("attribution", Arg::from(a))]),
            ))
            .wrap(),
        );
    }
    if let Some(s) = source {
        ui.add(
            egui::Label::new(style::value(
                loc.tr_args("label-source", &[("source", Arg::from(s))]),
            ))
            .wrap(),
        );
    }
}
