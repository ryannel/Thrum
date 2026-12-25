//! How a screen shows a world that is played ahead of the match.
//!
//! When the truth differs from a guess, the world itself is put right at once, and everything a rule reads is right
//! from then on. What the player sees goes there at its own pace: each thing that stood elsewhere keeps its place and
//! its speed on the screen, and its difference from the world dies away as a critically damped spring does. A car whose
//! driver braked slows down on the screen a moment late, and never jumps.
use std::collections::{BTreeMap, BTreeSet};

use glam::{EulerRot, Mat3, Quat, Vec2, Vec3};

use super::births::{Births, Renumbered};
use crate::{Entity, Pose2d, Pose3d, Rot3, Transform2d, Transform3d, vec3};

/// How hard the spring pulls, in radians a second. A difference is a twentieth of itself after a third of a second.
const PULL: f32 = 14.0;
/// Below this a difference is nothing: metres, or units of a 2D world, and radians.
const NOTHING: f32 = 1e-3;

/// A difference on its way to nothing, and how fast it goes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spring<V> {
    /// What it was at the tick before.
    last: V,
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
    /// Two ticks that follow each other were both put right, the first by `last` and the second by `off`.
    fn add(&mut self, last: V, off: V, rate: f32) {
        self.last = self.last + last;
        self.off = self.off + off;
        self.speed = self.speed + (off - last) * rate;
    }

    /// A picture's part of the way from one tick to the next.
    fn at(self, alpha: f32) -> V {
        self.last + (self.off - self.last) * alpha
    }

    fn pass(&mut self, dt: f32) {
        self.last = self.off;
        let fade = (-PULL * dt).exp();
        let push = self.speed + self.off * PULL;
        self.off = (self.off + push * dt) * fade;
        self.speed = (self.speed - push * (PULL * dt)) * fade;
    }

    fn rests(self) -> bool {
        self.last.size() < NOTHING
            && self.off.size() < NOTHING
            && self.speed.size() < NOTHING * PULL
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

#[derive(Default)]
pub(crate) struct Whole {
    on: bool,
    /// How far the picture is between the last two ticks.
    alpha: f32,
    /// The world's ticks a second.
    rate: f32,
    /// The newest tick the screen has had anything of.
    farthest: u64,
    /// The times the world went back, each of which began another branch of its pages.
    retaken: u64,
    /// The ticks the world stands past the match's last word.
    guessed: usize,
    before: Option<Before>,
    jumped: BTreeSet<Entity>,
    eased: BTreeMap<Entity, Eased>,
    /// Which thing is which among those that the guesses made.
    pub(crate) births: Births,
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

    #[expect(clippy::cast_precision_loss, reason = "a rate is a small number")]
    pub(crate) fn start(&mut self, tick: u64, rate: u32) {
        self.on = true;
        self.farthest = tick;
        self.rate = rate as f32;
    }

    pub(crate) fn stop(&mut self) {
        self.births.forget();
        *self = Self {
            retaken: self.retaken,
            births: std::mem::take(&mut self.births),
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

    /// Whether the screen has yet to see this tick, which it then has. Differences die away from tick to tick, so
    /// that a thing goes on from one to the next on the screen as it does in the world, for what walks by its steps.
    pub(crate) fn reaches(&mut self, tick: u64) -> bool {
        let new = tick > self.farthest;
        if new {
            self.farthest = tick;
            let dt = 1.0 / self.rate;
            self.eased.retain(|_, eased| {
                eased.flat.pass(dt);
                eased.turn.pass(dt);
                eased.place.pass(dt);
                eased.turning.pass(dt);
                !eased.rests()
            });
        }
        new
    }

    pub(crate) fn jumps(&mut self, entities: impl IntoIterator<Item = Entity>) {
        self.jumped.extend(entities);
    }

    /// The world went back to the end of the tick `after`, in `steps`, from this one, where everything stood so.
    pub(crate) fn go_back(
        &mut self,
        [after, tick]: [u64; 2],
        scene_entry: u64,
        stood: Stood,
        steps: u64,
    ) {
        self.retaken += steps;
        self.guessed = 0;
        // Two ways that part are at most twice as far from each other as the fastest thing goes on one.
        #[expect(clippy::cast_precision_loss, reason = "a bounded number of guesses")]
        let ticks = (tick - after) as f32;
        let within = 2.0 * ticks * self.farthest_step(&stood);
        self.births.play_again(after, within);
        self.before = Some(Before {
            tick,
            scene_entry,
            stood,
            jumped: std::mem::take(&mut self.jumped),
        });
    }

    /// How far the fastest thing went in the last tick.
    fn farthest_step(&self, stood: &Stood) -> f32 {
        let went = |entity: &Entity, last: Vec3, at: Vec3| {
            let jumped = self.jumped.contains(entity);
            if jumped { 0.0 } else { last.distance(at) }
        };
        let two = stood.two.iter().map(|(entity, [last, at])| {
            went(entity, flat(*last).extend(0.0), flat(*at).extend(0.0))
        });
        let three = stood.three.iter();
        let three = three.map(|(entity, [last, at])| went(entity, deep(*last), deep(*at)));
        two.chain(three).fold(0.0, f32::max)
    }

    /// What a guess made has other numbers now.
    pub(crate) fn renumber(&mut self, renumbered: &Renumbered) {
        renumbered.keys(&mut self.eased);
        if let Some(before) = &mut self.before {
            renumbered.keys(&mut before.stood.two);
            renumbered.keys(&mut before.stood.three);
            let jumped = before.jumped.iter();
            before.jumped = jumped.filter_map(|&jumped| renumbered.of(jumped)).collect();
        }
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
    pub(crate) fn arrive(&mut self, scene_entry: u64, now: &Stood) {
        let Some(before) = self.before.take() else {
            return;
        };
        if before.scene_entry != scene_entry {
            self.eased.clear();
            return;
        }
        let jumped =
            |entity: &Entity| before.jumped.contains(entity) || self.jumped.contains(entity);
        for (entity, [last, at], [new_last, new]) in both(&before.stood.two, &now.two) {
            if jumped(&entity) {
                self.eased.remove(&entity);
                continue;
            }
            if at == new && last == new_last {
                continue;
            }
            let turn = |from: Transform2d, to: Transform2d| {
                let way = (to.turn - from.turn).direction();
                way.y.float().atan2(way.x.float())
            };
            let eased = self.eased.entry(entity).or_default();
            let (last_off, off) = (flat(last) - flat(new_last), flat(at) - flat(new));
            eased.flat.add(last_off, off, self.rate);
            let (last_off, off) = (turn(new_last, last), turn(new, at));
            eased.turn.add(last_off, off, self.rate);
        }
        for (entity, [last, at], [new_last, new]) in both(&before.stood.three, &now.three) {
            if jumped(&entity) {
                self.eased.remove(&entity);
                continue;
            }
            if at == new && last == new_last {
                continue;
            }
            let eased = self.eased.entry(entity).or_default();
            let (last_off, off) = (deep(last) - deep(new_last), deep(at) - deep(new));
            eased.place.add(last_off, off, self.rate);
            let [was, was_last, is, is_last] =
                [at, last, new, new_last].map(|at| quaternion(at.rotation));
            let turning = &mut eased.turning;
            let shown = |off: Vec3, was: Quat, is: Quat| {
                (Quat::from_scaled_axis(off) * was * is.inverse()).to_scaled_axis()
            };
            turning.last = shown(turning.last, was_last, is_last);
            turning.off = shown(turning.off, was, is);
            let way = |from: Quat, to: Quat| (to * from.inverse()).to_scaled_axis();
            turning.speed += (way(was_last, was) - way(is_last, is)) * self.rate;
        }
    }

    /// What the screen shows elsewhere than the world has it.
    pub(crate) fn places(&self) -> impl Iterator<Item = Entity> + '_ {
        self.eased.keys().copied()
    }

    /// Where the screen has an entity at a tick of the world and at the tick before it.
    #[cfg(feature = "play")]
    pub(crate) fn ends(&self, entity: Entity, ends: [Transform3d; 2]) -> [Transform3d; 2] {
        let Some(eased) = self.eased.get(&entity) else {
            return ends;
        };
        let [mut last, mut now] = ends;
        for (at, off, turning) in [
            (&mut last, eased.place.last, eased.turning.last),
            (&mut now, eased.place.off, eased.turning.off),
        ] {
            let [x, y, z] = (Vec3::from_array(at.position.f32()) + off).to_array();
            at.position = vec3(x, y, z);
            if turning.length() >= NOTHING {
                at.rotation = turned(Quat::from_scaled_axis(turning) * quaternion(at.rotation));
            }
        }
        [last, now]
    }

    pub(crate) fn pose2d(&self, entity: Entity, pose: Pose2d) -> Option<Pose2d> {
        let eased = self.eased.get(&entity)?;
        let place = Vec2::from_array(pose.position) + eased.flat.at(self.alpha);
        Some(Pose2d {
            position: place.to_array(),
            turn: wrapped(pose.turn + eased.turn.at(self.alpha)),
            ..pose
        })
    }

    pub(crate) fn pose3d(&self, entity: Entity, pose: Pose3d) -> Option<Pose3d> {
        let eased = self.eased.get(&entity)?;
        let place = Vec3::from_array(pose.position) + eased.place.at(self.alpha);
        let turning = eased.turning.at(self.alpha);
        let rotation = if turning.length() < NOTHING {
            pose.rotation
        } else {
            turned(Quat::from_scaled_axis(turning) * quaternion(pose.rotation))
        };
        Some(Pose3d {
            position: place.to_array(),
            rotation,
            ..pose
        })
    }
}

fn flat(at: Transform2d) -> Vec2 {
    Vec2::new(at.position.x.float(), at.position.y.float())
}

fn deep(at: Transform3d) -> Vec3 {
    Vec3::from_array(at.position.f32())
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

fn turned(by: Quat) -> Rot3 {
    let (turn, tip, lean) = by.to_euler(EulerRot::YXZ);
    Rot3::turned([tip, turn, lean])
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
        whole.start(20, 60);
        whole.sample(0.5);
        // It was guessed to go on at 6 m/s, and it had stopped 0.9 m before.
        let stood = |last, now| Stood {
            three: vec![(entity, [at(last), at(now)])],
            ..Stood::default()
        };
        whole.go_back([10, 20], 0, stood(2.9, 3.0), 1);
        whole.arrive(0, &stood(2.1, 2.1));
        let world = Pose3d {
            position: [2.1, 0.0, 0.0],
            ..Pose3d::default()
        };
        // Halfway from the tick before, as the screen had it.
        let mut last = whole.pose3d(entity, world).unwrap().position[0];
        assert!((last - 2.95).abs() < 1e-3, "{last}");
        let mut speed = 6.0;
        for tick in 21..81 {
            assert!(whole.reaches(tick) && !whole.reaches(tick));
            for alpha in [0.0, 0.5] {
                whole.sample(alpha);
                let shown = whole.pose3d(entity, world);
                let now = shown.map_or(2.1, |pose| pose.position[0]);
                let next = (now - last) * 120.0;
                assert!(
                    (next - speed).abs() < 6.0,
                    "from {speed} to {next} m/s in one picture"
                );
                assert!((2.05..3.2).contains(&now), "{now}");
                (last, speed) = (now, next);
            }
        }
        assert!((last - 2.1).abs() < 1e-3, "{last}");
        assert_eq!(whole.places().count(), 0);
    }
}
