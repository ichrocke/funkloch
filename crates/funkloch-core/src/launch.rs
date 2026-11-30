//! Vorbereitung für den Start von Modulen (FUNKLOCH.md §6, umgesetzt in M2).
//!
//! Hier wird nur die Befehlszeile zusammengestellt; das Starten des Prozesses,
//! das Lesen der `ready`-Zeile und das Beenden folgen in Meilenstein M2.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::error::Result;
use crate::paths::DataDir;
use crate::platform::executable_file_name;
use crate::state::{InstalledModule, InstalledPack};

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

/// Fertige Befehlszeile zum Start eines Moduls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    /// Pfad des Programms.
    pub program: PathBuf,
    /// Argumente.
    pub args: Vec<OsString>,
    /// Arbeitsordner (Modulordner).
    pub working_dir: PathBuf,
}

/// Stellt die Befehlszeile laut §6 zusammen:
/// `<exe> --bind 127.0.0.1 --port 0 --pack <pfad> … --lang de`.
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
    for p in packs.iter().filter(|p| p.module == module.id) {
        let pack_dir = data.pack_dir(&p.id, &p.version)?;
        for f in &p.files {
            args.push("--pack".into());
            args.push(pack_dir.join(f).into_os_string());
        }
    }
    args.push("--lang".into());
    args.push(lang.into());
    Ok(LaunchPlan {
        program,
        args,
        working_dir: dir,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_command_line() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path()).unwrap();
        let module = InstalledModule {
            id: "funkloch-wiki".into(),
            version: "0.1.0".into(),
            name: Default::default(),
            platform: "linux-x86_64".into(),
            executable: "funkloch-wiki".into(),
            accepts_packs: vec!["zim".into()],
            installed_at: 0,
        };
        let pack = InstalledPack {
            id: "wikipedia-de-mini".into(),
            version: "2026-11".into(),
            module: "funkloch-wiki".into(),
            name: Default::default(),
            files: vec!["a.zim".into()],
            language: None,
            license: "CC BY-SA 4.0".into(),
            source: None,
            attribution: None,
            installed_at: 0,
        };
        let other = InstalledPack {
            id: "karte".into(),
            module: "funkloch-karte".into(),
            ..pack.clone()
        };
        let plan = plan(&data, &module, &[&pack, &other], "de", Bind::Localhost).unwrap();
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
    }
}
