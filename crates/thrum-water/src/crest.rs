use bytemuck::{Pod, Zeroable};
use thrum_sea_model::Component;

const DIRS: usize = 8;
const TARGET_WAVELENGTH: f64 = 44.0;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(super) struct Crests {
    modes: [[f32; 4]; DIRS],
    anchor_gain: [f32; 4],
    crown: [f32; 4],
    group: [f32; 4],
}

impl Crests {
    pub(super) fn active(self) -> bool {
        self.anchor_gain[3] > 0.0
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded crest records use GPU metres and angles"
    )]
    pub(super) fn new(
        long: &[Component],
        wind: [f32; 2],
        anchor: [f32; 2],
        seconds: f64,
        height_rms: f32,
        choppiness: f64,
    ) -> Self {
        let [x, z] = wind.map(f64::from);
        let speed = x.hypot(z);
        if speed <= 8.0 {
            return Self::zeroed();
        }
        let ridge_k = std::f64::consts::TAU / TARGET_WAVELENGTH;
        let length = |wave: &Component| wave.wave_vector[0].hypot(wave.wave_vector[1]);
        let (bands, _) = long.as_chunks::<DIRS>();
        let Some(band) = bands.iter().min_by(|a, b| {
            let error = |band: &[Component; DIRS]| (length(&band[0]) / ridge_k).ln().abs();
            error(a).total_cmp(&error(b))
        }) else {
            return Self::zeroed();
        };
        let t = ((speed - 8.0) / 10.0).min(1.0);
        let strength = t * t * (3.0 - 2.0 * t);
        let mut contraction = 0.0;
        let modes = std::array::from_fn(|index| {
            let wave = band[index];
            let [kx, kz] = wave.wave_vector;
            let k = length(&wave);
            let direction = (kx.mul_add(x, kz * z) / (k * speed)).max(0.0);
            let amplitude = strength * wave.amplitude * direction * direction;
            contraction += amplitude * k;
            [
                kx as f32,
                kz as f32,
                wave.anchored_phase(anchor.map(f64::from), seconds) as f32,
                amplitude as f32,
            ]
        });
        if contraction == 0.0 {
            return Self::zeroed();
        }
        let gain = (0.56 / contraction).min(7.0);
        let (added_variance, cross_term) =
            band.iter()
                .zip(modes)
                .fold((0.0, 0.0), |sum, (wave, mode)| {
                    let k = length(wave);
                    let compression = gain * k * f64::from(mode[3]);
                    let field = choppiness * k * wave.amplitude;
                    (
                        sum.0 + 0.5 * compression * compression,
                        sum.1 + field * compression,
                    )
                });
        // Blend two fixed crosswind beats instead of turning a spatial phase
        // about the world origin. A heading edit changes their weights, not
        // the positions of the peaks. Rebase both phases at the local anchor.
        let group_k = 2.7 * ridge_k;
        let group_time = -0.016 * seconds;
        let phase_x = (-group_k).mul_add(f64::from(anchor[0]), group_time);
        let phase_z = group_k.mul_add(f64::from(anchor[1]), group_time);
        Self {
            modes,
            group: [
                phase_x.rem_euclid(std::f64::consts::TAU) as f32,
                phase_z.rem_euclid(std::f64::consts::TAU) as f32,
                (x / speed).powi(2) as f32,
                group_k as f32,
            ],
            anchor_gain: [anchor[0], anchor[1], gain as f32, strength as f32],
            crown: [
                height_rms.max(0.001),
                2.65 * height_rms * strength as f32,
                added_variance as f32,
                cross_term as f32,
            ],
        }
    }

    pub(super) fn expand_bounds(self, displacement: [f32; 2]) -> [f32; 2] {
        if self.anchor_gain[3] == 0.0 {
            return displacement;
        }
        let amplitude: f32 = self.modes.iter().map(|mode| mode[3]).sum();
        [
            (displacement[0] + amplitude * self.anchor_gain[2]).next_up(),
            (displacement[1] + amplitude + self.crown[1]).next_up(),
        ]
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::Crests;

    pub(crate) fn record_layout() -> thrum_test_support::records::RecordLayout {
        thrum_test_support::record!(Crests as "CrestField", modes, anchor_gain, crown, group)
    }
}
