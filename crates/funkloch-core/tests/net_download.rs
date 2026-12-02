//! Downloads und Katalog aus dem Netz – gegen einen kleinen Test-Server auf
//! `127.0.0.1` (nur `std`, keine weiteren Abhängigkeiten).
//!
//! Geprüft werden: richtige/falsche Prüfsumme, zu große Datei, Abbruch und
//! Fortsetzen per HTTP-Range, Server ohne Range-Unterstützung, Weiterleitung,
//! Katalog mit Signatur, Offline-Erkennung und die Selbstaktualisierung des
//! Launchers in einem Temp-Ordner.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use funkloch_core::catalog::{
    load_remote_catalog, Catalog, FileRef, LauncherEntry, ModuleEntry, CATALOG_FILE,
};
use funkloch_core::install::{Installer, NoProgress, Progress};
use funkloch_core::net::{part_path, Net, NetOptions};
use funkloch_core::paths::DataDir;
use funkloch_core::platform::{current_platform, executable_file_name};
use funkloch_core::selfupdate::{self, ApplyOptions, Target};
use funkloch_core::{signature, Error, SigningKey};
use sha2::{Digest, Sha256};

// ----------------------------------------------------------------------
// Test-Server

#[derive(Clone, Default)]
struct Route {
    body: Vec<u8>,
    /// Range-Anfragen beantworten (206).
    range: bool,
    /// Weiterleitung (302) zu dieser Adresse.
    redirect: Option<String>,
    /// Nach so vielen Bytes die Verbindung trennen (Content-Length bleibt voll).
    cut_after: Option<usize>,
    /// Keine Content-Length senden (Ende = Verbindung schließen).
    no_length: bool,
}

/// Gesehene Anfragen: (Pfad, Range-Kopfzeile).
type RequestLog = Arc<Mutex<Vec<(String, Option<String>)>>>;

#[derive(Clone, Default)]
struct Server {
    routes: Arc<Mutex<HashMap<String, Route>>>,
    log: RequestLog,
    base: String,
}

impl Server {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = Server {
            base: format!("http://{addr}"),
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

    fn set(&self, path: &str, route: Route) {
        self.routes.lock().unwrap().insert(path.to_string(), route);
    }

    fn ranges(&self, path: &str) -> Vec<Option<String>> {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|(p, _)| p == path)
            .map(|(_, r)| r.clone())
            .collect()
    }

    fn handle(&self, stream: TcpStream) {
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
                        range = Some(v.trim().to_string());
                    }
                }
            }
            self.log.lock().unwrap().push((path.clone(), range.clone()));
            let route = self.routes.lock().unwrap().get(&path).cloned();
            let Some(route) = route else {
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
                return;
            };
            if let Some(to) = route.redirect {
                let _ = write!(
                    stream,
                    "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\n\r\n"
                );
                continue;
            }
            let start = range
                .as_deref()
                .filter(|_| route.range)
                .and_then(|r| r.strip_prefix("bytes="))
                .and_then(|r| r.strip_suffix('-'))
                .and_then(|n| n.parse::<usize>().ok());
            let total = route.body.len();
            let (status, body, extra) = match start {
                Some(s) if s < total => (
                    "206 Partial Content",
                    &route.body[s..],
                    format!("Content-Range: bytes {s}-{}/{total}\r\n", total - 1),
                ),
                Some(_) => (
                    "416 Range Not Satisfiable",
                    &route.body[..0],
                    format!("Content-Range: bytes */{total}\r\n"),
                ),
                None => ("200 OK", &route.body[..], String::new()),
            };
            let length = if route.no_length {
                "Connection: close\r\n".to_string()
            } else {
                format!("Content-Length: {}\r\n", body.len())
            };
            let _ = write!(stream, "HTTP/1.1 {status}\r\n{extra}{length}\r\n");
            let send = route.cut_after.map_or(body.len(), |c| c.min(body.len()));
            let _ = stream.write_all(&body[..send]);
            let _ = stream.flush();
            if route.no_length || route.cut_after.is_some() {
                return;
            }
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

fn file_ref(url: &str, data: &[u8]) -> FileRef {
    FileRef {
        url: url.into(),
        sha256: sha(data),
        size: data.len() as u64,
    }
}

fn payload(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 7 % 251) as u8).collect()
}

fn url(s: &str) -> url::Url {
    url::Url::parse(s).unwrap()
}

/// Bricht nach der ersten Rückmeldung mit Daten ab.
struct CancelSoon(bool);
impl Progress for CancelSoon {
    fn update(&mut self, done: u64, _total: u64) {
        if done > 0 {
            self.0 = true;
        }
    }
    fn is_cancelled(&self) -> bool {
        self.0
    }
}

// ----------------------------------------------------------------------
// Downloads

#[test]
fn download_ok_and_wrong_hash() {
    let srv = Server::start();
    let data = payload(700_000);
    srv.set(
        "/f.bin",
        Route {
            body: data.clone(),
            ..Default::default()
        },
    );
    let tmp = tempfile::tempdir().unwrap();
    let part = tmp.path().join("x.part");
    let expected = file_ref("f.bin", &data);
    net()
        .download(
            &url(&srv.url("/f.bin")),
            &expected,
            "f.bin",
            &part,
            &mut NoProgress,
        )
        .unwrap();
    assert_eq!(std::fs::read(&part).unwrap(), data);

    let part2 = tmp.path().join("y.part");
    let mut wrong = expected.clone();
    wrong.sha256 = "0".repeat(64);
    let err = net()
        .download(
            &url(&srv.url("/f.bin")),
            &wrong,
            "f.bin",
            &part2,
            &mut NoProgress,
        )
        .unwrap_err();
    assert!(matches!(err, Error::HashMismatch { .. }), "{err:?}");
    assert!(!part2.exists(), "falsche Datei wird gelöscht");
}

#[test]
fn file_name_fragment_is_not_sent() {
    let srv = Server::start();
    let data = payload(1000);
    srv.set(
        "/m.zst",
        Route {
            body: data.clone(),
            ..Default::default()
        },
    );
    let tmp = tempfile::tempdir().unwrap();
    let part = tmp.path().join("m.part");
    let u = srv.url("/m.zst#datei=de-en.model.deen.intgemm.alphas.bin.zst");
    let expected = file_ref(&u, &data);
    assert_eq!(
        expected.file_name().unwrap(),
        "de-en.model.deen.intgemm.alphas.bin.zst"
    );
    net()
        .download(&url(&u), &expected, "m", &part, &mut NoProgress)
        .unwrap();
    assert_eq!(std::fs::read(&part).unwrap(), data);
    let paths: Vec<String> = srv
        .log
        .lock()
        .unwrap()
        .iter()
        .map(|(p, _)| p.clone())
        .collect();
    assert_eq!(paths, ["/m.zst"]);
}

#[test]
fn too_large_is_rejected() {
    let srv = Server::start();
    let data = payload(10_000);
    srv.set(
        "/big",
        Route {
            body: data.clone(),
            ..Default::default()
        },
    );
    srv.set(
        "/big-nolen",
        Route {
            body: data.clone(),
            no_length: true,
            ..Default::default()
        },
    );
    let tmp = tempfile::tempdir().unwrap();
    // Katalog sagt: nur 5000 Bytes.
    let expected = file_ref("big", &data[..5000]);
    for path in ["/big", "/big-nolen"] {
        let part = tmp.path().join("p.part");
        let err = net()
            .download(
                &url(&srv.url(path)),
                &expected,
                "big",
                &part,
                &mut NoProgress,
            )
            .unwrap_err();
        assert!(matches!(err, Error::TooLarge { .. }), "{path}: {err:?}");
        assert!(!part.exists());
    }
    // Kleine Dateien (Katalog) haben ebenfalls eine Grenze.
    let err = net().fetch_bytes(&url(&srv.url("/big")), 100).unwrap_err();
    assert!(matches!(err, Error::TooLarge { .. }));
    let err = net()
        .fetch_bytes(&url(&srv.url("/big-nolen")), 100)
        .unwrap_err();
    assert!(matches!(err, Error::TooLarge { .. }));
}

#[test]
fn interrupted_download_resumes_with_range() {
    let srv = Server::start();
    let data = payload(1_000_000);
    srv.set(
        "/r.bin",
        Route {
            body: data.clone(),
            range: true,
            cut_after: Some(300_000),
            ..Default::default()
        },
    );
    let tmp = tempfile::tempdir().unwrap();
    let part = tmp.path().join("r.part");
    let expected = file_ref("r.bin", &data);
    let u = url(&srv.url("/r.bin"));
    let err = net()
        .download(&u, &expected, "r", &part, &mut NoProgress)
        .unwrap_err();
    assert!(err.is_offline(), "{err:?}");
    let have = std::fs::metadata(&part).unwrap().len();
    assert!(
        have > 0 && have < data.len() as u64,
        "Teil bleibt liegen: {have}"
    );

    srv.set(
        "/r.bin",
        Route {
            body: data.clone(),
            range: true,
            ..Default::default()
        },
    );
    net()
        .download(&u, &expected, "r", &part, &mut NoProgress)
        .unwrap();
    assert_eq!(std::fs::read(&part).unwrap(), data);
    let ranges = srv.ranges("/r.bin");
    assert_eq!(ranges.len(), 2);
    assert_eq!(ranges[0], None);
    assert_eq!(ranges[1], Some(format!("bytes={have}-")));
}

#[test]
fn server_without_range_restarts_cleanly() {
    let srv = Server::start();
    let data = payload(200_000);
    srv.set(
        "/n.bin",
        Route {
            body: data.clone(),
            ..Default::default()
        },
    );
    let tmp = tempfile::tempdir().unwrap();
    let part = tmp.path().join("n.part");
    std::fs::write(&part, &data[..50_000]).unwrap();
    let expected = file_ref("n.bin", &data);
    net()
        .download(
            &url(&srv.url("/n.bin")),
            &expected,
            "n",
            &part,
            &mut NoProgress,
        )
        .unwrap();
    assert_eq!(std::fs::read(&part).unwrap(), data);

    // Ein beschädigter Rest wird beim Fortsetzen über die Prüfsumme erkannt,
    // gelöscht – und der nächste Versuch klappt.
    srv.set(
        "/n.bin",
        Route {
            body: data.clone(),
            range: true,
            ..Default::default()
        },
    );
    std::fs::write(&part, b"kaputt").unwrap();
    let u = url(&srv.url("/n.bin"));
    let err = net()
        .download(&u, &expected, "n", &part, &mut NoProgress)
        .unwrap_err();
    assert!(matches!(err, Error::HashMismatch { .. }), "{err:?}");
    assert!(!part.exists());
    net()
        .download(&u, &expected, "n", &part, &mut NoProgress)
        .unwrap();
    assert_eq!(std::fs::read(&part).unwrap(), data);
}

#[test]
fn cancel_keeps_part_for_resume() {
    let srv = Server::start();
    let data = payload(3_000_000);
    srv.set(
        "/c.bin",
        Route {
            body: data.clone(),
            range: true,
            ..Default::default()
        },
    );
    let tmp = tempfile::tempdir().unwrap();
    let part = tmp.path().join("c.part");
    let expected = file_ref("c.bin", &data);
    let u = url(&srv.url("/c.bin"));
    let err = net()
        .download(&u, &expected, "c", &part, &mut CancelSoon(false))
        .unwrap_err();
    assert!(matches!(err, Error::Cancelled));
    assert!(part.exists());
    net()
        .download(&u, &expected, "c", &part, &mut NoProgress)
        .unwrap();
    assert_eq!(std::fs::read(&part).unwrap(), data);
    assert!(
        srv.ranges("/c.bin")[1].is_some(),
        "zweiter Versuch setzt fort"
    );
}

#[test]
fn redirects_are_followed_and_keep_range() {
    let srv = Server::start();
    let data = payload(400_000);
    srv.set(
        "/latest/x.bin",
        Route {
            redirect: Some(srv.url("/v1/x.bin")),
            ..Default::default()
        },
    );
    srv.set(
        "/v1/x.bin",
        Route {
            redirect: Some(srv.url("/cdn/x.bin")),
            ..Default::default()
        },
    );
    srv.set(
        "/cdn/x.bin",
        Route {
            body: data.clone(),
            range: true,
            ..Default::default()
        },
    );
    let tmp = tempfile::tempdir().unwrap();
    let part = tmp.path().join("x.part");
    std::fs::write(&part, &data[..1000]).unwrap();
    let expected = file_ref("x.bin", &data);
    net()
        .download(
            &url(&srv.url("/latest/x.bin")),
            &expected,
            "x",
            &part,
            &mut NoProgress,
        )
        .unwrap();
    assert_eq!(std::fs::read(&part).unwrap(), data);
    assert_eq!(
        srv.ranges("/cdn/x.bin"),
        vec![Some("bytes=1000-".to_string())]
    );
}

#[test]
fn http_is_refused_without_permission_and_offline_is_detected() {
    let srv = Server::start();
    srv.set(
        "/a",
        Route {
            body: b"x".to_vec(),
            ..Default::default()
        },
    );
    let err = Net::default()
        .fetch_bytes(&url(&srv.url("/a")), 10)
        .unwrap_err();
    assert!(matches!(err, Error::UrlInsecure { .. }), "{err:?}");

    // Freien Port suchen und wieder schließen → Verbindung wird abgelehnt.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let err = net()
        .fetch_bytes(&url(&format!("http://127.0.0.1:{port}/catalog.json")), 10)
        .unwrap_err();
    assert!(err.is_offline(), "{err:?}");
}

// ----------------------------------------------------------------------
// Katalog aus dem Netz, Installation und Selbstaktualisierung

fn launcher_archive(content: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let gz = flate2::write::GzEncoder::new(&mut out, flate2::Compression::fast());
        let mut b = tar::Builder::new(gz);
        let mut add = |name: &str, data: &[u8], mode: u32| {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(mode);
            h.set_entry_type(tar::EntryType::Regular);
            h.set_cksum();
            b.append_data(&mut h, name, data).unwrap();
        };
        add(&executable_file_name("funkloch"), content, 0o755);
        add("LICENSE-MIT", b"MIT", 0o644);
        b.into_inner().unwrap().finish().unwrap();
    }
    out
}

fn publish(srv: &Server, dir: &str, key: &SigningKey, catalog: &Catalog) {
    let raw = serde_json::to_vec_pretty(catalog).unwrap();
    srv.set(
        &format!("{dir}/catalog.json.sig"),
        Route {
            body: signature::sign(key, &raw).into_bytes(),
            ..Default::default()
        },
    );
    srv.set(
        &format!("{dir}/{CATALOG_FILE}"),
        Route {
            body: raw,
            ..Default::default()
        },
    );
}

fn catalog(launcher: Option<LauncherEntry>, modules: Vec<ModuleEntry>) -> Catalog {
    Catalog {
        schema: 1,
        generated: "2026-12-01T12:00:00Z".into(),
        name: "Netz-Test".into(),
        modules,
        packs: vec![],
        launcher,
    }
}

#[test]
fn remote_catalog_signature_and_relative_urls() {
    let srv = Server::start();
    let key = signature::generate_signing_key().unwrap();
    let other = signature::generate_signing_key().unwrap();
    publish(&srv, "/rel/v1", &key, &catalog(None, vec![]));
    srv.set(
        "/rel/latest/catalog.json",
        Route {
            redirect: Some(srv.url("/rel/v1/catalog.json")),
            ..Default::default()
        },
    );
    srv.set(
        "/rel/latest/catalog.json.sig",
        Route {
            redirect: Some(srv.url("/rel/v1/catalog.json.sig")),
            ..Default::default()
        },
    );
    let trusted = [key.verifying_key()];
    let vc = load_remote_catalog(&net(), &srv.url("/rel/latest/catalog.json"), &trusted).unwrap();
    assert_eq!(vc.catalog.name, "Netz-Test");
    assert!(vc.catalog.launcher.is_none());
    // Relative Adressen gelten gegenüber der angefragten Katalogadresse.
    match vc.location.resolve("funkloch.tar.gz").unwrap() {
        funkloch_core::catalog::Resolved::Remote(u) => {
            assert_eq!(u.as_str(), srv.url("/rel/latest/funkloch.tar.gz"))
        }
        other => panic!("{other:?}"),
    }
    // Fremder Schlüssel → abgelehnt.
    let err = load_remote_catalog(
        &net(),
        &srv.url("/rel/v1/catalog.json"),
        &[other.verifying_key()],
    )
    .unwrap_err();
    assert!(matches!(err, Error::SignatureInvalid));
    // Fehlende Signatur.
    srv.set(
        "/nosig/catalog.json",
        Route {
            body: b"{}".to_vec(),
            ..Default::default()
        },
    );
    let err = load_remote_catalog(&net(), &srv.url("/nosig/catalog.json"), &trusted).unwrap_err();
    assert!(matches!(err, Error::SignatureMissing { .. }), "{err:?}");
}

#[test]
fn install_module_from_remote_catalog() {
    let srv = Server::start();
    let key = signature::generate_signing_key().unwrap();
    let mut archive = Vec::new();
    {
        let gz = flate2::write::GzEncoder::new(&mut archive, flate2::Compression::fast());
        let mut b = tar::Builder::new(gz);
        for (name, data, mode) in [
            (
                "module.toml".to_string(),
                b"id = \"demo\"\nversion = \"1.0.0\"\nexecutable = \"demo\"\n".to_vec(),
                0o644,
            ),
            (executable_file_name("demo"), b"demo".to_vec(), 0o755),
        ] {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(mode);
            h.set_entry_type(tar::EntryType::Regular);
            h.set_cksum();
            b.append_data(&mut h, &name, &data[..]).unwrap();
        }
        b.into_inner().unwrap().finish().unwrap();
    }
    srv.set(
        "/m/modules/demo.tar.gz",
        Route {
            body: archive.clone(),
            range: true,
            ..Default::default()
        },
    );
    let module = ModuleEntry {
        id: "demo".into(),
        name: BTreeMap::from([("de".into(), "Demo".into())]),
        description: Default::default(),
        version: "1.0.0".into(),
        min_launcher: None,
        builds: BTreeMap::from([(
            current_platform().unwrap().to_string(),
            file_ref("modules/demo.tar.gz", &archive),
        )]),
    };
    publish(&srv, "/m", &key, &catalog(None, vec![module]));
    let vc =
        load_remote_catalog(&net(), &srv.url("/m/catalog.json"), &[key.verifying_key()]).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::open(tmp.path()).unwrap();
    let inst = Installer::new(data.clone(), "0.1.0").with_net(net());
    inst.install_module(&vc.location, &vc.catalog.modules[0], &mut NoProgress)
        .unwrap();
    assert!(data
        .module_dir("demo", "1.0.0")
        .unwrap()
        .join(executable_file_name("demo"))
        .is_file());
}

#[test]
fn self_update_replaces_binary_and_never_downgrades() {
    let srv = Server::start();
    let key = signature::generate_signing_key().unwrap();
    let archive = launcher_archive(b"neues programm");
    let platform = current_platform().unwrap();
    srv.set(
        "/u/funkloch.tar.gz",
        Route {
            body: archive.clone(),
            range: true,
            ..Default::default()
        },
    );
    let entry = |version: &str| LauncherEntry {
        version: version.into(),
        builds: BTreeMap::from([(platform.to_string(), file_ref("funkloch.tar.gz", &archive))]),
    };
    publish(&srv, "/u", &key, &catalog(Some(entry("0.2.0")), vec![]));
    publish(&srv, "/old", &key, &catalog(Some(entry("0.0.9")), vec![]));
    let trusted = [key.verifying_key()];
    let new_vc = load_remote_catalog(&net(), &srv.url("/u/catalog.json"), &trusted).unwrap();
    let old_vc = load_remote_catalog(&net(), &srv.url("/old/catalog.json"), &trusted).unwrap();

    // Ohne launcher-Feld / ältere Version → kein Angebot.
    assert!(selfupdate::find_update("0.1.0", [&old_vc]).is_none());
    assert!(selfupdate::find_update("0.2.0", [&new_vc]).is_none());
    let offer = selfupdate::find_update("0.1.0", [&old_vc, &new_vc]).unwrap();
    assert_eq!(offer.version, "0.2.0");

    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::open(tmp.path().join("daten")).unwrap();
    let inst = Installer::new(data.clone(), "0.1.0").with_net(net());
    let bin_dir = tmp.path().join("programm");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let exe = bin_dir.join(executable_file_name("funkloch"));
    std::fs::write(&exe, b"altes programm").unwrap();
    let target = Target::Binary(exe.clone());
    let opts = ApplyOptions { smoke_test: false };

    // Kein Downgrade, auch nicht bei gleicher Version.
    let err =
        selfupdate::apply(&inst, &offer, "0.2.0", &target, opts, &mut NoProgress).unwrap_err();
    assert!(matches!(err, Error::NotNewer { .. }));
    assert_eq!(std::fs::read(&exe).unwrap(), b"altes programm");

    // Falsche Prüfsumme → alte Version bleibt.
    let mut bad = offer.clone();
    bad.file.sha256 = "0".repeat(64);
    let err = selfupdate::apply(&inst, &bad, "0.1.0", &target, opts, &mut NoProgress).unwrap_err();
    assert!(matches!(err, Error::HashMismatch { .. }), "{err:?}");
    assert_eq!(std::fs::read(&exe).unwrap(), b"altes programm");

    selfupdate::apply(&inst, &offer, "0.1.0", &target, opts, &mut NoProgress).unwrap();
    assert_eq!(std::fs::read(&exe).unwrap(), b"neues programm");
    // Keine Reste im Programmordner und in downloads/.
    selfupdate::cleanup_leftovers(&target);
    assert_eq!(std::fs::read_dir(&bin_dir).unwrap().count(), 1);
    assert_eq!(std::fs::read_dir(data.downloads_dir()).unwrap().count(), 0);
    assert!(!part_path(&data.downloads_dir(), &offer.file).exists());
}

#[test]
fn catalog_with_and_without_launcher_field() {
    let without = br#"{"schema":1,"name":"Alt","modules":[],"packs":[]}"#;
    assert!(Catalog::from_json(without).unwrap().launcher.is_none());
    let with = format!(
        r#"{{"schema":1,"name":"Neu","modules":[],"packs":[],
            "launcher":{{"version":"0.2.0","builds":{{"linux-x86_64":{{"url":"funkloch-linux-x86_64.tar.gz","sha256":"{}","size":1}}}}}}}}"#,
        "a".repeat(64)
    );
    let c = Catalog::from_json(with.as_bytes()).unwrap();
    assert_eq!(c.launcher.unwrap().version, "0.2.0");
    let bad = with.replace("0.2.0", "../x");
    assert!(matches!(
        Catalog::from_json(bad.as_bytes()),
        Err(Error::CatalogInvalid { .. })
    ));
    let empty = r#"{"schema":1,"name":"Neu","modules":[],"packs":[],"launcher":{"version":"1","builds":{}}}"#;
    assert!(Catalog::from_json(empty.as_bytes()).is_err());
}
