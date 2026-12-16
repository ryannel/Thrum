//! Visibility of the sky across a section, in the local tangent frame.
//! The angular extent of a straight segment is bounded by its endpoints.
//! The sample is on the free boundary so the two sides start on opposite
//! horizons, even after the surface folds back on itself.

use glam::DVec2;
use std::f64::consts::PI;

/// Angular height of the highest obstruction on each side. Keeping the
/// two arcs separate also covers an overhang beyond the local zenith.
fn horizons(points: &[DVec2], i: usize, n: DVec2) -> [f64; 2] {
    let centre = points[i];
    let left = n.perp();
    let angle = |side: &[DVec2], tangent: DVec2| {
        let mut cosine = 1.0_f64;
        for &p in side {
            let r = p - centre;
            if r.dot(n) > 0.0 {
                cosine = cosine.min(r.dot(tangent) / r.length());
            }
        }
        cosine.max(-1.0).acos()
    };
    [angle(&points[..i], left), angle(&points[i + 1..], -left)]
}

/// Compact normal separation and both angles into an exactly representable
/// integer. Store zero for a level unobstructed patch with no second face.
#[expect(
    clippy::cast_possible_truncation,
    reason = "three UNORM8 lanes fit in an f32 significand"
)]
pub(super) fn pack(points: &[DVec2], i: usize, n: DVec2, distance: f32) -> f32 {
    let [a, b] = horizons(points, i, n);
    let byte = |v: f64| (255.0 * v).round();
    let d = f64::from(distance);
    (byte(d / (d + 2.0)) + 256.0 * byte(a / PI) + 65536.0 * byte(b / PI)) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::dvec2;

    #[test]
    fn the_rolling_lip_shades_the_trough_until_it_opens() {
        let flat = [dvec2(-1., 0.), DVec2::ZERO, dvec2(1., 0.)];
        assert_eq!(pack(&flat, 1, DVec2::Y, 0.).to_bits(), 0);
        let mut profile = [
            dvec2(1., 1.),
            dvec2(-1., 1.),
            dvec2(-1., 0.),
            DVec2::ZERO,
            dvec2(1., 0.),
            dvec2(2., 2.),
        ];
        for (x, expected) in [(-1., 0.25), (0., 0.5), (1., 0.75)] {
            profile[0].x = x;
            let [a, b] = horizons(&profile, 3, DVec2::Y);
            assert!((a - PI * expected).abs() < 1e-12 && (b - 0.25 * PI).abs() < 1e-12);
            let scaled = f64::from(pack(&profile, 3, DVec2::Y, 2.0));
            assert!((scaled % 256. - 128.).abs() < 1e-8);
            assert!(((scaled / 256.).floor() % 256. - 255. * expected).abs() <= 0.5);
            assert!(((scaled / 65536.).floor() - 64.).abs() < 1e-8);
        }
    }
}
