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
//! rest has none. [`Body::rolls_free`] leaves a body to friction alone.
use thrum_core::profile::{Number as N, Vector};

use super::math::{add, dot, half, length, scale, sub};
use super::solver::{BodyStep, Floor};
use super::{Body, BodyEntry, BodyKind, BodyShape, Settings};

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
            // What stands more on something else is not taken along yet.
            if load.moving >= load.other {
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
        }
    }

    /// How fast the floor that a body ends the tick on takes it along, or zero for one that stands
    /// still or for no floor.
    pub(super) fn rides(&self, rank: usize) -> Vector {
        let floor = self.floors.get(rank).copied().flatten();
        let floor = floor.filter(|floor| self.constraints[floor.contact].pushed());
        floor.map_or(Vector::default(), |floor| floor.given)
    }
}
