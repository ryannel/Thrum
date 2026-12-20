//! One launch section for air, water displacement and drawing.
pub(super) mod load;
pub(super) mod shell;
pub(super) mod wetted;
pub(super) const KEEL: f32 = 0.46;

use super::{Body, Hull};
use glam::DVec3;
use thrum_cloud_model::AirMotion;

// Longitudinal stations from the transom to the stem at deck level.
pub(super) const OFFSETS: [(f32, f32); 14] = [
    (-2.43, 0.68),
    (-2.39, 0.74),
    (-2.22, 0.78),
    (-1.75, 0.84),
    (-1.20, 0.88),
    (-0.45, 0.91),
    (0.16, 0.90),
    (0.68, 0.87),
    (1.14, 0.81),
    (1.54, 0.72),
    (1.94, 0.58),
    (2.32, 0.40),
    (2.62, 0.21),
    (2.90, 0.0),
];

pub(super) const DECK: f32 = 1.28;

pub(super) fn sheer(x: f32) -> f32 {
    0.018 * (x + 0.75).powi(2)
}

pub(super) const STRIPE_RAKE: f32 = 0.315;

pub(super) fn rake_at(x: f32, rake: f32) -> f32 {
    x - rake * (x / 2.9).max(0.).powi(3)
}

pub(super) struct Front {
    local: DVec3,
    radius: f64,
}

impl Front {
    // Collapse the windward silhouette to one disk for a powered
    // launch. Its area and first moments are independent of frame rate,
    // rendering detail and the presence of a camera on either boat.
    pub(super) fn underway() -> Self {
        let mut moment = DVec3::ZERO;
        let mut add = |half: f32, low: f64, high: f32, x: f32| {
            let high = f64::from(high);
            let area = f64::from(2. * half) * (high - low).max(0.);
            moment += DVec3::new(f64::from(x), f64::midpoint(low, high), 1.) * area;
        };
        let draft = Hull::Craft.dimensions().2;
        for &[(aft, wide), (fore, narrow)] in OFFSETS.array_windows::<2>() {
            if wide <= narrow {
                continue;
            }
            let x = f32::midpoint(fore, aft);
            let deck = DECK + sheer(x);
            // Mean rake between stripe and sheer. Integrate both sides
            // once, counting only the part exposed above the waterline.
            let half = wide - narrow;
            add(half, draft, deck, rake_at(x, STRIPE_RAKE * 0.5));
            // Where the cabin overlaps the bow in projection, only
            // its part above the raised bow meets incident air.
            for (top, width, base, advance) in [
                (0.38, 0.69, 0., 1.10),
                (0.93, 0.635, 0.38, 0.925),
                (1.105, 0.71, 0.93, 0.88),
            ] {
                let span = (wide.min(width) - narrow).max(0.);
                add(span, f64::from(deck.max(DECK + base)), DECK + top, advance);
            }
        }
        let area = moment.z;
        Self {
            local: moment.with_z(0.) / area,
            radius: (area / std::f64::consts::PI).sqrt(),
        }
    }

    pub(super) fn sweep(&self, last: &Body, now: &Body) -> AirMotion {
        let at = |b: &Body| (b.position + b.rotation * self.local).to_array();
        AirMotion {
            id: u64::from(now.id),
            from: at(last),
            to: at(now),
            radius: self.radius,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn air_meets_the_projected_bow_before_midships() {
        let front = Front::underway();
        // Fine vertical strips through the waterplane, sheer and cabin
        // give 3.14145 m² centred 1.60 m ahead and 1.30 m above the datum.
        assert!((std::f64::consts::PI * front.radius.powi(2) - 3.141_45).abs() < 0.02);
        let expected = DVec3::new(1.60, 1.30, 0.);
        assert!(front.local.distance(expected) < 0.02);
        let mut a = Body::new(4, Hull::Craft, [-2., 4.], 0., 0.);
        let mut b = a;
        b.rotation = glam::DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2);
        b.position += DVec3::new(0.1, 0., -0.1);
        let turning = front.sweep(&a, &b);
        assert!(DVec3::from_array(turning.from).distance(a.position + expected) < 0.02);
        let across = b.position + DVec3::new(0., 1.30, -1.60);
        assert!(DVec3::from_array(turning.to).distance(across) < 0.02);
        a.position.x += 1.;
        let next = front.sweep(&b, &a);
        assert_eq!(next.from, turning.to);
        assert_eq!(turning.id, next.id);
    }
}
