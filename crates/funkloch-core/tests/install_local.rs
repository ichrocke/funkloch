//! End-to-End: Katalog in einem temporären „USB-Stick“-Ordner anlegen,
//! signieren, laden und Module/Pakete installieren.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use funkloch_core::catalog::{
    load_local_catalog, Catalog, FileRef, ModuleEntry, PackEntry, CATALOG_FILE, SIGNATURE_FILE,
};
use funkloch_core::install::{hash_file, Installer, NoProgress, Progress};
use funkloch_core::paths::DataDir;
use funkloch_core::platform::{current_platform, executable_file_name};
use funkloch_core::state::State;
use funkloch_core::{cache, signature, Error, SigningKey};

const MODULE_ID: &str = "demo-modul";

fn text(s: &str) -> BTreeMap<String, String> {
    BTreeMap::from([("de".to_string(), s.to_string())])
}

fn file_ref(dir: &Path, rel: &str) -> FileRef {
    let (sha256, size) = hash_file(&dir.join(rel)).unwrap();
    FileRef {
        url: rel.to_string(),
        sha256,
        size,
    }
}

fn manifest(id: &str, version: &str) -> String {
    format!("id = \"{id}\"\nversion = \"{version}\"\nexecutable = \"demo\"\naccepts_packs = [\"txt\"]\n")
}

/// Baut ein Modul-Archiv als tar.gz.
fn write_tar_gz(path: &Path, files: &[(&str, &[u8], u32)]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let f = std::fs::File::create(path).unwrap();
    let gz = flate2::write::GzEncoder::new(f, flate2::Compression::default());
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

/// Baut ein Modul-Archiv als zip.
fn write_zip(path: &Path, files: &[(&str, &[u8])]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let f = std::fs::File::create(path).unwrap();
    let mut z = zip::ZipWriter::new(f);
    for (name, data) in files {
        let opts = zip::write::SimpleFileOptions::default().unix_permissions(0o644);
        z.start_file(*name, opts).unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap();
}

struct Stick {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    data: DataDir,
    key: SigningKey,
}

impl Stick {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("stick");
        std::fs::create_dir_all(&dir).unwrap();
        let data = DataDir::open(tmp.path().join("daten")).unwrap();
        let key = signature::generate_signing_key().unwrap();
        Self {
            _tmp: tmp,
            dir,
            data,
            key,
        }
    }

    fn installer(&self) -> Installer {
        Installer::new(self.data.clone(), "0.1.0")
    }

    fn module_tar(&self, version: &str) -> ModuleEntry {
        let rel = format!("modules/{MODULE_ID}-{version}.tar.gz");
        let exe = executable_file_name("demo");
        write_tar_gz(
            &self.dir.join(&rel),
            &[
                (
                    "module.toml",
                    manifest(MODULE_ID, version).as_bytes(),
                    0o644,
                ),
                (&exe, b"#!/bin/sh\necho demo\n", 0o755),
            ],
        );
        self.module_entry(version, &rel)
    }

    fn module_entry(&self, version: &str, rel: &str) -> ModuleEntry {
        let platform = current_platform().expect("unterstützte Plattform");
        ModuleEntry {
            id: MODULE_ID.into(),
            name: text("Demo"),
            description: text("Ein Testmodul"),
            version: version.into(),
            min_launcher: Some("0.1.0".into()),
            builds: BTreeMap::from([(platform.to_string(), file_ref(&self.dir, rel))]),
        }
    }

    fn pack(&self, id: &str, version: &str, contents: &[(&str, &[u8])]) -> PackEntry {
        let mut files = Vec::new();
        for (name, data) in contents {
            let rel = format!("packs/{id}-{version}/{name}");
            let p = self.dir.join(&rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, data).unwrap();
            files.push(file_ref(&self.dir, &rel));
        }
        PackEntry {
            id: id.into(),
            module: MODULE_ID.into(),
            name: text("Testinhalt"),
            description: Default::default(),
            version: version.into(),
            language: Some("de".into()),
            files,
            license: "CC BY-SA 4.0".into(),
            source: Some("https://example.org".into()),
            attribution: Some("Test-Autorinnen".into()),
            group: Default::default(),
            order: None,
            group_note: Default::default(),
            contains: Vec::new(),
        }
    }

    fn publish(&self, modules: Vec<ModuleEntry>, packs: Vec<PackEntry>) {
        let cat = Catalog {
            schema: 1,
            generated: "2026-12-01T12:00:00Z".into(),
            name: "Test-Stick".into(),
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
    }

    fn load(&self) -> funkloch_core::catalog::VerifiedCatalog {
        load_local_catalog(&self.dir, &[self.key.verifying_key()]).unwrap()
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

#[test]
fn end_to_end_module_and_pack() {
    let stick = Stick::new();
    let module = stick.module_tar("0.1.0");
    let pack = stick.pack(
        "test-inhalt",
        "2026-11",
        &[("teil1.txt", b"Hallo"), ("teil2.txt", b"Welt")],
    );
    stick.publish(vec![module], vec![pack]);

    let vc = stick.load();
    let inst = stick.installer();
    let m = inst
        .install_module(&vc.location, &vc.catalog.modules[0], &mut NoProgress)
        .unwrap();
    assert_eq!(m.version, "0.1.0");
    assert_eq!(m.accepts_packs, vec!["txt"]);
    let mdir = stick.data.module_dir(MODULE_ID, "0.1.0").unwrap();
    let exe = mdir.join(executable_file_name("demo"));
    assert!(exe.is_file());
    assert!(mdir.join("module.toml").is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&exe).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111, "Programm muss ausführbar sein");
    }

    let p = inst
        .install_pack(&vc.location, &vc.catalog.packs[0], &mut NoProgress)
        .unwrap();
    assert_eq!(p.files, vec!["teil1.txt", "teil2.txt"]);
    let pdir = stick.data.pack_dir("test-inhalt", "2026-11").unwrap();
    assert_eq!(std::fs::read(pdir.join("teil1.txt")).unwrap(), b"Hallo");
    assert_eq!(std::fs::read(pdir.join("teil2.txt")).unwrap(), b"Welt");

    let state = stick.state();
    assert_eq!(state.modules[MODULE_ID].version, "0.1.0");
    assert_eq!(state.packs["test-inhalt"].license, "CC BY-SA 4.0");
    assert_eq!(
        state.packs["test-inhalt"].attribution.as_deref(),
        Some("Test-Autorinnen")
    );
    assert!(stick.downloads_empty(), "downloads/ muss aufgeräumt sein");

    // Entfernen
    inst.uninstall_pack("test-inhalt").unwrap();
    // Eigene Daten des Moduls (moduldaten/<id>) überstehen das Entfernen.
    let own = inst.data().module_data_dir(MODULE_ID).unwrap();
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("notiz.md"), b"bleibt").unwrap();
    inst.uninstall_module(MODULE_ID).unwrap();
    assert!(!pdir.exists());
    assert!(!mdir.exists());
    assert_eq!(std::fs::read(own.join("notiz.md")).unwrap(), b"bleibt");
    let state = stick.state();
    assert!(state.modules.is_empty() && state.packs.is_empty());
    assert!(matches!(
        inst.uninstall_pack("test-inhalt"),
        Err(Error::NotInstalled { .. })
    ));
}

#[test]
fn zip_module_installs() {
    let stick = Stick::new();
    let exe = executable_file_name("demo");
    let rel = "modules/demo.zip";
    write_zip(
        &stick.dir.join(rel),
        &[
            // Mit einem Oberordner – auch das ist erlaubt.
            (
                "demo-0.2.0/module.toml",
                manifest(MODULE_ID, "0.2.0").as_bytes(),
            ),
            (&format!("demo-0.2.0/{exe}"), b"binary"),
        ],
    );
    let module = stick.module_entry("0.2.0", rel);
    stick.publish(vec![module], vec![]);
    let vc = stick.load();
    stick
        .installer()
        .install_module(&vc.location, &vc.catalog.modules[0], &mut NoProgress)
        .unwrap();
    let mdir = stick.data.module_dir(MODULE_ID, "0.2.0").unwrap();
    assert!(mdir.join(&exe).is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(mdir.join(&exe))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0o111);
    }
    assert!(stick.downloads_empty());
}

#[test]
fn signature_tampered_or_missing() {
    let stick = Stick::new();
    let pack = stick.pack("p", "1", &[("a.txt", b"a")]);
    stick.publish(vec![], vec![pack]);
    let trusted = [stick.key.verifying_key()];

    // Gültig
    assert!(load_local_catalog(&stick.dir, &trusted).is_ok());
    // Falscher Schlüssel
    let other = signature::generate_signing_key().unwrap();
    assert!(matches!(
        load_local_catalog(&stick.dir, &[other.verifying_key()]),
        Err(Error::SignatureInvalid)
    ));
    // Katalog manipuliert (Lizenz geändert)
    let path = stick.dir.join(CATALOG_FILE);
    let changed = std::fs::read_to_string(&path)
        .unwrap()
        .replace("CC BY-SA 4.0", "Public Domain");
    std::fs::write(&path, changed).unwrap();
    assert!(matches!(
        load_local_catalog(&stick.dir, &trusted),
        Err(Error::SignatureInvalid)
    ));
    // Signatur fehlt
    std::fs::remove_file(stick.dir.join(SIGNATURE_FILE)).unwrap();
    assert!(matches!(
        load_local_catalog(&stick.dir, &trusted),
        Err(Error::SignatureMissing { .. })
    ));
}

#[test]
fn wrong_sha256_is_never_installed() {
    let stick = Stick::new();
    let mut pack = stick.pack("kaputt", "1", &[("a.txt", b"richtig")]);
    // Datei auf dem Stick nachträglich verändern (gleiche Länge).
    std::fs::write(stick.dir.join("packs/kaputt-1/a.txt"), b"FALSCH!").unwrap();
    pack.files[0].size = 7;
    stick.publish(vec![], vec![pack]);
    let vc = stick.load();
    let err = stick
        .installer()
        .install_pack(&vc.location, &vc.catalog.packs[0], &mut NoProgress)
        .unwrap_err();
    assert!(matches!(err, Error::HashMismatch { .. }), "{err:?}");
    assert!(stick.state().packs.is_empty());
    assert!(!stick.data.pack_dir("kaputt", "1").unwrap().exists());
    assert!(stick.downloads_empty());
}

#[test]
fn wrong_sha256_module_is_never_installed() {
    let stick = Stick::new();
    let mut module = stick.module_tar("0.1.0");
    let platform = current_platform().unwrap();
    module.builds.get_mut(platform).unwrap().sha256 = "0".repeat(64);
    stick.publish(vec![module], vec![]);
    let vc = stick.load();
    let err = stick
        .installer()
        .install_module(&vc.location, &vc.catalog.modules[0], &mut NoProgress)
        .unwrap_err();
    assert!(matches!(err, Error::HashMismatch { .. }), "{err:?}");
    assert!(stick.state().modules.is_empty());
    assert!(!stick.data.module_dir(MODULE_ID, "0.1.0").unwrap().exists());
    assert!(stick.downloads_empty());
}

#[test]
fn incomplete_file_is_never_installed() {
    let stick = Stick::new();
    let pack = stick.pack("halb", "1", &[("a.txt", b"vollstaendig")]);
    // Datei abgeschnitten (z. B. Kopie auf den Stick abgebrochen).
    std::fs::write(stick.dir.join("packs/halb-1/a.txt"), b"voll").unwrap();
    stick.publish(vec![], vec![pack]);
    let vc = stick.load();
    let err = stick
        .installer()
        .install_pack(&vc.location, &vc.catalog.packs[0], &mut NoProgress)
        .unwrap_err();
    assert!(matches!(err, Error::SizeMismatch { .. }), "{err:?}");
    assert!(stick.state().packs.is_empty());
    assert!(stick.downloads_empty());
}

#[test]
fn missing_file_is_reported() {
    let stick = Stick::new();
    let pack = stick.pack("weg", "1", &[("a.txt", b"x")]);
    std::fs::remove_file(stick.dir.join("packs/weg-1/a.txt")).unwrap();
    stick.publish(vec![], vec![pack]);
    let vc = stick.load();
    let err = stick
        .installer()
        .install_pack(&vc.location, &vc.catalog.packs[0], &mut NoProgress)
        .unwrap_err();
    assert_eq!(err.key(), "error-file-not-found");
    assert!(stick.state().packs.is_empty());
}

#[test]
fn update_is_atomic() {
    let stick = Stick::new();
    let v1 = stick.pack("inhalt", "2026-10", &[("a.txt", b"alt")]);
    stick.publish(vec![], vec![v1]);
    let inst = stick.installer();
    let vc = stick.load();
    inst.install_pack(&vc.location, &vc.catalog.packs[0], &mut NoProgress)
        .unwrap();

    // Kaputtes Update: alte Version muss unverändert bleiben.
    let mut v2 = stick.pack("inhalt", "2026-11", &[("a.txt", b"neu")]);
    v2.files[0].sha256 = "f".repeat(64);
    stick.publish(vec![], vec![v2]);
    let vc = stick.load();
    assert!(inst
        .install_pack(&vc.location, &vc.catalog.packs[0], &mut NoProgress)
        .is_err());
    assert_eq!(stick.state().packs["inhalt"].version, "2026-10");
    let old_dir = stick.data.pack_dir("inhalt", "2026-10").unwrap();
    assert_eq!(std::fs::read(old_dir.join("a.txt")).unwrap(), b"alt");
    assert!(!stick.data.pack_dir("inhalt", "2026-11").unwrap().exists());

    // Gutes Update: neue Version da, alte entfernt.
    let v2 = stick.pack("inhalt", "2026-11", &[("a.txt", b"neu")]);
    stick.publish(vec![], vec![v2]);
    let vc = stick.load();
    inst.install_pack(&vc.location, &vc.catalog.packs[0], &mut NoProgress)
        .unwrap();
    assert_eq!(stick.state().packs["inhalt"].version, "2026-11");
    let new_dir = stick.data.pack_dir("inhalt", "2026-11").unwrap();
    assert_eq!(std::fs::read(new_dir.join("a.txt")).unwrap(), b"neu");
    assert!(!old_dir.exists());

    // Gleiche Version erneut installieren (Reparatur) klappt ebenfalls.
    inst.install_pack(&vc.location, &vc.catalog.packs[0], &mut NoProgress)
        .unwrap();
    assert_eq!(std::fs::read(new_dir.join("a.txt")).unwrap(), b"neu");
    assert!(stick.downloads_empty());
}

struct CancelAfter {
    calls: u32,
    seen_total: u64,
}

impl Progress for CancelAfter {
    fn update(&mut self, _done: u64, total: u64) {
        self.calls += 1;
        self.seen_total = total;
    }
    fn is_cancelled(&self) -> bool {
        self.calls >= 1
    }
}

#[test]
fn cancel_leaves_nothing_installed() {
    let stick = Stick::new();
    let big = vec![7u8; 1024 * 1024];
    let pack = stick.pack("gross", "1", &[("a.bin", &big)]);
    stick.publish(vec![], vec![pack]);
    let vc = stick.load();
    let mut progress = CancelAfter {
        calls: 0,
        seen_total: 0,
    };
    let err = stick
        .installer()
        .install_pack(&vc.location, &vc.catalog.packs[0], &mut progress)
        .unwrap_err();
    assert!(matches!(err, Error::Cancelled));
    assert_eq!(progress.seen_total, 1024 * 1024);
    assert!(stick.state().packs.is_empty());
    assert!(stick.downloads_empty());
}

#[test]
fn manifest_must_match_catalog() {
    let stick = Stick::new();
    let rel = "modules/falsch.tar.gz";
    let exe = executable_file_name("demo");
    write_tar_gz(
        &stick.dir.join(rel),
        &[
            (
                "module.toml",
                manifest("anderes-modul", "0.1.0").as_bytes(),
                0o644,
            ),
            (&exe, b"x", 0o755),
        ],
    );
    let module = stick.module_entry("0.1.0", rel);
    stick.publish(vec![module], vec![]);
    let vc = stick.load();
    let err = stick
        .installer()
        .install_module(&vc.location, &vc.catalog.modules[0], &mut NoProgress)
        .unwrap_err();
    assert!(matches!(err, Error::ManifestMismatch { .. }), "{err:?}");
    assert!(stick.state().modules.is_empty());
    assert!(stick.downloads_empty());
}

#[test]
fn missing_executable_is_rejected() {
    let stick = Stick::new();
    let rel = "modules/ohne-programm.tar.gz";
    write_tar_gz(
        &stick.dir.join(rel),
        &[(
            "module.toml",
            manifest(MODULE_ID, "0.1.0").as_bytes(),
            0o644,
        )],
    );
    let module = stick.module_entry("0.1.0", rel);
    stick.publish(vec![module], vec![]);
    let vc = stick.load();
    let err = stick
        .installer()
        .install_module(&vc.location, &vc.catalog.modules[0], &mut NoProgress)
        .unwrap_err();
    assert!(matches!(err, Error::ExecutableMissing { .. }), "{err:?}");
    assert!(stick.state().modules.is_empty());
}

#[test]
fn tar_with_path_traversal_is_rejected() {
    let stick = Stick::new();
    let rel = "modules/boese.tar.gz";
    let path = stick.dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    {
        let f = std::fs::File::create(&path).unwrap();
        let gz = flate2::write::GzEncoder::new(f, flate2::Compression::default());
        let mut b = tar::Builder::new(gz);
        let data = b"boese";
        let mut h = tar::Header::new_gnu();
        // Pfad roh setzen – `set_path` würde „..“ ablehnen.
        let name = b"../../entkommen.txt";
        h.as_gnu_mut().unwrap().name[..name.len()].copy_from_slice(name);
        h.set_size(data.len() as u64);
        h.set_mode(0o644);
        h.set_entry_type(tar::EntryType::Regular);
        h.set_cksum();
        b.append(&h, &data[..]).unwrap();
        b.into_inner().unwrap().finish().unwrap();
    }
    let module = stick.module_entry("0.1.0", rel);
    stick.publish(vec![module], vec![]);
    let vc = stick.load();
    let err = stick
        .installer()
        .install_module(&vc.location, &vc.catalog.modules[0], &mut NoProgress)
        .unwrap_err();
    assert!(matches!(err, Error::ArchiveInvalid { .. }), "{err:?}");
    assert!(!stick.data.root().join("entkommen.txt").exists());
    assert!(!stick.data.downloads_dir().join("../entkommen.txt").exists());
    assert!(stick.state().modules.is_empty());
}

#[test]
fn tar_with_symlink_is_rejected() {
    let stick = Stick::new();
    let rel = "modules/link.tar.gz";
    let path = stick.dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    {
        let f = std::fs::File::create(&path).unwrap();
        let gz = flate2::write::GzEncoder::new(f, flate2::Compression::default());
        let mut b = tar::Builder::new(gz);
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        h.set_mode(0o777);
        b.append_link(&mut h, "demo", "/bin/sh").unwrap();
        b.into_inner().unwrap().finish().unwrap();
    }
    let module = stick.module_entry("0.1.0", rel);
    stick.publish(vec![module], vec![]);
    let vc = stick.load();
    let err = stick
        .installer()
        .install_module(&vc.location, &vc.catalog.modules[0], &mut NoProgress)
        .unwrap_err();
    assert!(matches!(err, Error::ArchiveInvalid { .. }), "{err:?}");
}

#[test]
fn launcher_too_old_and_unknown_platform() {
    let stick = Stick::new();
    let mut module = stick.module_tar("0.1.0");
    module.min_launcher = Some("9.0.0".into());
    let inst = stick.installer();
    assert!(matches!(
        inst.check_module(&module),
        Err(Error::LauncherTooOld { .. })
    ));
    module.min_launcher = None;
    let only = module.builds.values().next().unwrap().clone();
    module.builds = BTreeMap::from([("amiga-68k".to_string(), only)]);
    assert!(matches!(
        inst.check_module(&module),
        Err(Error::NoBuildForPlatform { .. })
    ));
}

#[test]
fn verified_catalog_is_cached() {
    let stick = Stick::new();
    let pack = stick.pack("p", "1", &[("a.txt", b"a")]);
    stick.publish(vec![], vec![pack]);
    let vc = stick.load();
    cache::store(&stick.data, &vc).unwrap();
    // Stick „abgezogen“: Kopie ist weiterhin lesbar und geprüft.
    std::fs::remove_file(stick.dir.join(CATALOG_FILE)).unwrap();
    let trusted = [stick.key.verifying_key()];
    let cached = cache::load(&stick.data, &vc.location, &trusted).unwrap();
    assert_eq!(cached.catalog, vc.catalog);
    // Mit fremdem Schlüssel wird auch die Kopie abgelehnt.
    let other = signature::generate_signing_key().unwrap();
    assert!(cache::load(&stick.data, &vc.location, &[other.verifying_key()]).is_err());
}

/// Sprachpakete des Übersetzers: Dateien mit UUID-Namen im fremden Speicher,
/// Name auf der Platte aus `#datei=`; das Modul nennt keine Endungen
/// (`accepts_packs = []`) und bekommt alle Dateien seiner Pakete als `--pack`.
#[test]
fn pack_file_names_from_fragment_reach_the_module() {
    let stick = Stick::new();
    let rel = format!("modules/{MODULE_ID}-0.1.0.tar.gz");
    let exe = executable_file_name("demo");
    let manifest = format!(
        "id = \"{MODULE_ID}\"\nversion = \"0.1.0\"\nexecutable = \"demo\"\naccepts_packs = []\nneeds_packs = false\ndata_dir = true\n"
    );
    write_tar_gz(
        &stick.dir.join(&rel),
        &[
            ("module.toml", manifest.as_bytes(), 0o644),
            (&exe, b"#!/bin/sh\n", 0o755),
        ],
    );
    let module = stick.module_entry("0.1.0", &rel);
    let mut pack = stick.pack(
        "uebersetzer-de",
        "3.0",
        &[
            ("87ba9213-f69e-4e31-9251-aa2e297d1f26.zst", b"lex"),
            ("172680a0-ffd1-4c00-8b35-216898c4f462.zst", b"modell"),
        ],
    );
    pack.files[0].url += "#datei=de-en.lex.50.50.deen.s2t.bin.zst";
    pack.files[1].url += "#datei=de-en.model.deen.intgemm.alphas.bin.zst";
    stick.publish(vec![module], vec![pack]);

    let vc = stick.load();
    let inst = stick.installer();
    inst.install_module(&vc.location, &vc.catalog.modules[0], &mut NoProgress)
        .unwrap();
    let p = inst
        .install_pack(&vc.location, &vc.catalog.packs[0], &mut NoProgress)
        .unwrap();
    assert_eq!(
        p.files,
        [
            "de-en.lex.50.50.deen.s2t.bin.zst",
            "de-en.model.deen.intgemm.alphas.bin.zst"
        ]
    );
    let pdir = stick.data.pack_dir("uebersetzer-de", "3.0").unwrap();
    assert_eq!(
        std::fs::read(pdir.join("de-en.model.deen.intgemm.alphas.bin.zst")).unwrap(),
        b"modell"
    );

    let state = stick.state();
    let m = &state.modules[MODULE_ID];
    let packs: Vec<_> = state.packs.values().collect();
    assert!(funkloch_core::launch::can_start(m, packs.iter().copied()));
    let plan = funkloch_core::launch::plan(
        &stick.data,
        m,
        &packs,
        "de",
        funkloch_core::launch::Bind::Localhost,
    )
    .unwrap();
    let args: Vec<String> = plan
        .args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let pack_args: Vec<&String> = args
        .iter()
        .zip(args.iter().skip(1))
        .filter(|(a, _)| *a == "--pack")
        .map(|(_, v)| v)
        .collect();
    assert_eq!(pack_args.len(), 2);
    assert!(pack_args[1].ends_with("de-en.model.deen.intgemm.alphas.bin.zst"));
    assert!(args.contains(&"--daten".to_string()));
}
