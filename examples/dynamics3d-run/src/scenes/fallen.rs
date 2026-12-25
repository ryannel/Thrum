//! A world of people who fall: sixteen in one heap, and eight who are pushed off a stair.

use thrum_core::{StableId, profile::Number as N};
use thrum_dynamics3d::{
    BodyEntry, FixedLevel, JointEntry, PieceBuilder, Settings, Turn, Vector3,
    limbs::{self, Limb, LimbKind, LimbState, MOST_LIMBS},
};

use super::{Scene, World, n};
use crate::v;

pub(super) const FALLS: Scene = Scene {
    name: "falls",
    level,
    materials: &[],
    build,
    act: |tick, world| {
        // One of the heap is kicked as it lies, and wakes whom it lies on.
        if tick == 420 {
            let states = &mut world.people[3].states;
            let at = states[2].position;
            states[2].strike(&person()[2], N::ONE, v(40.0, 30.0, 0.0), at);
            states.iter_mut().for_each(LimbState::wake);
        }
    },
    holds: |world| {
        let still = |person: &Person| person.states.iter().take(COUNT).all(LimbState::is_asleep);
        let late = |person: &Person| (400..420).contains(&person.age) || person.age > 598;
        world.gap < n(0.03) && world.people.iter().all(|who| !late(who) || still(who))
    },
    saves: [2, 107, 301],
};

pub(super) const COUNT: usize = 12;

/// Somebody who fell so many ticks ago.
#[derive(Clone)]
pub(super) struct Person {
    pub(super) id: StableId,
    pub(super) states: [LimbState; MOST_LIMBS],
    pub(super) age: u32,
}

/// A floor, and a stair that comes down to it along -Z.
fn level() -> FixedLevel {
    let slab = |at: Vector3, half: [f32; 3]| {
        let [x, y, z] = half;
        let half = [v(x, 0.0, 0.0), v(0.0, y, 0.0), v(0.0, 0.0, z)];
        let slab = PieceBuilder::default().solid_box(0, at, half);
        slab.expect("a box")
    };
    let mut pieces = vec![slab(v(0.0, -0.5, 0.0), [60.0, 0.5, 60.0])];
    for step in 0..12_u8 {
        let high = 0.08 * f32::from(step + 1);
        let at = 0.15 + 0.3 * f32::from(step);
        pieces.push(slab(v(20.0, high, at), [5.0, high, 0.15]));
    }
    pieces.push(slab(v(20.0, 0.96, 5.6), [5.0, 0.96, 2.0]));
    FixedLevel::assemble(&pieces)
}

/// A person of 1.8 m, arms down.
fn person() -> [Limb; COUNT] {
    use LimbKind::{Belly, Chest, Forearm, Head, Hips, Shin, Thigh, UpperArm};
    let limb = |kind, above, from: [f32; 3], to: [f32; 3], radius| Limb {
        kind,
        above,
        from: v(from[0], from[1], from[2]),
        to: v(to[0], to[1], to[2]),
        radius: n(radius),
    };
    let arm = |x: f32| {
        limb(
            UpperArm,
            2,
            [x * 0.2, 1.42, 0.0],
            [x * 0.23, 1.14, 0.0],
            0.05,
        )
    };
    let fore = |x: f32, of| {
        limb(
            Forearm,
            of,
            [x * 0.23, 1.14, 0.0],
            [x * 0.24, 0.8, -0.05],
            0.04,
        )
    };
    let thigh = |x: f32| limb(Thigh, 0, [x * 0.1, 0.92, 0.0], [x * 0.1, 0.5, -0.01], 0.07);
    let shin = |x: f32, of| limb(Shin, of, [x * 0.1, 0.5, -0.01], [x * 0.1, 0.05, 0.0], 0.05);
    [
        limb(Hips, 0, [0.0, 0.92, 0.0], [0.0, 1.02, 0.0], 0.13),
        limb(Belly, 0, [0.0, 1.05, 0.0], [0.0, 1.18, 0.0], 0.12),
        limb(Chest, 1, [0.0, 1.22, 0.0], [0.0, 1.42, 0.0], 0.14),
        limb(Head, 2, [0.0, 1.5, 0.0], [0.0, 1.72, -0.02], 0.09),
        arm(-1.0),
        fore(-1.0, 4),
        arm(1.0),
        fore(1.0, 6),
        thigh(-1.0),
        shin(-1.0, 8),
        thigh(1.0),
        shin(1.0, 10),
    ]
}

fn build(world: &mut World) {
    let limbs = person();
    for at in 0..24_u8 {
        let (column, row) = (f32::from(at % 4), f32::from(at / 4 % 2));
        let (place, going) = if at < 16 {
            let layer = f32::from(at / 8);
            (v(column * 0.62, 2.1 * layer, row * 0.62), Vector3::ZERO)
        } else {
            let place = v(17.5 + column * 1.6, 1.92, 4.1 + row * 0.8);
            (place, v(0.0, 0.0, -1.6))
        };
        let mut states = limbs::stood(&limbs, (place, Turn::IDENTITY, N::ONE), going);
        let chest = states[2].position;
        let push = if at < 16 {
            v(20.0 * column - 30.0, 0.0, 25.0 - 50.0 * row)
        } else {
            v(0.0, 0.0, -80.0)
        };
        states[2].strike(&limbs[2], N::ONE, push, chest);
        world.people.push(Person {
            id: StableId(u128::from(at) + 100),
            states,
            age: 0,
        });
    }
}

impl World {
    /// Put the limbs of everybody after the bodies and joints that the world has itself, and say
    /// how many of those there are.
    pub(super) fn give(&mut self, settings: &Settings) -> [usize; 2] {
        let own = [self.bodies.len(), self.joints.len()];
        if self.people.is_empty() {
            return own;
        }
        let limbs = person();
        for person in &mut self.people {
            let seconds = N::from_i32(i32::try_from(person.age).expect("short")) * settings.tick;
            let tone = ((n(0.9) - seconds) / n(0.4)).max(N::ZERO).min(N::ONE);
            let made = (N::ONE, tone, settings.tick);
            let into = (&mut self.bodies, &mut self.joints);
            limbs::give(person.id, &limbs, &person.states, made, into).expect("limbs");
            person.age += 1;
        }
        self.bodies[own[0]..].sort_by_key(|entry| entry.id);
        own
    }

    /// Take the limbs back out.
    pub(super) fn take(&mut self, own: [usize; 2]) {
        if self.people.is_empty() {
            return;
        }
        self.gap = self.furthest(&self.joints[own[1]..]);
        let mut bodies = self.bodies.split_off(own[0]);
        bodies.sort_by_key(|entry| (limbs::limb_owner(entry.id), entry.id));
        let joints = self.joints.split_off(own[1]);
        let each = bodies.chunks(COUNT).zip(joints.chunks(COUNT - 1));
        for (person, (bodies, joints)) in self.people.iter_mut().zip(each) {
            limbs::take(person.id, &mut person.states[..COUNT], bodies, joints);
        }
    }

    /// How far the furthest of these joints is from together, in metres.
    fn furthest(&self, joints: &[JointEntry]) -> N {
        let point = |id: StableId, at: Vector3| {
            let place = |entry: &BodyEntry| entry.id.cmp(&id);
            let body = &self.bodies[self.bodies.binary_search_by(place).expect("a limb")].body;
            body.position + body.turn.rotate(at)
        };
        joints
            .iter()
            .fold(N::ZERO, |widest, JointEntry { joint, .. }| {
                let [on, own] = joint.frames.map(|frame| frame.at);
                let apart = point(joint.a.expect("a limb above"), on) - point(joint.b, own);
                widest.max(apart.length())
            })
    }
}
