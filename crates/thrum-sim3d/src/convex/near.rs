//! How near two shapes are when one of them is a hull, and where a ray meets one.

use thrum_core::profile::Number;

use super::{ConvexHull, Solid};
use crate::{Shape, Vector3, n, pair::Pair, ray::RayHit, sweep::SweepGap};

/// The most steps towards the closest points. A pair of hulls takes about five.
const STEPS: u32 = 24;
/// Closer than this share of the pair's size, two cores are taken to touch.
const TOUCHING: Number = Number::literal(1.0 / 262_144.0);

/// A corner lower over a face than this share of its distance lies in the face's plane.
const FLAT: Number = Number::literal(1.0 / 65_536.0);

/// A corner of the difference of two shapes, with the corners of the two that make it.
#[derive(Clone, Copy, Default)]
struct Corner {
    apart: Vector3,
    on: [Vector3; 2],
    of: [usize; 2],
}

/// The part of the difference that is closest to the origin so far, with the share of each corner.
#[derive(Clone, Copy, Default)]
struct Nearest {
    corners: [Corner; 4],
    shares: [Number; 4],
    count: usize,
}

impl Nearest {
    fn keep<const N: usize>(&mut self, corners: [(usize, Number); N]) {
        let own = self.corners;
        for (slot, (corner, share)) in corners.into_iter().enumerate() {
            self.corners[slot] = own[corner];
            self.shares[slot] = share;
        }
        self.count = N;
    }

    fn sum(&self, of: impl Fn(&Corner) -> Vector3) -> Vector3 {
        let shares = self.corners.iter().zip(self.shares).take(self.count);
        shares.fold(Vector3::ZERO, |sum, (corner, share)| {
            sum + of(corner) * share
        })
    }

    /// Reduce it to what is closest to the origin. False when it holds the origin.
    fn settle(&mut self) -> bool {
        match self.count {
            1 => self.keep([(0, Number::ONE)]),
            2 => self.line([0, 1]),
            3 => self.triangle([0, 1, 2]),
            _ => return self.tetrahedron(),
        }
        true
    }

    fn line(&mut self, [a, b]: [usize; 2]) {
        let (from, to) = (self.corners[a].apart, self.corners[b].apart);
        let along = to - from;
        let share = -from.dot(along);
        let whole = along.dot(along);
        if share <= Number::ZERO || whole <= Number::ZERO {
            self.keep([(a, Number::ONE)]);
        } else if share >= whole {
            self.keep([(b, Number::ONE)]);
        } else {
            let share = share / whole;
            self.keep([(a, Number::ONE - share), (b, share)]);
        }
    }

    fn triangle(&mut self, [a, b, c]: [usize; 3]) {
        let [pa, pb, pc] = [a, b, c].map(|corner| self.corners[corner].apart);
        let (ab, ac) = (pb - pa, pc - pa);
        let normal = ab.cross(ac);
        let square = normal.dot(normal);
        // The share of each corner is the part of the area that lies across from it.
        let part = |from: Vector3, to: Vector3| from.cross(to).dot(normal);
        let (u, v, w) = (part(pb, pc), part(pc, pa), part(pa, pb));
        if square > Number::ZERO && u > Number::ZERO && v > Number::ZERO && w > Number::ZERO {
            let whole = u + v + w;
            self.keep([(a, u / whole), (b, v / whole), (c, w / whole)]);
            return;
        }
        let own = self.corners;
        let mut best: Option<(Number, Self)> = None;
        for (edge, outside) in [([b, c], u), ([c, a], v), ([a, b], w)] {
            if outside > Number::ZERO && square > Number::ZERO {
                continue;
            }
            let mut found = Self {
                corners: own,
                ..Self::default()
            };
            found.line(edge);
            let at = found.sum(|corner| corner.apart);
            let near = at.dot(at);
            if best.as_ref().is_none_or(|(least, _)| near < *least) {
                best = Some((near, found));
            }
        }
        if let Some((_, found)) = best {
            *self = found;
        }
    }

    fn tetrahedron(&mut self) -> bool {
        let own = self.corners;
        let mut best: Option<(Number, Self)> = None;
        for ([a, b, c], d) in [
            ([0, 1, 2], 3),
            ([0, 2, 3], 1),
            ([0, 3, 1], 2),
            ([1, 3, 2], 0),
        ] {
            let [pa, pb, pc, pd] = [a, b, c, d].map(|corner: usize| own[corner].apart);
            let normal = (pb - pa).cross(pc - pa);
            let (inner, origin) = ((pd - pa).dot(normal), -pa.dot(normal));
            // The origin is on the same side of this face as the fourth corner. Four corners in one
            // plane have no such side, and hold nothing.
            let sure = inner.abs() > normal.length() * (pd - pa).length() * FLAT;
            if sure && inner * origin > Number::ZERO {
                continue;
            }
            let mut found = Self {
                corners: own,
                ..Self::default()
            };
            found.triangle([a, b, c]);
            let at = found.sum(|corner| corner.apart);
            let near = at.dot(at);
            if best.as_ref().is_none_or(|(least, _)| near < *least) {
                best = Some((near, found));
            }
        }
        match best {
            Some((_, found)) => {
                *self = found;
                true
            }
            None => false,
        }
    }
}

/// The closest points of two cores, or none when they touch or cross.
fn closest(first: &Solid, second: &Solid) -> Option<[Vector3; 2]> {
    let corner = |along: Vector3| {
        let of = [first.farthest(-along), second.farthest(along)];
        let on = [first.corners()[of[0]], second.corners()[of[1]]];
        Corner {
            apart: on[0] - on[1],
            on,
            of,
        }
    };
    let mut nearest = Nearest::default();
    nearest.corners[0] = corner(first.corners()[0] - second.corners()[0]);
    nearest.keep([(0, Number::ONE)]);
    let size = |solid: &Solid| {
        let from = solid.corners()[0];
        let corners = solid.corners().iter();
        corners.fold(Number::ZERO, |size, &corner| {
            size.max((corner - from).max_component())
        })
    };
    let touching = (size(first) + size(second)) * TOUCHING;
    let mut away = nearest.corners[0].apart;
    for _ in 0..STEPS {
        let square = away.dot(away);
        if square <= touching * touching {
            return None;
        }
        let next = corner(away);
        let held = &nearest.corners[..nearest.count];
        // No corner is nearer than the plane through the point that is known.
        let gain = square - away.dot(next.apart);
        if gain <= square / n(1 << 16) || held.iter().any(|corner| corner.of == next.of) {
            break;
        }
        let mut nearer = nearest;
        nearer.corners[nearer.count] = next;
        nearer.count += 1;
        if !nearer.settle() {
            return None;
        }
        let found = nearer.sum(|corner| corner.apart);
        // Rounding ends the way at the last place that was nearer.
        if found.dot(found) >= square {
            break;
        }
        (nearest, away) = (nearer, found);
    }
    Some([0, 1].map(|side| nearest.sum(|corner| corner.on[side])))
}

/// The least way out of the second core for the first: a direction, and how far along it. A
/// negative way is a gap.
fn shallowest(first: &Solid, second: &Solid) -> (Vector3, Number) {
    let mut best: Option<(Vector3, Number)> = None;
    let mut keep = |normal: Vector3, depth: Number| {
        if best.is_none_or(|(_, least)| depth < least) {
            best = Some((normal, depth));
        }
    };
    for face in second.faces() {
        if let Some(normal) = second.normal(face) {
            let top = second.corner(face[0]).dot(normal);
            keep(normal, top + first.reach(-normal));
        }
    }
    for face in first.faces() {
        if let Some(normal) = first.normal(face) {
            let top = first.corner(face[0]).dot(normal);
            keep(-normal, top + second.reach(-normal));
        }
    }
    for own in first.rims() {
        for other in second.rims() {
            let Some(axis) = own.along.cross(other.along).unit() else {
                continue;
            };
            for axis in [axis, -axis] {
                if own.leads(-axis) && other.leads(axis) {
                    keep(axis, (other.start - own.start).dot(axis));
                }
            }
        }
    }
    best.unwrap_or((Vector3::AXES[1], Number::ZERO))
}

/// What [`crate::pair::pair`] finds, where a hull takes part.
pub(crate) fn pair(first: Shape, second: Shape) -> Pair {
    let origin = first.reference();
    let radius = first.radius() + second.radius();
    let (a, b) = (Solid::new(first, origin), Solid::new(second, origin));
    if let Some([on_first, on_second]) = closest(&a, &b) {
        let away = on_first - on_second;
        let gap = away.length() - radius;
        return Pair {
            gap: gap.max(Number::ZERO),
            depth: (-gap).max(Number::ZERO),
            normal: away.unit().unwrap_or(Vector3::AXES[1]),
            origin,
            point_on_hull: on_second,
            intersecting_hulls: false,
        };
    }
    let (normal, depth) = shallowest(&a, &b);
    let depth = depth.max(Number::ZERO);
    let deepest = a.corners()[a.farthest(-normal)];
    Pair {
        gap: Number::ZERO,
        depth: depth + radius,
        normal,
        origin,
        point_on_hull: deepest + normal * depth,
        intersecting_hulls: false,
    }
}

/// The closest points of the cores of two shapes about an origin, or none when they cross.
pub(crate) fn core(first: &Solid, second: &Solid) -> Result<[Vector3; 2], (Vector3, Number)> {
    closest(first, second).ok_or_else(|| shallowest(first, second))
}

/// Where a ray first meets a hull, in the way of [`crate::ray()`].
pub(crate) fn ray(
    start: Vector3,
    motion: Vector3,
    (hull, center, axes): (&'static ConvexHull, Vector3, [Vector3; 3]),
) -> Option<RayHit> {
    let solid = Solid::new(Shape::Hull { hull, center, axes }, start);
    // An entry within the contact tolerance past the ray's end counts as one at its end.
    let length = motion.length();
    let end = if length > Number::ZERO {
        Number::ONE + SweepGap::Tolerance.units() / length
    } else {
        Number::ONE
    };
    let (mut enter, mut leave) = (Number::ZERO, end);
    let mut struck = None;
    let mut depth: Option<(Number, Vector3)> = None;
    for face in solid.faces() {
        let Some(normal) = solid.normal(face) else {
            continue;
        };
        let height = -solid.corner(face[0]).dot(normal);
        let speed = motion.dot(normal);
        if depth.is_none_or(|(least, _)| -height < least) {
            depth = Some((-height, normal));
        }
        if height > Number::ZERO && speed >= Number::ZERO {
            return None;
        }
        if speed == Number::ZERO {
            continue;
        }
        let at = -height / speed;
        if speed < Number::ZERO {
            if height > Number::ZERO && at >= enter {
                enter = at;
                struck = Some(normal);
            }
        } else {
            leave = leave.min(at);
        }
        if enter > leave {
            return None;
        }
    }
    let Some(normal) = struck else {
        // It starts within the hull.
        let (depth, normal) = depth?;
        return Some(RayHit {
            fraction: Number::ZERO,
            point: start,
            normal,
            depth,
        });
    };
    let enter = enter.min(Number::ONE);
    Some(RayHit {
        fraction: enter,
        point: start + motion * enter,
        normal,
        depth: Number::ZERO,
    })
}
