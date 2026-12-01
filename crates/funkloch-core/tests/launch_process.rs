//! Modulstart gegen ein Test-Modul (`examples/fake_module.rs`):
//! ready-Zeile, Zeitlimit, Absturz mit Fehlerausgabe, Beenden.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use funkloch_core::launch::{start, LaunchPlan};
use funkloch_core::Error;

/// Das Example liegt in `target/<profil>/examples/` – je nach Cargo-Version
/// ein bis vier Ebenen über dem Testprogramm. Von dort aufwärts suchen.
fn fake_module() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let name = format!("fake_module{}", std::env::consts::EXE_SUFFIX);
    exe.ancestors()
        .skip(1)
        .take(6)
        .map(|d| d.join("examples").join(&name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("{name} fehlt – `cargo test` baut die Examples mit"))
}

fn plan(mode: &str) -> LaunchPlan {
    // Modus über ein kleines Startskript wäre plattformabhängig; deshalb über
    // die Umgebung des Testprozesses (wird vererbt).
    std::env::set_var("FAKE_MODE", mode);
    LaunchPlan {
        module: "fake".into(),
        program: fake_module(),
        args: vec!["--port".into(), "0".into()],
        working_dir: std::env::temp_dir(),
        env: Default::default(),
    }
}

// Die Tests ändern eine Umgebungsvariable → nacheinander in einem Test.
#[test]
fn module_lifecycle() {
    // 1. Normal: ready-Zeile wird gefunden (auch nach einer anderen Zeile).
    let mut p = start(&plan("ready"), Duration::from_secs(10)).unwrap();
    assert_eq!(p.url(), "http://127.0.0.1:4711/");
    assert!(p.is_running());
    let t = Instant::now();
    p.stop();
    assert!(!p.is_running());
    assert!(
        t.elapsed() < Duration::from_secs(2),
        "stdin schließen genügt"
    );

    // 2. Meldet sich nie → Zeitlimit, Prozess wird beendet.
    let t = Instant::now();
    let err = start(&plan("silent"), Duration::from_millis(800)).unwrap_err();
    assert!(matches!(err, Error::ModuleNotReady { .. }), "{err}");
    assert!(t.elapsed() < Duration::from_secs(6));

    // 3. Absturz → Fehler mit stderr-Auszug.
    let err = start(&plan("crash"), Duration::from_secs(10)).unwrap_err();
    match &err {
        Error::ModuleExited { log, .. } => {
            assert!(log.contains("kann Archiv nicht öffnen"), "{log}")
        }
        other => panic!("{other}"),
    }
    assert_eq!(err.key(), "error-module-exited");

    // 4. Ignoriert stdin → wird nach der Gnadenfrist hart beendet.
    let mut p = start(&plan("stubborn"), Duration::from_secs(10)).unwrap();
    p.stop();
    assert!(!p.is_running());

    // 5. Programm fehlt.
    let mut missing = plan("ready");
    missing.program = std::env::temp_dir().join("gibt-es-nicht-funkloch");
    let err = start(&missing, Duration::from_secs(1)).unwrap_err();
    assert!(matches!(err, Error::ModuleStartFailed { .. }));

    // 6. Drop beendet ebenfalls.
    let p = start(&plan("ready"), Duration::from_secs(10)).unwrap();
    drop(p);
    std::env::remove_var("FAKE_MODE");
}

/// Wie der Launcher die Freigabe betreibt: Module mit `--base-path`, Freigabe
/// mit `--dienst …` auf festem Port; ändert sich die Liste, wird sie beendet und
/// mit derselben Befehlszeile bis auf die Dienste auf demselben Port neu gestartet.
#[test]
fn share_restart_on_same_port() {
    use funkloch_core::manifest::ShareSpec;
    use funkloch_core::share::{self, Service};
    use funkloch_core::state::ShareSettings;

    let with_mode = |mut args: Vec<std::ffi::OsString>| {
        args.extend(["--fake-mode".into(), "listen".into()]);
        LaunchPlan {
            module: "fake".into(),
            program: fake_module(),
            args,
            working_dir: std::env::temp_dir(),
            env: Default::default(),
        }
    };
    // Modul mit Pfadpräfix starten.
    let spec = ShareSpec {
        pfad: "wiki".into(),
        name: "Funkloch Wiki".into(),
        schreibt: false,
    };
    let module =
        with_mode(vec!["--port".into(), "0".into()]).with_base_path(&share::base_path(&spec));
    let mut wiki = start(&module, Duration::from_secs(10)).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    assert!(wiki.log().contains("--base-path /wiki"), "{}", wiki.log());

    // Freigabe mit einem Dienst auf festem Port.
    let settings = ShareSettings {
        port: share::free_port().unwrap(),
        ..ShareSettings::default()
    };
    let services = vec![Service {
        spec,
        url: wiki.url().to_string(),
    }];
    let first = with_mode(share::args(&settings, &services, "de", true, false));
    let mut freigabe = start(&first, Duration::from_secs(10)).unwrap();
    let port = settings.port;
    assert_eq!(freigabe.url(), format!("http://127.0.0.1:{port}/"));
    assert_eq!(
        freigabe.addresses(),
        [format!("http://192.168.1.2:{port}/")]
    );
    std::thread::sleep(Duration::from_millis(100));
    assert!(freigabe
        .log()
        .contains(&format!("--dienst wiki=Funkloch Wiki={}", wiki.url())));

    // Ein zweiter Start auf demselben Port scheitert verständlich.
    let err = start(&first, Duration::from_secs(10)).unwrap_err();
    match &err {
        Error::ModuleExited { log, .. } => assert!(log.contains("belegt"), "{log}"),
        other => panic!("{other}"),
    }

    // Dienstliste ändert sich (Modul beendet) → beenden, neu starten, gleicher Port.
    wiki.stop();
    let second = with_mode(share::args(&settings, &[], "de", true, false));
    assert_ne!(first.args, second.args);
    freigabe.stop();
    let mut freigabe = start(&second, Duration::from_secs(10)).unwrap();
    assert_eq!(freigabe.url(), format!("http://127.0.0.1:{port}/"));
    std::thread::sleep(Duration::from_millis(100));
    assert!(!freigabe.log().contains("--dienst"), "{}", freigabe.log());
    freigabe.stop();
}
