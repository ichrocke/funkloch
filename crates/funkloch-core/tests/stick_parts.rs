//! Installieren von einem Stick, auf dem große Dateien in Teilen liegen
//! (`dateien/<sha256>.000`, `.001`, …; siehe `docs/stick.md`). Die Teilgröße
//! ist hier winzig (4 Bytes), das Verhalten dasselbe wie bei 4 GiB.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use funkloch_core::catalog::{
    load_local_catalog, Catalog, FileRef, ModuleEntry, PackEntry, VerifiedCatalog, CATALOG_FILE,
    SIGNATURE_FILE,
};
use funkloch_core::install::{Installer, NoProgress, Progress};
use funkloch_core::mirror::{Found, Mirror};
use funkloch_core::net::{Net, NetOptions};
use funkloch_core::paths::DataDir;
use funkloch_core::platform::{current_platform, executable_file_name};
use funkloch_core::split::{self, part_path};
use funkloch_core::state::State;
use funkloch_core::{signature, Error, SigningKey, StickProblem};
use sha2::{Digest, Sha256};

const PART: u64 = 4;

fn sha(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

/// Adresse, unter der niemand antwortet (= „offline“).
fn dead_base() -> String {
    // Fester, praktisch nie belegter Port: ein eben freigegebener Zufallsport wird unter
    // Windows sofort neu vergeben (an Attrappen gleichzeitiger Tests).
    "https://127.0.0.1:1/release".to_string()
}

/// Kleiner HTTP-Server, der immer `body` liefert und Anfragen zählt.
fn serve(body: Vec<u8>) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let hits = Arc::new(AtomicUsize::new(0));
    let h = hits.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                    break;
                }
            }
            h.fetch_add(1, Ordering::SeqCst);
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(&body);
        }
    });
    (base, hits)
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

/// Bricht nach `after` Fortschrittsmeldungen ab.
struct CancelAfter {
    after: usize,
    seen: usize,
}
impl Progress for CancelAfter {
    fn update(&mut self, _done: u64, _total: u64) {
        self.seen += 1;
    }
    fn is_cancelled(&self) -> bool {
        self.seen > self.after
    }
}

struct Stick {
    tmp: tempfile::TempDir,
    dir: PathBuf,
    data: DataDir,
    key: SigningKey,
    base: String,
}

impl Stick {
    fn new() -> Self {
        Self::with_base(dead_base())
    }

    fn with_base(base: String) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("stick");
        std::fs::create_dir_all(dir.join("dateien")).unwrap();
        let data = DataDir::open(tmp.path().join("daten")).unwrap();
        Self {
            tmp,
            dir,
            data,
            key: signature::generate_signing_key().unwrap(),
            base,
        }
    }

    fn file_ref(&self, name: &str, data: &[u8]) -> FileRef {
        FileRef {
            url: format!("{}/{name}", self.base),
            sha256: sha(data),
            size: data.len() as u64,
        }
    }

    fn whole(&self, f: &FileRef) -> PathBuf {
        self.dir.join("dateien").join(&f.sha256)
    }

    /// Datei in Teilen zu [`PART`] Bytes in den Spiegel legen.
    fn put_parts(&self, name: &str, data: &[u8]) -> FileRef {
        let f = self.file_ref(name, data);
        let src = self.tmp.path().join("quelle");
        std::fs::write(&src, data).unwrap();
        split::split(&src, &self.whole(&f), &f, PART, name, &mut NoProgress).unwrap();
        std::fs::remove_file(&src).unwrap();
        f
    }

    fn pack(&self, files: Vec<FileRef>) -> PackEntry {
        PackEntry {
            id: "inhalt".into(),
            module: "demo".into(),
            name: BTreeMap::from([("de".into(), "Inhalt".into())]),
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
        }
    }

    fn publish(&self, modules: Vec<ModuleEntry>, packs: Vec<PackEntry>) -> VerifiedCatalog {
        let cat = Catalog {
            schema: 1,
            generated: "2026-11-01T12:00:00Z".into(),
            name: "Funkloch".into(),
            modules,
            packs,
            launcher: None,
        };
        let raw = serde_json::to_vec_pretty(&cat).unwrap();
        std::fs::write(self.dir.join(CATALOG_FILE), &raw).unwrap();
        std::fs::write(
            self.dir.join(SIGNATURE_FILE),
            signature::sign(&self.key, &raw),
        )
        .unwrap();
        load_local_catalog(&self.dir, &[self.key.verifying_key()]).unwrap()
    }

    fn installer(&self) -> Installer {
        Installer::new(self.data.clone(), "0.2.0")
    }

    fn install(&self, vc: &VerifiedCatalog) -> Result<(), Error> {
        self.installer()
            .install_pack(&vc.location, &vc.catalog.packs[0], &mut NoProgress)
            .map(|_| ())
    }

    /// Nichts installiert, keine Reste in `downloads/`.
    fn assert_untouched(&self) {
        assert!(State::load(&self.data).unwrap().packs.is_empty());
        assert!(!self.data.pack_dir("inhalt", "2026-11").unwrap().exists());
        assert!(
            std::fs::read_dir(self.data.downloads_dir())
                .unwrap()
                .next()
                .is_none(),
            "Reste in downloads/"
        );
    }

    fn installed(&self, name: &str) -> Vec<u8> {
        let dir = self.data.pack_dir("inhalt", "2026-11").unwrap();
        std::fs::read(dir.join(name)).unwrap()
    }
}

fn ten() -> Vec<u8> {
    b"0123456789".to_vec()
}

#[test]
fn installs_module_and_pack_from_parts_without_network() {
    let stick = Stick::new();
    let archive = tar_gz(&[
        (
            "module.toml",
            b"id = \"demo\"\nversion = \"0.1.0\"\nexecutable = \"demo\"\naccepts_packs = [\"txt\"]\n",
            0o644,
        ),
        (
            &executable_file_name("demo"),
            b"#!/bin/sh\necho demo\n",
            0o755,
        ),
    ]);
    let module = ModuleEntry {
        id: "demo".into(),
        name: BTreeMap::from([("de".into(), "Demo".into())]),
        description: Default::default(),
        version: "0.1.0".into(),
        min_launcher: None,
        builds: BTreeMap::from([(
            current_platform().unwrap().to_string(),
            stick.put_parts("demo.tar.gz", &archive),
        )]),
    };
    let f = stick.put_parts("a.txt", &ten());
    assert!(part_path(&stick.whole(&f), 2).is_file(), "drei Teile");
    let vc = stick.publish(vec![module], vec![stick.pack(vec![f.clone()])]);

    // Anzeige „auf dem Stick“.
    let mirror = Mirror::for_location(&vc.location).unwrap();
    let index = mirror.scan();
    assert!(index.has(&f));
    assert!(index.has_all(vc.catalog.modules[0].builds.values()));
    assert_eq!(index.len(), 2, "eine Datei in Teilen zählt einmal");
    assert!(matches!(mirror.find(&f), Found::Parts(p) if p == stick.whole(&f)));

    let inst = stick.installer();
    inst.install_module(&vc.location, &vc.catalog.modules[0], &mut NoProgress)
        .unwrap();
    let mdir = stick.data.module_dir("demo", "0.1.0").unwrap();
    assert!(mdir.join(executable_file_name("demo")).is_file());

    // Fortschritt endet bei der Gesamtgröße.
    struct Last(u64, u64);
    impl Progress for Last {
        fn update(&mut self, done: u64, total: u64) {
            assert!(done <= total);
            *self = Last(done, total);
        }
    }
    let mut last = Last(0, 0);
    let p = inst
        .install_pack(&vc.location, &vc.catalog.packs[0], &mut last)
        .unwrap();
    assert_eq!((last.0, last.1), (10, 10));
    assert_eq!(p.files, vec!["a.txt".to_string()]);
    let got = stick.installed("a.txt");
    assert_eq!(got, ten());
    assert_eq!(sha(&got), f.sha256);
    // Die Teile auf dem Stick bleiben unverändert.
    assert!(part_path(&stick.whole(&f), 0).is_file());
    assert!(!stick.whole(&f).exists());
}

#[test]
fn whole_file_wins_over_parts() {
    let stick = Stick::new();
    let f = stick.put_parts("a.txt", &ten());
    // Kaputte Teile, aber die ganze Datei liegt daneben → sie wird genommen.
    std::fs::write(part_path(&stick.whole(&f), 1), b"XXXX").unwrap();
    std::fs::remove_file(part_path(&stick.whole(&f), 2)).unwrap();
    std::fs::write(stick.whole(&f), ten()).unwrap();
    let vc = stick.publish(vec![], vec![stick.pack(vec![f.clone()])]);
    let mirror = Mirror::for_location(&vc.location).unwrap();
    assert!(matches!(mirror.find(&f), Found::Whole(p) if p == stick.whole(&f)));
    assert!(mirror.scan().has(&f));
    stick.install(&vc).unwrap();
    assert_eq!(stick.installed("a.txt"), ten());
}

#[test]
fn incomplete_parts_offline_are_reported_and_leave_nothing() {
    let stick = Stick::new();
    let f = stick.put_parts("a.txt", &ten());
    let whole = stick.whole(&f);
    let vc = stick.publish(vec![], vec![stick.pack(vec![f.clone()])]);
    let mirror = Mirror::for_location(&vc.location).unwrap();

    // Mittlerer Teil fehlt → nicht „auf dem Stick“, Meldung nennt den Teil.
    let p1 = part_path(&whole, 1);
    let saved = std::fs::read(&p1).unwrap();
    std::fs::remove_file(&p1).unwrap();
    assert!(!mirror.scan().has(&f));
    assert!(matches!(mirror.find(&f), Found::Missing(Some(_))));
    let err = stick.install(&vc).unwrap_err();
    match &err {
        Error::NotOnStick {
            file,
            detail,
            problem,
        } => {
            assert_eq!(file, "a.txt");
            assert!(detail.contains("a.txt.001"), "{detail}");
            assert_eq!(problem, &StickProblem::MissingPart("a.txt.001".into()));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(err.key(), "error-not-on-stick-missing-part");
    assert_eq!(
        err.args()[..2],
        [
            ("file", "a.txt".to_string()),
            ("part", "a.txt.001".to_string())
        ]
    );
    stick.assert_untouched();
    std::fs::write(&p1, &saved).unwrap();

    // Letzter Teil fehlt.
    let p2 = part_path(&whole, 2);
    std::fs::remove_file(&p2).unwrap();
    assert!(!mirror.scan().has(&f));
    let err = stick.install(&vc).unwrap_err();
    assert!(
        matches!(&err, Error::NotOnStick { detail, .. } if detail.contains("a.txt.002")),
        "{err:?}"
    );
    stick.assert_untouched();

    // Letzter Teil zu kurz → Größenfehler mit dem Teil.
    std::fs::write(&p2, b"8").unwrap();
    assert!(!mirror.scan().has(&f));
    let err = stick.install(&vc).unwrap_err();
    assert!(
        matches!(&err, Error::SizeMismatch { file, expected: 2, actual: 1 } if file == "a.txt.002"),
        "{err:?}"
    );
    stick.assert_untouched();

    // Überzähliger Teil.
    std::fs::write(&p2, b"89").unwrap();
    std::fs::write(part_path(&whole, 3), b"zz").unwrap();
    assert!(!mirror.scan().has(&f));
    let err = stick.install(&vc).unwrap_err();
    assert!(
        matches!(&err, Error::NotOnStick { detail, .. } if detail.contains("überzählig")),
        "{err:?}"
    );
    assert_eq!(err.key(), "error-not-on-stick-extra-part");
    assert_eq!(err.args()[1], ("part", "a.txt.003".to_string()));
    stick.assert_untouched();
    std::fs::remove_file(part_path(&whole, 3)).unwrap();

    // Veränderter Teil (gleiche Größe) → fällt erst an der Prüfsumme auf.
    std::fs::write(&p1, b"XXXX").unwrap();
    assert!(
        mirror.scan().has(&f),
        "Größen stimmen, Inhalt prüft erst die Installation"
    );
    let err = stick.install(&vc).unwrap_err();
    assert!(matches!(err, Error::HashMismatch { .. }), "{err:?}");
    stick.assert_untouched();
}

#[test]
fn incomplete_parts_online_fall_back_to_download() {
    let (base, hits) = serve(ten());
    let stick = Stick::with_base(base);
    let f = stick.put_parts("a.txt", &ten());
    std::fs::remove_file(part_path(&stick.whole(&f), 1)).unwrap();
    let vc = stick.publish(vec![], vec![stick.pack(vec![f])]);
    let inst = stick.installer().with_net(Net::new(NetOptions {
        allow_loopback_http: true,
        ..Default::default()
    }));
    inst.install_pack(&vc.location, &vc.catalog.packs[0], &mut NoProgress)
        .unwrap();
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    assert_eq!(stick.installed("a.txt"), ten());
}

#[test]
fn cancel_while_assembling_leaves_nothing() {
    let stick = Stick::new();
    let f = stick.put_parts("a.txt", &ten());
    let vc = stick.publish(vec![], vec![stick.pack(vec![f])]);
    // Meldungen: Start (Gesamt), Start der Datei, Teil 1 → dann Abbruch.
    let mut p = CancelAfter { after: 2, seen: 0 };
    let err = stick
        .installer()
        .install_pack(&vc.location, &vc.catalog.packs[0], &mut p)
        .unwrap_err();
    assert!(matches!(err, Error::Cancelled), "{err:?}");
    assert!(p.seen >= 3, "Abbruch erst beim Zusammensetzen");
    stick.assert_untouched();
}

#[test]
fn scan_and_find_ignore_similar_names() {
    let stick = Stick::new();
    let m = Mirror::at(&stick.dir);
    let dir = m.files_dir();
    let f = stick.file_ref("a.txt", &ten());
    let whole = stick.whole(&f);
    let put = |name: &str, data: &[u8]| std::fs::write(dir.join(name), data).unwrap();
    let s = &f.sha256;
    // Nur fremde oder halbe Namen: Arbeitsdatei, vier/zwei Ziffern, andere Endungen.
    put(&format!("{s}.000.part"), b"0123");
    put(&format!("{s}.0001"), b"4567");
    put(&format!("{s}.01"), b"89");
    put(&format!("{s}.abc"), b"x");
    put(&format!("{s}.txt"), b"x");
    put(&format!("{s}.part"), b"0123456789");
    put("nicht-hex.000", b"x");
    put("UEBERSICHT.txt", b"x");
    std::fs::create_dir(dir.join(format!("{s}.001"))).unwrap();
    assert!(
        matches!(m.find(&f), Found::Missing(None)),
        "{:?}",
        m.find(&f)
    );
    let idx = m.scan();
    assert!(!idx.has(&f));
    assert!(idx.is_empty(), "{idx:?}");

    // Ein Ordner `.001` zählt nicht als Teil: mit echten Teilen fehlt er.
    std::fs::write(part_path(&whole, 0), b"0123").unwrap();
    std::fs::write(part_path(&whole, 2), b"89").unwrap();
    assert!(!m.scan().has(&f));
    std::fs::remove_dir(dir.join(format!("{s}.001"))).unwrap();
    std::fs::write(part_path(&whole, 1), b"4567").unwrap();
    let idx = m.scan();
    assert!(idx.has(&f));
    assert_eq!(idx.len(), 1);
    assert!(matches!(m.find(&f), Found::Parts(_)));
    // Andere Größe im Katalog → nicht vorhanden.
    let mut other = f.clone();
    other.size = 11;
    assert!(!idx.has(&other));
    assert!(matches!(m.find(&other), Found::Missing(Some(_))));
}

#[test]
fn parts_beside_path_without_mirror_dir_are_ignored() {
    // Kein `dateien/` → kein Spiegel, keine Teile.
    let tmp = tempfile::tempdir().unwrap();
    assert!(Mirror::at(tmp.path()).scan().is_empty());
    let f = FileRef {
        url: "https://example.org/a.txt".into(),
        sha256: sha(b"x"),
        size: 1,
    };
    assert!(matches!(
        Mirror::at(tmp.path()).find(&f),
        Found::Missing(None)
    ));
}
