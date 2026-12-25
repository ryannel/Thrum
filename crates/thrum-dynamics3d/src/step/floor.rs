//! What stands on a kinematic body goes with it.
//!
//! Friction carries a crate along on a moving deck and leaves a ball behind: a real ball takes two
//! sevenths of the speed its floor gains, and rolls back at the rest. A player takes the deck for the
//! ground. So a deck takes a round body along as it takes a crate, and the body moves on it as it
//! would if the deck stood still.
//!
//! [`BodyState::rides`](crate::BodyState) is the part of the deck's speed that the body has. Each tick
//! gives it what it lacks, as far as its grip on the deck allows. Friction then turns it against that
//! part and not against the whole, and damping slows it toward that part. What comes onto a deck has
//! as much of the deck's speed as it brings along: a ball that jumps on a deck has all of it, and one
//! that drops from rest has none. What holds a body back that does not go with the deck, such as a wall
//! or a rope, takes the deck's speed out of that part first: else the body would still roll back at
//! that speed when the deck stops. [`Riding::Free`] leaves a body to friction alone.
use thrum_core::profile::Number as N;
use thrum_sim3d::Vector3;

use super::{BodyEntry, BodyStep, Settings};
use crate::{BodyKind, BodyShape, PartShape, Riding};

/// The least upright that a surface can be and carry what is on it: 60 degrees from level.
const FLOOR: N = N::literal(0.5);
/// How many times to go over what pushes the bodies of a moving floor, so that a wall holds a whole
/// row of balls, each by the next.
const ROW: usize = 4;

/// The moving floor under a body.
#[derive(Clone, Copy)]
pub(super) struct Floor {
    /// Its contact, among the tick's constraints.
    contact: usize,
    /// How fast it goes where the body stands, and where the body will be half-way through the tick,
    /// so that a body goes round with a deck that turns and not off along the tangent.
    velocity: Vector3,
    ahead: Vector3,
    /// The part of that which the body has.
    given: Vector3,
    /// The same before anything held the body back.
    gave: Vector3,
    /// Whether it takes the body along, and does not leave it to friction alone.
    takes: bool,
}

/// How hard the last tick left a body pressed on the floors under it.
#[derive(Clone, Copy, Default)]
pub(super) struct Loads {
    moving: N,
    other: N,
}

/// Whether a shape rolls whichever way it is pushed.
fn is_round(shape: &BodyShape) -> bool {
    match shape {
        BodyShape::Sphere { .. } | BodyShape::Capsule { .. } => true,
        BodyShape::Cuboid { .. } => false,
        BodyShape::Compound(compound) => {
            let cornered = |part: &PartShape| {
                matches!(part, PartShape::Cuboid { .. } | PartShape::Hull { .. })
            };
            !compound.parts().iter().any(|part| cornered(&part.shape))
        }
    }
}

/// The part of a floor's velocity that a body of this velocity has.
fn brought(floor: Vector3, own: Vector3) -> Vector3 {
    let square = floor.dot(floor);
    if square <= N::ZERO {
        return Vector3::ZERO;
    }
    floor * (own.dot(floor) / square).clamp(N::ZERO, N::ONE)
}

impl BodyStep {
    /// Find the moving floor under each body, and give a round one what its floor gained.
    pub(super) fn ride(&mut self, settings: &Settings, bodies: &[BodyEntry]) {
        self.floors.clear();
        self.floors.resize(self.order.len(), None);
        let fall = settings.gravity.length();
        let moves = |&index: &usize| {
            let body = &bodies[index].body;
            body.kind() == BodyKind::Kinematic && !body.rests()
        };
        let rode = |&index: &usize| bodies[index].body.rides != Vector3::ZERO;
        if fall <= N::ZERO || !self.order.iter().any(|index| moves(index) || rode(index)) {
            return;
        }
        let up = settings.gravity * (-N::ONE / fall);
        let mut loads = std::mem::take(&mut self.loads);
        loads.clear();
        loads.resize(self.order.len(), Loads::default());
        for (at, contact) in self.constraints.iter().enumerate() {
            let (a, b) = contact.ranks();
            for (rank, under, out) in [(a, b, -N::ONE), (b, a, N::ONE)] {
                let Some(&index) = self.order.get(rank) else {
                    continue;
                };
                if self.waves[rank] == 0
                    || bodies[index].body.kind() != BodyKind::Dynamic
                    || contact.normal.dot(up) * out < FLOOR
                {
                    continue;
                }
                let (middle, load) = contact.bears();
                let load = load.max(N::ZERO);
                let kind = self.order.get(under).map(|&index| &bodies[index].body);
                let Some(deck) = kind.filter(|body| body.kind() == BodyKind::Kinematic) else {
                    loads[rank].other = loads[rank].other.max(load);
                    continue;
                };
                if self.floors[rank].is_none() || load > loads[rank].moving {
                    loads[rank].moving = load;
                    let motion = &self.motions[under];
                    let arm = middle - deck.centre();
                    let velocity = motion.point_velocity(arm);
                    let half = settings.tick / N::from_i32(2);
                    self.floors[rank] = Some(Floor {
                        contact: at,
                        velocity,
                        ahead: motion.point_velocity(arm + velocity * half),
                        given: velocity,
                        gave: velocity,
                        takes: false,
                    });
                }
            }
        }
        for (rank, load) in loads.iter().enumerate() {
            let Some(floor) = &mut self.floors[rank] else {
                continue;
            };
            let body = &bodies[self.order[rank]].body;
            if body.riding == Riding::Free || body.is_upright() || !is_round(body.shape()) {
                continue;
            }
            let contact = &mut self.constraints[floor.contact];
            let normal = contact.normal;
            let along = |v: Vector3| v - normal * v.dot(normal);
            let whole = along(floor.ahead);
            let motion = &mut self.motions[rank];
            let mut given = if load.moving <= N::ZERO && body.rides == Vector3::ZERO {
                brought(whole, motion.linear)
            } else {
                along(body.rides)
            };
            // What stands more on something else is not taken along yet, and goes as that lets it.
            if load.moving < load.other {
                given = brought(given, motion.linear);
            } else {
                let weight = fall * body.gravity_scale * settings.tick * normal.dot(up).abs();
                let grip = contact.friction() * weight.max(N::ZERO);
                let mut gained = whole - given;
                let size = gained.length();
                if size > grip {
                    gained = gained * (grip / size);
                }
                if gained != Vector3::ZERO {
                    motion.linear = motion.linear + gained;
                    given = given + gained;
                }
                motion.floor = given;
                contact.hold_back(rank, along(floor.velocity) - given);
            }
            floor.given = given + (floor.ahead - whole);
            floor.gave = floor.given;
            floor.takes = true;
        }
        self.loads = loads;
    }

    /// Take out of what each floor gave its body what a wall, another body or a joint held back.
    pub(super) fn hold_carried(&mut self, bodies: &[BodyEntry]) {
        if self.floors.iter().all(Option::is_none) {
            return;
        }
        for _ in 0..ROW {
            let mut held = false;
            for at in 0..self.constraints.len() {
                let contact = &self.constraints[at];
                let points = contact.points().iter();
                let push = points.fold(N::ZERO, |sum, point| sum + point.total_impulse);
                if push <= N::ZERO {
                    continue;
                }
                let (normal, place) = (contact.normal, contact.bears().0);
                let (a, b) = contact.ranks();
                for (rank, by, out) in [(a, b, -push), (b, a, push)] {
                    let floor = self.floors.get(rank).copied().flatten();
                    if floor.is_some_and(|floor| floor.takes && floor.contact != at) {
                        let goes = self.goes(by, place, bodies);
                        held |= self.hold(rank, normal * out, goes);
                    }
                }
            }
            for at in 0..self.joints.count() {
                let ((a, b), pull) = self.joints.pull(at);
                for (rank, by, pull) in [(a, b, -pull), (b, a, pull)] {
                    let place = self
                        .order
                        .get(rank)
                        .map(|&index| bodies[index].body.centre());
                    let goes = self.goes(by, place.unwrap_or(Vector3::ZERO), bodies);
                    held |= self.hold(rank, pull, goes);
                }
            }
            if !held {
                break;
            }
        }
    }

    /// How fast something goes at a place, or is taken along by the floor under it.
    fn goes(&self, rank: usize, place: Vector3, bodies: &[BodyEntry]) -> Vector3 {
        let Some(&index) = self.order.get(rank) else {
            return Vector3::ZERO;
        };
        let body = &bodies[index].body;
        if body.kind() == BodyKind::Dynamic {
            return self.floors[rank].map_or(Vector3::ZERO, |floor| {
                if floor.takes {
                    floor.given
                } else {
                    brought(floor.given, self.motions[rank].linear)
                }
            });
        }
        self.motions[rank].point_velocity(place - body.centre())
    }

    /// Hold back a body that something going this fast pushed against the way its floor goes, by no
    /// more than the push. Says whether that took anything from it.
    fn hold(&mut self, rank: usize, push: Vector3, goes: Vector3) -> bool {
        let Some(floor) = self.floors.get_mut(rank).and_then(Option::as_mut) else {
            return false;
        };
        if !floor.takes {
            return false;
        }
        let normal = self.constraints[floor.contact].normal;
        let along = (push - normal * push.dot(normal)) * self.motions[rank].inverse_mass;
        let size = along.length();
        if size <= N::ZERO {
            return false;
        }
        let way = along / size;
        let now = floor.given.dot(way);
        let most = (floor.gave.dot(way) + size).min(goes.dot(way)).min(N::ZERO);
        if most <= now {
            return false;
        }
        floor.given = floor.given + way * (most - now);
        true
    }

    /// How fast the floor that a body ends the tick on takes it along, or zero for one that stands
    /// still or for no floor.
    pub(super) fn rides(&self, rank: usize) -> Vector3 {
        let floor = self.floors.get(rank).copied().flatten();
        let floor = floor.filter(|floor| self.constraints[floor.contact].pushed());
        floor.map_or(Vector3::ZERO, |floor| floor.given)
    }
}
