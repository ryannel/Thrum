use std::{io::Cursor, path::Path};

use ogg::{PacketWriteEndInfo, PacketWriter};
use thrum_asset::audio::SoundProduct;
use thrum_cook::{AudioKind, cook_audio};

use crate::sound_support::{
    AMPLITUDE, OGG_LENGTH_TOLERANCE, TARGET, amplitude_at, assert_tone, pcm_wav, product, rms,
    tone, wav,
};

#[test]
fn integer_48k_mono_and_stereo_round_trip_exactly() {
    for channels in [1, 2] {
        let source = pcm_wav(channels, 829);
        let bytes = product("direct.wav", &source, AudioKind::Sound);
        let sound = SoundProduct::open(&bytes).expect("sound product");
        assert_eq!(
            sound.channels(),
            u8::try_from(channels).expect("mono or stereo")
        );
        assert_eq!(sound.frames(), 829);
        assert_eq!(sound.pcm(), &source[44..]);
    }
}

#[test]
fn source_formats_preserve_tone_length_level_and_channel_count() {
    for (rate, bits, encoding) in [
        (22_050, 16, 1),
        (44_100, 16, 1),
        (96_000, 16, 1),
        (48_000, 8, 1),
        (48_000, 24, 1),
        (48_000, 32, 3),
    ] {
        for channels in [1, 2] {
            let frames = rate * 3 / 4;
            let source = wav(
                &tone(rate, frames, &[1000; 2][..channels]),
                u16::try_from(channels).expect("mono or stereo"),
                rate,
                encoding,
                bits,
            );
            check_tone("formats.wav", &source, channels, frames, rate, 1);
        }
    }
    for (rate, channels, source) in [
        (
            44_100,
            1,
            include_bytes!("fixtures/audio/tone-44100-1.ogg").as_slice(),
        ),
        (
            44_100,
            2,
            include_bytes!("fixtures/audio/tone-44100-2.ogg").as_slice(),
        ),
        (
            48_000,
            1,
            include_bytes!("fixtures/audio/tone-48000-1.ogg").as_slice(),
        ),
        (
            48_000,
            2,
            include_bytes!("fixtures/audio/tone-48000-2.ogg").as_slice(),
        ),
    ] {
        let frames = if rate == TARGET { rate } else { rate * 3 / 4 };
        check_tone(
            "formats.ogg",
            source,
            channels,
            frames,
            rate,
            OGG_LENGTH_TOLERANCE,
        );
    }
}

fn check_tone(
    name: &str,
    source: &[u8],
    channels: usize,
    frames: u32,
    rate: u32,
    tolerance: usize,
) {
    let bytes = product(name, source, AudioKind::Sound);
    let sound = SoundProduct::open(&bytes).expect("sound product");
    let output_frames = usize::try_from(
        (u64::from(frames) * u64::from(TARGET) + u64::from(rate) / 2) / u64::from(rate),
    )
    .expect("short fixture");
    assert!((sound.frames() as usize).abs_diff(output_frames) <= tolerance);
    assert_eq!(usize::from(sound.channels()), channels);
    for channel in 0..channels {
        let samples: Vec<i16> = sound.samples().skip(channel).step_by(channels).collect();
        assert_tone(&samples, 1000);
    }
}

#[test]
fn resampling_rejects_images_and_aliases_and_keeps_isolated_channels() {
    let up = tone(22_050, 22_050, &[8000, 0]);
    let bytes = product("up.wav", &wav(&up, 2, 22_050, 1, 16), AudioKind::Sound);
    let sound = SoundProduct::open(&bytes).expect("sound");
    assert_eq!(sound.frames(), TARGET);
    let active = sound.samples().step_by(2).collect::<Vec<_>>();
    assert!(sound.samples().skip(1).step_by(2).all(|sample| sample == 0));
    let fundamental = amplitude_at(&active, 8000);
    let image = amplitude_at(&active, 14_050);
    assert!((20.0 * (fundamental / AMPLITUDE).log10()).abs() <= 1.0);
    assert!(
        20.0 * (image / fundamental).log10() <= -40.0,
        "{image} vs {fundamental}"
    );

    let down = tone(96_000, 96_000, &[30_000]);
    let bytes = product("down.wav", &wav(&down, 1, 96_000, 1, 16), AudioKind::Sound);
    let sound = SoundProduct::open(&bytes).expect("sound");
    let filtered = sound.samples().collect::<Vec<_>>();
    let db = 20.0 * (rms(&filtered) / (AMPLITUDE / 2.0_f64.sqrt())).log10();
    assert!(db <= -40.0, "out-of-band tone level: {db} dB");
}

#[test]
fn bad_sources_name_file_and_cause() {
    let wav_source = pcm_wav(1, 42);
    let ogg_source = include_bytes!("fixtures/audio/tone-44100-1.ogg");
    let mut other = PacketWriter::new(Cursor::new(Vec::new()));
    other
        .write_packet(
            Box::from(b"OpusHead".as_slice()),
            1,
            PacketWriteEndInfo::EndStream,
            0,
        )
        .expect("non-Vorbis Ogg");
    let other = other.into_inner().into_inner();
    for (name, reason, source) in [
        ("triple.wav", "channels", wav(&[0.0; 3], 3, TARGET, 1, 16)),
        ("empty.wav", "no frames", pcm_wav(1, 0)),
        ("nonpcm.wav", "PCM", wav(&[0.0], 1, TARGET, 7, 8)),
        (
            "truncated.wav",
            "truncated WAV",
            wav_source[..wav_source.len() - 1].to_vec(),
        ),
        (
            "truncated.ogg",
            "truncated Ogg",
            ogg_source[..ogg_source.len() - 1].to_vec(),
        ),
        ("wrong.ogg", "does not contain Vorbis", other),
        (
            "unrecognized.wav",
            "expected a RIFF WAV or Ogg Vorbis source",
            b"not a source".to_vec(),
        ),
        (
            "unrecognized.ogg",
            "expected a RIFF WAV or Ogg Vorbis source",
            b"not a source".to_vec(),
        ),
    ] {
        let error = cook_audio(Path::new(name), &source, AudioKind::Sound)
            .expect_err("source refused")
            .to_string();
        assert!(error.contains(name) && error.contains(reason), "{error}");
    }
}
