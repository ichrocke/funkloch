//! sprache-selbsttest <model.onnx> <tokens.txt> <phoneme.txt> <ausgabe.wav>
//!
//! Erzeugt mit sherpa-onnx (statisch gelinkt) aus einer Zeile Phoneme eine WAV
//! und prüft, dass das Ergebnis plausibel ist (Länge, Lautstärke).
use std::ffi::{CStr, CString};
use std::process::ExitCode;

use sherpa_onnx_sys as so;

fn c(s: &str) -> CString {
    CString::new(s).expect("Pfad ohne NUL")
}

fn text(p: *const std::os::raw::c_char) -> String {
    if p.is_null() {
        return "?".into();
    }
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 5 {
        eprintln!("Aufruf: sprache-selbsttest <model.onnx> <tokens.txt> <phoneme.txt> <ausgabe.wav>");
        return ExitCode::from(2);
    }
    let phoneme = std::fs::read_to_string(&a[3]).expect("Phonem-Datei lesbar");
    let cps: Vec<i32> = phoneme.trim_end().chars().map(|ch| ch as i32).collect();
    let lens = [cps.len() as i32];

    unsafe {
        println!(
            "sherpa-onnx {} ({}), onnxruntime {}",
            text(so::SherpaOnnxGetVersionStr()),
            text(so::SherpaOnnxGetGitSha1()),
            text(so::SherpaOnnxGetOnnxruntimeVersionStr())
        );
        let (model, tokens, provider, leer) = (c(&a[1]), c(&a[2]), c("cpu"), c(""));
        let mut cfg: so::OfflineTtsConfig = std::mem::zeroed();
        cfg.model.vits.model = model.as_ptr();
        cfg.model.vits.tokens = tokens.as_ptr();
        cfg.model.vits.lexicon = leer.as_ptr();
        cfg.model.vits.noise_scale = 0.5;
        cfg.model.vits.noise_scale_w = 0.333;
        cfg.model.vits.length_scale = 1.0;
        cfg.model.num_threads = 2;
        cfg.model.provider = provider.as_ptr();
        cfg.max_num_sentences = 1;
        let tts = so::SherpaOnnxCreateOfflineTts(&cfg);
        if tts.is_null() {
            eprintln!("FEHLER: Stimme nicht geladen");
            return ExitCode::FAILURE;
        }
        let mut gc: so::SherpaOnnxGenerationConfig = std::mem::zeroed();
        gc.speed = 1.0;
        gc.silence_scale = 0.2;
        gc.phoneme_codepoints = cps.as_ptr();
        gc.phoneme_codepoints_lens = lens.as_ptr();
        gc.phoneme_codepoints_num_sentences = 1;
        let t0 = std::time::Instant::now();
        let audio = so::SherpaOnnxOfflineTtsGenerateWithConfig(tts, leer.as_ptr(), &gc, None, std::ptr::null_mut());
        let rechen = t0.elapsed().as_secs_f64();
        if audio.is_null() || (*audio).n <= 0 {
            eprintln!("FEHLER: kein Audio erzeugt");
            so::SherpaOnnxDestroyOfflineTts(tts);
            return ExitCode::FAILURE;
        }
        let n = (*audio).n as usize;
        let rate = (*audio).sample_rate;
        let s = std::slice::from_raw_parts((*audio).samples, n);
        let rms = (s.iter().map(|x| (*x as f64) * (*x as f64)).sum::<f64>() / n as f64).sqrt();
        let dauer = n as f64 / rate as f64;
        let ok = so::SherpaOnnxWriteWave((*audio).samples, (*audio).n, rate, c(&a[4]).as_ptr());
        println!(
            "Phoneme={} Abtastrate={} Samples={} Dauer={:.2}s RMS={:.4} Rechenzeit={:.2}s WAV={}",
            cps.len(),
            rate,
            n,
            dauer,
            rms,
            rechen,
            if ok == 1 { "geschrieben" } else { "FEHLER" }
        );
        so::SherpaOnnxDestroyOfflineTtsGeneratedAudio(audio);
        so::SherpaOnnxDestroyOfflineTts(tts);
        if ok != 1 || !(0.3..=10.0).contains(&dauer) || rms < 0.005 {
            eprintln!("FEHLER: Ergebnis unplausibel");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
