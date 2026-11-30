//! Sprachmodelle finden: `--pack` nennt `.gguf`-Dateien oder Ordner damit.

use std::path::{Path, PathBuf};

use crate::gguf;

/// Ein Sprachmodell (eine GGUF-Datei, ggf. die erste von mehreren Teilen).
#[derive(Debug, Clone)]
pub struct Model {
    /// Kurzname für Adressen und Auswahl (aus dem Dateinamen).
    pub id: String,
    /// Anzeigename.
    pub name: String,
    /// Pfad (bei geteilten Dateien der erste Teil).
    pub path: PathBuf,
    /// Größe in Byte (alle Teile zusammen).
    pub size: u64,
    /// Metadaten.
    pub info: gguf::Info,
}

/// Sucht alle Modelle. Kaputte Dateien und Beiwerk (Bild-Projektoren usw.)
/// werden mit Meldung übersprungen.
pub fn load(paths: &[PathBuf]) -> (Vec<Model>, Vec<String>) {
    let mut files = Vec::new();
    let mut warnings = Vec::new();
    for p in paths {
        if p.is_dir() {
            match std::fs::read_dir(p) {
                Ok(rd) => {
                    let mut v: Vec<PathBuf> = rd
                        .flatten()
                        .map(|e| e.path())
                        .filter(|f| f.is_file() && is_gguf(f))
                        .collect();
                    v.sort();
                    files.extend(v);
                }
                Err(e) => warnings.push(format!("{}: {e}", p.display())),
            }
        } else if p.is_file() {
            files.push(p.clone());
        } else {
            warnings.push(format!("{}: nicht gefunden", p.display()));
        }
    }
    let mut out: Vec<Model> = Vec::new();
    for f in files {
        let fname = f
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let lower = fname.to_ascii_lowercase();
        if lower.starts_with("mmproj") || lower.starts_with("mtp-") {
            continue;
        }
        let (part, parts) = split_part(&fname);
        if part > 1 {
            continue;
        }
        let info = match gguf::read(&f) {
            Ok(i) => i,
            Err(e) => {
                warnings.push(format!("{}: {e}", f.display()));
                continue;
            }
        };
        if info.is_auxiliary() {
            continue;
        }
        let mut size = std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
        if parts > 1 {
            for n in 2..=parts {
                let other = f.with_file_name(fname.replace(
                    &format!("-00001-of-{parts:05}"),
                    &format!("-{n:05}-of-{parts:05}"),
                ));
                match std::fs::metadata(&other) {
                    Ok(m) => size += m.len(),
                    Err(_) => {
                        warnings.push(format!("{}: Teil {n} von {parts} fehlt", f.display()));
                        size = 0;
                        break;
                    }
                }
            }
            if size == 0 {
                continue;
            }
        }
        let stem = fname
            .strip_suffix(".gguf")
            .or_else(|| fname.strip_suffix(".GGUF"))
            .unwrap_or(&fname)
            .to_string();
        let mut id = slug(&stem);
        let mut n = 2;
        while out.iter().any(|m| m.id == id) {
            id = format!("{}-{n}", slug(&stem));
            n += 1;
        }
        let name = info
            .name
            .clone()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| stem.clone());
        out.push(Model {
            id,
            name,
            path: f,
            size,
            info,
        });
    }
    (out, warnings)
}

fn is_gguf(p: &Path) -> bool {
    p.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("gguf"))
}

/// `name-00001-of-00003.gguf` → (1, 3); sonst (1, 1).
fn split_part(fname: &str) -> (u32, u32) {
    let stem = fname.trim_end_matches(".gguf").trim_end_matches(".GGUF");
    let b = stem.as_bytes();
    // „-NNNNN-of-NNNNN“ = 15 Zeichen am Ende
    if b.len() > 15 && &stem[b.len() - 9..b.len() - 5] == "-of-" && b[b.len() - 15] == b'-' {
        let a = stem[b.len() - 14..b.len() - 9].parse().ok();
        let z = stem[b.len() - 5..].parse().ok();
        if let (Some(a), Some(z)) = (a, z) {
            return (a, z);
        }
    }
    (1, 1)
}

/// Kurzname: Kleinbuchstaben, Ziffern, Bindestrich.
fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let t = out.trim_matches('-');
    if t.is_empty() {
        "modell".into()
    } else {
        t.chars().take(64).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gguf::{test_file, TestValue};

    #[test]
    fn finds_models_and_skips_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let model = test_file(&[
            ("general.architecture", TestValue::Str("llama")),
            ("general.name", TestValue::Str("Mini 1B")),
        ]);
        std::fs::write(d.join("Mini-1B-Q4_K_M.gguf"), &model).unwrap();
        std::fs::write(d.join("mmproj-Mini.gguf"), &model).unwrap();
        std::fs::write(d.join("kaputt.gguf"), b"nicht gguf").unwrap();
        std::fs::write(d.join("notiz.txt"), b"x").unwrap();
        let clip = test_file(&[("general.architecture", TestValue::Str("clip"))]);
        std::fs::write(d.join("projektor.gguf"), clip).unwrap();
        std::fs::write(d.join("Gross-00001-of-00002.gguf"), &model).unwrap();
        std::fs::write(d.join("Gross-00002-of-00002.gguf"), b"rest").unwrap();
        let (m, w) = load(&[d.to_path_buf(), d.join("gibtsnicht.gguf")]);
        let ids: Vec<_> = m.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["gross-00001-of-00002", "mini-1b-q4-k-m"]);
        assert_eq!(m[1].name, "Mini 1B");
        assert_eq!(m[0].size, model.len() as u64 + 4);
        assert_eq!(w.len(), 2, "{w:?}");
    }

    #[test]
    fn split_names() {
        assert_eq!(split_part("a-00001-of-00003.gguf"), (1, 3));
        assert_eq!(split_part("a-00002-of-00003.gguf"), (2, 3));
        assert_eq!(split_part("a.gguf"), (1, 1));
        assert_eq!(slug("Ministral 3 (3B)"), "ministral-3-3b");
    }
}
