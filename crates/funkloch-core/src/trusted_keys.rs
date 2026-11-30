//! Öffentliche Schlüssel, denen der Launcher beim Katalog vertraut.
//!
//! **Dies ist die einzige Stelle, an der eingebaute Schlüssel stehen.**
//!
//! - [`RELEASE_PUBLIC_KEY`] gilt immer. Mit dem zugehörigen geheimen Schlüssel
//!   signiert der Release-Workflow (GitHub-Secret `FUNKLOCH_SIGNING_KEY`) den
//!   Katalog jedes Releases.
//! - [`DEV_PUBLIC_KEY`] gilt **nur in Debug-Builds** (`cfg(debug_assertions)`),
//!   also beim Entwickeln und in Tests – niemals in Release-Builds.

use ed25519_dalek::VerifyingKey;

use crate::signature::decode_public_key;

/// Release-Schlüssel für die offiziellen Kataloge (GitHub Releases).
///
/// Der geheime Schlüssel liegt **nicht** im Repository, sondern nur offline
/// beim Maintainer und als GitHub-Secret `FUNKLOCH_SIGNING_KEY`.
pub const RELEASE_PUBLIC_KEY: &str =
    "funkloch-ed25519-public:501c94592b9b93b5432518445a6b3e3c6c4cf23a58b9a270ee155aecedea96e1";

/// ⚠️ ENTWICKLUNGSSCHLÜSSEL – NUR FÜR ENTWICKLUNG UND TESTS! ⚠️
///
/// Wird nur in Debug-Builds vertraut (siehe [`BUILTIN_PUBLIC_KEYS`]). Der
/// zugehörige geheime Schlüssel liegt **nicht** im Repository, sondern nur
/// lokal bei der Entwicklerin/dem Entwickler (bisher:
/// `~/.config/funkloch-dev/dev-secret.key`). Tests erzeugen ihre Schlüssel
/// zur Laufzeit selbst.
pub const DEV_PUBLIC_KEY: &str =
    "funkloch-ed25519-public:1605f80b16dc8f32fb998f31060e75cf8d411700c3879aaf37ab9b683bfb3087";

/// Alle eingebauten vertrauenswürdigen Schlüssel (Debug-Build: Release- und
/// Entwicklungsschlüssel).
#[cfg(debug_assertions)]
pub const BUILTIN_PUBLIC_KEYS: &[&str] = &[RELEASE_PUBLIC_KEY, DEV_PUBLIC_KEY];

/// Alle eingebauten vertrauenswürdigen Schlüssel (Release-Build: nur der
/// Release-Schlüssel).
#[cfg(not(debug_assertions))]
pub const BUILTIN_PUBLIC_KEYS: &[&str] = &[RELEASE_PUBLIC_KEY];

/// Die eingebauten Schlüssel, fertig zum Prüfen.
pub fn builtin_keys() -> Vec<VerifyingKey> {
    BUILTIN_PUBLIC_KEYS
        .iter()
        .filter_map(|k| decode_public_key(k).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_keys_are_valid() {
        assert_eq!(builtin_keys().len(), BUILTIN_PUBLIC_KEYS.len());
    }

    #[test]
    fn release_key_is_always_trusted() {
        let release = decode_public_key(RELEASE_PUBLIC_KEY).unwrap();
        assert!(builtin_keys().contains(&release));
    }

    /// Der Entwicklungsschlüssel darf nur in Debug-Builds gelten.
    /// (In Release prüfen mit `cargo test --release -p funkloch-core`.)
    #[test]
    fn dev_key_only_in_debug_builds() {
        let dev = decode_public_key(DEV_PUBLIC_KEY).unwrap();
        let trusted = builtin_keys().contains(&dev);
        assert_eq!(trusted, cfg!(debug_assertions));
        if !cfg!(debug_assertions) {
            assert_eq!(BUILTIN_PUBLIC_KEYS, &[RELEASE_PUBLIC_KEY]);
        }
    }
}
