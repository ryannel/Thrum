use thrum_asset::audio::qoa::{self, DEQUANT, FRAME_SAMPLES, Lms, SLICE_SAMPLES};

pub(super) fn qoa(out: &mut Vec<u8>, pcm: &[i16], frames: u32, channels: u8, round: bool) {
    out.extend(b"qoaf");
    out.extend(frames.to_be_bytes());
    let mut encoder = Encoder::new(pcm, channels, round);
    for frame in pcm.chunks(FRAME_SAMPLES as usize * usize::from(channels)) {
        encoder.frame(out, frame);
    }
}

pub(super) struct Encoder {
    channels: u8,
    state: [Lms; 2],
}

impl Encoder {
    /// An encoder for this track. Its predictor begins as if the track's last frames had just played, where
    /// it goes round to its first one, and else as if the first had been held. One that begins from
    /// silence is far off for the first frames of a track that does not begin at zero, and that clicks.
    pub(super) fn new(pcm: &[i16], channels: u8, round: bool) -> Self {
        let width = usize::from(channels);
        let last = (pcm.len() / width).checked_sub(4).filter(|_| round);
        let state = |channel: usize| Lms {
            history: std::array::from_fn(|index| {
                let frame = last.map_or(0, |last| last + index);
                i32::from(pcm[frame * width + channel])
            }),
            weights: [0, 0, -8192, 16384],
        };
        Self {
            channels,
            state: [state(0), state(width - 1)],
        }
    }

    pub(super) fn frame(&mut self, out: &mut Vec<u8>, frame: &[i16]) {
        let width = usize::from(self.channels);
        out.extend(qoa::frame_header(
            u32::try_from(frame.len() / width).expect("one QOA frame"),
            self.channels,
        ));
        for lms in &mut self.state[..width] {
            // The next frame begins with the exact state serialized into its header.
            for value in lms.history.iter_mut().chain(&mut lms.weights) {
                *value = (*value).clamp(i32::from(i16::MIN), i32::from(i16::MAX));
                out.extend(i16::try_from(*value).expect("clamped to i16").to_be_bytes());
            }
        }
        for slice in frame.chunks(SLICE_SAMPLES as usize * width) {
            for (channel, lms) in self.state[..width].iter_mut().enumerate() {
                out.extend(encode_slice(lms, &slice[channel..], width).to_be_bytes());
            }
        }
    }
}

fn encode_slice(state: &mut Lms, pcm: &[i16], width: usize) -> u64 {
    let mut best_error = u64::MAX;
    let mut best_word = 0;
    let mut best_state = *state;
    for (scale, row) in DEQUANT.iter().enumerate() {
        let mut trial = *state;
        let mut word = (scale as u64) << 60;
        let mut error = 0_u64;
        for (index, &sample) in pcm.iter().step_by(width).enumerate() {
            let predicted = trial.predict();
            let residual = i32::from(sample) - predicted;
            let magnitude = residual.abs();
            let bucket = usize::from(magnitude * 2 > row[0] + row[2])
                + usize::from(magnitude * 2 > row[2] + row[4])
                + usize::from(magnitude * 2 > row[4] + row[6]);
            let code = 2 * bucket + usize::from(residual < 0);
            let actual = trial.reconstruct(predicted, row[code]);
            let difference = u64::from(sample.abs_diff(actual));
            error += difference * difference;
            word |= (code as u64) << (57 - index * 3);
            if error >= best_error {
                break;
            }
        }
        if error < best_error {
            best_error = error;
            best_word = word;
            best_state = trial;
        }
    }
    *state = best_state;
    best_word
}
