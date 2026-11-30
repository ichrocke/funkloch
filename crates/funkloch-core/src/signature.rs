//! Ed25519-Signaturen für `catalog.json` (Datei `catalog.json.sig`).
//!
//! Textformate (jeweils eine Zeile, Leerraum am Rand wird ignoriert):
//!
//! | Inhalt | Format |
//! |---|---|
//! | Öffentlicher Schlüssel | `funkloch-ed25519-public:<64 Hex-Zeichen>` (oder nur die Hex-Zeichen) |
//! | Geheimer Schlüssel | `funkloch-ed25519-secret:<64 Hex-Zeichen>` |
//! | Signatur | `funkloch-ed25519-signature:<128 Hex-Zeichen>` |
//!
//! Signiert werden die unveränderten Bytes von `catalog.json` (reines Ed25519,
//! RFC 8032). Geprüft wird mit `verify_strict`.

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

use crate::error::{Error, Result};

/// Präfix eines öffentlichen Schlüssels.
pub const PUBLIC_PREFIX: &str = "funkloch-ed25519-public:";
/// Präfix eines geheimen Schlüssels.
pub const SECRET_PREFIX: &str = "funkloch-ed25519-secret:";
/// Präfix einer Signatur.
pub const SIGNATURE_PREFIX: &str = "funkloch-ed25519-signature:";

fn key_err(detail: &str) -> Error {
    Error::KeyInvalid {
        detail: detail.to_string(),
    }
}

/// Erzeugt einen neuen zufälligen Signierschlüssel (Zufall vom Betriebssystem).
pub fn generate_signing_key() -> Result<SigningKey> {
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|e| key_err(&e.to_string()))?;
    let key = SigningKey::from_bytes(&seed);
    seed.fill(0);
    Ok(key)
}

/// Öffentlichen Schlüssel als Text.
pub fn encode_public_key(key: &VerifyingKey) -> String {
    format!("{PUBLIC_PREFIX}{}", hex::encode(key.as_bytes()))
}

/// Geheimen Schlüssel als Text. **Niemals ins Repository legen.**
pub fn encode_secret_key(key: &SigningKey) -> String {
    format!("{SECRET_PREFIX}{}", hex::encode(key.to_bytes()))
}

/// Liest einen öffentlichen Schlüssel (mit oder ohne Präfix).
pub fn decode_public_key(text: &str) -> Result<VerifyingKey> {
    let text = text.trim();
    let hex_part = text.strip_prefix(PUBLIC_PREFIX).unwrap_or(text);
    let bytes: [u8; 32] = decode_fixed(hex_part).ok_or_else(|| key_err("public key"))?;
    VerifyingKey::from_bytes(&bytes).map_err(|_| key_err("public key"))
}

/// Liest einen geheimen Schlüssel (Präfix ist Pflicht, damit er nicht mit
/// einem öffentlichen verwechselt wird).
pub fn decode_secret_key(text: &str) -> Result<SigningKey> {
    let hex_part = text
        .trim()
        .strip_prefix(SECRET_PREFIX)
        .ok_or_else(|| key_err("secret key prefix"))?;
    let bytes: [u8; 32] = decode_fixed(hex_part).ok_or_else(|| key_err("secret key"))?;
    Ok(SigningKey::from_bytes(&bytes))
}

/// Signiert Daten und liefert den Inhalt für `catalog.json.sig` (mit Zeilenende).
pub fn sign(key: &SigningKey, data: &[u8]) -> String {
    let sig: Signature = key.sign(data);
    format!("{SIGNATURE_PREFIX}{}\n", hex::encode(sig.to_bytes()))
}

/// Prüft eine Signatur gegen eine Liste vertrauenswürdiger Schlüssel.
/// Erfolgreich, sobald ein Schlüssel passt.
pub fn verify(trusted: &[VerifyingKey], data: &[u8], signature_text: &str) -> Result<()> {
    let hex_part = signature_text
        .trim()
        .strip_prefix(SIGNATURE_PREFIX)
        .ok_or(Error::SignatureMalformed)?;
    let bytes: [u8; 64] = decode_fixed(hex_part).ok_or(Error::SignatureMalformed)?;
    let sig = Signature::from_bytes(&bytes);
    if trusted
        .iter()
        .any(|key| key.verify_strict(data, &sig).is_ok())
    {
        Ok(())
    } else {
        Err(Error::SignatureInvalid)
    }
}

fn decode_fixed<const N: usize>(hex_text: &str) -> Option<[u8; N]> {
    let bytes = hex::decode(hex_text.trim()).ok()?;
    bytes.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_keys() {
        let sk = generate_signing_key().unwrap();
        let sk2 = decode_secret_key(&encode_secret_key(&sk)).unwrap();
        assert_eq!(sk.to_bytes(), sk2.to_bytes());
        let pk = sk.verifying_key();
        assert_eq!(decode_public_key(&encode_public_key(&pk)).unwrap(), pk);
        // ohne Präfix
        assert_eq!(decode_public_key(&hex::encode(pk.as_bytes())).unwrap(), pk);
        // geheimer Schlüssel braucht Präfix
        assert!(decode_secret_key(&hex::encode(sk.to_bytes())).is_err());
    }

    #[test]
    fn sign_and_verify() {
        let sk = generate_signing_key().unwrap();
        let data = br#"{"schema":1}"#;
        let sig = sign(&sk, data);
        assert!(verify(&[sk.verifying_key()], data, &sig).is_ok());
    }

    #[test]
    fn tampered_data_fails() {
        let sk = generate_signing_key().unwrap();
        let sig = sign(&sk, b"original");
        assert!(matches!(
            verify(&[sk.verifying_key()], b"0riginal", &sig),
            Err(Error::SignatureInvalid)
        ));
    }

    #[test]
    fn wrong_key_fails_and_any_trusted_key_passes() {
        let sk = generate_signing_key().unwrap();
        let other = generate_signing_key().unwrap();
        let sig = sign(&sk, b"data");
        assert!(matches!(
            verify(&[other.verifying_key()], b"data", &sig),
            Err(Error::SignatureInvalid)
        ));
        assert!(verify(&[other.verifying_key(), sk.verifying_key()], b"data", &sig).is_ok());
        assert!(matches!(
            verify(&[], b"data", &sig),
            Err(Error::SignatureInvalid)
        ));
    }

    #[test]
    fn malformed_signature() {
        let sk = generate_signing_key().unwrap();
        for bad in [
            "",
            "abc",
            "funkloch-ed25519-signature:zz",
            "funkloch-ed25519-signature:00",
        ] {
            assert!(matches!(
                verify(&[sk.verifying_key()], b"x", bad),
                Err(Error::SignatureMalformed)
            ));
        }
    }

    #[test]
    fn tampered_signature_fails() {
        let sk = generate_signing_key().unwrap();
        let sig = sign(&sk, b"data");
        // ein Hex-Zeichen der Signatur ändern
        let mut chars: Vec<char> = sig.trim().chars().collect();
        let last = chars.len() - 1;
        chars[last] = if chars[last] == '0' { '1' } else { '0' };
        let bad: String = chars.into_iter().collect();
        assert!(verify(&[sk.verifying_key()], b"data", &bad).is_err());
    }
}
