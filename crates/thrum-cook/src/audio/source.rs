mod vorbis;
mod wav;

use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};

use super::SAMPLE_RATE;

/// How many frames the filter reads for each one it writes.
const REACH: u32 = 128;

pub(super) struct Source {
    pub(super) channels: u8,
    rate: u32,
    samples: Vec<f64>,
}

/// Frames beside a recording's ends that are compared with how it goes from its last to its first.
const BESIDE: usize = 128;

impl Source {
    /// Whether it sounds on at both of its ends, and its last frame leads to its first as one wave. A thing
    /// may play it round and round, though nothing in the file says so.
    pub(super) fn goes_round(&self) -> bool {
        let width = usize::from(self.channels);
        let frames = self.samples.len() / width;
        if frames < BESIDE * 4 {
            return false;
        }
        let ends = || (0..BESIDE).chain(frames - BESIDE - 2..frames - 2);
        let frame = |channel: usize, place: usize| self.samples[place % frames * width + channel];
        let highest = |places: &mut dyn Iterator<Item = usize>| {
            places
                .flat_map(|place| (0..width).map(move |channel| (channel, place)))
                .map(|(channel, place)| frame(channel, place).abs())
                .fold(0.0, f64::max)
        };
        let heard = highest(&mut (0..frames)) * 0.02;
        let sounds =
            highest(&mut (0..BESIDE)) > heard && highest(&mut (frames - BESIDE..frames)) > heard;
        sounds
            && (0..width).all(|channel| {
                let bend = |place: usize| {
                    let [a, b, c] = [0, 1, 2].map(|step| frame(channel, place + step));
                    (a - 2.0 * b + c).abs()
                };
                let across = bend(frames - 2).max(bend(frames - 1));
                across <= ends().map(bend).fold(0.0, f64::max) * 1.5
            })
    }
}

pub(super) fn read(bytes: &[u8]) -> Result<Source, String> {
    let source = if bytes.starts_with(b"RIFF") {
        wav::read(bytes)?
    } else if bytes.starts_with(b"OggS") {
        vorbis::read(bytes)?
    } else {
        return Err("expected a RIFF WAV or Ogg Vorbis source".into());
    };
    if source.samples.is_empty() {
        return Err("source has no frames".into());
    }
    if source.samples.iter().any(|sample| !sample.is_finite()) {
        return Err("source contains a non-finite sample".into());
    }
    Ok(source)
}

/// The recording's frames at the output's rate. `again` is the second it plays again from after its last one.
pub(super) fn at_output_rate(source: Source, again: Option<f64>) -> Result<Vec<i16>, String> {
    let Source {
        channels,
        rate,
        samples,
    } = source;
    if rate == SAMPLE_RATE {
        return Ok(samples.into_iter().map(quantize).collect());
    }
    let width = usize::from(channels);
    let frames = u64::try_from(samples.len() / width).map_err(|error| error.to_string())?;
    let length = frames
        .checked_mul(u64::from(SAMPLE_RATE))
        .and_then(|frames| frames.checked_add(u64::from(rate) / 2))
        .ok_or("too many source frames")?
        / u64::from(rate);
    let length = u32::try_from(length.max(1)).map_err(|_| "too many 48 kHz frames")?;
    let capacity = (length as usize)
        .checked_mul(width)
        .ok_or("too many 48 kHz samples")?;
    let frames = i64::try_from(frames).map_err(|error| error.to_string())?;
    // A place outside the track is refused with the track's own length later.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a second far outside the track is no frame of it either way"
    )]
    let again = again
        .map(|seconds| (seconds * f64::from(rate)).round() as i64)
        .filter(|from| (0..frames).contains(from));
    let around = Around { frames, again };
    resample(&samples, rate, width, capacity, around)
}

/// What a recording goes on with before its first and behind its last frame, for the filter that reads
/// there. Silence would pull the frames at its ends towards zero, which is heard as a click each time the
/// recording plays again.
#[derive(Clone, Copy)]
struct Around {
    frames: i64,
    /// The frame it plays again from. Without one its first and its last frame are held.
    again: Option<i64>,
}

impl Around {
    fn frame(self, place: i64) -> usize {
        let Self { frames, again } = self;
        let frame = match again {
            Some(from) if place >= frames => from + (place - frames) % (frames - from),
            Some(0) if place < 0 => place.rem_euclid(frames),
            _ => place.clamp(0, frames - 1),
        };
        usize::try_from(frame).expect("a frame of the recording")
    }
}

const fn common_divisor(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { common_divisor(b, a % b) }
}

fn resample(
    samples: &[f64],
    rate: u32,
    channels: usize,
    capacity: usize,
    around: Around,
) -> Result<Vec<i16>, String> {
    let ratio = f64::from(SAMPLE_RATE) / f64::from(rate);
    // Bound the scratch chunk on either side of the converter, including when upsampling.
    let input_frames =
        usize::try_from((1024 * u64::from(rate) / u64::from(SAMPLE_RATE)).clamp(1, 1024))
            .expect("chunk is at most 1024 frames");
    let mut converter = SincFixedIn::new(
        ratio,
        1.0,
        SincInterpolationParameters {
            sinc_len: REACH as usize,
            f_cutoff: 0.95,
            oversampling_factor: 128,
            interpolation: SincInterpolationType::Linear,
            window: WindowFunction::BlackmanHarris,
        },
        input_frames,
        channels,
    )
    .map_err(|error| error.to_string())?;
    let mut input = converter.input_buffer_allocate(true);
    let mut converted = converter.output_buffer_allocate(true);
    let mut output = Vec::with_capacity(capacity);
    // SincFixedIn starts emitting at the first frame it is given, once it has enough lookahead. That is
    // one before the recording, by a stretch that is whole frames at both rates and is left out again.
    let whole = rate / common_divisor(rate, SAMPLE_RATE);
    let lead = u64::from(REACH.div_ceil(whole) * whole);
    let mut before = usize::try_from(lead * u64::from(SAMPLE_RATE) / u64::from(rate))
        .map_err(|error| error.to_string())?;
    let mut places = -i64::try_from(lead).map_err(|error| error.to_string())?..;
    while output.len() < capacity {
        for (slot, place) in (0..input_frames).zip(&mut places) {
            let frame = around.frame(place) * channels;
            for (buffer, sample) in input.iter_mut().zip(&samples[frame..frame + channels]) {
                buffer[slot] = *sample;
            }
        }
        let (_, written) = converter
            .process_into_buffer(&input, &mut converted, None)
            .map_err(|error| error.to_string())?;
        let start = before.min(written);
        before -= start;
        let end = written.min(start + (capacity - output.len()) / channels);
        for frame in start..end {
            output.extend(converted.iter().map(|channel| quantize(channel[frame])));
        }
    }
    Ok(output)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "rounded PCM is clamped to i16"
)]
fn quantize(value: f64) -> i16 {
    (value * 32_768.0).round().clamp(-32_768.0, 32_767.0) as i16
}

fn checked_channels(channels: u16) -> Result<u8, String> {
    match channels {
        1 => Ok(1),
        2 => Ok(2),
        _ => Err(format!("expected one or two channels, found {channels}")),
    }
}
