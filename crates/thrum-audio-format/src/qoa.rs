//! QOA frame layout and allocation-free sample decoder.
//!
//! The dequantization table and LMS filter follow Dominic Szablewski's MIT-licensed
//! QOA reference. See the AUDIO provenance record for the pinned source and notice.

use super::{MusicLayout, SAMPLE_RATE};

/// Maximum samples per channel in one QOA frame.
pub const FRAME_SAMPLES: u32 = 5120;
/// Samples per channel encoded by a QOA slice.
pub const SLICE_SAMPLES: u32 = 20;

pub(super) fn frame_size(samples: u32, channels: u8) -> u32 {
    8 + u32::from(channels) * (16 + 8 * samples.div_ceil(SLICE_SAMPLES))
}

/// Byte count of the standalone QOA file inside a cooked track.
pub(super) fn file_size(frames: u32, channels: u8) -> u64 {
    let tail = frames % FRAME_SAMPLES;
    8 + u64::from(frames / FRAME_SAMPLES) * u64::from(frame_size(FRAME_SAMPLES, channels))
        + u64::from(if tail == 0 {
            0
        } else {
            frame_size(tail, channels)
        })
}

pub(super) fn frame_offset(frame: u32, channels: u8) -> usize {
    // The product's layout already checked that the total file size fits usize.
    (frame / FRAME_SAMPLES) as usize * frame_size(FRAME_SAMPLES, channels) as usize
}

/// Build the big-endian header of a 48 kHz QOA frame.
pub fn frame_header(samples: u32, channels: u8) -> [u8; 8] {
    (u64::from(channels) << 56
        | u64::from(SAMPLE_RATE) << 32
        | u64::from(samples) << 16
        | u64::from(frame_size(samples, channels)))
    .to_be_bytes()
}

/// Reference QOA residual magnitudes and signs, indexed by scale and three-bit code.
pub const DEQUANT: [[i32; 8]; 16] = [
    [1, -1, 3, -3, 5, -5, 7, -7],
    [5, -5, 18, -18, 32, -32, 49, -49],
    [16, -16, 53, -53, 95, -95, 147, -147],
    [34, -34, 113, -113, 203, -203, 315, -315],
    [63, -63, 210, -210, 378, -378, 588, -588],
    [104, -104, 345, -345, 621, -621, 966, -966],
    [158, -158, 528, -528, 950, -950, 1477, -1477],
    [228, -228, 760, -760, 1368, -1368, 2128, -2128],
    [316, -316, 1053, -1053, 1895, -1895, 2947, -2947],
    [422, -422, 1405, -1405, 2529, -2529, 3934, -3934],
    [548, -548, 1828, -1828, 3290, -3290, 5117, -5117],
    [696, -696, 2320, -2320, 4176, -4176, 6496, -6496],
    [868, -868, 2893, -2893, 5207, -5207, 8099, -8099],
    [1064, -1064, 3548, -3548, 6386, -6386, 9933, -9933],
    [1286, -1286, 4288, -4288, 7718, -7718, 12005, -12005],
    [1536, -1536, 5120, -5120, 9216, -9216, 14336, -14336],
];

/// One channel's QOA predictor state, shared by the decoder and authoring encoder.
#[derive(Clone, Copy, Default)]
pub struct Lms {
    /// Last four reconstructed samples, oldest first.
    pub history: [i32; 4],
    /// Four Q13 filter coefficients, oldest sample first.
    pub weights: [i32; 4],
}

impl Lms {
    /// Predict the sample using the fixed-point reference arithmetic.
    #[inline]
    pub fn predict(self) -> i32 {
        self.weights
            .into_iter()
            .zip(self.history)
            .fold(0_i32, |sum, (weight, sample)| {
                // Hostile histories/weights can overflow the signed QOA accumulator.
                sum.wrapping_add(weight.wrapping_mul(sample))
            })
            >> 13
    }

    /// Apply a residual, update the predictor and return the clamped sample.
    #[inline]
    pub fn reconstruct(&mut self, predicted: i32, residual: i32) -> i16 {
        let sample = predicted
            .saturating_add(residual)
            .clamp(i32::from(i16::MIN), i32::from(i16::MAX));
        let delta = residual >> 4;
        for (weight, previous) in self.weights.iter_mut().zip(self.history) {
            *weight = weight.wrapping_add(if previous < 0 { -delta } else { delta });
        }
        self.history = [self.history[1], self.history[2], self.history[3], sample];
        #[expect(clippy::cast_possible_truncation, reason = "sample was clamped to i16")]
        let sample = sample as i16;
        sample
    }

    fn read(bytes: &[u8; 16]) -> Self {
        let (words, _) = bytes.as_chunks::<2>();
        Self {
            history: core::array::from_fn(|i| i32::from(i16::from_be_bytes(words[i]))),
            weights: core::array::from_fn(|i| i32::from(i16::from_be_bytes(words[4 + i]))),
        }
    }
}

/// Fixed decoder state. Copying it at a loop point preserves the exact predictor
/// state and slice position without decoding any unplayed samples when looping.
#[derive(Clone, Copy, Default)]
pub struct Cursor {
    position: u32,
    lms: [Lms; 2],
    slices: [u64; 2],
}

impl Cursor {
    /// Track frame that the next successful read will return.
    pub fn position(&self) -> u32 {
        self.position
    }

    /// Creates a placeholder cursor positioned at `position` prior to seeking inside a stretch block.
    pub fn at_position(position: u32) -> Self {
        Self {
            position,
            ..Self::default()
        }
    }

    /// Restores the decoder at a track frame using its block's stored predictor.
    /// Returns none for an invalid position or an unavailable compressed slice.
    pub fn seek(layout: MusicLayout, bytes: &[u8], position: u32) -> Option<Self> {
        Self::seek_layer(layout, bytes, 0, position)
    }

    /// Restores the decoder for one layer at the given track frame.
    pub fn seek_layer(
        layout: MusicLayout,
        bytes: &[u8],
        layer: usize,
        position: u32,
    ) -> Option<Self> {
        if position > layout.frames() || layer >= layout.layers() {
            return None;
        }
        let mut cursor = Self {
            position: position - position % FRAME_SAMPLES,
            ..Self::default()
        };
        while cursor.position < position {
            cursor.next_layer(layout, bytes, layer)?;
        }
        Some(cursor)
    }

    /// Restores the decoder for one layer at `position` using a standalone multi-layer stretch block.
    /// Returns none if `position` is outside the stretch or the block is truncated.
    pub fn seek_layer_in_stretch(
        layout: MusicLayout,
        stretch_start: u32,
        block: &[u8],
        layer: usize,
        position: u32,
    ) -> Option<Self> {
        let count = layout
            .frames()
            .checked_sub(stretch_start)?
            .min(FRAME_SAMPLES);
        if position < stretch_start || position > stretch_start + count || layer >= layout.layers()
        {
            return None;
        }
        let mut cursor = Self {
            position: stretch_start,
            ..Self::default()
        };
        while cursor.position < position {
            cursor.next_layer_in_stretch(layout, stretch_start, block, layer)?;
        }
        Some(cursor)
    }

    /// Decode one stereo frame, duplicating mono. Returns none at the end or if its
    /// slice has not arrived. The bytes must be the prefix for this layout.
    #[inline]
    pub fn next(&mut self, layout: MusicLayout, bytes: &[u8]) -> Option<[i16; 2]> {
        self.next_layer(layout, bytes, 0)
    }

    /// Decode one stereo frame of a layer from a standalone multi-layer stretch block.
    /// Returns none if the cursor is outside the block's frame span or the block is short.
    #[inline]
    pub fn next_layer_in_stretch(
        &mut self,
        layout: MusicLayout,
        stretch_start: u32,
        block: &[u8],
        layer: usize,
    ) -> Option<[i16; 2]> {
        if self.position < stretch_start
            || self.position >= layout.frames()
            || layer >= layout.layers()
        {
            return None;
        }
        let count = (layout.frames() - stretch_start).min(FRAME_SAMPLES);
        let frame_sample = self.position - stretch_start;
        if frame_sample >= count {
            return None;
        }
        let channels = usize::from(layout.channels());
        let slice_sample = frame_sample % SLICE_SAMPLES;
        if slice_sample == 0 {
            let frame = layer * frame_size(count, layout.channels()) as usize;
            let slice =
                frame + 8 + 16 * channels + (frame_sample / SLICE_SAMPLES) as usize * 8 * channels;
            let (words, _) = block.get(slice..slice + 8 * channels)?.as_chunks::<8>();
            for (channel, word) in words.iter().enumerate() {
                self.slices[channel] = u64::from_be_bytes(*word);
                if frame_sample == 0 {
                    let start = frame + 8 + 16 * channel;
                    self.lms[channel] = Lms::read(block.get(start..)?.first_chunk()?);
                }
            }
        }
        let mut pcm = [0; 2];
        for (channel, sample) in pcm.iter_mut().enumerate().take(channels) {
            let word = self.slices[channel];
            let scale = (word >> 60) as usize;
            let shift = 57 - slice_sample * 3;
            let code = ((word >> shift) & 7) as usize;
            let lms = &mut self.lms[channel];
            *sample = lms.reconstruct(lms.predict(), DEQUANT[scale][code]);
        }
        if channels == 1 {
            pcm[1] = pcm[0];
        }
        self.position += 1;
        Some(pcm)
    }

    /// Decode one stereo frame of a layer, duplicating mono.
    #[inline]
    pub fn next_layer(
        &mut self,
        layout: MusicLayout,
        bytes: &[u8],
        layer: usize,
    ) -> Option<[i16; 2]> {
        if self.position >= layout.frames() || layer >= layout.layers() {
            return None;
        }
        let channels = usize::from(layout.channels());
        let frame_sample = self.position % FRAME_SAMPLES;
        let slice_sample = frame_sample % SLICE_SAMPLES;
        if slice_sample == 0 {
            let frame = layout.frame_at(self.position - frame_sample, layer);
            let slice =
                frame + 8 + 16 * channels + (frame_sample / SLICE_SAMPLES) as usize * 8 * channels;
            let (words, _) = bytes.get(slice..slice + 8 * channels)?.as_chunks::<8>();
            for (channel, word) in words.iter().enumerate() {
                self.slices[channel] = u64::from_be_bytes(*word);
                if frame_sample == 0 {
                    let start = frame + 8 + 16 * channel;
                    self.lms[channel] = Lms::read(bytes.get(start..)?.first_chunk()?);
                }
            }
        }
        let mut pcm = [0; 2];
        for (channel, sample) in pcm.iter_mut().enumerate().take(channels) {
            let word = self.slices[channel];
            let scale = (word >> 60) as usize;
            let shift = 57 - slice_sample * 3;
            let code = ((word >> shift) & 7) as usize;
            let lms = &mut self.lms[channel];
            *sample = lms.reconstruct(lms.predict(), DEQUANT[scale][code]);
        }
        if channels == 1 {
            pcm[1] = pcm[0];
        }
        self.position += 1;
        Some(pcm)
    }
}
