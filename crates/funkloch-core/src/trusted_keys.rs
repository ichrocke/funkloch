//! Öffentliche Schlüssel, denen der Launcher beim Katalog vertraut.
//!
//! **Dies ist die einzige Stelle, an der eingebaute Schlüssel stehen.**

use ed25519_dalek::VerifyingKey;

use crate::signature::decode_public_key;

/// ⚠️ ENTWICKLUNGSSCHLÜSSEL – NUR FÜR ENTWICKLUNG UND TESTS! ⚠️
///
/// Der zugehörige geheime Schlüssel liegt **nicht** im Repository, sondern nur
/// lokal bei der Entwicklerin/dem Entwickler (bisher:
/// `~/.config/funkloch-dev/dev-secret.key`). Tests erzeugen ihre Schlüssel
/// zur Laufzeit selbst.
///
/// **Vor der ersten Veröffentlichung** muss hier der echte Release-Schlüssel
/// eingetragen werden (`funkloch-pack keygen`, geheimen Schlüssel offline und
/// sicher verwahren) – und dieser Entwicklungsschlüssel entfernt werden.
pub const DEV_PUBLIC_KEY: &str =
    "funkloch-ed25519-public:1605f80b16dc8f32fb998f31060e75cf8d411700c3879aaf37ab9b683bfb3087";

/// Alle eingebauten vertrauenswürdigen Schlüssel.
pub const BUILTIN_PUBLIC_KEYS: &[&str] = &[DEV_PUBLIC_KEY];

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
}
