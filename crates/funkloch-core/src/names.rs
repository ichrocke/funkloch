//! Prüfung von IDs, Versionen und Dateinamen sowie Versionsvergleich.
//!
//! IDs und Versionen landen später in Pfaden (`modules/<id>/<version>/`).
//! Deshalb sind nur harmlose Zeichen erlaubt – so kann ein Katalog nie
//! außerhalb des Datenverzeichnisses schreiben.

use std::cmp::Ordering;

use crate::error::{Error, Result};

/// Prüft eine Modul- oder Paket-ID: `a-z`, `0-9`, `-`, beginnt mit Buchstabe/Ziffer, max. 64 Zeichen.
pub fn validate_id(id: &str) -> Result<()> {
    let ok = !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && id.as_bytes()[0] != b'-';
    if ok {
        Ok(())
    } else {
        Err(Error::InvalidName {
            value: id.to_string(),
        })
    }
}

/// Prüft eine Version: `A-Z a-z 0-9 . _ + -`, beginnt mit Buchstabe/Ziffer, max. 64 Zeichen.
pub fn validate_version(version: &str) -> Result<()> {
    let ok = !version.is_empty()
        && version.len() <= 64
        && version.as_bytes()[0].is_ascii_alphanumeric()
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'));
    if ok {
        Ok(())
    } else {
        Err(Error::InvalidName {
            value: version.to_string(),
        })
    }
}

/// Prüft einen einfachen Dateinamen (ohne Pfadtrenner, nicht `.`/`..`, keine
/// unter Windows verbotenen Zeichen), max. 200 Zeichen.
pub fn validate_file_name(name: &str) -> Result<()> {
    const FORBIDDEN: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|'];
    let ok = !name.is_empty()
        && name.len() <= 200
        && name != "."
        && name != ".."
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.ends_with(' ')
        && !name
            .chars()
            .any(|c| c.is_control() || FORBIDDEN.contains(&c));
    if ok {
        Ok(())
    } else {
        Err(Error::InvalidName {
            value: name.to_string(),
        })
    }
}

/// Prüft eine SHA-256-Angabe (64 Hex-Zeichen).
pub fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Vergleicht zwei Versionen. Zahlenblöcke werden numerisch verglichen,
/// alles andere als Text. Funktioniert für `0.1.10` > `0.1.9` ebenso wie für
/// Datumsversionen wie `2026-11` < `2026-12`.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let pa = split_version(a);
    let pb = split_version(b);
    for (x, y) in pa.iter().zip(pb.iter()) {
        let ord = match (x, y) {
            (Part::Num(x), Part::Num(y)) => x.cmp(y),
            (Part::Text(x), Part::Text(y)) => x.cmp(y),
            (Part::Num(_), Part::Text(_)) => Ordering::Greater,
            (Part::Text(_), Part::Num(_)) => Ordering::Less,
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
    pa.len().cmp(&pb.len())
}

#[derive(Debug, PartialEq, Eq)]
enum Part<'a> {
    Num(u64),
    Text(&'a str),
}

fn split_version(v: &str) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    let bytes = v.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_alphanumeric() {
            i += 1;
            continue;
        }
        let start = i;
        let digit = bytes[i].is_ascii_digit();
        while i < bytes.len()
            && bytes[i].is_ascii_alphanumeric()
            && bytes[i].is_ascii_digit() == digit
        {
            i += 1;
        }
        let s = &v[start..i];
        parts.push(if digit {
            Part::Num(s.parse().unwrap_or(u64::MAX))
        } else {
            Part::Text(s)
        });
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        assert!(validate_id("funkloch-wiki").is_ok());
        assert!(validate_id("wikipedia-de-mini").is_ok());
        assert!(validate_id("").is_err());
        assert!(validate_id("-x").is_err());
        assert!(validate_id("../etc").is_err());
        assert!(validate_id("Gross").is_err());
    }

    #[test]
    fn versions() {
        assert!(validate_version("0.1.0").is_ok());
        assert!(validate_version("2026-11").is_ok());
        assert!(validate_version("..").is_err());
        assert!(validate_version("1/2").is_err());
        assert!(validate_version(".hidden").is_err());
    }

    #[test]
    fn file_names() {
        assert!(validate_file_name("wikipedia_de_all_mini_2026-11.zim").is_ok());
        assert!(validate_file_name("..").is_err());
        assert!(validate_file_name("a/b").is_err());
        assert!(validate_file_name("a\\b").is_err());
        assert!(validate_file_name("c:x").is_err());
    }

    #[test]
    fn version_order() {
        assert_eq!(compare_versions("0.1.10", "0.1.9"), Ordering::Greater);
        assert_eq!(compare_versions("0.1.0", "0.1.0"), Ordering::Equal);
        assert_eq!(compare_versions("2026-11", "2026-12"), Ordering::Less);
        assert_eq!(compare_versions("1.0", "1.0.1"), Ordering::Less);
    }
}
