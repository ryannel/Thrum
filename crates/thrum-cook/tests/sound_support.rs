use std::{f64::consts::TAU, path::Path};

use thrum_cook::{AudioKind, cook_audio};

pub(crate) const TARGET: u32 = 48_000;
pub(crate) const OGG_MONO: &[u8] = include_bytes!("fixtures/audio/tone-44100-1.ogg");
pub(crate) const OGG_STEREO_TONES: &[u8] = include_bytes!("fixtures/audio/two-tones-44100.ogg");
pub(crate) const AMPLITUDE: f64 = 12_000.0;
pub(crate) const OGG_LENGTH_TOLERANCE: usize = 1; // Final Vorbis granule, rounded to 48 kHz.

pub(crate) fn tone(rate: u32, frames: u32, hz: &[u32]) -> Vec<f64> {
    (0..frames)
        .flat_map(|frame| {
            hz.iter().map(move |&hz| {
                AMPLITUDE * (TAU * f64::from(hz) * f64::from(frame) / f64::from(rate)).sin()
            })
        })
        .collect()
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "fixture levels fit their PCM formats"
)]
pub(crate) fn wav(samples: &[f64], channels: u16, rate: u32, encoding: u16, bits: u16) -> Vec<u8> {
    let width = bits / 8;
    let align = channels * width;
    let size = u32::try_from(samples.len()).expect("short source") * u32::from(width);
    let pad = size % 2;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + size + pad).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    bytes.extend(encoding.to_le_bytes());
    bytes.extend(channels.to_le_bytes());
    bytes.extend(rate.to_le_bytes());
    bytes.extend((rate * u32::from(align)).to_le_bytes());
    bytes.extend(align.to_le_bytes());
    bytes.extend(bits.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(size.to_le_bytes());
    for &sample in samples {
        match (encoding, bits) {
            (3, 32) => bytes.extend(((sample / 32_768.0) as f32).to_le_bytes()),
            (_, 8) => bytes.push(((sample / 256.0).round() + 128.0) as u8),
            (_, 24) => bytes.extend(&((sample * 256.0).round() as i32).to_le_bytes()[..3]),
            _ => bytes.extend((sample.round() as i16).to_le_bytes()),
        }
    }
    if pad == 1 {
        bytes.push(0);
    }
    bytes
}

pub(crate) fn pcm_wav(channels: u16, frames: u32) -> Vec<u8> {
    let hz = &([440, 1000])[..usize::from(channels)];
    wav(&tone(TARGET, frames, hz), channels, TARGET, 1, 16)
}

pub(crate) fn product(name: &str, bytes: &[u8], kind: AudioKind) -> Vec<u8> {
    cook_audio(Path::new(name), bytes, kind).expect("cook valid source")
}

pub(crate) fn assert_tone(samples: &[i16], hz: u32) {
    let mut sign = None;
    let mut crossings = 0;
    for &sample in samples.iter().filter(|&&sample| sample != 0) {
        let positive = sample > 0;
        crossings += usize::from(sign.is_some_and(|last| last != positive));
        sign = Some(positive);
    }
    let expected = 2.0 * f64::from(hz) * samples.len() as f64 / f64::from(TARGET);
    assert!(
        (crossings as f64 - expected).abs() <= expected * 0.01,
        "{crossings} crossings, expected {expected} at {hz} Hz"
    );
    let rms = rms(samples);
    let db = 20.0 * (rms / (AMPLITUDE / 2.0_f64.sqrt())).log10();
    assert!(db.abs() <= 1.0, "{hz} Hz level deviates by {db} dB");
}

pub(crate) fn rms(samples: &[i16]) -> f64 {
    (samples
        .iter()
        .map(|&sample| f64::from(sample).powi(2))
        .sum::<f64>()
        / samples.len() as f64)
        .sqrt()
}

pub(crate) fn amplitude_at(samples: &[i16], hz: u32) -> f64 {
    let (real, imag) = samples
        .iter()
        .enumerate()
        .fold((0.0, 0.0), |(real, imag), (i, &sample)| {
            let phase = TAU * f64::from(hz) * i as f64 / f64::from(TARGET);
            let (sin, cos) = phase.sin_cos();
            (
                real + f64::from(sample) * cos,
                imag + f64::from(sample) * sin,
            )
        });
    2.0 * real.hypot(imag) / samples.len() as f64
}
