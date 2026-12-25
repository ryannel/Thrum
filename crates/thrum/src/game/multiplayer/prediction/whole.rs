//! How a screen shows a world that is played ahead of the match.
//!
//! When the truth differs from a guess, the world itself is put right at once, and everything a rule reads is right
//! from then on. What the player sees goes there at its own pace: each thing that stood elsewhere keeps its place and
//! its speed on the screen, and its difference from the world dies away as a critically damped spring does. A car whose
//! driver braked slows down on the screen a moment late, and never jumps.
use std::collections::{BTreeMap, BTreeSet};

use glam::{EulerRot, Mat3, Quat, Vec2, Vec3};

use crate::{Entity, Pose2d, Pose3d, Rot3, Transform2d, Transform3d, vec3};

/// How hard the spring pulls, in radians a second. A difference is a twentieth of itself after a third of a second.
const PULL: f32 = 14.0;
/// Below this a difference is nothing: metres, or units of a 2D world, and radians.
const NOTHING: f32 = 1e-3;

/// A difference on its way to nothing, and how fast it goes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spring<V> {
    off: V,
    speed: V,
}

trait Difference:
    Copy
    + std::ops::Add<Output = Self>
    + std::ops::Sub<Output = Self>
    + std::ops::Mul<f32, Output = Self>
{
    fn size(self) -> f32;
}

impl Difference for f32 {
    fn size(self) -> f32 {
        self.abs()
    }
}

impl Difference for Vec2 {
    fn size(self) -> f32 {
        self.length()
    }
}

impl Difference for Vec3 {
    fn size(self) -> f32 {
        self.length()
    }
}

impl<V: Difference> Spring<V> {
    fn add(&mut self, off: V, speed: V) {
        self.off = self.off + off;
        self.speed = self.speed + speed;
    }

    fn pass(&mut self, dt: f32) {
        let fade = (-PULL * dt).exp();
        let push = self.speed + self.off * PULL;
        self.off = (self.off + push * dt) * fade;
        self.speed = (self.speed - push * (PULL * dt)) * fade;
    }

    fn rests(self) -> bool {
        self.off.size() < NOTHING && self.speed.size() < NOTHING * PULL
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Eased {
    flat: Spring<Vec2>,
    turn: Spring<f32>,
    place: Spring<Vec3>,
    turning: Spring<Vec3>,
}

impl Eased {
    fn rests(&self) -> bool {
        self.flat.rests() && self.turn.rests() && self.place.rests() && self.turning.rests()
    }
}

/// Where things stood at two ticks that follow each other, the older first.
#[derive(Default)]
pub(crate) struct Stood {
    pub(crate) two: Vec<(Entity, [Transform2d; 2])>,
    pub(crate) three: Vec<(Entity, [Transform3d; 2])>,
}

/// The newest tick as it was guessed, for as long as it takes to play it again.
pub(crate) struct Before {
    pub(crate) tick: u64,
    pub(crate) scene_entry: u64,
    pub(crate) stood: Stood,
    /// What went to another place at once in the guesses taken back.
    jumped: BTreeSet<Entity>,
}

/// The world as it was guessed and as it turned out to be, at one tick.
struct Arrival {
    before: Stood,
    now: Stood,
    jumped: BTreeSet<Entity>,
    rate: u32,
}

#[derive(Default)]
pub(crate) struct Whole {
    on: bool,
    /// How far the picture is between the last two ticks.
    alpha: f32,
    /// The newest tick the screen has had anything of.
    farthest: u64,
    /// The times the world went back, each of which began another branch of its pages.
    retaken: u64,
    /// The ticks the world stands past the match's last word.
    guessed: usize,
    before: Option<Before>,
    jumped: BTreeSet<Entity>,
    eased: BTreeMap<Entity, Eased>,
    /// What was put right since the last picture, which no time has passed for.
    arrivals: Vec<Arrival>,
    /// How often each thing was put right, for what walks by its own steps.
    corrections: BTreeMap<Entity, u64>,
    /// The furthest anything was put right since this was last read, in metres.
    pub(crate) furthest: f32,
}

impl Whole {
    pub(crate) const fn on(&self) -> bool {
        self.on
    }

    pub(crate) const fn alpha(&self) -> f32 {
        self.alpha
    }

    pub(crate) const fn retaken(&self) -> u64 {
        self.retaken
    }

    pub(crate) fn start(&mut self, tick: u64) {
        self.on = true;
        self.farthest = tick;
    }

    pub(crate) fn stop(&mut self) {
        *self = Self {
            retaken: self.retaken,
            ..Self::default()
        };
    }

    pub(crate) const fn guessed(&self) -> usize {
        self.guessed
    }

    /// One guess more.
    pub(crate) fn guesses(&mut self) {
        self.guessed += 1;
    }

    /// The oldest guess is the match's own word.
    pub(crate) fn keeps(&mut self) {
        self.guessed -= 1;
    }

    pub(crate) fn sample(&mut self, alpha: f32) {
        self.alpha = alpha;
    }

    /// Whether the screen has yet to see this tick, which it then has.
    pub(crate) fn reaches(&mut self, tick: u64) -> bool {
        let new = tick > self.farthest;
        self.farthest = self.farthest.max(tick);
        new
    }

    pub(crate) fn jumps(&mut self, entities: impl IntoIterator<Item = Entity>) {
        self.jumped.extend(entities);
    }

    /// The world went back `steps` times from this tick, where everything stood so.
    pub(crate) fn go_back(&mut self, tick: u64, scene_entry: u64, stood: Stood, steps: u64) {
        self.retaken += steps;
        self.guessed = 0;
        self.before = Some(Before {
            tick,
            scene_entry,
            stood,
            jumped: std::mem::take(&mut self.jumped),
        });
    }

    /// One more branch of pages, for a guess that was undone.
    pub(crate) fn undid(&mut self) {
        self.retaken += 1;
    }

    /// The tick the world stood at before it went back, while it is not there again.
    pub(crate) fn waits_for(&self) -> Option<u64> {
        self.before.as_ref().map(|before| before.tick)
    }

    /// The world is back at the tick it went back from. Everything that stands elsewhere now goes there from
    /// where the screen has it.
    pub(crate) fn arrive(&mut self, scene_entry: u64, rate: u32, now: Stood) {
        let Some(mut before) = self.before.take() else {
            return;
        };
        if before.scene_entry != scene_entry {
            self.eased.clear();
            self.arrivals.clear();
            return;
        }
        before.jumped.extend(&self.jumped);
        self.arrivals.push(Arrival {
            before: before.stood,
            now,
            jumped: before.jumped,
            rate,
        });
    }

    fn put_right(&mut self, arrival: &Arrival) {
        let Arrival { before, now, .. } = arrival;
        #[expect(clippy::cast_precision_loss, reason = "a rate is a small number")]
        let rate = arrival.rate as f32;
        for (entity, [last, at], [new_last, new]) in both(&before.two, &now.two) {
            if arrival.jumped.contains(&entity) {
                self.eased.remove(&entity);
                continue;
            }
            if at == new && last == new_last {
                continue;
            }
            let place = |at: Transform2d| Vec2::new(at.position.x.float(), at.position.y.float());
            let turn = |from: Transform2d, to: Transform2d| {
                let way = (to.turn - from.turn).direction();
                way.y.float().atan2(way.x.float())
            };
            let off = place(at) - place(new);
            let speed = (place(at) - place(last)) - (place(new) - place(new_last));
            let eased = self.eased.entry(entity).or_default();
            eased.flat.add(off, speed * rate);
            eased
                .turn
                .add(turn(new, at), (turn(last, at) - turn(new_last, new)) * rate);
            *self.corrections.entry(entity).or_default() += 1;
            self.furthest = self.furthest.max(off.length());
        }
        for (entity, [last, at], [new_last, new]) in both(&before.three, &now.three) {
            if arrival.jumped.contains(&entity) {
                self.eased.remove(&entity);
                continue;
            }
            if at == new && last == new_last {
                continue;
            }
            let place = |at: Transform3d| Vec3::from_array(at.position.f32());
            let off = place(at) - place(new);
            let speed = (place(at) - place(last)) - (place(new) - place(new_last));
            let [was, was_last, is, is_last] =
                [at, last, new, new_last].map(|at| quaternion(at.rotation));
            let eased = self.eased.entry(entity).or_default();
            eased.place.add(off, speed * rate);
            let shown = Quat::from_scaled_axis(eased.turning.off) * was;
            eased.turning.off = (shown * is.inverse()).to_scaled_axis();
            let way = |from: Quat, to: Quat| (to * from.inverse()).to_scaled_axis();
            eased.turning.speed += (way(was_last, was) - way(is_last, is)) * rate;
            *self.corrections.entry(entity).or_default() += 1;
            self.furthest = self.furthest.max(off.length());
        }
    }

    /// Time goes by on the screen, for what it has seen.
    pub(crate) fn draw(&mut self, dt: f32) {
        self.eased.retain(|_, eased| {
            eased.flat.pass(dt);
            eased.turn.pass(dt);
            eased.place.pass(dt);
            eased.turning.pass(dt);
            !eased.rests()
        });
        for arrival in std::mem::take(&mut self.arrivals) {
            self.put_right(&arrival);
        }
    }

    /// What the screen shows elsewhere than the world has it.
    pub(crate) fn places(&self) -> impl Iterator<Item = Entity> + '_ {
        self.eased.keys().copied()
    }

    pub(crate) fn corrections(&self, entity: Entity) -> u64 {
        self.corrections.get(&entity).copied().unwrap_or(0)
    }

    pub(crate) fn pose2d(&self, entity: Entity, pose: Pose2d) -> Option<Pose2d> {
        let eased = self.eased.get(&entity)?;
        let place = Vec2::from_array(pose.position) + eased.flat.off;
        Some(Pose2d {
            position: place.to_array(),
            turn: wrapped(pose.turn + eased.turn.off),
            ..pose
        })
    }

    pub(crate) fn pose3d(&self, entity: Entity, pose: Pose3d) -> Option<Pose3d> {
        let eased = self.eased.get(&entity)?;
        let place = Vec3::from_array(pose.position) + eased.place.off;
        let rotation = if eased.turning.off.length() < NOTHING {
            pose.rotation
        } else {
            let by = Quat::from_scaled_axis(eased.turning.off);
            let (turn, tip, lean) = (by * quaternion(pose.rotation)).to_euler(EulerRot::YXZ);
            Rot3::turned([tip, turn, lean])
        };
        Some(Pose3d {
            position: place.to_array(),
            rotation,
            ..pose
        })
    }
}

/// What stands in both, with where it stood in each.
fn both<'a, T: Copy>(
    before: &'a [(Entity, [T; 2])],
    now: &'a [(Entity, [T; 2])],
) -> impl Iterator<Item = (Entity, [T; 2], [T; 2])> + 'a {
    before.iter().filter_map(|&(entity, stood)| {
        let index = now.binary_search_by_key(&entity, |row| row.0).ok()?;
        Some((entity, stood, now[index].1))
    })
}

fn wrapped(turn: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (turn + PI).rem_euclid(TAU) - PI
}

fn quaternion(rotation: Rot3) -> Quat {
    let axis = |x, y, z| Vec3::from_array(rotation.rotate(vec3(x, y, z)).f32());
    Quat::from_mat3(&Mat3::from_cols(
        axis(1, 0, 0),
        axis(0, 1, 0),
        axis(0, 0, 1),
    ))
    .normalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A thing that is put right keeps its place and its speed on the screen, then goes where the world has it.
    #[test]
    fn what_is_put_right_neither_jumps_nor_jerks() {
        let entity = Entity(7);
        let at = |x: f32| Transform3d::at(crate::Num::from(x), 0, 0);
        let mut whole = Whole::default();
        whole.start(20);
        // It was guessed to go on at 6 m/s, and it had stopped 0.9 m before.
        let stood = |last, now| Stood {
            three: vec![(entity, [at(last), at(now)])],
            ..Stood::default()
        };
        whole.go_back(20, 0, stood(2.9, 3.0), 1);
        whole.arrive(0, 60, stood(2.1, 2.1));
        whole.draw(1.0 / 60.0);
        let world = Pose3d {
            position: [2.1, 0.0, 0.0],
            ..Pose3d::default()
        };
        let mut last = whole.pose3d(entity, world).unwrap().position[0];
        assert!((last - 3.0).abs() < 1e-3, "{last}");
        let mut speed = 6.0;
        for _ in 0..120 {
            whole.draw(1.0 / 120.0);
            let now = whole
                .pose3d(entity, world)
                .map_or(2.1, |pose| pose.position[0]);
            let next = (now - last) * 120.0;
            assert!(
                (next - speed).abs() < 3.0,
                "from {speed} to {next} m/s in one picture"
            );
            assert!((2.05..3.2).contains(&now), "{now}");
            (last, speed) = (now, next);
        }
        assert!((last - 2.1).abs() < 1e-3, "{last}");
        assert_eq!(whole.places().count(), 0);
    }
}
