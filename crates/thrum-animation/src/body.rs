//! One animated body: what it plays, advanced once for each published tick, and its pose at a
//! presentation fraction between the last two.
use std::sync::Arc;

mod air;
mod settle;
mod sole;
mod stride;

use glam::{Mat4, Quat, Vec3};
use thrum_asset::animation::{LoopRole, MAX_FEET};

pub(crate) use sole::points as soles;

use crate::ground::{self, GroundHit, Shared};
use crate::inertial::{Decay, LONGEST_TRANSITION_SECONDS, TRANSITION_SECONDS, Transition};
use crate::{
    Ground, Locomotion, ONCE_END, Pose, Published, Support, leg, look, sample::sample, wrap,
};

/// Above this share of a gait's band edge, the faster gait takes over; below the same share
/// under the slower edge, the slower one does. The gap keeps a speed held on an edge from
/// changing gait back and forth.
pub const HYSTERESIS: f32 = 0.08;
/// A standing body starts its slowest gait above this share of that gait's slowest speed, and
/// stops below half of it.
pub const START_SHARE: f32 = 0.5;
/// A standing body turns on the spot above this turn rate, in radians per second, and stops
/// turning below a third of it.
pub const TURN_START: f32 = 0.15;
/// Seconds of turn rate a turn's bend reaches for, before each joint's share and limit.
pub const BEND_SECONDS: f32 = 0.45;
/// The body's bend and lean approach their targets with this half-life, in seconds.
pub const SETTLE_HALF_LIFE: f32 = 0.12;
/// The speed and turn rate a gait is chosen by follow the achieved ones with this half-life,
/// in seconds, so one blocked tick does not stop a gait. A phase always advances by exactly what
/// the tick achieved.
pub const PACE_HALF_LIFE: f32 = 0.08;
/// The same for a body halted out of a run: its gait's clock stands still with it, so a leg
/// caught in mid-swing would hang there for as long as the pace took to fall.
const HALT_HALF_LIFE: f32 = 0.03;
/// Share of the lean that balances a turn's centripetal pull.
pub const LEAN_SHARE: f32 = 0.6;
/// Largest lean, in radians.
pub const MAX_LEAN: f32 = 0.22;
/// The part of a tick over which a change measures the rates it carries.
const RATE_SHARE: f32 = 0.1;
/// A released foot eases from where it was held to its swing over this many seconds.
pub const RELEASE_SECONDS: f32 = 0.12;
/// A held foot releases when its leg would reach past this share of its length, or past what the
/// clip itself reaches on that tick if that is further, up to the leg's full length.
pub const OVERREACH_SHARE: f32 = 0.995;
/// How far past that a hold may be, as a share of the leg's length, before it counts: a clip that
/// stands on straight legs otherwise trips it on rounding and its feet step in place.
pub const OVERREACH_SLACK: f32 = 0.01;
/// A held foot also steps when the body has turned this share of the leg's length sideways off it,
/// once every other foot is down: a gait slowed to little more than a turn on the spot takes too
/// few steps of its own, and the leg would splay out to its full length first.
const ASIDE_SHARE: f32 = 0.15;
/// A foot that overreaches while its contact is down steps back under its leg over this many
/// seconds, and lands where its clip has it.
pub const STEP_SECONDS: f32 = 0.2;
/// How high an overreaching foot is lifted midway through its step, in metres at unit scale.
pub const STEP_HEIGHT: f32 = 0.03;
/// How high a foot steps that a change of gait finds on the ground partway through its swing, in
/// metres at unit scale.
const FIRST_STEP_HEIGHT: f32 = 0.05;
/// How soon a stepping foot is at its height, in seconds.
const RISE_SECONDS: f32 = 0.05;
/// The most of a swing a foot takes to rise: a fast gait's hoof covers ground from its first tick.
const RISE_SHARE: f32 = 0.2;
/// The last part of a step over which the foot comes down.
const FALL_SHARE: f32 = 0.45;
/// The least time such a step takes, in seconds: a foot whose landing is nearer than this still steps
/// there, and lands that much late.
const SHORTEST_STEP_SECONDS: f32 = 0.16;
/// A lifting foot further than this from where its clip has it steps back to its clip rather than
/// skimming there, in metres at unit scale: a change of gait left it held where the old gait landed it.
const STRAY_FOOT: f32 = 0.02;
/// How far a stray foot has to go for its step to be [`FIRST_STEP_HEIGHT`] high, in metres at unit scale.
const FULL_STEP: f32 = 0.10;
/// How much longer than at the gait's own speed a standing body's first step takes.
const SETTING_OFF: f32 = 1.7;
/// The shortest time a change's difference takes to leave a leg that is about to land, in seconds.
const SHORTEST_LEG_SECONDS: f32 = 0.1;
/// A leg caught in the air as a body stops comes down within this many seconds, however far it
/// has to come: the rest of the body may take longer. Of two legs only, as the settling step is.
const GATHER_SECONDS: f32 = 0.3;
/// A foot waiting after a change of loop lands, while its contact is down, once it is drawn this
/// close above the height its loop gives it, in metres at unit scale.
pub const LAND_HEIGHT: f32 = 5e-3;

/// A body in the air draws its feet up by this share of the leg's length.
const TUCK_SHARE: f32 = 0.24;
/// Legs draw up and reach down again with this half-life, in seconds.
const TUCK_HALF_LIFE: f32 = 0.05;
/// A falling body's legs reach for the ground this long before it lands, in seconds.
const REACH_SECONDS: f32 = 0.16;
/// How far a tucked foot's toes point down, in radians.
const TUCK_POINT: f32 = 0.5;
/// The hips give under a landing and rise again with this half-life, in seconds.
const DIP_HALF_LIFE: f32 = 0.075;
/// The fastest fall the hips give more for, in metres a second at unit scale.
const HARDEST_LANDING: f32 = 9.0;

/// Ground further under a body than this share of its legs' length is not its feet's.
const DEEPEST: f32 = 0.5;

/// The ground a swinging foot was going to land on still stands for a landing this near it, in
/// metres at unit scale.
const SAME_LANDING: f32 = 0.04;

const GRAVITY: f32 = 9.81;

/// What one presentation sample cost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PoseReport {
    /// Locomotion poses evaluated: one for every sample, whatever is changing.
    pub locomotion_poses: u32,
    /// Legs solved to a held or releasing foot, or to the ground under a swinging one.
    pub legs_solved: u32,
    /// Ground queries made while bringing the body to the sample's tick.
    pub ground_queries: u32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Damped {
    value: f32,
    rate: f32,
}

impl Damped {
    /// A critically damped spring's exact step towards `goal` (Holden, "Spring-It-On", 2021).
    fn step(self, goal: f32, dt: f32, half_life: f32) -> Self {
        let y = 2.0 * std::f32::consts::LN_2 / half_life;
        let j0 = self.value - goal;
        let j1 = self.rate + j0 * y;
        let e = (-y * dt).exp();
        Self {
            value: e * (j0 + j1 * dt) + goal,
            rate: e * (self.rate - j1 * y * dt),
        }
    }
}

/// A foot easing from where it was held back to its clip.
#[derive(Clone, Copy, Debug)]
struct Release {
    /// Tick the foot was let go at.
    start: u64,
    /// Its position's offset from the clip's foot, decaying with the rate it had.
    offset: Decay,
    /// Its rotation's offset from the clip's foot.
    turn: Quat,
    /// How long the ease takes.
    seconds: f32,
    /// How high the foot is lifted midway: none for a foot lifting at the end of its contact, a
    /// short step for one that overreached while its contact is down.
    lift: f32,
}

impl Release {
    /// The offset from the clip's foot `since` seconds after the start, and the share of the
    /// rotation's offset left, or none once the ease is over.
    fn at(&self, since: f32) -> Option<(Vec3, f32)> {
        let u = since / self.seconds;
        (u < 1.0).then(|| {
            (
                self.offset.at(since) + Vec3::Y * self.arc(since),
                1.0 - smooth(u),
            )
        })
    }

    /// How far the foot is lifted `since` seconds after the start: from rest and back to it, so
    /// neither end jerks.
    fn arc(&self, since: f32) -> f32 {
        let rest = 1.0 - since / self.seconds;
        self.lift * rise(since, self.seconds) * smooth(rest / FALL_SHARE)
    }

    /// Whether this is a step that has not landed yet.
    fn stepping(&self, since: f32) -> bool {
        self.lift > 0.0 && since < self.seconds
    }
}

/// The share of its lift a stepping foot has risen by `since` seconds into it, taking `seconds` at most: up at
/// once, since the change it covers moves the foot most at first.
fn rise(since: f32, seconds: f32) -> f32 {
    smooth(since / RISE_SECONDS.min(seconds))
}

/// The least height a swinging foot keeps over the floor, from none to `lift` and back.
#[derive(Clone, Copy, Debug)]
struct Arch {
    start: u64,
    /// How long the step takes at the pace it starts at.
    seconds: f32,
    /// The part of the cycle left to the foot's landing at the start: the arch comes down as the gait
    /// does, however the body's speed changes. None for a foot whose landing was too near for a step,
    /// which takes its `seconds` and lands that much late.
    swing: Option<f32>,
    lift: f32,
}

impl Arch {
    /// The height `since` seconds after the start, `left` of a cycle before the foot's landing.
    fn at(&self, since: f32, left: f32) -> f32 {
        let rest = self
            .swing
            .map_or(1.0 - since / self.seconds, |swing| left / swing);
        self.lift * rise(since, RISE_SHARE * self.seconds) * smooth(rest / FALL_SHARE)
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Foot {
    /// Held at this world position and rotation.
    held: Option<(Vec3, Quat)>,
    /// How a foot with a heel and a ball is held: `held` is where that has its ankle at the tick.
    plant: Option<sole::Plant>,
    /// Where a figure's swinging foot was last going to land.
    lands: Option<sole::Landing>,
    /// Releasing since this tick from the held position and rotation, as offsets from the clip's:
    /// the position's offset decays with the rate it had, so a lifting foot starts from rest.
    release: Option<Release>,
    /// The least height of a foot a change of gait finds partway through its swing: the change's
    /// decaying difference would otherwise carry some of them along the ground.
    over: Option<Arch>,
    /// Where the clip put the foot at the last tick, in world space.
    clip: Option<Vec3>,
    /// A change of loop found this foot in the air where the new loop has it down: it lands when
    /// it reaches the floor or the change has decayed, not mid-swing.
    wait: bool,
    /// How far above the ground a held foot landed, in world metres: the clip's own height over
    /// its lowest at that moment.
    lift: f32,
    /// The ground's world height under the foot when it last left it, for a swinging foot's
    /// path from there to where it will land.
    left_ground: Option<f32>,
}

/// The loop's landing heights, how far a change still carries each foot from its loop's place, the
/// heights during a change and the feet after the body turns.
struct FootSamples {
    floors: [f32; MAX_FEET],
    carried: [Vec3; MAX_FEET],
    heights: [f32; MAX_FEET],
    clip_feet: [(Vec3, Quat); MAX_FEET],
    /// The same before the stride was fitted to the body's speed and way.
    plain_feet: [Vec3; MAX_FEET],
    /// How the clip has each foot about its ankle.
    rolled: [sole::Rolled; MAX_FEET],
}

/// How the body is fitted to the ground and turned to what it watches at one tick.
#[derive(Clone, Copy, Debug, Default)]
struct Fit {
    /// Whether the ground has been asked once, so the first tick starts settled.
    probed: bool,
    /// Pitch of the body, nose up positive.
    pitch: Damped,
    /// Roll of the body, left side up positive.
    roll: Damped,
    /// The part of the committed height's change still being eased out, in world metres.
    rise: Damped,
    /// How far the hips are lowered, in world metres.
    drop: Damped,
    /// The look chain's turn, to the left positive.
    look_yaw: Damped,
    /// The look chain's turn, up positive.
    look_pitch: Damped,
    /// World height of the ground under each foot where its clip puts it.
    grounds: [Damped; MAX_FEET],
    /// Normal of the ground under each foot, limited and eased.
    normals: [Vec3; MAX_FEET],
    /// How far the legs of a body in the air are drawn up, from 0 to 1.
    tuck: Damped,
    /// How far the hips have given under a landing, in world metres.
    dip: Damped,
    /// How fast the body fell at this tick, in world metres a second.
    fall: f32,
    /// Where each swinging foot is going to land, as the ground was last asked.
    lands: [Option<sole::Landing>; MAX_FEET],
    /// How far each swinging foot is on its way from where its clip lands it to there, in the
    /// world, and the share of its swing that is over.
    aims: [(Vec3, f32); MAX_FEET],
    /// Whether the ground is under the heel and under the ball of each foot, and not a step lower.
    bears: [[bool; 2]; MAX_FEET],
}

/// Whether a leg that hangs from `top` and is `reach` long can hold a foot at `place`. A clip may
/// stand on a straight leg: where it has the foot itself, at `clip`, is never an overreach, up to
/// the leg's full length.
fn reaches((top, reach): (Vec3, f32), place: Vec3, clip: Vec3) -> bool {
    let own = top.distance(clip).min(reach);
    top.distance(place) <= own.max(reach * OVERREACH_SHARE) + reach * OVERREACH_SLACK
}

impl Fit {
    /// That of a held body, which only looks.
    fn held(self) -> Self {
        Self {
            look_yaw: self.look_yaw,
            look_pitch: self.look_pitch,
            ..Self::default()
        }
    }

    /// End `leg`'s last swing on its exact landing. Otherwise the eased height of the ground can still
    /// be above the new lock on a slope.
    fn settle(&mut self, leg: usize, height: f32, normal: Vec3) {
        self.grounds[leg] = Damped {
            value: height,
            rate: 0.0,
        };
        self.normals[leg] = ground::limited(normal);
    }

    /// The ground under `leg`'s foot, as an offset from the `flat` floor its clips stand on, and the
    /// turn to its normal.
    fn under(&self, leg: usize, flat: f32) -> (f32, Quat) {
        let turn = ground::tilt(self.normals[leg]);
        (self.grounds[leg].value - flat, turn)
    }
}

/// An activity a body is doing: the clip of it that plays and the tick that clip took the
/// gait's place or followed the one before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Doing {
    /// The rig's activity.
    activity: usize,
    /// The loop of the clip playing: the activity's own, or a clip that follows one played once.
    clip: usize,
    /// The tick the clip started at.
    start: u64,
    /// A clip played once with none to follow has ended, and the idle has taken its place.
    ended: bool,
}

/// What a body remembers at one published tick.
#[derive(Clone, Debug)]
struct Snapshot {
    tick: u64,
    at: Published,
    /// The locomotion set the body's stance chose.
    set: usize,
    /// The activity the body is doing, while it stands.
    doing: Option<Doing>,
    playing: usize,
    /// Cycle phase of `playing`, unwrapped within this tick's interval.
    phase: f32,
    /// The phase the loop played at the previous tick reached at this tick: where the interval
    /// that ends here samples it.
    reached: f32,
    transition: Option<Arc<Transition>>,
    bend: Damped,
    lean: Damped,
    pace: Damped,
    swing: Damped,
    stride: stride::Stride,
    flight: air::Flight,
    feet: [Foot; MAX_FEET],
    fit: Fit,
}

/// How a pose is turned on top of its clip.
#[derive(Clone, Copy, Debug, Default)]
struct Turned {
    bend: f32,
    lean: f32,
    /// How far the hips turn under the chest.
    hips: f32,
}

impl Turned {
    /// How it turns the feet.
    fn feet(self, locomotion: &Locomotion) -> Quat {
        Quat::from_axis_angle(locomotion.forward(), -self.lean) * Quat::from_rotation_y(self.hips)
    }
}

/// What one tick achieved: ground covered, heading turned and height climbed.
#[derive(Clone, Copy, Debug)]
struct Went {
    distance: f32,
    turn: f32,
    climbed: f32,
}

/// The point of a planted foot that is down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foothold {
    /// 0 for the heel and 1 for the ball.
    pub point: usize,
    /// Where it stands in the world.
    pub place: Vec3,
    /// What it stands on, as [`Ground::surface`] names it.
    pub on: u64,
}

/// One body's locomotion, advanced by published ticks.
#[derive(Clone, Debug)]
pub struct Body {
    dt: f32,
    offset: f32,
    scale: f32,
    base: Mat4,
    base_rotation: Quat,
    previous: Snapshot,
    current: Snapshot,
    scratch: [Pose; 4],
    ground: Option<Shared>,
    stop: settle::Stop,
}

/// A fixed fraction keyed by `entity`, the same on every screen.
#[expect(
    clippy::cast_precision_loss,
    reason = "the top 24 bits of a hash are exact in f32"
)]
fn entity_offset(entity: u64) -> f32 {
    let mut z = entity.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 40) as f32 / (1_u64 << 24) as f32
}

impl Body {
    /// A body for `entity` standing at `at` on published tick `tick`, on flat ground at the
    /// height its clips stand. Ticks are `dt` seconds apart. `base` is the placement's own
    /// transform, whose scale scales the stride.
    #[must_use]
    pub fn new(
        locomotion: &Locomotion,
        entity: u64,
        base: Mat4,
        dt: f32,
        tick: u64,
        at: Published,
    ) -> Self {
        Self::on(locomotion, entity, base, dt, tick, at, None)
    }

    /// A body as [`Body::new`] makes it, standing on `ground`: its feet meet the ground under
    /// them, its hips lower to keep them in reach and its body pitches and rolls with it.
    #[must_use]
    pub fn on(
        locomotion: &Locomotion,
        entity: u64,
        base: Mat4,
        dt: f32,
        tick: u64,
        at: Published,
        ground: Option<Arc<dyn Ground>>,
    ) -> Self {
        let mut body = Self::unposed(locomotion, entity, base, dt, tick, at);
        body.ground = ground.map(Shared);
        (body.current.feet, body.current.fit) = body.plant(locomotion, &mut body.current.clone());
        body.previous = body.current.clone();
        body
    }

    fn unposed(
        locomotion: &Locomotion,
        entity: u64,
        base: Mat4,
        dt: f32,
        tick: u64,
        at: Published,
    ) -> Self {
        // A collapsed placement has no inverse for grounding or stride conversion.
        // Pose in unit space at its origin, leaving the draw transform to the caller.
        let base = if base.determinant() == 0.0 {
            Mat4::from_translation(base.w_axis.truncate())
        } else {
            base
        };
        let offset = entity_offset(entity);
        let set = locomotion.set();
        let set_index = locomotion.set_for(at.stance);
        let doing = locomotion.activity_for(at.activity).map(|activity| Doing {
            activity,
            clip: set.activities()[activity].clip as usize,
            start: tick,
            ended: false,
        });
        let gait = set
            .idle_in(set_index)
            .or_else(|| set.travel_in(set_index).first().copied())
            .or_else(|| set.idle())
            .or_else(|| set.travel().first().copied())
            .unwrap_or(0);
        let playing = doing.map_or(gait, |d| d.clip);
        let mut body = Self {
            dt,
            stop: settle::Stop::default(),
            offset,
            scale: base.x_axis.truncate().length(),
            base,
            base_rotation: base.to_scale_rotation_translation().1,
            previous: Snapshot {
                tick,
                at,
                set: set_index,
                doing,
                playing,
                phase: 0.0,
                reached: 0.0,
                transition: None,
                bend: Damped::default(),
                lean: Damped::default(),
                pace: Damped::default(),
                swing: Damped::default(),
                stride: stride::Stride::default(),
                flight: air::Flight::default(),
                feet: [Foot::default(); MAX_FEET],
                fit: Fit::default(),
            },
            current: Snapshot {
                tick,
                at,
                set: set_index,
                doing,
                playing,
                phase: 0.0,
                reached: 0.0,
                transition: None,
                bend: Damped::default(),
                lean: Damped::default(),
                pace: Damped::default(),
                swing: Damped::default(),
                stride: stride::Stride::default(),
                flight: air::Flight::default(),
                feet: [Foot::default(); MAX_FEET],
                fit: Fit::default(),
            },
            scratch: Default::default(),
            ground: None,
        };
        let phase = if doing.is_some() {
            0.0
        } else {
            body.idle_phase(locomotion, playing, tick)
        };
        body.current.phase = phase;
        body.current.reached = phase;
        body.previous = body.current.clone();
        body
    }

    /// The published tick the body has reached.
    #[must_use]
    pub fn tick(&self) -> u64 {
        self.current.tick
    }

    /// The loop playing at the current tick.
    #[must_use]
    pub fn playing(&self) -> usize {
        self.current.playing
    }

    /// The playing loop's cycle phase at the current tick, in `[0, 1)`. A clip played once
    /// runs from 0 at its start to just short of 1 at its end.
    #[must_use]
    pub fn phase(&self) -> f32 {
        self.current.phase.rem_euclid(1.0)
    }

    /// The locomotion set the body's stance chose at the current tick.
    #[must_use]
    pub fn set(&self) -> usize {
        self.current.set
    }

    /// The rig's activity whose clip plays at the current tick, if one does: a clip played once
    /// with none to follow plays no longer once it has ended.
    #[must_use]
    pub fn activity(&self) -> Option<usize> {
        self.current.doing.filter(|d| !d.ended).map(|d| d.activity)
    }

    /// Seconds the change last recorded takes to decay, if one is still decaying at the current
    /// tick: longer for a larger difference.
    #[must_use]
    pub fn change_seconds(&self) -> Option<f32> {
        self.changing()
            .then(|| self.current.transition.as_ref().map(|t| t.seconds()))
            .flatten()
    }

    /// Whether a change is still decaying at the current tick.
    #[must_use]
    pub fn changing(&self) -> bool {
        self.current
            .transition
            .as_ref()
            .is_some_and(|t| !t.finished(self.ticks_since(t.start, self.current.tick, 0.0)))
    }

    /// Where and how `leg`'s foot is held at the current tick, in world space, if it is.
    #[must_use]
    pub fn held(&self, leg: usize) -> Option<(Vec3, Quat)> {
        self.current.feet[leg].held
    }

    /// Where and how `leg`'s foot is held through the interval that ends at the current tick:
    /// the hold [`Body::pose`] solves to.
    #[must_use]
    pub fn held_before(&self, leg: usize) -> Option<(Vec3, Quat)> {
        self.previous.feet[leg].held
    }

    /// The largest part of a change's difference still shown at `alpha` between the last two
    /// ticks, as a rotation in radians or a translation: zero once the change has decayed.
    #[must_use]
    pub fn remaining_change(&self, alpha: f32) -> f32 {
        let from = &self.previous;
        from.transition.as_ref().map_or(0.0, |t| {
            t.remaining(self.ticks_since(t.start, from.tick, alpha.clamp(0.0, 1.0)))
        })
    }

    /// The pose at `alpha` before planted feet are solved: the locomotion pose with its change,
    /// bend and lean. [`Body::pose`] starts from exactly this.
    pub fn locomotion_pose(&self, locomotion: &Locomotion, alpha: f32, pose: &mut Pose) {
        let (from, to) = (&self.previous, &self.current);
        let alpha = alpha.clamp(0.0, 1.0);
        let since = from
            .transition
            .as_ref()
            .map_or(0.0, |t| self.ticks_since(t.start, from.tick, alpha));
        Self::unsolved(
            locomotion,
            from.playing,
            from.phase + (to.reached - from.phase) * alpha,
            from.transition.as_deref(),
            since,
            self.turned_at(alpha),
            pose,
        );
    }

    /// How the pose is turned on top of its clip at `alpha` between the last two ticks.
    fn turned_at(&self, alpha: f32) -> Turned {
        let (from, to) = (&self.previous, &self.current);
        let lerp = |a: f32, b: f32| a + (b - a) * alpha;
        Turned {
            bend: lerp(from.bend.value, to.bend.value),
            lean: lerp(from.lean.value, to.lean.value),
            hips: from.stride.between(&to.stride, alpha).hips,
        }
    }

    /// The committed transform at the current tick, as published. The body never changes it.
    #[must_use]
    pub fn committed(&self) -> Published {
        self.current.at
    }

    /// The committed transform interpolated at `alpha` between the last two ticks: the one the
    /// entity is drawn with.
    #[must_use]
    pub fn presented(&self, alpha: f32) -> Published {
        self.previous.at.lerp(self.current.at, alpha)
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "tick counts in a transition are small"
    )]
    fn ticks_since(&self, start: u64, tick: u64, alpha: f32) -> f32 {
        (tick.saturating_sub(start) as f32 + alpha) * self.dt
    }

    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "game time in f64 reduced to a cycle phase"
    )]
    fn idle_phase(&self, locomotion: &Locomotion, index: usize, tick: u64) -> f32 {
        let duration = f64::from(locomotion.set().loops()[index].duration);
        ((tick as f64 * f64::from(self.dt) / duration + f64::from(self.offset)).rem_euclid(1.0))
            as f32
    }

    /// How far loop `index` advances under one tick's motion, with steps `longer` than its own.
    fn advance_of(&self, locomotion: &Locomotion, index: usize, went: Went, longer: f32) -> f32 {
        let l = locomotion.set().loops()[index];
        match l.role() {
            LoopRole::Idle | LoopRole::Activity | LoopRole::Once => self.dt / l.duration,
            LoopRole::Travel | LoopRole::Back => went.distance / (l.cover * self.scale * longer),
            LoopRole::Turn => went.turn.abs() / l.cover,
            LoopRole::Climb => went.climbed / (l.cover * self.scale),
        }
    }

    /// The gait of set `set_index` that plays at the next tick, from what plays now and this
    /// tick's achieved motion. What plays now may be another set's gait, after a change of
    /// stance, or an activity's clip.
    fn choose(
        &self,
        locomotion: &Locomotion,
        set_index: usize,
        playing: usize,
        speed: f32,
        rate: f32,
        back: bool,
    ) -> usize {
        let set = locomotion.set();
        let loops = set.loops();
        let travel = if back {
            set.back_in(set_index)
        } else {
            set.travel_in(set_index)
        };
        let Some(&slowest) = travel.first() else {
            return Self::standing(locomotion, set_index, playing, rate);
        };
        let low = loops[slowest].band_low * self.scale;
        let role = loops[playing].role();
        let own = !role.is_activity() && set.set_of(playing) == set_index;
        // The gait whose band holds this speed, or the fastest.
        let starting = || {
            travel
                .iter()
                .copied()
                .find(|&i| speed <= loops[i].band_high * self.scale)
                .unwrap_or(*travel.last().unwrap_or(&slowest))
        };
        if role.goes() {
            if speed < low * START_SHARE * 0.5 {
                return Self::standing(locomotion, set_index, playing, rate);
            }
            let Some(position) = travel.iter().position(|&i| i == playing).filter(|_| own) else {
                return starting();
            };
            let l = loops[playing];
            if speed > l.band_high * self.scale * (1.0 + HYSTERESIS)
                && let Some(&faster) = travel.get(position + 1)
            {
                return faster;
            }
            if position > 0 && speed < l.band_low * self.scale * (1.0 - HYSTERESIS) {
                return travel[position - 1];
            }
            return playing;
        }
        if speed > low * START_SHARE {
            return starting();
        }
        Self::standing(locomotion, set_index, playing, rate)
    }

    /// What set `set_index` plays while the body stands: a turn on the spot while it turns,
    /// otherwise the idle.
    fn standing(locomotion: &Locomotion, set_index: usize, playing: usize, rate: f32) -> usize {
        let set = locomotion.set();
        let turning =
            set.loops()[playing].role() == LoopRole::Turn && set.set_of(playing) == set_index;
        let threshold = if turning {
            TURN_START / 3.0
        } else {
            TURN_START
        };
        if rate.abs() > threshold
            && let Some(turn) = set.turn_in(set_index, rate.signum())
        {
            return turn;
        }
        set.idle_in(set_index)
            .or_else(|| set.travel_in(set_index).first().copied())
            .unwrap_or(playing)
    }

    /// The activity `activity` at `tick`, carried on from `now` when it is the same one: a clip
    /// played once that has reached its end gives way to the clip that follows it, from the tick
    /// it ends, or, with none to follow, to the idle.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a clip's length in ticks is small and positive"
    )]
    fn doing(
        &self,
        locomotion: &Locomotion,
        now: Option<Doing>,
        activity: usize,
        tick: u64,
    ) -> Doing {
        let set = locomotion.set();
        let mut doing = match now {
            Some(d) if d.activity == activity => d,
            _ => Doing {
                activity,
                clip: set.activities()[activity].clip as usize,
                start: tick,
                ended: false,
            },
        };
        while !doing.ended && set.loops()[doing.clip].role() == LoopRole::Once {
            // The first tick at which the clip's time has reached its length.
            let length = set.loops()[doing.clip].duration / self.dt;
            let end = doing.start + ((length - 1e-3).ceil() as u64).max(1);
            if tick < end {
                break;
            }
            match set.follows(doing.clip) {
                Some(next) => {
                    doing.clip = next;
                    doing.start = end;
                }
                None => doing.ended = true,
            }
        }
        doing
    }

    /// The phase of activity clip `doing` at `tick`, by committed game time from its start.
    #[expect(
        clippy::cast_precision_loss,
        reason = "tick counts within one clip are small"
    )]
    fn clip_phase(&self, locomotion: &Locomotion, doing: Doing, tick: u64) -> f32 {
        let l = locomotion.set().loops()[doing.clip];
        if l.role() == LoopRole::Climb {
            return 0.0;
        }
        let phase = tick.saturating_sub(doing.start) as f32 * self.dt / l.duration;
        if l.role() == LoopRole::Once {
            phase.min(ONCE_END)
        } else {
            phase.rem_euclid(1.0)
        }
    }

    /// Advance by one published tick to `next`.
    pub fn advance(&mut self, locomotion: &Locomotion, next: Published) {
        self.step::<true>(locomotion, next);
    }

    /// Advance as [`Playback`] does, without posing: for a body too small in the picture for its
    /// feet to show. It is posed again after [`Body::stand`].
    pub fn coast(&mut self, locomotion: &Locomotion, next: Published) {
        self.step::<false>(locomotion, next);
    }

    /// Put the feet of a body that coasted down where its loop has them at the current tick.
    pub fn stand(&mut self, locomotion: &Locomotion) {
        self.current.transition = None;
        self.land(locomotion);
    }

    /// Go on from `at`, wherever that is, in the stride the body was in. Its feet find the ground
    /// there, and the way between counts as no walking.
    pub fn put(&mut self, locomotion: &Locomotion, at: Published) {
        self.current.at = at;
        self.current.reached = self.current.phase;
        self.land(locomotion);
        // What is left of a change of gait goes on from the tick before.
        self.previous.tick = self.previous.tick.saturating_sub(1);
    }

    fn land(&mut self, locomotion: &Locomotion) {
        self.current.feet = [Foot::default(); MAX_FEET];
        self.current.fit = Fit::default();
        self.stop = settle::Stop::default();
        (self.current.feet, self.current.fit) = self.plant(locomotion, &mut self.current.clone());
        self.previous = self.current.clone();
    }

    /// How far a planted foot drawn with its joint at the world's `at` is over the ground there, or
    /// `None` where there is no ground. Under zero, it is in it.
    #[must_use]
    pub fn over_ground(&self, locomotion: &Locomotion, leg: usize, at: Vec3) -> Option<f32> {
        let hit = self.ground.as_ref()?.probe(at.x, at.z, at.y + self.scale)?;
        Some(at.y - self.joint_over(locomotion, leg, hit))
    }

    /// How far the world's `at` is over the ground there, or `None` where there is no ground. Under
    /// zero, it is in it.
    #[must_use]
    pub fn clearance(&self, at: Vec3) -> Option<f32> {
        let hit = self
            .ground
            .as_ref()?
            .probe(at.x, at.z, at.y + 0.5 * self.scale)?;
        Some(at.y - hit.height)
    }

    /// What holds `leg`'s foot through the interval that ends at the current tick, once it is down on
    /// it. A set whose feet are their joints has none.
    #[must_use]
    pub fn stands_on(&self, leg: usize) -> Option<Foothold> {
        self.current.feet[leg].held?;
        let plant = self.previous.feet[leg].plant?;
        let since = self.ticks_since(plant.since(), self.previous.tick, 0.0);
        if plant.over(since) > sole::DOWN * self.scale {
            return None;
        }
        Some(Foothold {
            point: plant.point,
            place: plant.anchor(),
            on: plant.on,
        })
    }

    /// The heel and the ball of `leg`'s foot in `pose`, in model space: its ankle twice for a set
    /// whose feet are their joints.
    #[must_use]
    pub fn soles(locomotion: &Locomotion, leg: usize, pose: &Pose) -> [Vec3; 2] {
        sole::points(locomotion, leg, pose)
    }

    /// Move everything the body remembers by `by`, as something under or around it moved: it
    /// counts as no walking.
    pub fn carry(&mut self, by: Vec3) {
        let by = Mat4::from_translation(by);
        self.ride(&by, |_| by);
    }

    /// Move the body by `by` with the ground it stands on, and each foot that is down by what `of`
    /// gives for its own ground, as [`Ground::surface`] names it: it counts as no walking.
    pub fn ride(&mut self, by: &Mat4, of: impl Fn(u64) -> Mat4) {
        let turned = Quat::from_mat4(by).normalize();
        let yaw = 2.0 * turned.y.atan2(turned.w);
        for snapshot in [&mut self.previous, &mut self.current] {
            let stood = snapshot.at.position;
            snapshot.at.position = by.transform_point3(stood);
            snapshot.at.yaw += yaw;
            let rose = snapshot.at.position.y - stood.y;
            for (foot, ground) in snapshot.feet.iter_mut().zip(&mut snapshot.fit.grounds) {
                let own = foot.plant.map_or(*by, |plant| of(plant.on));
                let mut raised = rose;
                if let Some((position, rotation)) = &mut foot.held {
                    let moved = own.transform_point3(*position);
                    raised = moved.y - position.y;
                    *position = moved;
                    *rotation = Quat::from_mat4(&own).normalize() * *rotation;
                }
                if let Some(plant) = &mut foot.plant {
                    plant.ride(&own);
                }
                if let Some(position) = &mut foot.clip {
                    *position = by.transform_point3(*position);
                }
                if let Some(height) = &mut foot.left_ground {
                    *height += rose;
                }
                foot.lands = None;
                ground.value += raised;
            }
        }
        self.stop.ride(by);
    }

    /// The clip the body shows at `alpha` between its last two ticks, for a body that coasts.
    #[must_use]
    pub fn clip(&self, locomotion: &Locomotion, alpha: f32) -> ClipPhase {
        let from = &self.previous;
        let phase = from.phase + (self.current.reached - from.phase) * alpha.clamp(0.0, 1.0);
        let phase = if locomotion.set().loops()[from.playing].role() == LoopRole::Once {
            phase.clamp(0.0, ONCE_END)
        } else {
            phase.rem_euclid(1.0)
        };
        ClipPhase {
            clip: from.playing,
            phase,
        }
    }

    /// A stop from a walk eases down with its last stride, so only a faster body is hurried.
    fn pace_half_life(&self, locomotion: &Locomotion, now: &Snapshot, speed: f32) -> f32 {
        let set = locomotion.set();
        let Some(&slowest) = set.travel_in(now.set).first() else {
            return PACE_HALF_LIFE;
        };
        let walk = set.loops()[slowest];
        let halted = now.at.support == Support::Ground
            && speed < walk.band_low * self.scale * START_SHARE * 0.5;
        let faster = now.pace.value > walk.band_high * self.scale
            || (now.playing != slowest && set.loops()[now.playing].role().goes());
        if halted && faster {
            HALT_HALF_LIFE
        } else {
            PACE_HALF_LIFE
        }
    }

    /// Whether the gait that plays, at phase `reached`, still holds off the one that is asked for. One
    /// changes to the next where their legs come nearest, within a cycle of asking. Forwards and
    /// backwards have no legs in common to wait for.
    fn waits(locomotion: &Locomotion, playing: usize, gait: usize, reached: f32) -> bool {
        let set = locomotion.set();
        let role = set.loops()[playing].role();
        role.goes()
            && role == set.loops()[gait].role()
            && set.set_of(playing) == set.set_of(gait)
            && !locomotion.eases(playing, gait, reached)
    }

    fn step<const POSE: bool>(&mut self, locomotion: &Locomotion, next: Published) {
        let set = locomotion.set();
        let now = self.current.clone();
        let tick = now.tick + 1;
        let rise = (next.position.y - now.at.position.y) / self.dt;
        let slow = {
            let slowest = set.travel_in(now.set).first();
            let start = slowest.map_or(0.0, |&slowest| set.loops()[slowest].band_low);
            now.pace.value <= start * self.scale * START_SHARE
        };
        let landed = now.doing.is_some_and(|doing| doing.ended);
        let (flight, next) = now.flight.step(locomotion, rise, next, (slow, landed));
        // A held body, and one in the air, advances no gait whatever distance it achieves. One in
        // the air keeps its pace, to land running.
        let grounded = next.support == Support::Ground;
        let airborne = next.support == Support::Air;
        let step = next.position - now.at.position;
        let achieved = |counts: bool| {
            if counts {
                (
                    Vec3::new(step.x, 0.0, step.z).length(),
                    wrap(next.yaw - now.at.yaw),
                )
            } else {
                (0.0, 0.0)
            }
        };
        let (distance, turn) = achieved(grounded);
        let went = Went {
            distance,
            turn,
            climbed: step.y,
        };
        let (speed, rate) = achieved(grounded || airborne);
        let (speed, rate) = (speed / self.dt, rate / self.dt);
        let longer = now.stride.shape().length;
        let reached = now.phase + self.advance_of(locomotion, now.playing, went, longer);
        let pace = now
            .pace
            .step(speed, self.dt, self.pace_half_life(locomotion, &now, speed));
        let swing = now.swing.step(rate, self.dt, PACE_HALF_LIFE);
        let set_index = locomotion.set_for(next.stance);
        let stride = if grounded {
            let way = self.way(locomotion, &now, next, (pace.value, slow));
            now.stride.step(locomotion, way, self.dt)
        } else {
            now.stride
        };
        let gait = self.choose(
            locomotion,
            set_index,
            now.playing,
            pace.value,
            swing.value,
            stride.back,
        );
        // An activity takes the gait's place while the body stands; a body that starts to travel
        // or turn plays its gait from that tick, and one given an activity while it travels
        // starts the clip when it stands.
        let stands = !grounded || set.loops()[gait].role() == LoopRole::Idle;
        let doing = locomotion
            .activity_for(next.activity)
            .filter(|_| stands)
            .map(|activity| self.doing(locomotion, now.doing, activity, tick));
        let clip = doing.filter(|d| !d.ended);
        // In the air a gait holds the stride it left the ground with.
        let strides = |i: usize| set.loops()[i].role().goes();
        let gait = if grounded {
            gait
        } else if airborne && strides(now.playing) && set.set_of(now.playing) == set_index {
            now.playing
        } else {
            set.idle_in(set_index).unwrap_or(gait)
        };
        let travels = |i: usize| set.loops()[i].role().goes();
        let gait = if Self::waits(locomotion, now.playing, gait, reached) {
            now.playing
        } else {
            gait
        };
        let playing = clip.map_or(gait, |d| d.clip);
        let mut transition = now
            .transition
            .clone()
            .filter(|t| !t.finished(self.ticks_since(t.start, tick, 0.0)));
        let started = |d: Option<Doing>| d.filter(|d| !d.ended).map(|d| d.start);
        let phase = if playing == now.playing && started(clip) == started(now.doing) {
            match (set.loops()[playing].role(), clip) {
                (LoopRole::Climb, Some(_)) => reached.rem_euclid(1.0),
                (_, Some(d)) => self.clip_phase(locomotion, d, tick),
                (LoopRole::Idle, None) => self.idle_phase(locomotion, playing, tick),
                _ => reached.rem_euclid(1.0),
            }
        } else {
            let role = set.loops()[playing].role();
            let phase = match (role, clip) {
                (_, Some(d)) => self.clip_phase(locomotion, d, tick),
                (LoopRole::Travel | LoopRole::Back, None) => {
                    match set.matching_phase(now.playing, playing, reached) {
                        Some(phase) => phase,
                        // It lands in the stride that its legs are nearest to.
                        None if now.at.support == Support::Air && !set.soles().is_empty() => {
                            let [old, new, ..] = &mut self.scratch;
                            Self::nearest(locomotion, now.playing, reached, playing, [old, new])
                        }
                        None => self.offset,
                    }
                }
                (LoopRole::Idle, None) => self.idle_phase(locomotion, playing, tick),
                _ => self.offset,
            };
            let phase = if grounded && (role.goes() || role == LoopRole::Turn) {
                let settling = self.stop.phase(locomotion, playing);
                let sets_off = || self.sets_off(locomotion, &now, playing, step.with_y(0.0));
                settling.or_else(sets_off).unwrap_or(phase)
            } else {
                phase
            };
            if POSE {
                // Record the difference between the pose shown at this tick and the new loop's.
                // Each rate is measured over the last part of a tick, so it is the rate shown at
                // the change rather than the tick's average.
                let since = now.transition.as_ref().map(|t| {
                    let at = self.ticks_since(t.start, tick, 0.0);
                    (at, at - RATE_SHARE * self.dt)
                });
                let advance = self.advance_of(locomotion, playing, went, longer);
                let dt = RATE_SHARE * self.dt;
                let [old, old_before, new, new_before] = &mut self.scratch;
                sample(locomotion, now.playing, reached, old);
                sample(
                    locomotion,
                    now.playing,
                    reached - RATE_SHARE * (reached - now.phase),
                    old_before,
                );
                if let (Some(t), Some((at, before))) = (&now.transition, since) {
                    t.apply(at, old);
                    t.apply(before, old_before);
                }
                sample(locomotion, playing, phase, new);
                sample(
                    locomotion,
                    playing,
                    phase - RATE_SHARE * advance,
                    new_before,
                );
                // A swinging leg has shed its difference by the time the new gait lands it, so its
                // foot comes down with its clip instead of being set down from mid-air.
                let landing = |joint: usize| {
                    let joint = u32::try_from(joint).ok()?;
                    let leg = set.legs().iter().position(|l| l.chain().contains(&joint))?;
                    let contact = set.contact(playing, leg);
                    if travels(now.playing)
                        && role == LoopRole::Idle
                        && set.legs().len() == 2
                        && now.feet[leg].held.is_none()
                    {
                        return Some(GATHER_SECONDS);
                    }
                    if !set.loops()[playing].role().goes() || advance <= 0.0 || contact.down(phase)
                    {
                        return None;
                    }
                    let left = (contact.start - phase).rem_euclid(1.0);
                    Some((left / advance * self.dt).max(SHORTEST_LEG_SECONDS))
                };
                // Between gaits the legs keep cycling: a difference that lingered would add one
                // gait's swing to the other's.
                let longest = if travels(now.playing) && travels(playing) {
                    TRANSITION_SECONDS
                } else {
                    LONGEST_TRANSITION_SECONDS
                };
                transition = Some(Arc::new(Transition::record(
                    tick, dt, old, old_before, new, new_before, longest, landing,
                )));
            }
            phase
        };
        // Posture never feeds the gait decision. The reduced tiers have
        // no procedural joints to drive, even during a tight turn.
        let (bend, lean) = if POSE {
            let bend_goal = (rate * BEND_SECONDS).clamp(-1.0, 1.0);
            let lean_goal =
                (LEAN_SHARE * (speed * rate / GRAVITY).atan()).clamp(-MAX_LEAN, MAX_LEAN);
            (
                now.bend.step(bend_goal, self.dt, SETTLE_HALF_LIFE),
                now.lean.step(lean_goal, self.dt, SETTLE_HALF_LIFE),
            )
        } else {
            (Damped::default(), Damped::default())
        };
        let mut snapshot = Snapshot {
            tick,
            at: next,
            set: set_index,
            doing,
            playing,
            phase,
            reached,
            transition,
            bend,
            lean,
            pace,
            swing,
            stride,
            flight,
            feet: now.feet,
            fit: now.fit,
        };
        if POSE {
            (snapshot.feet, snapshot.fit) = self.plant(locomotion, &mut snapshot);
        }
        self.previous = std::mem::replace(&mut self.current, snapshot);
    }

    /// The way the body goes in the tick to `next`, and how fast for the gait that plays.
    fn way(
        &self,
        locomotion: &Locomotion,
        now: &Snapshot,
        next: Published,
        (pace, slow): (f32, bool),
    ) -> stride::Way {
        let step = (next.position - now.at.position).with_y(0.0);
        let own = (next.rotation() * self.base_rotation).inverse() * step;
        let forward = locomotion.forward();
        let angle = own.dot(Vec3::Y.cross(forward)).atan2(own.dot(forward));
        let playing = &locomotion.set().loops()[now.playing];
        let haste = playing
            .role()
            .goes()
            .then(|| pace / (playing.own_speed() * self.scale));
        stride::Way {
            angle: (step.length() > 1e-3 * self.scale * self.dt && (!slow || haste.is_none()))
                .then_some(angle),
            turning: next.turning,
            haste,
            slow,
        }
    }

    /// The step that carries a foot to where the gait now playing next lands it, `share` of
    /// [`FIRST_STEP_HEIGHT`] high.
    fn arch(&self, locomotion: &Locomotion, at: &Snapshot, foot: usize, share: f32) -> Arch {
        let set = locomotion.set();
        let swing = (set.contact(at.playing, foot).start - at.phase).rem_euclid(1.0);
        let playing = &set.loops()[at.playing];
        let left = swing * playing.duration;
        // A standing body is still gathering speed, so its first step is slower.
        let standing = self.current.pace.value < at.pace.value
            && !set.loops()[self.current.playing].role().goes();
        let seconds = if standing { left * SETTING_OFF } else { left };
        // The time to the landing at the body's own pace, which a body setting off about doubles by then.
        let stride = playing.cover * self.scale * at.stride.shape().length;
        let paced = swing * stride / at.pace.value.max(1e-3);
        let paced = if standing { paced / 2.0 } else { paced };
        Arch {
            start: at.tick,
            seconds: seconds.clamp(SHORTEST_STEP_SECONDS, LONGEST_TRANSITION_SECONDS),
            swing: (paced >= SHORTEST_STEP_SECONDS).then_some(swing),
            lift: FIRST_STEP_HEIGHT * share * self.scale,
        }
    }

    /// The height the loop now playing gives each foot, which is the floor it lands on, and how far a
    /// change's decaying difference still shows each from its loop's own place, in the body's frame.
    fn loop_feet(
        &mut self,
        locomotion: &Locomotion,
        at: &Snapshot,
        shown: &[Vec3; MAX_FEET],
    ) -> ([f32; MAX_FEET], [Vec3; MAX_FEET]) {
        let mut floors = shown.map(|p| p.y);
        let mut carried = [Vec3::ZERO; MAX_FEET];
        if at.transition.is_some() {
            let mut clip = std::mem::take(&mut self.scratch[1]);
            sample(locomotion, at.playing, at.phase, &mut clip);
            clip.globals(locomotion.parents());
            for (i, l) in locomotion.set().legs().iter().enumerate() {
                let own = clip.model_position(l.foot() as usize);
                floors[i] = own.y;
                carried[i] = shown[i] - own;
            }
            self.scratch[1] = clip;
        }
        (floors, carried)
    }

    /// How foot `foot`, on the ground `stray` metres at unit scale from its clip, lifts off it: the
    /// seconds its hold takes to leave it, how high that alone lifts it, and the arch it keeps over
    /// the floor. A foot the new gait has partway through its swing, or one a change left held away
    /// from where the gait lifts it, steps up and over to where the gait lands it rather than
    /// skimming there.
    fn lift_off(
        &self,
        locomotion: &Locomotion,
        at: &Snapshot,
        foot: usize,
        stray: f32,
    ) -> (f32, f32, Option<Arch>) {
        let travels = locomotion.set().loops()[at.playing].role().goes();
        let partway = travels && self.current.playing != at.playing;
        if !partway && stray <= STRAY_FOOT {
            return (RELEASE_SECONDS, 0.0, None);
        }
        let share = if partway { 1.0 } else { stray / FULL_STEP };
        let share = share.min(1.0).sqrt();
        if travels {
            let arch = self.arch(locomotion, at, foot, share);
            (arch.seconds, 0.0, Some(arch))
        } else {
            (STEP_SECONDS, FIRST_STEP_HEIGHT * share * self.scale, None)
        }
    }

    /// Sample the feet before ground fit. A standing step aims at the loop's unmodified stance.
    fn foot_samples(
        &mut self,
        locomotion: &Locomotion,
        at: &mut Snapshot,
        pose: &mut Pose,
    ) -> FootSamples {
        let set = locomotion.set();
        // A foot lands at the height the clip gives it: the lean rolls the body, not the floor.
        Self::unsolved(
            locomotion,
            at.playing,
            at.phase,
            at.transition.as_deref(),
            self.ticks_since(
                at.transition.as_ref().map_or(at.tick, |t| t.start),
                at.tick,
                0.0,
            ),
            Turned::default(),
            pose,
        );
        let mut rolled = [sole::Rolled::default(); MAX_FEET];
        if !set.soles().is_empty() {
            for (i, rolled) in rolled.iter_mut().enumerate().take(set.legs().len()) {
                *rolled = sole::Rolled::of(locomotion, i, pose, Quat::IDENTITY);
            }
            self.roll(locomotion, at, &rolled);
        }
        let mut shown = [Vec3::ZERO; MAX_FEET];
        for (i, l) in set.legs().iter().enumerate() {
            shown[i] = pose.model_position(l.foot() as usize);
        }
        let heights = shown.map(|p| p.y);
        let (floors, carried) = self.loop_feet(locomotion, at, &shown);
        if set.legs().len() == 2 && at.at.support == Support::Ground {
            let raw = if at.transition.is_some() {
                &self.scratch[1]
            } else {
                &*pose
            };
            self.stop = self.settle(locomotion, at, raw);
        } else {
            self.stop = self.stop.left(self.dt);
        }
        let stride = at.stride.shape();
        let turned = Turned {
            bend: at.bend.value,
            lean: at.lean.value,
            hips: stride.hips,
        };
        Self::turned(locomotion, turned, pose);
        // Where the clip puts each foot before the body is fitted to the ground.
        let mut plain_feet = [Vec3::ZERO; MAX_FEET];
        let clip_feet = Self::clip_feet(locomotion, turned, &stride, pose, &mut plain_feet);
        FootSamples {
            floors,
            carried,
            heights,
            clip_feet,
            plain_feet,
            rolled,
        }
    }

    /// Where the clip in `pose`, turned by `turned`, puts each foot, with the stride's length and way.
    /// A foot with a heel and a ball keeps level under a body that leans. `plain` is where it is
    /// without the stride's.
    fn clip_feet(
        locomotion: &Locomotion,
        turned: Turned,
        stride: &stride::Shape,
        pose: &Pose,
        plain: &mut [Vec3; MAX_FEET],
    ) -> [(Vec3, Quat); MAX_FEET] {
        let mut clip_feet = [(Vec3::ZERO, Quat::IDENTITY); MAX_FEET];
        let level = !locomotion.set().soles().is_empty();
        let up = Quat::from_axis_angle(locomotion.forward(), turned.lean);
        for (i, l) in locomotion.set().legs().iter().enumerate() {
            let foot = l.foot() as usize;
            let (at, turn) = (pose.model_position(foot), pose.model_rotation(foot));
            plain[i] = at;
            clip_feet[i] = if level {
                (stride.place(locomotion, i, at), up * turn)
            } else {
                (at, turn)
            };
        }
        clip_feet
    }

    /// Bring each foot that is held by its heel or its ball to where the clip has rolled it by `at`'s
    /// tick, and over to the ball once the heel lifts.
    fn roll(&self, locomotion: &Locomotion, at: &mut Snapshot, rolled: &[sole::Rolled; MAX_FEET]) {
        for (i, foot) in at.feet.iter_mut().enumerate() {
            let Some(mut plant) = foot.plant.filter(|_| foot.held.is_some()) else {
                foot.plant = None;
                continue;
            };
            let since = self.ticks_since(plant.since(), at.tick, 0.0);
            let ankle = plant.at(&rolled[i], since, self.scale);
            if let Some(tipped) =
                plant.tipped(ankle, &rolled[i], (since, self.dt), self.scale, at.tick)
            {
                plant = tipped;
            }
            foot.held = Some(ankle);
            foot.lift = ankle.0.y - plant.height(ankle.0) - locomotion.grounds()[i] * self.scale;
            foot.plant = Some(plant);
        }
    }

    /// Hold a foot whose ankle has come down at `ankle` over `under`, by the point that is lower.
    /// `comes` is how much higher than that it is still drawn, and how fast it rises.
    fn hold(
        &self,
        at: &Snapshot,
        ankle: (Vec3, Quat),
        rolled: &sole::Rolled,
        (under, floor): (Option<sole::Floor>, f32),
        comes: (f32, f32),
    ) -> sole::Plant {
        let under = sole::Under {
            place: ankle
                .0
                .with_y(under.map_or(floor, |under| under.hit.height)),
            normal: under.map_or(Vec3::Y, |under| under.hit.normal),
            bears: under.map_or([true; 2], |under| under.bears),
        };
        let mut plant = sole::Plant::new(ankle, rolled, under, self.scale, at.tick);
        plant.sinks(comes, self.scale);
        if let Some(ground) = &self.ground {
            let down = plant.anchor();
            plant.on = ground.0.surface(down.x, down.z, down.y + self.scale);
        }
        plant
    }

    /// The ground under `leg`'s foot whose ankle is at a place on a body that is turned so.
    fn asked(&self, locomotion: &Locomotion, leg: usize, at: (Vec3, Quat)) -> Option<sole::Floor> {
        let ground = self.ground.as_ref()?;
        self.under(locomotion, leg, at, at.0.y + self.scale, ground)
    }

    /// The ground that `leg`'s foot leaves, under where it was held.
    fn left(&self, locomotion: &Locomotion, leg: usize, held: Vec3) -> Option<f32> {
        let ground = self.ground.as_ref()?;
        let hit = ground.probe(held.x, held.z, held.y + self.scale)?;
        Some(self.joint_over(locomotion, leg, hit))
    }

    /// Whether a foot whose other point is over an edge has the ground under the one that is down:
    /// a foot that was not on its way to a step may only seem to reach it.
    fn borne(&self, plant: &sole::Plant) -> bool {
        let Some(ground) = self.ground.as_ref().filter(|_| !plant.whole()) else {
            return true;
        };
        let down = plant.anchor();
        let hit = ground.probe(down.x, down.z, down.y + self.scale);
        hit.is_some_and(|hit| (hit.height - down.y).abs() < sole::MEETS * self.scale)
    }

    /// A gait change can find a swinging foot inside a contact interval.
    /// Wait for that foot to reach the ground before locking it.
    fn contact_down(
        &self,
        locomotion: &Locomotion,
        at: &Snapshot,
        i: usize,
        state: &mut Foot,
        clearance: f32,
    ) -> bool {
        let set = locomotion.set();
        let changed = self.current.playing != at.playing;
        // Where the loop played before reached at this tick: a clip played once stops at its end.
        let shown_phase = if set.loops()[self.current.playing].role() == LoopRole::Once {
            at.reached.min(ONCE_END)
        } else {
            at.reached
        };
        let down = set.contact(at.playing, i).down(at.phase);
        // A foot still held at the change stays where it is when the new gait has it down too.
        if changed
            && down
            && state.held.is_none()
            && !set.contact(self.current.playing, i).down(shown_phase)
        {
            state.wait = true;
        }
        // A waiting foot lands as soon as landing cannot stop it short or slide it: when it
        // reaches the floor, or when the change has decayed and the shown foot is the clip's
        // own planted foot. A loop that holds the foot down for its whole cycle, as the idle
        // does, therefore still takes it.
        let settled = at
            .transition
            .as_ref()
            .is_none_or(|t| t.finished(self.ticks_since(t.start, at.tick, 0.0)));
        // Reaching the floor is a landing after the change, not at it, so the change itself
        // keeps the foot's rate.
        let touched = !changed && clearance < LAND_HEIGHT * self.scale;
        if !down || settled || touched {
            state.wait = false;
        } else if state.held.is_none() && state.release.is_none() && !changed {
            // A contact that starts just after a change finds the foot still coming down.
            state.wait = true;
        }
        down && !state.wait
    }

    /// How far a turn has carried the body along `lateral` off its held foot `i`, whose clip has it
    /// at `clip`: nothing unless every other foot is down to stand on.
    fn aside(feet: &[Foot], i: usize, lateral: Vec3, clip: Vec3) -> f32 {
        match feet[i].held {
            Some((position, _)) if feet.iter().all(|f| f.held.is_some()) => {
                (position - clip).dot(lateral).abs()
            }
            _ => 0.0,
        }
    }

    /// The feet and the ground fit at `at`'s tick: fit the body to the ground and turn it to
    /// what it watches, then hold a foot that lands, keep one that stays down, and release one
    /// that lifts or whose leg would overreach.
    fn plant(&mut self, locomotion: &Locomotion, at: &mut Snapshot) -> ([Foot; MAX_FEET], Fit) {
        let set = locomotion.set();
        let mut pose = std::mem::take(&mut self.scratch[0]);
        let FootSamples {
            floors,
            carried,
            heights,
            clip_feet,
            plain_feet,
            rolled,
        } = self.foot_samples(locomotion, at, &mut pose);
        let at = &*at;
        let soled = !set.soles().is_empty();
        let world = at.at.world(self.base);
        let world_rotation = at.at.rotation() * self.base_rotation;
        let mut fit = at.fit;
        let grounded = at.at.support == Support::Ground;
        let exact = if let Some(ground) = self.ground.clone().filter(|_| grounded) {
            let feet = (&clip_feet, &plain_feet, &heights);
            self.fit(locomotion, &ground, at, &mut pose, feet, &mut fit)
        } else {
            let shift = world_rotation.inverse() * self.stop.shift(1.0) / self.scale;
            ground::fit_body(locomotion, 0.0, 0.0, shift, &mut pose);
            [None; MAX_FEET]
        };
        self.watch(locomotion, at, &pose, &mut fit);
        let lands = std::mem::take(&mut fit.lands);
        if at.at.support == Support::Air {
            let feet = self.leave(locomotion, at, &world, world_rotation, &clip_feet, &heights);
            self.fly(locomotion, at, &world, &clip_feet, &mut fit);
            self.scratch[0] = pose;
            return (feet, fit);
        }
        if at.at.support == Support::Held {
            // Nothing holds a held body's feet, and the ground under it says nothing of them.
            self.scratch[0] = pose;
            return ([Foot::default(); MAX_FEET], fit.held());
        }
        self.give(&mut fit);
        let mut feet = at.feet;
        let mut landed = [None; MAX_FEET];
        let changed = self.current.playing != at.playing;
        let travels = set.loops()[at.playing].role().goes();
        let lateral = world_rotation * locomotion.forward().cross(Vec3::Y);
        // The way a foot points as its clip lands it.
        let facing = world_rotation * at.stride.shape().turn();
        for (i, l) in set.legs().iter().enumerate() {
            let (leaned, clip_model_rotation) = clip_feet[i];
            let flat = world
                .transform_point3(Vec3::new(leaned.x, locomotion.grounds()[i], leaned.z))
                .y;
            let (offset, turn) = self
                .ground
                .as_ref()
                .map_or_else(Default::default, |_| fit.under(i, flat));
            let clip_position = world.transform_point3(Vec3::new(leaned.x, heights[i], leaned.z))
                + Vec3::Y * offset;
            let clip_rotation = turn * world_rotation * clip_model_rotation;
            let aside = Self::aside(&feet[..set.legs().len()], i, lateral, clip_position);
            let hangs = (
                world.transform_point3(pose.model_position(l.chain()[0] as usize)),
                leg::reach(&pose, l) * self.scale,
            );
            let state = &mut feet[i];
            let down = self.contact_down(locomotion, at, i, state, heights[i] - floors[i]);
            let clip_rate = state
                .clip
                .map_or(Vec3::ZERO, |last| (clip_position - last) / self.dt);
            state.clip = Some(clip_position);
            let release =
                |(position, rotation): (Vec3, Quat), velocity: Vec3, seconds: f32, lift: f32| {
                    Some(Release {
                        start: at.tick,
                        offset: Decay::new(position - clip_position, velocity - clip_rate, seconds),
                        turn: rotation * clip_rotation.inverse(),
                        seconds,
                        lift,
                    })
                };
            let since = |r: &Release| self.ticks_since(r.start, at.tick, 0.0);
            if let Some(step) = self.stop.step.filter(|s| s.leg == i) {
                state.held = None;
                state.over = None;
                state.wait = false;
                state.release = None;
                if self.stop.redirected() {
                    state.release = release(step.to, step.velocity(self.dt), RELEASE_SECONDS, 0.0);
                } else if step.planted() {
                    let position = step.to.0;
                    state.held = Some(step.to);
                    state.lift = 0.0;
                    if soled {
                        let floor = flat - locomotion.grounds()[i] * self.scale;
                        let under = self.asked(locomotion, i, (position, world_rotation));
                        let under = (under, floor);
                        state.plant = Some(self.hold(at, step.to, &rolled[i], under, (0.0, 0.0)));
                    }
                    let (top, reach) = hangs;
                    landed[i] = Some((top, position, position.with_y(flat), reach));
                } else if let Some((p, _)) = at.feet[i].held {
                    state.left_ground = Some(p.y);
                }
                continue;
            }
            state.release = state.release.filter(|r| since(r) < r.seconds);
            // A step that a quickening body would cut short finishes first: its foot is already over
            // the place it lands on.
            let stepping = state.release.is_some_and(|r| r.stepping(since(&r)))
                || state.over.is_some_and(|o| {
                    o.swing.is_none() && self.ticks_since(o.start, at.tick, 0.0) < o.seconds
                });
            let down = down && !stepping;
            if down {
                state.over = None;
            } else if changed && state.held.is_none() {
                state.over = travels.then(|| self.arch(locomotion, at, i, 1.0));
            }
            match (state.held, down) {
                (Some((position, rotation)), true) => {
                    let (_, reach) = hangs;
                    let held = state.plant.as_ref();
                    if self.stop.step.is_none()
                        && (!reaches(hangs, position, clip_position)
                            || aside > reach * ASIDE_SHARE
                            || held.is_some_and(|plant| {
                                self.digs(plant, (position, rotation), &rolled[i])
                            }))
                    {
                        // Out of reach on the ground, or splayed: step under the leg rather than
                        // slide.
                        state.held = None;
                        state.left_ground = self.left(locomotion, i, position);
                        state.release = release(
                            (position, rotation),
                            Vec3::ZERO,
                            STEP_SECONDS,
                            STEP_HEIGHT * self.scale,
                        );
                    }
                }
                (Some((position, rotation)), false) => {
                    state.held = None;
                    state.left_ground = self.left(locomotion, i, position);
                    // An ankle that rises over the ball goes on as it was.
                    let going = match (state.plant, self.current.feet[i].held) {
                        (Some(_), Some((before, _))) => (position - before) / self.dt,
                        _ => Vec3::ZERO,
                    };
                    let stray = position - clip_position + world.transform_vector3(carried[i]);
                    let stray = stray.with_y(0.0).length() / self.scale;
                    let (seconds, lift, over) = self.lift_off(locomotion, at, i, stray);
                    state.over = over;
                    state.release = release((position, rotation), going, seconds, lift);
                }
                (None, true) => {
                    // A foot lands on the floor its loop gives it, not where a change's decaying
                    // difference shows it; one still easing out of a release lands that far off.
                    // On the ground it lands on the ground under it, turned to its normal.
                    let eased = state.release.take().and_then(|r| {
                        let (offset, left) = r.at(since(&r))?;
                        Some((offset, Quat::IDENTITY.slerp(r.turn, left)))
                    });
                    let (eased, left) = eased.unwrap_or_default();
                    let straight = eased.with_y(0.0) == Vec3::ZERO;
                    let eased = eased + fit.aims[i].0;
                    let under = if straight {
                        exact[i]
                    } else {
                        // The ground straight under where the clip has it is not under it.
                        self.asked(locomotion, i, (clip_position + eased, facing))
                    };
                    let (landing, turn) = under.map_or((offset, turn), |under| {
                        (
                            self.stands(locomotion, at.playing, i, &under) - flat,
                            ground::tilt(ground::limited(under.hit.normal)),
                        )
                    });
                    let floor = world.transform_point3(Vec3::new(leaned.x, floors[i], leaned.z))
                        + Vec3::Y * landing;
                    let clip_rotation = turn * world_rotation * clip_model_rotation;
                    let (position, rotation) = (floor + eased, left * clip_rotation);
                    // Ground out of the leg's reach, even with the hips lowered, is not held: the
                    // leg reaches towards it short of straight instead.
                    let (top, reach) = hangs;
                    let plant = soled.then(|| {
                        let floor = flat - locomotion.grounds()[i] * self.scale;
                        // A change's difference that is not shed yet has it over where it lands.
                        let over = clip_position.y + eased.y - position.y;
                        let comes = (over, clip_rate.y);
                        self.hold(at, (position, rotation), &rolled[i], (under, floor), comes)
                    });
                    if reaches(hangs, position, clip_position)
                        && plant.is_none_or(|plant| self.borne(&plant))
                    {
                        state.held = Some(plant.map_or((position, rotation), |plant| {
                            plant.at(&rolled[i], 0.0, self.scale)
                        }));
                        state.lift = (floors[i] - locomotion.grounds()[i]) * self.scale;
                        state.plant = plant;
                        if self.stop.standing()
                            && let Some(under) = under
                        {
                            fit.settle(i, flat + landing, under.hit.normal);
                        }
                        landed[i] = Some((top, position, position - Vec3::Y * landing, reach));
                    }
                }
                (None, false) => {}
            }
        }
        for (foot, lands) in feet.iter_mut().zip(lands) {
            foot.lands = lands;
            foot.plant = foot.plant.filter(|_| foot.held.is_some());
        }
        self.lower_for(locomotion, landed.iter().flatten(), &mut fit);
        self.scratch[0] = pose;
        (feet, fit)
    }

    /// Lower the hips for feet that land where the ground asks more than their clip does, from this
    /// tick, so each is drawn where it is held. Each has the top of its leg, where it landed,
    /// where it lands on level ground and its leg's reach.
    fn lower_for<'a>(
        &self,
        locomotion: &Locomotion,
        landed: impl Iterator<Item = &'a (Vec3, Vec3, Vec3, f32)>,
        fit: &mut Fit,
    ) {
        if self.ground.is_none() {
            return;
        }
        let most = ground::MAX_DROP_SHARE * locomotion.leg_reach() * self.scale;
        let extra = landed
            .map(|&(top, position, level, reach)| {
                let limit = top
                    .distance(level)
                    .max(reach * leg::STRAIGHT_SHARE * leg::STRAIGHT_SHARE);
                ground::drop_for(top, position, limit)
            })
            .fold(0.0, f32::max);
        fit.drop.value = (fit.drop.value + extra).min(most);
    }

    /// The feet of a body in the air: one that was held or solved to the ground at the tick
    /// before eases from there to its clip.
    fn leave(
        &self,
        locomotion: &Locomotion,
        at: &Snapshot,
        world: &Mat4,
        world_rotation: Quat,
        clip_feet: &[(Vec3, Quat); MAX_FEET],
        heights: &[f32; MAX_FEET],
    ) -> [Foot; MAX_FEET] {
        let mut feet = [Foot::default(); MAX_FEET];
        for (i, foot) in feet
            .iter_mut()
            .enumerate()
            .take(locomotion.set().legs().len())
        {
            let (leaned, rotation) = clip_feet[i];
            let clip = world.transform_point3(Vec3::new(leaned.x, heights[i], leaned.z));
            let before = &at.feet[i];
            foot.clip = Some(clip);
            foot.release = if let Some((position, held)) = before.held {
                let rate = before
                    .clip
                    .map_or(Vec3::ZERO, |last| (clip - last) / self.dt);
                Some(Release {
                    start: at.tick,
                    offset: Decay::new(position - clip, -rate, RELEASE_SECONDS),
                    turn: held * (world_rotation * rotation).inverse(),
                    seconds: RELEASE_SECONDS,
                    lift: 0.0,
                })
            } else {
                let since = |r: &Release| self.ticks_since(r.start, at.tick, 0.0);
                let left = before.release.filter(|r| since(r) < r.seconds);
                let leaves = self.current.at.support == Support::Ground
                    && self.ground.is_some()
                    && locomotion.sole(i).is_some();
                if leaves {
                    // What the ground asked of a swinging foot goes with it into the air.
                    let raised = Vec3::Y * self.raised(locomotion, i) + at.fit.aims[i].0;
                    let (offset, turn) = left
                        .and_then(|r| {
                            let (offset, left) = r.at(since(&r))?;
                            Some((offset, Quat::IDENTITY.slerp(r.turn, left)))
                        })
                        .unwrap_or_default();
                    Some(Release {
                        start: at.tick,
                        offset: Decay::new(raised + offset, Vec3::ZERO, RELEASE_SECONDS),
                        turn: turn * ground::tilt(at.fit.normals[i]),
                        seconds: RELEASE_SECONDS,
                        lift: 0.0,
                    })
                } else {
                    left
                }
            };
        }
        feet
    }

    /// How far the ground at the current tick has `leg`'s swinging foot over where the clip has it.
    fn raised(&self, locomotion: &Locomotion, leg: usize) -> f32 {
        let stood = Vec3::Y * locomotion.grounds()[leg];
        let flat = self.current.at.world(self.base).transform_point3(stood).y;
        self.current.fit.grounds[leg].value - flat
    }

    /// How a body on the ground gives as it lands, by as much as it fell.
    fn give(&self, fit: &mut Fit) {
        if self.current.at.support == Support::Air {
            fit.dip.rate = self
                .current
                .fit
                .fall
                .clamp(0.0, HARDEST_LANDING * self.scale);
        }
        fit.dip = fit.dip.step(0.0, self.dt, DIP_HALF_LIFE);
        fit.tuck = Damped::default();
    }

    /// How a body in the air is posed at `at`'s tick: what the ground asked of it eases away, and
    /// its legs draw up until it nears the ground again.
    fn fly(
        &self,
        locomotion: &Locomotion,
        at: &Snapshot,
        world: &Mat4,
        clip_feet: &[(Vec3, Quat); MAX_FEET],
        fit: &mut Fit,
    ) {
        let position = at.at.position;
        fit.fall = (self.current.at.position.y - position.y) / self.dt;
        let below = self.ground.as_ref().and_then(|ground| {
            let hit = ground.probe(position.x, position.z, position.y + 0.1 * self.scale)?;
            Some((position.y - hit.height).max(0.0))
        });
        let lands = below.is_some_and(|height| height < fit.fall * REACH_SECONDS);
        // A clip that plays in the air has its own legs.
        let clip = at.doing.is_some_and(|doing| !doing.ended);
        let goal = f32::from(u8::from(!clip && !lands));
        fit.tuck = fit.tuck.step(goal, self.dt, TUCK_HALF_LIFE);
        for eased in [&mut fit.pitch, &mut fit.roll] {
            *eased = eased.step(0.0, self.dt, ground::BODY_HALF_LIFE);
        }
        for eased in [&mut fit.rise, &mut fit.drop, &mut fit.dip] {
            *eased = eased.step(0.0, self.dt, TUCK_HALF_LIFE);
        }
        fit.probed = false;
        let left =
            self.current.at.support == Support::Ground && !locomotion.set().soles().is_empty();
        // The floor its clips stand on goes with the body.
        for (i, _) in locomotion.set().legs().iter().enumerate() {
            let (leaned, _) = clip_feet[i];
            let stood = Vec3::new(leaned.x, locomotion.grounds()[i], leaned.z);
            // At the tick it leaves the ground, that still has the feet where it had them.
            let raised = if left {
                self.raised(locomotion, i)
            } else {
                0.0
            };
            fit.grounds[i] = Damped {
                value: world.transform_point3(stood).y + raised,
                rate: 0.0,
            };
            if !left {
                fit.normals[i] = Vec3::Y;
                fit.aims[i] = (Vec3::ZERO, 0.0);
            }
        }
    }

    /// Fit `pose`, the body at `at`'s tick before any leg is solved, to `ground`: ask for the
    /// ground under each foot and under the stance, pitch and roll the body to the stance's
    /// plane, ease a step's change of height, and lower the hips until every foot's target is in
    /// reach. Updates `fit` and returns the ground straight under each foot.
    fn fit(
        &self,
        locomotion: &Locomotion,
        ground: &Shared,
        at: &Snapshot,
        pose: &mut Pose,
        (clip_feet, plain_feet, heights): (
            &[(Vec3, Quat); MAX_FEET],
            &[Vec3; MAX_FEET],
            &[f32; MAX_FEET],
        ),
        fit: &mut Fit,
    ) -> [Option<sole::Floor>; MAX_FEET] {
        let set = locomotion.set();
        let legs = set.legs();
        let world = at.at.world(self.base);
        let settle = |d: Damped, goal: f32, half_life: f32, first: bool| {
            if first {
                Damped {
                    value: goal,
                    rate: 0.0,
                }
            } else {
                d.step(goal, self.dt, half_life)
            }
        };
        let first = !fit.probed;
        let facing = at.at.rotation() * self.base_rotation * at.stride.shape().turn();
        let ease = 1.0 - (-std::f32::consts::LN_2 * self.dt / ground::GROUND_HALF_LIFE).exp();
        let mut exact = [None; MAX_FEET];
        let mut tops = [Vec3::ZERO; MAX_FEET];
        // The ground under each foot where its clip puts it, and a little ahead of a swinging
        // one so it rises before a step's edge rather than into it.
        for (i, l) in legs.iter().enumerate() {
            let (leaned, _) = clip_feet[i];
            let top = world.transform_point3(pose.model_position(l.chain()[0] as usize));
            let position = world.transform_point3(Vec3::new(leaned.x, heights[i], leaned.z));
            let flat = world
                .transform_point3(Vec3::new(leaned.x, locomotion.grounds()[i], leaned.z))
                .y;
            tops[i] = top;
            let aim = std::mem::take(&mut fit.aims[i]);
            // What a foot stands on is known.
            if let Some(plant) = at.feet[i].plant.filter(|_| !first) {
                let height = plant.height(position);
                let hit = GroundHit {
                    height,
                    normal: plant.normal,
                };
                exact[i] = Some(sole::Floor::whole(hit));
                let goal = self.joint_over(locomotion, i, hit);
                fit.grounds[i] = settle(fit.grounds[i], goal, ground::GROUND_HALF_LIFE, false);
                fit.normals[i] = fit.normals[i]
                    .lerp(ground::limited(plant.normal), ease)
                    .normalize_or(Vec3::Y);
                continue;
            }
            // A swinging foot with a sole is over where it is at the end of the next tick.
            let swings = at.feet[i].held.is_none() && !set.contact(at.playing, i).down(at.phase);
            let ahead = at.feet[i].clip.map(|last| (position - last).with_y(0.0));
            let soled = locomotion.sole(i).is_some();
            let ahead_of = if soled && swings { ahead } else { None };
            if !swings && let Some(lands) = at.feet[i].lands {
                fit.aims[i] = (lands.shift, 1.0);
            }
            let place = position + ahead_of.unwrap_or(fit.aims[i].0) + aim.0 * f32::from(swings);
            exact[i] = self.under(locomotion, i, (place, facing), top.y, ground);
            let stands = |floor: &sole::Floor| self.stands(locomotion, at.playing, i, floor);
            // A drop that no leg reaches down pulls no foot after it.
            let deep = flat - DEEPEST * locomotion.leg_reach() * self.scale;
            let reached = |height: f32| if soled && height < deep { flat } else { height };
            let under = exact[i]
                .as_ref()
                .map_or(flat, |floor| reached(stands(floor)));
            fit.bears[i] = exact[i].map_or([true; 2], |floor| floor.bears);
            let mut goal = under;
            let mut lowest = f32::NEG_INFINITY;
            let contact = set.contact(at.playing, i);
            if swings {
                // A swinging foot travels from the ground it left to the ground where it will
                // land, never under the ground beneath it.
                let swing = (contact.start - contact.end).rem_euclid(1.0).max(1e-3);
                let left = (contact.start - at.phase).rem_euclid(1.0);
                let progress = smooth(1.0 - left / swing);
                let landing = self.landing(locomotion, at, i, left, top.y, ground);
                fit.lands[i] = landing.filter(|_| !set.soles().is_empty());
                if let Some(landing) = landing.filter(|_| soled) {
                    // The rest of the way over the rest of the swing, however the place moves.
                    let share = ((progress - aim.1) / (1.0 - aim.1).max(1e-3)).clamp(0.0, 1.0);
                    fit.aims[i] = (aim.0.lerp(landing.shift, share), progress);
                }
                let landing = landing.map(|landing| reached(landing.height));
                let from = at.feet[i].left_ground.unwrap_or(under);
                let lift = ((heights[i] - locomotion.grounds()[i]) * self.scale).max(0.0);
                // Where the foot will be shortly, at the rate its clip carries it: a foot about
                // to cross a riser's edge rises before it rather than at it.
                let toe = locomotion
                    .sole(i)
                    .map_or(Vec3::ZERO, |[_, ball]| facing * ball * self.scale);
                let over = |ticks: f32| {
                    ahead
                        .and_then(|step| {
                            let place = position + toe + step * ticks;
                            ground
                                .probe(place.x, place.z, top.y)
                                .map(|h| self.joint_over(locomotion, i, h))
                        })
                        .map_or(under, |h| h.max(under))
                };
                // Above the ground under it and where it will be at the next tick, so a frame
                // drawn between the two is too.
                lowest = if soled { under } else { over(1.0) } - lift;
                goal = (from + (landing.unwrap_or(under) - from) * progress)
                    .max(over(ground::SWING_AHEAD / self.dt) - lift);
            }
            fit.grounds[i] = settle(fit.grounds[i], goal, ground::GROUND_HALF_LIFE, first);
            // The easing never carries a swinging foot into the ground under it, as it could
            // past a riser's edge, where the ground under the foot rises a step at once.
            fit.grounds[i].value = fit.grounds[i].value.max(lowest);
            let normal = ground::limited(exact[i].map_or(Vec3::Y, |floor| floor.hit.normal));
            fit.normals[i] = if first || fit.normals[i] == Vec3::ZERO {
                normal
            } else {
                fit.normals[i].lerp(normal, ease).normalize_or(Vec3::Y)
            };
        }
        // The plane under the stance.
        let stance = locomotion.stance();
        let mut under = [0.0; MAX_FEET];
        // The feet of two legs span no plane, and ask nothing.
        let level = legs.len() == 2 && !set.soles().is_empty();
        for (i, home) in stance.homes.iter().enumerate().filter(|_| !level) {
            let place = world.transform_point3(*home);
            // Ground beyond what the legs can reach says nothing about the body's lean.
            let most = 0.5 * locomotion.leg_reach() * self.scale;
            under[i] = ground
                .probe(place.x, place.z, tops[i].y)
                .map_or(place.y, |h| self.joint_over(locomotion, i, h))
                .clamp(place.y - most, place.y + most);
        }
        let (pitch, roll) = ground::plane(stance, &under[..stance.homes.len()], self.scale);
        fit.pitch = settle(fit.pitch, pitch, ground::BODY_HALF_LIFE, first);
        fit.roll = settle(fit.roll, roll, ground::BODY_HALF_LIFE, first);
        // A step's change of height is eased out of the body; a slope's is not.
        if !first {
            let climbed = at.at.position.y - self.current.at.position.y;
            let limit = ground::RISE_RATE * self.scale * self.dt;
            fit.rise.value -= climbed - climbed.clamp(-limit, limit);
        }
        fit.rise = fit.rise.step(0.0, self.dt, ground::RISE_HALF_LIFE);
        let shift = (at.at.rotation() * self.base_rotation).inverse() * self.stop.shift(1.0);
        ground::fit_body(
            locomotion,
            fit.pitch.value,
            fit.roll.value,
            (Vec3::Y * fit.rise.value + shift) / self.scale,
            pose,
        );
        // Lower the hips until every target is in reach.
        let (mut need, mut held_need): (f32, f32) = (0.0, 0.0);
        for (i, l) in legs.iter().enumerate() {
            let top = world.transform_point3(pose.model_position(l.chain()[0] as usize));
            let reach = leg::reach(pose, l) * self.scale;
            // Each target, and where it would be on the flat floor the clips stand on: the hips
            // lower only for what the ground asks beyond that.
            let (leaned, _) = clip_feet[i];
            let plain = plain_feet[i];
            let (target, level) = if let Some((position, _)) = at.feet[i].held {
                let flat = world
                    .transform_point3(Vec3::new(position.x, locomotion.grounds()[i], position.z))
                    .y;
                let mut level = position;
                level.y = flat + at.feet[i].lift;
                (position, level)
            } else {
                let flat = world
                    .transform_point3(Vec3::new(leaned.x, locomotion.grounds()[i], leaned.z))
                    .y;
                // A longer step is asked of the hips as the ground's own heights are.
                let level = world.transform_point3(Vec3::new(plain.x, heights[i], plain.z));
                let placed = world.transform_point3(Vec3::new(leaned.x, heights[i], leaned.z));
                let placed = placed + fit.aims[i].0;
                (placed + Vec3::Y * (fit.grounds[i].value - flat), level)
            };
            let level_distance = top.distance(level);
            let room = (reach * ground::REACH_SHARE - level_distance).max(0.0);
            let mut limit = level_distance + room * ground::EXTENSION_SHARE;
            if top.distance(target) > level_distance + 1e-4 * self.scale {
                // Where the ground asks for more, keep the target within what the leg solve can
                // reach, so a held foot is drawn where it is held.
                limit = limit.min(reach * leg::STRAIGHT_SHARE * leg::STRAIGHT_SHARE);
            }
            let wanted = ground::drop_for(top, target, limit);
            need = need.max(wanted);
            if at.feet[i].held.is_some() {
                held_need = held_need.max(wanted);
            }
        }
        let most = ground::MAX_DROP_SHARE * locomotion.leg_reach() * self.scale;
        fit.drop = settle(fit.drop, need.min(most), ground::DROP_HALF_LIFE, first);
        // A held foot moves continuously as the body moves on, so the hips keep up with it at
        // once rather than easing behind it.
        fit.drop.value = fit.drop.value.max(held_need.min(most)).clamp(0.0, most);
        ground::fit_body(
            locomotion,
            0.0,
            0.0,
            Vec3::Y * (-(fit.drop.value + fit.dip.value) / self.scale),
            pose,
        );
        fit.probed = true;
        exact
    }

    /// Where `leg`'s swinging foot will land, `left` of a cycle from now, if the body keeps its
    /// present velocity and turn rate.
    fn landing(
        &self,
        locomotion: &Locomotion,
        at: &Snapshot,
        leg: usize,
        left: f32,
        top: f32,
        ground: &Shared,
    ) -> Option<sole::Landing> {
        let step = at.at.position - self.current.at.position;
        let step = Vec3::new(step.x, 0.0, step.z);
        let turn = wrap(at.at.yaw - self.current.at.yaw);
        let went = Went {
            distance: step.length(),
            turn,
            climbed: 0.0,
        };
        let stride = at.stride.shape();
        let rate = self.advance_of(locomotion, at.playing, went, stride.length) / self.dt;
        let seconds = if rate > 1e-6 {
            (left / rate).min(ground::LANDING_HORIZON)
        } else {
            0.0
        };
        let ticks = seconds / self.dt;
        let then = Published::new(at.at.position + step * ticks, at.at.yaw + turn * ticks);
        let lands = locomotion.landing(at.playing, leg);
        let lands = if stride.plain() {
            lands
        } else {
            let turned = locomotion.hips() + stride.turn() * (lands - locomotion.hips());
            stride.place(locomotion, leg, turned)
        };
        let place = then.world(self.base).transform_point3(lands);
        let near = |known: &sole::Landing| {
            (known.clip - place).with_y(0.0).length() < SAME_LANDING * self.scale
        };
        if let Some(known) = at.feet[leg].lands.filter(near) {
            return Some(known);
        }
        let facing = then.rotation() * self.base_rotation * stride.turn();
        let shift = self.shift(locomotion, leg, (place, facing), top, ground);
        let floor = self.under(locomotion, leg, (place + shift, facing), top, ground)?;
        Some(sole::Landing {
            clip: place,
            shift,
            height: self.stands(locomotion, at.playing, leg, &floor),
        })
    }

    /// Where `leg`'s foot joint stands over the ground `hit`. The committed move stands the
    /// body's origin on the ground, and its clips stand the foot joint `grounds[leg]` above the
    /// floor at the origin, so a planted foot's sole, not its joint, meets the ground. The joint
    /// is that far from its sole along the foot's up, which turns to the ground's limited
    /// normal; the height above the ground under the joint that puts the sole on the ground's
    /// plane is that distance times the cosine between the two over the normal's upright share.
    fn joint_over(&self, locomotion: &Locomotion, leg: usize, hit: GroundHit) -> f32 {
        let normal = hit.normal.normalize_or(Vec3::Y);
        let up = ground::limited(normal);
        hit.height + locomotion.grounds()[leg] * self.scale * normal.dot(up) / normal.y.max(0.2)
    }

    /// Turn the look chain towards what the body watches at `at`'s tick, or back when it
    /// watches nothing.
    fn watch(&self, locomotion: &Locomotion, at: &Snapshot, pose: &Pose, fit: &mut Fit) {
        if locomotion.set().look().is_empty() {
            return;
        }
        let (yaw, pitch) = at.at.look.map_or((0.0, 0.0), |target| {
            let model = at.at.world(self.base).inverse().transform_point3(target);
            look::wanted(locomotion, pose, model, fit.look_yaw.value)
        });
        fit.look_yaw = fit.look_yaw.step(yaw, self.dt, look::LOOK_HALF_LIFE);
        fit.look_pitch = fit.look_pitch.step(pitch, self.dt, look::LOOK_HALF_LIFE);
    }

    /// The locomotion pose with its change and turn applied, before any leg is solved.
    fn unsolved(
        locomotion: &Locomotion,
        playing: usize,
        phase: f32,
        transition: Option<&Transition>,
        since: f32,
        turned: Turned,
        pose: &mut Pose,
    ) {
        sample(locomotion, playing, phase, pose);
        if let Some(t) = transition {
            t.apply(since, pose);
        }
        Self::turned(locomotion, turned, pose);
    }

    /// Lean and bend a sampled pose into a turn.
    fn turned(locomotion: &Locomotion, turned: Turned, pose: &mut Pose) {
        let parents = locomotion.parents();
        let Turned { bend, lean, hips } = turned;
        if hips != 0.0 {
            // The whole body turns with the hips, and the trunk turns back over them.
            let turn = Quat::from_rotation_y(hips);
            let about = locomotion.hips();
            pose.rotations[0] = turn * pose.rotations[0];
            pose.translations[0] = about + turn * (pose.translations[0] - about);
            let torso = locomotion.set().torso();
            let back = -hips / f32::from(u8::try_from(torso.len()).unwrap_or(u8::MAX)).max(1.0);
            for joint in torso {
                pose.globals(parents);
                turn_about_up(parents, pose, *joint as usize, back);
            }
        }
        // Lean rolls the whole body about the forward axis at the root, into the turn.
        let forward = locomotion.forward();
        pose.rotations[0] = Quat::from_axis_angle(forward, -lean) * pose.rotations[0];
        pose.globals(parents);
        // Each bending joint turns its subtree about model up through itself.
        for b in locomotion.set().bends() {
            let j = b.joint as usize;
            let angle = (b.share * bend).clamp(-b.limit, b.limit);
            turn_about_up(parents, pose, j, angle);
        }
        pose.globals(parents);
    }

    /// How high a step holds `leg`'s foot up at least, whatever a change carries it through.
    fn lifted(&self, locomotion: &Locomotion, leg: usize, alpha: f32) -> f32 {
        let (from, to) = (&self.previous, &self.current);
        from.feet[leg].over.map_or(0.0, |over| {
            let contact = locomotion.set().contact(from.playing, leg);
            let phase = from.phase + (to.reached - from.phase) * alpha;
            let left = if contact.down(phase) {
                0.0
            } else {
                (contact.start - phase).rem_euclid(1.0)
            };
            over.at(self.ticks_since(over.start, from.tick, alpha), left) / self.scale
        })
    }

    /// The pose at `alpha` between the last two published ticks, in model space. The entity is
    /// drawn with [`Body::presented`] on the same base.
    pub fn pose(&self, locomotion: &Locomotion, alpha: f32, pose: &mut Pose) -> PoseReport {
        let before = crate::sample::loop_poses_evaluated();
        self.locomotion_pose(locomotion, alpha, pose);
        let (from, to) = (&self.previous, &self.current);
        let alpha = alpha.clamp(0.0, 1.0);
        let mut report = PoseReport {
            locomotion_poses: u32::try_from(crate::sample::loop_poses_evaluated() - before)
                .unwrap_or(u32::MAX),
            legs_solved: 0,
            ground_queries: 0,
        };
        let presented = from.at.lerp(to.at, alpha);
        let world = presented.world(self.base);
        let inverse = world.inverse();
        let world_rotation = presented.rotation() * self.base_rotation;
        let inverse_rotation = world_rotation.inverse();
        let parents = locomotion.parents();
        let legs = locomotion.set().legs();
        let lerp = |a: f32, b: f32| a + (b - a) * alpha;
        // Where the clip puts each foot before the body is fitted to the ground.
        let turned = self.turned_at(alpha);
        let stride = from.stride.between(&to.stride, alpha);
        let mut plain_feet = [Vec3::ZERO; MAX_FEET];
        let clip_feet = Self::clip_feet(locomotion, turned, &stride, pose, &mut plain_feet);
        let mut plants = [None; MAX_FEET];
        let mut rolled = [None; MAX_FEET];
        if !locomotion.set().soles().is_empty() {
            let turned = turned.feet(locomotion);
            for (i, held) in plants.iter_mut().enumerate().take(legs.len()) {
                let foot = sole::Rolled::of(locomotion, i, pose, turned);
                *held = from.feet[i].plant.map(|plant| {
                    let since = self.ticks_since(plant.since(), from.tick, alpha);
                    plant.at(&foot, since, self.scale)
                });
                rolled[i] = Some(foot);
            }
        }
        let grounded = self.ground.is_some() && from.at.support == Support::Ground;
        let shift = inverse_rotation * self.stop.shift(alpha);
        let mut fitted = shift != Vec3::ZERO || !stride.plain();
        // A foot keeps level under a body that leans.
        fitted |= turned.lean.abs() > 1e-4 && !locomotion.set().soles().is_empty();
        let airborne = from.at.support == Support::Air;
        if grounded || airborne {
            let (a, b) = (&from.fit, &to.fit);
            let rise = lerp(a.rise.value, b.rise.value)
                - lerp(a.drop.value, b.drop.value)
                - lerp(a.dip.value, b.dip.value);
            let (pitch, roll) = (
                lerp(a.pitch.value, b.pitch.value),
                lerp(a.roll.value, b.roll.value),
            );
            fitted |= pitch.abs() + roll.abs() + rise.abs() > 1e-6;
            ground::fit_body(
                locomotion,
                pitch,
                roll,
                (Vec3::Y * rise + shift) / self.scale,
                pose,
            );
        } else if fitted {
            ground::fit_body(locomotion, 0.0, 0.0, shift / self.scale, pose);
        }
        look::turn(
            locomotion,
            lerp(from.fit.look_yaw.value, to.fit.look_yaw.value),
            lerp(from.fit.look_pitch.value, to.fit.look_pitch.value),
            pose,
        );
        for (i, l) in legs.iter().enumerate() {
            let foot = l.foot() as usize;
            let (clip, clip_rotation) = clip_feet[i];
            let solve = |pose: &mut Pose, target, rotation| {
                let hinge = locomotion.hinges().get(i).copied();
                let keep_bend = legs.len() == 2 && from.transition.is_some();
                let skeleton = (parents, locomotion.lasts());
                leg::solve_about(pose, skeleton, l, target, rotation, hinge, keep_bend);
            };
            if let Some((position, rotation)) = self.stop.sample(i, alpha) {
                let target = inverse.transform_point3(position);
                solve(pose, target, inverse_rotation * rotation);
                report.legs_solved += 1;
                continue;
            }
            // The ground under the clip's foot, as a model-space offset from the flat floor its
            // clips stand on, and the turn to its normal.
            let (offset, turn) = if grounded {
                let flat = world
                    .transform_point3(Vec3::new(clip.x, locomotion.grounds()[i], clip.z))
                    .y;
                let height = lerp(from.fit.grounds[i].value, to.fit.grounds[i].value);
                let normal = from.fit.normals[i]
                    .lerp(to.fit.normals[i], alpha)
                    .normalize_or(Vec3::Y);
                ((height - flat) / self.scale, ground::tilt(normal))
            } else {
                (0.0, Quat::IDENTITY)
            };
            let aim = from.fit.aims[i].0.lerp(to.fit.aims[i].0, alpha);
            let aim = if grounded {
                inverse_rotation * aim
            } else {
                Vec3::ZERO
            };
            // Ground that is level within rounding at the clips' own height under an unfitted
            // body leaves a swinging foot as the clip has it.
            let meets = fitted
                || aim != Vec3::ZERO
                || offset.abs() > 1e-4
                || turn.angle_between(Quat::IDENTITY) > 1e-3;
            let aim = aim / self.scale;
            let swing = clip + Vec3::Y * offset + aim;
            let swing_rotation = inverse_rotation * turn * world_rotation * clip_rotation;
            let mut lifted = self.lifted(locomotion, i, alpha);
            let target = match from.feet[i] {
                Foot {
                    held: Some(held), ..
                } => Some({
                    let (position, rotation) = plants[i].unwrap_or(held);
                    (
                        inverse.transform_point3(position),
                        inverse_rotation * rotation,
                        true,
                    )
                }),
                Foot {
                    release: Some(r), ..
                } => r
                    .at(self.ticks_since(r.start, from.tick, alpha))
                    .map(|(shifted, left)| {
                        let arc = r.arc(self.ticks_since(r.start, from.tick, alpha));
                        lifted = lifted.max(arc / self.scale);
                        let shown = world.transform_point3(swing) + shifted;
                        let rotation =
                            Quat::IDENTITY.slerp(r.turn, left) * world_rotation * swing_rotation;
                        (
                            inverse.transform_point3(shown),
                            inverse_rotation * rotation,
                            false,
                        )
                    }),
                Foot { .. } => None,
            };
            if airborne {
                let up = lerp(from.fit.tuck.value, to.fit.tuck.value).max(0.0);
                if fitted || up > 1e-4 || target.is_some() {
                    let (point, turn, _) = target.unwrap_or((clip, clip_rotation, false));
                    let point = point + Vec3::Y * up * TUCK_SHARE * locomotion.leg_reach();
                    let lateral = locomotion.forward().cross(Vec3::Y);
                    let turn = Quat::from_axis_angle(lateral, -up * TUCK_POINT) * turn;
                    solve(pose, point, turn);
                    report.legs_solved += 1;
                }
                continue;
            }
            // A change's decaying difference or a release may carry a swinging foot under the
            // ground its clips stand on: it is drawn on the ground instead. On the ground, a
            // swinging foot is solved to the clip's foot moved onto the ground under it.
            let floor = locomotion.floor(from.playing, i) + offset;
            let target = target.or_else(|| {
                if meets || rolled[i].is_some() {
                    Some((swing, swing_rotation, false))
                } else {
                    let shown = pose.model_position(foot);
                    (shown.y < floor + lifted).then(|| (shown, pose.model_rotation(foot), false))
                }
            });
            if self.stop.standing()
                && from.feet[i].held.is_none()
                && let Some((p, q)) = to.feet[i].held
            {
                // The change can end a few millimetres above the toe's final height.
                // Close that last distance over the tick, never at the next draw.
                let (point, turn, _) = target.unwrap_or((swing, swing_rotation, false));
                let amount = smooth(alpha);
                let target = point.lerp(inverse.transform_point3(p), amount);
                let rotation = turn.slerp(inverse_rotation * q, amount);
                solve(pose, target, rotation);
                report.legs_solved += 1;
            } else if let Some((target, rotation, held)) = target {
                let target = if held && grounded {
                    target
                } else if let Some(foot) = rolled[i].filter(|_| grounded) {
                    // Its heel and its ball stay over the ground, however far it tips.
                    let normal = from.fit.normals[i].lerp(to.fit.normals[i], alpha);
                    let flat = GroundHit {
                        height: 0.0,
                        normal,
                    };
                    let sole = self.joint_over(locomotion, i, flat);
                    let under = locomotion.grounds()[i] + offset - sole / self.scale + lifted;
                    let normal = inverse_rotation * normal.normalize_or(Vec3::Y);
                    target
                        + Vec3::Y * foot.sunk((target, rotation), (under, normal), to.fit.bears[i])
                } else {
                    Vec3::new(target.x, target.y.max(floor + lifted), target.z)
                };
                let target = if held {
                    target
                } else {
                    let over = lerp(from.fit.aims[i].1, to.fit.aims[i].1.max(from.fit.aims[i].1));
                    leg::eased(
                        pose,
                        l,
                        target,
                        smooth(over * 4.0) * smooth((1.0 - over) * 4.0),
                    )
                };
                solve(pose, target, rotation);
                report.legs_solved += 1;
            }
        }
        report
    }
}

/// Turn joint `j` about model up through itself.
fn turn_about_up(parents: &[Option<usize>], pose: &mut Pose, j: usize, angle: f32) {
    let above = parents[j].map_or(Quat::IDENTITY, |p| pose.model_rotation(p));
    pose.rotations[j] =
        (above.inverse() * Quat::from_rotation_y(angle) * above * pose.rotations[j]).normalize();
}

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// A body fed by a source of published ticks, posed at any tick and fraction. It advances one
/// published tick at a time to the tick asked for, and replays from `start` if asked for an
/// earlier one, so what it shows depends only on the ticks, never on how often it is drawn.
pub struct Animator<F> {
    locomotion: Arc<Locomotion>,
    entity: u64,
    base: Mat4,
    dt: f32,
    start: u64,
    source: F,
    body: Option<Body>,
    ground: Option<Arc<dyn Ground>>,
}

impl<F: Fn(u64) -> Published> Animator<F> {
    /// An animator for `entity` from tick `start`, whose committed transform at each tick is
    /// `source(tick)`.
    #[must_use]
    pub fn new(
        locomotion: Arc<Locomotion>,
        entity: u64,
        base: Mat4,
        dt: f32,
        start: u64,
        source: F,
    ) -> Self {
        Self {
            locomotion,
            entity,
            base,
            dt,
            start,
            source,
            body: None,
            ground: None,
        }
    }

    /// The same animator, its body standing on `ground`.
    #[must_use]
    pub fn on_ground(mut self, ground: Arc<dyn Ground>) -> Self {
        self.ground = Some(ground);
        self.body = None;
        self
    }

    /// The body brought to `tick`: its last two ticks are `tick - 1` and `tick`.
    pub fn at(&mut self, tick: u64) -> &Body {
        let tick = tick.max(self.start);
        if self.body.as_ref().is_some_and(|b| b.tick() > tick) {
            self.body = None;
        }
        let body = self.body.get_or_insert_with(|| {
            Body::on(
                &self.locomotion,
                self.entity,
                self.base,
                self.dt,
                self.start,
                (self.source)(self.start),
                self.ground.clone(),
            )
        });
        while body.tick() < tick {
            let next = (self.source)(body.tick() + 1);
            body.advance(&self.locomotion, next);
        }
        body
    }

    /// Pose at `alpha` between published ticks `tick` and `tick + 1`, and the transform the
    /// entity is drawn with.
    pub fn sample(&mut self, tick: u64, alpha: f32, pose: &mut Pose) -> (Published, PoseReport) {
        let locomotion = Arc::clone(&self.locomotion);
        let queries = crate::ground_queries_made();
        let body = self.at(tick + 1);
        let mut report = body.pose(&locomotion, alpha, pose);
        report.ground_queries =
            u32::try_from(crate::ground_queries_made() - queries).unwrap_or(u32::MAX);
        (body.presented(alpha), report)
    }

    /// The shared locomotion.
    #[must_use]
    pub fn locomotion(&self) -> &Locomotion {
        &self.locomotion
    }
}

/// A clip and its phase between two published ticks, before procedural layers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipPhase {
    /// Index in the rig's ordered loops.
    pub clip: usize,
    /// Position within that loop or one-shot.
    pub phase: f32,
}

/// The same tick decisions as a near body, without evaluating any joints.
pub struct Playback(Body);

impl Playback {
    /// Start on the same published sample as a near body.
    #[must_use]
    pub fn new(
        locomotion: &Locomotion,
        entity: u64,
        base: Mat4,
        dt: f32,
        tick: u64,
        at: Published,
    ) -> Self {
        Self(Body::unposed(locomotion, entity, base, dt, tick, at))
    }

    /// Consume one committed tick, even on frames skipped by the view.
    pub fn advance(&mut self, locomotion: &Locomotion, next: Published) {
        self.0.step::<false>(locomotion, next);
    }

    /// The clip shown during the last interval, including the part before a gait change.
    #[must_use]
    pub fn sample(&self, locomotion: &Locomotion, alpha: f32) -> ClipPhase {
        self.0.clip(locomotion, alpha)
    }
}
