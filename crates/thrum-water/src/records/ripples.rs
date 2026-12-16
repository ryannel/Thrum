//! A small log-spaced quadrature of the isotropic slope tail. Wave
//! vectors in radians per metre, material phase at the display time,
//! and shutter gain divided by wave number. No integrated phase state.
use std::f64::consts::{PI, TAU};

// The angular permutation 7i mod 24 spans both axes. Preserve the
// established phase origins across changes in quality and clock.
const MODES: [[f64; 3]; 24] = [
    [0.992_757_3, 0.120_136_8, 2.206_026],
    [-0.372_987_8, 0.927_836_3, 4.228_018],
    [-0.799_684_7, -0.600_420_2, 0.844_460],
    [0.786_935_0, -0.617_035_9, 4.621_723],
    [0.392_337_1, 0.919_821_5, 2.993_435],
    [-0.990_023_7, 0.140_901_2, 2.242_783],
    [0.120_136_8, -0.992_757_3, 2.369_766],
    [0.927_836_3, 0.372_987_8, 3.374_385],
    [-0.600_420_2, 0.799_684_7, 5.256_638],
    [-0.617_035_9, -0.786_935_0, 1.733_342],
    [0.919_821_5, -0.392_337_1, 5.370_867],
    [0.140_901_2, 0.990_023_7, 3.602_841],
    [-0.992_757_3, -0.120_136_8, 2.712_451],
    [0.372_987_8, -0.927_836_3, 2.699_696],
    [0.799_684_7, 0.600_420_2, 3.564_577],
    [-0.786_935_0, 0.617_035_9, 5.307_092],
    [-0.392_337_1, -0.919_821_5, 1.644_058],
    [0.990_023_7, -0.140_901_2, 5.141_845],
    [-0.120_136_8, 0.992_757_3, 3.234_081],
    [-0.927_836_3, -0.372_987_8, 2.203_953],
    [0.600_420_2, -0.799_684_7, 2.051_460],
    [0.617_035_9, 0.786_935_0, 2.776_602],
    [-0.919_821_5, 0.392_337_1, 4.379_380],
    [-0.140_901_2, -0.990_023_7, 0.576_608],
];

#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded phases, wave numbers and exposure factors"
)]
pub(crate) fn frame(length: f64, seconds: f64, interval: f64) -> [[f32; 4]; 24] {
    let low = PI * 256. / length;
    let high = TAU / 0.01;
    if !(0.0..high).contains(&low) || !low.is_normal() {
        return [[0.; 4]; 24];
    }
    let ratio = (high / low).powf(1. / 24.);
    let mut k = low * ratio.sqrt();
    MODES.map(|[x, z, start]| {
        let omega = (k * (9.80665 + 0.000_072_8 * k * k)).sqrt();
        let phase = (-omega).mul_add(seconds, start).rem_euclid(TAU);
        // Keep the unresolved power in the normal distribution. Above
        // temporal Nyquist the phase would visibly travel backwards.
        let cycles = omega * interval.abs() / PI;
        let s = (2. * cycles - 1.).clamp(0., 1.);
        let exposure = 0.5 * omega * interval;
        let gain = (1. - s * s * (3. - 2. * s)) * (-exposure * exposure / 24.).exp();
        let unit = x.hypot(z).recip();
        let record = [k * x * unit, k * z * unit, phase, gain / k];
        k *= ratio;
        record.map(|v| v as f32)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn short_waves_follow_the_presentation_clock_and_return_unresolved_energy() {
        let t = 86_400.;
        let first = frame(9., t, 0.);
        let second = frame(9., t + 1. / 120., 1. / 120.);
        let slow = frame(9., t, 1. / 24.);
        let mut moment = [0.; 3];
        let mut unresolved = 0;
        for ((a, b), c) in first.into_iter().zip(second).zip(slow) {
            let [x, z, p, gain] = a.map(f64::from);
            let k = x.hypot(z);
            let omega = (k * (9.80665 + 0.000_072_8 * k * k)).sqrt();
            assert!((gain * k - 1.).abs() < 1e-6);
            let travel = p - f64::from(b[2]) - omega / 120.;
            assert!(travel.cos() > 1. - 1e-11);
            assert!(b[3] > 0. && b[3] <= a[3] && (0.0..=b[3]).contains(&c[3]));
            if omega > 24. * PI {
                assert!(c[3].abs() < 1e-10);
                unresolved += 1;
            }
            moment[0] += (gain * x).powi(2);
            moment[1] += gain * gain * x * z;
            moment[2] += (gain * z).powi(2);
        }
        assert!(unresolved > 0 && unresolved < 24);
        for (sum, target) in moment.into_iter().zip([12., 0., 12.]) {
            assert!((sum - target).abs() < 2e-6);
        }
        assert_eq!(frame(9., t, 0.), first);
    }
}
