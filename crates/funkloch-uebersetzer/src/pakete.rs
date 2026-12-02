//! Sprachpakete: welche Dateien der Launcher übergibt und welche
//! Übersetzungsrichtungen damit möglich sind.
//!
//! Jede Datei eines Sprachpakets heißt `<von>-<nach>.<Mozilla-Name>.zst`, z. B.
//! `de-en.model.deen.intgemm.alphas.bin.zst` (Name aus dem Katalog, Fragment
//! `#datei=`, siehe `docs/uebersetzer.md`, „Paketformat“). Der Inhalt ist die
//! unveränderte, zstd-gepackte Datei aus Mozillas Speicher. Eine Richtung ist
//! vollständig mit genau einem Modell (`model.*.bin`), einer Shortlist
//! (`lex.*.bin`) und entweder einem Vokabular (`vocab.*.spm`) oder einem
//! Quell- und einem Zielvokabular (`srcvocab.*.spm`, `trgvocab.*.spm`).
//!
//! Mozilla hat nur Paare mit Englisch. Fehlt ein direktes Paar, wird über
//! Englisch übersetzt (der Worker macht das selbst, er braucht dafür
//! `<von>-en` und `en-<nach>`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Zwischensprache für Paare ohne direktes Modell.
pub const PIVOT: &str = "en";

/// Endung der gepackten Dateien.
const ZST: &str = ".zst";

/// Rolle einer Datei in einer Richtung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Art {
    /// `model.*.bin`
    Modell,
    /// `lex.*.bin` (Shortlist)
    Shortlist,
    /// `vocab.*.spm` (gemeinsames Vokabular)
    Vokabular,
    /// `srcvocab.*.spm`
    QuellVokabular,
    /// `trgvocab.*.spm`
    ZielVokabular,
}

impl Art {
    /// Rolle aus dem Mozilla-Dateinamen (ohne `.zst`).
    fn aus_name(name: &str) -> Option<Art> {
        let (anfang, ende) = (name.split('.').next()?, name.rsplit('.').next()?);
        match (anfang, ende) {
            ("model", "bin") => Some(Art::Modell),
            ("lex", "bin") => Some(Art::Shortlist),
            ("vocab", "spm") => Some(Art::Vokabular),
            ("srcvocab", "spm") => Some(Art::QuellVokabular),
            ("trgvocab", "spm") => Some(Art::ZielVokabular),
            _ => None,
        }
    }
}

/// Eine gepackte Datei aus einem Sprachpaket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Datei {
    /// Pfad der `.zst`-Datei (im Paketordner des Launchers).
    pub quelle: PathBuf,
    /// Name der entpackten Datei (Mozilla-Name, z. B. `model.deen.intgemm.alphas.bin`).
    pub name: String,
    /// Rolle.
    pub art: Art,
}

/// Eine Übersetzungsrichtung mit ihren Dateien.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Richtung {
    /// Ausgangssprache.
    pub von: String,
    /// Zielsprache.
    pub nach: String,
    /// Dateien (nach Rolle sortiert).
    pub dateien: Vec<Datei>,
}

impl Richtung {
    /// Ordnername im Zwischenspeicher und beim Worker: `<von>-<nach>`.
    pub fn ordner(&self) -> String {
        format!("{}-{}", self.von, self.nach)
    }
}

/// Ein mögliches Sprachpaar.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Paar {
    /// Ausgangssprache.
    pub von: String,
    /// Zielsprache.
    pub nach: String,
    /// Zwischensprache, wenn es kein direktes Modell gibt.
    pub ueber: Option<String>,
}

/// Ergebnis des Einlesens.
#[derive(Debug, Default)]
pub struct Pakete {
    /// Vollständige Richtungen, Schlüssel `(von, nach)`.
    pub richtungen: BTreeMap<(String, String), Richtung>,
    /// Dateien, mit denen nichts anzufangen ist (Name), mit Grund.
    pub unbrauchbar: Vec<(String, String)>,
}

/// Sprachcode wie beim Worker: 2–12 Zeichen, Buchstaben und `-`, nicht am Rand `-`.
pub fn code_ok(code: &str) -> bool {
    (2..=12).contains(&code.len())
        && code.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-')
        && !code.starts_with('-')
        && !code.ends_with('-')
        && !code.contains("--")
}

/// Zerlegt `<von>-<nach>.<name>.zst` in `(von, nach, name)`.
///
/// Sprachcodes können selbst `-` enthalten (`zh-Hans`); eindeutig wird es über
/// Englisch: `en-zh-Hans` ist en→zh-Hans, `zh-Hans-en` zh-Hans→en. Ohne
/// Englisch muss genau ein `-` dastehen.
pub fn zerlege(dateiname: &str) -> Option<(String, String, String)> {
    let ohne = dateiname.strip_suffix(ZST)?;
    let (paar, name) = ohne.split_once('.')?;
    let name_ok = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        && !name.starts_with('.')
        && !name.contains("..");
    if !name_ok {
        return None;
    }
    let (von, nach) = if let Some(rest) = paar.strip_prefix("en-") {
        (PIVOT, rest)
    } else if let Some(rest) = paar.strip_suffix("-en") {
        (rest, PIVOT)
    } else if paar.matches('-').count() == 1 {
        paar.split_once('-')?
    } else {
        return None;
    };
    (code_ok(von) && code_ok(nach) && von != nach)
        .then(|| (von.to_string(), nach.to_string(), name.to_string()))
}

/// Liest die vom Launcher übergebenen Dateien (`--pack`, auch Ordner mit solchen
/// Dateien – praktisch zum Ausprobieren).
pub fn einlesen(pfade: &[PathBuf]) -> Pakete {
    let mut dateien = Vec::new();
    let mut unbrauchbar = Vec::new();
    for p in pfade {
        if p.is_dir() {
            let mut inhalt: Vec<PathBuf> = std::fs::read_dir(p)
                .map(|rd| rd.flatten().map(|e| e.path()).collect())
                .unwrap_or_default();
            inhalt.sort();
            for d in inhalt.into_iter().filter(|d| d.is_file()) {
                // In Ordnern zählen nur Dateien, die wie Sprachpaket-Dateien heißen.
                if name_von(&d).is_some_and(|n| zerlege(&n).is_some()) {
                    dateien.push(d);
                }
            }
        } else {
            dateien.push(p.clone());
        }
    }
    let mut je_richtung: BTreeMap<(String, String), Vec<Datei>> = BTreeMap::new();
    for quelle in dateien {
        let name = name_von(&quelle).unwrap_or_default();
        if !quelle.is_file() {
            unbrauchbar.push((name, "Datei fehlt".into()));
            continue;
        }
        let Some((von, nach, mozilla)) = zerlege(&name) else {
            unbrauchbar.push((name, "Dateiname passt nicht zum Sprachpaket-Format".into()));
            continue;
        };
        let Some(art) = Art::aus_name(&mozilla) else {
            unbrauchbar.push((name, "unbekannte Modelldatei".into()));
            continue;
        };
        je_richtung.entry((von, nach)).or_default().push(Datei {
            quelle,
            name: mozilla,
            art,
        });
    }
    let mut richtungen = BTreeMap::new();
    for ((von, nach), mut dateien) in je_richtung {
        dateien.sort_by(|a, b| a.art.cmp(&b.art).then(a.name.cmp(&b.name)));
        match vollstaendig(&dateien) {
            Ok(()) => {
                richtungen.insert((von.clone(), nach.clone()), Richtung { von, nach, dateien });
            }
            Err(grund) => {
                for d in dateien {
                    unbrauchbar.push((name_von(&d.quelle).unwrap_or_default(), grund.clone()));
                }
            }
        }
    }
    Pakete {
        richtungen,
        unbrauchbar,
    }
}

fn name_von(p: &Path) -> Option<String> {
    p.file_name().map(|n| n.to_string_lossy().into_owned())
}

/// Genau ein Modell, eine Shortlist und ein Vokabular (oder Quell- plus Zielvokabular).
fn vollstaendig(dateien: &[Datei]) -> Result<(), String> {
    let n = |a: Art| dateien.iter().filter(|d| d.art == a).count();
    let (m, l, v, s, t) = (
        n(Art::Modell),
        n(Art::Shortlist),
        n(Art::Vokabular),
        n(Art::QuellVokabular),
        n(Art::ZielVokabular),
    );
    if m != 1 || l != 1 {
        return Err(format!(
            "Richtung unvollständig oder doppelt ({m} Modelle, {l} Shortlists)"
        ));
    }
    if (v, s, t) == (1, 0, 0) || (v, s, t) == (0, 1, 1) {
        Ok(())
    } else {
        Err("Vokabular fehlt oder ist doppelt".into())
    }
}

impl Pakete {
    /// Alle möglichen Paare: direkt, sonst über Englisch.
    pub fn paare(&self) -> Vec<Paar> {
        let r: BTreeSet<(&str, &str)> = self
            .richtungen
            .keys()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        let mut sprachen: BTreeSet<&str> = BTreeSet::new();
        for (a, b) in &r {
            sprachen.insert(a);
            sprachen.insert(b);
        }
        let mut out = Vec::new();
        for &von in &sprachen {
            for &nach in &sprachen {
                if von == nach {
                    continue;
                }
                if r.contains(&(von, nach)) {
                    out.push(Paar {
                        von: von.into(),
                        nach: nach.into(),
                        ueber: None,
                    });
                } else if von != PIVOT
                    && nach != PIVOT
                    && r.contains(&(von, PIVOT))
                    && r.contains(&(PIVOT, nach))
                {
                    out.push(Paar {
                        von: von.into(),
                        nach: nach.into(),
                        ueber: Some(PIVOT.into()),
                    });
                }
            }
        }
        out
    }

    /// Das Paar `von → nach`, falls möglich.
    pub fn paar(&self, von: &str, nach: &str) -> Option<Paar> {
        self.paare()
            .into_iter()
            .find(|p| p.von == von && p.nach == nach)
    }

    /// Richtungen, die der Worker für ein Paar braucht (eine oder zwei).
    pub fn benoetigt(&self, paar: &Paar) -> Vec<&Richtung> {
        let key = |a: &str, b: &str| (a.to_string(), b.to_string());
        match &paar.ueber {
            None => self
                .richtungen
                .get(&key(&paar.von, &paar.nach))
                .into_iter()
                .collect(),
            Some(z) => [key(&paar.von, z), key(z, &paar.nach)]
                .iter()
                .filter_map(|k| self.richtungen.get(k))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dateinamen_zerlegen() {
        let z = |s| zerlege(s).map(|(a, b, c)| format!("{a}|{b}|{c}"));
        assert_eq!(
            z("de-en.model.deen.intgemm.alphas.bin.zst").as_deref(),
            Some("de|en|model.deen.intgemm.alphas.bin")
        );
        assert_eq!(
            z("en-zh-Hans.srcvocab.enzh.spm.zst").as_deref(),
            Some("en|zh-Hans|srcvocab.enzh.spm")
        );
        assert_eq!(
            z("zh-Hans-en.lex.50.50.zhen.s2t.bin.zst").as_deref(),
            Some("zh-Hans|en|lex.50.50.zhen.s2t.bin")
        );
        assert_eq!(
            z("de-fr.vocab.defr.spm.zst").as_deref(),
            Some("de|fr|vocab.defr.spm")
        );
        for bad in [
            "87ba9213-f69e-4e31-9251-aa2e297d1f26.zst", // alter Launcher: UUID-Name
            "de-en.model.deen.intgemm.alphas.bin",      // ohne .zst
            "de-en..zst",
            "de-en.zst",
            "en-en.vocab.spm.zst",
            "a-b-c.vocab.spm.zst",
            "de-en.x/y.spm.zst",
            "de-e1.vocab.spm.zst",
            "de-en.vocab..spm.zst",
        ] {
            assert!(zerlege(bad).is_none(), "{bad}");
        }
    }

    fn leg(dir: &Path, namen: &[&str]) -> Vec<PathBuf> {
        namen
            .iter()
            .map(|n| {
                let p = dir.join(n);
                std::fs::write(&p, b"x").unwrap();
                p
            })
            .collect()
    }

    fn richtung(von: &str, nach: &str) -> [String; 3] {
        let k = format!("{}{}", &von[..2], &nach[..2]);
        [
            format!("{von}-{nach}.model.{k}.intgemm.alphas.bin.zst"),
            format!("{von}-{nach}.lex.50.50.{k}.s2t.bin.zst"),
            format!("{von}-{nach}.vocab.{k}.spm.zst"),
        ]
    }

    #[test]
    fn richtungen_und_pivot() {
        let t = tempfile::tempdir().unwrap();
        let mut namen: Vec<String> = Vec::new();
        for (a, b) in [("de", "en"), ("en", "de"), ("en", "fr"), ("fr", "en")] {
            namen.extend(richtung(a, b));
        }
        // CJK: zwei Vokabulare
        namen.extend([
            "en-zh-Hans.model.enzh.intgemm.alphas.bin.zst".to_string(),
            "en-zh-Hans.lex.50.50.enzh.s2t.bin.zst".to_string(),
            "en-zh-Hans.srcvocab.enzh.spm.zst".to_string(),
            "en-zh-Hans.trgvocab.enzh.spm.zst".to_string(),
        ]);
        // unvollständig: nur Modell
        namen.push("en-uk.model.enuk.intgemm.alphas.bin.zst".into());
        namen.push("uuid-von-altem-launcher.zst".into());
        let refs: Vec<&str> = namen.iter().map(String::as_str).collect();
        let pfade = leg(t.path(), &refs);
        let p = einlesen(&pfade);
        let keys: Vec<String> = p.richtungen.values().map(Richtung::ordner).collect();
        assert_eq!(keys, ["de-en", "en-de", "en-fr", "en-zh-Hans", "fr-en"]);
        assert_eq!(p.unbrauchbar.len(), 2, "{:?}", p.unbrauchbar);

        let paare = p.paare();
        let s: Vec<String> = paare
            .iter()
            .map(|x| {
                format!(
                    "{}>{}{}",
                    x.von,
                    x.nach,
                    x.ueber
                        .as_deref()
                        .map(|u| format!("/{u}"))
                        .unwrap_or_default()
                )
            })
            .collect();
        assert_eq!(
            s,
            [
                "de>en",
                "de>fr/en",
                "de>zh-Hans/en",
                "en>de",
                "en>fr",
                "en>zh-Hans",
                "fr>de/en",
                "fr>en",
                "fr>zh-Hans/en"
            ]
        );
        // zh-Hans → x geht nicht (kein zh-Hans-en)
        assert!(p.paar("zh-Hans", "de").is_none());
        let pivot = p.paar("de", "fr").unwrap();
        let ben: Vec<String> = p.benoetigt(&pivot).iter().map(|r| r.ordner()).collect();
        assert_eq!(ben, ["de-en", "en-fr"]);
        let direkt = p.paar("en", "de").unwrap();
        assert_eq!(p.benoetigt(&direkt).len(), 1);
    }

    #[test]
    fn ordner_und_fehlende_dateien() {
        let t = tempfile::tempdir().unwrap();
        let r = richtung("de", "en");
        let refs: Vec<&str> = r.iter().map(String::as_str).collect();
        leg(t.path(), &refs);
        std::fs::write(t.path().join("liesmich.txt"), b"x").unwrap();
        let p = einlesen(&[t.path().to_path_buf(), t.path().join("fehlt.zst")]);
        assert_eq!(p.richtungen.len(), 1);
        assert_eq!(
            p.unbrauchbar,
            [("fehlt.zst".to_string(), "Datei fehlt".to_string())]
        );
        // doppelte Datei derselben Rolle macht die Richtung unbrauchbar
        let doppelt = t.path().join("de-en.model.zweites.bin.zst");
        std::fs::write(&doppelt, b"x").unwrap();
        let p = einlesen(&[t.path().to_path_buf()]);
        assert!(p.richtungen.is_empty());
        assert_eq!(p.unbrauchbar.len(), 4);
    }

    #[test]
    fn codes() {
        for ok in ["de", "en", "zh-Hans", "zh-Hant", "nn"] {
            assert!(code_ok(ok), "{ok}");
        }
        for bad in [
            "d",
            "",
            "-de",
            "de-",
            "de--x",
            "../x",
            "de en",
            "abcdefghijklm",
        ] {
            assert!(!code_ok(bad), "{bad}");
        }
    }
}
