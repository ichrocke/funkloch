//! Abnahmetest gegen das ECHTE veröffentlichte Release (nur für Maintainer).
//!
//! Tut ausschließlich über die öffentlichen Kernfunktionen das, was der Launcher
//! tut: Katalog laden und prüfen, Module und je ein kleines Paket installieren,
//! Module starten (inkl. `--base-path`, `--daten`, `--wiki-url`, offene stdin-Pipe),
//! prüfen, die Freigabe als Reverse-Proxy davorschalten und alles sauber beenden.
//!
//! Aufruf (muss ein RELEASE-Build sein – der Entwicklungsschlüssel ist dort nicht
//! vertraut, der offizielle Katalog wird allein mit dem eingebauten Release-Schlüssel
//! geprüft):
//!
//! ```text
//! cargo run --release -p funkloch-core --example abnahme -- \
//!     [--katalog <url>] [--daten <ordner>] [--limit-minuten <n>] [--mit-ki-modell]
//! ```
//!
//! Ohne `--daten` wird ein frischer Ordner unter dem Temp-Verzeichnis angelegt.
//! Ein vorhandener, nicht leerer Ordner wird abgelehnt (jeder Lauf beginnt frisch).
//! Exit-Code 0 = alles ok, 1 = mindestens ein Fehler, 2 = falsche Aufrufart.

use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use funkloch_core::catalog::{load_remote_catalog, DEFAULT_CATALOG_URL};
use funkloch_core::install::{Installer, Progress};
use funkloch_core::launch::{self, Bind, LaunchPlan, ModuleProcess};
use funkloch_core::paths::{dir_size, DataDir};
use funkloch_core::share::{self, Service};
use funkloch_core::state::{InstalledModule, ShareSettings, State};
use funkloch_core::{trusted_keys, Error};

/// Modul-IDs in der Reihenfolge der Installation und des Starts (Wiki vor KI,
/// Freigabe zuletzt).
const MODULE: &[&str] = &[
    "funkloch-wiki",
    "funkloch-karte",
    "funkloch-notizen",
    "funkloch-brett",
    "funkloch-vorsorge",
    "funkloch-uebersetzer",
    "funkloch-sprache",
    "funkloch-ki",
    "funkloch-freigabe",
];
/// Module, die der veröffentlichte Katalog (noch) nicht anbieten muss: Fehlen sie
/// dort, werden Installation, Paket und Start als „noch nicht im Katalog“
/// übersprungen statt zu scheitern (ältere Kataloge kennen sie noch nicht).
const NOCH_NICHT_IM_KATALOG_ERLAUBT: &[&str] = &[
    "funkloch-brett",
    "funkloch-vorsorge",
    "funkloch-uebersetzer",
    "funkloch-sprache",
];
/// Je Modul das kleine Paket (KI: zu groß, nur mit `--mit-ki-modell`;
/// Übersetzer: das Grundpaket Deutsch ⇄ Englisch, 48 MB; Sprache: Whisper base,
/// 60 MB, und die Stimme Kerstin, ~63 MB).
const PAKETE: &[(&str, &str)] = &[
    ("funkloch-wiki", "wikipedia-de-probe"),
    ("funkloch-karte", "karte-bielefeld"),
    ("funkloch-karte", "karte-welt"),
    ("funkloch-uebersetzer", "uebersetzer-de"),
    ("funkloch-sprache", "sprache-erkennung-klein"),
    ("funkloch-sprache", "stimme-de-kerstin"),
];
const SPRACHE: &str = "de";
const ZUGANGSCODE: &str = "abnahme-test-code";

/// Insgesamt heruntergeladene Bytes (Größe laut Katalog erfolgreich geprüfter Dateien).
static HERUNTERGELADEN: AtomicU64 = AtomicU64::new(0);

// ---------------------------------------------------------------- Ergebnis

struct Schritt {
    name: String,
    fehler: Option<String>,
    info: String,
    dauer: Duration,
}

#[derive(Default)]
struct Bericht {
    schritte: Vec<Schritt>,
}

impl Bericht {
    /// Führt einen Schritt aus, druckt das Ergebnis sofort und merkt es für die Zusammenfassung.
    fn schritt<T>(
        &mut self,
        name: &str,
        f: impl FnOnce() -> Result<(T, String), String>,
    ) -> Option<T> {
        println!("\n== {name}");
        let t0 = Instant::now();
        let r = f();
        let dauer = t0.elapsed();
        match r {
            Ok((wert, info)) => {
                println!("   ok ({:.1} s) {info}", dauer.as_secs_f64());
                self.schritte.push(Schritt {
                    name: name.into(),
                    fehler: None,
                    info,
                    dauer,
                });
                Some(wert)
            }
            Err(e) => {
                println!("   FEHLER ({:.1} s): {e}", dauer.as_secs_f64());
                self.schritte.push(Schritt {
                    name: name.into(),
                    fehler: Some(e),
                    info: String::new(),
                    dauer,
                });
                None
            }
        }
    }

    /// Überspringt einen Schritt, dessen Voraussetzung fehlt (zählt als Fehler).
    fn uebersprungen(&mut self, name: &str, grund: &str) {
        println!("\n== {name}\n   FEHLER: übersprungen, {grund}");
        self.schritte.push(Schritt {
            name: name.into(),
            fehler: Some(format!("übersprungen, {grund}")),
            info: String::new(),
            dauer: Duration::ZERO,
        });
    }

    fn zusammenfassung(&self) -> usize {
        println!("\n==================== Zusammenfassung ====================");
        let mut fehler = 0;
        for s in &self.schritte {
            match &s.fehler {
                None => println!(
                    "ok      {:<46} {:>7.1} s  {}",
                    s.name,
                    s.dauer.as_secs_f64(),
                    s.info
                ),
                Some(e) => {
                    fehler += 1;
                    println!(
                        "FEHLER  {:<46} {:>7.1} s  {e}",
                        s.name,
                        s.dauer.as_secs_f64()
                    );
                }
            }
        }
        println!(
            "\nHeruntergeladen: {:.1} MB. Ergebnis: {} von {} Schritten ok, {} Fehler.",
            HERUNTERGELADEN.load(Ordering::Relaxed) as f64 / 1e6,
            self.schritte.len() - fehler,
            self.schritte.len(),
            fehler
        );
        fehler
    }
}

fn fe(e: Error) -> String {
    format!("{e} [{}]", e.key())
}

// ---------------------------------------------------------------- Fortschritt

/// Fortschrittszeile auf stderr (höchstens alle 0,5 s).
struct Zeile {
    label: String,
    start: Instant,
    zuletzt: Instant,
    ausgegeben: bool,
}

impl Zeile {
    fn neu(label: &str) -> Self {
        Self {
            label: label.into(),
            start: Instant::now(),
            zuletzt: Instant::now() - Duration::from_secs(1),
            ausgegeben: false,
        }
    }
    fn ende(&mut self) {
        if self.ausgegeben {
            eprintln!();
        }
    }
}

impl Progress for Zeile {
    fn update(&mut self, done: u64, total: u64) {
        if self.zuletzt.elapsed() < Duration::from_millis(500) && done < total {
            return;
        }
        self.zuletzt = Instant::now();
        self.ausgegeben = true;
        let s = self.start.elapsed().as_secs_f64().max(0.001);
        let pct = (done * 100).checked_div(total).unwrap_or(100);
        eprint!(
            "\r   {:<28} {:>3} %  {:>7.1} / {:.1} MB  {:>6.1} MB/s ",
            self.label,
            pct,
            done as f64 / 1e6,
            total as f64 / 1e6,
            done as f64 / 1e6 / s
        );
        let _ = std::io::stderr().flush();
    }
}

// ---------------------------------------------------------------- HTTP

struct Antwort {
    status: u16,
    kopf: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Antwort {
    fn header(&self, name: &str) -> Option<&str> {
        self.kopf
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
    fn json(&self) -> Result<serde_json::Value, String> {
        serde_json::from_slice(&self.body)
            .map_err(|e| format!("keine gültige JSON-Antwort ({e}): {}", kurz(&self.text())))
    }
}

fn kurz(s: &str) -> String {
    let s: String = s.chars().take(160).collect();
    s.replace('\n', " ")
}

struct Http(ureq::Agent);

impl Http {
    fn neu() -> Self {
        let cfg = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .timeout_global(Some(Duration::from_secs(60)))
            .user_agent("funkloch-abnahme")
            .build();
        Self(cfg.new_agent())
    }

    /// Wie `neu`, aber mit eigenem Gesamtzeitlimit (Spracherkennung startet erst
    /// den whisper-server).
    fn mit_limit(sekunden: u64) -> Self {
        let cfg = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .timeout_global(Some(Duration::from_secs(sekunden)))
            .user_agent("funkloch-abnahme")
            .build();
        Self(cfg.new_agent())
    }

    fn lesen(
        r: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
        url: &str,
    ) -> Result<Antwort, String> {
        let r = r.map_err(|e| format!("{url}: {e}"))?;
        let status = r.status().as_u16();
        let kopf = r
            .headers()
            .iter()
            .filter_map(|(k, v)| Some((k.to_string(), v.to_str().ok()?.to_string())))
            .collect();
        let body = r
            .into_body()
            .with_config()
            .limit(64 * 1024 * 1024)
            .read_to_vec()
            .map_err(|e| format!("{url}: Antwort lesen: {e}"))?;
        Ok(Antwort { status, kopf, body })
    }

    fn get(&self, url: &str, kopf: &[(&str, &str)]) -> Result<Antwort, String> {
        let mut req = self.0.get(url);
        for (k, v) in kopf {
            req = req.header(*k, *v);
        }
        Self::lesen(req.call(), url)
    }

    fn post_form(&self, url: &str, origin: &str, body: &str) -> Result<Antwort, String> {
        let req = self
            .0
            .post(url)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .header("Origin", origin);
        Self::lesen(req.send(body), url)
    }
}

fn erwarte(a: &Antwort, status: u16, was: &str) -> Result<(), String> {
    if a.status == status {
        Ok(())
    } else {
        Err(format!(
            "{was}: Status {} statt {status}: {}",
            a.status,
            kurz(&a.text())
        ))
    }
}

/// Wie ein Browser: Pfad (mit oder ohne Präfix) gegen die Adresse des Moduls auflösen.
fn voll(basis: &str, pfad: &str) -> String {
    format!("{}{}", basis.trim_end_matches('/'), pfad)
}

// ---------------------------------------------------------------- Prozesse

fn prozessliste() -> Vec<(u32, String)> {
    let Ok(out) = Command::new("ps").args(["-axo", "pid=,command="]).output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let (pid, cmd) = l.split_once(' ')?;
            Some((pid.parse().ok()?, cmd.trim().to_string()))
        })
        .collect()
}

struct Laeuft {
    id: String,
    version: String,
    proc: ModuleProcess,
}

// ---------------------------------------------------------------- Hauptprogramm

fn main() -> ExitCode {
    let mut katalog = DEFAULT_CATALOG_URL.to_string();
    let mut daten: Option<PathBuf> = None;
    let mut limit_min: u64 = 40;
    let mut args = std::env::args().skip(1);
    let mut mit_ki_modell = false;
    while let Some(a) = args.next() {
        if a == "--mit-ki-modell" {
            mit_ki_modell = true;
            continue;
        }
        match (a.as_str(), args.next()) {
            ("--katalog", Some(v)) => katalog = v,
            ("--daten", Some(v)) => daten = Some(PathBuf::from(v)),
            ("--limit-minuten", Some(v)) if v.parse::<u64>().is_ok() => {
                limit_min = v.parse().unwrap_or(40)
            }
            _ => {
                eprintln!(
                    "Aufruf: abnahme [--katalog <url>] [--daten <ordner>] [--limit-minuten <n>] [--mit-ki-modell]"
                );
                return ExitCode::from(2);
            }
        }
    }
    // Gesamtzeitlimit: Beim Beenden schließen sich die stdin-Pipes, die Module enden dann selbst.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(limit_min * 60));
        eprintln!("\nABBRUCH: Gesamtzeitlimit von {limit_min} Minuten überschritten.");
        std::process::exit(3);
    });
    let daten = daten.unwrap_or_else(|| {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        std::env::temp_dir().join(format!("funkloch-abnahme-{t}"))
    });
    if std::fs::read_dir(&daten).is_ok_and(|mut r| r.next().is_some()) {
        eprintln!(
            "Datenordner {} ist nicht leer; jeder Lauf braucht einen frischen.",
            daten.display()
        );
        return ExitCode::from(2);
    }
    let gesamt = Instant::now();
    let mut b = Bericht::default();
    println!(
        "Funkloch-Abnahme\nKatalog: {katalog}\nDaten:   {}",
        daten.display()
    );
    let llama_vorher: BTreeSet<u32> = prozessliste()
        .into_iter()
        .filter(|(_, c)| c.contains("llama-server") || c.contains("whisper-server"))
        .map(|(p, _)| p)
        .collect();

    // 1. Build-Art -------------------------------------------------------
    b.schritt("Release-Build (Entwicklungsschlüssel nicht vertraut)", || {
        if cfg!(debug_assertions) {
            return Err("Debug-Build: der Entwicklungsschlüssel wäre vertraut. Mit `--release` starten.".into());
        }
        let n = trusted_keys::BUILTIN_PUBLIC_KEYS.len();
        if n != 1 || trusted_keys::BUILTIN_PUBLIC_KEYS[0] != trusted_keys::RELEASE_PUBLIC_KEY {
            return Err(format!("{n} eingebaute Schlüssel statt genau dem Release-Schlüssel"));
        }
        Ok(((), "nur der Release-Schlüssel ist eingebaut".into()))
    });

    // 2. Katalog -----------------------------------------------------------
    let net = funkloch_core::net::Net::default();
    let vc = b.schritt("Katalog laden und Signatur prüfen", || {
        let vc = load_remote_catalog(&net, &katalog, &trusted_keys::builtin_keys()).map_err(fe)?;
        let c = &vc.catalog;
        let mut v: Vec<String> = c
            .modules
            .iter()
            .map(|m| format!("{} {}", m.id, m.version))
            .collect();
        v.sort();
        let info = format!(
            "„{}“, erzeugt {}, Launcher {}, Module: {}; {} Pakete",
            c.name,
            c.generated,
            c.launcher.as_ref().map_or("-", |l| l.version.as_str()),
            v.join(", "),
            c.packs.len()
        );
        Ok((vc, info))
    });
    let Some(vc) = vc else {
        b.zusammenfassung();
        return ExitCode::from(1);
    };
    let launcher_version = vc
        .catalog
        .launcher
        .as_ref()
        .map_or_else(|| "0.2.0".to_string(), |l| l.version.clone());

    let Some(data) = b.schritt("Datenverzeichnis anlegen", || {
        let d = DataDir::open(&daten).map_err(fe)?;
        Ok((d, daten.display().to_string()))
    }) else {
        b.zusammenfassung();
        return ExitCode::from(1);
    };
    let installer = Installer::new(data.clone(), launcher_version).with_net(net.clone());

    // 3. Module installieren ----------------------------------------------
    let mut installiert: Vec<String> = Vec::new();
    for id in MODULE {
        let name = format!("Modul installieren: {id}");
        if vc.catalog.module(id).is_none() && NOCH_NICHT_IM_KATALOG_ERLAUBT.contains(id) {
            b.schritt(&name, || {
                Ok(((), "noch nicht im Katalog (übersprungen)".to_string()))
            });
            continue;
        }
        let ok = b.schritt(&name, || {
            let entry = vc.catalog.module(id).ok_or("nicht im Katalog")?;
            let (plattform, file) = funkloch_core::platform::select_build(&entry.builds)
                .ok_or_else(|| {
                    format!(
                        "kein Build für {}",
                        funkloch_core::platform::current_platform_label()
                    )
                })?;
            let mut z = Zeile::neu(&file.file_name().unwrap_or_default());
            let r = installer.install_module(&vc.location, entry, &mut z);
            z.ende();
            let m = r.map_err(fe)?;
            HERUNTERGELADEN.fetch_add(file.size, Ordering::Relaxed);
            let dir = installer.module_path(&m).map_err(fe)?;
            let exe = dir.join(funkloch_core::platform::executable_file_name(&m.executable));
            if !exe.is_file() || !dir.join("module.toml").is_file() {
                return Err(format!(
                    "Programm oder module.toml fehlt in {}",
                    dir.display()
                ));
            }
            Ok((
                (),
                format!(
                    "Version {} ({plattform}, {:.1} MB), needs_packs={}, data_dir={}",
                    m.version,
                    file.size as f64 / 1e6,
                    m.needs_packs,
                    m.data_dir
                ),
            ))
        });
        if ok.is_some() {
            installiert.push((*id).to_string());
        }
    }

    // 4. Pakete installieren ----------------------------------------------
    for (modul, paket) in PAKETE {
        let name = format!("Paket installieren: {paket}");
        if vc.catalog.module(modul).is_none() && NOCH_NICHT_IM_KATALOG_ERLAUBT.contains(modul) {
            b.schritt(&name, || {
                Ok(((), format!("{modul} noch nicht im Katalog (übersprungen)")))
            });
            continue;
        }
        if !installiert.iter().any(|i| i == modul) {
            b.uebersprungen(&name, &format!("{modul} nicht installiert"));
            continue;
        }
        b.schritt(&name, || {
            let entry = vc.catalog.pack(paket).ok_or("nicht im Katalog")?;
            if entry.module != *modul {
                return Err(format!(
                    "gehört laut Katalog zu {}, nicht zu {modul}",
                    entry.module
                ));
            }
            let mut z = Zeile::neu(paket);
            let r = installer.install_pack(&vc.location, entry, &mut z);
            z.ende();
            let p = r.map_err(fe)?;
            HERUNTERGELADEN.fetch_add(entry.total_size(), Ordering::Relaxed);
            let dir = installer.pack_path(&p).map_err(fe)?;
            for f in &p.files {
                if !dir.join(f).is_file() {
                    return Err(format!("Datei {f} fehlt in {}", dir.display()));
                }
            }
            Ok((
                (),
                format!(
                    "Version {}, {:.1} MB, Lizenz {}",
                    p.version,
                    entry.total_size() as f64 / 1e6,
                    p.license
                ),
            ))
        });
    }

    // 4b. KI-Sprachmodell: nur melden; installieren nur mit --mit-ki-modell ------
    let ki_modell = vc
        .catalog
        .packs
        .iter()
        .filter(|p| p.module == "funkloch-ki")
        .min_by_key(|p| p.total_size());
    b.schritt("KI-Sprachmodell im Katalog", || match ki_modell {
        None => Ok((
            (),
            "KI: installiert, ohne Sprachmodell nicht startbar – im Katalog fehlt ein Modell"
                .into(),
        )),
        Some(p) => Ok((
            (),
            format!(
                "Modell vorhanden: {} ({:.0} MB, kleinstes von {}); {}",
                p.id,
                p.total_size() as f64 / 1e6,
                installer_ki_anzahl(&vc),
                if mit_ki_modell {
                    "wird installiert"
                } else {
                    "nicht geladen (zu groß; mit --mit-ki-modell installieren)"
                }
            ),
        )),
    });
    if let (Some(p), true) = (ki_modell, mit_ki_modell) {
        if installiert.iter().any(|i| i == "funkloch-ki") {
            b.schritt(&format!("Paket installieren: {} (KI-Modell)", p.id), || {
                let mut z = Zeile::neu(&p.id);
                let r = installer.install_pack(&vc.location, p, &mut z);
                z.ende();
                let ip = r.map_err(fe)?;
                HERUNTERGELADEN.fetch_add(p.total_size(), Ordering::Relaxed);
                Ok((
                    (),
                    format!(
                        "Version {}, {:.0} MB",
                        ip.version,
                        p.total_size() as f64 / 1e6
                    ),
                ))
            });
        }
    }

    // 5. Starten und prüfen -------------------------------------------------
    let http = Http::neu();
    let mut laeuft: Vec<Laeuft> = Vec::new();
    let state = State::load(&data).unwrap_or_default();
    for id in MODULE.iter().filter(|i| **i != share::SHARE_MODULE) {
        let start_name = format!("Start: {id}");
        if NOCH_NICHT_IM_KATALOG_ERLAUBT.contains(id) && vc.catalog.module(id).is_none() {
            b.schritt(&start_name, || {
                Ok(((), "noch nicht im Katalog (übersprungen)".to_string()))
            });
            continue;
        }
        let Some(m) = state.modules.get(*id).cloned() else {
            b.uebersprungen(&start_name, "nicht installiert");
            continue;
        };
        let gesperrt = !launch::can_start(&m, state.packs.values());
        let mut proc = if gesperrt && *id == "funkloch-ki" && ki_modell.is_none() {
            // Erwartet: Ohne Sprachmodell im Katalog ist die KI gewollt nicht startbar.
            b.schritt(
                "Start: funkloch-ki gesperrt (kein Sprachmodell im Katalog, erwartet)",
                || {
                    Ok((
                        None,
                        "KI: installiert, ohne Sprachmodell nicht startbar – im Katalog fehlt ein Modell".to_string(),
                    ))
                },
            )
            .flatten()
        } else if gesperrt && *id == "funkloch-ki" && !mit_ki_modell {
            b.schritt(
                "Start: funkloch-ki gesperrt (Modell nicht installiert, erwartet)",
                || {
                    Ok((
                        None,
                        "Modell im Katalog vorhanden, ohne --mit-ki-modell nicht geladen"
                            .to_string(),
                    ))
                },
            )
            .flatten()
        } else {
            b.schritt(&start_name, || starten(&data, &state, &m, &laeuft, false))
        };
        if proc.is_none() && gesperrt {
            // Der Launcher würde das Modul nicht starten (needs_packs, kein Paket). Damit
            // das Modul selbst trotzdem geprüft wird, startet die Abnahme es zusätzlich
            // ohne diese Sperre (nur Diagnose).
            proc = b.schritt(
                &format!("Start: {id} (Diagnose, ohne Paket-Sperre des Launchers)"),
                || starten(&data, &state, &m, &laeuft, true),
            );
        }
        let Some((proc, args)) = proc else { continue };
        let url = proc.url().to_string();
        laeuft.push(Laeuft {
            id: m.id.clone(),
            version: m.version.clone(),
            proc,
        });
        println!("   Argumente: {args}");

        let entry_version = vc
            .catalog
            .module(id)
            .map(|e| e.version.clone())
            .unwrap_or_default();
        b.schritt(&format!("Health: {id}"), || {
            let a = http.get(&voll(&url, "/health"), &[])?;
            erwarte(&a, 200, "/health")?;
            let j = a.json()?;
            let v = j["version"].as_str().unwrap_or("?");
            if j["status"] != "ok" {
                return Err(format!("status != ok: {j}"));
            }
            if v != entry_version {
                return Err(format!(
                    "/health meldet Version {v}, Katalog sagt {entry_version}"
                ));
            }
            Ok(((), format!("Version {v} = Katalog")))
        });
        b.schritt(&format!("Probe: {id}"), || {
            probe(id, &http, &url, &data, &state)
        });
    }

    // 6. Freigabe -----------------------------------------------------------
    let fid = share::SHARE_MODULE;
    if let Some(fm) = state.modules.get(fid).cloned() {
        let ergebnis = b.schritt(
            &format!("Start: {fid} (mit laufenden Modulen als Diensten)"),
            || {
                let mut kandidaten = Vec::new();
                for l in &laeuft {
                    if let Some(m) = state.modules.get(&l.id) {
                        if let Some(spec) = share::installed_share_spec(&data, m) {
                            kandidaten.push(Service {
                                spec,
                                url: l.proc.url().to_string(),
                            });
                        }
                    }
                }
                let (dienste, zurueck) = share::select(kandidaten, true, true);
                if !zurueck.is_empty() {
                    return Err(format!("zurückgehalten: {zurueck:?}"));
                }
                let port = share::free_port().ok_or("kein freier Port")?;
                let einst = ShareSettings {
                    port,
                    code: Some(ZUGANGSCODE.into()),
                    ..ShareSettings::default()
                };
                let plan = share::plan(&data, &fm, &einst, &dienste, SPRACHE).map_err(fe)?;
                let args: Vec<String> = plan
                    .args
                    .iter()
                    .map(|a| a.to_string_lossy().into_owned())
                    .collect();
                let p = launch::start(&plan, launch::READY_TIMEOUT).map_err(fe)?;
                Ok((
                    (p, dienste.len()),
                    format!("{} Dienste, Argumente: {}", dienste.len(), args.join(" ")),
                ))
            },
        );
        if let Some((p, n)) = ergebnis {
            let url = p.url().to_string();
            let ver = fm.version.clone();
            laeuft.push(Laeuft {
                id: fid.into(),
                version: ver.clone(),
                proc: p,
            });
            let entry_version = vc
                .catalog
                .module(fid)
                .map(|e| e.version.clone())
                .unwrap_or_default();
            b.schritt(&format!("Health: {fid}"), || {
                let a = http.get(&voll(&url, "/health"), &[])?;
                erwarte(&a, 200, "/health")?;
                let v = a.json()?["version"].as_str().unwrap_or("?").to_string();
                if v != entry_version {
                    return Err(format!("/health meldet {v}, Katalog sagt {entry_version}"));
                }
                Ok(((), format!("Version {v} = Katalog")))
            });
            b.schritt(
                "Probe: Freigabe über Loopback (/, /wiki/, /karte/, /notizen/, /brett/, /vorsorge/, /uebersetzer/, /sprache/)",
                || {
                    let mut ok = Vec::new();
                    let mut pfade = vec!["/", "/wiki/", "/karte/", "/notizen/"];
                    // Brett, Vorsorge und Übersetzer nur, wenn sie liefen (Katalog bietet sie an).
                    for (id, pfad) in [
                        ("funkloch-brett", "/brett/"),
                        ("funkloch-vorsorge", "/vorsorge/"),
                        ("funkloch-uebersetzer", "/uebersetzer/"),
                        ("funkloch-sprache", "/sprache/"),
                    ] {
                        if laeuft.iter().any(|l| l.id == id) {
                            pfade.push(pfad);
                        }
                    }
                    for pfad in pfade {
                        let a = http.get(&voll(&url, pfad), &[])?;
                        erwarte(&a, 200, pfad)?;
                        ok.push(format!("{pfad} {}", a.status));
                    }
                    // Dienste unter dem Präfix: Suche durch den Proxy, Links tragen das Präfix.
                    let a = http.get(&voll(&url, "/wiki/api/search?q=Berlin"), &[])?;
                    erwarte(&a, 200, "/wiki/api/search")?;
                    let treffer = a.json()?;
                    let erster = treffer[0]["url"]
                        .as_str()
                        .ok_or("kein Treffer über den Proxy")?;
                    if !erster.starts_with("/wiki/") {
                        return Err(format!(
                            "Treffer-URL über den Proxy trägt kein Präfix: {erster}"
                        ));
                    }
                    let art = http.get(&voll(&url, erster), &[])?;
                    erwarte(&art, 200, erster)?;
                    ok.push(format!("{erster} 200"));
                    Ok(((), format!("{n} Dienste; {}", ok.join(", "))))
                },
            );
        }
    } else {
        b.uebersprungen(&format!("Start: {fid}"), "nicht installiert");
    }

    // 7. Beenden -------------------------------------------------------------
    b.schritt("Alle Module sauber beenden (stdin schließen)", || {
        let mut zeiten = Vec::new();
        let mut hart = Vec::new();
        while let Some(mut l) = laeuft.pop() {
            let t = Instant::now();
            l.proc.stop();
            let d = t.elapsed();
            if d >= launch::STOP_GRACE {
                hart.push(format!("{} ({:.1} s)", l.id, d.as_secs_f64()));
            }
            if l.proc.is_running() {
                return Err(format!("{} läuft nach stop() noch", l.id));
            }
            zeiten.push(format!("{} {} {:.2} s", l.id, l.version, d.as_secs_f64()));
        }
        if !hart.is_empty() {
            return Err(format!(
                "nicht innerhalb der Gnadenfrist ({} s) beendet, wurde hart beendet: {}",
                launch::STOP_GRACE.as_secs(),
                hart.join(", ")
            ));
        }
        Ok(((), zeiten.join("; ")))
    });
    std::thread::sleep(Duration::from_millis(500));
    b.schritt(
        "Keine Prozesse übrig (insbesondere kein llama-server, kein whisper-server)",
        || {
            let wurzel = daten.to_string_lossy().into_owned();
            let uebrig: Vec<String> = prozessliste()
                .into_iter()
                .filter(|(p, c)| {
                    (c.contains(&wurzel) && !c.contains("abnahme"))
                        || ((c.contains("llama-server") || c.contains("whisper-server"))
                            && !llama_vorher.contains(p))
                })
                .map(|(p, c)| format!("{p}: {}", kurz(&c)))
                .collect();
            if uebrig.is_empty() {
                Ok((
                    (),
                    "keine Modul-, llama-server- oder whisper-server-Prozesse".into(),
                ))
            } else {
                Err(uebrig.join(" | "))
            }
        },
    );

    // 8. Abschluss -------------------------------------------------------------
    b.schritt("Datenverzeichnis nach dem Lauf", || {
        let notizen = data.module_data_dir("funkloch-notizen").map_err(fe)?;
        let anz = std::fs::read_dir(&notizen)
            .map(|r| {
                r.flatten()
                    .filter(|e| e.path().extension().is_some_and(|x| x == "md"))
                    .count()
            })
            .map_err(|e| format!("{}: {e}", notizen.display()))?;
        let downloads = dir_size(&data.downloads_dir());
        Ok((
            (),
            format!(
                "{:.1} MB gesamt, davon downloads/ {} Byte, {anz} Notiz(en) in {}",
                dir_size(&daten) as f64 / 1e6,
                downloads,
                notizen
                    .strip_prefix(&daten)
                    .unwrap_or(Path::new("?"))
                    .display()
            ),
        ))
    });
    println!("\nGesamtdauer: {:.0} s", gesamt.elapsed().as_secs_f64());
    if b.zusammenfassung() == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

/// Plan wie im Launcher (`module_plan`): Pakete, `--daten`, `--base-path`, Helfer.
fn starten(
    data: &DataDir,
    state: &State,
    m: &InstalledModule,
    laeuft: &[Laeuft],
    erzwingen: bool,
) -> Result<((ModuleProcess, String), String), String> {
    let packs = launch::matching_packs(m, state.packs.values());
    if !erzwingen && !launch::can_start(m, state.packs.values()) {
        return Err("braucht ein Paket (needs_packs), keines installiert".into());
    }
    let mut plan: LaunchPlan =
        launch::plan(data, m, &packs, SPRACHE, Bind::Localhost).map_err(fe)?;
    if let Some(spec) = share::installed_share_spec(data, m) {
        plan = plan.with_base_path(&share::base_path(&spec));
    }
    for h in launch::installed_helpers(data, m) {
        if let Some(l) = laeuft.iter().find(|l| l.id == h.module) {
            plan = plan.with_helper(&h.arg, l.proc.url());
        }
    }
    let args: Vec<String> = plan
        .args
        .iter()
        .map(|a| {
            let s = a.to_string_lossy();
            s.strip_prefix(&*data.root().to_string_lossy())
                .map_or_else(|| s.to_string(), |r| format!("<daten>{r}"))
        })
        .collect();
    let args = args.join(" ");
    let p = launch::start(&plan, launch::READY_TIMEOUT).map_err(fe)?;
    let info = format!("ready {} ({} Pakete)", p.url(), packs.len());
    Ok(((p, args), info))
}

/// Zugriffstoken aus dem ersten Formular einer Seite.
fn token_aus(html: &str) -> Option<String> {
    let marke = "name=\"token\" value=\"";
    html.split_once(marke)
        .and_then(|(_, r)| r.split_once('"'))
        .map(|(t, _)| t.to_string())
}

fn json_liste(a: &Antwort) -> Result<Vec<serde_json::Value>, String> {
    match a.json()? {
        serde_json::Value::Array(v) => Ok(v),
        andere => Err(format!("Liste erwartet: {}", kurz(&andere.to_string()))),
    }
}

/// Inhaltliche Probe je Modul.
fn probe(
    id: &str,
    http: &Http,
    url: &str,
    data: &DataDir,
    state: &State,
) -> Result<((), String), String> {
    match id {
        "funkloch-wiki" => {
            let a = http.get(&voll(url, "/api/search?q=Berlin"), &[])?;
            erwarte(&a, 200, "/api/search?q=Berlin")?;
            let treffer = json_liste(&a)?;
            let erster = treffer
                .first()
                .ok_or("Suche nach „Berlin“ liefert keinen Treffer")?;
            let pfad = erster["url"].as_str().ok_or("Treffer ohne url")?;
            if !pfad.starts_with("/wiki/") {
                return Err(format!(
                    "Treffer-URL ohne Präfix /wiki/ trotz --base-path: {pfad}"
                ));
            }
            let art = http.get(&voll(url, pfad), &[])?;
            erwarte(&art, 200, pfad)?;
            // Auch ohne Präfix muss der Artikel gehen (Adresse ohne Präfix wird geöffnet).
            let ohne = pfad.trim_start_matches("/wiki");
            let art2 = http.get(&voll(url, ohne), &[])?;
            erwarte(&art2, 200, ohne)?;
            Ok((
                (),
                format!(
                    "{} Treffer, erster „{}“, Artikel {} Byte, auch ohne Präfix 200",
                    treffer.len(),
                    erster["title"].as_str().unwrap_or("?"),
                    art.body.len()
                ),
            ))
        }
        "funkloch-karte" => {
            let mut ort = None;
            let t0 = Instant::now();
            let mut gewartet = 0.0;
            while t0.elapsed() < Duration::from_secs(120) {
                let a = http.get(&voll(url, "/api/search?q=Bielefeld"), &[])?;
                match a.status {
                    200 => {
                        ort = Some(json_liste(&a)?);
                        break;
                    }
                    503 => std::thread::sleep(Duration::from_secs(2)),
                    s => return Err(format!("/api/search: Status {s}: {}", kurz(&a.text()))),
                }
            }
            if ort.is_some() {
                gewartet = t0.elapsed().as_secs_f64();
            }
            let ort = ort.ok_or("Ortsverzeichnis nach 120 s nicht bereit (503)")?;
            let erster = ort
                .first()
                .ok_or("Suche nach „Bielefeld“ liefert keinen Treffer")?;
            let karten = http.get(&voll(url, "/api/karten"), &[])?;
            erwarte(&karten, 200, "/api/karten")?;
            let karten = karten.json()?;
            let liste = karten["karten"]
                .as_array()
                .ok_or("/api/karten ohne Liste")?;
            if liste.len() < 2 {
                return Err(format!("{} Karte(n) gemeldet, erwartet 2", liste.len()));
            }
            let mut teile = Vec::new();
            for k in liste {
                let kid = k["id"].as_str().ok_or("Karte ohne id")?;
                let pfad = format!("/karten/{kid}.pmtiles");
                let a = http.get(&voll(url, &pfad), &[("Range", "bytes=0-16383")])?;
                erwarte(&a, 206, &pfad)?;
                if !a.body.starts_with(b"PMTiles") {
                    return Err(format!("{pfad}: Anfang ist kein PMTiles-Kopf"));
                }
                if a.body.len() != 16384 {
                    return Err(format!("{pfad}: {} Byte statt 16384", a.body.len()));
                }
                teile.push(format!(
                    "{kid} 206 ({})",
                    a.header("content-range").unwrap_or("?")
                ));
            }
            Ok((
                (),
                format!(
                    "Ortsverzeichnis nach {gewartet:.0} s, {} Treffer, erster „{}“; Range: {}",
                    ort.len(),
                    erster["title"].as_str().unwrap_or("?"),
                    teile.join(", ")
                ),
            ))
        }
        "funkloch-notizen" => {
            let a = http.get(&voll(url, "/"), &[])?;
            erwarte(&a, 200, "/")?;
            let f = http.get(&voll(url, "/neu"), &[])?;
            erwarte(&f, 200, "/neu")?;
            let html = f.text();
            let marke = "name=\"token\" value=\"";
            let token = html
                .split_once(marke)
                .and_then(|(_, r)| r.split_once('"'))
                .map(|(t, _)| t.to_string())
                .ok_or("kein Token im Formular /neu")?;
            let titel = format!(
                "Abnahme-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs())
            );
            let body = format!("titel={titel}&text=Hallo+aus+der+Abnahme&token={token}");
            let p = http.post_form(&voll(url, "/neu"), url.trim_end_matches('/'), &body)?;
            if !(300..400).contains(&p.status) {
                return Err(format!(
                    "Anlegen: Status {} statt Weiterleitung: {}",
                    p.status,
                    kurz(&p.text())
                ));
            }
            let ziel = p
                .header("location")
                .ok_or("Weiterleitung ohne Location")?
                .to_string();
            let n = http.get(&voll(url, &ziel), &[])?;
            erwarte(&n, 200, &ziel)?;
            if !n.text().contains(&titel) {
                return Err(format!("Notiz {ziel} zeigt den Titel nicht"));
            }
            let ordner = data.module_data_dir("funkloch-notizen").map_err(fe)?;
            let datei = ordner.join(format!("{titel}.md"));
            let inhalt =
                std::fs::read_to_string(&datei).map_err(|e| format!("{}: {e}", datei.display()))?;
            Ok(((), format!("Startseite 200, Notiz „{titel}“ angelegt (Location {ziel}), Datei {} Byte in moduldaten/funkloch-notizen", inhalt.len())))
        }
        "funkloch-brett" => {
            let a = http.get(&voll(url, "/"), &[])?;
            erwarte(&a, 200, "/")?;
            let token = token_aus(&a.text()).ok_or("kein Token auf der Startseite")?;
            let text = format!(
                "Abnahme-Aushang-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs())
            );
            let body = format!("von=Abnahme&text={text}&token={token}");
            let p = http.post_form(&voll(url, "/aushang"), url.trim_end_matches('/'), &body)?;
            if !(300..400).contains(&p.status) {
                return Err(format!(
                    "Aushang anlegen: Status {} statt Weiterleitung: {}",
                    p.status,
                    kurz(&p.text())
                ));
            }
            let s = http.get(&voll(url, "/"), &[])?;
            erwarte(&s, 200, "/ nach dem Aushang")?;
            if !s.text().contains(&text) {
                return Err("der neue Aushang steht nicht auf der Startseite".into());
            }
            let ablage = http.get(&voll(url, "/ablage"), &[])?;
            erwarte(&ablage, 200, "/ablage")?;
            Ok((
                (),
                format!(
                    "Startseite 200, Aushang „{text}“ angelegt und wiedergefunden, /ablage 200"
                ),
            ))
        }
        "funkloch-vorsorge" => {
            let a = http.get(&voll(url, "/"), &[])?;
            erwarte(&a, 200, "/")?;
            let l = http.get(&voll(url, "/checklisten"), &[])?;
            erwarte(&l, 200, "/checklisten")?;
            let token = token_aus(&l.text()).ok_or("kein Token auf /checklisten")?;
            let titel = format!(
                "Abnahme-Liste-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs())
            );
            let body = format!("vorlage=auto&titel={titel}&token={token}");
            let p = http.post_form(
                &voll(url, "/checklisten/neu"),
                url.trim_end_matches('/'),
                &body,
            )?;
            if !(300..400).contains(&p.status) {
                return Err(format!(
                    "Checkliste anlegen: Status {} statt Weiterleitung: {}",
                    p.status,
                    kurz(&p.text())
                ));
            }
            let ziel = p
                .header("location")
                .ok_or("Weiterleitung ohne Location")?
                .to_string();
            let n = http.get(&voll(url, &ziel), &[])?;
            erwarte(&n, 200, &ziel)?;
            if !n.text().contains(&titel) {
                return Err(format!("Liste {ziel} zeigt den Titel nicht"));
            }
            Ok((
                (),
                format!("Startseite 200, Checkliste „{titel}“ aus der Vorlage „auto“ angelegt (Location {ziel})"),
            ))
        }
        "funkloch-uebersetzer" => {
            let a = http.get(&voll(url, "/"), &[])?;
            erwarte(&a, 200, "/")?;
            let s = http.get(&voll(url, "/api/sprachen"), &[])?;
            erwarte(&s, 200, "/api/sprachen")?;
            let j = s.json()?;
            let paare = j["paare"].as_array().cloned().unwrap_or_default();
            if !paare.iter().any(|p| p["von"] == "de" && p["nach"] == "en") {
                return Err(format!(
                    "kein Paar de→en (Grundpaket geladen?): {}",
                    kurz(&j.to_string())
                ));
            }
            if let Some(u) = j["unbrauchbar"].as_array().filter(|u| !u.is_empty()) {
                return Err(format!("unbrauchbare Dateien: {}", kurz(&format!("{u:?}"))));
            }
            let satz = "Der Zug fällt heute wegen des Sturms aus.";
            let u = voll(url, "/api/uebersetzen");
            let r = http
                .0
                .post(&u)
                .header("Content-Type", "application/json")
                // Das Modul nimmt POST nur mit diesem Kopf und gleicher Herkunft an.
                .header("X-Funkloch-Uebersetzer", "1")
                .header("Origin", url.trim_end_matches('/'))
                .send(serde_json::json!({"von": "de", "nach": "en", "text": satz}).to_string());
            let t = Http::lesen(r, &u)?;
            erwarte(&t, 200, "/api/uebersetzen")?;
            let t = t.json()?;
            let text = t["text"].as_str().unwrap_or_default();
            if !text.to_lowercase().contains("storm") {
                return Err(format!(
                    "Übersetzung ohne „storm“: {}",
                    kurz(&t.to_string())
                ));
            }
            Ok((
                (),
                format!(
                    "Startseite 200, {} Paare, de→en „{satz}“ → „{text}“ ({} ms)",
                    paare.len(),
                    t["ms"]
                ),
            ))
        }
        "funkloch-sprache" => {
            let a = http.get(&voll(url, "/"), &[])?;
            erwarte(&a, 200, "/")?;
            let h = http.get(&voll(url, "/health"), &[])?;
            erwarte(&h, 200, "/health")?;
            let h = h.json()?;
            let (modelle, stimmen) = (
                h["modelle"].as_u64().unwrap_or(0),
                h["stimmen"].as_u64().unwrap_or(0),
            );
            if modelle < 1 || stimmen < 1 {
                return Err(format!(
                    "/health: {modelle} Modell(e), {stimmen} Stimme(n) (Pakete geladen?): {}",
                    kurz(&h.to_string())
                ));
            }
            let f = http.get(&voll(url, "/api/faehigkeiten"), &[])?;
            erwarte(&f, 200, "/api/faehigkeiten")?;
            let f = f.json()?;
            for (pfad, wert) in [
                ("spracheingabe.bereit", &f["spracheingabe"]["bereit"]),
                ("vorlesen.eingebaut", &f["vorlesen"]["eingebaut"]),
                ("vorlesen.espeak", &f["vorlesen"]["espeak"]),
            ] {
                if wert != &serde_json::Value::Bool(true) {
                    return Err(format!("{pfad} ist nicht true: {}", kurz(&f.to_string())));
                }
            }
            if let Some(u) = f["unbrauchbar"].as_array().filter(|u| !u.is_empty()) {
                return Err(format!("unbrauchbare Dateien: {}", kurz(&format!("{u:?}"))));
            }
            // Vorlesen: Das Modul nimmt POST nur mit diesem Kopf (ohne Origin erlaubt).
            let lang = Http::mit_limit(180);
            let u = voll(url, "/api/tts");
            let r = lang
                .0
                .post(&u)
                .header("Content-Type", "application/json")
                .header("X-Funkloch-Sprache", "1")
                .send(
                    serde_json::json!({
                        "text": "Guten Morgen. Das Wasser im Keller ist sauber.",
                        "sprache": "de"
                    })
                    .to_string(),
                );
            let w = Http::lesen(r, &u)?;
            erwarte(&w, 200, "/api/tts")?;
            let typ = w.header("content-type").unwrap_or("");
            if !typ.starts_with("audio/wav") {
                return Err(format!("/api/tts: Inhaltstyp „{typ}“ statt audio/wav"));
            }
            if w.body.len() <= 10_000 {
                return Err(format!("/api/tts: nur {} Byte Audio", w.body.len()));
            }
            // Spracheingabe: dieselbe Aufnahme wieder erkennen (NDJSON).
            let t0 = Instant::now();
            let u = voll(url, "/api/stt?sprache=de&modell=klein");
            let r = lang
                .0
                .post(&u)
                .header("Content-Type", "audio/wav")
                .header("X-Funkloch-Sprache", "1")
                .send(&w.body[..]);
            let e = Http::lesen(r, &u)?;
            erwarte(&e, 200, "/api/stt")?;
            let mut ergebnis = None;
            let mut status = 0;
            for zeile in e.text().lines().filter(|z| !z.trim().is_empty()) {
                let j: serde_json::Value = serde_json::from_str(zeile)
                    .map_err(|x| format!("/api/stt: Zeile kein JSON ({x}): {}", kurz(zeile)))?;
                match j["art"].as_str() {
                    Some("status") => status += 1,
                    Some("ergebnis") => ergebnis = j["text"].as_str().map(str::to_string),
                    _ => return Err(format!("/api/stt: {}", kurz(zeile))),
                }
            }
            let text = ergebnis
                .ok_or_else(|| format!("/api/stt ohne Ergebnis-Zeile: {}", kurz(&e.text())))?;
            let klein = text.to_lowercase();
            // Die Stimme klingt von Lauf zu Lauf leicht anders, und das kleine Modell verhört
            // sich gelegentlich bei einem Wort („Sasser“). Geprüft wird deshalb nur, dass
            // überhaupt etwas Passendes erkannt wurde.
            if !klein.contains("morgen") && !klein.contains("wasser") && !klein.contains("keller")
            {
                return Err(format!(
                    "Erkennung ohne „morgen“, „wasser“ oder „keller“: „{text}“"
                ));
            }
            Ok((
                (),
                format!(
                    "Startseite 200, {modelle} Modell(e), {stimmen} Stimme(n), Vorlesen {} Byte WAV, Erkennung „{}“ ({} Statuszeilen, {:.1} s)",
                    w.body.len(),
                    text.trim(),
                    status,
                    t0.elapsed().as_secs_f64()
                ),
            ))
        }
        "funkloch-ki" => {
            let a = http.get(&voll(url, "/"), &[])?;
            erwarte(&a, 200, "/")?;
            let s = http.get(&voll(url, "/api/status"), &[])?;
            erwarte(&s, 200, "/api/status")?;
            let j = s.json()?;
            let art = j["zustand"]["art"].as_str().unwrap_or("?");
            let wiki = j["wiki"].as_bool().unwrap_or(false);
            if art != "aus" {
                return Err(format!(
                    "Zustand „{art}“ statt „aus“: {}",
                    kurz(&j.to_string())
                ));
            }
            if !wiki {
                return Err(
                    "Status meldet wiki=false, obwohl das Wiki lief und --wiki-url übergeben wurde"
                        .into(),
                );
            }
            let modelle = j["modelle"].as_array().map_or(0, Vec::len);
            if state.packs.values().any(|p| p.module == "funkloch-ki") {
                let antwort = ki_frage(http, url, &j)?;
                return Ok((
                    (),
                    format!("Startseite 200, wiki=true, Frage beantwortet: „{antwort}“"),
                ));
            }
            Ok(((), format!("Startseite 200, Zustand aus, wiki=true, {modelle} Modell(e) lokal, kein llama-server gestartet")))
        }
        _ => Ok(((), "keine inhaltliche Probe vorgesehen".into())),
    }
}

fn installer_ki_anzahl(vc: &funkloch_core::catalog::VerifiedCatalog) -> usize {
    vc.catalog
        .packs
        .iter()
        .filter(|p| p.module == "funkloch-ki")
        .count()
}

/// Modell laden (auch bei knappem RAM, `trotzdem`), auf „bereit“ warten, kurze Frage stellen.
fn ki_frage(http: &Http, url: &str, status: &serde_json::Value) -> Result<String, String> {
    let modell = status["modelle"][0]["id"]
        .as_str()
        .ok_or("kein Modell im Status")?;
    let post = |pfad: &str, body: String| -> Result<Antwort, String> {
        let u = voll(url, pfad);
        let r = http
            .0
            .post(&u)
            .header("Content-Type", "application/json")
            // Das KI-Modul nimmt schreibende Anfragen nur mit diesem Kopf an.
            .header("X-Funkloch-KI", "1")
            .header("Origin", url.trim_end_matches('/'))
            .send(body);
        Http::lesen(r, &u)
    };
    let l = post(
        "/api/laden",
        serde_json::json!({"modell": modell, "trotzdem": true}).to_string(),
    )?;
    if l.status != 202 {
        return Err(format!(
            "/api/laden: Status {}: {}",
            l.status,
            kurz(&l.text())
        ));
    }
    let t0 = Instant::now();
    loop {
        let s = http.get(&voll(url, "/api/status"), &[])?.json()?;
        match s["zustand"]["art"].as_str() {
            Some("bereit") => break,
            Some("fehler") => {
                return Err(format!(
                    "Modell laden fehlgeschlagen: {}",
                    kurz(&s["zustand"].to_string())
                ))
            }
            _ => {}
        }
        if t0.elapsed() > Duration::from_secs(300) {
            return Err("Modell nach 300 s nicht bereit".into());
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    let frage = serde_json::json!({
        "modell": modell, "stil": "knapp", "wiki": false,
        "nachrichten": [{"rolle": "du", "text": "Wie heißt die Hauptstadt von Deutschland? Antworte in einem Wort."}]
    });
    let c = post("/api/chat", frage.to_string())?;
    erwarte(&c, 200, "/api/chat")?;
    let mut text = String::new();
    let mut ende = false;
    for zeile in c.text().lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(zeile) else {
            continue;
        };
        match v["art"].as_str() {
            Some("text") => text.push_str(v["t"].as_str().unwrap_or("")),
            Some("ende") => ende = true,
            Some("fehler") => return Err(format!("Chat-Fehler: {}", kurz(&v.to_string()))),
            _ => {}
        }
    }
    if text.trim().is_empty() || !ende {
        return Err(format!(
            "keine vollständige Antwort (Text {:?}, Ende {ende})",
            kurz(&text)
        ));
    }
    Ok(kurz(text.trim()))
}
