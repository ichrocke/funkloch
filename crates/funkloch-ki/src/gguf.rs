//! Liest die Metadaten einer GGUF-Datei (Format von llama.cpp): Name, Lizenz,
//! Kontextlänge und die Maße, aus denen sich der Speicherbedarf des
//! Kontexts schätzen lässt. Tensoren werden nicht gelesen.
//!
//! Aufbau: `GGUF`, Version (u32), Anzahl Tensoren (u64), Anzahl Einträge (u64),
//! dann Einträge aus Schlüssel (Zeichenkette), Typ (u32) und Wert.

use std::collections::HashMap;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// Höchstzahl an Einträgen (Schutz vor kaputten Dateien).
const MAX_ENTRIES: u64 = 100_000;
/// Längere Zeichenketten werden übersprungen statt gelesen.
const MAX_STRING: u64 = 64 * 1024;

/// Rechenblock von llama-server (`--ubatch-size`, Standard).
const UBATCH: u64 = 512;

/// Was wir aus einer GGUF-Datei wissen wollen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Info {
    /// `general.name`; steht dort nur ein Platzhalter (Googles Gemma-4-Dateien:
    /// „Hf“), der Name des Ausgangsmodells.
    pub name: Option<String>,
    /// `general.architecture`, z. B. `llama`, `mistral3`, `gemma4`
    pub architecture: Option<String>,
    /// `general.license`, z. B. `apache-2.0`
    pub license: Option<String>,
    /// `general.license.link`
    pub license_link: Option<String>,
    /// `general.size_label`, z. B. `3B`
    pub size_label: Option<String>,
    /// Kontextlänge, für die das Modell trainiert ist.
    pub context_length: Option<u64>,
    /// Anzahl der Schichten.
    pub block_count: Option<u64>,
    /// Aufmerksamkeitsköpfe.
    pub head_count: Option<u64>,
    /// Köpfe für Schlüssel/Werte (GQA); bestimmt die Größe des Kontextspeichers.
    pub head_count_kv: Option<u64>,
    /// Breite der Einbettung.
    pub embedding_length: Option<u64>,
    /// Breite eines Schlüssels pro Kopf.
    pub key_length: Option<u64>,
    /// Breite eines Werts pro Kopf.
    pub value_length: Option<u64>,
    /// Gleitendes Fenster (Token): Manche Schichten merken sich nur so viel.
    pub sliding_window: Option<u64>,
    /// Welche Schichten das gleitende Fenster benutzen.
    pub sliding_layers: Vec<bool>,
    /// Breite eines Schlüssels pro Kopf in Schichten mit gleitendem Fenster.
    pub key_length_swa: Option<u64>,
    /// Breite eines Werts pro Kopf in Schichten mit gleitendem Fenster.
    pub value_length_swa: Option<u64>,
    /// So viele der letzten Schichten benutzen den Speicher früherer mit.
    pub shared_kv_layers: Option<u64>,
    /// Bringt die Datei eine Chat-Vorlage mit?
    pub has_chat_template: bool,
}

impl Info {
    /// Geschätzter Speicher für den Kontext (KV-Cache, f16) in Byte für `ctx` Token.
    /// `None`, wenn die Maße fehlen.
    pub fn kv_bytes(&self, ctx: u64) -> Option<u64> {
        let layers = self.block_count?;
        let heads = self.head_count?;
        let kv_heads = self.head_count_kv.unwrap_or(heads);
        let per_head = self
            .key_length
            .or_else(|| Some(self.embedding_length? / heads.max(1)))?;
        let v_head = self.value_length.unwrap_or(per_head);
        let own = layers.saturating_sub(self.shared_kv_layers.unwrap_or(0));
        // Schichten mit gleitendem Fenster (Gemma) brauchen nur Fenster + Rechenblock.
        let sliding = match self.sliding_window {
            Some(_) => self
                .sliding_layers
                .iter()
                .take(usize::try_from(own).unwrap_or(usize::MAX))
                .filter(|s| **s)
                .count() as u64,
            None => 0,
        };
        let window = ctx.min(self.sliding_window.unwrap_or(0).saturating_add(UBATCH));
        let swa_head =
            self.key_length_swa.unwrap_or(per_head) + self.value_length_swa.unwrap_or(v_head);
        let bytes = |layers: u64, head: u64, tokens: u64| {
            layers
                .saturating_mul(kv_heads)
                .saturating_mul(head)
                .saturating_mul(2)
                .saturating_mul(tokens)
        };
        Some(
            bytes(own - sliding, per_head + v_head, ctx)
                .saturating_add(bytes(sliding, swa_head, window)),
        )
    }

    /// Ist das ein Beiwerk (Bild-Projektor, Vorhersagekopf) statt eines Chat-Modells?
    pub fn is_auxiliary(&self) -> bool {
        matches!(self.architecture.as_deref(), Some("clip" | "mtp"))
    }
}

#[derive(Debug)]
enum Value {
    Int(u64),
    Str(String),
    Bools(Vec<bool>),
    Other,
}

/// Liest die Metadaten. Fehler als kurzer Text (für Meldungen auf stderr).
pub fn read(path: &Path) -> Result<Info, String> {
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    read_from(BufReader::with_capacity(64 * 1024, f))
}

/// Liest die Metadaten aus einem Datenstrom.
pub fn read_from<R: Read + Seek>(mut r: R) -> Result<Info, String> {
    let mut magic = [0u8; 4];
    r.read_exact(&mut magic)
        .map_err(|_| "Datei zu kurz".to_string())?;
    if &magic != b"GGUF" {
        return Err("keine GGUF-Datei".into());
    }
    let version = u32_le(&mut r)?;
    if !(2..=3).contains(&version) {
        return Err(format!("GGUF-Version {version} wird nicht unterstützt"));
    }
    let _tensors = u64_le(&mut r)?;
    let entries = u64_le(&mut r)?;
    if entries > MAX_ENTRIES {
        return Err("zu viele Metadaten-Einträge".into());
    }
    let mut ints: HashMap<String, u64> = HashMap::new();
    let mut strs: HashMap<String, String> = HashMap::new();
    let mut bools: HashMap<String, Vec<bool>> = HashMap::new();
    let mut has_template = false;
    for _ in 0..entries {
        let key = string(&mut r)?.ok_or("Schlüssel zu lang")?;
        let ty = u32_le(&mut r)?;
        if key == "tokenizer.chat_template" {
            has_template = true;
        }
        match value(&mut r, ty, 0)? {
            Value::Int(v) => {
                ints.insert(key, v);
            }
            Value::Str(s) => {
                strs.insert(key, s);
            }
            Value::Bools(b) => {
                bools.insert(key, b);
            }
            Value::Other => {}
        }
    }
    let arch = strs.get("general.architecture").cloned();
    let num = |suffix: &str| -> Option<u64> {
        let a = arch.as_deref()?;
        ints.get(&format!("{a}.{suffix}")).copied()
    };
    Ok(Info {
        name: strs
            .get("general.name")
            .filter(|n| !is_placeholder(n))
            .or_else(|| strs.get("general.base_model.0.name"))
            .map(|n| n.trim().trim_end_matches(" It").to_string()),
        license: strs.get("general.license").cloned(),
        license_link: strs.get("general.license.link").cloned(),
        size_label: strs.get("general.size_label").cloned(),
        context_length: num("context_length"),
        block_count: num("block_count"),
        head_count: num("attention.head_count"),
        head_count_kv: num("attention.head_count_kv"),
        embedding_length: num("embedding_length"),
        key_length: num("attention.key_length"),
        value_length: num("attention.value_length"),
        sliding_window: num("attention.sliding_window"),
        sliding_layers: arch
            .as_deref()
            .and_then(|a| bools.remove(&format!("{a}.attention.sliding_window_pattern")))
            .unwrap_or_default(),
        key_length_swa: num("attention.key_length_swa"),
        value_length_swa: num("attention.value_length_swa"),
        shared_kv_layers: num("attention.shared_kv_layers"),
        has_chat_template: has_template,
        architecture: arch,
    })
}

/// Nichtssagender Name, wie ihn Umwandlungsprogramme aus dem Ordnernamen bilden.
fn is_placeholder(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "" | "hf" | "model" | "models" | "output" | "checkpoint" | "snapshot"
    )
}

fn u32_le(r: &mut impl Read) -> Result<u32, String> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b).map_err(|_| "Datei endet zu früh")?;
    Ok(u32::from_le_bytes(b))
}

fn u64_le(r: &mut impl Read) -> Result<u64, String> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b).map_err(|_| "Datei endet zu früh")?;
    Ok(u64::from_le_bytes(b))
}

fn skip<R: Read + Seek>(r: &mut R, n: u64) -> Result<(), String> {
    let n = i64::try_from(n).map_err(|_| "ungültige Länge")?;
    r.seek(SeekFrom::Current(n)).map_err(|e| e.to_string())?;
    Ok(())
}

/// Zeichenkette lesen; zu lange werden übersprungen (`None`).
fn string<R: Read + Seek>(r: &mut R) -> Result<Option<String>, String> {
    let len = u64_le(r)?;
    if len > MAX_STRING {
        skip(r, len)?;
        return Ok(None);
    }
    let mut b = vec![0u8; usize::try_from(len).map_err(|_| "ungültige Länge")?];
    r.read_exact(&mut b).map_err(|_| "Datei endet zu früh")?;
    Ok(Some(String::from_utf8_lossy(&b).into_owned()))
}

fn value<R: Read + Seek>(r: &mut R, ty: u32, depth: u8) -> Result<Value, String> {
    let fixed = |n: u64, r: &mut R| -> Result<u64, String> {
        let mut b = [0u8; 8];
        let n_us = usize::try_from(n).map_err(|_| "ungültige Länge")?;
        r.read_exact(&mut b[..n_us])
            .map_err(|_| "Datei endet zu früh")?;
        Ok(u64::from_le_bytes(b))
    };
    Ok(match ty {
        // u8, u16, u32, u64 (vorzeichenlos)
        0 => Value::Int(fixed(1, r)?),
        2 => Value::Int(fixed(2, r)?),
        4 => Value::Int(fixed(4, r)?),
        10 => Value::Int(fixed(8, r)?),
        // i8, i16, i32, i64: negative Werte sind für uns bedeutungslos
        1 | 3 | 5 | 11 => {
            let n = match ty {
                1 => 1,
                3 => 2,
                5 => 4,
                _ => 8,
            };
            let raw = fixed(n, r)?;
            let bits = n * 8;
            let negative = raw >> (bits - 1) & 1 == 1;
            if negative {
                Value::Other
            } else {
                Value::Int(raw)
            }
        }
        // f32, bool, f64
        6 => {
            skip(r, 4)?;
            Value::Other
        }
        7 => {
            skip(r, 1)?;
            Value::Other
        }
        12 => {
            skip(r, 8)?;
            Value::Other
        }
        8 => match string(r)? {
            Some(s) => Value::Str(s),
            None => Value::Other,
        },
        9 => {
            if depth > 2 {
                return Err("zu tief verschachtelt".into());
            }
            let inner = u32_le(r)?;
            let count = u64_le(r)?;
            let width: Option<u64> = match inner {
                0 | 1 | 7 => Some(1),
                2 | 3 => Some(2),
                4..=6 => Some(4),
                10..=12 => Some(8),
                _ => None,
            };
            let integer = matches!(inner, 0..=5 | 10 | 11);
            match width {
                // Kurze Ganzzahl-Felder (z. B. head_count_kv je Schicht): Maximum.
                Some(_) if integer && count <= 4096 => {
                    let mut max = None;
                    for _ in 0..count {
                        if let Value::Int(v) = value(r, inner, depth + 1)? {
                            max = Some(max.map_or(v, |m: u64| m.max(v)));
                        }
                    }
                    max.map_or(Value::Other, Value::Int)
                }
                // Kurze Ja/Nein-Felder (z. B. sliding_window_pattern je Schicht).
                Some(_) if inner == 7 && count <= 4096 => {
                    let mut b = vec![0u8; usize::try_from(count).map_err(|_| "ungültige Länge")?];
                    r.read_exact(&mut b).map_err(|_| "Datei endet zu früh")?;
                    Value::Bools(b.into_iter().map(|x| x != 0).collect())
                }
                // Sonst feste Breite: in einem Stück überspringen.
                Some(w) => {
                    skip(r, count.checked_mul(w).ok_or("ungültige Länge")?)?;
                    Value::Other
                }
                None => {
                    for _ in 0..count {
                        value(r, inner, depth + 1)?;
                    }
                    Value::Other
                }
            }
        }
        other => return Err(format!("unbekannter Werttyp {other}")),
    })
}

/// Baut eine kleine GGUF-Datei (nur Metadaten) für Tests.
#[cfg(test)]
pub fn test_file(entries: &[(&str, TestValue)]) -> Vec<u8> {
    let mut b = b"GGUF".to_vec();
    b.extend_from_slice(&3u32.to_le_bytes());
    b.extend_from_slice(&0u64.to_le_bytes());
    b.extend_from_slice(&(entries.len() as u64).to_le_bytes());
    let s = |b: &mut Vec<u8>, t: &str| {
        b.extend_from_slice(&(t.len() as u64).to_le_bytes());
        b.extend_from_slice(t.as_bytes());
    };
    for (k, v) in entries {
        s(&mut b, k);
        match v {
            TestValue::U32(n) => {
                b.extend_from_slice(&4u32.to_le_bytes());
                b.extend_from_slice(&n.to_le_bytes());
            }
            TestValue::Str(t) => {
                b.extend_from_slice(&8u32.to_le_bytes());
                s(&mut b, t);
            }
            TestValue::Strs(list) => {
                b.extend_from_slice(&9u32.to_le_bytes());
                b.extend_from_slice(&8u32.to_le_bytes());
                b.extend_from_slice(&(list.len() as u64).to_le_bytes());
                for t in *list {
                    s(&mut b, t);
                }
            }
            TestValue::Bools(list) => {
                b.extend_from_slice(&9u32.to_le_bytes());
                b.extend_from_slice(&7u32.to_le_bytes());
                b.extend_from_slice(&(list.len() as u64).to_le_bytes());
                b.extend(list.iter().map(|x| u8::from(*x)));
            }
            TestValue::F32(x) => {
                b.extend_from_slice(&6u32.to_le_bytes());
                b.extend_from_slice(&x.to_le_bytes());
            }
        }
    }
    b
}

/// Werte für [`test_file`].
#[cfg(test)]
pub enum TestValue {
    U32(u32),
    Str(&'static str),
    Strs(&'static [&'static str]),
    Bools(&'static [bool]),
    F32(f32),
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn reads_metadata() {
        let data = test_file(&[
            ("general.architecture", TestValue::Str("llama")),
            ("general.name", TestValue::Str("Testmodell 1B")),
            ("general.license", TestValue::Str("apache-2.0")),
            ("llama.context_length", TestValue::U32(32768)),
            ("llama.block_count", TestValue::U32(16)),
            ("llama.attention.head_count", TestValue::U32(32)),
            ("llama.attention.head_count_kv", TestValue::U32(8)),
            ("llama.embedding_length", TestValue::U32(2048)),
            ("llama.rope.freq_base", TestValue::F32(10000.0)),
            ("tokenizer.ggml.tokens", TestValue::Strs(&["a", "b", "c"])),
            ("tokenizer.chat_template", TestValue::Str("{{ messages }}")),
        ]);
        let i = read_from(Cursor::new(data)).unwrap();
        assert_eq!(i.name.as_deref(), Some("Testmodell 1B"));
        assert_eq!(i.license.as_deref(), Some("apache-2.0"));
        assert_eq!(i.context_length, Some(32768));
        assert!(i.has_chat_template);
        // 16 Schichten × 8 Köpfe × (64 + 64) × 2 Byte × 1000 Token
        assert_eq!(i.kv_bytes(1000), Some(16 * 8 * 128 * 2 * 1000));
        assert!(!i.is_auxiliary());
    }

    /// Gemma 4: Platzhalter als Name, gleitendes Fenster, gemeinsame Schichten.
    #[test]
    fn reads_gemma4() {
        let data = test_file(&[
            ("general.architecture", TestValue::Str("gemma4")),
            ("general.name", TestValue::Str("Hf")),
            (
                "general.base_model.0.name",
                TestValue::Str("Gemma 4 E4B It"),
            ),
            ("gemma4.block_count", TestValue::U32(6)),
            ("gemma4.attention.head_count", TestValue::U32(8)),
            ("gemma4.attention.head_count_kv", TestValue::U32(2)),
            ("gemma4.attention.key_length", TestValue::U32(512)),
            ("gemma4.attention.value_length", TestValue::U32(512)),
            ("gemma4.attention.key_length_swa", TestValue::U32(256)),
            ("gemma4.attention.value_length_swa", TestValue::U32(256)),
            ("gemma4.attention.sliding_window", TestValue::U32(512)),
            ("gemma4.attention.shared_kv_layers", TestValue::U32(2)),
            (
                "gemma4.attention.sliding_window_pattern",
                TestValue::Bools(&[true, true, false, true, true, false]),
            ),
        ]);
        let i = read_from(Cursor::new(data)).unwrap();
        assert_eq!(i.name.as_deref(), Some("Gemma 4 E4B"));
        // Eigener Speicher nur für die ersten 4 Schichten: 3 mit Fenster, 1 ganz.
        let ganz = 2 * (512 + 512) * 2 * 8192;
        let fenster = 3 * 2 * (256 + 256) * 2 * (512 + 512);
        assert_eq!(i.kv_bytes(8192), Some(ganz + fenster));
        // Kleiner Kontext: das Fenster ist nie größer als der Kontext.
        assert_eq!(
            i.kv_bytes(100),
            Some(2 * 1024 * 2 * 100 + 3 * 2 * 512 * 2 * 100)
        );
    }

    #[test]
    fn rejects_garbage() {
        assert!(read_from(Cursor::new(b"GGML1234".to_vec())).is_err());
        assert!(read_from(Cursor::new(b"GG".to_vec())).is_err());
        let mut d = test_file(&[("general.name", TestValue::Str("x"))]);
        d.truncate(d.len() - 1);
        assert!(read_from(Cursor::new(d)).is_err());
    }
}
