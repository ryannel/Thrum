//! What figures hold: where a picture has each hand, and the way of a thing into one and out of it.
//!
//! To a rule a hand is where it is while the figure stands, and the picture has it elsewhere. So a
//! thing that is taken or let go of would jump by the difference. It eases instead, by a way that is
//! worked out from the two ticks at which it changed hands and not from a picture.
use glam::{Mat4, Quat, Vec3};
use thrum_animation::Pose;
use thrum_asset::animation::SocketRecord;

#[cfg(feature = "multiplayer")]
use crate::game::multiplayer::prediction::births::Renumbered;
use crate::{
    Entity, Rot3, Socket, Transform3d,
    frame::standing::{Carried, Standing},
};

/// How long a thing takes to come into a hand, or to leave it, in seconds.
const EASES: f32 = 0.24;

/// An entity on a figure that has a place on its body.
#[derive(Clone, Copy)]
pub(super) struct Hand {
    pub(super) figure: Entity,
    pub(super) entity: Entity,
    pub(super) socket: u128,
}

/// A hand with a thing in it, and where the thing is in it.
#[derive(Clone, Copy)]
pub(super) struct Grip {
    pub(super) hand: Hand,
    own: Carried,
}

/// A thing that changed hands at a tick.
#[derive(Clone, Copy)]
pub(super) struct Change {
    pub(super) thing: Entity,
    /// The hand that holds it from now on.
    pub(super) to: Option<Grip>,
    /// The hand that held it until now.
    pub(super) from: Option<Grip>,
    /// Where the world had it a tick ago.
    was: Carried,
}

/// All that figures hold at one tick, and what changed.
#[derive(Clone, Default)]
pub(super) struct Holding {
    /// In the order of their figures.
    pub(super) hands: Vec<Hand>,
    pub(super) changes: Vec<Change>,
}

fn quat(rotation: Rot3) -> Quat {
    let (vector, real) = rotation.to_quaternion();
    let [x, y, z] = vector.f32();
    Quat::from_xyzw(x, y, z, real.float()).normalize()
}

impl Carried {
    fn of(at: &Transform3d) -> Self {
        Self {
            at: Vec3::from_array(at.position.f32()),
            turn: quat(at.rotation),
        }
    }

    /// `own` on this, which is so many times as large.
    fn holds(self, own: Self, scale: f32) -> Self {
        Self {
            at: self.at + self.turn * (own.at * scale),
            turn: (self.turn * own.turn).normalize(),
        }
    }
}

#[cfg(feature = "multiplayer")]
impl Hand {
    /// The same hand by the numbers of now, or `None` where it did not come to be.
    pub(super) fn renumbered(self, renumbered: &Renumbered) -> Option<Self> {
        Some(Self {
            figure: renumbered.of(self.figure)?,
            entity: renumbered.of(self.entity)?,
            ..self
        })
    }
}

#[cfg(feature = "multiplayer")]
impl Change {
    /// Whether what changed hands is still there.
    pub(super) fn renumber(&mut self, renumbered: &Renumbered) -> bool {
        for grip in [&mut self.to, &mut self.from] {
            *grip = grip.and_then(|grip| {
                let hand = grip.hand.renumbered(renumbered)?;
                Some(Grip { hand, ..grip })
            });
        }
        let now = renumbered.of(self.thing);
        self.thing = now.unwrap_or(self.thing);
        now.is_some()
    }
}

impl Holding {
    /// The hands of `figures`, and what they took and let go of at the tick just committed. `page`
    /// is that tick with the one before it.
    pub(super) fn new(
        sockets: &[(thrum_core::Handle, Entity, Socket)],
        page: Standing<'_>,
        walks: impl Fn(Entity) -> bool,
    ) -> Self {
        let trees = page.trees();
        let mut hands: Vec<_> = sockets
            .iter()
            .filter_map(|&(_, entity, socket)| {
                let figure = trees[0].parent(entity).filter(|on| walks(*on))?;
                Some(Hand {
                    figure,
                    entity,
                    socket: socket.name.id,
                })
            })
            .collect();
        hands.sort_unstable_by_key(|hand| (hand.figure, hand.entity));
        let by = |entity: Entity| hands.iter().find(|hand| hand.entity == entity).copied();
        let mut moved: Vec<Entity> = Vec::new();
        for hand in &hands {
            let [now, before] = trees.map(|tree| tree.children(hand.entity));
            moved.extend(now.iter().filter(|thing| !before.contains(thing)));
            moved.extend(before.iter().filter(|thing| !now.contains(thing)));
        }
        moved.sort_unstable();
        moved.dedup();
        let changes = moved.into_iter().filter_map(|thing| {
            // One that is new in the hand has always been there.
            let was = Carried::of(&page.last::<Transform3d>(thing)?);
            let own = [
                page.handle(thing)
                    .and_then(|thing| page.read::<Transform3d>(thing))
                    .unwrap_or(Transform3d::ORIGIN),
                page.own_before::<Transform3d>(thing),
            ];
            let [to, from] = [0, 1].map(|at: usize| {
                let hand = by(trees[at].parent(thing)?)?;
                let own = Carried::of(&own[at]);
                Some(Grip { hand, own })
            });
            Some(Change {
                thing,
                to,
                from,
                was,
            })
        });
        Self {
            changes: changes.collect(),
            hands,
        }
    }

    /// The hands of one figure.
    pub(super) fn of(&self, figure: Entity) -> &[Hand] {
        let first = self.hands.partition_point(|hand| hand.figure < figure);
        let count = self.hands[first..].partition_point(|hand| hand.figure == figure);
        &self.hands[first..first + count]
    }
}

/// Where a place on a body is in the space of the entity whose body is posed as `pose`, where
/// `turned` takes the model's file to the entity, which is so many times as large.
pub(super) fn carried(socket: &SocketRecord, pose: &Pose, turned: &Mat4, scale: f32) -> Carried {
    let turn = Quat::from_array(socket.turn);
    let own = Mat4::from_rotation_translation(turn, Vec3::from_array(socket.at));
    let at = *turned * pose.model[socket.joint as usize] * own;
    let (_, turn, place) = at.to_scale_rotation_translation();
    Carried {
        at: place / scale,
        turn: turn.normalize(),
    }
}

/// Where a figure that stands at `figure` and is so many times as large has a grip's thing, with its
/// hand at `hand`.
pub(super) fn gripped(figure: Carried, hand: Carried, grip: &Grip, scale: f32) -> Carried {
    figure.holds(hand, scale).holds(grip.own, scale)
}

/// The way that a thing is still to go from where it was drawn to where it is.
#[derive(Clone, Copy)]
pub(super) struct Easing {
    pub(super) thing: Entity,
    /// All of it, at the start of the tick `clock`.
    way: Carried,
    clock: u64,
}

impl Easing {
    /// The way of a thing that changed hands at the tick `clock`. `from` and `to` are where the hands
    /// had it at the start of that tick.
    pub(super) fn new(
        change: &Change,
        from: Option<Carried>,
        to: Option<Carried>,
        clock: u64,
    ) -> Self {
        let drawn = from.unwrap_or(change.was);
        let own = to.unwrap_or(change.was);
        Self {
            thing: change.thing,
            way: Carried {
                at: drawn.at - own.at,
                turn: (drawn.turn * own.turn.inverse()).normalize(),
            },
            clock,
        }
    }

    /// What is left of it `alpha` of the way through the tick `clock`, or `None` once it has come.
    #[expect(
        clippy::cast_precision_loss,
        reason = "a few ticks, or it is over anyway"
    )]
    pub(super) fn left(&self, clock: u64, alpha: f32, dt: f32) -> Option<Carried> {
        let ticks = clock.checked_sub(self.clock)?;
        let gone = (ticks as f32 + alpha) * dt / EASES;
        if gone >= 1.0 {
            return None;
        }
        let share = 1.0 - gone * gone * (3.0 - 2.0 * gone);
        Some(Carried {
            at: self.way.at * share,
            turn: Quat::IDENTITY.slerp(self.way.turn, share),
        })
    }
}

#[cfg(all(test, feature = "multiplayer"))]
mod tests {
    use super::*;

    #[test]
    fn a_thing_on_its_way_to_a_hand_goes_there_under_its_new_number() {
        let own = Carried {
            at: Vec3::ZERO,
            turn: Quat::IDENTITY,
        };
        let grip = |figure, entity| {
            let hand = Hand {
                figure: Entity(figure),
                entity: Entity(entity),
                socket: 7,
            };
            Some(Grip { hand, own })
        };
        let change = |thing| Change {
            thing: Entity(thing),
            to: grip(1, 4),
            from: grip(2, 5),
            was: own,
        };
        // The hand that gave it did not come to be.
        let now = [(3, Some(4)), (4, Some(6)), (5, None)];
        let now = now.map(|(was, now)| (Entity(was), now.map(Entity)));
        let renumbered = Renumbered::new(now.into(), &[]);
        let mut taken = change(3);
        assert!(taken.renumber(&renumbered));
        assert_eq!(taken.thing, Entity(4));
        let to = taken.to.expect("the hand that took it").hand;
        assert_eq!((to.figure, to.entity), (Entity(1), Entity(6)));
        assert!(taken.from.is_none());
        assert!(!change(5).renumber(&renumbered));
    }
}
