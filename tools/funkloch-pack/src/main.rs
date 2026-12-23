//! `funkloch-pack` – Werkzeug für Katalog-Pflegende.
//!
//! - `keygen`: Schlüsselpaar erzeugen
//! - `sign`:   `catalog.json` signieren → `catalog.json.sig`
//! - `verify`: Signatur prüfen
//! - `hash`:   SHA-256 und Größe einer Datei ausgeben
//! - `theme-css`: aus `design/theme.toml` den Inhalt von `site/theme.css` ausgeben
//! - `launcher`: aus fertigen Launcher-Archiven (`funkloch-<plattform>.tar.gz|zip`)
//!   einen Katalog erzeugen bzw. dessen `launcher`-Eintrag aktualisieren
//! - `module`: Modul-Archive (`<modul>-<plattform>.tar.gz|zip`, mit `module.toml`)
//!   prüfen und als Moduleintrag in einen Katalog schreiben
//! - `packs`: Paketeinträge aus einer Vorlage (z. B. `catalog/catalog.base.json`)
//!   in einen Katalog übernehmen; relative Dateiadressen (z. B. die Stimmen von
//!   Funkloch Sprache, die als Dateien des Releases erscheinen) mit `--base-url`
//!   zu absoluten machen
//! - `stick`: USB-Stick-Ordner schreiben (geprüfter Katalog, Programme für alle
//!   Plattformen, Inhalte, Launcher-Archive; siehe `docs/stick.md`) – dieselbe
//!   Funktion wie „Auf USB-Stick weitergeben …“ im Launcher
//! - `zim`: aus einem Ordner mit Markdown-Seiten (z. B. `inhalte/notfall/`) ein
//!   ZIM-Archiv für Funkloch Wiki bauen, auf Wunsch mit Druckfassung (HTML für
//!   ein PDF); siehe `docs/notfall.md`
//!
//! Meldungen kommen aus `i18n/de.ftl`; die Hilfetexte von `--help` stehen
//! (wie bei clap üblich) direkt im Code.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use funkloch_core::catalog::{Catalog, FileRef, LauncherEntry, ModuleEntry, SIGNATURE_FILE};
use funkloch_core::i18n::{Arg, Localizer};
use funkloch_core::platform::VULKAN_SUFFIX;
use funkloch_core::{install, signature, trusted_keys, Error};

mod inhaltspaket;

/// Sichere Markdown-Darstellung aus Funkloch Notizen (dieselbe Datei, damit
/// beide gleich rendern; sie braucht nur `crate::texte::html`).
#[path = "../../../crates/funkloch-notizen/src/markdown.rs"]
mod markdown;

/// Für `markdown`: Text für HTML maskieren (wie `funkloch-notizen`).
mod texte {
    pub fn html(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for c in s.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                '\'' => out.push_str("&#39;"),
                c => out.push(c),
            }
        }
        out
    }
}

const FTL_DE: &str = include_str!("../../../i18n/de.ftl");

/// Umgebungsvariable, aus der `sign` den geheimen Schlüssel liest, wenn
/// `--key` fehlt (z. B. im Release-Workflow aus einem GitHub-Secret).
const SIGNING_KEY_ENV: &str = "FUNKLOCH_SIGNING_KEY";

/// Plattform-Kennungen, die `launcher` in Archivnamen erkennt.
const PLATFORMS: &[&str] = &[
    "linux-x86_64",
    "linux-aarch64",
    "macos-universal",
    "macos-x86_64",
    "macos-aarch64",
    "windows-x86_64",
    "windows-aarch64",
];

/// Plattformen, für die ein Modul zusätzlich eine Vulkan-Variante
/// `<kennung>-vulkan` anbieten darf (wie `catalog/schema.json`).
const VULKAN_PLATFORMS: &[&str] = &["linux-x86_64", "linux-aarch64", "windows-x86_64"];

/// Werkzeug für Funkloch-Kataloge: Schlüssel, Signaturen, Prüfsummen.
#[derive(Parser, Debug)]
#[command(name = "funkloch-pack", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Erzeugt ein neues Schlüsselpaar (geheimen Schlüssel NIE ins Repository legen).
    Keygen {
        /// Datei für den geheimen Schlüssel.
        #[arg(long)]
        secret: PathBuf,
        /// Datei für den öffentlichen Schlüssel.
        #[arg(long)]
        public: PathBuf,
    },
    /// Signiert eine catalog.json (prüft sie vorher).
    ///
    /// Ohne --key wird der geheime Schlüssel aus der Umgebungsvariable
    /// FUNKLOCH_SIGNING_KEY gelesen (er wird nie ausgegeben).
    Sign {
        /// Datei mit dem geheimen Schlüssel (Standard: Umgebungsvariable FUNKLOCH_SIGNING_KEY).
        #[arg(long)]
        key: Option<PathBuf>,
        /// Die zu signierende catalog.json.
        catalog: PathBuf,
        /// Zieldatei der Signatur (Standard: catalog.json.sig daneben).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Prüft die Signatur einer catalog.json.
    Verify {
        /// Öffentlicher Schlüssel als Datei oder Text (Standard: eingebaute Schlüssel).
        #[arg(long)]
        public: Option<String>,
        /// Die zu prüfende catalog.json.
        catalog: PathBuf,
        /// Signaturdatei (Standard: catalog.json.sig daneben).
        #[arg(long)]
        sig: Option<PathBuf>,
    },
    /// Gibt SHA-256 und Größe einer Datei aus (für Katalogeinträge).
    Hash {
        /// Die Datei.
        file: PathBuf,
    },
    /// Gibt aus design/theme.toml den Inhalt von site/theme.css aus.
    ///
    /// Neu erzeugen: cargo run -p funkloch-pack -- theme-css design/theme.toml > site/theme.css
    ThemeCss {
        /// Die Design-Datei (design/theme.toml).
        file: PathBuf,
    },
    /// Erzeugt aus fertigen Launcher-Archiven einen Katalog (oder aktualisiert
    /// den launcher-Eintrag eines bestehenden Katalogs).
    ///
    /// Erkannte Namen: funkloch-<plattform>.tar.gz bzw. .zip, z. B.
    /// funkloch-linux-x86_64.tar.gz oder funkloch-windows-x86_64.zip.
    Launcher {
        /// Ordner mit den Archiven.
        #[arg(long)]
        dir: PathBuf,
        /// Version des Launchers (z. B. 0.2.0).
        #[arg(long)]
        version: String,
        /// Bestehender Katalog, dessen launcher-Eintrag ersetzt wird.
        #[arg(long)]
        catalog: Option<PathBuf>,
        /// Name eines neuen Katalogs.
        #[arg(long, default_value = "Funkloch")]
        name: String,
        /// Adresse, vor die die Archivnamen gesetzt werden (z. B.
        /// https://github.com/ichrocke/funkloch/releases/download/v0.2.0/).
        /// Ohne Angabe bleiben die Adressen relativ zur Katalogdatei.
        #[arg(long)]
        base_url: Option<String>,
        /// Zieldatei (catalog.json).
        #[arg(long)]
        out: PathBuf,
    },
    /// Nimmt fertige Modul-Archive in einen Katalog auf (ersetzt einen
    /// vorhandenen Eintrag mit derselben ID).
    ///
    /// Erkannte Namen: <id>-<plattform>.tar.gz bzw. .zip, z. B.
    /// funkloch-wiki-linux-x86_64.tar.gz. Jedes Archiv muss eine module.toml
    /// mit passender ID und Version und das Programm enthalten.
    Module {
        /// Ordner mit den Archiven.
        #[arg(long)]
        dir: PathBuf,
        /// Modul-ID (z. B. funkloch-wiki).
        #[arg(long)]
        id: String,
        /// Version (muss zu module.toml passen).
        #[arg(long)]
        version: String,
        /// Anzeigename (deutsch).
        #[arg(long)]
        name: String,
        /// Kurzbeschreibung (deutsch).
        #[arg(long, default_value = "")]
        description: String,
        /// Mindestens nötige Launcher-Version.
        #[arg(long)]
        min_launcher: Option<String>,
        /// Bestehender Katalog (sonst: neuer, leerer Katalog).
        #[arg(long)]
        catalog: Option<PathBuf>,
        /// Adresse, vor die die Archivnamen gesetzt werden.
        #[arg(long)]
        base_url: Option<String>,
        /// Zieldatei (catalog.json; darf gleich --catalog sein).
        #[arg(long)]
        out: PathBuf,
    },
    /// Übernimmt alle Paketeinträge aus einer Vorlage in einen Katalog
    /// (gleiche ID wird ersetzt, neue werden angehängt).
    Packs {
        /// Vorlage, z. B. catalog/catalog.base.json.
        #[arg(long)]
        template: PathBuf,
        /// Bestehender Katalog.
        #[arg(long)]
        catalog: PathBuf,
        /// Adresse, vor die relative Dateiadressen der Pakete gesetzt werden
        /// (wie bei `module`, z. B. …/releases/download/<tag>/). Ohne: bleiben relativ.
        #[arg(long)]
        base_url: Option<String>,
        /// Zieldatei (darf gleich --catalog sein).
        #[arg(long)]
        out: PathBuf,
    },
    /// Schreibt einen USB-Stick-Ordner, von dem andere Funkloch ohne Internet
    /// installieren: den geprüften Katalog unverändert samt Signatur, die
    /// gewählten Programme (für alle Plattformen im Katalog) und Inhalte als
    /// dateien/<sha256> und die Launcher-Archive nach „Funkloch installieren/“.
    ///
    /// Bricht es ab, setzt ein erneuter Aufruf fort; fertige Dateien werden
    /// nur geprüft. Fremde Dateien im Zielordner bleiben unberührt.
    Stick {
        /// Katalog: Ordner mit catalog.json und catalog.json.sig, die
        /// catalog.json selbst oder eine https-Adresse.
        #[arg(long)]
        katalog: String,
        /// Zielordner (z. B. der USB-Stick).
        #[arg(long)]
        ziel: PathBuf,
        /// Programme (Modul-IDs, durch Komma getrennt).
        #[arg(long = "programme", value_delimiter = ',')]
        programme: Vec<String>,
        /// Inhalte (Paket-IDs, durch Komma getrennt).
        #[arg(long, value_delimiter = ',')]
        inhalte: Vec<String>,
        /// Alle Programme des Katalogs.
        #[arg(long)]
        alle_programme: bool,
        /// Ohne die Launcher-Archive.
        #[arg(long)]
        ohne_launcher: bool,
        /// Datenverzeichnis, dessen installierte Inhalte statt eines Downloads
        /// verwendet werden (erneut gegen die SHA-256 geprüft).
        #[arg(long)]
        daten: Option<PathBuf>,
        /// Zusätzlicher öffentlicher Schlüssel (Datei oder Text), dem beim
        /// Prüfen des Katalogs vertraut wird (Standard: nur eingebaute).
        #[arg(long)]
        public: Option<String>,
    },
    /// Baut aus einem Ordner mit Markdown-Seiten (paket.toml, *.md, stil.css)
    /// ein ZIM-Archiv für Funkloch Wiki – reproduzierbar (gleiche Eingabe →
    /// gleiche Bytes). Beispiel:
    ///
    /// funkloch-pack zim --quelle inhalte/notfall --aus inhalte-ausgabe/notfall-de-2026-12.zim
    Zim {
        /// Quellordner mit paket.toml.
        #[arg(long)]
        quelle: PathBuf,
        /// Zieldatei (.zim).
        #[arg(long)]
        aus: PathBuf,
        /// Zusätzlich die Druckfassung (alle Seiten in einer HTML-Datei) schreiben.
        #[arg(long)]
        druck: Option<PathBuf>,
        /// Seitenzahlen der Teile für das Inhaltsverzeichnis der Druckfassung
        /// (durch Komma getrennt; ermittelt scripts/notfall-bauen.sh).
        #[arg(long)]
        druck_seiten: Option<String>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    // `zim` meldet sich direkt auf Deutsch (eigene Fehlertexte, kein Katalogbezug).
    if let Command::Zim {
        quelle,
        aus,
        druck,
        druck_seiten,
    } = &cli.command
    {
        return match inhaltspaket::befehl(quelle, aus, druck.as_deref(), druck_seiten.as_deref()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("Fehler: {e}");
                ExitCode::FAILURE
            }
        };
    }
    let loc = match Localizer::new("de", FTL_DE) {
        Ok(l) => l,
        Err(errs) => {
            eprintln!("i18n/de.ftl: {errs:?}");
            return ExitCode::FAILURE;
        }
    };
    match run(cli.command, &loc) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", loc.error(&e));
            // Die Übersetzung nennt den Grund nicht; für das Release-Protokoll
            // (z. B. fehlende normale Variante neben einer Vulkan-Variante).
            if let Error::CatalogInvalid { detail } = &e {
                eprintln!("({detail})");
            }
            ExitCode::FAILURE
        }
    }
}

fn default_sig_path(catalog: &Path) -> PathBuf {
    catalog.with_file_name(SIGNATURE_FILE)
}

fn read_text(path: &Path) -> funkloch_core::Result<String> {
    std::fs::read_to_string(path).map_err(|e| Error::io(path, e))
}

fn write_new(path: &Path, content: &str, secret: bool) -> funkloch_core::Result<()> {
    use std::io::Write;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    if secret {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = secret;
    let mut f = opts.open(path).map_err(|e| Error::io(path, e))?;
    f.write_all(content.as_bytes())
        .and_then(|_| f.write_all(b"\n"))
        .map_err(|e| Error::io(path, e))
}

fn run(cmd: Command, loc: &Localizer) -> funkloch_core::Result<()> {
    match cmd {
        Command::ThemeCss { file } => {
            let text = read_text(&file)?;
            match funkloch_core::theme::Theme::parse(&text) {
                Ok(t) => {
                    print!("{}", funkloch_core::theme::css(&t));
                    Ok(())
                }
                Err(detail) => {
                    eprintln!(
                        "{}",
                        loc.tr_args(
                            "pack-theme-invalid",
                            &[
                                ("path", Arg::from(file.display().to_string())),
                                ("detail", Arg::from(detail)),
                            ]
                        )
                    );
                    std::process::exit(1);
                }
            }
        }
        Command::Keygen { secret, public } => {
            let key = signature::generate_signing_key()?;
            let public_text = signature::encode_public_key(&key.verifying_key());
            write_new(&secret, &signature::encode_secret_key(&key), true)?;
            if let Err(e) = write_new(&public, &public_text, false) {
                let _ = std::fs::remove_file(&secret);
                return Err(e);
            }
            println!(
                "{}",
                loc.tr_args(
                    "pack-keygen-done",
                    &[
                        ("secret", secret.display().to_string().into()),
                        ("public", public.display().to_string().into()),
                    ]
                )
            );
            println!("{public_text}");
            Ok(())
        }
        Command::Sign { key, catalog, out } => {
            let key = load_signing_key(key.as_deref())?;
            let raw = std::fs::read(&catalog).map_err(|e| Error::io(&catalog, e))?;
            // Nur gültige Kataloge signieren.
            Catalog::from_json(&raw)?;
            let sig = signature::sign(&key, &raw);
            let out = out.unwrap_or_else(|| default_sig_path(&catalog));
            funkloch_core::state::write_atomic(&out, sig.as_bytes())?;
            println!(
                "{}",
                loc.tr_args(
                    "pack-sign-done",
                    &[("path", Arg::from(out.display().to_string()))]
                )
            );
            if !trusted_keys::builtin_keys().contains(&key.verifying_key()) {
                println!("{}", loc.tr("pack-sign-not-builtin"));
            }
            Ok(())
        }
        Command::Verify {
            public,
            catalog,
            sig,
        } => {
            let keys = match public {
                Some(p) => vec![read_public_key(&p)?],
                None => trusted_keys::builtin_keys(),
            };
            let raw = std::fs::read(&catalog).map_err(|e| Error::io(&catalog, e))?;
            let sig_path = sig.unwrap_or_else(|| default_sig_path(&catalog));
            let sig_text = match std::fs::read_to_string(&sig_path) {
                Ok(s) => s,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    return Err(Error::SignatureMissing { path: sig_path })
                }
                Err(e) => return Err(Error::io(&sig_path, e)),
            };
            signature::verify(&keys, &raw, &sig_text)?;
            Catalog::from_json(&raw)?;
            println!("{}", loc.tr("pack-verify-ok"));
            Ok(())
        }
        Command::Launcher {
            dir,
            version,
            catalog,
            name,
            base_url,
            out,
        } => {
            let entry = launcher_entry(&dir, &version, base_url.as_deref())?;
            let mut cat = match &catalog {
                Some(path) => {
                    let raw = std::fs::read(path).map_err(|e| Error::io(path, e))?;
                    Catalog::from_json(&raw)?
                }
                None => Catalog {
                    schema: funkloch_core::catalog::SUPPORTED_SCHEMA,
                    generated: String::new(),
                    name,
                    modules: Vec::new(),
                    packs: Vec::new(),
                    launcher: None,
                },
            };
            let platforms: Vec<String> = entry.builds.keys().cloned().collect();
            cat.launcher = Some(entry);
            cat.generated = rfc3339_utc(funkloch_core::state::now_unix());
            cat.validate()?;
            let mut json = serde_json::to_vec_pretty(&cat).map_err(|e| Error::CatalogInvalid {
                detail: e.to_string(),
            })?;
            json.push(b'\n');
            funkloch_core::state::write_atomic(&out, &json)?;
            println!(
                "{}",
                loc.tr_args(
                    "pack-launcher-done",
                    &[
                        ("path", Arg::from(out.display().to_string())),
                        ("version", Arg::from(version)),
                        ("platforms", Arg::from(platforms.join(", "))),
                    ]
                )
            );
            Ok(())
        }
        Command::Module {
            dir,
            id,
            version,
            name,
            description,
            min_launcher,
            catalog,
            base_url,
            out,
        } => {
            let mut cat = load_or_new(catalog.as_deref(), "Funkloch")?;
            let mut entry = module_entry(&dir, &id, &version, base_url.as_deref())?;
            entry.name.insert("de".into(), name);
            if !description.is_empty() {
                entry.description.insert("de".into(), description);
            }
            entry.min_launcher = min_launcher;
            let platforms: Vec<String> = entry.builds.keys().cloned().collect();
            match cat.modules.iter_mut().find(|m| m.id == id) {
                Some(m) => *m = entry,
                None => cat.modules.push(entry),
            }
            write_catalog(&mut cat, &out)?;
            println!(
                "{}",
                loc.tr_args(
                    "pack-module-done",
                    &[
                        ("path", Arg::from(out.display().to_string())),
                        ("module", Arg::from(id)),
                        ("version", Arg::from(version)),
                        ("platforms", Arg::from(platforms.join(", "))),
                    ]
                )
            );
            Ok(())
        }
        Command::Packs {
            template,
            catalog,
            base_url,
            out,
        } => {
            let tpl = load_or_new(Some(&template), "")?;
            let mut cat = load_or_new(Some(&catalog), "")?;
            let count = tpl.packs.len();
            for mut p in tpl.packs {
                if let Some(b) = base_url.as_deref() {
                    for f in &mut p.files {
                        f.url = absolut(b, &f.url);
                    }
                }
                match cat.packs.iter_mut().find(|x| x.id == p.id) {
                    Some(x) => *x = p,
                    None => cat.packs.push(p),
                }
            }
            write_catalog(&mut cat, &out)?;
            println!(
                "{}",
                loc.tr_args(
                    "pack-packs-done",
                    &[
                        ("path", Arg::from(out.display().to_string())),
                        ("count", Arg::from(count)),
                    ]
                )
            );
            Ok(())
        }
        Command::Stick {
            katalog,
            ziel,
            programme,
            inhalte,
            alle_programme,
            ohne_launcher,
            daten,
            public,
        } => {
            let mut keys = trusted_keys::builtin_keys();
            if let Some(p) = public {
                keys.push(read_public_key(&p)?);
            }
            stick_command(
                loc,
                &StickArgs {
                    katalog,
                    ziel,
                    programme,
                    inhalte,
                    alle_programme,
                    launcher: !ohne_launcher,
                    daten,
                },
                &keys,
            )
        }
        Command::Zim { .. } => unreachable!("wird in main() behandelt"),
        Command::Hash { file } => {
            let (sha, size) = install::hash_file(&file)?;
            println!("sha256 {sha}");
            println!("size   {size}");
            println!("{{ \"sha256\": \"{sha}\", \"size\": {size} }}");
            Ok(())
        }
    }
}

/// Öffentlicher Schlüssel als Datei oder als Text.
fn read_public_key(p: &str) -> funkloch_core::Result<funkloch_core::VerifyingKey> {
    let path = Path::new(p);
    let text = if path.is_file() {
        read_text(path)?
    } else {
        p.to_string()
    };
    signature::decode_public_key(&text)
}

/// Angaben für `stick`.
struct StickArgs {
    katalog: String,
    ziel: PathBuf,
    programme: Vec<String>,
    inhalte: Vec<String>,
    alle_programme: bool,
    launcher: bool,
    daten: Option<PathBuf>,
}

/// Fortschritt auf der Konsole: eine Zeile je Datei.
struct ConsoleProgress;

impl install::Progress for ConsoleProgress {
    fn step(&mut self, index: usize, count: usize, label: &str) {
        eprintln!("[{}/{count}] {label}", index + 1);
    }
}

/// Ganze Megabyte (aufgerundet) für die Konsole.
fn mb(bytes: u64) -> u64 {
    bytes.div_ceil(1_000_000)
}

fn stick_command(
    loc: &Localizer,
    a: &StickArgs,
    keys: &[funkloch_core::VerifyingKey],
) -> funkloch_core::Result<()> {
    use funkloch_core::catalog::{load_local_catalog, load_remote_catalog, CATALOG_FILE};
    use funkloch_core::net::{Net, NetOptions};
    use funkloch_core::stick;

    // Debug-Builds (Tests, Entwicklung) dürfen einen lokalen Test-Server über http nutzen.
    let net = Net::new(NetOptions {
        allow_loopback_http: cfg!(debug_assertions),
        ..Default::default()
    });
    let lower = a.katalog.to_ascii_lowercase();
    let vc = if lower.starts_with("https://") || lower.starts_with("http://") {
        load_remote_catalog(&net, &a.katalog, keys)?
    } else {
        let p = PathBuf::from(&a.katalog);
        let dir = if p.file_name().is_some_and(|n| n == CATALOG_FILE) && p.is_file() {
            p.parent().map(Path::to_path_buf).unwrap_or_default()
        } else {
            p
        };
        load_local_catalog(&dir, keys)?
    };
    let installed = match &a.daten {
        Some(d) => {
            if !d.is_dir() {
                return Err(Error::io(d, std::io::ErrorKind::NotFound.into()));
            }
            let data = funkloch_core::paths::DataDir::open(d)?;
            let state = funkloch_core::state::State::load(&data)?;
            Some((data, state))
        }
        None => None,
    };
    let selection = stick::Selection {
        modules: if a.alle_programme {
            vc.catalog.modules.iter().map(|m| m.id.clone()).collect()
        } else {
            a.programme.clone()
        },
        packs: a.inhalte.clone(),
        launcher: a.launcher,
    };
    let plan = stick::plan(
        &vc.catalog,
        &selection,
        installed.as_ref().map(|(d, s)| (d, s)),
    )?;
    let check = stick::check_target(&plan, &a.ziel);
    println!(
        "{}",
        loc.tr_args(
            "pack-stick-plan",
            &[
                ("count", Arg::from(plan.items.len())),
                ("needed", Arg::from(mb(check.needed))),
                (
                    "free",
                    Arg::from(check.free.map_or("?".to_string(), |f| mb(f).to_string())),
                ),
            ]
        )
    );
    for &i in &check.too_large {
        println!(
            "{}",
            loc.error(&Error::TooLargeForFat {
                file: plan.items[i].name.clone(),
            })
        );
    }
    let report = stick::write(&net, &vc, &plan, &a.ziel, &mut ConsoleProgress)?;
    let ok = report.outcomes.iter().filter(|o| o.ok()).count();
    println!(
        "{}",
        loc.tr_args(
            "pack-stick-done",
            &[
                ("path", Arg::from(a.ziel.display().to_string())),
                ("ok", Arg::from(ok)),
                ("total", Arg::from(plan.items.len())),
            ]
        )
    );
    let mut first_error = None;
    for (item, outcome) in plan.items.iter().zip(report.outcomes) {
        if let stick::Outcome::Failed(e) = outcome {
            println!(
                "{}",
                loc.tr_args(
                    "pack-stick-missing",
                    &[
                        ("file", Arg::from(item.name.clone())),
                        ("reason", Arg::from(loc.error(&e))),
                    ]
                )
            );
            first_error.get_or_insert(e);
        }
    }
    match first_error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Liest den geheimen Schlüssel aus einer Datei oder – ohne Datei – aus der
/// Umgebungsvariable [`SIGNING_KEY_ENV`]. Der Schlüssel wird nie ausgegeben;
/// Fehlermeldungen enthalten ihn nicht.
fn load_signing_key(path: Option<&Path>) -> funkloch_core::Result<funkloch_core::SigningKey> {
    let mut bytes = match path {
        Some(p) => std::fs::read(p).map_err(|e| Error::io(p, e))?,
        None => match std::env::var_os(SIGNING_KEY_ENV) {
            Some(v) if !v.is_empty() => v.into_encoded_bytes(),
            _ => {
                return Err(Error::KeyInvalid {
                    detail: format!("no --key given and {SIGNING_KEY_ENV} is not set"),
                })
            }
        },
    };
    let result = match std::str::from_utf8(&bytes) {
        Ok(text) => signature::decode_secret_key(text),
        Err(_) => Err(Error::KeyInvalid {
            detail: "secret key is not text".into(),
        }),
    };
    // Kopie im Speicher überschreiben.
    bytes.fill(0);
    result
}

/// Erkennt `funkloch-<plattform>.tar.gz|zip` und liefert die Plattform.
fn archive_platform(file_name: &str) -> Option<&'static str> {
    let stem = file_name
        .strip_suffix(".tar.gz")
        .or_else(|| file_name.strip_suffix(".zip"))?;
    let platform = stem.strip_prefix("funkloch-")?;
    PLATFORMS.iter().copied().find(|p| *p == platform)
}

/// Baut den `launcher`-Eintrag aus den Archiven in `dir`.
/// Setzt `base` vor eine relative Adresse (ohne Schema, nicht mit `/` beginnend);
/// absolute Adressen bleiben, wie sie sind.
fn absolut(base: &str, url: &str) -> String {
    if url.contains("://") || url.starts_with('/') {
        return url.to_string();
    }
    if base.ends_with('/') {
        format!("{base}{url}")
    } else {
        format!("{base}/{url}")
    }
}

fn launcher_entry(
    dir: &Path,
    version: &str,
    base_url: Option<&str>,
) -> funkloch_core::Result<LauncherEntry> {
    funkloch_core::names::validate_version(version)?;
    let mut builds = BTreeMap::new();
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| Error::io(dir, e))?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    for name in names {
        let Some(platform) = archive_platform(&name) else {
            continue;
        };
        let (sha256, size) = install::hash_file(&dir.join(&name))?;
        let url = match base_url {
            Some(b) if b.ends_with('/') => format!("{b}{name}"),
            Some(b) => format!("{b}/{name}"),
            None => name.clone(),
        };
        if builds
            .insert(platform.to_string(), FileRef { url, sha256, size })
            .is_some()
        {
            return Err(Error::CatalogInvalid {
                detail: format!("two archives for {platform}"),
            });
        }
    }
    if builds.is_empty() {
        return Err(Error::CatalogInvalid {
            detail: format!("no funkloch-<platform>.tar.gz|zip in {}", dir.display()),
        });
    }
    Ok(LauncherEntry {
        version: version.to_string(),
        builds,
    })
}

/// Liest einen Katalog oder legt einen neuen, leeren an.
fn load_or_new(path: Option<&Path>, name: &str) -> funkloch_core::Result<Catalog> {
    match path {
        Some(p) => {
            let raw = std::fs::read(p).map_err(|e| Error::io(p, e))?;
            Catalog::from_json(&raw)
        }
        None => Ok(Catalog {
            schema: funkloch_core::catalog::SUPPORTED_SCHEMA,
            generated: String::new(),
            name: name.to_string(),
            modules: Vec::new(),
            packs: Vec::new(),
            launcher: None,
        }),
    }
}

/// Prüft und schreibt einen Katalog (atomar, mit Zeitstempel).
fn write_catalog(cat: &mut Catalog, out: &Path) -> funkloch_core::Result<()> {
    cat.generated = rfc3339_utc(funkloch_core::state::now_unix());
    cat.validate()?;
    let mut json = serde_json::to_vec_pretty(cat).map_err(|e| Error::CatalogInvalid {
        detail: e.to_string(),
    })?;
    json.push(b'\n');
    funkloch_core::state::write_atomic(out, &json)
}

/// Erkennt `<id>-<plattform>.tar.gz|zip` und `<id>-<plattform>-vulkan.tar.gz|zip`
/// (Vulkan-Variante, nur für [`VULKAN_PLATFORMS`]) und liefert den
/// Build-Schlüssel für den Katalog (`linux-x86_64` bzw. `linux-x86_64-vulkan`).
fn module_archive_platform(file_name: &str, id: &str) -> Option<String> {
    let stem = file_name
        .strip_suffix(".tar.gz")
        .or_else(|| file_name.strip_suffix(".zip"))?;
    let platform = stem.strip_prefix(id)?.strip_prefix('-')?;
    if let Some(base) = platform.strip_suffix(VULKAN_SUFFIX) {
        return VULKAN_PLATFORMS
            .contains(&base)
            .then(|| platform.to_string());
    }
    PLATFORMS
        .iter()
        .find(|p| **p == platform)
        .map(|p| p.to_string())
}

/// Baut einen Moduleintrag aus den Archiven in `dir` und prüft jedes Archiv.
///
/// Je Build-Schlüssel genau ein Archiv; eine Vulkan-Variante braucht die
/// normale Variante derselben Plattform daneben (ältere Launcher und Rechner
/// ohne Vulkan nehmen diese).
fn module_entry(
    dir: &Path,
    id: &str,
    version: &str,
    base_url: Option<&str>,
) -> funkloch_core::Result<ModuleEntry> {
    funkloch_core::names::validate_id(id)?;
    funkloch_core::names::validate_version(version)?;
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| Error::io(dir, e))?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let mut builds = BTreeMap::new();
    for name in names {
        let Some(platform) = module_archive_platform(&name, id) else {
            continue;
        };
        if builds.contains_key(&platform) {
            return Err(Error::CatalogInvalid {
                detail: format!("two archives for {id} {platform}"),
            });
        }
        let path = dir.join(&name);
        let manifest = install::inspect_module_archive(&path, platform.starts_with("windows"))?;
        for (field, expected, found) in [
            ("id", id, manifest.id.as_str()),
            ("version", version, manifest.version.as_str()),
        ] {
            if expected != found {
                return Err(Error::ManifestMismatch {
                    field: format!("{field} ({name})"),
                    expected: expected.to_string(),
                    found: found.to_string(),
                });
            }
        }
        let (sha256, size) = install::hash_file(&path)?;
        let url = match base_url {
            Some(b) if b.ends_with('/') => format!("{b}{name}"),
            Some(b) => format!("{b}/{name}"),
            None => name.clone(),
        };
        builds.insert(platform, FileRef { url, sha256, size });
    }
    if builds.is_empty() {
        return Err(Error::CatalogInvalid {
            detail: format!("no {id}-<platform>.tar.gz|zip in {}", dir.display()),
        });
    }
    for key in builds.keys() {
        if let Some(base) = key.strip_suffix(VULKAN_SUFFIX) {
            if !builds.contains_key(base) {
                return Err(Error::CatalogInvalid {
                    detail: format!(
                        "{id} {key} without {id} {base} (Vulkan variant needs the plain one)"
                    ),
                });
            }
        }
    }
    Ok(ModuleEntry {
        id: id.to_string(),
        name: Default::default(),
        description: Default::default(),
        version: version.to_string(),
        min_launcher: None,
        builds,
    })
}

/// Zeitpunkt als RFC 3339 in UTC (`2026-12-01T12:00:00Z`).
fn rfc3339_utc(unix: u64) -> String {
    let days = (unix / 86_400) as i64;
    let secs = unix % 86_400;
    // Umrechnung Tage → Datum (Howard Hinnant, „civil_from_days“).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_definition_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }

    #[test]
    fn messages_exist() {
        let loc = Localizer::new("de", FTL_DE).unwrap();
        for key in [
            "pack-keygen-done",
            "pack-sign-done",
            "pack-sign-not-builtin",
            "pack-verify-ok",
            "pack-launcher-done",
            "pack-module-done",
            "pack-packs-done",
            "pack-stick-plan",
            "pack-stick-done",
            "pack-stick-missing",
        ] {
            assert!(loc.has(key), "{key} fehlt in i18n/de.ftl");
        }
    }

    #[test]
    fn keygen_sign_verify_roundtrip() {
        let loc = Localizer::new("de", FTL_DE).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let secret = tmp.path().join("secret.key");
        let public = tmp.path().join("public.key");
        run(
            Command::Keygen {
                secret: secret.clone(),
                public: public.clone(),
            },
            &loc,
        )
        .unwrap();
        // Nicht überschreiben.
        assert!(run(
            Command::Keygen {
                secret: secret.clone(),
                public: public.clone(),
            },
            &loc,
        )
        .is_err());

        let catalog = tmp.path().join("catalog.json");
        std::fs::write(
            &catalog,
            br#"{"schema":1,"name":"Test","modules":[],"packs":[]}"#,
        )
        .unwrap();
        run(
            Command::Sign {
                key: Some(secret),
                catalog: catalog.clone(),
                out: None,
            },
            &loc,
        )
        .unwrap();
        assert!(tmp.path().join("catalog.json.sig").exists());
        let verify = |catalog: &Path| {
            run(
                Command::Verify {
                    public: Some(public.display().to_string()),
                    catalog: catalog.to_path_buf(),
                    sig: None,
                },
                &loc,
            )
        };
        verify(&catalog).unwrap();
        std::fs::write(
            &catalog,
            br#"{"schema":1,"name":"Boese","modules":[],"packs":[]}"#,
        )
        .unwrap();
        assert!(matches!(verify(&catalog), Err(Error::SignatureInvalid)));
    }

    #[test]
    fn dates() {
        assert_eq!(rfc3339_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339_utc(1_796_126_400), "2026-12-01T12:00:00Z");
        assert_eq!(rfc3339_utc(951_782_400), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn archive_names() {
        assert_eq!(
            archive_platform("funkloch-linux-x86_64.tar.gz"),
            Some("linux-x86_64")
        );
        assert_eq!(
            archive_platform("funkloch-macos-universal.zip"),
            Some("macos-universal")
        );
        assert_eq!(archive_platform("funkloch-amiga.zip"), None);
        assert_eq!(archive_platform("funkloch-wiki-linux-x86_64.tar.gz"), None);
        assert_eq!(archive_platform("SHA256SUMS"), None);
    }

    #[test]
    fn launcher_catalog_new_and_update() {
        let loc = Localizer::new("de", FTL_DE).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let dist = tmp.path().join("dist");
        std::fs::create_dir_all(&dist).unwrap();
        std::fs::write(dist.join("funkloch-linux-x86_64.tar.gz"), b"linux").unwrap();
        std::fs::write(dist.join("funkloch-windows-x86_64.zip"), b"windows").unwrap();
        std::fs::write(dist.join("SHA256SUMS"), b"egal").unwrap();
        let out = tmp.path().join("catalog.json");
        run(
            Command::Launcher {
                dir: dist.clone(),
                version: "0.2.0".into(),
                catalog: None,
                name: "Funkloch".into(),
                base_url: Some("https://example.org/v0.2.0".into()),
                out: out.clone(),
            },
            &loc,
        )
        .unwrap();
        let cat = Catalog::from_json(&std::fs::read(&out).unwrap()).unwrap();
        let l = cat.launcher.unwrap();
        assert_eq!(l.version, "0.2.0");
        assert_eq!(l.builds.len(), 2);
        let lin = &l.builds["linux-x86_64"];
        assert_eq!(
            lin.url,
            "https://example.org/v0.2.0/funkloch-linux-x86_64.tar.gz"
        );
        assert_eq!(lin.size, 5);
        assert_eq!(
            lin.sha256,
            install::hash_file(&dist.join("funkloch-linux-x86_64.tar.gz"))
                .unwrap()
                .0
        );

        // Bestehenden Katalog aktualisieren: Module bleiben erhalten.
        let existing = tmp.path().join("alt.json");
        std::fs::write(
            &existing,
            br#"{"schema":1,"name":"Haupt","modules":[],"packs":[]}"#,
        )
        .unwrap();
        run(
            Command::Launcher {
                dir: dist,
                version: "0.3.0".into(),
                catalog: Some(existing),
                name: "ignoriert".into(),
                base_url: None,
                out: out.clone(),
            },
            &loc,
        )
        .unwrap();
        let cat = Catalog::from_json(&std::fs::read(&out).unwrap()).unwrap();
        assert_eq!(cat.name, "Haupt");
        let l = cat.launcher.unwrap();
        assert_eq!(l.version, "0.3.0");
        assert_eq!(
            l.builds["windows-x86_64"].url,
            "funkloch-windows-x86_64.zip"
        );
    }

    #[test]
    fn sign_reads_key_from_environment() {
        let loc = Localizer::new("de", FTL_DE).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let key = signature::generate_signing_key().unwrap();
        let catalog = tmp.path().join("catalog.json");
        std::fs::write(
            &catalog,
            br#"{"schema":1,"name":"T","modules":[],"packs":[]}"#,
        )
        .unwrap();
        // Nur dieser Test setzt die Variable.
        std::env::set_var(SIGNING_KEY_ENV, signature::encode_secret_key(&key));
        let result = run(
            Command::Sign {
                key: None,
                catalog: catalog.clone(),
                out: None,
            },
            &loc,
        );
        std::env::remove_var(SIGNING_KEY_ENV);
        result.unwrap();
        let sig = std::fs::read_to_string(tmp.path().join("catalog.json.sig")).unwrap();
        signature::verify(
            &[key.verifying_key()],
            &std::fs::read(&catalog).unwrap(),
            &sig,
        )
        .unwrap();
        // Ohne Schlüssel: verständlicher Fehler, der keinen Schlüssel enthält.
        let err = load_signing_key(None).unwrap_err();
        assert!(matches!(err, Error::KeyInvalid { .. }));
    }

    /// Schreibt ein Modul-Archiv (tar.gz) mit module.toml und Programm.
    fn module_tar(path: &Path, id: &str, version: &str, exe: &str) {
        let f = std::fs::File::create(path).unwrap();
        let gz = flate2::write::GzEncoder::new(f, flate2::Compression::default());
        let mut tar = tar::Builder::new(gz);
        let toml = format!(
            "id = \"{id}\"\nversion = \"{version}\"\nexecutable = \"funkloch-wiki\"\naccepts_packs = [\"zim\"]\n"
        );
        for (name, data, mode) in [
            ("module.toml", toml.as_bytes(), 0o644),
            (exe, &b"#!/bin/sh\n"[..], 0o755),
            ("LICENSE-MIT", &b"MIT"[..], 0o644),
        ] {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(mode);
            h.set_cksum();
            tar.append_data(&mut h, name, data).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();
    }

    #[test]
    fn module_and_packs_into_catalog() {
        let loc = Localizer::new("de", FTL_DE).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let dist = tmp.path().join("dist");
        std::fs::create_dir_all(&dist).unwrap();
        module_tar(
            &dist.join("funkloch-wiki-linux-x86_64.tar.gz"),
            "funkloch-wiki",
            "0.2.0",
            "funkloch-wiki",
        );
        module_tar(
            &dist.join("funkloch-wiki-macos-universal.tar.gz"),
            "funkloch-wiki",
            "0.2.0",
            "funkloch-wiki",
        );
        // Launcher-Archiv daneben wird ignoriert.
        std::fs::write(dist.join("funkloch-linux-x86_64.tar.gz"), b"x").unwrap();
        let out = tmp.path().join("catalog.json");
        run(
            Command::Module {
                dir: dist.clone(),
                id: "funkloch-wiki".into(),
                version: "0.2.0".into(),
                name: "Funkloch Wiki".into(),
                description: "Liest Wikipedia offline.".into(),
                min_launcher: Some("0.2.0".into()),
                catalog: None,
                base_url: Some("https://example.org/v0.2.0/".into()),
                out: out.clone(),
            },
            &loc,
        )
        .unwrap();
        let cat = Catalog::from_json(&std::fs::read(&out).unwrap()).unwrap();
        let m = cat.module("funkloch-wiki").unwrap();
        assert_eq!(m.builds.len(), 2);
        assert_eq!(m.name["de"], "Funkloch Wiki");
        assert_eq!(m.min_launcher.as_deref(), Some("0.2.0"));
        assert_eq!(
            m.builds["linux-x86_64"].url,
            "https://example.org/v0.2.0/funkloch-wiki-linux-x86_64.tar.gz"
        );

        // Falsche Version im Archiv → Fehler.
        assert!(matches!(
            run(
                Command::Module {
                    dir: dist.clone(),
                    id: "funkloch-wiki".into(),
                    version: "0.3.0".into(),
                    name: "x".into(),
                    description: String::new(),
                    min_launcher: None,
                    catalog: None,
                    base_url: None,
                    out: tmp.path().join("x.json"),
                },
                &loc,
            ),
            Err(Error::ManifestMismatch { .. })
        ));

        // Pakete aus der Vorlage im Repository übernehmen.
        let template =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog/catalog.base.json");
        run(
            Command::Packs {
                template,
                catalog: out.clone(),
                base_url: Some("https://example.org/v0.2.0/".into()),
                out: out.clone(),
            },
            &loc,
        )
        .unwrap();
        let cat = Catalog::from_json(&std::fs::read(&out).unwrap()).unwrap();
        assert!(cat.module("funkloch-wiki").is_some());
        assert!(cat.pack("wikipedia-de-probe").is_some());
        assert!(cat.packs.iter().all(|p| {
            let url = &p.files[0].url;
            url.starts_with("https://download.kiwix.org/")
                || url.starts_with("https://funkloch.chaosinstitut.de/karten/")
                || url.starts_with("https://funkloch.chaosinstitut.de/inhalte/")
                // Sprachmodelle der KI: Googles Gemma-Dateien, Revision fest.
                || (url.starts_with("https://huggingface.co/google/gemma-")
                    && url.contains("/resolve/")
                    && !url.contains("/resolve/main/"))
                // Sprachpakete des Übersetzers: unveränderte Dateien aus Mozillas Speicher.
                || url.starts_with("https://firefox-settings-attachments.cdn.mozilla.net/")
                // Spracherkennung: unveränderte Whisper-Modelle von Hugging Face.
                || url.starts_with("https://huggingface.co/ggerganov/whisper.cpp/resolve/")
                // Stimmen (Funkloch Sprache): relativ in der Vorlage, Dateien des Releases.
                || url.starts_with("https://example.org/v0.2.0/")
        }));
        // Relative Adressen bekommen die Release-Adresse, absolute bleiben.
        assert_eq!(
            absolut("https://example.org/v1", "de.onnx"),
            "https://example.org/v1/de.onnx"
        );
        assert_eq!(
            absolut("https://example.org/v1/", "https://x/y"),
            "https://x/y"
        );
    }

    #[test]
    fn stick_from_local_catalog() {
        let loc = Localizer::new("de", FTL_DE).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("quelle");
        std::fs::create_dir_all(&src).unwrap();
        module_tar(
            &src.join("funkloch-wiki-linux-x86_64.tar.gz"),
            "funkloch-wiki",
            "0.2.0",
            "funkloch-wiki",
        );
        module_tar(
            &src.join("funkloch-wiki-linux-aarch64.tar.gz"),
            "funkloch-wiki",
            "0.2.0",
            "funkloch-wiki",
        );
        std::fs::write(src.join("funkloch-linux-x86_64.tar.gz"), b"launcher").unwrap();
        std::fs::write(src.join("wiki.zim"), b"ZIM-Inhalt").unwrap();
        let cat_path = src.join("catalog.json");
        run(
            Command::Launcher {
                dir: src.clone(),
                version: "0.9.0".into(),
                catalog: None,
                name: "Test".into(),
                base_url: None,
                out: cat_path.clone(),
            },
            &loc,
        )
        .unwrap();
        run(
            Command::Module {
                dir: src.clone(),
                id: "funkloch-wiki".into(),
                version: "0.2.0".into(),
                name: "Funkloch Wiki".into(),
                description: String::new(),
                min_launcher: None,
                catalog: Some(cat_path.clone()),
                base_url: None,
                out: cat_path.clone(),
            },
            &loc,
        )
        .unwrap();
        let mut cat = Catalog::from_json(&std::fs::read(&cat_path).unwrap()).unwrap();
        let (sha256, size) = install::hash_file(&src.join("wiki.zim")).unwrap();
        cat.packs.push(funkloch_core::catalog::PackEntry {
            id: "wiki-test".into(),
            module: "funkloch-wiki".into(),
            name: Default::default(),
            description: Default::default(),
            version: "1".into(),
            language: None,
            files: vec![FileRef {
                url: "wiki.zim".into(),
                sha256,
                size,
            }],
            license: "CC0".into(),
            source: None,
            attribution: None,
            group: Default::default(),
            order: None,
            group_note: Default::default(),
            contains: Vec::new(),
        });
        write_catalog(&mut cat, &cat_path).unwrap();
        let key = signature::generate_signing_key().unwrap();
        let raw = std::fs::read(&cat_path).unwrap();
        std::fs::write(src.join(SIGNATURE_FILE), signature::sign(&key, &raw)).unwrap();
        let public = signature::encode_public_key(&key.verifying_key());

        let ziel = tmp.path().join("STICK");
        let stick = |public: Option<String>, inhalte: Vec<String>| {
            run(
                Command::Stick {
                    katalog: cat_path.display().to_string(),
                    ziel: ziel.clone(),
                    programme: vec![],
                    inhalte,
                    alle_programme: true,
                    ohne_launcher: false,
                    daten: None,
                    public,
                },
                &loc,
            )
        };
        // Ohne passenden Schlüssel: abgelehnt, nichts geschrieben.
        assert!(matches!(
            stick(None, vec!["wiki-test".into()]),
            Err(Error::SignatureInvalid)
        ));
        assert!(!ziel.exists());
        // Unbekannte ID.
        assert!(matches!(
            stick(Some(public.clone()), vec!["gibtsnicht".into()]),
            Err(Error::NotInCatalog { .. })
        ));
        stick(Some(public.clone()), vec!["wiki-test".into()]).unwrap();
        assert_eq!(std::fs::read(ziel.join("catalog.json")).unwrap(), raw);
        assert!(ziel
            .join("Funkloch installieren/funkloch-linux-x86_64.tar.gz")
            .is_file());
        assert!(ziel.join("Funkloch installieren/LIESMICH.txt").is_file());
        let pack = &Catalog::from_json(&raw).unwrap().packs[0];
        assert_eq!(
            std::fs::read(ziel.join("dateien").join(&pack.files[0].sha256)).unwrap(),
            b"ZIM-Inhalt"
        );
        // Die beiden Programm-Archive sind hier byteweise gleich → nur einmal
        // im Spiegel; dazu der Inhalt und die Übersicht.
        assert_eq!(std::fs::read_dir(ziel.join("dateien")).unwrap().count(), 3);
        // Der Stick ist selbst wieder eine gültige Quelle.
        stick(Some(public), vec!["wiki-test".into()]).unwrap();
        funkloch_core::catalog::load_local_catalog(&ziel, &[key.verifying_key()]).unwrap();
    }

    #[test]
    fn module_vulkan_variants() {
        let tmp = tempfile::tempdir().unwrap();
        let dist = tmp.path().join("dist");
        std::fs::create_dir_all(&dist).unwrap();
        let ki = |name: &str| {
            // Windows-Archive brauchen das Programm mit .exe.
            let exe = if name.contains("windows") {
                "funkloch-wiki.exe"
            } else {
                "funkloch-wiki"
            };
            module_tar(&dist.join(name), "funkloch-ki", "0.1.3", exe);
        };
        ki("funkloch-ki-linux-x86_64.tar.gz");
        ki("funkloch-ki-linux-x86_64-vulkan.tar.gz");
        ki("funkloch-ki-linux-aarch64.tar.gz");
        ki("funkloch-ki-linux-aarch64-vulkan.tar.gz");
        // Andere Module im selben Ordner stören nicht.
        module_tar(
            &dist.join("funkloch-wiki-linux-x86_64.tar.gz"),
            "funkloch-wiki",
            "0.2.0",
            "funkloch-wiki",
        );
        let m = module_entry(&dist, "funkloch-ki", "0.1.3", Some("https://example.org/r")).unwrap();
        assert_eq!(
            m.builds.keys().map(String::as_str).collect::<Vec<_>>(),
            [
                "linux-aarch64",
                "linux-aarch64-vulkan",
                "linux-x86_64",
                "linux-x86_64-vulkan"
            ]
        );
        assert_eq!(
            m.builds["linux-x86_64-vulkan"].url,
            "https://example.org/r/funkloch-ki-linux-x86_64-vulkan.tar.gz"
        );
        assert_ne!(m.builds["linux-x86_64-vulkan"].sha256, String::new());

        // Vulkan-Variante ohne normale Variante derselben Plattform → Fehler,
        // auch wenn andere Plattformen vollständig sind.
        ki("funkloch-ki-windows-x86_64-vulkan.tar.gz");
        let err = module_entry(&dist, "funkloch-ki", "0.1.3", None).unwrap_err();
        assert!(
            matches!(&err, Error::CatalogInvalid { detail } if detail.contains("windows-x86_64-vulkan")),
            "{err:?}"
        );
        ki("funkloch-ki-windows-x86_64.tar.gz");
        assert_eq!(
            module_entry(&dist, "funkloch-ki", "0.1.3", None)
                .unwrap()
                .builds
                .len(),
            6
        );

        // Zwei Archive für denselben Schlüssel (.tar.gz und .zip) → Fehler,
        // bevor das zweite überhaupt ausgepackt wird.
        std::fs::copy(
            dist.join("funkloch-ki-linux-x86_64-vulkan.tar.gz"),
            dist.join("funkloch-ki-linux-x86_64-vulkan.zip"),
        )
        .unwrap();
        assert!(matches!(
            module_entry(&dist, "funkloch-ki", "0.1.3", None),
            Err(Error::CatalogInvalid { .. })
        ));
    }

    #[test]
    fn module_archive_names() {
        assert_eq!(
            module_archive_platform("funkloch-wiki-linux-x86_64.tar.gz", "funkloch-wiki"),
            Some("linux-x86_64".to_string())
        );
        assert_eq!(
            module_archive_platform("funkloch-wiki-windows-x86_64.zip", "funkloch-wiki"),
            Some("windows-x86_64".to_string())
        );
        assert_eq!(
            module_archive_platform("funkloch-linux-x86_64.tar.gz", "funkloch-wiki"),
            None
        );
        assert_eq!(
            module_archive_platform("funkloch-wikix-linux-x86_64.tar.gz", "funkloch-wiki"),
            None
        );
        // Vulkan-Varianten nur für Linux und Windows x86_64/aarch64 wie im Schema.
        assert_eq!(
            module_archive_platform("funkloch-ki-linux-x86_64-vulkan.tar.gz", "funkloch-ki"),
            Some("linux-x86_64-vulkan".to_string())
        );
        assert_eq!(
            module_archive_platform("funkloch-ki-linux-aarch64-vulkan.tar.gz", "funkloch-ki"),
            Some("linux-aarch64-vulkan".to_string())
        );
        assert_eq!(
            module_archive_platform("funkloch-ki-windows-x86_64-vulkan.zip", "funkloch-ki"),
            Some("windows-x86_64-vulkan".to_string())
        );
        for name in [
            "funkloch-ki-macos-aarch64-vulkan.tar.gz",
            "funkloch-ki-windows-aarch64-vulkan.zip",
            "funkloch-ki-vulkan.tar.gz",
            "funkloch-ki-linux-x86_64-cuda.tar.gz",
        ] {
            assert_eq!(module_archive_platform(name, "funkloch-ki"), None, "{name}");
        }
        // Das Archiv eines anderen Moduls zählt nicht.
        assert_eq!(
            module_archive_platform("funkloch-ki-linux-x86_64-vulkan.tar.gz", "funkloch"),
            None
        );
    }
}
