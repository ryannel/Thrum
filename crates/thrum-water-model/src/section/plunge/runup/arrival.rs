//! Phase at the inlet of a breaking section. Parallel transects are
//! adequate for weak refraction offshore of the common breaking slope.
use super::super::step::wavenumber;
use super::{Bed, BreakerRun, PANELS, TAU, index};

pub(super) fn delays(run: &BreakerRun, bed: &Bed, rows: usize, spacing: f64) -> Vec<f64> {
    let [a, b] = run.axis;
    let [x, z] = run.origin;
    let [kx, kz] = run.wave.wave_vector;
    let kt = a * kz - b * kx;
    let omega = run.wave.frequency();
    let n = index((run.entry / bed.spacing).ceil().clamp(1., PANELS as f64));
    let ds = run.entry / n as f64;
    // Keep the incoming tangential wavenumber. Integrate the normal
    // component only up to the entry, where the pressure solve takes
    // over. Subtract the central path so a plane beach is unchanged.
    let travel = |side: f64| {
        let mut phase = 0.;
        for i in 0..n {
            let s = (i as f64 + 0.5) * ds;
            let depth = run.level - bed.height([x + a * s - b * side, z + b * s + a * side])?;
            if depth <= 2. * run.wave.amplitude {
                return None;
            }
            let k = wavenumber(omega, depth);
            phase += (k * k - kt * kt).max(0.).sqrt();
        }
        Some(phase * ds / TAU)
    };
    // A survey can cover the dry continuation without containing the
    // offshore flanks. Keep planar incidence for an incomplete inlet.
    let measure = || {
        let reference = travel(0.)?;
        (0..rows)
            .map(|j| {
                let side = (j as f64 - 0.5 * (rows - 1) as f64) * spacing;
                Some(travel(side)? - reference)
            })
            .collect::<Option<Vec<_>>>()
    };
    measure().unwrap_or_else(|| vec![0.; rows])
}

impl BreakerRun {
    /// Relative arrival of wind waves across a surveyed beach. Each row
    /// gives alongshore wavenumber, angular frequency and phase relative to
    /// the incident crest at the inlet centre, then strength in radians.
    /// A single train, a missing incident wave or no beach gives zero.
    pub fn inlet_modes(&self, waves: &[super::Component], time: f64) -> [[f64; 4]; 4] {
        let mut modes = [[0.; 4]; 4];
        if self.runup.is_none() {
            return modes;
        }
        let Some(&carrier) = waves
            .iter()
            .rev()
            .find(|w| w.amplitude > 0. && self.matches(**w))
        else {
            return modes;
        };
        let [a, b] = self.axis;
        let [kx, kz] = carrier.wave_vector;
        let inlet = std::array::from_fn(|i| self.origin[i] + self.entry * self.axis[i]);
        let omega = carrier.frequency();
        let phase = carrier.anchored_phase(inlet, time);
        // Linearize the time of a maximum of the incoming displacement
        // about the carrier crest. Only shoreward motion within its octave
        // contributes. Keep the four largest corrections without sorting
        // the field or changing any of its powers.
        for &wave in waves {
            if wave.amplitude <= 0. || self.matches(wave) {
                continue;
            }
            let [x, z] = wave.wave_vector;
            let normal = a * x + b * z;
            if normal <= 0. {
                continue;
            }
            let frequency = wave.frequency();
            let ratio = frequency / omega;
            if !(0.5..=2.).contains(&ratio) {
                continue;
            }
            let strength = wave.amplitude / carrier.amplitude * ratio * (normal / x.hypot(z));
            let slot = modes.partition_point(|m| m[3] >= strength);
            if slot == modes.len() {
                continue;
            }
            modes[slot..].rotate_right(1);
            modes[slot] = [
                a * (z - kz) - b * (x - kx),
                frequency - omega,
                wave.anchored_phase(inlet, time) - phase,
                strength,
            ];
        }
        // Keep the relative excursion within one radian and preserve
        // forward motion even when the centre and a flank move oppositely.
        let sum = modes.iter().map(|m| m[3]).sum::<f64>();
        let rate = modes.iter().map(|m| m[3] * m[1].abs()).sum::<f64>();
        let scale = 1. / (2. * sum).max(4. * rate / omega).max(1.);
        for mode in &mut modes {
            mode[3] *= scale;
        }
        modes
    }
}
