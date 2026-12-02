use thrum_audio_format::{
    layered_music_header, layered_music_header_size, music_header,
    qoa::{FRAME_SAMPLES, SLICE_SAMPLES, frame_header},
};

/// Names used by the generated layered proof recording.
pub const LAYER_NAMES: [&str; 4] = ["bed", "rhythm", "harmony", "lead"];

/// Generates synchronized stereo QOA signals for the reference script and tap proofs.
/// Each layer varies in a separate phase of a four-frame cycle, in the left channel
/// for the original or the right channel for a replacement. All codes have positive
/// residuals below 16, so a zeroed predictor stays zero and the signals are exact.
///
/// # Panics
/// The ordered names must form a valid layered header.
pub fn layered_fixture(
    frames: u32,
    loop_point: Option<u32>,
    variant: bool,
    layers: &[&str],
) -> Vec<u8> {
    let mut bytes = vec![0; layered_music_header_size(layers).expect("valid fixture names")];
    layered_music_header(&mut bytes, frames, 2, loop_point, layers).expect("sized fixture header");
    fixture_frames(&mut bytes, frames, variant, 0..layers.len());
    bytes
}

/// The same generated signal as one standalone QOA recording, for independent comparisons.
pub fn single_layer_fixture(
    frames: u32,
    loop_point: Option<u32>,
    variant: bool,
    layer: usize,
) -> Vec<u8> {
    let mut bytes = music_header(frames, 2, loop_point).to_vec();
    bytes.extend(b"qoaf");
    bytes.extend(frames.to_be_bytes());
    fixture_frames(&mut bytes, frames, variant, layer..layer + 1);
    bytes
}

/// Exact generated PCM for a fixture layer at a frame, in signed sample units.
pub fn layer_fixture_sample(position: u32, layer: usize, variant: bool) -> [i16; 2] {
    let code = if position as usize % 4 == layer {
        // Vary the pulse magnitude through the recording as a witness to its position.
        let phase = (position / 4)
            .wrapping_mul(2_654_435_761)
            .rotate_left([5, 8, 11, 14][position as usize % 4]);
        [1, 2, 3][phase as usize % 3]
    } else {
        0
    };
    let mut stereo = [1, 1];
    stereo[usize::from(variant)] += code * 2;
    stereo
}

fn fixture_frames(bytes: &mut Vec<u8>, frames: u32, variant: bool, layers: std::ops::Range<usize>) {
    for base in (0..frames).step_by(FRAME_SAMPLES as usize) {
        let count = (frames - base).min(FRAME_SAMPLES);
        for layer in layers.clone() {
            bytes.extend(frame_header(count, 2));
            bytes.extend([0; 32]);
            for slice in (0..count).step_by(SLICE_SAMPLES as usize) {
                let mut words = [0_u64; 2];
                for inside in 0..(count - slice).min(SLICE_SAMPLES) {
                    let [left, right] = layer_fixture_sample(base + slice + inside, layer, variant);
                    for (word, sample) in words.iter_mut().zip([left, right]) {
                        let code = u64::try_from(sample - 1).expect("positive signal");
                        *word |= code << (57 - inside * 3);
                    }
                }
                for word in words {
                    bytes.extend(word.to_be_bytes());
                }
            }
        }
    }
}
