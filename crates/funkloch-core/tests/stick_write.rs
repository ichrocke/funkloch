//! Spiegel schreiben (`stick::write`) gegen einen kleinen Test-Server auf
//! `127.0.0.1` als „Internet“ – und danach ohne Server vom Stick installieren.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use funkloch_core::catalog::{
    load_local_catalog, load_remote_catalog, Catalog, FileRef, LauncherEntry, ModuleEntry,
    PackEntry, CATALOG_FILE, SIGNATURE_FILE,
};
use funkloch_core::install::{Installer, NoProgress, Progress};
use funkloch_core::mirror::{Mirror, INSTALL_DIR, MIRROR_DIR, OVERVIEW_FILE, README_FILE};
use funkloch_core::net::{Net, NetOptions};
use funkloch_core::paths::DataDir;
use funkloch_core::platform::{current_platform, executable_file_name};
use funkloch_core::stick::{self, Kind, Outcome, Selection};
use funkloch_core::{signature, Error, SigningKey};
use sha2::{Digest, Sha256};

// ----------------------------------------------------------------------
// Test-Server (200 und Range/206, Protokoll der Anfragen, abschaltbar)

#[derive(Clone, Default)]
struct Server {
    routes: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    log: Arc<Mutex<Vec<String>>>,
    off: Arc<AtomicBool>,
    base: String,
}

impl Server {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Server {
            base: format!("http://{}", listener.local_addr().unwrap()),
            ..Default::default()
        };
        let s = server.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let s = s.clone();
                std::thread::spawn(move || s.handle(stream));
            }
        });
        server
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    fn set(&self, path: &str, body: Vec<u8>) {
        self.routes.lock().unwrap().insert(path.into(), body);
    }

    fn requests(&self, path: &str) -> usize {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|p| *p == path)
            .count()
    }

    fn total_requests(&self) -> usize {
        self.log.lock().unwrap().len()
    }

    fn handle(&self, stream: TcpStream) {
        if self.off.load(Ordering::SeqCst) {
            return; // Verbindung sofort schließen („kein Internet“).
        }
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut stream = stream;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                return;
            }
            let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
            let mut range = None;
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).unwrap_or(0) == 0 {
                    return;
                }
                let h = h.trim_end();
                if h.is_empty() {
                    break;
                }
                if let Some((k, v)) = h.split_once(':') {
                    if k.eq_ignore_ascii_case("range") {
                        range = v
                            .trim()
                            .strip_prefix("bytes=")
                            .and_then(|r| r.strip_suffix('-'))
                            .and_then(|n| n.parse::<usize>().ok());
                    }
                }
            }
            self.log.lock().unwrap().push(path.clone());
            let Some(body) = self.routes.lock().unwrap().get(&path).cloned() else {
                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                continue;
            };
            let total = body.len();
            let (status, part, extra) = match range {
                Some(s) if s < total => (
                    "206 Partial Content",
                    &body[s..],
                    format!("Content-Range: bytes {s}-{}/{total}\r\n", total - 1),
                ),
                _ => ("200 OK", &body[..], String::new()),
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\n\r\n",
                part.len()
            );
            let _ = stream.write_all(part);
            let _ = stream.flush();
        }
    }
}

// ----------------------------------------------------------------------
// Hilfen

fn net() -> Net {
    Net::new(NetOptions {
        allow_loopback_http: true,
        ..Default::default()
    })
}

fn sha(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

fn tar_gz(files: &[(&str, &[u8], u32)]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let gz = flate2::write::GzEncoder::new(&mut out, flate2::Compression::fast());
        let mut b = tar::Builder::new(gz);
        for (name, data, mode) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(*mode);
            h.set_entry_type(tar::EntryType::Regular);
            h.set_cksum();
            b.append_data(&mut h, name, *data).unwrap();
        }
        b.into_inner().unwrap().finish().unwrap();
    }
    out
}

fn text(s: &str) -> BTreeMap<String, String> {
    BTreeMap::from([("de".into(), s.into())])
}

/// Ein „Release“ auf dem Test-Server: Launcher und Modul für zwei Plattformen,
/// zwei Inhalte; alle Adressen absolut (wie bei GitHub/Kiwix).
struct Release {
    srv: Server,
    key: SigningKey,
    files: HashMap<String, Vec<u8>>,
}

const OTHER: &str = "windows-x86_64";

impl Release {
    fn new() -> Self {
        let srv = Server::start();
        let key = signature::generate_signing_key().unwrap();
        let own = current_platform().unwrap();
        let other = if own == OTHER { "linux-x86_64" } else { OTHER };
        let mut files = HashMap::new();
        let mut put = |path: &str, data: Vec<u8>| -> FileRef {
            srv.set(path, data.clone());
            files.insert(path.to_string(), data.clone());
            FileRef {
                url: srv.url(path),
                sha256: sha(&data),
                size: data.len() as u64,
            }
        };
        let toml = b"id = \"demo\"\nversion = \"1.0.0\"\nexecutable = \"demo\"\naccepts_packs = [\"txt\"]\n";
        let exe = executable_file_name("demo");
        let module_own = tar_gz(&[("module.toml", toml, 0o644), (&exe, b"#!/bin/sh\n", 0o755)]);
        let module_other = tar_gz(&[("module.toml", toml, 0o644), ("demo.exe", b"MZ", 0o755)]);
        let launcher = LauncherEntry {
            version: "0.9.0".into(),
            builds: BTreeMap::from([
                (
                    own.to_string(),
                    put(
                        &format!("/rel/funkloch-{own}.tar.gz"),
                        tar_gz(&[(&executable_file_name("funkloch"), b"neu", 0o755)]),
                    ),
                ),
                (
                    other.to_string(),
                    put(&format!("/rel/funkloch-{other}.zip"), b"zip".to_vec()),
                ),
            ]),
        };
        let module = ModuleEntry {
            id: "demo".into(),
            name: text("Demo"),
            description: Default::default(),
            version: "1.0.0".into(),
            min_launcher: None,
            builds: BTreeMap::from([
                (own.to_string(), put("/rel/demo-own.tar.gz", module_own)),
                (
                    other.to_string(),
                    put("/rel/demo-other.tar.gz", module_other),
                ),
            ]),
        };
        let pack = |id: &str, files: Vec<FileRef>| PackEntry {
            id: id.into(),
            module: "demo".into(),
            name: text(id),
            description: Default::default(),
            version: "2026-11".into(),
            language: Some("de".into()),
            files,
            license: "CC0".into(),
            source: None,
            attribution: None,
            group: Default::default(),
            order: None,
            group_note: Default::default(),
            contains: Vec::new(),
        };
        let big: Vec<u8> = (0..700_000).map(|i| (i % 251) as u8).collect();
        let packs = vec![
            pack(
                "lexikon",
                vec![
                    put("/kiwix/lexikon-a.txt", b"Aal bis Mops".to_vec()),
                    put("/kiwix/lexikon-b.txt", big),
                ],
            ),
            pack("karte", vec![put("/karten/koeln.txt", b"Dom".to_vec())]),
        ];
        let catalog = Catalog {
            schema: 1,
            generated: "2026-11-30T12:00:00Z".into(),
            name: "Funkloch".into(),
            modules: vec![module],
            packs,
            launcher: Some(launcher),
        };
        let raw = serde_json::to_vec_pretty(&catalog).unwrap();
        srv.set(
            "/rel/catalog.json.sig",
            signature::sign(&key, &raw).into_bytes(),
        );
        srv.set("/rel/catalog.json", raw);
        Self { srv, key, files }
    }

    fn load(&self) -> funkloch_core::catalog::VerifiedCatalog {
        load_remote_catalog(
            &net(),
            &self.srv.url("/rel/catalog.json"),
            &[self.key.verifying_key()],
        )
        .unwrap()
    }
}

fn all() -> Selection {
    Selection {
        modules: vec!["demo".into()],
        packs: vec!["lexikon".into(), "karte".into()],
        launcher: true,
    }
}

/// Installiert „lexikon“ ins Datenverzeichnis (wie ein Nutzer vorher).
fn install_lexikon(rel: &Release, data: &DataDir) {
    let vc = rel.load();
    Installer::new(data.clone(), "0.9.0")
        .with_net(net())
        .install_pack(
            &vc.location,
            vc.catalog.pack("lexikon").unwrap(),
            &mut NoProgress,
        )
        .unwrap();
}

struct Steps(Vec<String>);
impl Progress for Steps {
    fn step(&mut self, _i: usize, _n: usize, label: &str) {
        self.0.push(label.to_string());
    }
}

// ----------------------------------------------------------------------

#[test]
fn writes_mirror_reuses_installed_and_installs_offline_from_it() {
    let rel = Release::new();
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::open(tmp.path().join("daten")).unwrap();
    install_lexikon(&rel, &data);
    let before = rel.srv.requests("/kiwix/lexikon-b.txt");
    let state = funkloch_core::state::State::load(&data).unwrap();

    let vc = rel.load();
    let plan = stick::plan(&vc.catalog, &all(), Some((&data, &state))).unwrap();
    // 2 Launcher + 2 Programm-Archive + 3 Inhaltsdateien.
    assert_eq!(plan.items.len(), 7);
    assert_eq!(
        plan.items.iter().filter(|i| i.installed.is_some()).count(),
        2
    );
    let target = tmp.path().join("STICK");
    // Fremde Dateien im Ziel bleiben unberührt.
    std::fs::create_dir_all(target.join(MIRROR_DIR)).unwrap();
    std::fs::write(target.join("urlaub.jpg"), b"privat").unwrap();
    std::fs::write(target.join(MIRROR_DIR).join("notiz.txt"), b"auch").unwrap();

    let check = stick::check_target(&plan, &target);
    assert_eq!(check.needed, plan.total_size());
    assert!(check.too_large.is_empty());

    let mut steps = Steps(Vec::new());
    let report = stick::write(&net(), &vc, &plan, &target, &mut steps).unwrap();
    assert!(report.complete(), "{:?}", report.outcomes);
    assert_eq!(steps.0.len(), 7);
    // Installierte Dateien wurden kopiert, nicht neu geladen.
    assert_eq!(rel.srv.requests("/kiwix/lexikon-b.txt"), before);
    for (item, outcome) in plan.items.iter().zip(&report.outcomes) {
        match item.kind {
            Kind::Pack if item.installed.is_some() => {
                assert!(matches!(outcome, Outcome::Copied), "{outcome:?}")
            }
            _ => assert!(matches!(outcome, Outcome::Downloaded), "{outcome:?}"),
        }
    }

    // Aufbau: unveränderter Katalog + Signatur, dateien/<sha>, Launcher mit Originalnamen.
    assert_eq!(std::fs::read(target.join(CATALOG_FILE)).unwrap(), vc.raw);
    assert_eq!(
        std::fs::read_to_string(target.join(SIGNATURE_FILE)).unwrap(),
        vc.raw_signature
    );
    for (path, data) in &rel.files {
        let name = path.rsplit('/').next().unwrap();
        let in_mirror = target.join(MIRROR_DIR).join(sha(data));
        let in_install = target.join(INSTALL_DIR).join(name);
        let found = if name.starts_with("funkloch-") {
            in_install
        } else {
            in_mirror
        };
        assert_eq!(&std::fs::read(&found).unwrap(), data, "{path}");
    }
    let readme = std::fs::read_to_string(target.join(INSTALL_DIR).join(README_FILE)).unwrap();
    assert!(readme.contains("funkloch-windows-x86_64.zip") || readme.contains(".tar.gz"));
    assert!(readme.contains("Quellen"));
    assert!(target.join(MIRROR_DIR).join(OVERVIEW_FILE).is_file());
    assert_eq!(std::fs::read(target.join("urlaub.jpg")).unwrap(), b"privat");
    assert!(target.join(MIRROR_DIR).join("notiz.txt").is_file());
    let leftovers: Vec<_> = walk(&target)
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "part" || e == "tmp"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");

    // Noch einmal: alles schon da, nichts wird geladen.
    let n = rel.srv.total_requests();
    let report = stick::write(&net(), &vc, &plan, &target, &mut NoProgress).unwrap();
    assert!(report
        .outcomes
        .iter()
        .all(|o| matches!(o, Outcome::AlreadyThere)));
    assert_eq!(rel.srv.total_requests(), n);
    assert_eq!(stick::check_target(&plan, &target).needed, 0);

    // Server aus („kein Internet“) – frisches Datenverzeichnis installiert nur vom Stick.
    rel.srv.off.store(true, Ordering::SeqCst);
    let n = rel.srv.total_requests();
    let fresh = DataDir::open(tmp.path().join("anderer-rechner")).unwrap();
    let from_stick = load_local_catalog(&target, &[rel.key.verifying_key()]).unwrap();
    let index = Mirror::for_location(&from_stick.location).unwrap().scan();
    assert!(index.has_all(from_stick.catalog.pack("karte").unwrap().files.iter()));
    let inst = Installer::new(fresh.clone(), "0.9.0").with_net(net());
    inst.install_module(
        &from_stick.location,
        from_stick.catalog.module("demo").unwrap(),
        &mut NoProgress,
    )
    .unwrap();
    inst.install_pack(
        &from_stick.location,
        from_stick.catalog.pack("lexikon").unwrap(),
        &mut NoProgress,
    )
    .unwrap();
    assert!(fresh
        .module_dir("demo", "1.0.0")
        .unwrap()
        .join(executable_file_name("demo"))
        .is_file());
    assert_eq!(
        std::fs::read(
            fresh
                .pack_dir("lexikon", "2026-11")
                .unwrap()
                .join("lexikon-a.txt")
        )
        .unwrap(),
        b"Aal bis Mops"
    );
    assert_eq!(rel.srv.total_requests(), n, "kein Netzzugriff");

    // Verfälschte Datei auf dem Stick → Installation abgelehnt.
    let karte = from_stick.catalog.pack("karte").unwrap();
    std::fs::write(target.join(MIRROR_DIR).join(&karte.files[0].sha256), b"Xom").unwrap();
    let err = inst
        .install_pack(&from_stick.location, karte, &mut NoProgress)
        .unwrap_err();
    assert!(matches!(err, Error::HashMismatch { .. }), "{err:?}");
}

#[test]
fn cancel_and_resume() {
    let rel = Release::new();
    let tmp = tempfile::tempdir().unwrap();
    let vc = rel.load();
    let plan = stick::plan(&vc.catalog, &all(), None).unwrap();
    let target = tmp.path().join("stick");

    /// Bricht beim dritten Schritt ab.
    struct CancelAt(usize, bool);
    impl Progress for CancelAt {
        fn step(&mut self, i: usize, _n: usize, _l: &str) {
            self.1 = i >= self.0;
        }
        fn is_cancelled(&self) -> bool {
            self.1
        }
    }
    let err = stick::write(&net(), &vc, &plan, &target, &mut CancelAt(2, false)).unwrap_err();
    assert!(matches!(err, Error::Cancelled));
    // Katalog und Anleitung liegen schon da; die ersten zwei Dateien sind fertig.
    assert!(target.join(CATALOG_FILE).is_file());
    assert!(target.join(INSTALL_DIR).join(README_FILE).is_file());
    let first = &plan.items[0];
    let first_url = first.file.url.trim_start_matches(&rel.srv.base).to_string();
    assert_eq!(rel.srv.requests(&first_url), 1);

    let report = stick::write(&net(), &vc, &plan, &target, &mut NoProgress).unwrap();
    assert!(report.complete());
    assert!(matches!(report.outcomes[0], Outcome::AlreadyThere));
    assert!(matches!(report.outcomes[1], Outcome::AlreadyThere));
    assert_eq!(rel.srv.requests(&first_url), 1, "nicht erneut geladen");
}

#[test]
fn offline_writes_what_it_can_and_reports_the_rest() {
    let rel = Release::new();
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::open(tmp.path().join("daten")).unwrap();
    install_lexikon(&rel, &data);
    let state = funkloch_core::state::State::load(&data).unwrap();
    let vc = rel.load();
    // Installierte Kopie nachträglich verändert (gleiche Größe) → wird erkannt.
    let ip = &state.packs["lexikon"];
    let a = data
        .pack_dir("lexikon", &ip.version)
        .unwrap()
        .join("lexikon-a.txt");
    std::fs::write(&a, b"Aal bis MOPS").unwrap();

    let plan = stick::plan(&vc.catalog, &all(), Some((&data, &state))).unwrap();
    rel.srv.off.store(true, Ordering::SeqCst);
    let target = tmp.path().join("stick");
    let report = stick::write(&net(), &vc, &plan, &target, &mut NoProgress).unwrap();
    assert!(!report.complete());
    for (item, outcome) in plan.items.iter().zip(&report.outcomes) {
        let reused_ok = item.name == "lexikon-b.txt";
        assert_eq!(outcome.ok(), reused_ok, "{} {outcome:?}", item.name);
        if !reused_ok {
            let Outcome::Failed(e) = outcome else {
                unreachable!()
            };
            assert!(e.is_offline(), "{e:?}");
        }
    }
    // Die gute Datei ist da, die veränderte nicht.
    let b = plan
        .items
        .iter()
        .find(|i| i.name == "lexikon-b.txt")
        .unwrap();
    assert!(target.join(&b.dest).is_file());
    let a = plan
        .items
        .iter()
        .find(|i| i.name == "lexikon-a.txt")
        .unwrap();
    assert!(!target.join(&a.dest).exists());

    // Wieder online: Der Rest kommt dazu, die veränderte Datei aus dem Netz.
    rel.srv.off.store(false, Ordering::SeqCst);
    let report = stick::write(&net(), &vc, &plan, &target, &mut NoProgress).unwrap();
    assert!(report.complete(), "{:?}", report.outcomes);
    let ai = plan
        .items
        .iter()
        .position(|i| i.name == "lexikon-a.txt")
        .unwrap();
    assert!(matches!(report.outcomes[ai], Outcome::Downloaded));
    assert_eq!(
        std::fs::read(target.join(&a.dest)).unwrap(),
        b"Aal bis Mops"
    );
}

#[test]
fn copying_from_one_stick_to_another_needs_no_network() {
    let rel = Release::new();
    let tmp = tempfile::tempdir().unwrap();
    let vc = rel.load();
    let plan = stick::plan(&vc.catalog, &all(), None).unwrap();
    let first = tmp.path().join("stick1");
    stick::write(&net(), &vc, &plan, &first, &mut NoProgress).unwrap();
    rel.srv.off.store(true, Ordering::SeqCst);

    let from = load_local_catalog(&first, &[rel.key.verifying_key()]).unwrap();
    let plan = stick::plan(&from.catalog, &all(), None).unwrap();
    let second = tmp.path().join("stick2");
    let report = stick::write(&net(), &from, &plan, &second, &mut NoProgress).unwrap();
    assert!(report.complete(), "{:?}", report.outcomes);
    assert!(report
        .outcomes
        .iter()
        .all(|o| matches!(o, Outcome::FromMirror)));
    assert_eq!(std::fs::read(second.join(CATALOG_FILE)).unwrap(), vc.raw);
}

#[test]
fn unknown_ids_and_foreign_catalog() {
    let rel = Release::new();
    let vc = rel.load();
    let sel = Selection {
        packs: vec!["gibtsnicht".into()],
        ..Default::default()
    };
    assert!(matches!(
        stick::plan(&vc.catalog, &sel, None),
        Err(Error::NotInCatalog { .. })
    ));
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join(CATALOG_FILE), b"keine json").unwrap();
    let plan = stick::plan(&vc.catalog, &all(), None).unwrap();
    let err = stick::write(&net(), &vc, &plan, tmp.path(), &mut NoProgress).unwrap_err();
    assert!(matches!(err, Error::StickTargetForeign { .. }), "{err:?}");
    assert_eq!(
        std::fs::read(tmp.path().join(CATALOG_FILE)).unwrap(),
        b"keine json"
    );
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}
