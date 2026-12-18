//! Equilibrium for a local parcel and its surrounding patch. Moist enthalpy per cp is h = dry +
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
pub(super) fn estimate(parcel: Mix) -> (f64, f64) {
    let h = parcel.dry + K * parcel.total;
    let x = ((h - FIRST) * PER_DEGREE).clamp(0., LAST as f64);
    let i = (x as usize).min(LAST - 1);
    let knots = &*SATURATION;
    let dq = knots[i + 1] - knots[i];
    let q = knots[i] + (x - i as f64) * dq;
    // dT/dh = 1 - K dq/dh. This is also the reciprocal slope of
    // L + q_sat(dry + K L) as a function of liquid mixing ratio L.
    (parcel.total - q, 1. - K * PER_DEGREE * dq)
}

fn liquid(parcel: Mix) -> f64 {
    estimate(parcel).0.max(0.)
}

/// The sign of q_total - q_sat(h) distinguishes the two phases.
/// Around saturation use the direct test. The guard interval exceeds
/// the largest interpolation error over the legal temperature range.
pub(super) fn cloudy(parcel: Mix) -> bool {
    let residual = estimate(parcel).0;
    if residual.abs() < 1e-8 {
        parcel.total > moisture::saturated_ratio(parcel.dry)
    } else {
        residual > 0.
    }
}

/// For a single reservoir recover the balance at full precision. The
/// adjacent knots give a good slope for both corrections. Re-evaluate
/// the residual against the storm's pressure law each time.
pub(super) fn balance(parcel: Mix) -> f64 {
    let excess = parcel.total - moisture::saturated_ratio(parcel.dry);
    if excess <= 0. {
        return 0.;
    }
    let bound = excess.min((45. - parcel.dry).max(0.) / K);
    let (guess, inverse) = estimate(parcel);
    let mut liquid = guess.clamp(0., bound);
    for _ in 0..2 {
        let residual = parcel.total - liquid - moisture::saturated_ratio(parcel.dry + K * liquid);
        liquid = (liquid + inverse * residual).clamp(0., bound);
    }
    liquid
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
