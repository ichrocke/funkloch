//! Aus Text die Eingabe einer Stimme machen (Nachbau der Piper-Phonemisierung).
//!
//! Für eSpeak-Stimmen: Jeder Teilsatz geht einzeln an das **getrennte Programm**
//! eSpeak NG (GPL-3.0-or-later; `espeak-ng --path=<ordner> -q --ipa -b 1 -v
//! <stimme>`, Text über stdin, Argumente nie über eine Shell, Zeitlimit). Die
//! Lautschrift wird wie bei Piper nach NFD normalisiert, Sprachwechsel-Marken
//! wie `(en)` fallen weg, das Satzzeichen des Teilsatzes bleibt als Token stehen.
//! Danach werden Doppellaute (Piper 1.5, `aɪ` …) durch ihren Codepunkt aus der
//! Beschreibung ersetzt und alle Zeichen ohne Token verworfen.
//!
//! Für Zeichen-Stimmen geht der Text selbst (NFD, klein geschrieben) hinein.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::pakete::{Beschreibung, Phoneme};
use crate::saetze::Satz;

/// Zeitlimit für einen Aufruf von eSpeak NG.
pub const ESPEAK_ZEITLIMIT: Duration = Duration::from_secs(10);
/// Höchstens so viel Ausgabe je Aufruf (Schutz gegen Unsinn).
const MAX_AUSGABE: usize = 64 * 1024;

/// Was beim Umwandeln schiefgehen kann.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fehler {
    /// eSpeak NG fehlt oder startet nicht.
    Start(String),
    /// eSpeak NG endete mit Fehler.
    Absturz(String),
    /// eSpeak NG hat nicht rechtzeitig geantwortet.
    Zeitlimit,
}

/// Das Programm eSpeak NG samt Datenordner.
#[derive(Debug, Clone)]
pub struct Espeak {
    /// Programm.
    pub programm: PathBuf,
    /// Ordner mit `espeak-ng-data/` (für `--path`).
    pub daten: PathBuf,
    /// Zeitlimit je Aufruf.
    pub zeitlimit: Duration,
}

impl Espeak {
    /// eSpeak im Ordner des Programms (`<ordner>/espeak-ng-data`).
    pub fn neu(programm: PathBuf) -> Espeak {
        let daten = programm.parent().map(Path::to_path_buf).unwrap_or_default();
        // Nur für Tests kürzer einstellbar.
        let zeitlimit = std::env::var("FUNKLOCH_SPRACHE_ESPEAK_ZEITLIMIT_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .map_or(ESPEAK_ZEITLIMIT, Duration::from_millis);
        Espeak {
            programm,
            daten,
            zeitlimit,
        }
    }

    /// Ist das Programm da?
    pub fn vorhanden(&self) -> bool {
        self.programm.is_file()
    }

    /// Lautschrift (IPA) für einen Teilsatz, Zeilen mit Leerzeichen verbunden.
    pub fn ipa(&self, stimme: &str, text: &str) -> Result<String, Fehler> {
        let mut path_arg = std::ffi::OsString::from("--path=");
        path_arg.push(&self.daten);
        let mut cmd = Command::new(&self.programm);
        cmd.arg(path_arg)
            .args(["-q", "--ipa", "-b", "1", "-v", stimme])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            /// Kein Konsolenfenster öffnen.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut kind = cmd.spawn().map_err(|e| Fehler::Start(e.to_string()))?;
        let mut stdin = kind.stdin.take().expect("stdin ist eine Pipe");
        let eingabe = text.as_bytes().to_vec();
        let schreiber = std::thread::spawn(move || {
            let _ = stdin.write_all(&eingabe);
            // stdin schließt hier → eSpeak liest bis zum Ende
        });
        let mut stdout = kind.stdout.take().expect("stdout ist eine Pipe");
        let leser = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = (&mut stdout)
                .take(MAX_AUSGABE as u64 + 1)
                .read_to_end(&mut buf);
            buf
        });
        let mut stderr = kind.stderr.take().expect("stderr ist eine Pipe");
        let fehlerleser = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = (&mut stderr).take(4096).read_to_end(&mut buf);
            buf
        });
        let start = Instant::now();
        let status = loop {
            match kind.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) if start.elapsed() < self.zeitlimit => {
                    std::thread::sleep(Duration::from_millis(2));
                }
                _ => {
                    let _ = kind.kill();
                    let _ = kind.wait();
                    return Err(Fehler::Zeitlimit);
                }
            }
        };
        let _ = schreiber.join();
        let aus = leser.join().unwrap_or_default();
        let err = fehlerleser.join().unwrap_or_default();
        if !status.success() {
            let e = String::from_utf8_lossy(&err).trim().to_string();
            return Err(Fehler::Absturz(if e.is_empty() {
                format!("Ende mit {status}")
            } else {
                e
            }));
        }
        Ok(aufraeumen(&String::from_utf8_lossy(&aus)))
    }
}

/// Zeilen verbinden, Sprachwechsel-Marken `(en)` entfernen, Leerraum vereinheitlichen.
pub fn aufraeumen(ipa: &str) -> String {
    let mut out = String::with_capacity(ipa.len());
    let mut rest = ipa;
    while let Some(start) = rest.find('(') {
        out.push_str(&rest[..start]);
        let nach = &rest[start + 1..];
        match nach.find(')') {
            Some(ende)
                if ende <= 12
                    && nach[..ende]
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b == b'-') =>
            {
                rest = &nach[ende + 1..];
            }
            _ => {
                out.push('(');
                rest = nach;
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// NFD wie bei Piper.
pub fn nfd(s: &str) -> String {
    icu_normalizer::DecomposingNormalizerBorrowed::new_nfd()
        .normalize(s)
        .into_owned()
}

/// Ersetzt Doppellaute (längste zuerst; die Liste ist so sortiert).
pub fn cluster_ersetzen(s: &str, cluster: &[(String, char)]) -> String {
    let mut out = s.to_string();
    for (folge, cp) in cluster {
        if out.contains(folge.as_str()) {
            out = out.replace(folge.as_str(), &cp.to_string());
        }
    }
    out
}

/// Liest die Symbole einer Token-Liste (`<symbol> <nummer>` je Zeile; das
/// Leerzeichen als Symbol steht als Zeile `  3`).
pub fn token_symbole(text: &str) -> HashSet<char> {
    let mut out = HashSet::new();
    for zeile in text.lines() {
        let Some((sym, nummer)) = zeile.rsplit_once(' ') else {
            continue;
        };
        if nummer.trim().parse::<u32>().is_err() {
            continue;
        }
        let mut z = sym.chars();
        match (z.next(), z.next()) {
            (Some(c), None) => {
                out.insert(c);
            }
            (None, None) => {
                out.insert(' ');
            }
            _ => {}
        }
    }
    out
}

/// Ein Satz als Folge von Codepunkten für die Stimme (Token-Zeichen).
pub fn codepunkte(s: &str, symbole: &HashSet<char>) -> Vec<i32> {
    s.chars()
        .filter(|c| symbole.contains(c))
        .map(|c| c as i32)
        .collect()
}

/// Macht aus Sätzen die Eingabe der Stimme: je Satz eine Codepunkt-Folge
/// (Sätze ohne Buchstaben fallen weg).
pub fn saetze_umwandeln(
    saetze: &[Satz],
    b: &Beschreibung,
    symbole: &HashSet<char>,
    espeak: Option<&Espeak>,
) -> Result<Vec<Vec<i32>>, Fehler> {
    let mut out = Vec::with_capacity(saetze.len());
    for satz in saetze {
        let mut teile = Vec::with_capacity(satz.len());
        for t in satz {
            let mut s = match b.phoneme {
                Phoneme::Espeak => {
                    let e = espeak.ok_or_else(|| Fehler::Start("eSpeak NG fehlt".into()))?;
                    e.ipa(&b.espeak_stimme, &t.text)?
                }
                Phoneme::Zeichen => t.text.to_lowercase(),
            };
            if let Some(z) = t.zeichen {
                s.push(z);
            }
            teile.push(s);
        }
        let s = cluster_ersetzen(&nfd(&teile.join(" ")), &b.cluster);
        let cp = codepunkte(&s, symbole);
        // Nur Satzzeichen und Leerraum ergeben keinen Satz (Doppellaute sind
        // Codepunkte im privaten Bereich, also keine „Buchstaben“).
        let laut = |c: &i32| {
            char::from_u32(*c as u32)
                .is_some_and(|c| !c.is_whitespace() && !c.is_ascii_punctuation())
        };
        if cp.iter().any(laut) {
            out.push(cp);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipa_aufraeumen() {
        assert_eq!(aufraeumen("hˈaloː\nviː ɡˈeːt\n"), "hˈaloː viː ɡˈeːt");
        assert_eq!(
            aufraeumen("ɪç fˈɑːrə (en)kəmpjˈuːtə(de) nɑːx"),
            "ɪç fˈɑːrə kəmpjˈuːtə nɑːx"
        );
        assert_eq!(aufraeumen("(x y) (ab"), "(x y) (ab");
    }

    #[test]
    fn nfd_und_cluster() {
        // ç → c + U+0327 (so steht es in den Piper-Token-Listen)
        assert_eq!(nfd("ç"), "c\u{327}");
        let cl = vec![
            ("aɪə".to_string(), '\u{E002}'),
            ("aɪ".to_string(), '\u{E000}'),
            ("aʊ".to_string(), '\u{E001}'),
        ];
        assert_eq!(
            cluster_ersetzen("ʃvˈaɪn aɪə hˈaʊs", &cl),
            "ʃvˈ\u{E000}n \u{E002} hˈ\u{E001}s"
        );
    }

    #[test]
    fn tokens_und_codepunkte() {
        let sym = token_symbole("_ 0\n^ 1\n  3\na 14\n\u{E000} 200\nab 7\nkaputt\n");
        assert!(sym.contains(&' ') && sym.contains(&'a') && sym.contains(&'\u{E000}'));
        assert!(!sym.contains(&'b'));
        assert_eq!(codepunkte("a b\u{E000}", &sym), [97, 32, 0xE000]);
    }

    #[test]
    fn zeichen_stimme_ohne_espeak() {
        let b = crate::pakete::beschreibung_lesen(
            serde_json::to_string(&serde_json::json!({
                "format": 1, "stimme": "uk", "sprache": "uk", "name": "X",
                "phoneme": "zeichen", "abtastrate": 22050, "sprecher": 1,
                "lizenz": "CC0-1.0", "nennung": "x"
            }))
            .unwrap()
            .as_bytes(),
        )
        .unwrap();
        let sym: HashSet<char> = "абвгдеґ ,.!".chars().collect();
        let saetze = crate::saetze::zerlege("Ґава, два! ...");
        let cp = saetze_umwandeln(&saetze, &b, &sym, None).unwrap();
        let s: Vec<String> = cp
            .iter()
            .map(|v| {
                v.iter()
                    .map(|c| char::from_u32(*c as u32).unwrap())
                    .collect()
            })
            .collect();
        // NFD lässt ґ (eigener Buchstabe) stehen; „в“ fehlt in den Tokens nicht
        assert_eq!(s, ["ґава, два!"]);
    }

    #[test]
    fn espeak_fehlt_und_zeitlimit() {
        let e = Espeak::neu(PathBuf::from("/gibt/es/nicht/espeak-ng"));
        assert!(!e.vorhanden());
        assert!(matches!(e.ipa("de", "Hallo"), Err(Fehler::Start(_))));
    }
}
