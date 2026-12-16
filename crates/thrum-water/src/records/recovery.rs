//! How much of each band survives cubic reconstruction at a point.
//! Integrate over wave phase and sub-texel position once per spectrum.
use glam::DVec3;
use std::sync::LazyLock;
use thrum_sea_model::Spectrum;

// Integral from 0 to 1 of |sum_j w_j(t) exp(i j theta)|². The four
// autocorrelations are samples of the degree-seven cardinal spline.
fn power(angle: f64) -> f64 {
    let c = angle.cos();
    (2176.0 + c * (2376.0 + c * (480.0 + 8.0 * c))) / 5040.0
}

const SIDE: u32 = 256;
static POWER: LazyLock<[f64; 129]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let n = u32::try_from(i).expect("half an FFT");
        power(std::f64::consts::TAU * f64::from(n) / f64::from(SIDE))
    })
});

#[derive(Clone, Copy, Default)]
pub(crate) struct Recovery {
    field: DVec3,
    cubic: DVec3,
}

pub(crate) type Bands = [Recovery; 3];

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "absolute index of a harmonic on a validated 256-square lattice"
)]
pub(crate) fn moments(spectrum: &Spectrum) -> Bands {
    spectrum.cascades.each_ref().map(|band| {
        let mut result = Recovery::default();
        let stride = band.length() / std::f64::consts::TAU;
        for wave in band.components() {
            if wave.amplitude == 0.0 {
                continue;
            }
            let [x, z] = wave.wave_vector;
            let [a, b] = [x, z].map(|k| POWER[((k.abs() * stride).round() as usize).min(128)]);
            let covariance = 0.5 * wave.amplitude.powi(2) * DVec3::new(x * x, x * z, z * z);
            result.field += covariance;
            result.cubic += covariance * (a * b);
        }
        result
    })
}

// Symmetric A with A C A = F. C and F are the smoothed and incident
// slope covariance. Use the two-by-two matrix square root identity. If
// all waves travel along one line, scale the only occupied direction.
#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded dimensionless coefficients shared with the f32 shader"
)]
fn restore(field: DVec3, cubic: DVec3) -> [f32; 4] {
    let det = |m: DVec3| m.x * m.z - m.y * m.y;
    let trace = |m: DVec3| m.x + m.z;
    let c = trace(cubic);
    let f = trace(field);
    if c <= 0.0 {
        return [1., 0., 1., 0.];
    }
    let dc = det(cubic);
    let df = det(field);
    if dc <= 1e-10 * c * c || df <= 1e-10 * f * f {
        let gain = (f / c).sqrt() as f32;
        return [gain, 0., gain, f as f32];
    }
    let cofactor = DVec3::new(cubic.z, -cubic.y, cubic.x);
    let product = field.dot(cubic) + field.y * cubic.y;
    let numerator = field + cofactor * (df / dc).sqrt();
    let result = numerator / (product + 2.0 * (df * dc).sqrt()).sqrt();
    result.as_vec3().extend(f as f32).to_array()
}

pub(crate) fn blend(a: Bands, b: Bands, t: f64) -> [[f32; 4]; 3] {
    std::array::from_fn(|i| {
        restore(
            a[i].field.lerp(b[i].field, t),
            a[i].cubic.lerp(b[i].cubic, t),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{DMat2, DVec2};

    #[test]
    fn cubic_power_matches_subtexel_wave_sampling() {
        for bin in [0_u32, 3, 18, 53, 92, 122, 128] {
            let angle = f64::from(bin) * std::f64::consts::TAU / 256.;
            let mut observed = 0.;
            for i in 0..1024 {
                let t = (f64::from(i) + 0.5) / 1024.;
                let weights = [
                    (1. - t).powi(3),
                    4. - 6. * t * t + 3. * t.powi(3),
                    1. + 3. * t + 3. * t * t - 3. * t.powi(3),
                    t.powi(3),
                ];
                let mut signal = DVec2::ZERO;
                for (j, w) in (0..4).zip(weights) {
                    signal += DVec2::from_angle(f64::from(j) * angle) * w / 6.;
                }
                observed += signal.length_squared() / 1024.;
            }
            assert!((observed - power(angle)).abs() < 1e-11, "{bin} {observed}");
        }
    }

    #[test]
    fn coherent_reconstruction_preserves_the_full_tensor_during_renewal() {
        let a = Recovery {
            field: DVec3::new(0.10, -0.05, 0.07),
            cubic: DVec3::new(0.04, -0.03, 0.03),
        };
        let line = DVec3::new(0.08, 0.04, 0.02);
        let b = Recovery {
            field: line,
            cubic: 0.18 * line,
        };
        let matrix = |m: DVec3| DMat2::from_cols(DVec2::new(m.x, m.y), DVec2::new(m.y, m.z));
        for phase in 0..=32 {
            let t = f64::from(phase) / 32.;
            let [x, y, z, _] = blend([a; 3], [b; 3], t)[0].map(f64::from);
            let restored = matrix(DVec3::new(x, y, z));
            let full = matrix(a.field.lerp(b.field, t));
            let smooth = matrix(a.cubic.lerp(b.cubic, t));
            assert!(restored.determinant() > 0.);
            let measured = restored * smooth * restored.transpose();
            assert!(full.abs_diff_eq(measured, 1e-7), "{t} {measured} {full}");
        }
        let empty = restore(DVec3::ZERO, DVec3::ZERO);
        assert_eq!(
            empty.map(f32::to_bits),
            [1_f32.to_bits(), 0, 1_f32.to_bits(), 0]
        );
    }
}
