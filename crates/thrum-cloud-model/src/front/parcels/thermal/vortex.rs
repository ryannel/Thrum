//! Circulation within one rising thermal. Distances are in head radii.
//! See CLOUDS design, “Circulation within a rising head”, for the
//! streamline, its clock and the error bound on the series.
use std::f64::consts::TAU;

pub(super) const LOBES: u32 = 3;
pub(super) const CENTRE: f64 = 0.793_700_525_984_099_8; // (1/2)^(1/3)
const SIZE: f64 = 0.550_321_208_149_104_5; // (1/6)^(1/3)

// One orbit, tangent to the top and bottom with the strain included.
// R is the radius at maximum height. OMEGA and Q are the frequency
// and elliptic nome in units of 3/2 times the rise in radii.
const R: f64 = 0.669_574_582_958_659_9;
const OMEGA: f64 = 1.358_104_419_052_183_6;
const Q: f64 = 0.059_173_861_659_441_83;
const Q4: f64 = Q * Q * Q * Q;

pub(super) struct Lobe {
    pub offset: [f64; 3],
    pub width: f64,
    pub half: f64,
}

/// Jacobi dn as a ratio of theta functions. The first omitted term
/// is proportional to Q^9. Derive the vertical motion from d log(r).
fn orbit(angle: f64) -> (f64, f64) {
    let (sin, cos) = angle.sin_cos();
    let even = 1. + 2. * Q4 * (2. * cos * cos - 1.);
    let odd = 2. * Q * cos;
    let de = -8. * Q4 * sin * cos;
    let d_odd = -2. * Q * sin;
    let top = even + odd;
    let bottom = even - odd;
    let radial = R * top / bottom;
    let height = OMEGA * ((de + d_odd) / top - (de - d_odd) / bottom);
    (radial, height)
}

pub(super) fn returns(heading: f64, rise: f64) -> impl Iterator<Item = Lobe> {
    let phase = 1.5 * OMEGA * rise;
    (0..LOBES).map(move |j| {
        let azimuth = heading + TAU * f64::from(j) / f64::from(LOBES);
        let (x, z) = azimuth.sin_cos();
        let (radial, height) = orbit(phase + azimuth);
        // Keep normal strain in each direction. Both horizontal
        // dimensions grow in proportion to r. Volume stays constant.
        let stretch = radial / R;
        Lobe {
            offset: [radial * x, height, radial * z],
            width: SIZE * stretch,
            half: SIZE / (stretch * stretch),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{CENTRE, LOBES, OMEGA, SIZE, TAU, orbit, returns};

    #[test]
    fn orbit_follows_the_interior_velocity_of_a_spherical_vortex() {
        let step = 1e-5;
        for i in 0..1024 {
            let at = TAU * f64::from(i) / 1024.;
            let (r, h) = orbit(at);
            let (a, b) = orbit(at - OMEGA * step);
            let (c, d) = orbit(at + OMEGA * step);
            assert!(((c - a) / (2. * step) - r * h).abs() < 1e-8);
            assert!(((d - b) / (2. * step) - (1. - 2. * r * r - h * h)).abs() < 1e-8);
        }
    }

    #[test]
    fn a_turn_redistributes_one_volume_and_reaches_the_roof() {
        let mut highest: f64 = 0.;
        let mut lowest: f64 = 0.;
        for i in 0..2048 {
            let mut sum = CENTRE.powi(3);
            let mut count = 0;
            for lobe in returns(0.7, TAU * f64::from(i) / (1.5 * OMEGA * 2048.)) {
                let [x, h, z] = lobe.offset;
                highest = highest.max(h + lobe.half);
                lowest = lowest.min(h - lobe.half);
                assert!(x.hypot(z) + lobe.width < 1.55);
                let volume = lobe.width * lobe.width * lobe.half;
                assert!((volume - SIZE.powi(3)).abs() < 1e-12);
                sum += volume;
                count += 1;
            }
            assert_eq!(count, LOBES);
            assert!((sum - 1.).abs() < 1e-12);
        }
        assert!((1. - highest).abs() < 1e-6);
        assert!((1. + lowest).abs() < 1e-6);
    }
}
