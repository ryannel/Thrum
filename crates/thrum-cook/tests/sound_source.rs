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
fn extensible_8_bit_pcm_cooks_identically_in_packed_and_padded_containers() {
    for channels in [1, 2] {
        let samples = [0.0, -32_768.0, 32_512.0, 256.0, -256.0, 16_384.0];
        let packed = wav(&samples, channels, TARGET, 1, 8);
        let expected = product("packed.wav", &packed, AudioKind::Sound);
        for width in 1..=4 {
            let source = extensible_pcm(&packed, 8, width);
            assert_eq!(
                product("extensible.wav", &source, AudioKind::Sound),
                expected,
                "{channels} channels, {width} bytes per sample"
            );
        }
    }
}

#[test]
fn extensible_16_bit_pcm_round_trips_at_every_container_width() {
    let frames = [i16::MIN, -16_384, -1, 0, 1, 16_384, i16::MAX];
    for channels in [1_u16, 2] {
        let samples: Vec<f64> = (0..frames.len())
            .flat_map(|frame| {
                [frames[frame], frames[(frame + 3) % frames.len()]]
                    .into_iter()
                    .take(usize::from(channels))
                    .map(f64::from)
            })
            .collect();
        let packed = wav(&samples, channels, TARGET, 1, 16);
        let expected = product("packed.wav", &packed, AudioKind::Sound);
        assert_eq!(
            SoundProduct::open(&expected).expect("sound product").pcm(),
            &packed[44..]
        );
        for width in 2..=4 {
            let source = extensible_pcm(&packed, 16, width);
            assert_eq!(
                product("extensible.wav", &source, AudioKind::Sound),
                expected,
                "{channels} channels, {width} bytes per sample"
            );
        }
    }
}

#[test]
fn extensible_24_bit_pcm_cooks_identically_in_packed_and_padded_containers() {
    for channels in [1, 2] {
        let samples = tone(TARGET, 4_800, &[1000, 440][..usize::from(channels)]);
        let packed = wav(&samples, channels, TARGET, 1, 24);
        let expected = product("packed.wav", &packed, AudioKind::Sound);
        for width in [3, 4] {
            let source = extensible_pcm(&packed, 24, width);
            assert_eq!(
                product("extensible.wav", &source, AudioKind::Sound),
                expected,
                "{channels} channels, {width} bytes per sample"
            );
        }
    }
}

fn extensible_pcm(packed: &[u8], valid_bits: u16, width: u16) -> Vec<u8> {
    let packed_width = usize::from(valid_bits / 8);
    let channels = u16::from_le_bytes([packed[22], packed[23]]);
    let align = channels * width;
    let data_len = u32::from_le_bytes(packed[40..44].try_into().expect("data length"));
    // An 8-bit container is unsigned. Wider integer containers are signed.
    let sign_bias = if valid_bits == 8 && width > 1 {
        0x80
    } else {
        0
    };
    let payload: Vec<u8> = packed[44..][..data_len as usize]
        .chunks_exact(packed_width)
        .flat_map(|sample| {
            std::iter::repeat_n(0, usize::from(width) - packed_width)
                .chain(sample.iter().map(|byte| byte ^ sign_bias))
        })
        .collect();
    let size = u32::try_from(payload.len()).expect("short WAV fixture");
    let mut source = packed[..36].to_vec();
    source[4..8].copy_from_slice(&(60 + size + size % 2).to_le_bytes());
    source[16..20].copy_from_slice(&40_u32.to_le_bytes());
    source[20..22].copy_from_slice(&0xfffe_u16.to_le_bytes());
    source[28..32].copy_from_slice(&(TARGET * u32::from(align)).to_le_bytes());
    source[32..34].copy_from_slice(&align.to_le_bytes());
    source[34..36].copy_from_slice(&(width * 8).to_le_bytes());
    source.extend(22_u16.to_le_bytes());
    source.extend(valid_bits.to_le_bytes());
    source.extend(0_u32.to_le_bytes());
    source.extend([
        1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71,
    ]);
    source.extend(b"data");
    source.extend(size.to_le_bytes());
    source.extend(payload);
    if size % 2 != 0 {
        source.push(0);
    }
    source
}

#[test]
fn short_sources_keep_their_rounded_duration_after_resampling() {
    for (rate, output_frames) in [(22_050, 7), (44_100, 3), (96_000, 2)] {
        let source = wav(&[2000.0; 3], 1, rate, 1, 16);
        let bytes = product("short.wav", &source, AudioKind::Sound);
        let sound = SoundProduct::open(&bytes).expect("sound product");
        assert_eq!(sound.frames(), output_frames);
        assert!(sound.samples().any(|sample| sample != 0));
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
    let mut integer_32 = extensible_pcm(&wav_source, 16, 4);
    integer_32[38..40].copy_from_slice(&32_u16.to_le_bytes());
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
        ("integer-32.wav", "PCM", integer_32),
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
