//! Fast equilibrium for a patch. Moist enthalpy per cp is h = dry +
//! K q_total. In saturated air it is also T + K q_sat(T), a strictly
//! increasing function of T. Invert that curve once, at fixed pressure.

use super::{K, MistSample, Mix, moisture};
use std::sync::LazyLock;

const FIRST: f64 = -48.;
const PER_DEGREE: f64 = 32.;
const LAST: usize = 272 * 32;

// Walk the same mixed-phase saturation curve as the parcel solver.
// Populate regularly spaced enthalpy knots by linear interpolation.
// Legal soundings and water temperatures fit inside [-48,224] in h.
static SATURATION: LazyLock<Box<[f64]>> = LazyLock::new(|| {
    let knot = |i: i32| {
        let t = FIRST + f64::from(i) / (2. * PER_DEGREE);
        let q = moisture::saturated_ratio(t);
        (t + K * q, q)
    };
    let mut i = -16;
    let mut lo = knot(i);
    i += 1;
    let mut hi = knot(i);
    (0..=LAST)
        .map(|j| {
            let h = FIRST + j as f64 / PER_DEGREE;
            while hi.0 < h {
                lo = hi;
                i += 1;
                hi = knot(i);
            }
            lo.1 + (hi.1 - lo.1) * ((h - lo.0) / (hi.0 - lo.0))
        })
        .collect()
});

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "nonnegative bounded saturation index"
)]
fn liquid(parcel: Mix) -> f64 {
    let h = parcel.dry + K * parcel.total;
    let x = ((h - FIRST) * PER_DEGREE).clamp(0., LAST as f64);
    let i = (x as usize).min(LAST - 1);
    let q = SATURATION[i] + (x - i as f64) * (SATURATION[i + 1] - SATURATION[i]);
    (parcel.total - q).max(0.)
}

pub(super) fn resolve(parcel: Mix, outside: Mix) -> MistSample {
    let mut sample = parcel.condensed(liquid(parcel));
    sample.fit(
        parcel,
        outside,
        |p| liquid(p) > 0.,
        |p| p.condensed(liquid(p)).liquid_water,
    );
    sample
}
