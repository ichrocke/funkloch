//! Vorlesen: aus Codepunkt-Folgen (je Satz) mit einer Stimme Ton machen.
//!
//! - Mit Feature `tts`: sherpa-onnx (statisch gelinkt, Apache-2.0, mit
//!   onnxruntime, MIT). Eine Stimme ist geladen; eine andere lädt neu. Nach dem
//!   Leerlauf wird sie entladen.
//! - Ohne Feature: nicht eingebaut ([`neu`] liefert `None`, das Modul meldet das).
//! - `--synth-attrappe` (Tests): ein Ton von 10 ms je Codepunkt, ohne Modell.

use std::time::Duration;

use crate::pakete::Stimme;

/// Erzeugt Ton aus Sätzen.
pub trait Synth: Send {
    /// `saetze`: Codepunkte je Satz; `tempo`: 1,0 = normal, 2,0 = doppelt so schnell.
    /// Liefert Mono-Werte und Abtastrate.
    fn erzeuge(
        &mut self,
        stimme: &Stimme,
        saetze: &[Vec<i32>],
        tempo: f32,
    ) -> Result<(Vec<f32>, u32), String>;

    /// Entlädt die Stimme nach dem Leerlauf.
    fn leerlauf(&mut self, _nach: Duration) {}

    /// Name der geladenen Stimme.
    fn geladen(&self) -> Option<String> {
        None
    }
}

/// Der Synthesizer dieses Programms: Attrappe, sherpa-onnx oder keiner.
pub fn neu(attrappe: bool, threads: usize) -> Option<Box<dyn Synth>> {
    if attrappe {
        return Some(Box::new(Attrappe));
    }
    #[cfg(feature = "tts")]
    {
        Some(Box::new(sherpa::Sherpa::new(threads)))
    }
    #[cfg(not(feature = "tts"))]
    {
        let _ = threads;
        None
    }
}

/// Ist sherpa-onnx eingebaut?
pub const EINGEBAUT: bool = cfg!(feature = "tts");

/// Test-Synthesizer: je Codepunkt 10 ms Ton (440 Hz), 100 ms Pause je Satz.
struct Attrappe;

impl Synth for Attrappe {
    fn erzeuge(
        &mut self,
        stimme: &Stimme,
        saetze: &[Vec<i32>],
        tempo: f32,
    ) -> Result<(Vec<f32>, u32), String> {
        let rate = stimme.beschreibung.abtastrate;
        let je = (rate as f32 / 100.0 / tempo) as usize;
        let mut out = Vec::new();
        for s in saetze {
            let n = s.len() * je;
            out.extend((0..n).map(|i| {
                0.3 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / rate as f32).sin()
            }));
            out.extend(std::iter::repeat_n(0.0, rate as usize / 10));
        }
        Ok((out, rate))
    }
}

#[cfg(feature = "tts")]
mod sherpa {
    use std::ffi::{CStr, CString};
    use std::time::{Duration, Instant};

    use sherpa_onnx_sys as so;

    use super::Synth;
    use crate::pakete::Stimme;

    struct Geladen {
        tts: *const so::SherpaOnnxOfflineTts,
        stimme: String,
        rate: u32,
    }

    /// sherpa-onnx mit einer geladenen Stimme.
    pub struct Sherpa {
        threads: usize,
        geladen: Option<Geladen>,
        zuletzt: Instant,
    }

    // SAFETY: Der Zeiger wird nur über `&mut self` benutzt (ein Thread zur Zeit,
    // das Modul hält den Synthesizer hinter einem Mutex).
    unsafe impl Send for Sherpa {}

    fn c(s: &str) -> Result<CString, String> {
        CString::new(s).map_err(|_| "Pfad mit NUL-Zeichen".to_string())
    }

    impl Sherpa {
        pub fn new(threads: usize) -> Sherpa {
            // SAFETY: liefert statische Zeichenketten.
            let v = unsafe { CStr::from_ptr(so::SherpaOnnxGetVersionStr()) }
                .to_string_lossy()
                .into_owned();
            eprintln!("funkloch-sprache: sherpa-onnx {v}");
            Sherpa {
                threads,
                geladen: None,
                zuletzt: Instant::now(),
            }
        }

        fn entladen(&mut self) {
            if let Some(g) = self.geladen.take() {
                // SAFETY: Zeiger stammt von SherpaOnnxCreateOfflineTts.
                unsafe { so::SherpaOnnxDestroyOfflineTts(g.tts) };
            }
        }

        fn laden(&mut self, stimme: &Stimme) -> Result<(), String> {
            let b = &stimme.beschreibung;
            if self.geladen.as_ref().is_some_and(|g| g.stimme == b.stimme) {
                return Ok(());
            }
            self.entladen();
            let model = c(&stimme.onnx.to_string_lossy())?;
            let tokens = c(&stimme.tokens.to_string_lossy())?;
            let leer = c("")?;
            let provider = c("cpu")?;
            let t = Instant::now();
            // SAFETY: Struktur nullinitialisiert (alle Zeiger null, Zahlen 0), wie
            // in den Beispielen von sherpa-onnx; die CStrings leben bis nach dem Aufruf.
            let tts = unsafe {
                let mut cfg: so::OfflineTtsConfig = std::mem::zeroed();
                cfg.model.vits.model = model.as_ptr();
                cfg.model.vits.tokens = tokens.as_ptr();
                cfg.model.vits.lexicon = leer.as_ptr();
                cfg.model.vits.data_dir = leer.as_ptr();
                cfg.model.vits.dict_dir = leer.as_ptr();
                cfg.model.vits.noise_scale = b.inferenz[0];
                cfg.model.vits.length_scale = b.inferenz[1];
                cfg.model.vits.noise_scale_w = b.inferenz[2];
                cfg.model.num_threads = self.threads as i32;
                cfg.model.provider = provider.as_ptr();
                cfg.max_num_sentences = 1;
                so::SherpaOnnxCreateOfflineTts(&cfg)
            };
            if tts.is_null() {
                return Err(format!("Stimme {} lässt sich nicht laden", b.stimme));
            }
            // SAFETY: tts ist gültig.
            let rate = unsafe { so::SherpaOnnxOfflineTtsSampleRate(tts) }.max(1) as u32;
            eprintln!(
                "funkloch-sprache: Stimme {} geladen ({} ms, {rate} Hz)",
                b.stimme,
                t.elapsed().as_millis()
            );
            self.geladen = Some(Geladen {
                tts,
                stimme: b.stimme.clone(),
                rate,
            });
            Ok(())
        }
    }

    impl Synth for Sherpa {
        fn erzeuge(
            &mut self,
            stimme: &Stimme,
            saetze: &[Vec<i32>],
            tempo: f32,
        ) -> Result<(Vec<f32>, u32), String> {
            self.zuletzt = Instant::now();
            self.laden(stimme)?;
            let g = self.geladen.as_ref().expect("eben geladen");
            let (tts, rate) = (g.tts, g.rate);
            let leer = c("")?;
            let mut out = Vec::new();
            // Satz für Satz: begrenzt den Speicher und hält die Eingabe je Aufruf klein.
            for s in saetze.iter().filter(|s| !s.is_empty()) {
                let lens = [s.len() as i32];
                // SAFETY: Konfiguration nullinitialisiert; Zeiger auf `s`/`lens`
                // bleiben während des Aufrufs gültig; das Ergebnis wird freigegeben.
                unsafe {
                    let mut gc: so::SherpaOnnxGenerationConfig = std::mem::zeroed();
                    gc.speed = tempo;
                    gc.silence_scale = 0.2;
                    gc.sid = stimme.beschreibung.sprecher_standard as i32;
                    gc.phoneme_codepoints = s.as_ptr();
                    gc.phoneme_codepoints_lens = lens.as_ptr();
                    gc.phoneme_codepoints_num_sentences = 1;
                    let audio = so::SherpaOnnxOfflineTtsGenerateWithConfig(
                        tts,
                        leer.as_ptr(),
                        &gc,
                        None,
                        std::ptr::null_mut(),
                    );
                    if audio.is_null() {
                        return Err("sherpa-onnx lieferte nichts".into());
                    }
                    let n = (*audio).n.max(0) as usize;
                    if n > 0 && !(*audio).samples.is_null() {
                        out.extend_from_slice(std::slice::from_raw_parts((*audio).samples, n));
                    }
                    so::SherpaOnnxDestroyOfflineTtsGeneratedAudio(audio);
                }
                // kurze Pause zwischen Sätzen
                out.extend(std::iter::repeat_n(0.0, rate as usize / 8));
            }
            self.zuletzt = Instant::now();
            Ok((out, rate))
        }

        fn leerlauf(&mut self, nach: Duration) {
            if self.geladen.is_some() && self.zuletzt.elapsed() >= nach {
                eprintln!("funkloch-sprache: Vorlesen ruht, entlade die Stimme");
                self.entladen();
            }
        }

        fn geladen(&self) -> Option<String> {
            self.geladen.as_ref().map(|g| g.stimme.clone())
        }
    }

    impl Drop for Sherpa {
        fn drop(&mut self) {
            self.entladen();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attrappe_laenge_und_tempo() {
        let t = tempfile::tempdir().unwrap();
        crate::pakete::tests::stimme_anlegen(t.path(), "de_DE-x-medium", "de");
        let p = crate::pakete::einlesen(&[t.path().to_path_buf()]);
        let s = &p.stimmen[0];
        let mut a = neu(true, 1).unwrap();
        let (w, rate) = a.erzeuge(s, &[vec![97; 100]], 1.0).unwrap();
        assert_eq!(rate, 22050);
        // 100 × 10 ms + 100 ms Pause
        assert_eq!(w.len(), 100 * 220 + 2205);
        let (w2, _) = a.erzeuge(s, &[vec![97; 100]], 2.0).unwrap();
        assert!(w2.len() < w.len());
        assert_eq!(neu(false, 1).is_some(), EINGEBAUT);
    }
}
