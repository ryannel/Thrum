use thrum_sea::Ambient;
use thrum_sea_model::{Component, Spectrum};
use thrum_water_model::Row;
pub(super) mod recovery;
pub(super) mod ripples;
#[cfg(test)]
mod tests;

/// The exposure describes this picture. The elapsed time used for motion
/// vectors can change on a redraw even when the picture is identical.
#[derive(Clone, Copy)]
pub(super) struct Presentation {
    pub(super) seconds: f64,
    pub(super) endpoint: thrum_render::contribution::EffectTime,
    pub(super) level: f64,
    pub(super) exposure: f64,
}

impl Presentation {
    pub(super) fn sample(
        seconds: f64,
        endpoint: thrum_render::contribution::EffectTime,
        level: f64,
        previous: Option<Self>,
    ) -> Self {
        let exposure = previous.map_or(0., |p| {
            let elapsed = seconds - p.seconds;
            if elapsed == 0. {
                p.exposure
            } else {
                elapsed.max(0.)
            }
        });
        Self {
            seconds,
            endpoint,
            level,
            exposure,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Parameters {
    pub(super) level_dt_reset: [f32; 4],
    pub(super) gains: [f32; 4],
    pub(super) lengths: [f32; 4],
    pub(super) cache: [[f32; 4]; 8],
    pub(super) long_covariance: [[f32; 4]; 8],
    pub(super) scatter: [f32; 4],
    pub(super) heights: [f32; 4],
    pub(super) carriage: [f32; 4],
    pub(super) overlay: [u32; 4],
    pub(super) crest_now: crate::crest::Crests,
    pub(super) crest_before: crate::crest::Crests,
    pub(super) recovery: [[f32; 4]; 3],
    pub(super) cavity: [[f32; 4]; 2],
    pub(super) ripples: [[f32; 4]; 24],
    pub(super) inlet: [[f32; 4]; 4],
}
pub(super) fn long_variances(long: &[Component]) -> [[f32; 4]; 8] {
    std::array::from_fn(|level| {
        let cutoff = std::f64::consts::PI / f64::from(1_u32 << level);
        let [xx, xz, zz] = long_covariance(long, cutoff);
        [xx, xz, zz, 0.0]
    })
}

pub(super) fn long_covariance(long: &[Component], cutoff: f64) -> [f32; 3] {
    let mut covariance = [0.0_f64; 3];
    for c in long
        .iter()
        .filter(|c| c.wave_vector[0].hypot(c.wave_vector[1]) > cutoff)
    {
        let [x, z] = c.wave_vector;
        let a = 0.5 * c.amplitude.powi(2);
        for (sum, value) in covariance.iter_mut().zip([a * x * x, a * x * z, a * z * z]) {
            *sum += value;
        }
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "slope variances are prepared once for the GPU's f32 BRDF"
    )]
    covariance.map(|v| v as f32)
}
impl Parameters {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "GPU inputs are bounded metre and second quantities"
    )]
    pub(super) fn new(
        row: Row,
        spectrum: &Spectrum,
        ambient: Option<&Ambient>,
        dt: f64,
        reset: bool,
        previous_level: f64,
        long_variances: [[f32; 4]; 8],
        height_rms: f32,
        heights: [f32; 4],
        deep_scatter: [f32; 3],
        carriage: [f32; 4],
    ) -> Self {
        Self {
            level_dt_reset: [
                row.level as f32,
                dt as f32,
                f32::from(reset),
                previous_level as f32,
            ],
            gains: row.gains.map(|v| v as f32),
            lengths: [
                spectrum.cascades[0].length() as f32,
                spectrum.cascades[1].length() as f32,
                spectrum.cascades[2].length() as f32,
                spectrum.tail_slope_variance as f32,
            ],
            cache: std::array::from_fn(|i| {
                ambient.map_or([0.0; 4], |ambient| {
                    let l = ambient.levels[i];
                    [l.origin[0] as f32, l.origin[1] as f32, l.texel as f32, 0.0]
                })
            }),
            long_covariance: long_variances,
            scatter: [
                deep_scatter[0],
                deep_scatter[1],
                deep_scatter[2],
                height_rms,
            ],
            heights,
            carriage,
            overlay: [0; 4],
            crest_now: bytemuck::Zeroable::zeroed(),
            crest_before: bytemuck::Zeroable::zeroed(),
            recovery: [[1.0, 0.0, 1.0, 0.0]; 3],
            cavity: [[0.; 4]; 2],
            inlet: [[0.; 4]; 4],
            ripples: [[0.; 4]; 24],
        }
    }

    pub(super) fn set_cache_budget(&mut self, levels: u32, covariance: [f32; 3]) {
        // Keep the shared record's size and the flow age in cache[0].w.
        self.cache[1][3] = f32::from(u8::try_from(levels).expect("cache level count"));
        for (level, moment) in self.cache[2..5].iter_mut().zip(covariance) {
            level[3] = moment;
        }
    }

    pub(super) fn set_wave_age(&mut self, cache: f32, wind: [f32; 3]) {
        self.long_covariance[0][3] = cache;
        for (level, age) in self.cache[5..].iter_mut().zip(wind) {
            level[3] = age;
        }
    }
}

pub(super) fn layer_heights(spectrum: &Spectrum) -> [f32; 4] {
    significant_heights(spectrum.band_variances())
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "significant heights are converted to GPU metres"
)]
pub(super) fn significant_heights(energies: [f64; 4]) -> [f32; 4] {
    energies.map(|energy| (4.0 * energy.sqrt()) as f32)
}
#[expect(
    clippy::cast_possible_truncation,
    reason = "the GPU crest mask uses the finite f32 RMS height, prepared once"
)]
pub(super) fn height_rms(spectrum: &Spectrum) -> f32 {
    spectrum.variance().sqrt() as f32
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the bounded spectrum moments are sent to the shader in f32"
)]
pub(super) fn jacobian_variance(spectrum: &Spectrum, choppiness: f64) -> [f32; 4] {
    // In the small-displacement limit the determinant is one plus the
    // Jacobian trace. A travelling mode's trace has amplitude q * k * a.
    [
        spectrum.long.as_slice(),
        spectrum.cascades[0].components(),
        spectrum.cascades[1].components(),
        spectrum.cascades[2].components(),
    ]
    .map(|band| {
        band.iter()
            .map(|mode| {
                let [x, z] = mode.wave_vector;
                0.5 * (choppiness * mode.amplitude).powi(2) * (x * x + z * z)
            })
            .sum::<f64>() as f32
    })
}

// The display clock is reduced in f64 before it is sent to the shader.
pub(super) fn carriage(seconds: f64, period: Option<std::time::Duration>) -> [f32; 4] {
    let period = period.unwrap_or(std::time::Duration::from_secs(4));
    let elapsed_periods = seconds / period.as_secs_f64();
    let phase = elapsed_periods.rem_euclid(1.0);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the foam seed is an exact small integer"
    )]
    let cycle = elapsed_periods.floor().rem_euclid(256.0) as f32;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "unit interval shader phase"
    )]
    let phase = phase as f32;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the continuous cascade phase uses shader time in seconds"
    )]
    let seconds = seconds as f32;
    [phase, period.as_secs_f32(), cycle, seconds]
}
