//! Pakete: welche Dateien der Launcher übergibt und was damit geht
//! (Paketformate: `docs/sprache.md`, Abschnitt „Modul“).
//!
//! - **Spracherkennung:** die unveränderte ggml-Datei von whisper.cpp, Name
//!   `ggml-<modell>.bin` (z. B. `ggml-small-q5_1.bin`). Die Stufe ergibt sich aus
//!   dem Namen: `tiny`/`base` = klein, `small` = mittel, `medium`/`large…` = groß.
//!   Modelle mit `.en` im Namen können nur Englisch.
//! - **Stimme:** vier Dateien mit gemeinsamem Stamm (Piper-Name, z. B.
//!   `de_DE-kerstin-medium`): `<stamm>.onnx`, `<stamm>.tokens.txt`,
//!   `<stamm>.stimme.json` (Beschreibung, siehe [`Beschreibung`]) und
//!   `<stamm>.MODEL_CARD.txt` (Herkunft und Lizenz). Erzeugt von
//!   `packaging/sprache/stimme-umwandeln.py`.
//!
//! Alles andere wird als „unbrauchbar“ gemeldet, mit Grund.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// Format der Beschreibungsdatei, das dieses Programm versteht.
pub const FORMAT: u64 = 1;

/// Anfang jeder ggml-Datei von whisper.cpp (`0x67676d6c` als Little Endian).
const GGML_MAGIC: &[u8; 4] = b"lmgg";

/// Größenstufe eines Erkennungsmodells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Stufe {
    /// tiny, base: schnell, ungenauer.
    Klein,
    /// small: Standard.
    Mittel,
    /// medium, large, turbo: genau, braucht viel Speicher.
    Gross,
}

impl Stufe {
    /// Name in der Schnittstelle.
    pub fn name(self) -> &'static str {
        match self {
            Stufe::Klein => "klein",
            Stufe::Mittel => "mittel",
            Stufe::Gross => "gross",
        }
    }

    /// Aus dem Namen in der Schnittstelle.
    pub fn aus_name(s: &str) -> Option<Stufe> {
        match s {
            "klein" => Some(Stufe::Klein),
            "mittel" => Some(Stufe::Mittel),
            "gross" | "groß" => Some(Stufe::Gross),
            _ => None,
        }
    }
}

/// Ein Erkennungsmodell (ggml-Datei für whisper.cpp).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SttModell {
    /// Pfad der Datei.
    pub datei: PathBuf,
    /// Dateiname.
    pub name: String,
    /// Größenstufe.
    pub stufe: Stufe,
    /// Größe in Bytes.
    pub groesse: u64,
    /// Nur Englisch (`.en`-Modelle)?
    pub nur_englisch: bool,
}

/// Wie aus Text die Eingabe der Stimme wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phoneme {
    /// Lautschrift (IPA) vom Programm eSpeak NG.
    Espeak,
    /// Die Zeichen des Textes selbst (z. B. die ukrainische Piper-Stimme).
    Zeichen,
}

/// Inhalt von `<stamm>.stimme.json` (Format 1).
#[derive(Debug, Clone, PartialEq)]
pub struct Beschreibung {
    /// Stamm (Piper-Name), gleich dem Dateistamm.
    pub stimme: String,
    /// Funkloch-Sprachcode (`de`, `en`, … wie beim Übersetzer).
    pub sprache: String,
    /// Anzeigename.
    pub name: String,
    /// Eingabeart.
    pub phoneme: Phoneme,
    /// Stimme für eSpeak NG (`-v`), z. B. `de`, `en-us`.
    pub espeak_stimme: String,
    /// Abtastrate des Modells.
    pub abtastrate: u32,
    /// Zahl der Sprecher.
    pub sprecher: u32,
    /// Sprecher, der benutzt wird.
    pub sprecher_standard: u32,
    /// Doppellaute → Codepunkt im privaten Bereich, längste zuerst.
    pub cluster: Vec<(String, char)>,
    /// `noise_scale`, `length_scale`, `noise_w` aus der Piper-Konfiguration.
    pub inferenz: [f32; 3],
    /// Lizenz (SPDX-Ausdruck).
    pub lizenz: String,
    /// Pflicht-Nennung.
    pub nennung: String,
    /// Hinweis zur Qualität (z. B. „Beta“), leer = keiner. Optional in der
    /// Beschreibung (seit Funkloch Sprache 0.1.0, Format bleibt 1).
    pub hinweis: String,
}

/// Eine vollständige Stimme.
#[derive(Debug, Clone, PartialEq)]
pub struct Stimme {
    /// Modell mit Metadaten.
    pub onnx: PathBuf,
    /// Token-Liste.
    pub tokens: PathBuf,
    /// Beschreibung.
    pub beschreibung: Beschreibung,
    /// Text der MODEL_CARD.
    pub model_card: String,
}

/// Ergebnis des Einlesens.
#[derive(Debug, Default)]
pub struct Pakete {
    /// Erkennungsmodelle, nach Stufe und Name sortiert.
    pub stt: Vec<SttModell>,
    /// Stimmen, nach Sprache und Stamm sortiert.
    pub stimmen: Vec<Stimme>,
    /// Dateien, mit denen nichts anzufangen ist (Name), mit Grund.
    pub unbrauchbar: Vec<(String, String)>,
}

/// Rolle einer Datei einer Stimme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Teil {
    Onnx,
    Tokens,
    Beschreibung,
    Karte,
}

const TEILE: &[(&str, Teil)] = &[
    (".onnx", Teil::Onnx),
    (".tokens.txt", Teil::Tokens),
    (".stimme.json", Teil::Beschreibung),
    (".MODEL_CARD.txt", Teil::Karte),
];

/// Sprachcode wie beim Übersetzer: 2–12 Zeichen, Buchstaben und `-`.
pub fn code_ok(code: &str) -> bool {
    (2..=12).contains(&code.len())
        && code.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-')
        && !code.starts_with('-')
        && !code.ends_with('-')
        && !code.contains("--")
}

/// Stamm einer Stimme: 1–64 Zeichen `A–Z a–z 0–9 _ -`, nicht mit `-` am Anfang.
fn stamm_ok(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        && !s.starts_with('-')
}

/// eSpeak-Stimme: Kleinbuchstaben, Ziffern, `-`; nicht mit `-` am Anfang
/// (wird als eigenes Argument übergeben, nie über eine Shell).
fn espeak_ok(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
}

/// Stufe und „nur Englisch“ aus einem Dateinamen `ggml-<modell>.bin`.
pub fn stt_name(name: &str) -> Option<(Stufe, bool)> {
    let kern = name.strip_prefix("ggml-")?.strip_suffix(".bin")?;
    if kern.is_empty()
        || !kern
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return None;
    }
    let teile: Vec<&str> = kern.split(['-', '.', '_']).collect();
    let stufe = match teile[0] {
        "tiny" | "base" => Stufe::Klein,
        "small" => Stufe::Mittel,
        "medium" | "large" => Stufe::Gross,
        _ => return None,
    };
    Some((stufe, teile.contains(&"en")))
}

/// Zerlegt den Namen einer Stimmen-Datei in (Stamm, Rolle).
fn stimmen_teil(name: &str) -> Option<(&str, Teil)> {
    TEILE.iter().find_map(|(endung, teil)| {
        let stamm = name.strip_suffix(endung)?;
        stamm_ok(stamm).then_some((stamm, *teil))
    })
}

/// Liest die vom Launcher übergebenen Dateien (`--pack`, auch Ordner).
pub fn einlesen(pfade: &[PathBuf]) -> Pakete {
    let mut dateien = Vec::new();
    for p in pfade {
        if p.is_dir() {
            let mut inhalt: Vec<PathBuf> = std::fs::read_dir(p)
                .map(|rd| rd.flatten().map(|e| e.path()).collect())
                .unwrap_or_default();
            inhalt.sort();
            for d in inhalt.into_iter().filter(|d| d.is_file()) {
                // In Ordnern zählen nur Dateien, die wie Paketdateien heißen.
                let n = name_von(&d);
                if stt_name(&n).is_some() || stimmen_teil(&n).is_some() {
                    dateien.push(d);
                }
            }
        } else {
            dateien.push(p.clone());
        }
    }

    let mut out = Pakete::default();
    let mut je_stamm: BTreeMap<String, BTreeMap<Teil, PathBuf>> = BTreeMap::new();
    for quelle in dateien {
        let name = name_von(&quelle);
        if !quelle.is_file() {
            out.unbrauchbar.push((name, "Datei fehlt".into()));
            continue;
        }
        if let Some((stufe, nur_englisch)) = stt_name(&name) {
            match ggml_pruefen(&quelle) {
                Ok(groesse) => out.stt.push(SttModell {
                    datei: quelle,
                    name,
                    stufe,
                    groesse,
                    nur_englisch,
                }),
                Err(grund) => out.unbrauchbar.push((name, grund)),
            }
            continue;
        }
        let Some((stamm, teil)) = stimmen_teil(&name) else {
            out.unbrauchbar.push((name, "unbekannte Datei".into()));
            continue;
        };
        let teile = je_stamm.entry(stamm.to_string()).or_default();
        if teile.insert(teil, quelle).is_some() {
            out.unbrauchbar.push((name, "Datei doppelt".into()));
        }
    }

    for (stamm, teile) in je_stamm {
        match stimme_bauen(&stamm, &teile) {
            Ok(s) => out.stimmen.push(s),
            Err(grund) => {
                for p in teile.values() {
                    out.unbrauchbar.push((name_von(p), grund.clone()));
                }
            }
        }
    }
    out.stt
        .sort_by(|a, b| a.stufe.cmp(&b.stufe).then(a.name.cmp(&b.name)));
    out.stimmen.sort_by(|a, b| {
        (&a.beschreibung.sprache, &a.beschreibung.stimme)
            .cmp(&(&b.beschreibung.sprache, &b.beschreibung.stimme))
    });
    out
}

fn name_von(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Prüft den Anfang einer ggml-Datei und liefert die Größe.
fn ggml_pruefen(p: &Path) -> Result<u64, String> {
    let mut f = std::fs::File::open(p).map_err(|e| format!("nicht lesbar: {e}"))?;
    let mut kopf = [0u8; 4];
    f.read_exact(&mut kopf)
        .map_err(|_| "Datei zu kurz".to_string())?;
    if &kopf != GGML_MAGIC {
        return Err("keine ggml-Datei von whisper.cpp".into());
    }
    Ok(f.metadata().map(|m| m.len()).unwrap_or(0))
}

fn stimme_bauen(stamm: &str, teile: &BTreeMap<Teil, PathBuf>) -> Result<Stimme, String> {
    let hol = |t: Teil, was: &str| {
        teile
            .get(&t)
            .cloned()
            .ok_or_else(|| format!("Stimme {stamm} unvollständig: {was} fehlt"))
    };
    let onnx = hol(Teil::Onnx, ".onnx")?;
    let tokens = hol(Teil::Tokens, ".tokens.txt")?;
    let json = hol(Teil::Beschreibung, ".stimme.json")?;
    let karte = hol(Teil::Karte, ".MODEL_CARD.txt")?;
    let text = std::fs::read(&json).map_err(|e| format!("{stamm}.stimme.json: {e}"))?;
    if text.len() > 256 * 1024 {
        return Err(format!("{stamm}.stimme.json ist zu groß"));
    }
    let beschreibung = beschreibung_lesen(&text)?;
    if beschreibung.stimme != stamm {
        return Err(format!(
            "{stamm}.stimme.json beschreibt eine andere Stimme ({})",
            beschreibung.stimme
        ));
    }
    let model_card = std::fs::read(&karte)
        .map(|b| String::from_utf8_lossy(&b[..b.len().min(64 * 1024)]).into_owned())
        .map_err(|e| format!("{stamm}.MODEL_CARD.txt: {e}"))?;
    Ok(Stimme {
        onnx,
        tokens,
        beschreibung,
        model_card,
    })
}

/// Liest und prüft `<stamm>.stimme.json`.
pub fn beschreibung_lesen(text: &[u8]) -> Result<Beschreibung, String> {
    let v: Value =
        serde_json::from_slice(text).map_err(|e| format!("Beschreibung kein JSON: {e}"))?;
    let format = v["format"].as_u64().unwrap_or(0);
    if format != FORMAT {
        return Err(format!(
            "Beschreibung hat Format {format}, dieses Programm kennt {FORMAT} – Funkloch Sprache aktualisieren"
        ));
    }
    let s = |k: &str| {
        v[k].as_str()
            .map(str::to_string)
            .ok_or_else(|| format!("Beschreibung: „{k}“ fehlt"))
    };
    let n = |k: &str| {
        v[k].as_u64()
            .and_then(|x| u32::try_from(x).ok())
            .ok_or_else(|| format!("Beschreibung: „{k}“ fehlt oder ist keine Zahl"))
    };
    let stimme = s("stimme")?;
    if !stamm_ok(&stimme) {
        return Err("Beschreibung: ungültiger Stimmenname".into());
    }
    let sprache = s("sprache")?;
    if !code_ok(&sprache) {
        return Err(format!("Beschreibung: ungültige Sprache {sprache}"));
    }
    let phoneme = match s("phoneme")?.as_str() {
        "espeak" => Phoneme::Espeak,
        "zeichen" => Phoneme::Zeichen,
        p => {
            return Err(format!(
                "Beschreibung: Eingabeart {p} wird nicht unterstützt"
            ))
        }
    };
    let espeak_stimme = v["espeak_stimme"].as_str().unwrap_or("").to_string();
    if phoneme == Phoneme::Espeak && !espeak_ok(&espeak_stimme) {
        return Err("Beschreibung: ungültige eSpeak-Stimme".into());
    }
    let abtastrate = n("abtastrate")?;
    if !(8000..=48000).contains(&abtastrate) {
        return Err(format!("Beschreibung: Abtastrate {abtastrate} unplausibel"));
    }
    let sprecher = n("sprecher")?.max(1);
    let sprecher_standard = v["sprecher_standard"].as_u64().unwrap_or(0) as u32;
    if sprecher_standard >= sprecher {
        return Err("Beschreibung: sprecher_standard zu groß".into());
    }
    let mut cluster = Vec::new();
    if let Some(m) = v["cluster"].as_object() {
        for (folge, cp) in m {
            let c = cp
                .as_str()
                .and_then(|x| x.strip_prefix("U+"))
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .and_then(char::from_u32)
                .filter(|c| ('\u{E000}'..='\u{F8FF}').contains(c))
                .ok_or_else(|| format!("Beschreibung: Codepunkt für „{folge}“ ungültig"))?;
            if folge.chars().count() < 2 {
                return Err(format!("Beschreibung: Doppellaut „{folge}“ zu kurz"));
            }
            cluster.push((folge.clone(), c));
        }
    }
    cluster.sort_by(|a, b| {
        b.0.chars()
            .count()
            .cmp(&a.0.chars().count())
            .then(a.0.cmp(&b.0))
    });
    let f = |k: &str, standard: f32| {
        v["inferenz"][k]
            .as_f64()
            .map(|x| x as f32)
            .filter(|x| x.is_finite() && *x > 0.0 && *x < 10.0)
            .unwrap_or(standard)
    };
    Ok(Beschreibung {
        stimme,
        sprache,
        name: s("name")?.chars().take(60).collect(),
        phoneme,
        espeak_stimme,
        abtastrate,
        sprecher,
        sprecher_standard,
        cluster,
        inferenz: [
            f("noise_scale", 0.667),
            f("length_scale", 1.0),
            f("noise_w", 0.8),
        ],
        lizenz: s("lizenz")?.chars().take(200).collect(),
        nennung: s("nennung")?.chars().take(2000).collect(),
        hinweis: v["hinweis"]
            .as_str()
            .unwrap_or("")
            .trim()
            .chars()
            .take(500)
            .collect(),
    })
}

impl Pakete {
    /// Stimmen einer Sprache.
    pub fn stimmen_fuer<'a>(&'a self, sprache: &'a str) -> impl Iterator<Item = &'a Stimme> + 'a {
        self.stimmen
            .iter()
            .filter(move |s| s.beschreibung.sprache == sprache)
    }

    /// Eine Stimme nach Stamm.
    pub fn stimme(&self, stamm: &str) -> Option<&Stimme> {
        self.stimmen.iter().find(|s| s.beschreibung.stimme == stamm)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Legt eine Stimme mit gültiger Beschreibung an (Inhalt der ONNX egal).
    pub fn stimme_anlegen(dir: &Path, stamm: &str, sprache: &str) -> Vec<PathBuf> {
        let json = serde_json::json!({
            "format": 1, "stimme": stamm, "sprache": sprache, "name": "Test",
            "phoneme": "espeak", "espeak_stimme": sprache, "abtastrate": 22050,
            "sprecher": 1, "sprecher_standard": 0,
            "cluster": {"aɪ": "U+E000", "aʊ": "U+E001"},
            "inferenz": {"noise_scale": 0.5, "length_scale": 1.0, "noise_w": 0.333},
            "lizenz": "MIT", "nennung": "Teststimme",
        });
        let teile: [(&str, Vec<u8>); 4] = [
            (".onnx", b"onnx".to_vec()),
            (
                ".tokens.txt",
                "_ 0\n^ 1\n$ 2\n  3\na 14\n".as_bytes().to_vec(),
            ),
            (".stimme.json", serde_json::to_vec(&json).unwrap()),
            (".MODEL_CARD.txt", b"# Model card".to_vec()),
        ];
        teile
            .into_iter()
            .map(|(e, inhalt)| {
                let p = dir.join(format!("{stamm}{e}"));
                std::fs::write(&p, inhalt).unwrap();
                p
            })
            .collect()
    }

    pub fn ggml_anlegen(dir: &Path, name: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, b"lmggdummy").unwrap();
        p
    }

    #[test]
    fn stt_namen() {
        assert_eq!(
            stt_name("ggml-small-q5_1.bin"),
            Some((Stufe::Mittel, false))
        );
        assert_eq!(stt_name("ggml-base-q5_1.bin"), Some((Stufe::Klein, false)));
        assert_eq!(stt_name("ggml-tiny.en.bin"), Some((Stufe::Klein, true)));
        assert_eq!(
            stt_name("ggml-large-v3-turbo-q5_0.bin"),
            Some((Stufe::Gross, false))
        );
        assert_eq!(stt_name("ggml-medium.bin"), Some((Stufe::Gross, false)));
        for bad in [
            "ggml-.bin",
            "ggml-huge.bin",
            "small.bin",
            "ggml-small.gguf",
            "ggml-small q5.bin",
        ] {
            assert!(stt_name(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn modelle_und_stimmen() {
        let t = tempfile::tempdir().unwrap();
        let mut pfade = vec![
            ggml_anlegen(t.path(), "ggml-small-q5_1.bin"),
            ggml_anlegen(t.path(), "ggml-base-q5_1.bin"),
        ];
        pfade.extend(stimme_anlegen(t.path(), "de_DE-kerstin-medium", "de"));
        pfade.extend(stimme_anlegen(t.path(), "en_US-ljspeech-medium", "en"));
        // kaputtes Modell, unvollständige Stimme, fremde Datei, fehlende Datei
        let kaputt = t.path().join("ggml-tiny.bin");
        std::fs::write(&kaputt, b"GGUF....").unwrap();
        pfade.push(kaputt);
        let halb = stimme_anlegen(t.path(), "fr_FR-siwis-medium", "fr");
        std::fs::remove_file(&halb[1]).unwrap();
        pfade.push(halb[0].clone());
        pfade.push(halb[2].clone());
        let fremd = t.path().join("liesmich.pdf");
        std::fs::write(&fremd, b"x").unwrap();
        pfade.push(fremd);
        pfade.push(t.path().join("fehlt.bin"));

        let p = einlesen(&pfade);
        let stt: Vec<(&str, Stufe)> = p.stt.iter().map(|m| (m.name.as_str(), m.stufe)).collect();
        assert_eq!(
            stt,
            [
                ("ggml-base-q5_1.bin", Stufe::Klein),
                ("ggml-small-q5_1.bin", Stufe::Mittel)
            ]
        );
        let st: Vec<&str> = p
            .stimmen
            .iter()
            .map(|s| s.beschreibung.stimme.as_str())
            .collect();
        assert_eq!(st, ["de_DE-kerstin-medium", "en_US-ljspeech-medium"]);
        let k = &p.stimmen[0].beschreibung;
        assert_eq!(k.cluster[0].1, '\u{E000}');
        assert_eq!(k.inferenz, [0.5, 1.0, 0.333]);
        assert_eq!(p.stimmen_fuer("de").count(), 1);
        assert!(p.stimme("en_US-ljspeech-medium").is_some());
        let gruende: Vec<String> = p
            .unbrauchbar
            .iter()
            .map(|(d, g)| format!("{d}: {g}"))
            .collect();
        assert_eq!(gruende.len(), 5, "{gruende:?}");
        assert!(gruende
            .iter()
            .any(|g| g.contains("ggml-tiny.bin: keine ggml")));
        assert!(gruende.iter().any(|g| g.contains("unvollständig")));
        assert!(gruende
            .iter()
            .any(|g| g == "liesmich.pdf: unbekannte Datei"));
        assert!(gruende.iter().any(|g| g == "fehlt.bin: Datei fehlt"));

        // Ordner: nur passende Namen zählen, die PDF wird übergangen.
        let p = einlesen(&[t.path().to_path_buf()]);
        assert_eq!(p.stt.len(), 2);
        assert_eq!(p.stimmen.len(), 2);
        assert!(p.unbrauchbar.iter().all(|(d, _)| d != "liesmich.pdf"));
    }

    #[test]
    fn beschreibung_streng() {
        let gut = serde_json::json!({
            "format": 1, "stimme": "x", "sprache": "de", "name": "X", "phoneme": "espeak",
            "espeak_stimme": "de", "abtastrate": 22050, "sprecher": 1,
            "lizenz": "MIT", "nennung": "n",
            "cluster": {"aɪ": "U+E000", "aɪə": "U+E001"},
        });
        let b = beschreibung_lesen(&serde_json::to_vec(&gut).unwrap()).unwrap();
        // längste Folge zuerst
        assert_eq!(b.cluster[0].0, "aɪə");
        assert_eq!(b.inferenz, [0.667, 1.0, 0.8]);
        assert_eq!(b.hinweis, "");
        let mit = |k: &str, w: Value| {
            let mut v = gut.clone();
            v[k] = w;
            beschreibung_lesen(&serde_json::to_vec(&v).unwrap())
        };
        assert!(mit("format", 2.into())
            .unwrap_err()
            .contains("aktualisieren"));
        assert!(mit("espeak_stimme", "-x".into()).is_err());
        assert!(mit("espeak_stimme", "de de".into()).is_err());
        assert!(mit("sprache", "../x".into()).is_err());
        assert!(mit("phoneme", "pinyin".into()).is_err());
        assert!(mit("abtastrate", 100.into()).is_err());
        assert!(mit("cluster", serde_json::json!({"aɪ": "U+0041"})).is_err());
        assert!(mit("cluster", serde_json::json!({"a": "U+E000"})).is_err());
        assert!(mit("sprecher_standard", 3.into()).is_err());
        assert_eq!(
            mit("hinweis", " Beta: schwach ".into()).unwrap().hinweis,
            "Beta: schwach"
        );
        // Zeichen-Stimmen brauchen kein eSpeak
        let mut z = gut.clone();
        z["phoneme"] = "zeichen".into();
        z["espeak_stimme"] = "".into();
        assert_eq!(
            beschreibung_lesen(&serde_json::to_vec(&z).unwrap())
                .unwrap()
                .phoneme,
            Phoneme::Zeichen
        );
        assert!(beschreibung_lesen(b"kein json").is_err());
    }

    #[test]
    fn falscher_stamm() {
        let t = tempfile::tempdir().unwrap();
        let pfade = stimme_anlegen(t.path(), "de_DE-a-medium", "de");
        // Beschreibung einer anderen Stimme unter diesem Namen
        let anders = stimme_anlegen(t.path(), "de_DE-b-medium", "de");
        std::fs::copy(&anders[2], &pfade[2]).unwrap();
        let p = einlesen(&pfade);
        assert!(p.stimmen.is_empty());
        assert!(p.unbrauchbar[0].1.contains("andere Stimme"));
    }

    /// Die Pakete in `catalog/catalog.base.json` (erzeugt von
    /// `packaging/sprache/katalog-erzeugen.py`) passen zu `erkennung.json` und
    /// `stimmen.json`, und dieses Modul erkennt jede Datei am Namen, den der
    /// Launcher aus der Adresse ableitet.
    #[test]
    fn katalog_passt_zu_listen_und_modul() {
        use funkloch_core::catalog::Catalog;
        use std::collections::BTreeSet;
        let wurzel = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let lies = |rel: &str| std::fs::read_to_string(wurzel.join(rel)).unwrap();
        let kat = Catalog::from_json(lies("catalog/catalog.base.json").as_bytes()).unwrap();
        let unsere: Vec<_> = kat
            .packs
            .iter()
            .filter(|p| p.module == "funkloch-sprache")
            .collect();
        let erk: Value = serde_json::from_str(&lies("packaging/sprache/erkennung.json")).unwrap();
        let st: Value = serde_json::from_str(&lies("packaging/sprache/stimmen.json")).unwrap();
        let modelle = erk["modelle"].as_array().unwrap();
        let stimmen = st["stimmen"].as_array().unwrap();
        assert_eq!(unsere.len(), modelle.len() + stimmen.len());

        // Erkennung: Stufe aus der ID = Stufe, die das Modul am Dateinamen erkennt.
        for m in modelle {
            let stufe = m["stufe"].as_str().unwrap();
            let p = kat.pack(&format!("sprache-erkennung-{stufe}")).unwrap();
            assert_eq!(p.files.len(), 1);
            let f = &p.files[0];
            assert!(f
                .url
                .starts_with("https://huggingface.co/ggerganov/whisper.cpp/resolve/"));
            assert_eq!(f.sha256, m["sha256"].as_str().unwrap());
            assert_eq!(f.size, m["size"].as_u64().unwrap());
            let name = f.file_name().unwrap();
            let (s, nur_en) = stt_name(&name).unwrap();
            assert_eq!(s, Stufe::aus_name(stufe).unwrap(), "{name}");
            assert!(!nur_en);
            assert_eq!(p.license, "MIT");
        }

        // Stimmen: vier Dateien mit relativer Adresse (Release-Dateien), die
        // zusammen genau eine Stimme ergeben; Sprache bekannt.
        let mut stamm_gesehen = BTreeSet::new();
        for s in stimmen {
            let stamm = s["stimme"].as_str().unwrap();
            let sprache = s["sprache"].as_str().unwrap();
            assert!(crate::server::SPRACHEN.contains(&sprache), "{stamm}");
            let p = unsere
                .iter()
                .find(|p| p.files[0].url == format!("{stamm}.onnx"))
                .unwrap_or_else(|| panic!("{stamm} fehlt im Katalog"));
            assert!(p
                .id
                .starts_with(&format!("stimme-{}-", sprache.to_lowercase())));
            assert_eq!(p.language.as_deref(), Some(sprache));
            assert_eq!(p.license, s["lizenz"].as_str().unwrap());
            assert_eq!(p.attribution.as_deref(), s["nennung"].as_str());
            assert_eq!(p.files.len(), 4);
            for f in &p.files {
                assert!(!f.url.contains('/'), "relativ: {}", f.url);
                let name = f.file_name().unwrap();
                let (st, _) = stimmen_teil(&name).unwrap_or_else(|| panic!("{name}"));
                assert_eq!(st, stamm);
            }
            // Das Modul ordnet die vier Dateien den vier verschiedenen Teilen zu.
            let teile: BTreeSet<Teil> = p
                .files
                .iter()
                .map(|f| stimmen_teil(&f.file_name().unwrap()).unwrap().1)
                .collect();
            assert_eq!(teile.len(), 4, "{stamm}: alle vier Teile");
            assert!(stamm_gesehen.insert(stamm.to_string()));
            if s.get("hinweis").is_some() {
                assert!(p.name["de"].contains("Beta"), "{stamm}: Beta im Namen");
            }
        }
    }
}
