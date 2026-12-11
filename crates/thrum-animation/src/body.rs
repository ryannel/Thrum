//! One animated body: what it plays, advanced once for each published tick, and its pose at a
//! presentation fraction between the last two.
use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use thrum_asset::animation::{LoopRole, MAX_FEET};

use crate::inertial::{Decay, Transition};
use crate::{Locomotion, Pose, Published, leg, sample::sample, wrap};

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
/// A foot that overreaches while its contact is down steps back under its leg over this many
/// seconds, and lands where its clip has it.
pub const STEP_SECONDS: f32 = 0.2;
/// How high an overreaching foot is lifted midway through its step, in metres at unit scale.
pub const STEP_HEIGHT: f32 = 0.03;
/// A foot waiting after a change of loop lands, while its contact is down, once it is drawn this
/// close above the height its loop gives it, in metres at unit scale.
pub const LAND_HEIGHT: f32 = 5e-3;

const GRAVITY: f32 = 9.81;

/// What one presentation sample cost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PoseReport {
    /// Locomotion poses evaluated: one for every sample, whatever is changing.
    pub locomotion_poses: u32,
    /// Legs solved to a held or releasing foot.
    pub legs_solved: u32,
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
            let arc = self.lift * (std::f32::consts::PI * u.max(0.0)).sin();
            (self.offset.at(since) + Vec3::Y * arc, 1.0 - smooth(u))
        })
    }

    /// Whether this is a step that has not landed yet.
    fn stepping(&self, since: f32) -> bool {
        self.lift > 0.0 && since < self.seconds
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Foot {
    /// Held at this world position and rotation.
    held: Option<(Vec3, Quat)>,
    /// Releasing since this tick from the held position and rotation, as offsets from the clip's:
    /// the position's offset decays with the rate it had, so a lifting foot starts from rest.
    release: Option<Release>,
    /// Where the clip put the foot at the last tick, in world space.
    clip: Option<Vec3>,
    /// A change of loop found this foot in the air where the new loop has it down: it lands when
    /// it reaches the floor or the change has decayed, not mid-swing.
    wait: bool,
}

/// What a body remembers at one published tick.
#[derive(Clone, Debug)]
struct Snapshot {
    tick: u64,
    at: Published,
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
    feet: [Foot; MAX_FEET],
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
    /// A body for `entity` standing at `at` on published tick `tick`. Ticks are `dt` seconds
    /// apart. `base` is the placement's own transform, whose scale scales the stride.
    #[must_use]
    pub fn new(
        locomotion: &Locomotion,
        entity: u64,
        base: Mat4,
        dt: f32,
        tick: u64,
        at: Published,
    ) -> Self {
        let offset = entity_offset(entity);
        let set = locomotion.set();
        let playing = set
            .idle()
            .or_else(|| set.travel().first().copied())
            .unwrap_or(0);
        let mut body = Self {
            dt,
            offset,
            scale: base.x_axis.truncate().length(),
            base,
            base_rotation: base.to_scale_rotation_translation().1,
            previous: Snapshot {
                tick,
                at,
                playing,
                phase: 0.0,
                reached: 0.0,
                transition: None,
                bend: Damped::default(),
                lean: Damped::default(),
                pace: Damped::default(),
                swing: Damped::default(),
                feet: [Foot::default(); MAX_FEET],
            },
            current: Snapshot {
                tick,
                at,
                playing,
                phase: 0.0,
                reached: 0.0,
                transition: None,
                bend: Damped::default(),
                lean: Damped::default(),
                pace: Damped::default(),
                swing: Damped::default(),
                feet: [Foot::default(); MAX_FEET],
            },
            scratch: Default::default(),
        };
        let phase = body.idle_phase(locomotion, playing, tick);
        body.current.phase = phase;
        body.current.reached = phase;
        body.current.feet = body.plant(locomotion, &body.current.clone());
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

    /// The playing loop's cycle phase at the current tick, in `[0, 1)`.
    #[must_use]
    pub fn phase(&self) -> f32 {
        self.current.phase.rem_euclid(1.0)
    }

    /// Whether a change is still decaying at the current tick.
    #[must_use]
    pub fn changing(&self) -> bool {
        self.current.transition.as_ref().is_some_and(|t| {
            !Transition::finished(self.ticks_since(t.start, self.current.tick, 0.0))
        })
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
            from.bend.value + (to.bend.value - from.bend.value) * alpha,
            from.lean.value + (to.lean.value - from.lean.value) * alpha,
            pose,
        );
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

    /// How far loop `index` advances under one tick's motion.
    fn advance_of(&self, locomotion: &Locomotion, index: usize, distance: f32, turn: f32) -> f32 {
        let l = locomotion.set().loops()[index];
        match l.role() {
            LoopRole::Idle => self.dt / l.duration,
            LoopRole::Travel => distance / (l.cover * self.scale),
            LoopRole::Turn => turn.abs() / l.cover,
        }
    }

    /// What plays at the next tick, from what plays now and this tick's achieved motion.
    fn choose(&self, locomotion: &Locomotion, playing: usize, speed: f32, rate: f32) -> usize {
        let set = locomotion.set();
        let loops = set.loops();
        let travel = set.travel();
        let Some(&slowest) = travel.first() else {
            return playing;
        };
        let low = loops[slowest].band_low * self.scale;
        match loops[playing].role() {
            LoopRole::Travel => {
                if speed < low * START_SHARE * 0.5 {
                    return Self::standing(locomotion, playing, rate);
                }
                let position = travel.iter().position(|&i| i == playing).unwrap_or(0);
                let l = loops[playing];
                if speed > l.band_high * self.scale * (1.0 + HYSTERESIS)
                    && let Some(&faster) = travel.get(position + 1)
                {
                    return faster;
                }
                if position > 0 && speed < l.band_low * self.scale * (1.0 - HYSTERESIS) {
                    return travel[position - 1];
                }
                playing
            }
            LoopRole::Idle | LoopRole::Turn => {
                if speed > low * START_SHARE {
                    // Start the gait whose band holds this speed.
                    return travel
                        .iter()
                        .copied()
                        .find(|&i| speed <= loops[i].band_high * self.scale)
                        .unwrap_or(*travel.last().unwrap_or(&slowest));
                }
                Self::standing(locomotion, playing, rate)
            }
        }
    }

    fn standing(locomotion: &Locomotion, playing: usize, rate: f32) -> usize {
        let set = locomotion.set();
        let turning = set.loops()[playing].role() == LoopRole::Turn;
        let threshold = if turning {
            TURN_START / 3.0
        } else {
            TURN_START
        };
        if rate.abs() > threshold
            && let Some(turn) = set.turn(rate.signum())
        {
            return turn;
        }
        set.idle().unwrap_or(playing)
    }

    /// Advance by one published tick to `next`.
    pub fn advance(&mut self, locomotion: &Locomotion, next: Published) {
        let set = locomotion.set();
        let now = self.current.clone();
        let tick = now.tick + 1;
        let step = next.position - now.at.position;
        let distance = Vec3::new(step.x, 0.0, step.z).length();
        let turn = wrap(next.yaw - now.at.yaw);
        let speed = distance / self.dt;
        let rate = turn / self.dt;
        let reached = now.phase + self.advance_of(locomotion, now.playing, distance, turn);
        let pace = now.pace.step(speed, self.dt, PACE_HALF_LIFE);
        let swing = now.swing.step(rate, self.dt, PACE_HALF_LIFE);
        let playing = self.choose(locomotion, now.playing, pace.value, swing.value);
        let mut transition = now
            .transition
            .clone()
            .filter(|t| !Transition::finished(self.ticks_since(t.start, tick, 0.0)));
        let phase = if playing == now.playing {
            if set.loops()[playing].role() == LoopRole::Idle {
                self.idle_phase(locomotion, playing, tick)
            } else {
                reached.rem_euclid(1.0)
            }
        } else {
            let phase = match set.loops()[playing].role() {
                LoopRole::Idle => self.idle_phase(locomotion, playing, tick),
                LoopRole::Travel => set
                    .matching_phase(now.playing, playing, reached)
                    .unwrap_or(self.offset),
                LoopRole::Turn => self.offset,
            };
            // Record the difference between the pose shown at this tick and the new loop's.
            // Each rate is measured over the last part of a tick, so it is the rate shown at
            // the change rather than the tick's average.
            let since = now.transition.as_ref().map(|t| {
                let at = self.ticks_since(t.start, tick, 0.0);
                (at, at - RATE_SHARE * self.dt)
            });
            let advance = self.advance_of(locomotion, playing, distance, turn);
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
            transition = Some(Arc::new(Transition::record(
                tick, dt, old, old_before, new, new_before,
            )));
            phase
        };
        let bend_goal = (rate * BEND_SECONDS).clamp(-1.0, 1.0);
        let lean_goal = (LEAN_SHARE * (speed * rate / GRAVITY).atan()).clamp(-MAX_LEAN, MAX_LEAN);
        let mut snapshot = Snapshot {
            tick,
            at: next,
            playing,
            phase,
            reached,
            transition,
            bend: now.bend.step(bend_goal, self.dt, SETTLE_HALF_LIFE),
            lean: now.lean.step(lean_goal, self.dt, SETTLE_HALF_LIFE),
            pace,
            swing,
            feet: now.feet,
        };
        snapshot.feet = self.plant(locomotion, &snapshot);
        self.previous = std::mem::replace(&mut self.current, snapshot);
    }

    /// The feet at `at`'s tick: hold a foot that lands, keep one that stays down, and release
    /// one that lifts or whose leg would overreach.
    fn plant(&mut self, locomotion: &Locomotion, at: &Snapshot) -> [Foot; MAX_FEET] {
        let set = locomotion.set();
        let mut pose = std::mem::take(&mut self.scratch[0]);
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
            0.0,
            0.0,
            &mut pose,
        );
        let mut heights = [0.0; MAX_FEET];
        for (i, l) in set.legs().iter().enumerate() {
            heights[i] = pose.model_position(l.foot() as usize).y;
        }
        // During a change the shown feet carry its decaying difference: the loop's own height for
        // a foot is the floor it lands on.
        let mut floors = heights;
        if at.transition.is_some() {
            let mut clip = std::mem::take(&mut self.scratch[1]);
            sample(locomotion, at.playing, at.phase, &mut clip);
            clip.globals(locomotion.parents());
            for (i, l) in set.legs().iter().enumerate() {
                floors[i] = clip.model_position(l.foot() as usize).y;
            }
            self.scratch[1] = clip;
        }
        Self::turned(locomotion, at.bend.value, at.lean.value, &mut pose);
        let world = at.at.world(self.base);
        let world_rotation = at.at.rotation() * self.base_rotation;
        let mut feet = at.feet;
        let changed = self.current.playing != at.playing;
        for (i, l) in set.legs().iter().enumerate() {
            let foot = l.foot() as usize;
            let leaned = pose.model_position(foot);
            let clip_position = world.transform_point3(Vec3::new(leaned.x, heights[i], leaned.z));
            let clip_rotation = world_rotation * pose.model_rotation(foot);
            let down = set.contact(at.playing, i).down(at.phase);
            let state = &mut feet[i];
            if changed && down && !set.contact(self.current.playing, i).down(at.reached) {
                state.wait = true;
            }
            let clip_rate = state
                .clip
                .map_or(Vec3::ZERO, |last| (clip_position - last) / self.dt);
            state.clip = Some(clip_position);
            // A waiting foot lands as soon as landing cannot stop it short or slide it: when it
            // reaches the floor, or when the change has decayed and the shown foot is the clip's
            // own planted foot. A loop that holds the foot down for its whole cycle, as the idle
            // does, therefore still takes it.
            let settled = at
                .transition
                .as_ref()
                .is_none_or(|t| Transition::finished(self.ticks_since(t.start, at.tick, 0.0)));
            // Reaching the floor is a landing after the change, not at it, so the change itself
            // keeps the foot's rate.
            let touched = !changed && heights[i] - floors[i] < LAND_HEIGHT * self.scale;
            if !down || settled || touched {
                state.wait = false;
            }
            let down = down && !state.wait;
            let release = |position: Vec3, rotation: Quat, seconds: f32, lift: f32| {
                Some(Release {
                    start: at.tick,
                    offset: Decay::new(position - clip_position, -clip_rate, seconds),
                    turn: rotation * clip_rotation.inverse(),
                    seconds,
                    lift,
                })
            };
            let since = |r: &Release| self.ticks_since(r.start, at.tick, 0.0);
            if let Some(r) = state.release
                && since(&r) >= r.seconds
            {
                state.release = None;
            }
            let stepping = state.release.is_some_and(|r| r.stepping(since(&r)));
            let down = down && !stepping;
            match (state.held, down) {
                (Some((position, rotation)), true) => {
                    let top = world.transform_point3(pose.model_position(l.chain()[0] as usize));
                    let reach = leg::reach(&pose, l) * self.scale;
                    // A clip may stand on a straight leg: what it reaches itself is never an
                    // overreach, up to the leg's full length.
                    let own = top.distance(clip_position).min(reach);
                    if top.distance(position)
                        > own.max(reach * OVERREACH_SHARE) + reach * OVERREACH_SLACK
                    {
                        // Out of reach on the ground: step under the leg rather than slide.
                        state.held = None;
                        state.release =
                            release(position, rotation, STEP_SECONDS, STEP_HEIGHT * self.scale);
                    }
                }
                (Some((position, rotation)), false) => {
                    state.held = None;
                    state.release = release(position, rotation, RELEASE_SECONDS, 0.0);
                }
                (None, true) => {
                    // A foot lands on the floor its loop gives it, not where a change's decaying
                    // difference shows it; one still easing out of a release lands that far off.
                    let floor = world.transform_point3(Vec3::new(leaned.x, floors[i], leaned.z));
                    let (position, rotation) = match state
                        .release
                        .take()
                        .and_then(|r| r.at(since(&r)).map(|shown| (r, shown)))
                    {
                        Some((r, (offset, left))) => (
                            floor + offset,
                            Quat::IDENTITY.slerp(r.turn, left) * clip_rotation,
                        ),
                        None => (floor, clip_rotation),
                    };
                    state.held = Some((position, rotation));
                }
                (None, false) => {}
            }
        }
        self.scratch[0] = pose;
        feet
    }

    /// The locomotion pose with its change and turn applied, before any leg is solved.
    #[expect(clippy::too_many_arguments, reason = "the inputs of one evaluation")]
    fn unsolved(
        locomotion: &Locomotion,
        playing: usize,
        phase: f32,
        transition: Option<&Transition>,
        since: f32,
        bend: f32,
        lean: f32,
        pose: &mut Pose,
    ) {
        sample(locomotion, playing, phase, pose);
        if let Some(t) = transition {
            t.apply(since, pose);
        }
        Self::turned(locomotion, bend, lean, pose);
    }

    /// Lean and bend a sampled pose into a turn.
    fn turned(locomotion: &Locomotion, bend: f32, lean: f32, pose: &mut Pose) {
        let parents = locomotion.parents();
        // Lean rolls the whole body about the forward axis at the root, into the turn.
        let forward = locomotion.forward();
        pose.rotations[0] = Quat::from_axis_angle(forward, -lean) * pose.rotations[0];
        pose.globals(parents);
        // Each bending joint turns its subtree about model up through itself.
        for b in locomotion.set().bends() {
            let j = b.joint as usize;
            let angle = (b.share * bend).clamp(-b.limit, b.limit);
            let above = parents[j].map_or(Quat::IDENTITY, |p| pose.model_rotation(p));
            pose.rotations[j] =
                (above.inverse() * Quat::from_rotation_y(angle) * above * pose.rotations[j])
                    .normalize();
        }
        pose.globals(parents);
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
        };
        let presented = from.at.lerp(to.at, alpha);
        let world = presented.world(self.base);
        let inverse = world.inverse();
        let world_rotation = presented.rotation() * self.base_rotation;
        let inverse_rotation = world_rotation.inverse();
        let parents = locomotion.parents();
        for (i, l) in locomotion.set().legs().iter().enumerate() {
            let foot = l.foot() as usize;
            let target = match from.feet[i] {
                Foot {
                    held: Some((position, rotation)),
                    ..
                } => Some((
                    inverse.transform_point3(position),
                    inverse_rotation * rotation,
                )),
                Foot {
                    release: Some(r), ..
                } => r
                    .at(self.ticks_since(r.start, from.tick, alpha))
                    .map(|(offset, left)| {
                        let shown = world.transform_point3(pose.model_position(foot)) + offset;
                        let rotation = Quat::IDENTITY.slerp(r.turn, left)
                            * world_rotation
                            * pose.model_rotation(foot);
                        (inverse.transform_point3(shown), inverse_rotation * rotation)
                    }),
                Foot { .. } => None,
            };
            // A change's decaying difference or a release may carry a swinging foot under the
            // ground its clips stand on: it is drawn on the ground instead.
            let ground = locomotion.grounds()[i];
            let target = target.or_else(|| {
                let shown = pose.model_position(foot);
                (shown.y < ground).then(|| (shown, pose.model_rotation(foot)))
            });
            if let Some((target, rotation)) = target {
                let target = Vec3::new(target.x, target.y.max(ground), target.z);
                leg::solve(pose, parents, l, target, rotation);
                report.legs_solved += 1;
            }
        }
        report
    }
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
        }
    }

    /// The body brought to `tick`: its last two ticks are `tick - 1` and `tick`.
    pub fn at(&mut self, tick: u64) -> &Body {
        let tick = tick.max(self.start);
        if self.body.as_ref().is_some_and(|b| b.tick() > tick) {
            self.body = None;
        }
        let body = self.body.get_or_insert_with(|| {
            Body::new(
                &self.locomotion,
                self.entity,
                self.base,
                self.dt,
                self.start,
                (self.source)(self.start),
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
        let body = self.at(tick + 1);
        let report = body.pose(&locomotion, alpha, pose);
        (body.presented(alpha), report)
    }

    /// The shared locomotion.
    #[must_use]
    pub fn locomotion(&self) -> &Locomotion {
        &self.locomotion
    }
}
