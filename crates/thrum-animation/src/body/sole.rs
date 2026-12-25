//! A foot that rolls over the ground it stands on.
//!
//! A foot comes down on its heel, stands flat and leaves over its ball. The lock holds whichever of
//! the two points is down, and the foot turns about that point as its clip has it turn, so the
//! ankle rises over a still ball. It keeps the way it pointed as it landed: what the clip turns it
//! about the up axis, and what the body turns meanwhile, does not reach it.
use super::{Body, Decay, GroundHit, Pose, Quat, Shared, Vec3, ground};
use crate::Locomotion;
use glam::Mat4;

/// A point that lands a little over the ground, as a clip's may, comes down over this many seconds,
/// and over more the higher it is: the seconds for each metre, and the most.
const SINK_SECONDS: (f32, f32, f32) = (0.06, 0.6, 0.14);
/// A foot this near the ground is down on it, in metres at unit scale.
pub(super) const DOWN: f32 = 0.01;
/// A foot goes over to its other point once that is this much lower, in metres at unit scale.
const TIPS: f32 = 0.002;
/// Ground this near a point of a foot is what it stands on, in metres at unit scale.
pub(super) const MEETS: f32 = 0.02;

/// The toes reach this far past the ball, as a share of the way from the heel to it.
const TOES: f32 = 0.45;
/// A foot that lands across the edge of a step moves up to this far along itself to stand better,
/// as a share of the same.
const SHIFTS: f32 = 0.6;
/// Its ball is this far past the edge then, or its toes this far before it, as shares of the same.
const PAST: f32 = 0.2;
const BEFORE: f32 = 0.05;
/// How much of it is on a step that it goes down from.
const HANGS: f32 = 0.55;

/// Where a swinging foot is going to land.
#[derive(Clone, Copy, Debug)]
pub(super) struct Landing {
    /// Where the clip has the ankle land, over the world's floor.
    pub(super) clip: Vec3,
    /// How far from there it lands, to stand well on the ground's steps.
    pub(super) shift: Vec3,
    /// The ankle's height there.
    pub(super) height: f32,
}

/// How a clip has one foot about its ankle.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Rolled {
    /// Its turn in the model's axes, before the body leans or turns its hips.
    turn: Quat,
    /// Where its heel and ball are from its ankle, in its own axes and the model's lengths.
    points: [Vec3; 2],
}

/// The ground under the whole of a foot.
#[derive(Clone, Copy, Debug)]
pub(super) struct Floor {
    /// The plane the foot stands on, as high as it is under the ankle.
    pub(super) hit: GroundHit,
    /// Whether that is under the heel, and whether under the ball. The other is over an edge.
    pub(super) bears: [bool; 2],
}

impl Floor {
    pub(super) fn whole(hit: GroundHit) -> Self {
        Self {
            hit,
            bears: [true; 2],
        }
    }
}

impl Body {
    /// How high `leg`'s joint lands on `floor` in loop `playing`. A clip comes down on one point
    /// with the other still up, and where only that other has ground under it, it lands on that.
    pub(super) fn stands(
        &self,
        locomotion: &Locomotion,
        playing: usize,
        leg: usize,
        floor: &Floor,
    ) -> f32 {
        let up = locomotion.strike(playing, leg);
        let spare = match floor.bears {
            [false, true] => up.max(0.0),
            [true, false] => (-up).max(0.0),
            _ => 0.0,
        };
        self.joint_over(locomotion, leg, floor.hit) - spare * self.scale
    }

    /// How far along itself `leg`'s foot, about to land with its ankle over `place`, has to move so
    /// that it neither tips off the edge of a step nor has its toes in one.
    pub(super) fn shift(
        &self,
        locomotion: &Locomotion,
        leg: usize,
        (place, turned): (Vec3, Quat),
        top: f32,
        ground: &Shared,
    ) -> Vec3 {
        let Some(points) = locomotion.sole(leg) else {
            return Vec3::ZERO;
        };
        let [heel, ball] = points.map(|point| place + turned * (point * self.scale));
        let along = (ball - heel).with_y(0.0);
        let long = along.length();
        if long < 1e-3 * self.scale {
            return Vec3::ZERO;
        }
        let along = along / long;
        // Shares of the way from the heel to the ball.
        let height = |share: f32| {
            let at = heel + along * (long * share);
            ground.probe(at.x, at.z, top).map(|hit| hit.height)
        };
        let steep = |from: f32, to: f32, share: f32| {
            (to - from).abs() > ground::FOOT_TILT_LIMIT.tan() * share * long
        };
        let (Some(back), Some(middle), Some(front)) =
            (height(0.0), height(1.0), height(1.0 + TOES))
        else {
            return Vec3::ZERO;
        };
        let (mut near, mut far) = if steep(back, middle, 1.0) {
            ((0.0, back), (1.0, middle))
        } else if front > middle && steep(middle, front, TOES) {
            ((1.0, middle), (1.0 + TOES, front))
        } else {
            return Vec3::ZERO;
        };
        let rises = far.1 > near.1;
        for _ in 0..4 {
            let share = f32::midpoint(near.0, far.0);
            let Some(there) = height(share) else { break };
            if (there - near.1).abs() < (there - far.1).abs() {
                near = (share, there);
            } else {
                far = (share, there);
            }
        }
        let edge = f32::midpoint(near.0, far.0);
        let (ahead, behind) = if rises {
            (edge + PAST - 1.0, 1.0 + TOES + BEFORE - edge)
        } else {
            (edge + BEFORE, HANGS - edge)
        };
        if ahead <= 0.0 || behind <= 0.0 {
            return Vec3::ZERO;
        }
        let share = if ahead <= behind { ahead } else { -behind };
        along * (long * share.clamp(-SHIFTS, SHIFTS))
    }

    /// The ground under the whole of `leg`'s foot whose ankle is over `place` on a body turned by
    /// `turned`: as high as it is under the ankle, and leant from the heel to the ball. Where one
    /// of them is a step higher than the other, the foot is level on that one and the other is
    /// over an edge. A foot that is its joint has the ground under that.
    pub(super) fn under(
        &self,
        locomotion: &Locomotion,
        leg: usize,
        (place, turned): (Vec3, Quat),
        top: f32,
        ground: &Shared,
    ) -> Option<Floor> {
        let probe = |at: Vec3| ground.probe(at.x, at.z, top);
        let Some(points) = locomotion.sole(leg) else {
            return probe(place).map(Floor::whole);
        };
        let [heel, ball] = points.map(|point| place + turned * (point * self.scale));
        let along = (ball - heel).with_y(0.0);
        let long = along.length();
        if long < 1e-3 * self.scale {
            return probe(heel).map(Floor::whole);
        }
        let step = |hit: GroundHit, bears| Floor {
            hit: GroundHit {
                normal: Vec3::Y,
                ..hit
            },
            bears,
        };
        let (low, high) = match (probe(heel), probe(ball)) {
            (Some(heel), Some(ball)) => (heel, ball),
            (one, other) => {
                let bears = [one.is_some(), other.is_some()];
                return one.or(other).map(|hit| step(hit, bears));
            }
        };
        let along = along / long;
        let slope = (high.height - low.height) / long;
        if slope.abs() > ground::FOOT_TILT_LIMIT.tan() {
            return Some(if slope > 0.0 {
                step(high, [false, true])
            } else {
                step(low, [true, false])
            });
        }
        let side = along.cross(Vec3::Y);
        let across = |hit: GroundHit| hit.normal.dot(side) / hit.normal.y.max(0.2);
        let across = f32::midpoint(across(low), across(high));
        Some(Floor::whole(GroundHit {
            height: low.height + slope * (place - heel).dot(along),
            normal: (Vec3::Y - along * slope + side * across).normalize(),
        }))
    }
}

impl Body {
    /// Whether the point of a held foot that is over an edge has swung down and back into the side of
    /// what the other one stands on, as it does behind a body that goes over the edge at a run.
    pub(super) fn digs(&self, plant: Option<&Plant>, ankle: (Vec3, Quat), rolled: &Rolled) -> bool {
        let Some(plant) = plant.filter(|plant| !plant.bears[1 - plant.point]) else {
            return false;
        };
        let at = rolled.points[1 - plant.point] * self.scale;
        let over = self.clearance(ankle.0 + ankle.1 * at);
        over.is_some_and(|over| over < -MEETS * self.scale)
    }
}

/// The heel and the ball of `leg`'s foot in `pose`, in model space: the ankle twice for a set whose
/// feet are their joints.
pub(crate) fn points(locomotion: &Locomotion, leg: usize, pose: &Pose) -> [Vec3; 2] {
    let foot = locomotion.set().legs()[leg].foot() as usize;
    let Some(sole) = locomotion.set().soles().get(leg) else {
        return [pose.model_position(foot); 2];
    };
    [
        pose.model[foot].transform_point3(Vec3::from(sole.heel)),
        pose.model[sole.toe_joint as usize].transform_point3(Vec3::from(sole.ball)),
    ]
}

impl Rolled {
    /// The foot of `leg` in `pose`, whose body is turned by `turned` from how its clip has it.
    pub(super) fn of(locomotion: &Locomotion, leg: usize, pose: &Pose, turned: Quat) -> Self {
        let foot = locomotion.set().legs()[leg].foot() as usize;
        let (ankle, shown) = (pose.model_position(foot), pose.model_rotation(foot));
        let points = points(locomotion, leg, pose);
        Self {
            turn: turned.inverse() * shown,
            points: points.map(|point| shown.inverse() * (point - ankle)),
        }
    }

    /// How far a foot whose ankle is at `ankle` in the model, turned so, has to rise for neither
    /// point to be in the ground, which is at `floor` under the ankle with this normal.
    pub(super) fn sunk(
        &self,
        ankle: (Vec3, Quat),
        (floor, normal): (f32, Vec3),
        bears: [bool; 2],
    ) -> f32 {
        let place = ankle.0.with_y(floor);
        let depths = self.points.map(|point| {
            let at = ankle.0 + ankle.1 * point;
            height(at, place, normal) - at.y
        });
        let borne = depths.into_iter().zip(bears).filter(|(_, bears)| *bears);
        borne.map(|(depth, _)| depth).fold(0.0, f32::max)
    }
}

/// The ground a foot stands on: a place on it and its normal, and what it belongs to.
#[derive(Clone, Copy, Debug)]
pub(super) struct Under {
    pub(super) place: Vec3,
    pub(super) normal: Vec3,
    /// Whether it is under the heel, and whether under the ball.
    pub(super) bears: [bool; 2],
}

/// A foot held by one of its points.
#[derive(Clone, Copy, Debug)]
pub(super) struct Plant {
    /// Which point is down: the heel or the ball.
    pub(super) point: usize,
    /// Where on the ground.
    anchor: Vec3,
    pub(super) normal: Vec3,
    bears: [bool; 2],
    /// What the ground belongs to.
    pub(super) on: u64,
    /// The foot's turn in the world is this, how it has rolled since it landed and `start`.
    frame: Quat,
    start: Quat,
    /// How far over the ground the point is since it landed.
    sink: Decay,
    since: u64,
}

/// `turn` without the part of it about the up axis.
fn upright(turn: Quat) -> Quat {
    let twist = Quat::from_xyzw(0.0, turn.y, 0.0, turn.w);
    if twist.length_squared() < 1e-9 {
        return turn;
    }
    turn * twist.normalize().inverse()
}

/// How high the ground through `place` is at `at`.
fn height(at: Vec3, place: Vec3, normal: Vec3) -> f32 {
    let away = (at - place).with_y(0.0);
    place.y - away.dot(normal) / normal.y.max(0.2)
}

impl Plant {
    /// The lock of a foot whose ankle is at `ankle` in the world as `rolled` has it, on the lower of
    /// its points.
    pub(super) fn new(
        ankle: (Vec3, Quat),
        rolled: &Rolled,
        under: Under,
        scale: f32,
        tick: u64,
    ) -> Self {
        let points = rolled.points.map(|at| ankle.0 + ankle.1 * (at * scale));
        let over = points.map(|at| at.y - height(at, under.place, under.normal));
        let point = match under.bears {
            [true, false] => 0,
            [false, true] => 1,
            _ => usize::from(over[1] < over[0]),
        };
        let at = points[point];
        let mut plant = Self {
            point,
            anchor: under.place,
            normal: under.normal,
            bears: under.bears,
            on: 0,
            frame: (ankle.1 * rolled.turn.inverse()).normalize(),
            start: rolled.turn,
            sink: Decay::default(),
            since: tick,
        };
        plant.anchor = at.with_y(plant.height(at));
        plant.sink = Self::sink(at.y - plant.anchor.y, 0.0, scale);
        plant
    }

    fn sink(over: f32, rate: f32, scale: f32) -> Decay {
        let (least, each, most) = SINK_SECONDS;
        let over = over.max(0.0);
        let seconds = (least + each * over / scale).min(most);
        // No faster than it can stop, and never up again.
        let rate = rate.clamp(-3.0 * over / seconds, 0.0);
        Decay::new(Vec3::Y * over, Vec3::Y * rate, seconds)
    }

    /// Come down from `over` metres above where it landed, rising at `rate` as it does.
    pub(super) fn sinks(&mut self, (over, rate): (f32, f32), scale: f32) {
        let over = self.sink.at(0.0).y + over.max(0.0);
        self.sink = Self::sink(over, rate, scale);
    }

    /// How far it still is over where it stands.
    pub(super) fn over(&self, seconds: f32) -> f32 {
        self.sink.at(seconds).y.max(0.0)
    }

    /// How high the ground it stands on is at `at`.
    pub(super) fn height(&self, at: Vec3) -> f32 {
        height(at, self.anchor, self.normal)
    }

    /// Where the ankle is, and how it is turned, `seconds` after the point came down.
    pub(super) fn at(&self, rolled: &Rolled, seconds: f32, scale: f32) -> (Vec3, Quat) {
        let turn = self.frame * upright(rolled.turn * self.start.inverse()) * self.start;
        let turn = turn.normalize();
        let point = self.anchor + Vec3::Y * self.over(seconds);
        let ankle = point - turn * (rolled.points[self.point] * scale);
        // Neither point goes into the ground.
        let other = ankle + turn * (rolled.points[1 - self.point] * scale);
        let under = if self.bears[1 - self.point] {
            (self.height(other) - other.y).max(0.0)
        } else {
            0.0
        };
        (ankle + Vec3::Y * under, turn)
    }

    /// The same foot on its other point, once the clip has tipped it over to that.
    pub(super) fn tipped(
        &self,
        ankle: (Vec3, Quat),
        rolled: &Rolled,
        (seconds, dt): (f32, f32),
        scale: f32,
        tick: u64,
    ) -> Option<Self> {
        if !self.bears[1 - self.point] {
            return None;
        }
        let points = rolled.points.map(|at| ankle.0 + ankle.1 * (at * scale));
        let over = points.map(|at| at.y - self.height(at));
        (over[1 - self.point] < over[self.point] - TIPS * scale).then(|| {
            let under = Under {
                place: self.anchor,
                normal: self.normal,
                bears: self.bears,
            };
            let mut next = Self::new(ankle, rolled, under, scale, tick);
            next.on = self.on;
            next.sinks(
                (0.0, (self.over(seconds) - self.over(seconds - dt)) / dt),
                scale,
            );
            next
        })
    }

    /// Whether neither point is over an edge.
    pub(super) fn whole(&self) -> bool {
        self.bears == [true; 2]
    }

    pub(super) fn since(&self) -> u64 {
        self.since
    }

    /// Where the point that is down stands.
    pub(super) fn anchor(&self) -> Vec3 {
        self.anchor
    }

    /// Move with the ground.
    pub(super) fn ride(&mut self, by: &Mat4) {
        let turn = Quat::from_mat4(by).normalize();
        self.anchor = by.transform_point3(self.anchor);
        self.normal = turn * self.normal;
        self.frame = turn * self.frame;
    }
}
