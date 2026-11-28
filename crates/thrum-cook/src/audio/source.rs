mod vorbis;
mod wav;

use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};

use super::SAMPLE_RATE;

pub(super) struct Source {
    pub(super) channels: u8,
    rate: u32,
    samples: Vec<f64>,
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

pub(super) fn at_output_rate(source: Source) -> Result<Vec<i16>, String> {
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
    resample(&samples, rate, width, capacity)
}

fn resample(
    samples: &[f64],
    rate: u32,
    channels: usize,
    capacity: usize,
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
            sinc_len: 128,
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
    let mut chunks = samples.chunks(input_frames * channels);
    while output.len() < capacity {
        // SincFixedIn starts emitting at the beginning of the source once it has
        // enough lookahead. Pad and flush the end to obtain the rounded duration.
        let chunk = chunks.next().unwrap_or_default();
        for (channel, buffer) in input.iter_mut().enumerate() {
            for (slot, sample) in buffer
                .iter_mut()
                .zip(chunk.iter().skip(channel).step_by(channels))
            {
                *slot = *sample;
            }
            buffer[chunk.len() / channels..].fill(0.0);
        }
        let (_, written) = converter
            .process_into_buffer(&input, &mut converted, None)
            .map_err(|error| error.to_string())?;
        let end = written.min((capacity - output.len()) / channels);
        for frame in 0..end {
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
