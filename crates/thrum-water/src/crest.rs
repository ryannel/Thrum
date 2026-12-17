use bytemuck::{Pod, Zeroable};
use thrum_sea_model::Component;

const DIRS: usize = 8;
/// Floating bodies that keep the render-only crown lift off their hulls.
pub(super) const HULLS: usize = 16;
const TARGET_WAVELENGTH: f64 = 44.0;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(super) struct Crests {
    modes: [[f32; 4]; DIRS],
    anchor_gain: [f32; 4],
    crown: [f32; 4],
    /// Wave-group vector and phase, then the current spray exposure in seconds.
    group: [f32; 4],
    /// World x, z and radius of each hull the crown lift keeps clear; radius 0 is unused.
    hulls: [[f32; 4]; HULLS],
}

impl Crests {
    #[expect(clippy::cast_possible_truncation, reason = "shutter bounded to 1/30 s")]
    pub(super) fn set_spray_exposure(&mut self, interval: f64) {
        self.group[3] = interval.min(1. / 30.) as f32;
    }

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
        // A shorter crosswind beat breaks the long ridge into wave groups.
        // Anchor its phase just like the mode phases for large world coordinates.
        let group = [-z / speed * 2.7 * ridge_k, x / speed * 2.7 * ridge_k];
        let phase = group[0].mul_add(f64::from(anchor[0]), group[1] * f64::from(anchor[1]))
            - 0.016 * seconds;
        Self {
            modes,
            group: [
                group[0] as f32,
                group[1] as f32,
                phase.rem_euclid(std::f64::consts::TAU) as f32,
                0.0,
            ],
            anchor_gain: [anchor[0], anchor[1], gain as f32, strength as f32],
            crown: [
                height_rms.max(0.001),
                (2.65 * 2.05) * height_rms * strength as f32,
                added_variance as f32,
                cross_term as f32,
            ],
            hulls: [[0.0; 4]; HULLS],
        }
    }

    /// Name the hulls whose surroundings the drawn crown lift keeps clear, nearest the
    /// crest anchor first. The lift is drawn only: the query does not see it, so a hull
    /// left inside a lifted crest would read as sunk in it.
    #[expect(clippy::cast_possible_truncation, reason = "hull discs are GPU metres")]
    pub(super) fn keep_clear(&mut self, bodies: &[crate::interaction::BodyPressure]) {
        self.hulls = [[0.0; 4]; HULLS];
        if !self.active() {
            return;
        }
        let anchor = [
            f64::from(self.anchor_gain[0]),
            f64::from(self.anchor_gain[1]),
        ];
        let reach = |body: &crate::interaction::BodyPressure| {
            (body.place[0] - anchor[0]).hypot(body.place[1] - anchor[1])
        };
        let mut nearest: Vec<_> = bodies.iter().collect();
        nearest.sort_by(|a, b| reach(a).total_cmp(&reach(b)));
        for (slot, body) in self.hulls.iter_mut().zip(nearest) {
            // The footprint is a Gaussian of the hull's pressure; 2.5 standard
            // deviations along its longer axis covers the hull at any heading.
            let radius = 2.5 * body.footprint[0].max(body.footprint[1]);
            *slot = [
                body.place[0] as f32,
                body.place[1] as f32,
                radius as f32,
                0.0,
            ];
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
        thrum_test_support::record!(Crests as "CrestField", modes, anchor_gain, crown, group, hulls)
    }
}
