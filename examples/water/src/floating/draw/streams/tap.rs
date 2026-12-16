//! Sample sections in release coordinates. The axial sample distance
//! resolves the inlet modes independently of the fixed simulation rate.
use super::{Impact, Snapshot, Vec3, Vertex, moving, point, strip};
use crate::floating::dock::{
    BASE, TAP, TAP_RADIUS, TAP_SPEED,
    barrel::Barrel,
    tap::{SIDES, Tap},
};

use thrum_water_model::GRAVITY;
type Section = [Vec3; SIDES];

struct Span {
    birth: f64,
    age: f64,
    centre: Vec3,
    points: Section,
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "metre offsets near the origin"
)]
fn render(p: [f64; 3]) -> Vec3 {
    Vec3::from_array(p.map(|u| u as f32))
}

impl Span {
    fn new(tap: &Tap, time: f64, birth: f64) -> Self {
        let age = (time - birth).max(0.);
        Self {
            birth,
            age,
            centre: render(tap.trajectory(birth, age)),
            points: tap.ring(birth, age).map(render),
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "local material labels and displacement"
    )]
    fn surface(&self, tap: &Tap, before: &Section, after: &Section, dt: f32) -> [Vertex; SIDES] {
        let age = self.age;
        let old = tap.ring(self.birth, (age - f64::from(dt)).max(0.));
        let turbulence = tap.spectrum(age);
        std::array::from_fn(|i| {
            let p = self.points[i];
            let across = self.points[(i + 1) % SIDES] - self.points[(i + SIDES - 1) % SIDES];
            let along = after[i] - before[i];
            let radial = p - self.centre;
            let n = across
                .cross(along)
                .try_normalize()
                .unwrap_or_else(|| radial.normalize_or_zero());
            let mut v = moving(
                point(p, n, 2. * radial.length(), 0., 1.),
                p - render(old[i]),
            );
            v.material = [
                std::f32::consts::TAU * i as f32 / SIDES as f32,
                (-self.birth * TAP_SPEED / TAP_RADIUS) as f32,
            ];
            v.turbulence = turbulence;
            v
        })
    }
}

#[expect(clippy::cast_possible_truncation, reason = "local nozzle radius")]
pub(super) fn fall(out: &mut Vec<Vertex>, barrel: &Barrel, s: Snapshot, dt: f32) -> Option<Impact> {
    let head = TAP[1] - BASE - s.depth;
    let speed = (TAP_SPEED * TAP_SPEED + 2. * GRAVITY * head).sqrt();
    let flight = 2. * head / (speed + TAP_SPEED);
    let touch = s.time - flight;
    let tap = &barrel.tap;
    let mut impact = None;
    // At most 48 intervals over the longest flight, plus two
    // endpoints per change of valve state at the fixed 60 Hz tick.
    let spacing = TAP_RADIUS / (3. * TAP_SPEED);
    for [start, end] in barrel.releases() {
        let last = start.max(touch);
        let first = end.min(s.time);
        if first <= last {
            continue;
        }
        let mut current = Span::new(tap, s.time, first);
        let mut prior = current.points;
        let mut previous = None;
        let mut label = (first / spacing).ceil() - 1.;
        loop {
            let at_end = current.birth <= last;
            let mut next = Span::new(tap, s.time, last.max(label * spacing));
            if at_end {
                next.points = current.points;
            }
            let ring = current.surface(tap, &prior, &next.points, dt);
            if let Some(old) = previous {
                strip(out, old, ring);
            }
            if at_end {
                if touch >= start {
                    impact = Some(Impact {
                        point: current.centre,
                        energy: (2. * super::G * TAP_RADIUS as f32).sqrt(),
                    });
                }
                break;
            }
            previous = Some(ring);
            prior = current.points;
            current = next;
            label -= 1.;
        }
    }
    impact
}
