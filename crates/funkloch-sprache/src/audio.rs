//! Audio lesen, auf 16 kHz mono umrechnen und als WAV schreiben.
//!
//! - **WAV** (PCM 8/16/24/32 Bit, Float 32 Bit, auch `WAVE_FORMAT_EXTENSIBLE`)
//!   liest dieses Modul selbst – das ist der Normalfall, weil der Browser die
//!   Aufnahme schon als 16-kHz-WAV schickt.
//! - **Rückfall** über `symphonia` (MPL-2.0, reines Rust): MP3, AAC in MP4/M4A,
//!   FLAC, Ogg Vorbis. **Nicht**: Opus (Ogg/WebM) – dafür wandelt der Browser um.
//!   Für Opus/WebM gibt es eine eigene, verständliche Meldung.
//! - Umrechnen: mehrere Kanäle werden gemittelt, die Abtastrate mit einem
//!   gefensterten Sinc-Filter (Hann) auf 16 kHz gebracht.
//!
//! Alles geschieht im Speicher; es entsteht keine Datei.

use std::io::Cursor;

/// Abtastrate, die Whisper erwartet.
pub const RATE_STT: u32 = 16_000;

/// Fehler beim Lesen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fehler {
    /// Unbekanntes oder kaputtes Format (mit Einzelheit).
    Format(String),
    /// Opus (Ogg oder WebM/Matroska): nur über den Browser.
    Opus,
    /// Länger als erlaubt.
    ZuLang,
    /// Kein Ton darin.
    Leer,
}

/// Mono-Ton als Fließkommazahlen (−1 … 1).
#[derive(Debug, Clone, PartialEq)]
pub struct Ton {
    /// Abtastrate.
    pub rate: u32,
    /// Werte.
    pub werte: Vec<f32>,
}

impl Ton {
    /// Dauer in Sekunden.
    pub fn sekunden(&self) -> f64 {
        self.werte.len() as f64 / f64::from(self.rate.max(1))
    }

    /// Effektivwert (Lautstärke).
    pub fn rms(&self) -> f32 {
        if self.werte.is_empty() {
            return 0.0;
        }
        let s: f64 = self
            .werte
            .iter()
            .map(|x| f64::from(*x) * f64::from(*x))
            .sum();
        (s / self.werte.len() as f64).sqrt() as f32
    }
}

/// Liest Audio beliebigen unterstützten Formats und macht daraus Mono.
/// `max_sekunden` begrenzt die Länge (Schutz vor riesigen Dateien).
pub fn lesen(daten: &[u8], max_sekunden: f64) -> Result<Ton, Fehler> {
    let ton = match wav_lesen(daten) {
        Some(r) => r?,
        None => {
            if ist_opus_oder_webm(daten) {
                return Err(Fehler::Opus);
            }
            symphonia_lesen(daten, max_sekunden)?
        }
    };
    if ton.werte.is_empty() || ton.rate == 0 {
        return Err(Fehler::Leer);
    }
    if ton.sekunden() > max_sekunden {
        return Err(Fehler::ZuLang);
    }
    Ok(ton)
}

/// Erkennt Opus in Ogg (`OpusHead`) und WebM/Matroska (EBML-Kopf).
pub fn ist_opus_oder_webm(d: &[u8]) -> bool {
    let kopf = &d[..d.len().min(4096)];
    (kopf.starts_with(b"OggS") && kopf.windows(8).any(|w| w == b"OpusHead"))
        || kopf.starts_with(&[0x1A, 0x45, 0xDF, 0xA3])
}

fn le16(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}

fn le32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// WAV selbst lesen. `None`, wenn es kein RIFF/WAVE ist.
pub fn wav_lesen(d: &[u8]) -> Option<Result<Ton, Fehler>> {
    if d.len() < 12 || &d[0..4] != b"RIFF" || &d[8..12] != b"WAVE" {
        return None;
    }
    Some(wav_inhalt(d))
}

fn wav_inhalt(d: &[u8]) -> Result<Ton, Fehler> {
    let kaputt = |s: &str| Fehler::Format(format!("WAV: {s}"));
    let mut pos = 12;
    let mut fmt: Option<(u16, u16, u32, u16)> = None; // (Art, Kanäle, Rate, Bits)
    let mut daten: Option<&[u8]> = None;
    while pos + 8 <= d.len() {
        let id = &d[pos..pos + 4];
        let len = le32(&d[pos + 4..pos + 8]) as usize;
        let start = pos + 8;
        // Streaming-WAV (Länge 0 oder 0xFFFFFFFF beim data-Block): bis zum Ende
        let ende = if id == b"data" && (len == 0 || len == u32::MAX as usize) {
            d.len()
        } else {
            start.saturating_add(len).min(d.len())
        };
        let inhalt = &d[start..ende];
        if id == b"fmt " {
            if inhalt.len() < 16 {
                return Err(kaputt("fmt-Block zu kurz"));
            }
            let mut art = le16(&inhalt[0..2]);
            if art == 0xFFFE && inhalt.len() >= 26 {
                // WAVE_FORMAT_EXTENSIBLE: Unterformat in den ersten zwei Bytes der GUID
                art = le16(&inhalt[24..26]);
            }
            fmt = Some((
                art,
                le16(&inhalt[2..4]),
                le32(&inhalt[4..8]),
                le16(&inhalt[14..16]),
            ));
        } else if id == b"data" {
            daten = Some(inhalt);
            break;
        }
        pos = ende + (len & 1); // Blöcke sind auf gerade Längen aufgefüllt
        if ende == d.len() {
            break;
        }
    }
    let (art, kanaele, rate, bits) = fmt.ok_or_else(|| kaputt("fmt-Block fehlt"))?;
    let daten = daten.ok_or_else(|| kaputt("data-Block fehlt"))?;
    if kanaele == 0 || kanaele > 16 || !(1000..=384_000).contains(&rate) {
        return Err(kaputt("Kanäle oder Abtastrate unplausibel"));
    }
    let k = usize::from(kanaele);
    let werte: Vec<f32> = match (art, bits) {
        (1, 8) => daten
            .iter()
            .map(|b| (f32::from(*b) - 128.0) / 128.0)
            .collect(),
        (1, 16) => daten
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0)
            .collect(),
        (1, 24) => daten
            .as_chunks::<3>()
            .0
            .iter()
            .map(|b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0)
            .collect(),
        (1, 32) => daten
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0)
            .collect(),
        (3, 32) => daten
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .map(|x| {
                if x.is_finite() {
                    x.clamp(-1.0, 1.0)
                } else {
                    0.0
                }
            })
            .collect(),
        _ => {
            return Err(Fehler::Format(format!(
                "WAV-Art {art} mit {bits} Bit wird nicht unterstützt"
            )))
        }
    };
    Ok(Ton {
        rate,
        werte: mono(&werte, k),
    })
}

/// Mittelt mehrere Kanäle (verschachtelt) zu einem.
fn mono(werte: &[f32], kanaele: usize) -> Vec<f32> {
    if kanaele <= 1 {
        return werte.to_vec();
    }
    werte
        .chunks_exact(kanaele)
        .map(|f| f.iter().sum::<f32>() / kanaele as f32)
        .collect()
}

/// Rückfall über symphonia (MP3, AAC/M4A, FLAC, Ogg Vorbis).
fn symphonia_lesen(daten: &[u8], max_sekunden: f64) -> Result<Ton, Fehler> {
    use symphonia::core::codecs::audio::AudioDecoderOptions;
    use symphonia::core::errors::Error as SErr;
    use symphonia::core::formats::probe::Hint;
    use symphonia::core::formats::{FormatOptions, TrackType};
    use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
    use symphonia::core::meta::MetadataOptions;

    let kaputt = |e: &dyn std::fmt::Display| Fehler::Format(e.to_string());
    let mss = MediaSourceStream::new(
        Box::new(Cursor::new(daten.to_vec())),
        MediaSourceStreamOptions::default(),
    );
    let mut format = symphonia::default::get_probe()
        .probe(
            &Hint::new(),
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| match e {
            SErr::Unsupported(_) => Fehler::Format("unbekanntes Audioformat".into()),
            e => kaputt(&e),
        })?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| Fehler::Format("keine Tonspur".into()))?;
    let id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| Fehler::Format("keine Tonspur".into()))?
        .clone();
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|e| match e {
            SErr::Unsupported(_) => Fehler::Format("Codec wird nicht unterstützt".into()),
            e => kaputt(&e),
        })?;
    let mut rate = params.sample_rate.unwrap_or(0);
    let mut werte: Vec<f32> = Vec::new();
    let mut puffer: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SErr::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SErr::ResetRequired) => break,
            Err(e) => return Err(kaputt(&e)),
        };
        if packet.track_id != id {
            continue;
        }
        let buf = match decoder.decode(&packet) {
            Ok(b) => b,
            // einzelne kaputte Pakete überspringen
            Err(SErr::DecodeError(_)) => continue,
            Err(e) => return Err(kaputt(&e)),
        };
        let spec = buf.spec();
        rate = spec.rate();
        let k = spec.channels().count().max(1);
        puffer.clear();
        buf.copy_to_vec_interleaved(&mut puffer);
        werte.extend(mono(&puffer, k));
        if rate > 0 && werte.len() as f64 / f64::from(rate) > max_sekunden {
            return Err(Fehler::ZuLang);
        }
    }
    if rate == 0 {
        return Err(Fehler::Format("Abtastrate unbekannt".into()));
    }
    Ok(Ton { rate, werte })
}

/// Rechnet auf eine andere Abtastrate um (gefensterter Sinc-Filter).
pub fn umrechnen(ton: &Ton, nach: u32) -> Vec<f32> {
    let von = ton.rate;
    let x = &ton.werte;
    if von == nach || x.is_empty() {
        return x.clone();
    }
    let verhaeltnis = f64::from(nach) / f64::from(von);
    // Grenzfrequenz (relativ zur Eingangsrate): beim Heruntertakten unter die
    // neue Nyquist-Frequenz, mit etwas Abstand.
    let grenze = verhaeltnis.min(1.0) * 0.94;
    let halb = (16.0 / verhaeltnis.min(1.0)).ceil() as i64;
    let n_aus = ((x.len() as f64) * verhaeltnis).floor() as usize;
    let mut out = Vec::with_capacity(n_aus);
    let pi = std::f64::consts::PI;
    for n in 0..n_aus {
        let t = n as f64 / verhaeltnis;
        let mitte = t.floor() as i64;
        let mut summe = 0.0f64;
        let mut gewicht = 0.0f64;
        for k in (mitte - halb + 1)..=(mitte + halb) {
            if k < 0 || k as usize >= x.len() {
                continue;
            }
            let d = t - k as f64;
            let u = d / halb as f64;
            if u.abs() >= 1.0 {
                continue;
            }
            let arg = pi * grenze * d;
            let sinc = if arg.abs() < 1e-9 {
                1.0
            } else {
                arg.sin() / arg
            };
            let w = grenze * sinc * 0.5 * (1.0 + (pi * u).cos());
            summe += w * f64::from(x[k as usize]);
            gewicht += w;
        }
        // Normieren (wichtig an den Rändern)
        let v = if gewicht.abs() > 1e-9 {
            summe / gewicht
        } else {
            0.0
        };
        out.push(v.clamp(-1.0, 1.0) as f32);
    }
    out
}

/// Schreibt Mono-Werte als WAV (PCM 16 Bit).
pub fn wav16(werte: &[f32], rate: u32) -> Vec<u8> {
    let daten = (werte.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + werte.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + daten).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&daten.to_le_bytes());
    for w in werte {
        let s = (w.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Sinuston als Mono-Werte.
    pub fn sinus(freq: f32, rate: u32, sekunden: f32) -> Vec<f32> {
        (0..(rate as f32 * sekunden) as usize)
            .map(|i| 0.5 * (2.0 * std::f32::consts::PI * freq * i as f32 / rate as f32).sin())
            .collect()
    }

    /// WAV mit beliebigem Kopf (für die Prüfung der Leseroutine).
    fn wav_roh(art: u16, kanaele: u16, rate: u32, bits: u16, daten: &[u8]) -> Vec<u8> {
        let mut o = Vec::new();
        o.extend_from_slice(b"RIFF");
        o.extend_from_slice(&(36 + daten.len() as u32 + 10).to_le_bytes());
        o.extend_from_slice(b"WAVE");
        // ein fremder Block mit ungerader Länge davor
        o.extend_from_slice(b"LIST");
        o.extend_from_slice(&1u32.to_le_bytes());
        o.extend_from_slice(&[0, 0]);
        o.extend_from_slice(b"fmt ");
        o.extend_from_slice(&16u32.to_le_bytes());
        o.extend_from_slice(&art.to_le_bytes());
        o.extend_from_slice(&kanaele.to_le_bytes());
        o.extend_from_slice(&rate.to_le_bytes());
        o.extend_from_slice(&(rate * u32::from(kanaele) * u32::from(bits) / 8).to_le_bytes());
        o.extend_from_slice(&(kanaele * bits / 8).to_le_bytes());
        o.extend_from_slice(&bits.to_le_bytes());
        o.extend_from_slice(b"data");
        o.extend_from_slice(&(daten.len() as u32).to_le_bytes());
        o.extend_from_slice(daten);
        o
    }

    #[test]
    fn wav_rundlauf_16bit() {
        let w = sinus(440.0, 16000, 0.5);
        let wav = wav16(&w, 16000);
        assert_eq!(wav.len(), 44 + w.len() * 2);
        let t = lesen(&wav, 600.0).unwrap();
        assert_eq!(t.rate, 16000);
        assert_eq!(t.werte.len(), w.len());
        assert!((t.rms() - 0.3536).abs() < 0.01, "{}", t.rms());
        assert!((t.sekunden() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn wav_arten_und_stereo() {
        // Stereo 16 Bit: links 0,5, rechts −0,5 → Mittel 0
        let mut d = Vec::new();
        for _ in 0..100 {
            d.extend_from_slice(&16384i16.to_le_bytes());
            d.extend_from_slice(&(-16384i16).to_le_bytes());
        }
        let t = lesen(&wav_roh(1, 2, 44100, 16, &d), 600.0).unwrap();
        assert_eq!((t.rate, t.werte.len()), (44100, 100));
        assert!(t.werte.iter().all(|x| x.abs() < 1e-6));
        // Float 32
        let f: Vec<u8> = [0.25f32, -0.25]
            .iter()
            .flat_map(|x| x.to_le_bytes())
            .collect();
        let t = lesen(&wav_roh(3, 1, 8000, 32, &f), 600.0).unwrap();
        assert_eq!(t.werte, [0.25, -0.25]);
        // 24 Bit
        let t = lesen(&wav_roh(1, 1, 8000, 24, &[0, 0, 0x40]), 600.0).unwrap();
        assert!((t.werte[0] - 0.5).abs() < 1e-6);
        // 8 Bit
        let t = lesen(&wav_roh(1, 1, 8000, 8, &[128, 255]), 600.0).unwrap();
        assert_eq!(t.werte[0], 0.0);
        // nicht unterstützt / kaputt / leer / zu lang
        assert!(matches!(
            lesen(&wav_roh(2, 1, 8000, 4, &[0; 10]), 600.0),
            Err(Fehler::Format(_))
        ));
        assert!(matches!(
            lesen(&wav_roh(1, 0, 8000, 16, &[0; 10]), 600.0),
            Err(Fehler::Format(_))
        ));
        assert_eq!(
            lesen(&wav_roh(1, 1, 8000, 16, &[]), 600.0),
            Err(Fehler::Leer)
        );
        assert_eq!(
            lesen(&wav16(&vec![0.0; 16000 * 3], 16000), 2.0),
            Err(Fehler::ZuLang)
        );
        assert!(matches!(
            lesen(b"RIFF\0\0\0\0WAVE", 600.0),
            Err(Fehler::Format(_))
        ));
    }

    #[test]
    fn fremde_formate() {
        assert!(matches!(
            lesen(b"kein Audio, nur Text", 600.0),
            Err(Fehler::Format(_))
        ));
        let mut ogg = b"OggS".to_vec();
        ogg.extend_from_slice(&[0; 24]);
        ogg.extend_from_slice(b"OpusHead");
        assert_eq!(lesen(&ogg, 600.0), Err(Fehler::Opus));
        assert_eq!(
            lesen(&[0x1A, 0x45, 0xDF, 0xA3, 1, 2], 600.0),
            Err(Fehler::Opus)
        );
    }

    /// Stärke einer Frequenz (Goertzel), relativ.
    fn staerke(x: &[f32], rate: u32, f: f32) -> f32 {
        let w = 2.0 * std::f32::consts::PI * f / rate as f32;
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for v in x {
            let s = v + 2.0 * w.cos() * s1 - s2;
            s2 = s1;
            s1 = s;
        }
        (s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2).sqrt() / x.len() as f32
    }

    #[test]
    fn umrechnen_haelt_ton_und_filtert() {
        // 48 kHz → 16 kHz: 1 kHz bleibt, 12 kHz (über 8 kHz Nyquist) verschwindet
        let rate = 48000;
        let mut x = sinus(1000.0, rate, 1.0);
        let hoch = sinus(12000.0, rate, 1.0);
        for (a, b) in x.iter_mut().zip(&hoch) {
            *a = (*a + b) * 0.5;
        }
        let y = umrechnen(&Ton { rate, werte: x }, RATE_STT);
        assert_eq!(y.len(), 16000);
        let nutz = staerke(&y[100..15900], RATE_STT, 1000.0);
        // 12 kHz würde bei 16 kHz auf 4 kHz gespiegelt
        let spiegel = staerke(&y[100..15900], RATE_STT, 4000.0);
        assert!(nutz > 0.1, "{nutz}");
        assert!(spiegel < nutz / 100.0, "{spiegel} vs {nutz}");
        // 8 kHz → 16 kHz: Länge verdoppelt, Ton bleibt
        let z = umrechnen(
            &Ton {
                rate: 8000,
                werte: sinus(440.0, 8000, 0.5),
            },
            RATE_STT,
        );
        assert_eq!(z.len(), 8000);
        assert!(staerke(&z[100..7900], RATE_STT, 440.0) > 0.2);
        // gleiche Rate: unverändert
        let w = vec![0.1, 0.2];
        assert_eq!(
            umrechnen(
                &Ton {
                    rate: 16000,
                    werte: w.clone()
                },
                16000
            ),
            w
        );
    }
}
