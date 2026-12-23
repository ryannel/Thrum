//! Where each animal of the fauna take goes, and what it does and watches on the way.
use std::f32::consts::{FRAC_PI_2, PI};

use super::{Label, Published, SECONDS, Support, TICK_RATE};
use crate::route::{Key, drive, key};

pub(super) const BUCK: usize = 0;
pub(super) const HIND: usize = 1;
pub(super) const FAWN: usize = 2;
const GRAZE: Label = Label::new("graze");
const DRINK: Label = Label::new("drink");
const LIE_DOWN: Label = Label::new("lie-down");
const GET_UP: Label = Label::new("get-up");
const PERCHED: Label = Label::new("perched");
const TAKE_OFF: Label = Label::new("take-off");
const GLIDE: Label = Label::new("glide");
const LAND: Label = Label::new("land");

/// The fawn-sized hind.
pub(super) const FAWN_SCALE: f32 = 0.6;

/// The pool's centre and reach, as `glade.py` shapes the ground.
pub(super) const POOL: [f32; 2] = [25.0, -5.4];
const REACH: [f32; 2] = [10.0, 5.0];
/// How far ahead of its root a standing deer's muzzle meets the water, less a hand's breadth.
const MUZZLE: f32 = 0.66;

/// Where each deer stops to drink, facing the water.
pub(super) const STOP: [[f32; 2]; 3] = [
    [20.6, -0.4 + MUZZLE],
    [24.8, -0.4 + MUZZLE],
    [28.4, -0.38 + MUZZLE * FAWN_SCALE],
];
/// Each deer's straight walk to the water after its turn, in seconds: it sets their lanes apart.
const APPROACH: [f32; 3] = [0.5, 2.1, 0.6];

/// The hawk's perch and the one it flies to: the tops of the two snags' boughs.
pub(super) const HAWK_PERCH: [f32; 3] = [-34.0, 3.35, -7.0];
pub(super) const HAWK_LANDING: [f32; 3] = [12.0, 3.35, -7.0];
/// When the hawk is told to go, and the moments in the delivery's clips its feet leave a perch
/// and meet one (`herd.json`).
pub(super) const HAWK_GOES: f32 = 6.0;
const PUSH: f32 = 0.42;
const TOUCH: f32 = 0.80;
const FLIGHT: f32 = 6.6;

/// How far into the pool a place is, in metres; negative on land.
pub(super) fn inside_pool(x: f32, z: f32) -> f32 {
    let r = (((x - POOL[0]) / REACH[0]).powi(4) + ((z - POOL[1]) / REACH[1]).powi(4)).powf(0.25);
    (1.0 - r) * REACH[1]
}

/// One published transform a tick.
#[derive(Clone)]
pub(super) struct Path(std::sync::Arc<[Published]>);

impl Path {
    #[expect(clippy::cast_possible_truncation, reason = "ticks of a short take")]
    pub(super) fn at(&self, tick: u64) -> Published {
        self.0[(tick as usize).min(self.0.len() - 1)]
    }

    /// Where a deer of the herd beds down.
    pub(super) fn bed(&self) -> [f32; 3] {
        self.0[self.0.len() - 1].position.to_array()
    }

    /// Position between ticks, for a camera that follows.
    pub(super) fn eased(&self, seconds: f32) -> [f32; 3] {
        let (tick, alpha) = crate::tick_at(seconds);
        let (a, b) = (self.at(tick).position, self.at(tick + 1).position);
        (a + (b - a) * alpha).to_array()
    }
}

/// A deer's whole take. It stands, walks, trots, gallops, comes back through the trot to a walk,
/// turns to the pool and stops; drinks, looks to each side and walks off; then grazes, lies down,
/// rests and gets up. Speeds are the delivery's own, at the animal's scale.
fn deer(animal: usize, scale: f32) -> Path {
    let (walk, trot, gallop) = (0.93 * scale, 2.79 * scale, 6.7 * scale);
    let turn = 0.62;
    let turned = 14.2 + FRAC_PI_2 / turn;
    let stop = turned + APPROACH[animal];
    let off = stop + 14.4;
    let keys: [Key; 11] = [
        key(1.2, 0.9, walk, 0.0),
        key(4.6, 0.9, trot, 0.0),
        key(8.0, 1.0, gallop, 0.0),
        key(11.2, 1.1, trot, 0.0),
        key(12.6, 1.1, walk, 0.0),
        key(14.2, 0.5, walk, turn),
        key(turned, 0.5, walk, 0.0),
        key(stop, 1.0, 0.0, 0.0),
        // On the spot, so no forehoof comes down in the pool.
        key(off, 0.6, 0.0, -0.8),
        key(off + 2.2, 0.8, walk, 0.0),
        key(off + 3.9, 1.2, 0.0, 0.0),
    ];
    let mut path = drive(Published::at([0.0; 3], 0.0), &keys, SECONDS, false);
    let there = path[ticks(stop + 1.2)].position;
    for p in &mut path {
        p.position.x += STOP[animal][0] - there.x;
        p.position.z += STOP[animal][1] - there.z;
    }
    let drink = stop + 1.8;
    let graze = off + 5.3;
    let bed = graze + 11.0;
    let up = bed + 9.0;
    for (from, to, doing) in [
        (drink, drink + 7.2, DRINK),
        (graze, bed - 0.6, GRAZE),
        (bed, up, LIE_DOWN),
        (up, up + 2.9, GET_UP),
    ] {
        for p in &mut path[ticks(from)..ticks(to)] {
            *p = p.doing(Some(doing));
        }
    }
    // Something in the trees, first on one side and then on the other.
    for (from, side) in [
        (drink + 7.6, 1.0_f32),
        (drink + 9.7, -1.0),
        (bed + 4.6, 1.0),
    ] {
        for p in &mut path[ticks(from)..ticks(from + 2.0)] {
            let a = p.yaw + side * 1.15;
            let target = [
                p.position.x + 6.0 * a.cos(),
                1.35 * scale,
                p.position.z - 6.0 * a.sin(),
            ];
            *p = p.looking_at(Some(target.into()));
        }
    }
    Path(path.into())
}

pub(super) fn herd() -> [Path; 3] {
    [deer(BUCK, 1.0), deer(HIND, 1.0), deer(FAWN, FAWN_SCALE)]
}

/// The hawk's take: it sits, takes off, flaps up, glides down and lands on the second snag.
#[expect(clippy::cast_precision_loss, reason = "a short take in ticks")]
pub(super) fn hawk() -> Path {
    let away = HAWK_GOES + PUSH;
    let touch = away + FLIGHT;
    let count = ticks(SECONDS);
    let place = |t: f32| {
        let u = travelled((t - away).clamp(0.0, FLIGHT));
        let sweep = (PI * u).sin().powi(2) * 2.5;
        [
            HAWK_PERCH[0] + (HAWK_LANDING[0] - HAWK_PERCH[0]) * u,
            HAWK_PERCH[1] + climb((t - away).clamp(0.0, FLIGHT)),
            HAWK_PERCH[2] + (HAWK_LANDING[2] - HAWK_PERCH[2]) * u + sweep,
        ]
    };
    let path: Vec<Published> = (0..=count)
        .map(|tick| {
            let t = tick as f32 / TICK_RATE;
            let (at, before, after) = (place(t), place(t - 0.05), place(t + 0.05));
            let (dx, dz) = (after[0] - before[0], after[2] - before[2]);
            let yaw = if dx > 1e-3 { (-dz).atan2(dx) } else { 0.0 };
            let (doing, support) = match t {
                _ if t < HAWK_GOES => (PERCHED, Support::Held),
                _ if t < away => (TAKE_OFF, Support::Held),
                // The take-off runs on into the flap by itself.
                _ if t < away + 3.6 => (TAKE_OFF, Support::Air),
                _ if t < touch - TOUCH => (GLIDE, Support::Air),
                _ if t < touch => (LAND, Support::Air),
                // And the landing into the perch.
                _ => (LAND, Support::Held),
            };
            Published::at(at, yaw).doing(Some(doing)).supported(support)
        })
        .collect();
    Path(path.into())
}

/// Share of the flight's ground covered `t` seconds after the push: gathering way, then braking.
fn travelled(t: f32) -> f32 {
    const GATHER: f32 = 1.4;
    const BRAKE: f32 = 1.2;
    let ramp = |t: f32, over: f32| {
        let u = (t / over).clamp(0.0, 1.0);
        over * u * u * u * (1.0 - 0.5 * u) + (t - over).max(0.0)
    };
    let whole = FLIGHT - f32::midpoint(GATHER, BRAKE);
    if t < FLIGHT / 2.0 {
        ramp(t, GATHER) / whole
    } else {
        1.0 - ramp(FLIGHT - t, BRAKE) / whole
    }
}

/// Height over the perch through the flight: a drop off the bough, a climb, then a glide down
/// below the second bough and a swoop up on to it.
fn climb(t: f32) -> f32 {
    const KEYS: [(f32, f32, f32); 6] = [
        (0.0, 0.0, 0.3),
        (0.7, -0.12, -0.1),
        (2.8, 1.35, 0.55),
        (4.0, 1.25, -0.6),
        (5.6, -0.55, -0.25),
        (FLIGHT, 0.0, 0.0),
    ];
    let next = KEYS
        .iter()
        .position(|k| t < k.0)
        .unwrap_or(KEYS.len() - 1)
        .max(1);
    let (a, b) = (KEYS[next - 1], KEYS[next]);
    let span = b.0 - a.0;
    let u = ((t - a.0) / span).clamp(0.0, 1.0);
    let (u2, u3) = (u * u, u * u * u);
    a.1 * (2.0 * u3 - 3.0 * u2 + 1.0)
        + a.2 * span * (u3 - 2.0 * u2 + u)
        + b.1 * (3.0 * u2 - 2.0 * u3)
        + b.2 * span * (u3 - u2)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a short take of positive ticks"
)]
fn ticks(seconds: f32) -> usize {
    (seconds * TICK_RATE).round() as usize
}
