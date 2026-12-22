//! Air-relative sweeps leave a short line of compact vortex rings. The
//! sample spacing follows the blocked cross-section, independent of ticks.
//! Advection, aging and retirement all belong to the weather state.

use super::State;
use crate::{Error, smooth};

#[cfg(test)]
mod tests;
mod trace;

/// One solid's motion during the last committed weather step.
/// Approximate a complex body by non-overlapping sections with distinct ids.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirMotion {
    /// Stable identity of this section over consecutive steps.
    pub id: u64,
    /// Previous centre, in world XYZ metres.
    pub from: [f64; 3],
    /// Current centre, in world XYZ metres.
    pub to: [f64; 3],
    /// Radius of the equivalent blocked disk in metres.
    pub radius: f64,
}

/// A compact sample of an object's wake. Its centre travels with the air.
/// Components are in world axes, with coordinates relative to the air's
/// horizontal travel. The velocity impulse has already been integrated.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirWake {
    /// Centre in air coordinates, metres.
    pub centre: [f64; 3],
    /// Radius of the solid at release, in metres.
    pub radius: f64,
    /// Current core width in metres.
    pub width: f64,
    /// Axial displacement at the core, metres.
    pub drag: [f64; 3],
    /// Horizontal direction across the trail.
    pub across: [f64; 2],
    /// Circulation displacement near the ground, metres.
    pub overturn: f64,
    /// Integrated replacement rate from core expansion alone. Near
    /// the surface the roll also exchanges air across its width.
    /// Sum over overlapping wake sections before taking the exponential.
    pub renewal: f64,
}

impl AirWake {
    /// Absolute upper bound on the number of active samples, shared by
    /// the weather state and the renderer.
    pub const LIMIT: usize = 96;
    /// Each sample and its derivative vanish at this many core widths.
    pub const SUPPORT: f64 = 3.;

    /// Displacement at a point in the air frame. Use a reflected impulse
    /// at a locally horizontal boundary, so that no air enters the water
    /// or land. A deeply submerged motion cannot disturb the air.
    #[must_use]
    pub fn displacement(&self, point: [f64; 3], surface: f64) -> [f64; 3] {
        self.disturb(point, surface).0
    }

    pub(crate) fn disturb(&self, point: [f64; 3], surface: f64) -> ([f64; 3], f64) {
        let h = (self.centre[1] - surface) / self.width;
        let y = (point[1] - surface) / self.width;
        let above = (self.centre[1] - surface) / self.radius;
        if above <= -1. || y < 0. {
            return ([0.; 3], 0.);
        }
        let x = (point[0] - self.centre[0]) / self.width;
        let z = (point[2] - self.centre[2]) / self.width;
        let down = self.overturn * (1. - smooth((h - 1.) * 0.5));
        let (direct, core) = self.kernel(x, y - h, z, down);
        if above >= 0. && h + y >= Self::SUPPORT {
            return (direct, core);
        }
        let (mirror, image) = self.kernel(x, -y - h, z, down);
        let contact = smooth(1. + above);
        (
            [
                contact * (direct[0] + mirror[0]),
                contact * (direct[1] - mirror[1]),
                contact * (direct[2] + mirror[2]),
            ],
            contact * (core + image),
        )
    }

    fn kernel(&self, x: f64, y: f64, z: f64, down: f64) -> ([f64; 3], f64) {
        let d = [x, y, z];
        let r2 = dot(d, d);
        let radius2 = Self::SUPPORT * Self::SUPPORT;
        if r2 >= radius2 {
            return ([0.; 3], 0.);
        }
        let shape = 1. - r2 / radius2;
        let f = shape.powi(4);
        let df = (-4. / radius2) * shape.powi(3);
        // Curl of 0.5 (drag × d) f. The return flow outside the core
        // pushes air aside at the leading end and draws it in behind.
        let along = dot(self.drag, d);
        let mut v: [f64; 3] =
            std::array::from_fn(|i| self.drag[i] * f + df * (r2 * self.drag[i] - along * d[i]));
        // A trailing pair next to a surface. The stream function t*f
        // turns dry air down between two rising shoulders.
        let t = self.across[0] * x + self.across[1] * z;
        let side = down * 2. * df * t * y;
        v[0] += self.across[0] * side;
        v[2] += self.across[1] * side;
        v[1] -= down * (f + 2. * df * t * t);
        // A roll draws air through the wake even at constant width.
        // Count one exchange per width of downward travel. The shear
        // reaches farther out than the core, so use the cubic -2 df.
        // Its line integral is the same as f's (256/105).
        let turns = down / self.width;
        (v, self.renewal * f - 2. * df * turns)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Air {
    elapsed: f64,
    pub(super) history: [f64; 2],
    // Keep each release with the kernel prepared at its committed age.
    // Probing successive points on one trajectory only reads the kernels.
    samples: Vec<(Sample, AirWake)>,
    displaced: u64,
}

#[derive(Clone, Debug, PartialEq)]
struct Sample {
    id: u64,
    tick: u64,
    radius: f64,
    end: [f64; 3],
    centre: [f64; 3],
    direction: [f64; 3],
    length: f64,
    speed: f64,
    age: f64,
    lifetime: f64,
}

fn dot(x: [f64; 3], y: [f64; 3]) -> f64 {
    x[0] * y[0] + x[1] * y[1] + x[2] * y[2]
}

fn difference(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

const SPACING: f64 = 0.85;

impl Sample {
    fn wake(&self) -> AirWake {
        let r = self.radius;
        let age = self.age;
        let speed = self.speed;
        // Core spreading under an effective eddy diffusivity (m²/s).
        // The turbulent term scales with length and speed. For a fast
        // sweep the core grows to one radius in about four radii of travel.
        let diffusion = 0.008 + 0.032 * r * speed;
        let initial = 0.70 * r;
        let width = (initial.powi(2) + 4. * diffusion * age).sqrt();
        let develops = -(-0.6 * age * speed / r).exp_m1();
        // 256/105 is the integral of (1 - (x/3)^2)^4 from -3 to 3.
        // Weight by arc length. Volume dilution costs two powers of
        // width after integrating the line of impulses.
        let weight =
            (105. / 256.) * self.length * (r / width).powi(2) * smooth(1. - age / self.lifetime);
        let [dx, _, dz] = self.direction;
        let horizontal = dx.hypot(dz);
        let cross = horizontal.max(1.0e-9);
        AirWake {
            centre: std::array::from_fn(|i| {
                self.centre[i] + self.direction[i] * 0.48 * r * develops
            }),
            width,
            radius: r,
            drag: self
                .direction
                .map(|v| v * weight * (0.56 + 0.90 * develops)),
            across: [-dz / cross, dx / cross],
            overturn: 1.25 * horizontal * weight * develops,
            // Expansion from w0 to w entrains the fraction 1-(w0/w)².
            // In log space these contributions add along a continuous
            // line. Divide by the present width to normalize its kernel.
            renewal: (4. * diffusion * age / initial.powi(2)).ln_1p() * weight * width / r.powi(2),
        }
    }

    fn joins(&self, tick: u64, motion: AirMotion, start: [f64; 3], direction: [f64; 3]) -> bool {
        let gap = difference(self.end, start);
        self.tick.checked_add(1) == Some(tick)
            && self.id == motion.id
            && self.radius.to_bits() == motion.radius.to_bits()
            && self.age < 0.3
            && dot(gap, gap) < (0.001 * self.radius).powi(2)
            && dot(self.direction, direction) > 0.98
            && self.length < self.spacing()
    }

    fn spacing(&self) -> f64 {
        SPACING * self.radius
    }
}

impl Air {
    pub(super) fn advance(&mut self, elapsed: f64, wind: [f64; 2]) -> Result<(), Error> {
        let age = self.history[0] + elapsed;
        let run = self.history[1] + (wind[0] * elapsed).hypot(wind[1] * elapsed);
        if !age.is_finite() || !run.is_finite() {
            return Err(Error::Invalid);
        }
        self.history = [age, run];
        self.elapsed = elapsed;
        self.samples.retain_mut(|(sample, wake)| {
            sample.age += elapsed;
            if sample.age >= sample.lifetime {
                return false;
            }
            *wake = sample.wake();
            true
        });
        Ok(())
    }

    fn append(&mut self, sample: Sample) -> usize {
        if self.samples.is_empty() {
            self.samples.reserve_exact(AirWake::LIMIT);
        }
        if self.samples.len() == AirWake::LIMIT {
            // Evict the most spent sample. Break ties in insertion order.
            let (index, _) = self
                .samples
                .iter()
                .enumerate()
                .min_by(|(_, (a, _)), (_, (b, _))| {
                    (a.lifetime - a.age).total_cmp(&(b.lifetime - b.age))
                })
                .expect("full wake");
            self.samples.remove(index);
            self.displaced = self.displaced.saturating_add(1);
        }
        let wake = sample.wake();
        self.samples.push((sample, wake));
        self.samples.len() - 1
    }
}

impl State {
    pub(crate) fn mixing_history(&self) -> [f64; 2] {
        self.air.history
    }

    /// Displace the air with a solid after stepping weather, before publishing
    /// that tick. Supply one sweep per moving or wind-exposed section. Stop
    /// submitting a departing body and its remaining wake drifts and decays.
    /// Omit discontinuous jumps. During accelerated weather this uses the
    /// same transport interval as the surrounding air.
    ///
    /// # Errors
    /// Rejects tick zero, duplicate active sections, non-finite motion, radius
    /// outside 0.05..=64 m, relative speed above 500 m/s, or more than one
    /// wake's worth of travel in one tick. Rejection leaves the state intact.
    pub fn stir_air(&mut self, motion: AirMotion) -> Result<(), Error> {
        let tick = self.tick;
        let dt = self.air.elapsed;
        if tick == 0 {
            return Err(Error::Tick);
        }
        let r = motion.radius;
        let mut start = motion.from;
        let mut end = motion.to;
        for (i, j) in [(0, 0), (2, 1)] {
            start[i] -= self.previous[j];
            end[i] -= self.travel[j];
        }
        let delta = difference(end, start);
        let distance = dot(delta, delta).sqrt();
        let speed = distance / dt;
        if !(0.05..=64.).contains(&r)
            || !(0.0..=500.).contains(&speed)
            || distance > SPACING * r * AirWake::LIMIT as f64
        {
            return Err(Error::Invalid);
        }
        if distance < 1e-10 * r {
            return Ok(());
        }
        if self
            .air
            .samples
            .iter()
            .any(|(a, _)| a.id == motion.id && a.tick == tick)
        {
            return Err(Error::Overlap);
        }
        let direction = delta.map(|v| v / distance);
        let mut open = self
            .air
            .samples
            .iter()
            .rposition(|(a, _)| a.joins(tick, motion, start, direction));
        let lifetime = (6. * r.sqrt()).min(12.);
        let mut along = 0.;
        while along < distance {
            let index = open.take().unwrap_or_else(|| {
                self.air.append(Sample {
                    id: motion.id,
                    tick,
                    radius: r,
                    centre: start,
                    end: start,
                    length: 0.,
                    speed,
                    age: 0.,
                    direction,
                    lifetime,
                })
            });
            let (sample, wake) = &mut self.air.samples[index];
            let finish = (along + (sample.spacing() - sample.length)).min(distance);
            let length = finish - along;
            let share = length / (sample.length + length);
            let middle = f64::midpoint(along, finish);
            let age = dt * (1. - middle / distance);
            for axis in 0..3 {
                let position = start[axis] + direction[axis] * middle;
                sample.centre[axis] += share * (position - sample.centre[axis]);
                sample.direction[axis] += share * (direction[axis] - sample.direction[axis]);
                sample.end[axis] = start[axis] + direction[axis] * finish;
            }
            sample.length += length;
            sample.speed += share * (speed - sample.speed);
            sample.age += share * (age - sample.age);
            sample.tick = tick;
            *wake = sample.wake();
            along = finish;
        }
        self.air
            .samples
            .retain(|(sample, _)| sample.age < sample.lifetime);
        Ok(())
    }

    /// Compact air-relative samples for the committed weather, in insertion order.
    pub fn air_wakes(&self) -> impl ExactSizeIterator<Item = AirWake> + '_ {
        self.air.samples.iter().map(|(_, wake)| *wake)
    }

    /// Number of live samples retired early under capacity pressure.
    #[must_use]
    pub fn displaced_air_wakes(&self) -> u64 {
        self.air.displaced
    }
}
