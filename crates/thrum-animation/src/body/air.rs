//! What a figure does in the air: it leaves the ground, falls and lands by its own clips where its
//! model has them.
use super::{Body, Locomotion, Published, Support};
use crate::{Label, Pose, sample::sample};

const JUMP: Label = Label::new("jump");
const FALL: Label = Label::new("fall");
const LAND: Label = Label::new("land");

/// Phases of a gait that a landing body is held against.
const PHASES: u8 = 32;
/// A body that lands running comes down on a foot that stands, or that stands within this part of
/// the cycle.
const SOON: f32 = 0.08;

/// Where a body is between leaving the ground and standing on it again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Flight {
    #[default]
    Down,
    Rises,
    Falls,
    Lands,
}

impl Flight {
    /// The flight at `next`, and what the body does in it. `slow` is whether it goes nowhere, and
    /// `done` that it has landed.
    pub(super) fn step(
        self,
        locomotion: &Locomotion,
        rise: f32,
        next: Published,
        (slow, done): (bool, bool),
    ) -> (Self, Published) {
        if locomotion.set().soles().is_empty() || next.activity.is_some() {
            return (Self::Down, next);
        }
        let flight = match (next.support, self) {
            (Support::Air, _) if rise > 0.0 => Self::Rises,
            (Support::Air, _) => Self::Falls,
            (Support::Ground, Self::Rises | Self::Falls) if slow => Self::Lands,
            (Support::Ground, Self::Lands) if slow && !done => Self::Lands,
            (Support::Ground | Support::Held, _) => Self::Down,
        };
        let has = |label: &Label| locomotion.activity_for(Some(*label)).is_some();
        let clip = match flight {
            Self::Down => None,
            Self::Rises => [JUMP, FALL].into_iter().find(has),
            Self::Falls => [FALL, JUMP].into_iter().find(has),
            Self::Lands => Some(LAND).filter(has),
        };
        (flight, next.doing(clip))
    }
}

impl Body {
    /// The phase of the gait `to` whose legs come nearest to loop `from`'s at `phase`, among those
    /// that have a foot to land on.
    pub(super) fn nearest(
        locomotion: &Locomotion,
        from: usize,
        phase: f32,
        to: usize,
        [old, new]: [&mut Pose; 2],
    ) -> f32 {
        let set = locomotion.set();
        sample(locomotion, from, phase, old);
        old.globals(locomotion.parents());
        let lands = |phase: f32| {
            (0..set.legs().len()).any(|leg| {
                let contact = set.contact(to, leg);
                contact.down(phase) || (contact.start - phase).rem_euclid(1.0) < SOON
            })
        };
        let mut best = (f32::INFINITY, 0.0);
        for step in 0..PHASES {
            let phase = f32::from(step) / f32::from(PHASES);
            if !lands(phase) {
                continue;
            }
            sample(locomotion, to, phase, new);
            new.globals(locomotion.parents());
            let joints = set
                .legs()
                .iter()
                .flat_map(thrum_asset::animation::Leg::chain);
            let apart = joints.map(|&joint| {
                let joint = joint as usize;
                old.model_position(joint)
                    .distance(new.model_position(joint))
            });
            let apart = apart.sum();
            if apart < best.0 {
                best = (apart, phase);
            }
        }
        best.1
    }
}
