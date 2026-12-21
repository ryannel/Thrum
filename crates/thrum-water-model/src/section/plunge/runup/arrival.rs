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
