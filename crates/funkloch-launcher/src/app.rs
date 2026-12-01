//! Hauptfenster: Bibliothek, Katalog, Quellen und Einstellungen.

mod helper;
mod share;
mod stick;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

use eframe::egui::{self, RichText};
use funkloch_core::catalog::{
    load_local_catalog, localized, CatalogLocation, ModuleEntry, PackEntry, VerifiedCatalog,
};
use funkloch_core::i18n::{Arg, Localizer};
use funkloch_core::install::Installer;
use funkloch_core::instance::{Acquired, InstanceLock};
use funkloch_core::mirror::{Mirror, MirrorIndex};
use funkloch_core::names::compare_versions;
use funkloch_core::paths::{
    available_space, dir_size, filesystem_holds_file, filesystem_name, resolve_data_dir, DataDir,
    FAT_MAX_FILE,
};
use funkloch_core::selfupdate::{self, Target, UpdateOffer};
use funkloch_core::state::{Source, State, ThemeChoice};
use funkloch_core::{cache, Error, VerifyingKey};

use crate::format;
use crate::modules::{ModEvent, ModState, Runner};
use crate::online::{self, Fetched, NetConfig};
use crate::outline;
use crate::style;
use crate::worker::{Event, Job, Task, Worker, UPDATE_JOB_ID, VERSION};
use funkloch_core::share::SHARE_MODULE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Library,
    Catalog,
    Sources,
    Settings,
    /// „Auf USB-Stick weitergeben“ (aus der Bibliothek erreichbar, kein eigener Reiter).
    Stick,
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
    /// Lokale Quelle mit Spiegel (USB-Stick): welche Dateien dort liegen.
    mirror: Option<MirrorIndex>,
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

/// So lange bleibt eine Erfolgs- oder Infomeldung in der Statuszeile (Sekunden).
const NOTICE_SECS: f64 = 5.0;

/// Meldung mit Zeitpunkt, an dem sie zum ersten Mal sichtbar war.
struct Entry {
    notice: Notice,
    born: Option<f64>,
}

/// Alle Meldungen. Erfolg und Info verschwinden nach [`NOTICE_SECS`] von
/// selbst, Fehler bleiben stehen, bis man sie schließt.
#[derive(Default)]
struct Notices {
    items: Vec<Entry>,
}

impl Notices {
    fn push(&mut self, notice: Notice) {
        self.items.push(Entry { notice, born: None });
    }

    #[cfg_attr(not(feature = "screenshot"), allow(dead_code))]
    fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    fn has_errors(&self) -> bool {
        self.items
            .iter()
            .any(|e| matches!(e.notice, Notice::Error(_)))
    }

    /// Zählt die Zeit ab dem ersten Bild, entfernt Abgelaufenes und liefert,
    /// wie lange es bis zur nächsten Änderung dauert.
    fn expire(&mut self, now: f64) -> Option<f64> {
        let mut next: Option<f64> = None;
        self.items.retain_mut(|e| {
            if matches!(e.notice, Notice::Error(_)) {
                return true;
            }
            let born = *e.born.get_or_insert(now);
            let left = born + NOTICE_SECS - now;
            if left <= 0.0 {
                return false;
            }
            next = Some(next.map_or(left, |n| n.min(left)));
            true
        });
        next
    }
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
        /// Größte einzelne Datei (für die FAT32-Prüfung).
        largest: u64,
        task: Task,
    },
    Remove {
        label: String,
        task: Task,
    },
    /// Erklärung vor dem ersten Einschalten der Freigabe im Heimnetz.
    Share,
}

/// Aktionen aus der Bibliothek, die nach dem Zeichnen ausgeführt werden.
#[derive(Default)]
struct LibraryActions {
    remove: Option<Confirm>,
    start: Option<String>,
    restart: Option<String>,
    stop: Option<String>,
    open: Option<String>,
    to_catalog: bool,
    share_on: bool,
    share_off: bool,
}

impl FunklochApp {
    /// Nur Screenshot: Detailbereich der Zeile `--info <kennung>` von Anfang an offen.
    #[cfg(feature = "screenshot")]
    fn force_info(&self, info: &mut Option<(String, String)>, scope: &str, id: &str) {
        if info.is_none() && self.shot_info.as_deref() == Some(id) {
            *info = Some((scope.to_string(), id.to_string()));
        }
    }

    /// Nur Screenshot: keinen Browser öffnen (er verdeckt das Fenster, das dann nicht mehr zeichnet).
    #[cfg(feature = "screenshot")]
    fn screenshot_mode(&self) -> bool {
        self.shot.is_some()
    }

    #[cfg(not(feature = "screenshot"))]
    fn screenshot_mode(&self) -> bool {
        false
    }

    #[cfg(not(feature = "screenshot"))]
    fn force_info(&self, _info: &mut Option<(String, String)>, _scope: &str, _id: &str) {}
}

/// Öffnet oder schließt den Detailbereich einer Zeile (immer nur einer offen).
fn toggle_info(info: &mut Option<(String, String)>, clicked: bool, scope: &str, id: &str) {
    if !clicked {
        return;
    }
    let same = info.as_ref().is_some_and(|(s, i)| s == scope && i == id);
    *info = if same {
        None
    } else {
        Some((scope.to_string(), id.to_string()))
    };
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
    notices: Notices,
    /// Die Statuszeile zeigt alle Fehler ausführlich (statt einer Zeile).
    notices_open: bool,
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
    /// Freigabe im Heimnetz.
    share: share::ShareState,
    /// Helfer-Module (`uses`) und womit laufende Module gekoppelt sind.
    helpers: helper::HelperState,
    /// Auf USB-Stick weitergeben.
    stick: stick::StickState,
    /// Sperre auf das Datenverzeichnis (nur ein Launcher gleichzeitig).
    instance_lock: Option<InstanceLock>,
    /// Offener Ordner-Dialog.
    picker: Option<crate::picker::Picker>,
    /// Suchtext im Katalog.
    search: String,
    /// Suchwörter (vereinfacht), für die `search_open` gilt.
    search_seen: String,
    /// Aufgeklappte Abschnitte (Katalog) – nur für diese Sitzung gemerkt.
    browse_open: HashMap<String, bool>,
    /// Wie `browse_open`, aber während einer Suche (gilt nur für diese Suche).
    search_open: HashMap<String, bool>,
    /// Aufgeklappte Abschnitte in der Bibliothek.
    library_open: HashMap<String, bool>,
    /// Zeile, deren Detailbereich offen ist: (Bereich, Kennung). Es ist immer nur eine offen.
    info_open: Option<(String, String)>,
    /// Inhalte im Katalog nach Größe statt nach Name sortieren.
    sort_by_size: bool,
    #[cfg(feature = "screenshot")]
    shot: Option<crate::shot::Shot>,
    #[cfg(feature = "screenshot")]
    shot_open: Option<bool>,
    #[cfg(feature = "screenshot")]
    shot_info: Option<String>,
    #[cfg(feature = "screenshot")]
    shot_state: Option<String>,
    #[cfg(feature = "screenshot")]
    shot_started: std::collections::HashSet<String>,
}

impl FunklochApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        loc: Localizer,
        data_dir: Option<PathBuf>,
        lock: Option<InstanceLock>,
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
            notices: Notices::default(),
            notices_open: false,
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
            share: share::ShareState::default(),
            helpers: helper::HelperState::default(),
            stick: stick::StickState::default(),
            instance_lock: lock,
            picker: None,
            search: String::new(),
            search_seen: String::new(),
            browse_open: HashMap::new(),
            search_open: HashMap::new(),
            library_open: HashMap::new(),
            info_open: None,
            sort_by_size: false,
            #[cfg(feature = "screenshot")]
            shot: None,
            #[cfg(feature = "screenshot")]
            shot_open: None,
            #[cfg(feature = "screenshot")]
            shot_info: None,
            #[cfg(feature = "screenshot")]
            shot_state: None,
            #[cfg(feature = "screenshot")]
            shot_started: Default::default(),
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
        app.detect_stick();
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
            Some("stick") => View::Stick,
            _ => self.view,
        };
        if let Some(q) = a.search {
            self.search = q;
        }
        self.shot_open = a.open;
        self.shot_info = a.info;
        self.shot_state = a.state;
        self.shot = Some(crate::shot::Shot::new(a.path));
    }

    /// Nur Screenshot: Zustände vorführen, die sich sonst schwer herstellen lassen.
    #[cfg(feature = "screenshot")]
    fn shot_stage(&mut self) {
        let Some(state) = self.shot_state.clone() else {
            return;
        };
        self.shot_stick(&state);
        match state.as_str() {
            // Echt: Wiki und Karte starten, dann die Freigabe (ohne Rückfrage).
            "freigabe" => {
                for id in ["funkloch-wiki", "funkloch-karte"] {
                    if self.runner.state(id).is_none() && !self.shot_started.contains(id) {
                        self.shot_started.insert(id.to_string());
                        self.start_module(id);
                    }
                }
                let modules_up = ["funkloch-wiki", "funkloch-karte"]
                    .iter()
                    .all(|id| matches!(self.runner.state(id), Some(ModState::Running(_))));
                if modules_up && !self.share.on && !self.shot_started.contains(SHARE_MODULE) {
                    self.shot_started.insert(SHARE_MODULE.to_string());
                    self.share_start();
                }
                let ready = modules_up
                    && matches!(self.runner.state(SHARE_MODULE), Some(ModState::Running(_)))
                    && self
                        .share
                        .args
                        .as_ref()
                        .is_some_and(|a| a.0.iter().filter(|x| *x == "--dienst").count() == 2);
                if !ready {
                    if let Some(s) = &mut self.shot {
                        s.hold();
                    }
                }
            }
            "modul" | "modul-stopping" => {
                let id = "funkloch-wiki";
                if !self.shot_started.contains(id) {
                    self.start_module(id);
                    if self.runner.state(id).is_some() {
                        self.shot_started.insert(id.to_string());
                    }
                }
                let up = matches!(self.runner.state(id), Some(ModState::Running(_)));
                if state == "modul-stopping" && up && !self.shot_started.contains("stop") {
                    self.shot_started.insert("stop".to_string());
                    self.runner.stop(id);
                }
                if (state == "modul" && !up) || !self.shot_started.contains(id) {
                    if let Some(s) = &mut self.shot {
                        s.hold();
                    }
                }
            }
            // Echt: Wiki starten, danach die KI (mit `--wiki-url`).
            "helfer" => {
                for id in ["funkloch-wiki", "funkloch-ki"] {
                    let wiki_up = matches!(
                        self.runner.state("funkloch-wiki"),
                        Some(ModState::Running(_))
                    );
                    if (id == "funkloch-wiki" || wiki_up)
                        && self.runner.state(id).is_none()
                        && !self.shot_started.contains(id)
                    {
                        self.shot_started.insert(id.to_string());
                        self.start_module(id);
                    }
                }
                let ready = ["funkloch-wiki", "funkloch-ki"]
                    .iter()
                    .all(|id| matches!(self.runner.state(id), Some(ModState::Running(_))));
                if !ready {
                    if let Some(s) = &mut self.shot {
                        s.hold();
                    }
                }
            }
            // Bestätigung mit einer Datei über 4 GB auf einem FAT32-Laufwerk.
            "fat32" if self.confirm.is_none() => {
                self.confirm = Some(Confirm::Install {
                    label: "Wikipedia".to_string(),
                    size: 6 << 30,
                    largest: 5 << 30,
                    task: Task::RemovePack(String::new()),
                });
            }
            "freigabe-erklaerung" if self.confirm.is_none() => {
                self.confirm = Some(Confirm::Share);
            }
            _ => {}
        }
        let first_pack = self.sources.iter().find_map(|s| {
            let vc = s.status.catalog()?;
            let pack = vc
                .catalog
                .packs
                .iter()
                .find(|p| p.module == "funkloch-wiki")?;
            Some((vc.location.clone(), pack.clone()))
        });
        let Some((location, pack)) = first_pack else {
            return;
        };
        let label = display_name(&pack.name, &pack.id, self.loc.lang());
        match state.as_str() {
            "bestaetigen" if self.confirm.is_none() => {
                self.confirm = Some(Confirm::Install {
                    label,
                    size: pack.total_size(),
                    largest: pack.largest_file(),
                    task: Task::InstallPack(location, Box::new(pack)),
                });
            }
            "laden" | "laden-meldung" | "laden-fehler" if self.running.is_none() => {
                let job = |id, label: String| Job {
                    id,
                    label,
                    task: Task::InstallPack(location.clone(), Box::new(pack.clone())),
                };
                let total = pack.total_size();
                self.queue.push_back(job(98, "Karte Köln".into()));
                self.running = Some(Running {
                    job: job(99, label),
                    done: total / 3,
                    total,
                    cancel_requested: false,
                });
            }
            "meldung" if self.notices.is_empty() => {
                self.notices.push(Notice::Success(
                    self.loc
                        .tr_args("job-installed", &[("name", Arg::from(label))]),
                ));
            }
            "fehler" | "fehler-mehrere" | "fehler-offen" | "laden-fehler"
                if self.notices.is_empty() =>
            {
                self.notices.push(Notice::Error(Message {
                    text: self.loc.tr_args(
                        "job-failed",
                        &[
                            ("name", Arg::from("Karte Köln")),
                            ("reason", Arg::from(self.loc.error(&Error::Cancelled))),
                        ],
                    ),
                    detail: Some("technisch".into()),
                    offline: false,
                }));
                if state != "fehler" {
                    self.notices.push(Notice::Error(Message {
                        text: self.loc.tr("error-offline"),
                        detail: Some("offline".into()),
                        offline: true,
                    }));
                    self.notices.push(Notice::Error(Message::plain(
                        self.loc
                            .tr_args("module-exited", &[("name", Arg::from("Funkloch Wiki"))]),
                    )));
                }
                self.notices_open = state == "fehler-offen";
            }
            "laden-meldung" if self.notices.is_empty() => {
                self.notices.push(Notice::Success(
                    self.loc
                        .tr_args("job-installed", &[("name", Arg::from(label))]),
                ));
            }
            "update" if self.update.is_none() => {
                self.update = Some(UpdateOffer {
                    version: "9.9.9".into(),
                    platform: "macos-aarch64".into(),
                    file: funkloch_core::catalog::FileRef {
                        url: "x".into(),
                        sha256: "0".repeat(64),
                        size: 1,
                    },
                    location,
                });
            }
            _ => {}
        }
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
        self.refresh_share_specs();
        self.refresh_helpers();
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
            let mirror = match (&source, &status) {
                (Source::LocalFolder { .. }, SourceStatus::Ok(vc)) => {
                    Mirror::for_location(&vc.location).map(|m| m.scan())
                }
                _ => None,
            };
            views.push(SourceView {
                source,
                status,
                builtin,
                mirror,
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
        // Die neue Version braucht die Sperre auf dem Datenverzeichnis.
        self.instance_lock = None;
        match crate::restart::restart(target) {
            Ok(()) => {
                self.restarting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => {
                // Weiterlaufen: Sperre wieder nehmen.
                if let Some(i) = &self.installer {
                    if let Ok(Acquired::Locked(l)) = InstanceLock::acquire(i.data().root()) {
                        self.instance_lock = Some(l);
                    }
                }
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

    /// Befehlszeile, mit der das Modul jetzt starten würde (inkl. Pfadpräfix
    /// für die Freigabe und Adressen laufender Helfer-Module).
    fn module_plan(
        &mut self,
        id: &str,
    ) -> Option<Result<funkloch_core::launch::LaunchPlan, Error>> {
        let (installer, m) = (&self.installer, self.state.modules.get(id));
        let (Some(installer), Some(m)) = (installer, m) else {
            return None;
        };
        let packs = self.packs_for(m);
        let mut plan = funkloch_core::launch::plan(
            installer.data(),
            m,
            &packs,
            self.loc.lang(),
            funkloch_core::launch::Bind::Localhost,
        );
        // Mit Freigabe-Angabe immer unter ihrem Pfadpräfix – so lässt sich die
        // Freigabe zuschalten, ohne das Modul neu zu starten.
        let spec = self.share.specs.get(id);
        if let (Ok(p), Some(spec)) = (plan.as_mut(), spec) {
            *p = p
                .clone()
                .with_base_path(&funkloch_core::share::base_path(spec));
            self.share.with_base.insert(id.to_string());
        } else {
            self.share.with_base.remove(id);
        }
        Some(plan.map(|p| self.couple_helpers(id, p)))
    }

    fn start_module(&mut self, id: &str) {
        match (self.module_plan(id), self.ctx.clone()) {
            (Some(Ok(plan)), Some(ctx)) => self.runner.start(plan, ctx),
            (Some(Err(e)), _) => self
                .notices
                .push(Notice::Error(Message::from_error(&self.loc, &e))),
            _ => {}
        }
    }

    /// Datenordner eines Moduls mit `data_dir = true` (bleibt beim Entfernen erhalten).
    fn module_data_path(&self, m: &funkloch_core::state::InstalledModule) -> Option<PathBuf> {
        let i = self.installer.as_ref().filter(|_| m.data_dir)?;
        i.data().module_data_dir(&m.id).ok()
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
                ModEvent::Started { id, .. } if id == SHARE_MODULE => self.share_started(),
                ModEvent::Failed { id, error } if id == SHARE_MODULE => self.share_failed(&error),
                ModEvent::Exited { id } if id == SHARE_MODULE => self.share_exited(),
                ModEvent::Started { id, url } => {
                    let name = self.module_label(&id);
                    self.notices.push(Notice::Success(
                        self.loc
                            .tr_args("module-started", &[("name", Arg::from(name))]),
                    ));
                    if !self.screenshot_mode() {
                        self.open_browser(&url);
                    }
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
                    // Unerwartet: bleibt stehen, bis man es schließt.
                    self.notices.push(Notice::Error(Message::plain(
                        self.loc
                            .tr_args("module-exited", &[("name", Arg::from(name))]),
                    )));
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
                    let selected =
                        self.view == view || (view == View::Library && self.view == View::Stick);
                    if style::tab(ui, selected, &self.loc.tr(key)).clicked() {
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
                        ui.label(style::note(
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

    /// Statuszeile am unteren Rand: ein laufender Auftrag (eine Zeile) und
    /// darunter eine einzige Meldungszeile, die immer gleich hoch ist.
    fn bottom_bar(&mut self, ui: &mut egui::Ui) {
        let now = ui.input(|i| i.time);
        if let Some(left) = self.notices.expire(now) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(left + 0.05));
        }
        if !self.notices.has_errors() {
            self.notices_open = false;
        }
        let rect = ui.max_rect();
        style::status_frame(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            self.job_line(ui);
            self.status_line(ui);
        });
        style::status_rule(ui, rect);
    }

    /// Laufender Auftrag: Name, Fortschritt, „Abbrechen“ – eine Zeile.
    fn job_line(&mut self, ui: &mut egui::Ui) {
        let Some(r) = &mut self.running else {
            return;
        };
        let mut name = self
            .loc
            .tr_args("job-running", &[("name", Arg::from(&r.job.label))]);
        if !self.queue.is_empty() {
            name = format!(
                "{name} · {}",
                self.loc
                    .tr_args("job-queued", &[("count", Arg::from(self.queue.len()))])
            );
        }
        let (frac, text, animate) = if r.total > 0 {
            let text = self.loc.tr_args(
                "job-progress",
                &[
                    ("done", Arg::from(format::size(&self.loc, r.done))),
                    ("total", Arg::from(format::size(&self.loc, r.total))),
                ],
            );
            (r.done as f32 / r.total as f32, Some(text), false)
        } else {
            (0.0, None, true)
        };
        let cancelable = matches!(r.job.task, Task::InstallModule(..) | Task::InstallPack(..));
        let cancel_label = self.loc.tr("job-cancel");
        let cancel = cancelable.then_some((cancel_label.as_str(), !r.cancel_requested));
        if style::job_line(ui, &name, frac, text, animate, cancel) {
            r.cancel_requested = true;
            if let Some(w) = &self.worker {
                w.cancel_current();
            }
        }
    }

    /// Die Meldungszeile. Fehler (die jüngste, dazu „und 2 weitere“) bleiben,
    /// bis man sie schließt; Erfolg und Info verschwinden nach einigen
    /// Sekunden. Ein Klick auf den Text zeigt alle Fehler ausführlich.
    fn status_line(&mut self, ui: &mut egui::Ui) {
        let errors: Vec<usize> = self
            .notices
            .items
            .iter()
            .enumerate()
            .filter(|(_, e)| matches!(e.notice, Notice::Error(_)))
            .map(|(i, _)| i)
            .collect();
        let mut dismiss = None;
        let mut toggle = false;
        if errors.is_empty() {
            let latest = self.notices.items.last();
            ui.horizontal(|ui| {
                ui.set_min_height(style::status_height());
                if let Some(Entry {
                    notice: Notice::Success(t) | Notice::Info(t),
                    ..
                }) = latest
                {
                    ui.add(egui::Label::new(t.as_str()).truncate())
                        .on_hover_text(t);
                }
            });
        } else if self.notices_open {
            for &i in errors.iter().rev() {
                let Notice::Error(m) = &self.notices.items[i].notice else {
                    continue;
                };
                let kind = if m.offline {
                    style::Status::Quiet
                } else {
                    style::Status::Error
                };
                style::row(
                    ui,
                    style::space(9.0),
                    |ui| {
                        let label = ui.add(
                            egui::Label::new(style::status_text(ui, kind, &m.text))
                                .wrap()
                                .sense(egui::Sense::click()),
                        );
                        if let Some(d) = &m.detail {
                            ui.add(egui::Label::new(style::note(
                                self.loc
                                    .tr_args("notice-detail", &[("detail", Arg::from(d))]),
                            )))
                            .on_hover_text(d);
                        }
                        toggle |= label.clicked();
                    },
                    |ui| {
                        if style::text_button(ui, &self.loc.tr("notice-dismiss")).clicked() {
                            dismiss = Some(i);
                        }
                    },
                );
            }
        } else {
            let newest = *errors.last().unwrap_or(&0);
            let others = errors.len() - 1;
            let Notice::Error(m) = &self.notices.items[newest].notice else {
                return;
            };
            let kind = if m.offline {
                style::Status::Quiet
            } else {
                style::Status::Error
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.set_min_height(style::status_height());
                if style::text_button(ui, &self.loc.tr("notice-dismiss")).clicked() {
                    dismiss = Some(newest);
                }
                if others > 0 {
                    let more = self
                        .loc
                        .tr_args("notice-more", &[("count", Arg::from(others))]);
                    toggle |= style::text_button(ui, &more).clicked();
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let label = ui.add(
                        egui::Label::new(style::status_text(ui, kind, &m.text))
                            .truncate()
                            .sense(egui::Sense::click()),
                    );
                    let tip = match &m.detail {
                        Some(d) => format!(
                            "{}\n{}",
                            m.text,
                            self.loc
                                .tr_args("notice-detail", &[("detail", Arg::from(d))])
                        ),
                        None => m.text.clone(),
                    };
                    toggle |= label.on_hover_text(tip).clicked();
                });
            });
        }
        if toggle {
            self.notices_open = !self.notices_open;
        }
        if let Some(i) = dismiss {
            self.notices.items.remove(i);
        }
    }

    fn library_view(&mut self, ui: &mut egui::Ui) {
        let Some(installer) = &self.installer else {
            return;
        };
        let total: u64 = self.sizes.values().sum();
        let is_empty = self.state.modules.is_empty() && self.state.packs.is_empty();
        let mut to_stick = false;
        ui.horizontal(|ui| {
            ui.heading(self.loc.tr("library-title"));
            if !is_empty {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    to_stick = style::secondary(ui, true, &self.loc.tr("stick-open"))
                        .on_hover_text(self.loc.tr("stick-open-hint"))
                        .clicked();
                });
            }
        });
        if !is_empty {
            let mut line = self.loc.tr_args(
                "library-storage",
                &[("used", Arg::from(format::size(&self.loc, total)))],
            );
            if let Some(free) = available_space(installer.data().root()) {
                let free_text = self.loc.tr_args(
                    "library-free",
                    &[("free", Arg::from(format::size(&self.loc, free)))],
                );
                line = format!("{line} · {free_text}");
            }
            ui.label(style::note(line));
        }
        style::scale_bar(ui);
        self.share_panel(ui);

        if self.state.modules.is_empty() && self.state.packs.is_empty() {
            ui.label(style::h2(self.loc.tr("library-empty")));
            ui.add_space(style::space(1.0));
            if style::primary(ui, true, &self.loc.tr("library-go-catalog")).clicked() {
                self.view = View::Catalog;
            }
            return;
        }

        let mut acts = LibraryActions::default();
        let mut info = self.info_open.take();
        let mut open_map = std::mem::take(&mut self.library_open);
        ui.label(style::h2(self.loc.tr("library-modules")).strong());
        if self.state.modules.is_empty() {
            ui.label(self.loc.tr("library-no-modules"));
        }
        ui.add_space(style::space(1.0));
        for m in self.state.modules.values() {
            self.library_module_row(ui, m, &mut info, &mut acts);
            let mut mine: Vec<_> = self
                .state
                .packs
                .values()
                .filter(|p| p.module == m.id)
                .collect();
            let title = self.library_title(
                "library-packs-for",
                Some(display_name(&m.name, &m.id, self.loc.lang())),
                &mine,
            );
            self.library_packs(
                ui,
                &mut open_map,
                &mut info,
                &m.id,
                title,
                &mut mine,
                &mut acts,
            );
            ui.add_space(style::space(1.0));
        }
        let mut orphans: Vec<_> = self
            .state
            .packs
            .values()
            .filter(|p| !self.state.modules.contains_key(&p.module))
            .collect();
        if !orphans.is_empty() {
            let title = self.library_title("library-packs-other", None, &orphans);
            self.library_packs(
                ui,
                &mut open_map,
                &mut info,
                "",
                title,
                &mut orphans,
                &mut acts,
            );
        }
        self.library_open = open_map;
        self.info_open = info;
        if to_stick {
            self.stick_open();
        }
        if let Some(id) = acts.start {
            self.start_module(&id);
        }
        if let Some(id) = acts.restart {
            self.restart_module(&id);
        }
        if let Some(id) = acts.stop {
            // Die Zeile zeigt „Wird beendet …“ und dann wieder „Starten“.
            self.runner.stop(&id);
        }
        if let Some(url) = acts.open {
            self.open_browser(&url);
        }
        if acts.to_catalog {
            self.view = View::Catalog;
        }
        if acts.remove.is_some() {
            self.confirm = acts.remove;
        }
        if acts.share_on {
            self.share_turn_on();
        }
        if acts.share_off {
            self.share_stop();
        }
    }

    /// Kopfzeile eines Inhalts-Abschnitts in der Bibliothek: Anzahl und Gesamtgröße.
    fn library_title(
        &self,
        key: &str,
        name: Option<String>,
        packs: &[&funkloch_core::state::InstalledPack],
    ) -> String {
        let size: u64 = packs
            .iter()
            .map(|p| self.sizes.get(&format!("p:{}", p.id)).copied().unwrap_or(0))
            .sum();
        let mut args = vec![
            ("count", Arg::from(packs.len())),
            ("size", Arg::from(format::size(&self.loc, size))),
        ];
        if let Some(n) = name {
            args.push(("name", Arg::from(n)));
        }
        self.loc.tr_args(key, &args)
    }

    fn row_info_texts(&self) -> (String, String) {
        (self.loc.tr("action-info"), self.loc.tr("action-info-hint"))
    }

    /// Eine Programmzeile der Bibliothek samt Detailbereich.
    fn library_module_row(
        &self,
        ui: &mut egui::Ui,
        m: &funkloch_core::state::InstalledModule,
        info: &mut Option<(String, String)>,
        acts: &mut LibraryActions,
    ) {
        let is_share = m.id == SHARE_MODULE;
        let has_packs = is_share || funkloch_core::launch::can_start(m, self.state.packs.values());
        let run_state = self.runner.state(&m.id);
        let name = display_name(&m.name, &m.id, self.loc.lang());
        let size = self.sizes.get(&format!("m:{}", m.id)).copied().unwrap_or(0);
        let size_text = format::size(&self.loc, size);
        let busy = self.is_busy_with(&m.id);
        let sub = match &run_state {
            _ if is_share => Some((self.share_row_sub(), false)),
            Some(ModState::Running(p)) => {
                let running = self
                    .loc
                    .tr_args("module-running", &[("url", Arg::from(p.url()))]);
                Some((
                    match self.helper_hint(&m.id) {
                        Some(hint) => format!("{running} · {hint}"),
                        None => running,
                    },
                    false,
                ))
            }
            Some(ModState::Starting) => Some((self.loc.tr("action-starting"), false)),
            Some(ModState::Stopping) => Some((self.loc.tr("action-stopping"), false)),
            None if !has_packs => Some((self.loc.tr("row-needs-pack"), false)),
            None => Some((self.loc.tr("kind-module"), false)),
        };
        let (label, hint) = self.row_info_texts();
        self.force_info(info, "lib-m", &m.id);
        let is_open = info
            .as_ref()
            .is_some_and(|(s, i)| s == "lib-m" && *i == m.id);
        let key = format!("lib-m:{}", m.id);
        let w = style::action_col_wide();
        let clicked = style::list_row(
            ui,
            &style::ListRow {
                key: &key,
                name: &name,
                program: true,
                sub: sub.as_ref().map(|(t, w)| (t.as_str(), *w)),
                version: &m.version,
                size: &size_text,
                action_w: w,
                info_open: is_open,
                info_label: &label,
                info_hint: &hint,
            },
            |ui| {
                if is_share {
                    // Eine einzige Schaltfläche über die ganze Spalte: sie ist selbst „beenden“.
                    let (on, key) = match run_state {
                        Some(ModState::Stopping) => (true, "action-stopping"),
                        Some(_) => (true, "share-action-off"),
                        None => (false, "share-action-on"),
                    };
                    let emph = if on {
                        style::Emph::Outline
                    } else {
                        style::Emph::Filled
                    };
                    let enabled = !busy && !matches!(run_state, Some(ModState::Stopping));
                    if style::compact(ui, emph, enabled, &self.loc.tr(key), w).clicked() {
                        if on {
                            acts.share_off = true;
                        } else {
                            acts.share_on = true;
                        }
                    }
                    return;
                }
                // Rechts: „Beenden“ (nur wenn etwas läuft oder startet), links
                // davon die Hauptaktion. Ohne „Beenden“ bleibt der Platz frei,
                // damit die Hauptaktion immer an derselben Stelle steht.
                let stop_w = style::action_stop_w();
                let main_w = style::action_main_w();
                if matches!(run_state, Some(ModState::Running(_) | ModState::Starting)) {
                    if style::compact(
                        ui,
                        style::Emph::Outline,
                        true,
                        &self.loc.tr("action-stop"),
                        stop_w,
                    )
                    .clicked()
                    {
                        acts.stop = Some(m.id.clone());
                    }
                } else {
                    // Platz von „Beenden“ samt Abstand freihalten.
                    ui.add_space(stop_w + ui.spacing().item_spacing.x);
                }
                match &run_state {
                    Some(ModState::Running(p)) => {
                        if style::compact(
                            ui,
                            style::Emph::Filled,
                            true,
                            &self.loc.tr("action-open-browser"),
                            main_w,
                        )
                        .clicked()
                        {
                            acts.open = Some(p.url().to_string());
                        }
                    }
                    Some(ModState::Starting) => {
                        style::compact(
                            ui,
                            style::Emph::Filled,
                            false,
                            &self.loc.tr("action-starting"),
                            main_w,
                        );
                    }
                    Some(ModState::Stopping) => {
                        style::compact(
                            ui,
                            style::Emph::Filled,
                            false,
                            &self.loc.tr("action-stopping"),
                            main_w,
                        );
                    }
                    None => {
                        if style::compact(
                            ui,
                            style::Emph::Filled,
                            has_packs && !busy,
                            &self.loc.tr("action-start"),
                            main_w,
                        )
                        .on_disabled_hover_text(self.loc.tr("module-needs-pack"))
                        .clicked()
                        {
                            acts.start = Some(m.id.clone());
                        }
                    }
                }
            },
        );
        toggle_info(info, clicked, "lib-m", &m.id);
        if !is_open {
            return;
        }
        style::detail(ui, |ui| {
            if let Some(i) = &self.installer {
                if let Ok(dir) = i.data().module_dir(&m.id, &m.version) {
                    ui.add(
                        egui::Label::new(style::value(self.loc.tr_args(
                            "label-location",
                            &[("path", Arg::from(dir.display().to_string()))],
                        )))
                        .wrap(),
                    );
                }
            }
            ui.add(
                egui::Label::new(style::value(
                    self.loc
                        .tr_args("label-platform", &[("platform", Arg::from(&m.platform))]),
                ))
                .wrap(),
            );
            ui.add(
                egui::Label::new(style::value(
                    self.loc.tr_args("label-id", &[("id", Arg::from(&m.id))]),
                ))
                .wrap(),
            );
            if let Some(own) = self.module_data_path(m) {
                ui.add(
                    egui::Label::new(self.loc.tr_args(
                        "module-data-kept",
                        &[("path", Arg::from(own.display().to_string()))],
                    ))
                    .wrap(),
                );
            }
            if run_state.is_none() && !has_packs {
                ui.add(egui::Label::new(self.loc.tr("module-needs-pack")).wrap());
                if ui.link(self.loc.tr("library-go-catalog")).clicked() {
                    acts.to_catalog = true;
                }
            }
            if matches!(run_state, Some(ModState::Running(_))) {
                self.helper_restart_buttons(ui, m, acts);
            }
            ui.horizontal(|ui| match &run_state {
                Some(_) if is_share => {}
                Some(ModState::Running(_) | ModState::Starting) => {
                    if style::secondary(ui, true, &self.loc.tr("action-stop")).clicked() {
                        acts.stop = Some(m.id.clone());
                    }
                }
                Some(ModState::Stopping) => {}
                None => {
                    if style::secondary(ui, !busy, &self.loc.tr("action-remove")).clicked() {
                        acts.remove = Some(Confirm::Remove {
                            label: name.clone(),
                            task: Task::RemoveModule(m.id.clone()),
                        });
                    }
                }
            });
        });
    }

    /// Aufklappbare Liste installierter Inhalte (unter ihrem Programm oder „Weitere Inhalte“).
    /// Standard: aufgeklappt – die Inhalte sind ja installiert.
    #[allow(clippy::too_many_arguments)]
    fn library_packs(
        &self,
        ui: &mut egui::Ui,
        open_map: &mut HashMap<String, bool>,
        info: &mut Option<(String, String)>,
        key: &str,
        title: String,
        packs: &mut [&funkloch_core::state::InstalledPack],
        acts: &mut LibraryActions,
    ) {
        if packs.is_empty() {
            return;
        }
        let lang = self.loc.lang().to_string();
        packs.sort_by_cached_key(|p| {
            (
                outline::fold(&display_name(&p.name, &p.id, &lang)),
                p.id.clone(),
            )
        });
        let open = open_map.get(key).copied().unwrap_or(true);
        if style::disclosure(ui, open, &title).clicked() {
            open_map.insert(key.to_string(), !open);
        }
        if !open {
            return;
        }
        let (label, hint) = self.row_info_texts();
        style::nested(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for p in packs.iter() {
                self.force_info(info, "lib-p", &p.id);
                let is_open = info
                    .as_ref()
                    .is_some_and(|(s, i)| s == "lib-p" && *i == p.id);
                let rect = egui::Rect::from_min_size(
                    ui.cursor().min,
                    egui::vec2(ui.available_width(), style::row_height()),
                );
                if !is_open && !ui.is_rect_visible(rect) {
                    ui.allocate_space(rect.size());
                    continue;
                }
                let name = display_name(&p.name, &p.id, &lang);
                let size = self.sizes.get(&format!("p:{}", p.id)).copied().unwrap_or(0);
                let size_text = format::size(&self.loc, size);
                let missing = !self.state.modules.contains_key(&p.module);
                let sub = missing.then(|| self.loc.tr("row-module-missing"));
                let rkey = format!("lib-p:{}", p.id);
                let clicked = style::list_row(
                    ui,
                    &style::ListRow {
                        key: &rkey,
                        name: &name,
                        program: false,
                        sub: sub.as_deref().map(|t| (t, false)),
                        version: &p.version,
                        size: &size_text,
                        action_w: style::action_col_wide(),
                        info_open: is_open,
                        info_label: &label,
                        info_hint: &hint,
                    },
                    |_| {},
                );
                toggle_info(info, clicked, "lib-p", &p.id);
                if !is_open {
                    continue;
                }
                ui.add_space(style::space(1.0));
                style::detail(ui, |ui| {
                    if missing {
                        ui.add(
                            egui::Label::new(self.loc.tr_args(
                                "label-needs-module",
                                &[("module", Arg::from(&p.module))],
                            ))
                            .wrap(),
                        );
                    }
                    if let Some(l) = &p.language {
                        ui.label(style::value(
                            self.loc
                                .tr_args("label-language", &[("language", Arg::from(l))]),
                        ));
                    }
                    license_block(
                        ui,
                        &self.loc,
                        &p.license,
                        p.attribution.as_deref(),
                        p.source.as_deref(),
                    );
                    if let Some(i) = &self.installer {
                        if let Ok(dir) = i.data().pack_dir(&p.id, &p.version) {
                            ui.add(
                                egui::Label::new(style::value(self.loc.tr_args(
                                    "label-location",
                                    &[("path", Arg::from(dir.display().to_string()))],
                                )))
                                .wrap(),
                            );
                        }
                    }
                    ui.add(
                        egui::Label::new(style::value(
                            self.loc.tr_args("label-id", &[("id", Arg::from(&p.id))]),
                        ))
                        .wrap(),
                    );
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
                        acts.remove = Some(Confirm::Remove {
                            label: name.clone(),
                            task: Task::RemovePack(p.id.clone()),
                        });
                    }
                });
            }
        });
    }

    fn catalog_view(&mut self, ui: &mut egui::Ui) {
        let free = self
            .installer
            .as_ref()
            .and_then(|i| available_space(i.data().root()));
        ui.horizontal(|ui| {
            ui.heading(self.loc.tr("catalog-title"));
            if let Some(free) = free {
                ui.add_space(style::space(1.0));
                ui.label(style::note(self.loc.tr_args(
                    "library-free",
                    &[("free", Arg::from(format::size(&self.loc, free)))],
                )));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if style::secondary(ui, true, &self.loc.tr("action-reload")).clicked() {
                    self.reload_sources(true);
                }
            });
        });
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

        self.search_bar(ui);
        // Neue Suche: die Auf-/Zu-Wahl der vorigen Suche gilt nicht mehr.
        let folded = outline::terms(&self.search).join(" ");
        if folded != self.search_seen {
            self.search_open.clear();
            self.search_seen = folded;
        }
        let searching = !self.search_seen.is_empty();
        let lang = self.loc.lang().to_string();
        let sort = if self.sort_by_size {
            outline::Sort::Size
        } else {
            outline::Sort::Name
        };
        let outlines: Vec<Option<outline::Outline>> = self
            .sources
            .iter()
            .map(|sv| {
                sv.status.catalog().map(|vc| {
                    outline::build(
                        &vc.catalog.modules,
                        &vc.catalog.packs,
                        &self.search,
                        &lang,
                        sort,
                    )
                })
            })
            .collect();
        let hits: usize = outlines.iter().flatten().map(|o| o.hits).sum();
        let total: usize = outlines.iter().flatten().map(|o| o.total).sum();
        if searching {
            if hits == 0 {
                ui.add(
                    egui::Label::new(style::h2(self.loc.tr_args(
                        "catalog-search-none",
                        &[("query", Arg::from(self.search.trim()))],
                    )))
                    .wrap(),
                );
                return;
            }
            ui.label(style::value(self.loc.tr_args(
                "catalog-search-count",
                &[("hits", Arg::from(hits)), ("total", Arg::from(total))],
            )));
            ui.add_space(style::space(1.0));
        }

        let mut browse_open = std::mem::take(&mut self.browse_open);
        let mut search_open = std::mem::take(&mut self.search_open);
        let mut info = self.info_open.take();
        let mut action: Option<Confirm> = None;
        let mut first = true;
        for (sv, outline) in self.sources.iter().zip(&outlines) {
            let (Some(vc), Some(outline)) = (sv.status.catalog(), outline) else {
                continue;
            };
            if searching && outline.sections.is_empty() {
                continue;
            }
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
            let (modules, packs) = (&vc.catalog.modules, &vc.catalog.packs);
            let label = source_label(&sv.source);
            let (scope_m, scope_p) = (format!("{label}|m"), format!("{label}|p"));
            for section in &outline.sections {
                let id = section.module.map_or("", |i| modules[i].id.as_str());
                let key = format!("{label}|{id}");
                let module = section.module.map(|i| &modules[i]);
                let installed = module.is_some_and(|m| self.state.modules.contains_key(&m.id));
                if let Some(m) = module {
                    if let Some(c) = self.catalog_row(
                        ui,
                        Offer::Module(m, &vc.location),
                        &scope_m,
                        &mut info,
                        false,
                        sv.mirror.as_ref(),
                    ) {
                        action = Some(c);
                    }
                }
                if section.packs.is_empty() {
                    ui.add_space(style::space(1.0));
                    continue;
                }
                let name = module.map(|m| display_name(&m.name, &m.id, &lang));
                let shown = section.packs.len();
                let size_sum: u64 = section.packs.iter().map(|&i| packs[i].total_size()).sum();
                let size_text = format::size(&self.loc, size_sum);
                let title = match (&name, searching && shown < section.packs_total) {
                    (Some(n), false) => self.loc.tr_args(
                        "catalog-packs-for",
                        &[
                            ("name", Arg::from(n)),
                            ("count", Arg::from(shown)),
                            ("size", Arg::from(size_text)),
                        ],
                    ),
                    (Some(n), true) => self.loc.tr_args(
                        "catalog-packs-for-filtered",
                        &[
                            ("name", Arg::from(n)),
                            ("shown", Arg::from(shown)),
                            ("total", Arg::from(section.packs_total)),
                            ("size", Arg::from(size_text)),
                        ],
                    ),
                    (None, _) => self.loc.tr_args(
                        "catalog-packs-other",
                        &[("count", Arg::from(shown)), ("size", Arg::from(size_text))],
                    ),
                };
                // Standard: Programm installiert (oder gar kein Programm) → auf; mit Suche: Inhalt trifft → auf.
                let default_open = if searching {
                    section.pack_hit
                } else {
                    installed || module.is_none()
                };
                #[cfg(feature = "screenshot")]
                let default_open = match (searching, self.shot_open) {
                    (false, Some(o)) => o,
                    _ => default_open,
                };
                let map = if searching {
                    &mut search_open
                } else {
                    &mut browse_open
                };
                let open = map.get(&key).copied().unwrap_or(default_open);
                if style::disclosure(ui, open, &title).clicked() {
                    map.insert(key, !open);
                }
                if !open {
                    ui.add_space(style::space(1.0));
                    continue;
                }
                style::nested(ui, |ui| {
                    if let (Some(m), false, Some(n)) = (module, installed, &name) {
                        ui.add(
                            egui::Label::new(
                                self.loc
                                    .tr_args("catalog-needs-module", &[("name", Arg::from(n))]),
                            )
                            .wrap(),
                        );
                        let ok = !self.is_busy_with(&m.id)
                            && self
                                .installer
                                .as_ref()
                                .is_some_and(|i| i.check_module(m).is_ok());
                        if style::secondary(ui, ok, &self.loc.tr("action-install-module")).clicked()
                        {
                            action = Some(self.install_module_confirm(m, &vc.location, n));
                        }
                        ui.add_space(style::space(1.0));
                    }
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for &pi in &section.packs {
                        let pack = &packs[pi];
                        self.force_info(&mut info, &scope_p, &pack.id);
                        let is_open = info
                            .as_ref()
                            .is_some_and(|(s, i)| *s == scope_p && *i == pack.id);
                        let rect = egui::Rect::from_min_size(
                            ui.cursor().min,
                            egui::vec2(ui.available_width(), style::row_height()),
                        );
                        // Nur sichtbare Zeilen zeichnen: so bleiben auch viele hundert Einträge flüssig.
                        if !is_open && !ui.is_rect_visible(rect) {
                            ui.allocate_space(rect.size());
                            continue;
                        }
                        if let Some(c) = self.catalog_row(
                            ui,
                            Offer::Pack(pack, &vc.location),
                            &scope_p,
                            &mut info,
                            module.is_none(),
                            sv.mirror.as_ref(),
                        ) {
                            action = Some(c);
                        }
                    }
                });
                ui.add_space(style::space(1.0));
            }
        }
        self.browse_open = browse_open;
        self.search_open = search_open;
        self.info_open = info;
        if action.is_some() {
            self.confirm = action;
        }
    }

    /// Suchfeld oben im Katalog. Strg/Cmd+F setzt den Fokus, Esc leert.
    fn search_bar(&mut self, ui: &mut egui::Ui) {
        let id = ui.make_persistent_id("catalog-search");
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let mut clear = false;
        let size = egui::vec2(ui.available_width(), style::space(4.0));
        ui.allocate_ui_with_layout(
            size,
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                let sort_key = if self.sort_by_size {
                    "catalog-sort-size"
                } else {
                    "catalog-sort-name"
                };
                if style::secondary(ui, true, &self.loc.tr(sort_key)).clicked() {
                    self.sort_by_size = !self.sort_by_size;
                }
                if !self.search.is_empty()
                    && style::secondary(ui, true, &self.loc.tr("catalog-search-clear")).clicked()
                {
                    clear = true;
                }
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .id(id)
                        .hint_text(self.loc.tr("catalog-search-hint"))
                        .desired_width(f32::INFINITY),
                );
                let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                if esc && (resp.has_focus() || resp.lost_focus()) {
                    clear = true;
                }
            },
        );
        if clear {
            self.search.clear();
        }
        ui.add_space(style::space(1.0));
    }

    fn install_module_confirm(
        &self,
        m: &ModuleEntry,
        location: &CatalogLocation,
        label: &str,
    ) -> Confirm {
        Confirm::Install {
            label: label.to_string(),
            size: Installer::module_download_size(m).unwrap_or(0),
            largest: 0,
            task: Task::InstallModule(location.clone(), Box::new(m.clone())),
        }
    }

    /// Eine Zeile im Katalog samt Detailbereich. Liefert eine Bestätigungsanfrage, wenn geklickt wurde.
    fn catalog_row(
        &self,
        ui: &mut egui::Ui,
        offer: Offer<'_>,
        scope: &str,
        info: &mut Option<(String, String)>,
        show_needs: bool,
        stick: Option<&MirrorIndex>,
    ) -> Option<Confirm> {
        let lang = self.loc.lang();
        let (id, name, description, version) = match &offer {
            Offer::Module(m, _) => (&m.id, &m.name, &m.description, &m.version),
            Offer::Pack(p, _) => (&p.id, &p.name, &p.description, &p.version),
        };
        let is_module = matches!(offer, Offer::Module(..));
        let installed_version = match &offer {
            Offer::Module(..) => self.state.modules.get(id).map(|m| m.version.as_str()),
            Offer::Pack(..) => self.state.packs.get(id).map(|p| p.version.as_str()),
        };
        let update = installed_version.is_some_and(|v| compare_versions(version, v).is_gt());
        // Älterer Stand (z. B. vom Stick) als installiert: nie zurückstufen.
        let older = installed_version.is_some_and(|v| compare_versions(version, v).is_lt());
        let label = display_name(name, id, lang);
        // Module, die es für dieses System nicht gibt: Fehlertext statt Schaltfläche.
        let unavailable = match (&offer, &self.installer) {
            (Offer::Module(m, _), Some(installer)) => installer.check_module(m).err(),
            _ => None,
        };
        let size = match &offer {
            Offer::Module(m, _) => Installer::module_download_size(m),
            Offer::Pack(p, _) => Some(p.total_size()),
        };
        let size_text = size.map_or(String::new(), |s| format::size(&self.loc, s));
        // Stick-Quelle: Liegt alles, was die Installation braucht, auf dem Stick?
        let on_stick = stick.map(|idx| match &offer {
            Offer::Module(m, _) => {
                funkloch_core::platform::select_build(&m.builds).is_some_and(|(_, f)| idx.has(f))
            }
            Offer::Pack(p, _) => idx.has_all(p.files.iter()),
        });
        let main = if unavailable.is_some() {
            Some((self.loc.tr("row-unavailable"), true))
        } else if update {
            Some((self.loc.tr("row-update"), false))
        } else if older {
            Some((self.loc.tr("row-newer-installed"), false))
        } else if is_module {
            Some((self.loc.tr("kind-module"), false))
        } else {
            None
        };
        let stick_text = on_stick.map(|on| {
            self.loc.tr(if on {
                "row-on-stick"
            } else {
                "row-not-on-stick"
            })
        });
        let sub = match (main, stick_text) {
            (Some((t, w)), Some(s)) => Some((format!("{t} · {s}"), w)),
            (Some(m), None) => Some(m),
            (None, Some(s)) => Some((s, false)),
            (None, None) => None,
        };
        let (info_label, info_hint) = self.row_info_texts();
        self.force_info(info, scope, id);
        let is_open = info.as_ref().is_some_and(|(s, i)| s == scope && i == id);
        let key = format!("{scope}:{id}");
        let w = style::action_col();
        let mut result = None;
        let clicked = style::list_row(
            ui,
            &style::ListRow {
                key: &key,
                name: &label,
                program: is_module,
                sub: sub.as_ref().map(|(t, w)| (t.as_str(), *w)),
                version,
                size: &size_text,
                action_w: w,
                info_open: is_open,
                info_label: &info_label,
                info_hint: &info_hint,
            },
            |ui| {
                if self.is_busy_with(id) {
                    style::compact(
                        ui,
                        style::Emph::Outline,
                        false,
                        &self.loc.tr("action-busy"),
                        w,
                    );
                    return;
                }
                if unavailable.is_some() {
                    style::compact(
                        ui,
                        style::Emph::Outline,
                        false,
                        &self.loc.tr("action-unavailable"),
                        w,
                    );
                    return;
                }
                let (key, emph, newer) = match installed_version {
                    None => ("action-install", style::Emph::Outline, true),
                    Some(_) if update => ("action-update", style::Emph::Filled, true),
                    Some(_) => ("action-installed", style::Emph::Outline, false),
                };
                let clicked = style::compact(ui, emph, newer, &self.loc.tr(key), w).clicked();
                if clicked {
                    result = Some(match &offer {
                        Offer::Module(m, loc) => self.install_module_confirm(m, loc, &label),
                        Offer::Pack(p, loc) => Confirm::Install {
                            label: label.clone(),
                            size: p.total_size(),
                            largest: p.largest_file(),
                            task: Task::InstallPack((*loc).clone(), Box::new((*p).clone())),
                        },
                    });
                }
            },
        );
        toggle_info(info, clicked, scope, id);
        if is_open {
            ui.add_space(style::space(1.0));
            style::detail(ui, |ui| {
                let desc = localized(description, lang);
                if !desc.is_empty() {
                    ui.add(egui::Label::new(desc).wrap());
                }
                if let Some(e) = &unavailable {
                    ui.add(egui::Label::new(style::warn(ui, self.loc.error(e))).wrap());
                }
                let mut facts = Vec::new();
                if let (Some(v), true) = (installed_version, update) {
                    facts.push(
                        self.loc
                            .tr_args("label-installed-version", &[("version", Arg::from(v))]),
                    );
                }
                if let Offer::Pack(p, _) = &offer {
                    if let Some(l) = &p.language {
                        facts.push(
                            self.loc
                                .tr_args("label-language", &[("language", Arg::from(l))]),
                        );
                    }
                }
                facts.push(self.loc.tr_args("label-id", &[("id", Arg::from(id))]));
                ui.add(egui::Label::new(style::value(facts.join(" · "))).wrap());
                if let Offer::Pack(p, _) = &offer {
                    if show_needs && !self.state.modules.contains_key(&p.module) {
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
            });
        }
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
            ui.label(style::note(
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
        self.share_settings(ui);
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
                Confirm::Install {
                    label,
                    size,
                    largest,
                    ..
                } => {
                    ui.label(
                        style::h2(
                            self.loc
                                .tr_args("confirm-install-title", &[("name", Arg::from(label))]),
                        )
                        .strong(),
                    );
                    ui.add_space(style::space(1.0));
                    if let Confirm::Install {
                        task: Task::InstallPack(_, pack),
                        ..
                    } = confirm
                    {
                        license_block(
                            ui,
                            &self.loc,
                            &pack.license,
                            pack.attribution.as_deref(),
                            pack.source.as_deref(),
                        );
                    }
                    ui.label(style::note(self.loc.tr_args(
                        "confirm-size",
                        &[("size", Arg::from(format::size(&self.loc, *size)))],
                    )));
                    let enough = match free {
                        Some(f) => {
                            ui.label(style::note(self.loc.tr_args(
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
                    // FAT32 nimmt keine Dateien über 4 GB auf (nur prüfen, wenn nötig).
                    let fits = *largest <= FAT_MAX_FILE
                        || self.installer.as_ref().is_none_or(|i| {
                            #[cfg(feature = "screenshot")]
                            if self.shot_state.as_deref() == Some("fat32") {
                                return false;
                            }
                            let fs = filesystem_name(i.data().root());
                            filesystem_holds_file(fs.as_deref(), *largest)
                        });
                    if !fits {
                        ui.add(
                            egui::Label::new(style::warn(ui, self.loc.tr("confirm-fat-limit")))
                                .wrap(),
                        );
                    }
                    ("confirm-install-yes", enough && fits)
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
                    if let Confirm::Remove {
                        task: Task::RemoveModule(id),
                        ..
                    } = confirm
                    {
                        let own = self
                            .state
                            .modules
                            .get(id)
                            .and_then(|m| self.module_data_path(m));
                        if let Some(own) = own {
                            ui.add(
                                egui::Label::new(self.loc.tr_args(
                                    "module-data-kept",
                                    &[("path", Arg::from(own.display().to_string()))],
                                ))
                                .wrap(),
                            );
                        }
                    }
                    ("confirm-remove-yes", true)
                }
                Confirm::Share => {
                    ui.label(style::h2(self.loc.tr("share-confirm-title")).strong());
                    ui.add_space(style::space(1.0));
                    for key in [
                        "share-confirm-who",
                        "share-confirm-plain",
                        "share-confirm-end",
                    ] {
                        ui.add(egui::Label::new(self.loc.tr(key)).wrap());
                    }
                    ("share-confirm-yes", true)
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
            Some(true) => match self.confirm.take() {
                Some(Confirm::Install { label, task, .. } | Confirm::Remove { label, task }) => {
                    self.enqueue(label, task)
                }
                Some(Confirm::Share) => self.share_confirmed(),
                None => {}
            },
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
        let for_share = std::mem::take(&mut self.share.picking_folder);
        let for_stick = std::mem::take(&mut self.stick.picking);
        match result {
            crate::picker::Picked::Folder(path) if for_share => self.share_folder_picked(path),
            crate::picker::Picked::Folder(path) if for_stick => self.stick_target_picked(path),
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
        self.runner.set_context(&ctx);
        self.poll_fetch();
        self.poll_worker();
        self.poll_modules();
        self.sync_share();
        self.poll_picker();
        self.poll_stick();
        #[cfg(feature = "screenshot")]
        self.shot_stage();
        if self.runner.any_active() {
            // Beendete Module bemerken, auch ohne Mausbewegung.
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        self.handle_dropped_folders(&ctx);

        egui::Panel::top("top")
            .frame(style::panel_frame(ui))
            .show(ui, |ui| self.top_bar(ui));
        let bar = egui::Panel::bottom("bottom")
            .frame(style::panel_frame(ui))
            .show(ui, |ui| self.bottom_bar(ui));
        #[cfg(feature = "screenshot")]
        if self.shot.is_some() {
            eprintln!("STATUSLEISTE {}", bar.response.rect.height());
        }
        #[cfg(not(feature = "screenshot"))]
        let _ = bar;
        if self.stick_selecting() {
            egui::Panel::bottom("stick-bottom")
                .frame(style::panel_frame(ui))
                .show(ui, |ui| {
                    style::bar_frame(ui).show(ui, |ui| self.stick_bottom(ui));
                });
        }
        egui::CentralPanel::default()
            .frame(style::central_frame(ui))
            .show(ui, |ui| {
                self.update_banner(ui);
                self.stick_found_banner(ui);
                ui.add_space(style::space(1.0));
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.view {
                        View::Library => self.library_view(ui),
                        View::Catalog => self.catalog_view(ui),
                        View::Sources => self.sources_view(ui),
                        View::Settings => self.settings_view(ui),
                        View::Stick => self.stick_view(ui),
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
