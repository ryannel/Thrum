//! Bodies that cover more ground in a tick than the gap before them.
//!
//! A contact is found before its two shapes meet, so that the solver can stop them at the
//! surface and no wall is too thin. Found from where the tick starts, though, it is a plane
//! through the nearest corner, and a ball thrown past the corner of a crate would strike a plane
//! that is not there. So a pair whose gap the tick would close is swept: it gets the contact of
//! the place where it meets, or none if it passes.
//!
//! The sweep knows nothing of a body's spin, which can carry a corner through a thin wall. After
//! the solve, a body stops where the middle of one of its parts would go through something.
use thrum_core::profile::Number as N;
use thrum_sim3d::{ContactManifold, Shape, SweepGap, Vector3, contact_manifold, ray, sweep};

use super::{BodyStep, SPECULATIVE, Settings, seams::Surface, touch::Given};
use crate::{Body, BodyKind};

/// How near its middle a part may come to what stops it, as a share of the largest ball that the
/// part holds. A part whose middle goes less far than this in a tick is not looked at.
const HEART: N = N::literal(0.25);
/// Most of a shape's width that is taken off it to sweep it.
const SLIM: N = N::literal(0.5);

/// A contact, and how far the first shape moves before the two meet.
pub(super) struct Meeting {
    pub(super) manifold: ContactManifold,
    pub(super) shift: Vector3,
}

impl Meeting {
    /// The contact with each gap measured from where the tick starts.
    pub(super) fn from_start(&self) -> ContactManifold {
        let mut manifold = self.manifold;
        let closing = self.shift.dot(manifold.normal);
        for point in &mut manifold.points[..usize::from(manifold.count)] {
            point.separation = point.separation + closing;
        }
        manifold
    }
}

/// How far a body would go this tick if it met nothing, and one sub-step past its end, since
/// the solver leaves each contact ready for the sub-step that follows.
pub(super) fn travel(body: &Body, settings: &Settings, h: N) -> Vector3 {
    let mut motion = body.linear;
    if body.kind() == BodyKind::Dynamic {
        let (force, _) = body.applied();
        let push = force * body.inverse_mass() + settings.gravity * body.gravity_scale;
        motion = motion + push * settings.tick;
    }
    motion * (settings.tick + h)
}

/// The contact between two shapes within `margin` of each other, the first moving by `motion`
/// this tick as the second sees it. None when they pass each other.
///
/// `judge` corrects a found contact for what stands around the second shape, given the first
/// where the contact was found.
pub(super) fn meet(
    first: Shape,
    second: Shape,
    margin: N,
    motion: Vector3,
    judge: impl Fn(ContactManifold, Shape) -> ContactManifold,
) -> Option<Meeting> {
    let find = |first: Shape| {
        let found = contact_manifold(first, second, margin).ok()?;
        Some(judge(found, first)).filter(|manifold| !manifold.is_empty())
    };
    let manifold = find(first)?;
    let standing = Meeting {
        manifold,
        shift: Vector3::ZERO,
    };
    let gap = manifold
        .points()
        .iter()
        .map(|point| point.separation)
        .fold(margin, N::min);
    if gap <= SPECULATIVE || motion.dot(manifold.normal) <= gap {
        return Some(standing);
    }
    // A sweep that the world's edge refuses says nothing, so the contact stands.
    let Ok(swept) = sweep(slim(first), motion, second, SweepGap::Tolerance) else {
        return Some(standing);
    };
    let shift = motion * swept?.fraction;
    find(first.translated(shift)).map(|manifold| Meeting { manifold, shift })
}

/// A shape less the gap at which a sweep stops, so that it stops where the whole shape touches
/// and lets through one that passes by a hair.
fn slim(shape: Shape) -> Shape {
    let gap = SweepGap::Tolerance.units();
    let slimmed = |width: N| width - gap.min(width * SLIM);
    match shape {
        Shape::Sphere { center, radius } => Shape::Sphere {
            center,
            radius: slimmed(radius),
        },
        Shape::Capsule { ends, radius } => Shape::Capsule {
            ends,
            radius: slimmed(radius),
        },
        Shape::Cuboid { center, half_edges } => Shape::Cuboid {
            center,
            half_edges: half_edges.map(|edge| {
                let width = edge.length();
                edge * (slimmed(width) / width)
            }),
        },
        Shape::Triangle { .. } => shape,
    }
}

/// The middle of a shape and the radius of the largest ball about it that the shape holds.
fn heart(shape: Shape) -> (Vector3, N) {
    match shape {
        Shape::Sphere { center, radius } => (center, radius),
        Shape::Capsule { ends, radius } => ((ends[0] + ends[1]) * N::literal(0.5), radius),
        Shape::Cuboid { center, half_edges } => {
            let [x, y, z] = half_edges.map(Vector3::length);
            (center, x.min(y).min(z))
        }
        Shape::Triangle { corners } => (corners[0], N::ZERO),
    }
}

impl BodyStep {
    /// Stop each body where the middle of one of its parts would go through something.
    pub(super) fn hold_hearts(&mut self, given: &Given<'_>) {
        let mut near = std::mem::take(&mut self.near);
        for rank in 0..self.order.len() {
            let body = &given.bodies[self.order[rank]].body;
            if self.waves[rank] == 0 || body.kind() != BodyKind::Dynamic || body.sensor {
                continue;
            }
            // The share of the tick's way that is free, and what ends it: its normal and velocity.
            let mut free = (N::ONE, None);
            for slot in self.part_range(rank) {
                let (middle, radius) = heart(self.placement.colliders[slot].shape);
                let path = self.way(given, rank, middle);
                let clear = radius * HEART;
                if path.length() <= clear {
                    continue;
                }
                let mut hold = |struck: Shape, struck_path: Vector3, velocity: Vector3| {
                    let path = path - struck_path;
                    let length = path.length();
                    if length > clear
                        && let Ok(Some(hit)) = ray(middle, path, struck)
                        && hit.fraction > N::ZERO
                    {
                        let share = (hit.fraction - clear / length).max(N::ZERO);
                        if share < free.0 {
                            free = (share, Some((hit.normal, velocity)));
                        }
                    }
                };
                near.clear();
                if let Some(level) = given.level {
                    let heart = Shape::Sphere {
                        center: middle,
                        radius,
                    };
                    super::touch::surfaces_near(&level, heart, path.length(), &mut near);
                }
                for &Surface { shape, .. } in &near {
                    hold(shape, Vector3::ZERO, Vector3::ZERO);
                }
                for &(a, b) in self.pairs.iter().chain(&self.supports) {
                    let other = match slot {
                        slot if slot == a => b,
                        slot if slot == b => a,
                        _ => continue,
                    };
                    let shape = self.placement.colliders[other].shape;
                    let other_rank = self.placement.slot_ranks[other];
                    hold(
                        shape,
                        self.way(given, other_rank, heart(shape).0),
                        self.motions[other_rank].linear,
                    );
                }
            }
            if let (free, Some((normal, velocity))) = free {
                let motion = &mut self.motions[rank];
                motion.moved = motion.moved * free;
                let closing = (motion.linear - velocity).dot(normal).min(N::ZERO);
                motion.linear = motion.linear - normal * closing;
            }
        }
        self.near = near;
    }

    /// The straight way a point of a body goes from the start of the tick to its end.
    fn way(&self, given: &Given<'_>, rank: usize, point: Vector3) -> Vector3 {
        let motion = &self.motions[rank];
        let body = &given.bodies[self.order[rank]].body;
        if self.waves[rank] == 0 || body.kind() == BodyKind::Static {
            return Vector3::ZERO;
        }
        let arm = point - body.centre();
        let turned = motion.turn.rotate(motion.start_turn.unrotate(arm));
        motion.moved + (turned - arm)
    }
}
