use thrum_asset::audio::{MusicProduct, SoundProduct, qoa::Cursor};
use thrum_cook::AudioKind;

use crate::sound_support::{
    OGG_LENGTH_TOLERANCE, OGG_STEREO_TONES, amplitude_at, assert_tone, pcm_wav, product, wav,
};

const MUSIC: AudioKind = AudioKind::Music { loop_seconds: None };

#[test]
fn cook_encoder_matches_kept_reference_decoder_digests() {
    let expected = include_str!("fixtures/audio/cook-reference.digest");
    for (channels, digest) in [1, 2].into_iter().zip(expected.lines()) {
        let bytes = product("reference.wav", &pcm_wav(channels, 5853), MUSIC);
        let samples = decoded(&bytes, u8::try_from(channels).expect("mono or stereo"));
        let pcm: Vec<u8> = (0..samples[0].len())
            .flat_map(|frame| {
                samples
                    .iter()
                    .flat_map(move |channel| channel[frame].to_le_bytes())
            })
            .collect();
        assert_eq!(blake3::hash(&pcm).to_hex().as_str(), digest);
    }
    assert_eq!(expected.lines().count(), 2);
}

#[test]
fn cooked_wav_and_vorbis_tracks_keep_each_channels_tone() {
    let stereo = pcm_wav(2, 36_000);
    let mono = pcm_wav(1, 36_000);
    for (name, source, channels, tolerance) in [
        ("tones.wav", stereo.as_slice(), 2, 0),
        ("tones.ogg", OGG_STEREO_TONES, 2, OGG_LENGTH_TOLERANCE),
        ("mono.wav", &mono, 1, 0),
    ] {
        let bytes = product(name, source, MUSIC);
        let output = decoded(&bytes, channels);
        assert!(output[0].len().abs_diff(36_000) <= tolerance);
        for (channel, (own, other)) in [(440, 1000), (1000, 440)]
            .into_iter()
            .enumerate()
            .take(usize::from(channels))
        {
            let samples = output[channel].as_slice();
            assert_tone(samples, own);
            let ratio = amplitude_at(samples, other) / amplitude_at(samples, own);
            assert!(
                20.0 * ratio.log10() <= -20.0,
                "channel {channel} crosstalk is {ratio}"
            );
        }
    }
}

fn decoded(bytes: &[u8], channels: u8) -> Vec<Vec<i16>> {
    let product = MusicProduct::open(bytes).expect("cooked track");
    let layout = product.layout();
    assert_eq!(layout.channels(), channels);
    let mut output = vec![Vec::new(); usize::from(channels)];
    let mut cursor = Cursor::default();
    while let Some(frame) = cursor.next(layout, product.bytes()) {
        for (channel, sample) in output.iter_mut().zip(frame) {
            channel.push(sample);
        }
    }
    output
}

/// Whole turns of a tone that begins at its highest point: heard round and round, it is one tone.
fn whole_turns(rate: u32) -> Vec<f64> {
    (0..rate)
        .map(|frame| f64::from(frame) / f64::from(rate) * std::f64::consts::TAU * 440.0)
        .map(|turned| 12_000.0 * turned.cos())
        .collect()
}

/// The sharpest bend of this recording where it goes round, for the sharpest inside it.
fn seam(frames: &[i16]) -> f64 {
    let bend = |at: usize| {
        let frame = |step: usize| f64::from(frames[(at + step) % frames.len()]);
        (frame(0) - 2.0 * frame(1) + frame(2)).abs()
    };
    let sharpest = |frames: std::ops::Range<usize>| frames.map(bend).fold(0.0, f64::max);
    sharpest(frames.len() - 40..frames.len() + 40) / sharpest(10_000..10_400)
}

#[test]
fn a_recording_that_goes_round_does_so_without_a_click() {
    let round = AudioKind::Music {
        loop_seconds: Some(0.0),
    };
    for rate in [22_050, 24_000, 44_100, 48_000] {
        let source = wav(&whole_turns(rate), 1, rate, 1, 16);
        let track = decoded(&product("round.wav", &source, round), 1).remove(0);
        assert!(seam(&track) < 1.5, "a track at {rate} Hz: {}", seam(&track));
        // Nothing says that a thing's own sound is played round and round but its two ends.
        let bytes = product("hum.wav", &source, AudioKind::Sound);
        let hum: Vec<_> = SoundProduct::open(&bytes)
            .expect("a sound")
            .samples()
            .collect();
        assert!(seam(&hum) < 1.5, "a hum at {rate} Hz: {}", seam(&hum));
    }
}

#[test]
fn a_recording_keeps_its_first_and_its_last_frame_at_another_rate() {
    for rate in [22_050, 24_000, 44_100, 96_000] {
        let level = vec![9_000.0; 2_000];
        let bytes = product("level.wav", &wav(&level, 1, rate, 1, 16), AudioKind::Sound);
        let sound = SoundProduct::open(&bytes).expect("sound");
        let furthest = sound.samples().map(|frame| frame.abs_diff(9_000)).max();
        assert!(
            furthest.is_some_and(|away| away < 40),
            "{rate} Hz: {furthest:?}"
        );
    }
}
