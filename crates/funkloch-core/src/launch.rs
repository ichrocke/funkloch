//! Start von Modulen (FUNKLOCH.md §6).
//!
//! 1. [`plan`] stellt die Befehlszeile zusammen:
//!    `<exe> --bind 127.0.0.1 --port 0 --pack <datei> … --lang de [--daten <ordner>]`.
//! 2. [`start`] startet den Prozess, wartet (mit Zeitlimit) auf die Zeile
//!    `{"event":"ready","url":"…"}` auf stdout und sammelt die letzten Zeilen
//!    von stderr für verständliche Fehlermeldungen.
//! 3. [`ModuleProcess::stop`] beendet das Modul: Zuerst wird stdin geschlossen
//!    (das Modul beendet sich dann selbst, auf allen Systemen gleich), nach
//!    kurzer Wartezeit hart. Stürzt der Launcher ab, schließt das System die
//!    Pipe ebenfalls – so bleibt kein verwaister Server zurück.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::error::{Error, Result};
use crate::manifest::{Helper, ModuleManifest};
use crate::paths::DataDir;
use crate::platform::executable_file_name;
use crate::state::{InstalledModule, InstalledPack};

/// Standard-Zeitlimit bis zur `ready`-Zeile.
pub const READY_TIMEOUT: Duration = Duration::from_secs(20);
/// So lange darf sich ein Modul nach dem Schließen von stdin Zeit lassen.
pub const STOP_GRACE: Duration = Duration::from_secs(3);
/// So viele Zeilen von stderr werden für Fehlermeldungen aufbewahrt.
const LOG_LINES: usize = 12;
/// Höchstlänge einer gelesenen Zeile (Schutz vor endlosen Ausgaben).
const MAX_LINE: usize = 4096;

/// Netzwerk-Freigabe eines Moduls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Bind {
    /// Nur dieser Rechner (`127.0.0.1`) – Standard.
    #[default]
    Localhost,
    /// Im lokalen Netz sichtbar (`0.0.0.0`) – nur nach ausdrücklicher Zustimmung.
    Lan,
}

impl Bind {
    fn address(self) -> &'static str {
        match self {
            Bind::Localhost => "127.0.0.1",
            Bind::Lan => "0.0.0.0",
        }
    }
}

/// Umgebungsvariablen, die ein Modul zusätzlich bekommt (z. B. ein Zugangscode,
/// der nicht in der Befehlszeile stehen soll). `Debug` nennt nur die Namen.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct EnvVars(Vec<(OsString, OsString)>);

impl EnvVars {
    /// Setzt eine Variable (ersetzt eine gleichnamige).
    pub fn set(&mut self, name: impl Into<OsString>, value: impl Into<OsString>) {
        let name = name.into();
        self.0.retain(|(n, _)| *n != name);
        self.0.push((name, value.into()));
    }

    /// Alle Variablen mit Wert.
    pub fn iter(&self) -> impl Iterator<Item = (&OsString, &OsString)> {
        self.0.iter().map(|(n, v)| (n, v))
    }

    /// Keine Variablen?
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl std::fmt::Debug for EnvVars {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|(n, _)| n))
            .finish()
    }
}

/// Fertige Befehlszeile zum Start eines Moduls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    /// Modul-ID (für Meldungen).
    pub module: String,
    /// Pfad des Programms.
    pub program: PathBuf,
    /// Argumente.
    pub args: Vec<OsString>,
    /// Arbeitsordner (Modulordner).
    pub working_dir: PathBuf,
    /// Zusätzliche Umgebungsvariablen (Werte erscheinen nie in `Debug`).
    pub env: EnvVars,
}

impl LaunchPlan {
    /// Hängt `<option> <adresse>` an: Adresse eines laufenden Helfer-Moduls
    /// (`uses` in `module.toml`, siehe [`helpers`]).
    pub fn with_helper(mut self, arg: &str, url: &str) -> Self {
        self.args.push(arg.into());
        self.args.push(url.into());
        self
    }

    /// Ergänzt `--base-path <pfad>` (Modul hinter einem Reverse-Proxy unter
    /// einem Pfadpräfix, z. B. `/wiki`; siehe FUNKLOCH.md §6). Der Launcher
    /// startet Module mit Freigabe-Angabe immer so ([`crate::share`]).
    pub fn with_base_path(mut self, base_path: &str) -> Self {
        self.args.push("--base-path".into());
        self.args.push(base_path.into());
        self
    }
}

/// Eingebaute Vorgaben für ausgelieferte Module ohne `uses` in `module.toml`:
/// (Modul-ID, Helfer-Modul, Option). `funkloch-ki` kann in `funkloch-wiki`
/// nachschlagen (`--wiki-url`), `funkloch-uebersetzer` mit `funkloch-sprache`
/// diktieren und vorlesen (`--sprache-url`).
const BUILTIN_HELPERS: &[(&str, &str, &str)] = &[
    ("funkloch-ki", "funkloch-wiki", "--wiki-url"),
    ("funkloch-uebersetzer", "funkloch-sprache", "--sprache-url"),
];

/// Helfer, die der Launcher beim Start eines Moduls, das sie nutzt, ohne
/// Browserfenster mitstartet (erst der Helfer, dann das Modul). Nur solche, die
/// sofort bereit sind und Modelle erst bei Bedarf laden: Funkloch Sprache
/// meldet sich in Sekundenbruchteilen. Das Wiki startet dagegen nur auf
/// Knopfdruck (großes Archiv, Suchindex).
const START_ALONGSIDE: &[&str] = &["funkloch-sprache"];

/// Soll der Launcher diesen installierten Helfer mitstarten? Ja, wenn er in
/// [`START_ALONGSIDE`] steht und Pakete hat (ohne Erkennungsmodell und Stimme
/// könnte er nichts beitragen).
pub fn start_alongside<'a>(
    helper: &InstalledModule,
    packs: impl IntoIterator<Item = &'a InstalledPack>,
) -> bool {
    START_ALONGSIDE.contains(&helper.id.as_str()) && !matching_packs(helper, packs).is_empty()
}

fn builtin_helpers(id: &str) -> Vec<Helper> {
    BUILTIN_HELPERS
        .iter()
        .filter(|(m, ..)| *m == id)
        .map(|(_, module, arg)| Helper {
            module: (*module).to_string(),
            arg: (*arg).to_string(),
        })
        .collect()
}

/// Helfer-Module, die das Modul nutzen kann: `uses` aus `module.toml`, sonst
/// die eingebaute Vorgabe ([`BUILTIN_HELPERS`]).
pub fn helpers(manifest: &ModuleManifest) -> Vec<Helper> {
    if manifest.uses.is_empty() {
        builtin_helpers(&manifest.id)
    } else {
        manifest.uses.clone()
    }
}

/// Wie [`helpers`], für ein installiertes Modul: liest dessen `module.toml`.
/// Ist sie nicht lesbar, gilt die eingebaute Vorgabe.
pub fn installed_helpers(data: &DataDir, module: &InstalledModule) -> Vec<Helper> {
    data.module_dir(&module.id, &module.version)
        .and_then(|dir| ModuleManifest::load(&dir))
        .map_or_else(|_| builtin_helpers(&module.id), |m| helpers(&m))
}

/// Hat die Datei eine der Endungen (ohne Punkt, Groß/Klein egal)?
fn has_extension(file: &str, accepts: &[String]) -> bool {
    std::path::Path::new(file)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .is_some_and(|e| accepts.iter().any(|a| a.eq_ignore_ascii_case(&e)))
}

/// Dateien eines Pakets, die das Modul verarbeitet: per `accepts_packs`
/// (Dateiendungen) – oder, wenn das Modul keine nennt, alle Dateien der
/// Pakete, die im Katalog diesem Modul zugeordnet sind.
pub fn pack_files<'a>(module: &InstalledModule, pack: &'a InstalledPack) -> Vec<&'a str> {
    if module.accepts_packs.is_empty() {
        if pack.module == module.id {
            pack.files.iter().map(String::as_str).collect()
        } else {
            Vec::new()
        }
    } else {
        pack.files
            .iter()
            .map(String::as_str)
            .filter(|f| has_extension(f, &module.accepts_packs))
            .collect()
    }
}

/// Kann das Modul mit diesen installierten Paketen starten? Ja, wenn es
/// keine Pakete braucht (`needs_packs = false`) oder mindestens eins passt.
pub fn can_start<'a>(
    module: &InstalledModule,
    packs: impl IntoIterator<Item = &'a InstalledPack>,
) -> bool {
    !module.needs_packs || !matching_packs(module, packs).is_empty()
}

/// Installierte Pakete, die zum Modul passen (mindestens eine passende Datei).
pub fn matching_packs<'a>(
    module: &InstalledModule,
    packs: impl IntoIterator<Item = &'a InstalledPack>,
) -> Vec<&'a InstalledPack> {
    packs
        .into_iter()
        .filter(|p| !pack_files(module, p).is_empty())
        .collect()
}

/// Stellt die Befehlszeile laut §6 zusammen:
/// `<exe> --bind 127.0.0.1 --port 0 --pack <pfad> … --lang de`.
/// Mit `data_dir = true` zusätzlich `--daten <datenverzeichnis>/moduldaten/<id>`
/// (der Ordner wird angelegt).
pub fn plan(
    data: &DataDir,
    module: &InstalledModule,
    packs: &[&InstalledPack],
    lang: &str,
    bind: Bind,
) -> Result<LaunchPlan> {
    let dir = data.module_dir(&module.id, &module.version)?;
    let program = dir.join(executable_file_name(&module.executable));
    let mut args: Vec<OsString> = vec![
        "--bind".into(),
        bind.address().into(),
        "--port".into(),
        "0".into(),
    ];
    for p in packs {
        let pack_dir = data.pack_dir(&p.id, &p.version)?;
        for f in pack_files(module, p) {
            args.push("--pack".into());
            args.push(pack_dir.join(f).into_os_string());
        }
    }
    args.push("--lang".into());
    args.push(lang.into());
    if module.data_dir {
        let own = data.module_data_dir(&module.id)?;
        std::fs::create_dir_all(&own).map_err(|e| Error::io(&own, e))?;
        args.push("--daten".into());
        args.push(own.into_os_string());
    }
    Ok(LaunchPlan {
        module: module.id.clone(),
        program,
        args,
        working_dir: dir,
        env: EnvVars::default(),
    })
}

/// Die letzten Zeilen von stderr.
#[derive(Debug, Default, Clone)]
struct Tail(Arc<Mutex<VecDeque<String>>>);

impl Tail {
    fn push(&self, line: String) {
        if let Ok(mut t) = self.0.lock() {
            if t.len() >= LOG_LINES {
                t.pop_front();
            }
            t.push_back(line);
        }
    }

    fn text(&self) -> String {
        self.0
            .lock()
            .map(|t| t.iter().cloned().collect::<Vec<_>>().join("\n"))
            .unwrap_or_default()
    }
}

/// Liest Zeilen (begrenzt lang) und gibt sie weiter, bis der Strom endet.
fn read_lines(stream: impl Read, mut each: impl FnMut(String)) {
    let mut r = BufReader::new(stream);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match (&mut r).take(MAX_LINE as u64).read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => each(String::from_utf8_lossy(&buf).trim_end().to_string()),
        }
    }
}

/// Inhalt einer `ready`-Zeile.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Ready {
    /// Adresse auf diesem Rechner (zum Öffnen im Browser).
    pub url: String,
    /// Nur zur Anzeige: Adressen im Heimnetz (`funkloch-freigabe` nennt sie
    /// in `url`/`urls`), Hauptadresse zuerst. Bei anderen Modulen leer.
    pub addresses: Vec<String>,
    /// Nur zur Anzeige: Adresse mit mDNS-Namen (`http://funkloch.local:8080/`),
    /// wenn die Freigabe sich im Netz angemeldet hat (Feld `name_url`; ältere
    /// Freigaben kennen es nicht).
    pub name_url: Option<String>,
}

/// `http://<name>.local[:<port>]/` ohne Anmeldedaten und Pfad (zur Anzeige im Heimnetz)?
fn is_local_name_http(url: &url::Url) -> bool {
    url.scheme() == "http"
        && matches!(url.host(), Some(url::Host::Domain(d))
            if d.len() > ".local".len() && d.to_ascii_lowercase().ends_with(".local"))
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none()
}

/// `http://<host>:<port>/` auf diesem Rechner?
fn is_local_http(url: &url::Url) -> bool {
    let local = match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        None => false,
    };
    url.scheme() == "http" && local && url.port().is_some()
}

/// `http://<ip>:<port>/…` ohne Anmeldedaten (zur Anzeige im Heimnetz)?
fn is_plain_ip_http(url: &url::Url) -> bool {
    url.scheme() == "http"
        && matches!(url.host(), Some(url::Host::Ipv4(_) | url::Host::Ipv6(_)))
        && url.port().is_some()
        && url.username().is_empty()
        && url.password().is_none()
}

/// Wertet eine Zeile von stdout aus: `{"event":"ready","url":…[,"urls":[…]]}`.
///
/// Zum Öffnen wird nur `http://` zu diesem Rechner akzeptiert – der Launcher
/// öffnet keine beliebigen Adressen, die ein Modul nennt. Steht in `url` eine
/// Adresse im Heimnetz (Freigabe), wird die Adresse auf diesem Rechner aus
/// `urls` genommen; die übrigen `http://<ip>`-Adressen sind nur zur Anzeige.
pub fn parse_ready_line(line: &str) -> Option<Ready> {
    let v: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
    if v.get("event")?.as_str()? != "ready" {
        return None;
    }
    let mut all = vec![v.get("url")?.as_str()?];
    if let Some(list) = v.get("urls").and_then(|u| u.as_array()) {
        all.extend(list.iter().filter_map(|u| u.as_str()).take(32));
    }
    let mut ready = Ready::default();
    for text in all {
        let Ok(parsed) = url::Url::parse(text) else {
            continue;
        };
        if is_local_http(&parsed) {
            if ready.url.is_empty() {
                ready.url = text.to_string();
            }
        } else if is_plain_ip_http(&parsed) && !ready.addresses.iter().any(|a| a == text) {
            ready.addresses.push(text.to_string());
        }
    }
    ready.name_url = v
        .get("name_url")
        .and_then(|n| n.as_str())
        .filter(|n| url::Url::parse(n).is_ok_and(|u| is_local_name_http(&u)))
        .map(str::to_string);
    (!ready.url.is_empty()).then_some(ready)
}

/// Nur die Adresse zum Öffnen aus der `ready`-Zeile (siehe [`parse_ready_line`]).
pub fn parse_ready(line: &str) -> Option<String> {
    parse_ready_line(line).map(|r| r.url)
}

/// Ein laufendes Modul.
#[derive(Debug)]
pub struct ModuleProcess {
    module: String,
    child: Child,
    stdin: Option<ChildStdin>,
    url: String,
    addresses: Vec<String>,
    name_url: Option<String>,
    log: Tail,
}

/// Startet ein Modul und wartet auf seine `ready`-Zeile (höchstens `timeout`).
///
/// Blockiert – im Launcher deshalb in einem eigenen Thread aufrufen.
pub fn start(plan: &LaunchPlan, timeout: Duration) -> Result<ModuleProcess> {
    let mut cmd = Command::new(&plan.program);
    cmd.args(&plan.args)
        .envs(plan.env.iter())
        .current_dir(&plan.working_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        // Kein Konsolenfenster aufblitzen lassen.
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|e| Error::ModuleStartFailed {
        module: plan.module.clone(),
        detail: format!("{}: {e}", plan.program.display()),
    })?;
    let log = Tail::default();
    if let Some(err) = child.stderr.take() {
        let log = log.clone();
        let _ = std::thread::Builder::new()
            .name(format!("{}-stderr", plan.module))
            .spawn(move || read_lines(err, |l| log.push(l)));
    }
    let (tx, rx) = channel::<Ready>();
    if let Some(out) = child.stdout.take() {
        let _ = std::thread::Builder::new()
            .name(format!("{}-stdout", plan.module))
            .spawn(move || {
                let mut sent = false;
                // Weiterlesen, damit das Modul nie an einer vollen Pipe hängt.
                read_lines(out, |l| {
                    if !sent {
                        if let Some(ready) = parse_ready_line(&l) {
                            sent = true;
                            let _ = tx.send(ready);
                        }
                    }
                });
            });
    }
    let stdin = child.stdin.take();
    let mut process = ModuleProcess {
        module: plan.module.clone(),
        child,
        stdin,
        url: String::new(),
        addresses: Vec::new(),
        name_url: None,
        log,
    };
    let deadline = Instant::now() + timeout;
    loop {
        let wait = deadline
            .saturating_duration_since(Instant::now())
            .min(Duration::from_millis(100));
        match rx.recv_timeout(wait) {
            Ok(ready) => {
                process.url = ready.url;
                process.addresses = ready.addresses;
                process.name_url = ready.name_url;
                return Ok(process);
            }
            Err(RecvTimeoutError::Timeout) => {
                if let Ok(Some(status)) = process.child.try_wait() {
                    // Kurz warten, damit die letzten stderr-Zeilen ankommen.
                    std::thread::sleep(Duration::from_millis(100));
                    return Err(Error::ModuleExited {
                        module: plan.module.clone(),
                        status: status.to_string(),
                        log: process.log.text(),
                    });
                }
                if Instant::now() >= deadline {
                    process.stop();
                    return Err(Error::ModuleNotReady {
                        module: plan.module.clone(),
                        seconds: timeout.as_secs(),
                        log: process.log.text(),
                    });
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                // stdout zu, ohne ready-Zeile: auf das Ende warten.
                let status = process.wait_for_exit(Duration::from_secs(2));
                let log = process.log.text();
                process.stop();
                return Err(Error::ModuleExited {
                    module: plan.module.clone(),
                    status: status.unwrap_or_else(|| "?".into()),
                    log,
                });
            }
        }
    }
}

impl ModuleProcess {
    /// Modul-ID.
    pub fn module(&self) -> &str {
        &self.module
    }

    /// Die Adresse aus der `ready`-Zeile.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Adressen im Heimnetz aus der `ready`-Zeile (nur Freigabe; sonst leer).
    pub fn addresses(&self) -> &[String] {
        &self.addresses
    }

    /// Adresse mit mDNS-Namen aus der `ready`-Zeile (nur Freigabe, nur wenn angemeldet).
    pub fn name_url(&self) -> Option<&str> {
        self.name_url.as_deref()
    }

    /// Letzte Zeilen der Fehlerausgabe.
    pub fn log(&self) -> String {
        self.log.text()
    }

    /// Läuft das Modul noch?
    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn wait_for_exit(&mut self, max: Duration) -> Option<String> {
        let start = Instant::now();
        loop {
            match self.child.try_wait() {
                Ok(Some(s)) => return Some(s.to_string()),
                Ok(None) if start.elapsed() < max => std::thread::sleep(Duration::from_millis(20)),
                _ => return None,
            }
        }
    }

    /// Beendet das Modul: stdin schließen, kurz warten, sonst hart beenden.
    pub fn stop(&mut self) {
        drop(self.stdin.take());
        if self.wait_for_exit(STOP_GRACE).is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

impl Drop for ModuleProcess {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            self.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(accepts: &[&str]) -> InstalledModule {
        InstalledModule {
            id: "funkloch-wiki".into(),
            version: "0.1.0".into(),
            name: Default::default(),
            platform: "linux-x86_64".into(),
            executable: "funkloch-wiki".into(),
            accepts_packs: accepts.iter().map(|s| s.to_string()).collect(),
            needs_packs: true,
            data_dir: false,
            installed_at: 0,
        }
    }

    fn pack(id: &str, module: &str, files: &[&str]) -> InstalledPack {
        InstalledPack {
            id: id.into(),
            version: "2026-11".into(),
            module: module.into(),
            name: Default::default(),
            files: files.iter().map(|s| s.to_string()).collect(),
            language: None,
            license: "CC BY-SA 4.0".into(),
            source: None,
            attribution: None,
            installed_at: 0,
        }
    }

    #[test]
    fn builds_command_line() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path()).unwrap();
        let m = module(&["zim"]);
        let wiki = pack(
            "wikipedia-de-mini",
            "funkloch-wiki",
            &["a.zim", "liesmich.txt"],
        );
        let karte = pack("karte", "funkloch-karte", &["d.pmtiles"]);
        let matching = matching_packs(&m, [&wiki, &karte]);
        assert_eq!(matching.len(), 1);
        let plan = plan(&data, &m, &matching, "de", Bind::Localhost).unwrap();
        assert!(plan
            .program
            .ends_with(executable_file_name("funkloch-wiki")));
        let args: Vec<String> = plan
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(&args[..4], ["--bind", "127.0.0.1", "--port", "0"]);
        assert_eq!(args.iter().filter(|a| *a == "--pack").count(), 1);
        assert!(args[5].ends_with("a.zim"));
        assert_eq!(&args[6..], ["--lang", "de"]);
        let with = plan.with_base_path("/wiki");
        let n = with.args.len();
        assert_eq!(with.args[n - 2], "--base-path");
        assert_eq!(with.args[n - 1], "/wiki");
    }

    #[test]
    fn helpers_from_manifest_or_builtin() {
        let manifest = |id: &str, extra: &str| {
            ModuleManifest::parse(&format!(
                "id = \"{id}\"\nversion = \"1\"\nexecutable = \"x\"\n{extra}"
            ))
            .unwrap()
        };
        // Eingebaute Vorgabe für die KI, auch ohne das Feld.
        let h = helpers(&manifest("funkloch-ki", ""));
        assert_eq!(h.len(), 1);
        assert_eq!(
            (h[0].module.as_str(), h[0].arg.as_str()),
            ("funkloch-wiki", "--wiki-url")
        );
        // Das Feld gewinnt.
        let h = helpers(&manifest(
            "funkloch-ki",
            "uses = [{ module = \"funkloch-karte\", arg = \"--karte-url\" }]\n",
        ));
        assert_eq!(h[0].module, "funkloch-karte");
        // Der Übersetzer nutzt Funkloch Sprache.
        let h = helpers(&manifest("funkloch-uebersetzer", ""));
        assert_eq!(
            (h[0].module.as_str(), h[0].arg.as_str()),
            ("funkloch-sprache", "--sprache-url")
        );
        // Andere Module ohne Feld: keine Helfer.
        assert!(helpers(&manifest("funkloch-wiki", "")).is_empty());
        // Option samt Adresse anhängen.
        let plan = LaunchPlan {
            module: "funkloch-ki".into(),
            program: "x".into(),
            args: vec!["--lang".into(), "de".into()],
            working_dir: ".".into(),
            env: EnvVars::default(),
        }
        .with_helper("--wiki-url", "http://127.0.0.1:5/");
        assert_eq!(plan.args[2], "--wiki-url");
        assert_eq!(plan.args[3], "http://127.0.0.1:5/");
    }

    #[test]
    fn helper_started_alongside_only_with_packs() {
        let sprache = InstalledModule {
            id: "funkloch-sprache".into(),
            accepts_packs: Vec::new(),
            needs_packs: false,
            ..module(&[])
        };
        let stimme = pack("stimme-de-kerstin", "funkloch-sprache", &["de.onnx"]);
        let fremd = pack("wikipedia", "funkloch-wiki", &["w.zim"]);
        assert!(!start_alongside(&sprache, []));
        assert!(!start_alongside(&sprache, [&fremd]));
        assert!(start_alongside(&sprache, [&fremd, &stimme]));
        // Das Wiki nie (startet nur auf Knopfdruck).
        let wiki = module(&["zim"]);
        assert!(!start_alongside(&wiki, [&fremd]));
    }

    #[test]
    fn env_values_stay_out_of_debug() {
        let mut env = EnvVars::default();
        env.set("GEHEIM", "hunter2");
        env.set("GEHEIM", "hunter3");
        assert_eq!(env.iter().count(), 1);
        let shown = format!("{env:?}");
        assert!(shown.contains("GEHEIM") && !shown.contains("hunter"));
    }

    #[test]
    fn module_without_packs_and_with_data_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path()).unwrap();
        let mut m = module(&[]);
        m.id = "funkloch-notizen".into();
        let other = pack("x", "funkloch-wiki", &["a.zim"]);
        // Braucht Pakete (Standard) und hat keins → nicht startbar.
        assert!(!can_start(&m, [&other]));
        m.needs_packs = false;
        assert!(can_start(&m, [&other]));
        assert!(can_start(&module(&["zim"]), [&other]));
        // Ohne data_dir kein --daten.
        let p = plan(&data, &m, &[], "de", Bind::Localhost).unwrap();
        assert!(!p.args.iter().any(|a| a == "--daten"));
        // Mit data_dir: Ordner außerhalb von modules/, wird angelegt.
        m.data_dir = true;
        let p = plan(&data, &m, &[], "de", Bind::Localhost).unwrap();
        let n = p.args.len();
        assert_eq!(p.args[n - 2], "--daten");
        let dir = std::path::PathBuf::from(&p.args[n - 1]);
        assert_eq!(dir, tmp.path().join("moduldaten").join("funkloch-notizen"));
        assert!(dir.is_dir());
        assert!(!dir.starts_with(data.modules_dir()));
        // Alte state.json ohne die Felder: braucht Pakete, kein Datenordner.
        let old: InstalledModule =
            serde_json::from_str(r#"{"id":"a","version":"1","platform":"p","executable":"a"}"#)
                .unwrap();
        assert!(old.needs_packs && !old.data_dir);
    }

    #[test]
    fn pack_matching_by_extension_or_module() {
        let p = pack("x", "anderes", &["A.ZIM"]);
        assert_eq!(pack_files(&module(&["zim"]), &p), ["A.ZIM"]);
        assert!(pack_files(&module(&[]), &p).is_empty());
        let own = pack("y", "funkloch-wiki", &["daten.bin"]);
        assert_eq!(pack_files(&module(&[]), &own), ["daten.bin"]);
    }

    #[test]
    fn ready_line_parsing() {
        assert_eq!(
            parse_ready(r#"{"event":"ready","url":"http://127.0.0.1:53412/"}"#).as_deref(),
            Some("http://127.0.0.1:53412/")
        );
        assert!(parse_ready(r#"{"event":"ready","url":"http://[::1]:8/"}"#).is_some());
        assert!(parse_ready(r#"{"event":"ready","url":"https://evil.example/"}"#).is_none());
        assert!(parse_ready(r#"{"event":"ready","url":"http://10.0.0.1:80/"}"#).is_none());
        assert!(parse_ready(r#"{"event":"ready","url":"file:///etc/passwd"}"#).is_none());
        assert!(parse_ready(r#"{"event":"started"}"#).is_none());
        assert!(parse_ready("Hallo").is_none());
    }

    #[test]
    fn share_ready_line_with_name_url() {
        let line = |n: &str| {
            format!(
                r#"{{"event":"ready","url":"http://192.168.1.2:8080/","urls":["http://192.168.1.2:8080/","http://127.0.0.1:8080/"],"name_url":{n}}}"#
            )
        };
        let r = parse_ready_line(&line(r#""http://funkloch.local:8080/""#)).unwrap();
        assert_eq!(r.name_url.as_deref(), Some("http://funkloch.local:8080/"));
        assert_eq!(r.url, "http://127.0.0.1:8080/");
        assert_eq!(r.addresses, ["http://192.168.1.2:8080/"]);
        // Port 80 darf fehlen; Groß-/Kleinschreibung egal.
        assert!(parse_ready_line(&line(r#""http://funkloch-2.local/""#))
            .unwrap()
            .name_url
            .is_some());
        // Alles andere wird nur zur Anzeige angenommen, wenn es wirklich ein .local-Name ist.
        for bad in [
            r#""https://funkloch.local:8080/""#,
            r#""http://evil.example:8080/""#,
            r#""http://funkloch.local.evil.example/""#,
            r#""http://user@funkloch.local:8080/""#,
            r#""http://funkloch.local:8080/pfad""#,
            r#""http://funkloch.local:8080/?x=1""#,
            r#""http://.local/""#,
            r#""http://192.168.1.2:8080/""#,
            r#""file:///etc/passwd""#,
            r#"42"#,
            r#"null"#,
        ] {
            let r = parse_ready_line(&line(bad)).unwrap();
            assert_eq!(r.name_url, None, "{bad}");
            assert_eq!(r.url, "http://127.0.0.1:8080/", "{bad}");
        }
    }

    #[test]
    fn share_ready_line() {
        let r = parse_ready_line(
            r#"{"event":"ready","url":"http://192.168.178.20:8080/","urls":["http://192.168.178.20:8080/","http://10.0.0.5:8080/","http://user@10.0.0.6:8080/","https://10.0.0.7:8080/","http://evil.example:8080/","http://127.0.0.1:8080/"]}"#,
        )
        .unwrap();
        assert_eq!(r.url, "http://127.0.0.1:8080/");
        assert_eq!(
            r.addresses,
            ["http://192.168.178.20:8080/", "http://10.0.0.5:8080/"]
        );
        // Ohne Adresse auf diesem Rechner: nichts zum Öffnen.
        assert!(
            parse_ready_line(r#"{"event":"ready","url":"http://10.0.0.1:80/","urls":[]}"#)
                .is_none()
        );
        assert_eq!(r.name_url, None, "ältere Freigabe: kein name_url");
        // Normale Module: keine Anzeige-Adressen.
        let r = parse_ready_line(r#"{"event":"ready","url":"http://127.0.0.1:5/"}"#).unwrap();
        assert!(r.addresses.is_empty());
    }
}
