//! Freigabe im Heimnetz über das Modul `funkloch-freigabe` (docs/freigabe.md).
//!
//! Die Freigabe ist ein Reverse-Proxy: Sie lauscht im Heimnetz und reicht
//! `/<pfad>/…` an die laufenden Module auf `127.0.0.1` weiter. Dafür:
//!
//! 1. Module mit Freigabe-Angabe ([`share_spec`]) startet der Launcher **immer**
//!    mit `--base-path /<pfad>` ([`base_path`]) – auch wenn die Freigabe aus ist.
//!    So lässt sie sich zuschalten, ohne die Module neu zu starten.
//! 2. [`select`] wählt aus den laufenden Modulen die freizugebenden aus
//!    (schreibende nur mit Zugangscode, jeder Pfad nur einmal).
//! 3. [`plan`] baut die Befehlszeile der Freigabe (`--dienst …`, `--port`,
//!    `--ordner`; der Zugangscode geht ab Freigabe 0.1.1 über die Umgebungsvariable
//!    [`CODE_ENV`], davor über `--code`). Ändert sich die Liste, startet der Launcher die
//!    Freigabe mit derselben Befehlszeile bis auf die Dienste neu.

use std::ffi::OsString;

use crate::error::{Error, Result};
use crate::launch::{EnvVars, LaunchPlan};
use crate::manifest::{ModuleManifest, ShareSpec};
use crate::names::compare_versions;
use crate::paths::DataDir;
use crate::platform::executable_file_name;
use crate::state::{InstalledModule, ShareSettings};

/// Modul-ID der Freigabe.
pub const SHARE_MODULE: &str = "funkloch-freigabe";

/// Umgebungsvariable, über die die Freigabe den Zugangscode bekommt (ab 0.1.1).
/// So steht der Code nicht in der Befehlszeile, die andere Benutzer des
/// Rechners in der Prozessliste sehen könnten.
pub const CODE_ENV: &str = "FUNKLOCH_FREIGABE_CODE";

/// Erste Version der Freigabe, die [`CODE_ENV`] liest. Ältere kennen nur `--code`.
const CODE_ENV_SINCE: &str = "0.1.1";

/// Erste Version der Freigabe, die `--schreibend` kennt und schreibende Module
/// ohne Zugangscode nur lesend durchlässt. Eine ältere bekommt sie ohne Code
/// gar nicht erst (siehe [`select`]).
const NUR_LESEN_SEIT: &str = "0.1.3";

/// Kann diese Version der Freigabe schreibende Module nur lesend freigeben?
pub fn kann_nur_lesen(version: &str) -> bool {
    compare_versions(version, NUR_LESEN_SEIT).is_ge()
}

/// Standard-Port der Freigabe.
pub const DEFAULT_PORT: u16 = 8080;

/// Pfadsegmente, die die Freigabe selbst benutzt (oder benutzen wird) und die
/// kein Modul bekommen darf. Die Freigabe reserviert außerdem `favicon.ico`,
/// `robots.txt` und `_freigabe` – die sind wegen `.` bzw. `_` ohnehin ungültig.
pub const RESERVED_PATHS: &[&str] = &["dateien", "health", "anmelden"];

/// Eingebaute Vorgaben für Module, die ohne `[freigabe]` ausgeliefert wurden:
/// (Modul-ID, Pfad, Anzeigename, Mindestversion).
///
/// Die Mindestversion stellt sicher, dass das Modul mit `--base-path` Pfade
/// **mit und ohne** Präfix annimmt – sonst funktionierte „Im Browser öffnen“
/// (Adresse ohne Präfix, Links mit Präfix) nicht mehr. Die Karte kann das seit
/// Einführung von `--base-path` (0.2.0); Wiki-Testbuilds 0.2.0 konnten es noch
/// nicht – für das Wiki gilt die Vorgabe deshalb erst ab 0.2.1. Ein Wiki mit
/// `[freigabe]` in `module.toml` wird unabhängig von der Version freigegeben.
const BUILTIN: &[(&str, &str, &str, &str)] = &[
    ("funkloch-wiki", "wiki", "Funkloch Wiki", "0.2.1"),
    ("funkloch-karte", "karte", "Funkloch Karte", "0.2.0"),
];

/// Prüft ein Pfadsegment: `a–z`, `0–9`, `-`, nicht am Anfang `-`, höchstens
/// 40 Zeichen, nicht reserviert ([`RESERVED_PATHS`]).
pub fn validate_share_path(pfad: &str) -> Result<()> {
    let ok = !pfad.is_empty()
        && pfad.len() <= 40
        && pfad
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !pfad.starts_with('-')
        && !RESERVED_PATHS.contains(&pfad);
    if ok {
        Ok(())
    } else {
        Err(Error::InvalidName {
            value: pfad.to_string(),
        })
    }
}

/// Prüft einen Anzeigenamen: nicht leer, höchstens 80 Zeichen, keine Steuerzeichen.
pub fn validate_share_name(name: &str) -> Result<()> {
    let ok = !name.trim().is_empty()
        && name.chars().count() <= 80
        && !name.chars().any(char::is_control);
    if ok {
        Ok(())
    } else {
        Err(Error::InvalidName {
            value: name.to_string(),
        })
    }
}

/// Eingebaute Vorgabe für ein Modul ohne `[freigabe]` (siehe [`BUILTIN`]).
pub fn builtin_spec(id: &str, version: &str) -> Option<ShareSpec> {
    BUILTIN
        .iter()
        .find(|(m, ..)| *m == id)
        .filter(|(.., min)| compare_versions(version, min).is_ge())
        .map(|(_, pfad, name, _)| ShareSpec {
            pfad: (*pfad).to_string(),
            name: (*name).to_string(),
            schreibt: false,
        })
}

/// Gibt es für dieses Modul eine eingebaute Vorgabe (unabhängig von der Version)?
pub fn has_builtin(id: &str) -> bool {
    BUILTIN.iter().any(|(m, ..)| *m == id)
}

/// Freigabe-Angabe eines Moduls: der Abschnitt `[freigabe]` oder die
/// eingebaute Vorgabe. Die Freigabe selbst wird nie freigegeben.
pub fn share_spec(manifest: &ModuleManifest) -> Option<ShareSpec> {
    if manifest.id == SHARE_MODULE {
        return None;
    }
    manifest
        .freigabe
        .clone()
        .or_else(|| builtin_spec(&manifest.id, &manifest.version))
}

/// Wie [`share_spec`], für ein installiertes Modul: liest dessen `module.toml`.
/// Ist sie nicht lesbar, gilt die eingebaute Vorgabe.
pub fn installed_share_spec(data: &DataDir, module: &InstalledModule) -> Option<ShareSpec> {
    if module.id == SHARE_MODULE {
        return None;
    }
    let manifest = data
        .module_dir(&module.id, &module.version)
        .and_then(|dir| ModuleManifest::load(&dir));
    match manifest {
        Ok(m) => share_spec(&m),
        Err(_) => builtin_spec(&module.id, &module.version),
    }
}

/// `--base-path` für ein Modul mit Freigabe-Angabe, z. B. `/wiki`.
pub fn base_path(spec: &ShareSpec) -> String {
    format!("/{}", spec.pfad)
}

/// Ein laufendes Modul, das freigegeben wird.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    /// Angabe aus `module.toml` (oder eingebaute Vorgabe).
    pub spec: ShareSpec,
    /// Adresse aus der `ready`-Zeile, z. B. `http://127.0.0.1:53412/`.
    pub url: String,
}

impl Service {
    /// Wert für `--dienst`: `<pfad>=<name>=<adresse>`.
    pub fn arg(&self) -> String {
        format!("{}={}={}", self.spec.pfad, self.spec.name, self.url)
    }
}

/// Warum ein laufendes Modul nicht freigegeben wird.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// Es ändert Daten, und es ist kein Zugangscode gesetzt.
    WritesWithoutCode(ShareSpec),
    /// Ein anderes Modul hat denselben Pfad schon.
    DuplicatePath(ShareSpec),
}

/// Wählt aus laufenden Modulen (in dieser Reihenfolge) die freizugebenden:
/// schreibende mit Zugangscode, ohne ihn nur dann, wenn die Freigabe sie nur
/// lesend durchlassen kann (`nur_lesen`, siehe [`kann_nur_lesen`]); kommt ein
/// Pfad doppelt vor, gewinnt der erste.
pub fn select(running: Vec<Service>, code_set: bool, nur_lesen: bool) -> (Vec<Service>, Vec<Held>) {
    let mut out: Vec<Service> = Vec::new();
    let mut held = Vec::new();
    for s in running {
        if s.spec.schreibt && !code_set && !nur_lesen {
            held.push(Held::WritesWithoutCode(s.spec));
        } else if out.iter().any(|o| o.spec.pfad == s.spec.pfad) {
            held.push(Held::DuplicatePath(s.spec));
        } else {
            out.push(s);
        }
    }
    (out, held)
}

/// Befehlszeile der Freigabe:
/// `funkloch-freigabe --bind 0.0.0.0 --port <port> --lang <sprache>
/// [--dienst <pfad>=<name>=<adresse>]… [--schreibend <pfad>]… [--ordner <pfad>]`. Der Zugangscode
/// steht in der Umgebung des Prozesses ([`CODE_ENV`]); nur eine installierte
/// Freigabe vor 0.1.1 bekommt ihn noch als `--code <text>`.
///
/// Achtung: Der Zugangscode darf nirgends ausgegeben oder protokolliert werden
/// (`EnvVars` zeigt in `Debug` nur Namen; bei `--code` enthält `args` ihn).
pub fn plan(
    data: &DataDir,
    module: &InstalledModule,
    settings: &ShareSettings,
    services: &[Service],
    lang: &str,
) -> Result<LaunchPlan> {
    let dir = data.module_dir(&module.id, &module.version)?;
    let program = dir.join(executable_file_name(&module.executable));
    let via_env = compare_versions(&module.version, CODE_ENV_SINCE).is_ge();
    let mut env = EnvVars::default();
    if let Some(code) = settings.code().filter(|_| via_env) {
        env.set(CODE_ENV, code);
    }
    Ok(LaunchPlan {
        module: module.id.clone(),
        program,
        args: args(
            settings,
            services,
            lang,
            !via_env,
            kann_nur_lesen(&module.version),
        ),
        working_dir: dir,
        env,
    })
}

/// Nur die Argumente von [`plan`]. `code_arg`: den Zugangscode als `--code`
/// anhängen (nur für Freigaben vor 0.1.1). `schreibend_arg`: schreibende
/// Module mit `--schreibend` kennzeichnen (ab [`NUR_LESEN_SEIT`]); ohne
/// Zugangscode lässt die Freigabe dort von anderen Geräten nur Lesen zu.
pub fn args(
    settings: &ShareSettings,
    services: &[Service],
    lang: &str,
    code_arg: bool,
    schreibend_arg: bool,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![
        "--bind".into(),
        "0.0.0.0".into(),
        "--port".into(),
        settings.port.to_string().into(),
        "--lang".into(),
        lang.into(),
    ];
    for s in services {
        args.push("--dienst".into());
        args.push(s.arg().into());
    }
    for s in services
        .iter()
        .filter(|s| schreibend_arg && s.spec.schreibt)
    {
        args.push("--schreibend".into());
        args.push(s.spec.pfad.clone().into());
    }
    if let Some(dir) = &settings.ordner {
        args.push("--ordner".into());
        args.push(dir.clone().into_os_string());
    }
    if let Some(code) = settings.code().filter(|_| code_arg) {
        args.push("--code".into());
        args.push(code.into());
    }
    args
}

/// Ist der Port im Heimnetz frei? (Kurz binden und wieder freigeben.)
pub fn port_available(port: u16) -> bool {
    std::net::TcpListener::bind(("0.0.0.0", port)).is_ok()
}

/// Ein gerade freier Port (vom System gewählt).
pub fn free_port() -> Option<u16> {
    std::net::TcpListener::bind(("0.0.0.0", 0))
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(pfad: &str, schreibt: bool) -> ShareSpec {
        ShareSpec {
            pfad: pfad.into(),
            name: format!("Funkloch {pfad}"),
            schreibt,
        }
    }

    fn manifest(id: &str, version: &str, freigabe: Option<ShareSpec>) -> ModuleManifest {
        ModuleManifest {
            id: id.into(),
            version: version.into(),
            executable: id.into(),
            accepts_packs: Vec::new(),
            needs_packs: true,
            data_dir: false,
            suche: false,
            freigabe,
            uses: Vec::new(),
        }
    }

    #[test]
    fn path_validation() {
        for ok in ["wiki", "karte", "a", "notizen-2", "0"] {
            assert!(validate_share_path(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "Wiki",
            "-x",
            "a/b",
            "..",
            "a b",
            "dateien",
            "health",
            "anmelden",
            "_freigabe",
            "favicon.ico",
            "ä",
        ] {
            assert!(validate_share_path(bad).is_err(), "{bad}");
        }
        assert!(validate_share_path(&"a".repeat(41)).is_err());
        assert!(validate_share_name("Funkloch Wiki = gut").is_ok());
        assert!(validate_share_name(" ").is_err());
        assert!(validate_share_name(&"x".repeat(81)).is_err());
    }

    #[test]
    fn section_or_builtin_default() {
        // Abschnitt gewinnt.
        let own = spec("lexikon", false);
        assert_eq!(
            share_spec(&manifest("funkloch-wiki", "0.1.0", Some(own.clone()))),
            Some(own)
        );
        // Ohne Abschnitt: eingebaute Vorgaben mit Mindestversion.
        let karte = share_spec(&manifest("funkloch-karte", "0.2.0", None)).unwrap();
        assert_eq!(
            (karte.pfad.as_str(), karte.name.as_str()),
            ("karte", "Funkloch Karte")
        );
        assert!(share_spec(&manifest("funkloch-karte", "0.1.9", None)).is_none());
        let wiki = share_spec(&manifest("funkloch-wiki", "0.2.1", None)).unwrap();
        assert_eq!(
            (wiki.pfad.as_str(), wiki.name.as_str()),
            ("wiki", "Funkloch Wiki")
        );
        assert!(share_spec(&manifest("funkloch-wiki", "0.2.0", None)).is_none());
        assert!(share_spec(&manifest("funkloch-wiki", "0.2.0.3", None)).is_none());
        // Unbekannte Module ohne Abschnitt und die Freigabe selbst: nie.
        assert!(share_spec(&manifest("funkloch-ki", "9.0.0", None)).is_none());
        assert!(has_builtin("funkloch-wiki") && !has_builtin("funkloch-ki"));
        assert!(share_spec(&manifest(SHARE_MODULE, "0.1.0", Some(spec("x", false)))).is_none());
        assert_eq!(base_path(&spec("wiki", false)), "/wiki");
    }

    #[test]
    fn writing_modules_need_a_code_and_paths_are_unique() {
        let svc = |p: &str, w: bool, port: u16| Service {
            spec: spec(p, w),
            url: format!("http://127.0.0.1:{port}/"),
        };
        let running = vec![
            svc("wiki", false, 1),
            svc("notizen", true, 2),
            svc("wiki", false, 3),
        ];
        let (out, held) = select(running.clone(), false, false);
        assert_eq!(out, vec![svc("wiki", false, 1)]);
        assert_eq!(
            held,
            vec![
                Held::WritesWithoutCode(spec("notizen", true)),
                Held::DuplicatePath(spec("wiki", false)),
            ]
        );
        let (out, held) = select(running.clone(), true, false);
        assert_eq!((out.len(), held.len()), (2, 1));
        // Kann die Freigabe nur lesend durchlassen, bleibt Notizen auch ohne Code dabei.
        let (out, held) = select(running, false, true);
        assert_eq!(out.len(), 2);
        assert_eq!(held.len(), 1);
    }

    #[test]
    fn share_command_line() {
        let services = vec![
            Service {
                spec: spec("wiki", false),
                url: "http://127.0.0.1:53412/".into(),
            },
            Service {
                spec: ShareSpec {
                    pfad: "karte".into(),
                    name: "Funkloch Karte".into(),
                    schreibt: false,
                },
                url: "http://127.0.0.1:53413/".into(),
            },
        ];
        let mut settings = ShareSettings::default();
        let a: Vec<String> = args(&settings, &services, "de", false, false)
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            a,
            [
                "--bind",
                "0.0.0.0",
                "--port",
                "8080",
                "--lang",
                "de",
                "--dienst",
                "wiki=Funkloch wiki=http://127.0.0.1:53412/",
                "--dienst",
                "karte=Funkloch Karte=http://127.0.0.1:53413/",
            ]
        );
        settings.port = 9000;
        settings.code = Some("  geheim  ".into());
        settings.ordner = Some("/srv/dateien".into());
        let a: Vec<String> = args(&settings, &[], "de", true, false)
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            a,
            [
                "--bind",
                "0.0.0.0",
                "--port",
                "9000",
                "--lang",
                "de",
                "--ordner",
                "/srv/dateien",
                "--code",
                "geheim",
            ]
        );
        // Leerer Code = offen.
        settings.code = Some("   ".into());
        assert!(!args(&settings, &[], "de", true, false)
            .iter()
            .any(|a| a == "--code"));
    }

    #[test]
    fn writing_services_are_marked_for_new_share_versions() {
        let services = vec![
            Service {
                spec: spec("wiki", false),
                url: "http://127.0.0.1:1/".into(),
            },
            Service {
                spec: spec("notizen", true),
                url: "http://127.0.0.1:2/".into(),
            },
        ];
        let settings = ShareSettings::default();
        let a: Vec<String> = args(&settings, &services, "de", false, true)
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let i = a.iter().position(|x| x == "--schreibend").unwrap();
        assert_eq!(a[i + 1], "notizen");
        assert_eq!(a.iter().filter(|x| *x == "--schreibend").count(), 1);
        // Ältere Freigaben kennen die Option nicht.
        assert!(!args(&settings, &services, "de", false, false)
            .iter()
            .any(|a| a == "--schreibend"));
        assert!(kann_nur_lesen("0.1.3") && kann_nur_lesen("0.2.0"));
        assert!(!kann_nur_lesen("0.1.2"));
    }

    #[test]
    fn code_goes_through_env_from_0_1_1() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path()).unwrap();
        let module = |version: &str| InstalledModule {
            id: SHARE_MODULE.into(),
            version: version.into(),
            name: Default::default(),
            platform: "p".into(),
            executable: SHARE_MODULE.into(),
            accepts_packs: Vec::new(),
            needs_packs: false,
            data_dir: false,
            installed_at: 0,
        };
        let mut settings = ShareSettings {
            code: Some(" geheim ".into()),
            ..Default::default()
        };
        let has_code_arg = |p: &LaunchPlan| p.args.iter().any(|a| a == "--code" || a == "geheim");
        for v in ["0.1.1", "0.1.1.3", "0.2.0"] {
            let p = plan(&data, &module(v), &settings, &[], "de").unwrap();
            assert!(!has_code_arg(&p), "{v}");
            let env: Vec<_> = p.env.iter().collect();
            assert_eq!(env.len(), 1);
            assert_eq!(env[0].0, CODE_ENV);
            assert_eq!(env[0].1, "geheim");
            assert!(!format!("{p:?}").contains("geheim"));
        }
        // Ältere Freigabe: weiter --code, keine Umgebungsvariable.
        let p = plan(&data, &module("0.1.0"), &settings, &[], "de").unwrap();
        assert!(has_code_arg(&p) && p.env.is_empty());
        // Eine Code-Änderung ist am Plan erkennbar (Befehlszeile + Umgebung) …
        let before = plan(&data, &module("0.1.1"), &settings, &[], "de").unwrap();
        settings.code = Some("anders".into());
        let after = plan(&data, &module("0.1.1"), &settings, &[], "de").unwrap();
        assert_eq!(before.args, after.args);
        assert_ne!(before.env, after.env);
        // … und ohne Code gibt es keine Variable.
        settings.code = None;
        let none = plan(&data, &module("0.1.1"), &settings, &[], "de").unwrap();
        assert!(none.env.is_empty());
    }

    #[test]
    fn free_port_is_available() {
        let p = free_port().unwrap();
        assert!(p > 0);
        let held = std::net::TcpListener::bind(("0.0.0.0", 0)).unwrap();
        assert!(!port_available(held.local_addr().unwrap().port()));
    }
}
