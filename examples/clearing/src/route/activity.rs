//! The clearing's activity take (ANIMATION WP8), from [`ACTIVITY_START`].
//!
//! The world's rule commits, on every tick, each body's motion and what it is doing: its
//! activity, its stance and what it watches. It names no clip and writes no pose:
//! `thrum-animation` plays the clip the rig maps each activity to, the set the stance chooses, and
//! the gait the motion asks for.
//!
//! - Two roe walk side by side at one speed to the pool's edge and stop. The first drinks. When
//!   the second gets up, the first lifts its head to watch it, then drinks again, and is made to
//!   walk off in the middle of a drink.
//! - The second lies down on the shore's slope, lies there, gets up, turns and walks on down the
//!   slope.
//! - A roe at three fifths of full size walks beside a full-size one at one speed.
//! - The two-legged walker walks upright and drops to a crouch while walking. It walks on
//!   crouched, stops and stands up where it stopped. It crouches again while standing, walks off
//!   crouched and stands up while walking.
use std::f32::consts::{FRAC_PI_2, PI};

use thrum_asset_gpu::{Label, Published};

use super::{Key, ROUTE_SECONDS, Route, drive, key, ticks};
use crate::ground;

/// Seconds into the scenario at which the activity take starts.
pub(crate) const ACTIVITY_START: f32 = ROUTE_SECONDS + 2.0;
/// Seconds the activity take runs, ending with every body standing.
pub(crate) const ACTIVITY_SECONDS: f32 = 34.0;
/// Seconds the whole scenario runs.
pub(crate) const SCENARIO_SECONDS: f32 = ACTIVITY_START + ACTIVITY_SECONDS;

const DRINK: Label = Label::new("drink");
const LIE_DOWN: Label = Label::new("lie-down");
const GET_UP: Label = Label::new("get-up");
const CROUCHED: Label = Label::new("crouched");

/// Facing north, towards the pool: yaw turns left from +x, and a step is `(cos, -sin)`.
const NORTH: f32 = FRAC_PI_2;
/// Where the drinker and the lier stop, a little apart: the drinker's muzzle reaches over the
/// pool's south edge; the lier stands on the shore's slope east of the water.
const DRINKER_STOP: [f32; 2] = [13.9, -0.18];
const LIER_STOP: [f32; 2] = [16.8, -0.25];
/// Seconds into the take by which both have stopped.
const STOPPED: f32 = 9.5;
/// Where the roe's head stands in its body frame as it gets up: forward and up, in metres.
const HEAD: [f32; 2] = [0.68, 1.1];

/// One body of the activity take: the rig it plays, its scale, its coat and its route.
pub(crate) struct Actor {
    pub(crate) rig: Rig,
    pub(crate) scale: f32,
    pub(crate) coat: usize,
    pub(crate) route: Route,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rig {
    Roe,
    Walker,
}

/// Each body's place in [`actors`].
pub(crate) const DRINKER: usize = 0;
pub(crate) const LIER: usize = 1;
pub(crate) const SMALL: usize = 2;
pub(crate) const BESIDE: usize = 3;
pub(crate) const WALKER: usize = 4;

/// `keys` from `start` over the activity take, on the flat floor.
fn walked(start: Published, keys: &[Key]) -> Vec<Published> {
    drive(start, keys, ACTIVITY_SECONDS, false)
}

/// The same path moved over the floor so that it is at `place` on tick `at`.
fn placed(mut path: Vec<Published>, at: usize, place: [f32; 2]) -> Vec<Published> {
    let there = path[at.min(path.len() - 1)].position;
    let (dx, dz) = (place[0] - there.x, place[1] - there.z);
    for p in &mut path {
        p.position.x += dx;
        p.position.z += dz;
    }
    path
}

/// The same path on the clearing's published ground: the world's height under each tick.
fn grounded(mut path: Vec<Published>) -> Vec<Published> {
    for p in &mut path {
        p.position.y = ground::height(p.position.x, p.position.z);
    }
    path
}

/// The rule's choice for the ticks from `from` to `to` seconds into the take.
fn rule(
    path: &mut [Published],
    from: f32,
    to: f32,
    choose: impl Fn(usize, Published) -> Published,
) {
    let end = ticks(to).min(path.len());
    for (tick, p) in path.iter_mut().enumerate().take(end).skip(ticks(from)) {
        *p = choose(tick, *p);
    }
}

/// The route over the whole scenario: standing where the take starts until it does.
fn scenario(path: Vec<Published>) -> Route {
    let first = path
        .first()
        .copied()
        .unwrap_or(Published::at([0.0; 3], 0.0));
    let mut out = vec![first; ticks(ACTIVITY_START)];
    out.extend(path);
    Route(out.into())
}

/// The drinker's and the lier's walk to the pool: one speed, side by side.
const TO_THE_POOL: [Key; 2] = [key(1.0, 1.2, 0.45, 0.0), key(7.5, 1.6, 0.0, 0.0)];

/// The lier: to the slope, down, up, round on the spot and on down the slope.
fn lier() -> Vec<Published> {
    let turn = 0.75;
    let turned = 19.5 + PI / turn;
    let keys = [
        TO_THE_POOL[0],
        TO_THE_POOL[1],
        key(19.5, 0.5, 0.0, -turn),
        key(turned, 0.5, 0.0, 0.0),
        key(turned + 0.8, 1.2, 0.45, 0.0),
        key(turned + 7.0, 1.6, 0.0, 0.0),
    ];
    let path = walked(Published::at([0.0; 3], NORTH), &keys);
    let mut path = grounded(placed(path, ticks(STOPPED), LIER_STOP));
    rule(&mut path, 9.8, 16.0, |_, p| p.doing(Some(LIE_DOWN)));
    rule(&mut path, 16.0, 18.4, |_, p| p.doing(Some(GET_UP)));
    path
}

/// The drinker: to the pool's edge, drinks, watches the lier get up, drinks again and is made to
/// walk off along the edge in the middle of a drink.
fn drinker(lier: &[Published]) -> Vec<Published> {
    let off = 24.0;
    let keys = [
        TO_THE_POOL[0],
        TO_THE_POOL[1],
        key(off, 0.8, 0.22, 1.3),
        key(off + 1.3, 1.0, 0.45, 0.0),
        key(off + 7.0, 1.4, 0.0, 0.0),
    ];
    let path = walked(Published::at([0.0; 3], NORTH), &keys);
    let mut path = placed(path, ticks(STOPPED), DRINKER_STOP);
    rule(&mut path, 9.8, 16.0, |_, p| p.doing(Some(DRINK)));
    // The lier getting up: the drinker lifts its head and watches it.
    rule(&mut path, 16.0, 20.0, |tick, p| {
        let other = lier[tick];
        let forward = [other.yaw.cos(), -other.yaw.sin()];
        p.looking_at(Some(
            [
                other.position.x + forward[0] * HEAD[0],
                other.position.y + HEAD[1],
                other.position.z + forward[1] * HEAD[0],
            ]
            .into(),
        ))
    });
    rule(&mut path, 20.0, off, |_, p| p.doing(Some(DRINK)));
    path
}

/// A roe at three fifths of full size and a full-size one beside it, walking east at one speed.
fn pair(small: bool) -> Vec<Published> {
    let keys = [key(2.0, 1.2, 0.36, 0.0), key(15.0, 1.6, 0.0, 0.0)];
    let z = if small { 5.7 } else { 4.1 };
    walked(Published::at([19.0, 0.0, z], 0.0), &keys)
}

/// The walker: upright, crouched while walking, stopped, up, crouched while standing, off
/// crouched and up while walking.
fn walker() -> Vec<Published> {
    let keys = [
        key(1.0, 1.0, 0.9, 0.0),
        key(5.0, 1.0, 0.5, 0.0),
        key(10.0, 1.2, 0.0, 0.0),
        key(21.0, 1.0, 0.5, 0.0),
        key(24.0, 1.0, 0.9, 0.0),
        key(29.0, 1.2, 0.0, 0.0),
    ];
    let mut path = walked(Published::at([24.0, 0.0, 9.0], 0.0), &keys);
    rule(&mut path, 5.0, 14.0, |_, p| p.in_stance(Some(CROUCHED)));
    rule(&mut path, 18.0, 24.0, |_, p| p.in_stance(Some(CROUCHED)));
    path
}

/// Every body of the activity take, in the order [`DRINKER`] to [`WALKER`] name.
pub(crate) fn actors() -> [Actor; 5] {
    let lier = lier();
    let roe = |scale, coat, path| Actor {
        rig: Rig::Roe,
        scale,
        coat,
        route: scenario(path),
    };
    [
        roe(1.0, 0, drinker(&lier)),
        roe(1.0, 1, lier),
        roe(0.6, 0, pair(true)),
        roe(1.0, 1, pair(false)),
        Actor {
            rig: Rig::Walker,
            scale: 1.0,
            coat: 0,
            route: scenario(walker()),
        },
    ]
}
