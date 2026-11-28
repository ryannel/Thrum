use thrum_asset::audio::{MusicProduct, qoa::Cursor};
use thrum_cook::AudioKind;

use crate::sound_support::{
    OGG_LENGTH_TOLERANCE, OGG_STEREO_TONES, amplitude_at, assert_tone, pcm_wav, product,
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
