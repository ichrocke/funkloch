//! `funkloch-pack` – Werkzeug für Katalog-Pflegende.
//!
//! - `keygen`: Schlüsselpaar erzeugen
//! - `sign`:   `catalog.json` signieren → `catalog.json.sig`
//! - `verify`: Signatur prüfen
//! - `hash`:   SHA-256 und Größe einer Datei ausgeben
//!
//! Meldungen kommen aus `i18n/de.ftl`; die Hilfetexte von `--help` stehen
//! (wie bei clap üblich) direkt im Code.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use funkloch_core::catalog::{Catalog, SIGNATURE_FILE};
use funkloch_core::i18n::{Arg, Localizer};
use funkloch_core::{install, signature, trusted_keys, Error};

const FTL_DE: &str = include_str!("../../../i18n/de.ftl");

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
    Sign {
        /// Datei mit dem geheimen Schlüssel.
        #[arg(long)]
        key: PathBuf,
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
}

fn main() -> ExitCode {
    let cli = Cli::parse();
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
            let key = signature::decode_secret_key(&read_text(&key)?)?;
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
                Some(p) => {
                    let path = Path::new(&p);
                    let text = if path.is_file() { read_text(path)? } else { p };
                    vec![signature::decode_public_key(&text)?]
                }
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
        Command::Hash { file } => {
            let (sha, size) = install::hash_file(&file)?;
            println!("sha256 {sha}");
            println!("size   {size}");
            println!("{{ \"sha256\": \"{sha}\", \"size\": {size} }}");
            Ok(())
        }
    }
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
                key: secret,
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
}
