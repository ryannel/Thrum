//! The clearing's world: each fixture animal's committed transform on every published tick.
//!
//! The example stands in for the world a game runs. It commits a route for each animal, seeded
//! and fixed, from a speed and turn rate that ease between keys: first over the flat floor, then
//! over the ground course with SIM-3D's kinematic move, which gives the height. Nothing here
//! poses a body: `thrum-animation` reads the committed motion and the published ground and
//! chooses, advances and plants the gaits, fits the feet and body to the ground and turns the
//! head to what the animal watches.
use std::sync::Arc;

use thrum_asset_gpu::Published;

use super::ground;

pub(super) mod activity;
pub(super) mod gather;

/// Published ticks per second.
pub(super) const TICK_RATE: f32 = 60.0;

/// One key of a route: from `at` seconds, ease to this speed (metres per second) and turn rate
/// (radians per second, positive to the left) over `ease` seconds.
#[derive(Clone, Copy)]
pub(super) struct Key {
    at: f32,
    ease: f32,
    speed: f32,
    rate: f32,
}

pub(super) const fn key(at: f32, ease: f32, speed: f32, rate: f32) -> Key {
    Key {
        at,
        ease,
        speed,
        rate,
    }
}

/// A fixture animal's route over the flat floor: stand, walk, quicken to a trot, slow, turn in an
/// arc, stop and turn on the spot to each side. The second animal starts later and keeps other
/// speeds.
fn pace_keys(animal: u32) -> (Published, Vec<Key>) {
    if animal == 0 {
        (
            Published::at([-4.6, 0.0, 0.25], 0.0),
            vec![
                key(1.6, 1.4, 0.45, 0.0),
                key(5.0, 1.2, 1.3, 0.0),
                key(8.2, 1.4, 0.5, 0.0),
                key(9.8, 0.8, 0.5, 0.45),
                key(13.0, 1.6, 0.0, 0.0),
                key(15.6, 0.5, 0.0, 0.75),
                key(17.8, 0.5, 0.0, 0.0),
                key(18.8, 0.5, 0.0, -0.75),
                key(21.0, 0.5, 0.0, 0.0),
            ],
        )
    } else {
        (
            Published::at([-5.6, 0.0, 1.7], 0.0),
            vec![
                key(2.3, 1.6, 0.36, 0.0),
                key(5.6, 1.4, 1.5, 0.0),
                key(8.4, 1.6, 0.4, 0.0),
                key(10.2, 0.8, 0.42, 0.32),
                key(13.4, 1.8, 0.0, 0.0),
                key(16.0, 0.5, 0.0, -0.6),
                key(18.3, 0.5, 0.0, 0.0),
                key(19.2, 0.5, 0.0, 0.6),
                key(21.4, 0.5, 0.0, 0.0),
            ],
        )
    }
}

/// A fixture animal's route over the ground course, in seconds from [`GROUND_START`]: the first
/// walks from the floor up the slope, across the side slope, over the step and down the bank, and
/// stops on the uneven ground at its foot. The second follows on its left, walks round the first
/// and stops beside it.
fn ground_keys(animal: u32) -> (Published, Vec<Key>) {
    if animal == 0 {
        (
            Published::at([-6.0, 0.0, 14.6], 0.0),
            vec![key(2.0, 1.2, 0.6, 0.0), key(22.4, 1.6, 0.0, 0.0)],
        )
    } else {
        let circle = -0.62 / 1.5;
        (
            Published::at([-7.4, 0.0, 13.1], 0.0),
            vec![
                key(3.0, 1.2, 0.62, 0.0),
                key(25.9, 0.8, 0.62, circle),
                key(38.6, 0.8, 0.62, 0.0),
                key(39.6, 1.6, 0.0, 0.0),
            ],
        )
    }
}

/// When each animal watches the other's head, in seconds from [`GROUND_START`]: the first from
/// when the second comes up behind it, the second while it walks round the first.
const WATCH: [(f32, f32); 2] = [(23.5, 42.5), (25.5, 42.5)];
/// Where the head stands in the fixture's body frame: forward and up, in metres.
const HEAD: [f32; 2] = [0.68, 1.4];
/// Radius of the sphere the move carries over the ground, in metres: small, so on a slope it
/// stands close to the ground under its centre.
const MOVER_RADIUS: f32 = 0.06;
/// Most of the asked motion a move that fell short carries into the next tick, in metres: an
/// animal stopped at a step's riser keeps pressing on until the move climbs it.
const MAX_OWED: f32 = 0.05;
/// The world's support policy: each tick's move also asks to fall at this speed, in metres per
/// second, so the mover keeps to the ground it walks on.
const FALL_SPEED: f32 = 0.6;

/// Seconds the flat-floor routes run before both animals stand still.
pub(super) const PACE_SECONDS: f32 = 23.0;
/// Seconds into the routes at which the animals are at the ground course.
pub(super) const GROUND_START: f32 = 25.0;
/// Seconds the ground course routes run, ending with both animals standing.
pub(super) const GROUND_SECONDS: f32 = 46.0;
/// Seconds the routes run before every animal stands still for good.
pub(super) const ROUTE_SECONDS: f32 = GROUND_START + GROUND_SECONDS;

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// The committed transform on every tick of one animal's route.
#[derive(Clone)]
pub(super) struct Route(Arc<[Published]>);

/// Ticks in `seconds`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a route of a few thousand positive ticks"
)]
fn ticks(seconds: f32) -> usize {
    (seconds * TICK_RATE).round() as usize
}

/// Commit `keys` from `start` for `seconds`: on the flat floor as it is, or with SIM-3D's
/// kinematic move over the clearing's fixed collision, which gives the height.
#[expect(
    clippy::cast_precision_loss,
    reason = "a route of a few thousand ticks"
)]
pub(super) fn drive(start: Published, keys: &[Key], seconds: f32, moved: bool) -> Vec<Published> {
    let dt = 1.0 / TICK_RATE;
    let count = ticks(seconds);
    let mut at = start;
    let mut out = Vec::with_capacity(count + 1);
    out.push(at);
    let (mut speed, mut rate) = (0.0, 0.0);
    let mut from = (0.0, 0.0);
    let mut next = 0;
    let mut owed = [0.0_f32; 2];
    for tick in 1..=count {
        let t = tick as f32 * dt;
        while next < keys.len() && keys[next].at <= t {
            from = (speed, rate);
            next += 1;
        }
        if let Some(k) = next.checked_sub(1).map(|i| keys[i]) {
            let u = smooth((t - k.at) / k.ease);
            speed = from.0 + (k.speed - from.0) * u;
            rate = from.1 + (k.rate - from.1) * u;
        }
        let yaw = at.yaw + rate * dt;
        let step = [yaw.cos() * speed * dt, 0.0, -yaw.sin() * speed * dt];
        let standing = speed * dt < 1e-6 && owed == [0.0, 0.0];
        let position = if standing {
            at.position.to_array()
        } else if moved {
            let asked = [step[0] + owed[0], 0.0, step[2] + owed[1]];
            let reached = step_over_ground(at.position.to_array(), asked, dt);
            let short = [
                asked[0] - (reached[0] - at.position.x),
                asked[2] - (reached[2] - at.position.z),
            ];
            let length = short[0].hypot(short[1]);
            let keep = if length > MAX_OWED {
                MAX_OWED / length
            } else {
                1.0
            };
            owed = short.map(|s| s * keep);
            reached
        } else {
            [at.position.x + step[0], 0.0, at.position.z + step[2]]
        };
        at = Published::at(position, yaw);
        out.push(at);
    }
    out
}

/// One tick of the clearing's kinematic move from `from` by `step`.
fn step_over_ground(from: [f32; 3], step: [f32; 3], dt: f32) -> [f32; 3] {
    use thrum_sim3d::{MoveScene, MoveSettings, Shape, move_shape};
    let centre = [from[0], from[1] + MOVER_RADIUS, from[2]];
    let settings = MoveSettings {
        slope_limit: ground::number(ground::SLOPE_LIMIT_DEGREES.to_radians().cos()),
        step_height: ground::number(ground::STEP_HEIGHT),
        snap_distance: ground::number(ground::SNAP_DISTANCE),
        ..MoveSettings::default()
    };
    let moved = move_shape(
        Shape::Sphere {
            center: ground::vector(centre),
            radius: ground::number(MOVER_RADIUS),
        },
        ground::vector([step[0], -FALL_SPEED * dt, step[2]]),
        ground::vector([step[0] / dt, -FALL_SPEED, step[2] / dt]),
        MoveScene {
            fixed: Some((ground::level(), 1 << ground::COURSE_LAYER)),
            indexes: &[],
        },
        settings,
    );
    moved.map_or([from[0] + step[0], from[1], from[2] + step[2]], |m| {
        [
            ground::value(m.end.x),
            ground::value(m.end.y) - MOVER_RADIUS,
            ground::value(m.end.z),
        ]
    })
}

impl Route {
    /// Both fixture animals' routes: the flat floor, a rest, then the ground course, where each
    /// watches the other's head for a while.
    pub(super) fn pair() -> [Self; 2] {
        let mut routes = [0, 1].map(|animal| {
            let (start, keys) = pace_keys(animal);
            let mut out = drive(start, &keys, PACE_SECONDS, false);
            let last = *out.last().unwrap_or(&start);
            out.resize(ticks(GROUND_START), last);
            let (start, keys) = ground_keys(animal);
            out.extend(drive(start, &keys, GROUND_SECONDS, true));
            out
        });
        let base = ticks(GROUND_START);
        let heads = routes.clone().map(|route| {
            route.into_iter().map(|at| {
                let forward = [at.yaw.cos(), -at.yaw.sin()];
                [
                    at.position.x + forward[0] * HEAD[0],
                    at.position.y + HEAD[1],
                    at.position.z + forward[1] * HEAD[0],
                ]
            })
        });
        let [first, second] = heads.map(Iterator::collect::<Vec<_>>);
        for ((route, (from, to)), heads) in routes.iter_mut().zip(WATCH).zip([second, first]) {
            let watched = base + ticks(from)..base + ticks(to);
            for (at, head) in route[watched.clone()].iter_mut().zip(&heads[watched]) {
                *at = at.looking_at(Some((*head).into()));
            }
        }
        routes.map(|r| Self(r.into()))
    }

    /// The committed transform at `tick`; the last one holds after the route ends.
    #[expect(clippy::cast_possible_truncation, reason = "ticks of a short route")]
    pub(super) fn at(&self, tick: u64) -> Published {
        self.0[(tick as usize).min(self.0.len() - 1)]
    }

    /// The position drawn at `tick` and fraction `alpha`.
    pub(super) fn presented(&self, tick: u64, alpha: f32) -> [f32; 3] {
        let (a, b) = (self.at(tick).position, self.at(tick + 1).position);
        (a + (b - a) * alpha).to_array()
    }
}

/// The published tick and fraction shown for scenario `seconds`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "scenario seconds are finite and not negative"
)]
pub(super) fn tick_at(seconds: f32) -> (u64, f32) {
    let ticks = f64::from(seconds.max(0.0)) * f64::from(TICK_RATE);
    (ticks.floor() as u64, (ticks - ticks.floor()) as f32)
}
