mod vorbis;
mod wav;

use std::f64::consts::PI;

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
    let mut output = Vec::with_capacity(capacity);
    let ratio = f64::from(rate) / f64::from(SAMPLE_RATE);
    // A centered 96-lobe Blackman window. Downsampling widens the window in input
    // samples so that the cutoff follows the output Nyquist limit instead of folding.
    let cutoff = ratio.recip().min(1.0);
    let radius = 48.0 / cutoff;
    for frame in 0..length {
        let center = f64::from(frame) * ratio;
        // Clamped to real source indices. Values are integral and nonnegative.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "integral source indices clipped to the source"
        )]
        let first = (center - radius).ceil().max(0.0) as usize;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "integral source indices clipped to the source"
        )]
        let end = ((center + radius).floor() as usize)
            .saturating_add(1)
            .min(samples.len() / width);
        let mut total = [0.0; 2];
        let mut weight_sum = 0.0;
        for index in first..end {
            #[expect(
                clippy::cast_precision_loss,
                reason = "source frame indices are far below f64 integer precision"
            )]
            let delta = index as f64 - center;
            let angle = PI * delta / radius;
            let window = 0.42 + 0.5 * angle.cos() + 0.08 * (2.0 * angle).cos();
            let x = PI * delta * cutoff;
            let sinc = if x == 0.0 { 1.0 } else { x.sin() / x };
            let weight = window * sinc;
            weight_sum += weight;
            for (sum, sample) in total.iter_mut().zip(&samples[index * width..][..width]) {
                *sum += sample * weight;
            }
        }
        output.extend(
            total[..width]
                .iter()
                .map(|value| quantize(value / weight_sum)),
        );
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
