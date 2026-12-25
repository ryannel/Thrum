//! What stands on a kinematic body goes with it.
//!
//! Friction carries a box along on a moving platform and leaves a circle behind: a real disc takes a
//! third of the speed its floor gains, and rolls back at the rest. A player takes the platform for
//! the ground. So a platform takes a round body along as it takes a box, and the body moves on it as
//! it would if the platform stood still.
//!
//! [`Body::rides`] is the part of the platform's speed that the body has. Each tick gives it what it
//! lacks, as far as its grip on the platform allows. Friction then turns it against that part and not
//! against the whole, and damping slows it toward that part. What comes onto a platform has as much
//! of its speed as it brings along: a ball that jumps on one has all of it, and one that drops from
//! rest has none. What holds a body back that does not go with the platform, such as a wall, takes the
//! platform's speed out of that part first: else the body would still roll back at that speed when the
//! platform stops. [`Body::rolls_free`] leaves a body to friction alone.
use thrum_core::profile::{Number as N, Vector};

use super::math::{add, dot, half, length, scale, sub};
use super::solver::{BodyStep, Floor};
use super::{Body, BodyEntry, BodyKind, BodyShape, Settings};

/// How many times to go over what pushes the bodies of a moving floor, so that a wall holds a whole
/// row of balls, each by the next.
const ROW: usize = 4;

/// How hard the last tick left a body pressed on the floors under it.
#[derive(Clone, Copy, Default)]
struct Loads {
    moving: N,
    other: N,
}

fn is_round(body: &Body) -> bool {
    matches!(
        body.shape(),
        BodyShape::Circle { .. } | BodyShape::Capsule { .. }
    )
}

/// The part of a floor's velocity that a body of this velocity has.
fn brought(floor: Vector, own: Vector) -> Vector {
    let square = dot(floor, floor);
    if square <= N::ZERO {
        return Vector::default();
    }
    scale(floor, (dot(own, floor) / square).clamp(N::ZERO, N::ONE))
}

impl BodyStep {
    /// Find the moving floor under each body, and give a round one what its floor gained.
    pub(super) fn ride(&mut self, settings: &Settings, bodies: &[BodyEntry]) {
        self.floors.clear();
        self.floors.resize(self.order.len(), None);
        let fall = length(settings.gravity);
        let concerns = |(rank, &index): (usize, &usize)| {
            let body = &bodies[index].body;
            body.rides != Vector::default()
                || body.kind() == BodyKind::Kinematic && self.active[rank]
        };
        if fall <= N::ZERO || !self.order.iter().enumerate().any(concerns) {
            return;
        }
        let up = scale(settings.gravity, -N::ONE / fall);
        let mut loads = vec![Loads::default(); self.order.len()];
        for (at, contact) in self.constraints.iter().enumerate() {
            for (rank, under, out) in [
                (contact.a, contact.b, -N::ONE),
                (contact.b, contact.a, N::ONE),
            ] {
                let deck = &bodies[self.order[under]].body;
                // A surface up to 60 degrees from level carries what is on it.
                if bodies[self.order[rank]].body.kind() != BodyKind::Dynamic
                    || dot(contact.normal, up) * out < half()
                {
                    continue;
                }
                let load = contact.load();
                if deck.kind() != BodyKind::Kinematic {
                    loads[rank].other = loads[rank].other.max(load);
                } else if self.floors[rank].is_none() || load > loads[rank].moving {
                    loads[rank].moving = load;
                    let at_place = |place| {
                        if self.active[under] {
                            deck.velocity_at(place)
                        } else {
                            Vector::default()
                        }
                    };
                    let velocity = at_place(contact.centre);
                    let ahead = scale(velocity, settings.tick * half());
                    self.floors[rank] = Some(Floor {
                        contact: at,
                        velocity,
                        ahead: at_place(add(contact.centre, ahead)),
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
            if body.rolls_free || body.is_upright() || !is_round(body) {
                continue;
            }
            let contact = &mut self.constraints[floor.contact];
            let normal = contact.normal;
            let along = |v: Vector| sub(v, scale(normal, dot(v, normal)));
            let whole = along(floor.ahead);
            let motion = &mut self.motions[rank];
            let mut given = if load.moving <= N::ZERO && body.rides == Vector::default() {
                brought(whole, motion.linear)
            } else {
                along(body.rides)
            };
            // What stands more on something else is not taken along yet, and goes as that lets it.
            if load.moving < load.other {
                given = brought(given, motion.linear);
            } else {
                let weight = fall * body.gravity_scale * settings.tick * dot(normal, up).abs();
                let grip = contact.friction * weight.max(N::ZERO);
                let mut gained = sub(whole, given);
                let size = length(gained);
                if size > grip {
                    gained = scale(gained, grip / size);
                }
                if gained != Vector::default() {
                    motion.linear = add(motion.linear, gained);
                    given = add(given, gained);
                }
                motion.floor = given;
                contact.hold_back(rank, sub(along(floor.velocity), given));
            }
            floor.given = add(given, sub(floor.ahead, whole));
            floor.gave = floor.given;
            floor.takes = true;
        }
    }

    /// Take out of what each floor gave its body what a wall or another body held back.
    pub(super) fn hold_carried(&mut self, bodies: &[BodyEntry]) {
        if self.floors.iter().all(Option::is_none) {
            return;
        }
        for _ in 0..ROW {
            let mut held = false;
            for at in 0..self.constraints.len() {
                let contact = &self.constraints[at];
                let push = contact.pressed();
                if push <= N::ZERO {
                    continue;
                }
                let (a, b, normal, place) = (contact.a, contact.b, contact.normal, contact.centre);
                for (rank, by, out) in [(a, b, -push), (b, a, push)] {
                    if self.floors[rank].is_none_or(|floor| !floor.takes || floor.contact == at) {
                        continue;
                    }
                    let other = &bodies[self.order[by]].body;
                    let goes = match other.kind() {
                        BodyKind::Dynamic => self.floors[by].map(|floor| {
                            if floor.takes {
                                floor.given
                            } else {
                                brought(floor.given, self.motions[by].linear)
                            }
                        }),
                        _ => self.active[by].then(|| other.velocity_at(place)),
                    };
                    let push = scale(normal, out * self.motions[rank].inverse_mass);
                    held |= self.hold(rank, push, goes.unwrap_or_default());
                }
            }
            if !held {
                break;
            }
        }
    }

    /// Hold back a body that something going this fast pushed against the way its floor goes, by no
    /// more than the push. Says whether that took anything from it.
    fn hold(&mut self, rank: usize, push: Vector, goes: Vector) -> bool {
        let Some(floor) = &mut self.floors[rank] else {
            return false;
        };
        let normal = self.constraints[floor.contact].normal;
        let along = sub(push, scale(normal, dot(push, normal)));
        let size = length(along);
        if size <= N::ZERO {
            return false;
        }
        let way = scale(along, N::ONE / size);
        let now = dot(floor.given, way);
        let most = (dot(floor.gave, way) + size)
            .min(dot(goes, way))
            .min(N::ZERO);
        if most <= now {
            return false;
        }
        floor.given = add(floor.given, scale(way, most - now));
        true
    }

    /// How fast the floor that a body ends the tick on takes it along, or zero for one that stands
    /// still or for no floor.
    pub(super) fn rides(&self, rank: usize) -> Vector {
        let floor = self.floors.get(rank).copied().flatten();
        let floor = floor.filter(|floor| self.constraints[floor.contact].pushed());
        floor.map_or(Vector::default(), |floor| floor.given)
    }
}
