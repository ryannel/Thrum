//! Bodies that cover more ground in a tick than the gap before them.
//!
//! A contact is found before its two shapes meet, so that the solver can stop them at the
//! surface and no wall is too thin. Found from where the tick starts, though, it is a plane
//! through the nearest corner, and a ball thrown past the corner of a crate would strike a plane
//! that is not there. So a pair whose gap the tick would close is swept: it gets the contact of
//! the place where it meets, or none if it passes.
//!
//! The sweep knows nothing of a body's spin, which can carry a corner through a thin wall, nor of
//! the speed that a blow gives it in the middle of the tick. So after the solve the way that each
//! body really went is looked at again, and one stops where the middle of a part would go through
//! something. If that something moved, the body is carried along on the side it came from.
use thrum_core::profile::Number as N;
use thrum_sim3d::{ContactManifold, Shape, SweepGap, Vector3, contact_manifold, ray, sweep};

use super::{
    BodyEntry, BodyStep, SLOP, SPECULATIVE, Settings,
    seams::Surface,
    solver::Motion,
    touch::{Given, Search, surfaces_along},
};
use crate::{Body, BodyKind};

/// How far the middle of a part goes in a tick before what stands in its way is looked for, as a
/// share of the largest ball that the part holds.
const HEART: N = N::literal(0.25);
/// How deep a body may be sunk in another, as a share of the same ball, before the least way of
/// its middle is looked at. One that is pressed hard goes through a thin wall a little at a time.
const SUNK: N = N::literal(0.5);
/// Most a thing may turn in a tick, in radians, for its turning to count in how it sees a body
/// pass. Seen from a thing that turns further, a straight way bends too much to be taken as one.
const TURNS_SLOWLY: N = N::literal(0.25);
/// Most times the bodies are gone over, since a body that is held can meet another.
const HOLDS: u32 = 4;
/// Most of a shape's width that is taken off it to sweep it.
const SLIM: N = N::literal(0.5);

/// A contact, and how far the first shape moves before the two meet.
pub(super) struct Meeting {
    pub(super) manifold: ContactManifold,
    pub(super) shift: Vector3,
}

impl Meeting {
    /// The contact with each gap measured from where the tick starts.
    pub(super) fn at_start(&self) -> ContactManifold {
        let mut manifold = self.manifold;
        let closing = self.shift.dot(manifold.normal);
        for point in &mut manifold.points[..usize::from(manifold.count)] {
            point.separation = point.separation + closing;
        }
        manifold
    }
}

/// How far a body would go this tick and for a time past its end, if it met nothing.
pub(super) fn travel(body: &Body, settings: &Settings, past: N) -> Vector3 {
    let mut motion = body.linear;
    if body.kind() == BodyKind::Dynamic {
        let (force, _) = body.applied();
        let push = force * body.inverse_mass() + settings.gravity * body.gravity_scale;
        motion = motion + push * settings.tick;
    }
    motion * (settings.tick + past)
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
        Shape::Hull { hull, center, axes } => {
            let width = shape.inner_radius();
            Shape::Hull {
                hull,
                center,
                axes: axes.map(|axis| axis * (slimmed(width) / width)),
            }
        }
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
        Shape::Hull { center, .. } => (center, shape.inner_radius()),
        Shape::Triangle { corners } => (corners[0], N::ZERO),
    }
}

/// Where a body goes in a tick: its centre of mass where the tick starts, and its motion.
#[derive(Clone, Copy)]
struct Way {
    centre: Vector3,
    motion: Motion,
}

impl Way {
    /// Where a point that starts here on the body ends the tick.
    fn carry(&self, start: Vector3) -> Vector3 {
        let (arm, motion) = (start - self.centre, &self.motion);
        if motion.turn == motion.start_turn {
            return start + motion.moved;
        }
        self.centre + motion.moved + motion.turn.rotate(motion.start_turn.unrotate(arm))
    }

    /// Where a point that ends the tick here stood on the body at its start.
    fn trace(&self, end: Vector3) -> Vector3 {
        let motion = &self.motion;
        if motion.turn == motion.start_turn {
            return end - motion.moved;
        }
        let arm = end - self.centre - motion.moved;
        self.centre + motion.start_turn.rotate(motion.turn.unrotate(arm))
    }

    /// The way as others take it, who see a fast spinning thing as one that does not turn.
    fn seen(mut self) -> Self {
        // The distance between two unit turns is half the angle between them.
        let turned = self.motion.turn.distance(self.motion.start_turn) * N::from_i32(2);
        if turned > TURNS_SLOWLY {
            self.motion.turn = self.motion.start_turn;
        }
        self
    }
}

/// What stops a body.
struct Stop {
    /// From where the body would have ended to where it is stopped.
    back: Vector3,
    /// Of the surface that stops it, toward it.
    normal: Vector3,
    /// The speed at which the two part along the normal. Below zero they close.
    parting: N,
}

impl BodyStep {
    /// Stop each body where the middle of one of its parts would go through something.
    pub(super) fn hold_hearts(&mut self, given: &Given<'_>) {
        self.hearts.clear();
        self.hearts.extend(
            self.placement
                .colliders
                .iter()
                .map(|part| heart(part.shape)),
        );
        self.note_sunk();
        for _ in 0..HOLDS {
            // A body that was carried along in the last pass may have met others.
            self.find_missed(given.bodies);
            // What moves for certain comes before what stands, so a body pressed between the two
            // stays in front of what stands.
            self.supports.sort_unstable_by_key(|&(part, support)| {
                let rank = self.placement.slot_ranks[support];
                let stands = given.bodies[self.order[rank]].body.kind() == BodyKind::Static;
                (stands, part, support)
            });
            let mut held = false;
            for at in 0..self.pairs.len() {
                held |= self.keep_apart(given.bodies, self.pairs[at]);
            }
            for at in 0..self.supports.len() {
                held |= self.keep_apart(given.bodies, self.supports[at]);
            }
            held |= self.hold_at_level(given);
            if !held {
                break;
            }
        }
    }

    /// Mark the bodies that start the tick deep in something.
    fn note_sunk(&mut self) {
        self.sunk.clear();
        self.sunk.resize(self.order.len(), false);
        for contact in &self.constraints {
            let separations = contact.points().iter().map(|point| point.separation);
            let depth = -separations.fold(N::ZERO, N::min);
            if depth <= SLOP {
                continue;
            }
            for rank in [contact.ranks.0, contact.ranks.1] {
                if rank < self.order.len() {
                    let hearts = &self.hearts[self.part_range(rank)];
                    self.sunk[rank] |= hearts.iter().any(|&(_, radius)| depth > radius * SUNK);
                }
            }
        }
    }

    /// How far the middle of a part goes before what stands in its way is looked for.
    fn unwatched(&self, slot: usize) -> N {
        if self.sunk[self.placement.slot_ranks[slot]] {
            N::ZERO
        } else {
            self.hearts[slot].1 * HEART
        }
    }

    /// Stop the lighter of two bodies if the middle of a part of either went through a part of
    /// the other. Returns whether it did.
    fn keep_apart(&mut self, bodies: &[BodyEntry], (a, b): (usize, usize)) -> bool {
        let ranks = [a, b].map(|slot| self.placement.slot_ranks[slot]);
        let unwatched = self.unwatched(a).min(self.unwatched(b));
        // `find_missed` has left in the margins how far each body went.
        if self.margins[ranks[0]] + self.margins[ranks[1]] <= unwatched {
            return false;
        }
        let mass = |rank: usize| self.motions[rank].inverse_mass;
        let (light, heavy) = if mass(ranks[0]) >= mass(ranks[1]) {
            ((a, ranks[0]), (b, ranks[1]))
        } else {
            ((b, ranks[1]), (a, ranks[0]))
        };
        if mass(light.1) == N::ZERO {
            return false;
        }
        let shape = |slot: usize| self.placement.colliders[slot].shape;
        let ways = [light, heavy].map(|(_, rank)| self.way(bodies, rank));
        let stop = self
            .crossing(light.0, &ways[0], shape(heavy.0), &ways[1].seen())
            .or_else(|| {
                let stop = self.crossing(heavy.0, &ways[1], shape(light.0), &ways[0].seen())?;
                Some(Stop {
                    back: -stop.back,
                    normal: -stop.normal,
                    ..stop
                })
            });
        let Some(stop) = stop else {
            return false;
        };
        self.stop(light.1, heavy.1, &stop);
        true
    }

    fn hold_at_level(&mut self, given: &Given<'_>) -> bool {
        let Some(level) = given.level else {
            return false;
        };
        let still = Way {
            centre: Vector3::ZERO,
            motion: Motion::FIXED,
        };
        let (mut near, mut held) = (std::mem::take(&mut self.near), false);
        for rank in 0..self.order.len() {
            if !self.motions[rank].is_pushed() || given.bodies[self.order[rank]].body.sensor {
                continue;
            }
            for slot in self.part_range(rank) {
                let (middle, radius) = self.hearts[slot];
                let way = self.way(given.bodies, rank);
                let path = way.carry(middle) - middle;
                if path.length() <= self.unwatched(slot) {
                    continue;
                }
                near.clear();
                let ball = Shape::Sphere {
                    center: middle,
                    radius,
                };
                let search = Search {
                    ends: [path; 2],
                    widen: SPECULATIVE,
                };
                surfaces_along(&level, ball, &search, &mut near);
                for &Surface { shape, .. } in &near {
                    let way = self.way(given.bodies, rank);
                    if let Some(stop) = self.crossing(slot, &way, shape, &still) {
                        self.stop(rank, self.order.len(), &stop);
                        held = true;
                    }
                }
            }
        }
        self.near = near;
        held
    }

    /// Where the middle of a part goes through a shape that goes its own way.
    fn crossing(&self, slot: usize, way: &Way, shape: Shape, other: &Way) -> Option<Stop> {
        let (middle, radius) = self.hearts[slot];
        let end = way.carry(middle);
        // The way of the middle as the other sees it, which stands where the tick starts.
        let path = other.trace(end) - middle;
        if path.length() <= self.unwatched(slot) {
            return None;
        }
        let hit = ray(middle, path, shape).ok()??;
        if hit.fraction <= N::ZERO {
            return None;
        }
        let stopped = other.carry(middle + path * hit.fraction + hit.normal * radius);
        let turned = other.motion.start_turn.unrotate(hit.normal);
        let normal = other.motion.turn.rotate(turned);
        let arm = stopped - other.centre - other.motion.moved;
        let parting = way.motion.linear - other.motion.point_velocity(arm);
        Some(Stop {
            back: stopped - end,
            normal,
            parting: parting.dot(normal),
        })
    }

    /// Put a body back to where another stopped it, and take the speed at which the two close.
    fn stop(&mut self, light: usize, heavy: usize, stop: &Stop) {
        let shares = [light, heavy].map(|rank| self.motions[rank].inverse_mass);
        let push = stop.normal * (stop.parting.min(N::ZERO) / (shares[0] + shares[1]));
        let body = &mut self.motions[light];
        body.moved = body.moved + stop.back;
        self.margins[light] = self.margins[light] + stop.back.length();
        body.linear = body.linear - push * shares[0];
        let other = &mut self.motions[heavy];
        other.linear = other.linear + push * shares[1];
    }

    fn way(&self, bodies: &[BodyEntry], rank: usize) -> Way {
        Way {
            centre: bodies[self.order[rank]].body.centre(),
            motion: self.motions[rank],
        }
    }
}
