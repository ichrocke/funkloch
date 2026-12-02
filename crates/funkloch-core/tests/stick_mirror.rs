//! Installieren aus einem Stick-Spiegel (`dateien/<sha256>` neben dem
//! unveränderten, signierten Katalog) – auch ganz ohne Netz.
//!
//! Der Katalog enthält absolute `https://`-Adressen auf einen geschlossenen
//! Port (Verbindung wird abgelehnt = „offline“). Alles, was klappt, kommt also
//! aus dem Spiegel.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use funkloch_core::catalog::{
    load_local_catalog, Catalog, FileRef, LauncherEntry, ModuleEntry, PackEntry, VerifiedCatalog,
    CATALOG_FILE, SIGNATURE_FILE,
};
use funkloch_core::install::{Installer, NoProgress};
use funkloch_core::mirror::{Mirror, INSTALL_DIR};
use funkloch_core::paths::DataDir;
use funkloch_core::platform::{current_platform, executable_file_name};
use funkloch_core::selfupdate::{self, ApplyOptions, Target};
use funkloch_core::state::State;
use funkloch_core::{signature, Error, SigningKey};
use sha2::{Digest, Sha256};

fn sha(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

/// Adresse, unter der niemand antwortet (Port frei gesucht und wieder geschlossen).
fn dead_base() -> String {
    // Fester, praktisch nie belegter Port: ein eben freigegebener Zufallsport wird unter
    // Windows sofort neu vergeben (an Attrappen gleichzeitiger Tests).
    "https://127.0.0.1:1/release".to_string()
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

fn module_archive(version: &str) -> Vec<u8> {
    let toml = format!("id = \"demo\"\nversion = \"{version}\"\nexecutable = \"demo\"\naccepts_packs = [\"txt\"]\n");
    tar_gz(&[
        ("module.toml", toml.as_bytes(), 0o644),
        (
            &executable_file_name("demo"),
            b"#!/bin/sh\necho demo\n",
            0o755,
        ),
    ])
}

struct Stick {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    data: DataDir,
    key: SigningKey,
    base: String,
}

impl Stick {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("stick");
        std::fs::create_dir_all(dir.join("dateien")).unwrap();
        let data = DataDir::open(tmp.path().join("daten")).unwrap();
        Self {
            _tmp: tmp,
            dir,
            data,
            key: signature::generate_signing_key().unwrap(),
            base: dead_base(),
        }
    }

    /// Datei in den Spiegel legen und den passenden Katalogverweis liefern.
    fn put(&self, name: &str, data: &[u8]) -> FileRef {
        let f = FileRef {
            url: format!("{}/{name}", self.base),
            sha256: sha(data),
            size: data.len() as u64,
        };
        std::fs::write(self.dir.join("dateien").join(&f.sha256), data).unwrap();
        f
    }

    /// Verweis auf eine Datei, die NICHT im Spiegel liegt.
    fn absent(&self, name: &str, data: &[u8]) -> FileRef {
        FileRef {
            url: format!("{}/{name}", self.base),
            sha256: sha(data),
            size: data.len() as u64,
        }
    }

    fn module(&self, version: &str, file: FileRef) -> ModuleEntry {
        ModuleEntry {
            id: "demo".into(),
            name: BTreeMap::from([("de".into(), "Demo".into())]),
            description: Default::default(),
            version: version.into(),
            min_launcher: None,
            builds: BTreeMap::from([(current_platform().unwrap().to_string(), file)]),
        }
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

    fn publish(
        &self,
        modules: Vec<ModuleEntry>,
        packs: Vec<PackEntry>,
        launcher: Option<LauncherEntry>,
    ) -> VerifiedCatalog {
        let cat = Catalog {
            schema: 1,
            generated: "2026-11-01T12:00:00Z".into(),
            name: "Funkloch".into(),
            modules,
            packs,
            launcher,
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
        // Standard-Netz: nur https – die Adressen im Katalog sind unerreichbar.
        Installer::new(self.data.clone(), "0.2.0")
    }

    fn state(&self) -> State {
        State::load(&self.data).unwrap()
    }

    fn downloads_empty(&self) -> bool {
        std::fs::read_dir(self.data.downloads_dir())
            .unwrap()
            .next()
            .is_none()
    }
}

fn names(files: &[(&str, &[u8])]) -> Vec<String> {
    files.iter().map(|(n, _)| n.to_string()).collect()
}

#[test]
fn installs_module_and_pack_from_mirror_without_network() {
    let stick = Stick::new();
    let module = stick.module(
        "0.1.0",
        stick.put("demo-1.tar.gz", &module_archive("0.1.0")),
    );
    let parts: [(&str, &[u8]); 2] = [("a.txt", b"Hallo"), ("b.txt", b"Welt")];
    let pack = stick.pack(parts.iter().map(|(n, d)| stick.put(n, d)).collect());
    let vc = stick.publish(vec![module], vec![pack], None);

    // Anzeige „auf dem Stick“.
    let mirror = Mirror::for_location(&vc.location).expect("Spiegel erkannt");
    let index = mirror.scan();
    assert!(index.has_all(vc.catalog.packs[0].files.iter()));
    assert!(index.has_all(vc.catalog.modules[0].builds.values()));

    let inst = stick.installer();
    inst.install_module(&vc.location, &vc.catalog.modules[0], &mut NoProgress)
        .unwrap();
    let p = inst
        .install_pack(&vc.location, &vc.catalog.packs[0], &mut NoProgress)
        .unwrap();
    // Die Paketdateien heißen wie in der Adresse, nicht wie im Spiegel.
    assert_eq!(p.files, names(&parts));
    let pdir = stick.data.pack_dir("inhalt", "2026-11").unwrap();
    assert_eq!(std::fs::read(pdir.join("a.txt")).unwrap(), b"Hallo");
    let mdir = stick.data.module_dir("demo", "0.1.0").unwrap();
    assert!(mdir.join(executable_file_name("demo")).is_file());
    assert_eq!(stick.state().modules["demo"].version, "0.1.0");
    assert!(stick.downloads_empty());
}

#[test]
fn manipulated_mirror_file_is_rejected() {
    let stick = Stick::new();
    let good = b"richtiger Inhalt";
    let f = stick.put("a.txt", good);
    // Datei auf dem Stick verändern (gleiche Länge).
    std::fs::write(
        stick.dir.join("dateien").join(&f.sha256),
        b"FALSCHER Inhalt!",
    )
    .unwrap();
    let vc = stick.publish(vec![], vec![stick.pack(vec![f])], None);
    let err = stick
        .installer()
        .install_pack(&vc.location, &vc.catalog.packs[0], &mut NoProgress)
        .unwrap_err();
    assert!(matches!(err, Error::HashMismatch { .. }), "{err:?}");
    assert!(stick.state().packs.is_empty());
    assert!(!stick.data.pack_dir("inhalt", "2026-11").unwrap().exists());
    assert!(stick.downloads_empty());

    // Abgeschnitten (andere Größe) → ebenfalls abgelehnt.
    let f = stick.put("b.txt", good);
    std::fs::write(stick.dir.join("dateien").join(&f.sha256), b"kurz").unwrap();
    let vc = stick.publish(vec![], vec![stick.pack(vec![f])], None);
    let err = stick
        .installer()
        .install_pack(&vc.location, &vc.catalog.packs[0], &mut NoProgress)
        .unwrap_err();
    assert!(matches!(err, Error::SizeMismatch { .. }), "{err:?}");
}

#[test]
fn missing_file_offline_says_not_on_stick() {
    let stick = Stick::new();
    let present = stick.put("a.txt", b"da");
    let missing = stick.absent("fehlt.txt", b"nicht da");
    let vc = stick.publish(vec![], vec![stick.pack(vec![present, missing])], None);
    let index = Mirror::for_location(&vc.location).unwrap().scan();
    assert!(!index.has_all(vc.catalog.packs[0].files.iter()));
    let err = stick
        .installer()
        .install_pack(&vc.location, &vc.catalog.packs[0], &mut NoProgress)
        .unwrap_err();
    match &err {
        Error::NotOnStick { file, .. } => assert_eq!(file, "fehlt.txt"),
        other => panic!("{other:?}"),
    }
    assert_eq!(err.key(), "error-not-on-stick");
    assert!(stick.state().packs.is_empty());

    // Ohne Ordner `dateien/` ist es kein Stick-Spiegel: dann bleibt es bei „offline“.
    std::fs::remove_dir_all(stick.dir.join("dateien")).unwrap();
    let err = stick
        .installer()
        .install_pack(&vc.location, &vc.catalog.packs[0], &mut NoProgress)
        .unwrap_err();
    assert!(err.is_offline(), "{err:?}");
}

#[test]
fn launcher_update_from_stick() {
    let stick = Stick::new();
    let archive = tar_gz(&[(&executable_file_name("funkloch"), b"neu", 0o755)]);
    // Launcher-Archiv unter seinem Originalnamen im sichtbaren Ordner.
    let install_dir = stick.dir.join(INSTALL_DIR);
    std::fs::create_dir_all(&install_dir).unwrap();
    let name = format!("funkloch-{}.tar.gz", current_platform().unwrap());
    std::fs::write(install_dir.join(&name), &archive).unwrap();
    let launcher = LauncherEntry {
        version: "0.3.0".into(),
        builds: BTreeMap::from([(
            current_platform().unwrap().to_string(),
            stick.absent(&name, &archive),
        )]),
    };
    let vc = stick.publish(vec![], vec![], Some(launcher));
    let offer = selfupdate::find_update("0.2.0", [&vc]).expect("Update angeboten");
    assert!(selfupdate::find_update("0.3.0", [&vc]).is_none());

    let bin = stick._tmp.path().join("programm");
    std::fs::create_dir_all(&bin).unwrap();
    let exe = bin.join(executable_file_name("funkloch"));
    std::fs::write(&exe, b"alt").unwrap();
    let target = Target::Binary(exe.clone());
    let opts = ApplyOptions { smoke_test: false };
    selfupdate::apply(
        &stick.installer(),
        &offer,
        "0.2.0",
        &target,
        opts,
        &mut NoProgress,
    )
    .unwrap();
    assert_eq!(std::fs::read(&exe).unwrap(), b"neu");

    // Manipuliertes Archiv auf dem Stick → alte Version bleibt.
    std::fs::write(&exe, b"alt").unwrap();
    let mut evil = archive.clone();
    let last = evil.len() - 1;
    evil[last] ^= 0xff;
    std::fs::write(install_dir.join(&name), &evil).unwrap();
    let err = selfupdate::apply(
        &stick.installer(),
        &offer,
        "0.2.0",
        &target,
        opts,
        &mut NoProgress,
    )
    .unwrap_err();
    assert!(matches!(err, Error::HashMismatch { .. }), "{err:?}");
    assert_eq!(std::fs::read(&exe).unwrap(), b"alt");
}

#[test]
fn older_stick_catalog_never_downgrades_a_program() {
    let stick = Stick::new();
    let new = stick.module(
        "0.2.0",
        stick.put("demo-2.tar.gz", &module_archive("0.2.0")),
    );
    let vc = stick.publish(vec![new], vec![], None);
    let inst = stick.installer();
    inst.install_module(&vc.location, &vc.catalog.modules[0], &mut NoProgress)
        .unwrap();

    // Älterer (gültig signierter) Stand → kein Zurückstufen.
    let old = stick.module(
        "0.1.0",
        stick.put("demo-1.tar.gz", &module_archive("0.1.0")),
    );
    let vc = stick.publish(vec![old], vec![], None);
    let err = inst
        .install_module(&vc.location, &vc.catalog.modules[0], &mut NoProgress)
        .unwrap_err();
    assert!(matches!(err, Error::NotNewer { .. }), "{err:?}");
    assert_eq!(stick.state().modules["demo"].version, "0.2.0");
    assert!(stick
        .data
        .module_dir("demo", "0.2.0")
        .unwrap()
        .join(executable_file_name("demo"))
        .is_file());

    // Gleiche Version erneut (Reparatur) bleibt erlaubt.
    let same = stick.module(
        "0.2.0",
        stick.put("demo-2.tar.gz", &module_archive("0.2.0")),
    );
    let vc = stick.publish(vec![same], vec![], None);
    inst.install_module(&vc.location, &vc.catalog.modules[0], &mut NoProgress)
        .unwrap();
}

#[test]
fn mirror_only_for_local_sources() {
    let l =
        funkloch_core::catalog::CatalogLocation::url("https://example.org/catalog.json").unwrap();
    assert!(Mirror::for_location(&l).is_none());
    assert!(l.local_folder().is_none());
    let tmp = tempfile::tempdir().unwrap();
    let l = funkloch_core::catalog::CatalogLocation::local_dir(tmp.path()).unwrap();
    assert!(Mirror::for_location(&l).is_none(), "ohne dateien/");
    std::fs::create_dir(tmp.path().join("dateien")).unwrap();
    let m = Mirror::for_location(&l).unwrap();
    assert_eq!(
        std::fs::canonicalize(m.root()).unwrap(),
        std::fs::canonicalize(Path::new(tmp.path())).unwrap()
    );
}
