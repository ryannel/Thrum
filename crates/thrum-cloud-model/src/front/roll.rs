//! Closed-form travel around the head of the cold current. The labels of
//! the active parcels depend only on the sounding and the committed time.
//! No integration buffer is lost when the observer cuts or seeks.
use super::ascent::{METRES_PER_K, entrainment};
use super::{Cell, Condensate, Parcel, smooth};
use std::f64::consts::{FRAC_PI_4, TAU};

const SAMPLES: u32 = 6;
const FRAGMENTS: u32 = 3;
pub(super) const MAX_PARCELS: usize = 2 * (SAMPLES + FRAGMENTS) as usize;

/// Section through a horizontal roll, in the frame translating with the front.
#[derive(Clone, Copy, Debug)]
pub(super) struct Roll {
    radius: f64,
    rate: f64,
    cooling_depth: f64,
}

// Neighbouring lobes push on one current. Smooth the initial displacement
// over the lateral travel in a turnover, using the same reduced gravity as
// the advancing boundary. Keep the parent updrafts and rainfall in place.
pub(super) fn couple(cells: &mut [Cell; super::CELLS], speed: f64) {
    let sites = cells.each_ref().map(|c| (c.along, c.offset));
    for cell in cells {
        let length = speed * cell.turnover;
        if length > 0.0 {
            let mut weight = 0.0;
            let mut displacement = 0.0;
            for (x, z) in sites {
                let k = (-0.5 * ((x - cell.along) / length).powi(2)).exp();
                weight += k;
                displacement += k * z;
            }
            cell.nose = displacement / weight;
        }
    }
}

impl Roll {
    pub(super) fn new(deficit: f64, depth: f64, width: f64, lift: f64) -> Self {
        // A core cannot be deeper than the current or broader than its
        // feeder. The local inflow sets the tangential speed at its rim.
        let radius = depth.min(0.5 * width);
        Self {
            radius,
            rate: lift / radius,
            cooling_depth: METRES_PER_K * deficit,
        }
    }

    // Heat exchange over a path through the mixing layer, holding dew point
    // fixed. Saturation follows the same dry cooling line as free ascent.
    fn saturation(self, base: f64, core: f64, distance: f64) -> f64 {
        let cooled = -(-entrainment(core) * distance).exp_m1();
        (base - self.cooling_depth * cooled).max(0.0)
    }

    fn packet(self, cell: &Cell, head: f64, lane: f64, birth: f64, age: f64) -> Parcel {
        // The inflow lifts at the nose. Condensate then travels back
        // across the top and sinks into the feeder. A shallow inversion
        // flattens the orbit without changing the horizontal current.
        let angle = age * self.rate;
        let (sine, cosine) = angle.sin_cos();
        let base = cell.ascent.base;
        let height = self.radius.min(head / 3.5);
        // In the moving frame warm air also crosses the roll into the
        // feeder. It travels farther per sample on the upper return.
        // Include that projected arc in the sampling footprint so a
        // continuous stream cannot split into isolated puffs there.
        let pulse = cell.phase + birth / cell.turnover;
        let (side, volume) = pulse.sin_cos();
        let through = cell.inflow() / (self.rate * self.radius);
        let chord = 2.0 * (FRAC_PI_4 * 0.5).sin();
        // Two angular intervals of mixing before release. As for a
        // rising thermal, the core entrains through its circumference.
        let core = 0.5
            * entrainment(self.radius)
            * self.radius
            * (2.0 * FRAC_PI_4 + angle)
            * (1.0 + 0.15 * volume);
        // Two lanes per feeder. Filter the sheet along the line over
        // 1.5 sample spacings, as along the arc of the roll.
        let along = (core * self.radius).hypot(1.5 * super::SPACING / 2.0);
        // The chord is one direction, not independent spreads in height
        // and depth. Factor core² I + t tᵀ into a vertical radius, a
        // conditional cross-front radius and a lean per vertical radius.
        let dz = 1.5 * chord * (cosine - through);
        let dy = 1.5 * chord * sine;
        let vertical = core.hypot(dy);
        let lean = dy * dz / vertical;
        let across = core * vertical.hypot(dz) / vertical;
        let fade_in = smooth(angle / FRAC_PI_4);
        let fade_out = smooth(f64::from(SAMPLES) - angle / FRAC_PI_4);
        Parcel {
            centre: [
                cell.along + lane * cell.radius * 0.5 + 0.25 * self.radius * side,
                base + height * (1.0 - cosine),
                cell.nose + self.radius * (0.5 + sine) - cell.inflow() * age,
            ],
            radii: [along, height * vertical, self.radius * across],
            floor: self.saturation(base, core * self.radius, angle * self.radius),
            concentration: fade_in * fade_out,
            phase: Condensate::Cloud,
            spread: None,
            incline: [0.0, self.radius * lean],
            descent: [0.0; 3],
        }
    }

    /// Smaller fragments pass underneath the rolling cloud. Cool air from
    /// the head mixes into these eddies before they enter the warm inflow.
    /// Their upward speed follows the same angular rate at a smaller radius.
    fn scud(self, cell: &Cell, head: f64, lane: f64, birth: f64, age: f64) -> Parcel {
        let angle = age * self.rate;
        let stage = angle / FRAC_PI_4;
        let phase = cell.phase + birth * self.rate;
        let (side, scale) = (phase * 2.37).sin_cos();
        let traverse = (phase * 3.71).sin();
        let core = self.radius * (0.41 + 0.13 * scale);
        let rise = core.min(head / 3.5);
        let base = cell.ascent.base;
        let release = (base - self.cooling_depth).max(0.0);
        let path = self.radius + angle * core + cell.inflow() * age;
        let floor = self.saturation(base, core, path);
        let fade = smooth(stage) * smooth(f64::from(FRAGMENTS) - stage);
        Parcel {
            centre: [
                cell.along
                    + lane * cell.radius * 0.5
                    + side * self.radius
                    + traverse * rise * angle,
                release + rise * (0.5 + angle),
                cell.nose + self.radius * (0.87 + 0.42 * traverse) - cell.inflow() * age,
            ],
            radii: [core, 0.55 * rise, core + 0.5 * cell.inflow() * age],
            floor,
            concentration: fade * (0.53 + 0.24 * side),
            phase: Condensate::Cloud,
            spread: None,
            incline: [0.0; 2],
            descent: [0.0; 3],
        }
    }

    pub(super) fn emit(self, cell: &Cell, head: f64, age: f64, feed: f64, out: &mut Vec<Parcel>) {
        if self.rate <= 0.0 || feed <= 0.0 || head <= 0.0 {
            return;
        }
        let interval = FRAC_PI_4 / self.rate;
        for lane in [-1.0, 1.0] {
            let start = (cell.phase / TAU + 0.25 * lane).rem_euclid(1.0);
            let generation = age / interval - start;
            if generation < 0.0 {
                continue;
            }
            for i in 0..SAMPLES {
                let index = generation.floor() - f64::from(i);
                if index < 0.0 {
                    break;
                }
                let birth = (index + start) * interval;
                let travel = (generation.fract() + f64::from(i)) * interval;
                let mut packet = self.packet(cell, head, lane, birth, travel);
                packet.concentration *= feed;
                if packet.concentration > 0.0 {
                    out.push(packet);
                }
                if i < FRAGMENTS {
                    let mut fragment = self.scud(cell, head, lane, birth, travel);
                    fragment.concentration *= feed;
                    if fragment.concentration > 0.0
                        && fragment.centre[1] + fragment.radii[1] > fragment.floor
                    {
                        out.push(fragment);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ColdPool, Front, Sounding};
    use std::f64::consts::FRAC_PI_2;

    fn sample(deficit: f64) -> Cell {
        let front = Front::new(
            39,
            Sounding {
                temperature: 25.0,
                dew_point: 19.0,
                lapse_rate: 7.6,
                cap: 10200.0,
                shear: [0.0; 2],
            },
            ColdPool {
                origin: [0.0; 3],
                direction: [0.0, 1.0],
                depth: 1200.0,
                deficit,
            },
        )
        .unwrap();
        front.cells[5].clone()
    }

    #[test]
    fn outflow_joins_the_neighbouring_lanes_without_moving_the_storm() {
        let calm = sample(0.0);
        let cold = sample(7.0);
        assert!((cold.offset - calm.offset).abs() < 1e-10);
        assert!((calm.nose - calm.offset).abs() < 1e-10);
        assert!((cold.nose - cold.offset).abs() > 1.0);

        // A single displaced column in a straight line. The pressure
        // signal reaches both neighbours with equal, decreasing amplitude.
        let mut line = std::array::from_fn(|i| {
            let mut c = cold.clone();
            c.along = f64::from(u32::try_from(i).unwrap()) * super::super::SPACING;
            c.offset = if i == 5 { 1000.0 } else { 0.0 };
            c
        });
        couple(&mut line, cold.advance);
        assert!(line[5].nose < 1000.0 && line[5].nose > line[4].nose);
        assert!(line[4].nose > line[3].nose && line[3].nose > 0.0);
        assert!((line[4].nose - line[6].nose).abs() < 1e-10);
        assert!(line[4].offset.abs() < 1e-10 && (line[5].offset - 1000.0).abs() < 1e-10);
    }

    #[test]
    fn sloping_arc_has_one_long_axis_and_a_finite_mixing_width() {
        let cell = sample(7.0);
        let roll = cell.roll.unwrap();
        for head in [1700.0, 5000.0] {
            let height = roll.radius.min(head / 3.5);
            let at = |angle| roll.packet(&cell, head, 1.0, 0.0, angle / roll.rate);
            for angle in [0.7, 1.6, 2.5, 3.8, 4.5] {
                let p = at(angle);
                let before = at(angle - 1e-4);
                let after = at(angle + 1e-4);
                // Recover the tangent from motion alone in orbit units.
                let y = (after.centre[1] - before.centre[1]) / height;
                let z = (after.centre[2] - before.centre[2]) / roll.radius;
                let len = y.hypot(z);
                let (u, v) = (y / len, z / len);
                let project = |a: f64, b: f64| {
                    [
                        a * p.radii[1] / height + b * p.incline[1] / roll.radius,
                        b * p.radii[2] / roll.radius,
                    ]
                };
                let [a, b] = project(u, v);
                let [c, d] = project(-v, u);
                assert!((a * c + b * d).abs() < 1e-8);
                assert!(a.hypot(b) > c.hypot(d) && c.hypot(d) > 0.0);
            }
        }
    }

    #[test]
    fn scud_mixes_across_the_interface_and_lifts_into_the_flow() {
        let cell = sample(7.0);
        let roll = cell.roll.unwrap();
        let interval = FRAC_PI_4 / roll.rate;
        let at = |step: f64| roll.scud(&cell, 2550.0, -1.0, 0.0, step * interval);
        let entering = at(0.5);
        let active = at(1.0);
        let leaving = at(2.5);
        assert!(at(0.0).concentration.abs() < 1e-12 && at(3.0).concentration.abs() < 1e-12);
        assert!(leaving.floor < entering.floor && entering.floor < cell.ascent.base);
        assert!(leaving.centre[1] > entering.centre[1]);
        let drift = -2.0 * cell.inflow() * interval;
        assert!((leaving.centre[2] - entering.centre[2] - drift).abs() < 1e-9);
        let mut within = active.centre;
        within[1] = within[1].max(active.floor + 40.0);
        assert!(within[1] < cell.ascent.base && active.at(within) > 0.0);
        within[1] = active.floor;
        assert!(active.at(within).abs() < 1e-12);
    }

    #[test]
    fn leading_air_rises_over_the_nose_and_returns_to_the_feeder() {
        let cell = sample(3.0);
        let roll = cell.roll.unwrap();
        let at = |angle| roll.packet(&cell, 2550.0, 1.0, 0.0, angle / roll.rate);
        let low = at(0.1);
        let nose = at((cell.inflow() / (roll.rate * roll.radius)).acos());
        let top = at(2.0 * FRAC_PI_2);
        let rear = at(5.0 * FRAC_PI_4);
        assert!(low.centre[1] < nose.centre[1] && nose.centre[1] < top.centre[1]);
        assert!(nose.centre[2] > low.centre[2] && top.centre[2] < nose.centre[2]);
        assert!(rear.centre[2] < cell.offset && rear.centre[1] < top.centre[1]);
        assert!(at(0.0).concentration.abs() < 1e-12);
        assert!(at(3.0 * FRAC_PI_2).concentration.abs() < 1e-12);
        let stronger = sample(12.0).roll.unwrap();
        assert!((stronger.rate / roll.rate - 2.0).abs() < 1e-12);
        let base = cell.ascent.base;
        assert!((at(0.0).floor - base).abs() < 1e-10);
        assert!(top.floor < nose.floor && nose.floor < low.floor);
        assert!(stronger.saturation(base, 500.0, 1000.0) < roll.saturation(base, 500.0, 1000.0));
        assert!(roll.saturation(base, 350.0, 1000.0) < roll.saturation(base, 500.0, 1000.0));
        assert!(sample(0.0).roll.unwrap().rate.abs() < 1e-12);
    }
}
