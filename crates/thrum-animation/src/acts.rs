//! What a body does over what its legs do (ANIMATION mechanism 8): a clip on the upper body or on
//! all of it, an arm held in a pose, a chest that aims, a head that looks, and a flinch.
//!
//! [`Body`](crate::Body) poses the walk and knows nothing of this. [`Acts`] takes that pose, or any
//! other the caller has, and lays the rest over it. A change of what plays is inertialised as a
//! change of gait is, and everything else is eased, so nothing jumps. Like a body it advances once
//! for each published tick and is posed between the last two.
use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use thrum_asset::animation::{Clip, JointTransform, Leg};

use crate::{
    Locomotion, Pose,
    inertial::{LONGEST_TRANSITION_SECONDS, Transition},
    leg,
};

/// An arm takes its pose and leaves it with this half-life, in seconds.
const ARM_HALF_LIFE: f32 = 0.1;
/// The chest comes round to an aim with this half-life, and follows one that moves with the next.
const AIM_HALF_LIFE: f32 = 0.07;
const FOLLOW_HALF_LIFE: f32 = 0.03;
/// How far the chest turns to an aim, to a side and up or down, in radians: 70 degrees.
const AIM_REACH: f32 = 1.22;
/// How much of an aim up or down the back takes. The shoulders take the rest.
const BACK_SHARE: f32 = 0.4;
/// The longest that a clip on the upper body takes to come and go, and one on all of it, as so many
/// times the blend that it is played with.
const OVER_BLENDS: f32 = 1.1;
const WHOLE_BLENDS: f32 = 1.75;
/// The blend of what no clip says one for, in seconds: a fall, or another thing to hold.
const BLEND: f32 = 0.2;
/// An arm that a clip turns by more than this, in radians, is the clip's while it plays.
const MOVES: f32 = 0.35;
/// How far a push of one metre a second bends the back, in radians, and the most it bends.
const FLINCH: f32 = 0.22;
const MOST_FLINCH: f32 = 0.95;
/// How fast a flinch swings, in radians a second, and how much of it each swing keeps.
const FLINCH_RATE: f32 = 9.5;
const FLINCH_DAMPING: f32 = 0.42;
/// A flinch is over after this many seconds.
pub const FLINCH_SECONDS: f32 = 1.4;

/// What a clip does at its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    /// It starts again.
    Loops,
    /// The body goes back to what it did.
    Leaves,
    /// The body stays as the clip leaves it.
    Stays,
}

/// A clip that a body plays over its walk or in place of it.
#[derive(Clone, Debug)]
pub struct Act {
    /// The clip.
    pub clip: Arc<Clip>,
    /// Names this playing of it: another key starts it again.
    pub key: u128,
    /// How far into it the tick is, in seconds of the clip.
    pub seconds: f32,
    /// How fast it goes, and 1 as it was made.
    pub rate: f32,
    /// What it does at its end.
    pub ends: Ends,
    /// It has the whole body, and else what the legs do not carry.
    pub whole: bool,
    /// How long it takes to come and to go, in seconds.
    pub blend: f32,
}

/// What a body is asked to do at one tick.
#[derive(Clone, Debug, Default)]
pub struct Asked {
    /// The clip that plays.
    pub act: Option<Act>,
    /// The pose each arm is held in, the left one's first.
    pub arms: [Option<Arc<Clip>>; 2],
    /// Where the chest aims, in the model's own space.
    pub aim: Option<Vec3>,
    /// Where the head looks, in the same.
    pub look: Option<Vec3>,
    /// Which pose lies under it all: 0 for the body's walk. Another is changed to as a clip is.
    pub under: u128,
    /// The set that the body walks by, as [`Body::set`](crate::Body::set) has it.
    pub set: usize,
}

impl Asked {
    /// Whether nothing is asked but to walk.
    #[must_use]
    pub fn rests(&self) -> bool {
        self.act.is_none()
            && self.arms.iter().all(Option::is_none)
            && self.aim.is_none()
            && self.look.is_none()
            && self.under == 0
    }

    /// Whether what plays has the arms and the head too: a roll, a fall, a last breath.
    fn quiet(&self) -> bool {
        let act = self.act.as_ref();
        act.is_some_and(|act| act.whole && act.ends != Ends::Loops) || self.under != 0
    }
}

thread_local! {
    /// The pose of a clip on its way into another, kept for the next.
    static SCRATCH: std::cell::RefCell<Pose> = std::cell::RefCell::default();
}

/// Which end of the tick that has just passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Its start.
    Start,
    /// Its end.
    End,
}

/// A blow that a body took, as the picture shows it.
#[derive(Clone, Copy, Debug)]
pub struct Flinch {
    /// The way it pushes, in the model's own space, in metres a second.
    pub push: Vec3,
    /// How long ago it was, in seconds.
    pub since: f32,
}

/// The joints of a skeleton by what this asks of them.
#[derive(Debug, Default)]
pub(crate) struct Parts {
    /// Every joint that is neither a leg's nor carries one, parents first.
    over: Vec<usize>,
    /// Those of them that hang from one that is not.
    roots: Vec<usize>,
    /// The arm that each joint is of, or neither.
    arm_of: Vec<Option<usize>>,
    arms: Vec<ArmParts>,
    /// Where the eyes are as each set's idle stands.
    eyes: Vec<Vec3>,
}

#[derive(Debug)]
struct ArmParts {
    /// All of it, from the collar bone to the fingertips.
    joints: Vec<usize>,
    /// The upper arm, the forearm and the hand as a chain that is solved as a leg is.
    chain: Leg,
    /// Where the shoulder is as the body stands.
    shoulder: Vec3,
}

impl Parts {
    pub(crate) fn new(locomotion: &Locomotion) -> Self {
        let set = locomotion.set();
        let parents = locomotion.parents();
        let mut under = vec![false; parents.len()];
        for leg in set.legs() {
            let top = leg.chain()[0] as usize;
            let mut up = Some(top);
            while let Some(joint) = up {
                under[joint] = true;
                up = parents[joint];
            }
            for (joint, under) in under.iter_mut().enumerate().skip(top) {
                *under |= hangs(parents, joint, top);
            }
        }
        let over: Vec<usize> = (0..parents.len()).filter(|&joint| !under[joint]).collect();
        let free = |joint: &&usize| parents[**joint].is_none_or(|parent| under[parent]);
        let mut pose = Pose::default();
        let mut stood = |index: usize| {
            crate::sample::sample(locomotion, index, 0.0, &mut pose);
            pose.globals(parents);
            pose.clone()
        };
        let idle = stood(set.idle().unwrap_or(0));
        let arms = set.arms().iter().map(|arm| {
            let from = arm.from as usize;
            ArmParts {
                joints: (from..parents.len())
                    .filter(|&joint| hangs(parents, joint, from))
                    .collect(),
                chain: Leg {
                    name: [0; 32],
                    joints: [arm.joints[0], arm.joints[1], arm.joints[2], 0],
                    segments: 2,
                },
                shoulder: idle.model_position(arm.joints[0] as usize),
            }
        });
        let arms: Vec<ArmParts> = arms.collect();
        let arm_of = |joint: usize| arms.iter().position(|arm| arm.joints.contains(&joint));
        let head = set.sockets().iter().find(|socket| socket.name() == "HEAD");
        let eyes = head.map(|head| {
            let sets = 0..set.set_count();
            let eyes = sets.map(|own| {
                let index = set.idle_in(own).or(set.idle()).unwrap_or(0);
                let head_at = stood(index).model[head.joint as usize];
                head_at.transform_point3(Vec3::from(head.at))
            });
            eyes.collect()
        });
        Self {
            roots: over.iter().filter(free).copied().collect(),
            over,
            arm_of: (0..parents.len()).map(arm_of).collect(),
            arms,
            eyes: eyes.unwrap_or_default(),
        }
    }
}

fn hangs(parents: &[Option<usize>], joint: usize, over: usize) -> bool {
    let mut up = Some(joint);
    while let Some(here) = up {
        if here == over {
            return true;
        }
        up = parents[here];
    }
    false
}

/// A clip on its way through a body.
#[derive(Clone, Debug)]
struct Playing {
    act: Act,
    /// The arms that it takes from what they hold.
    takes: [bool; 2],
    /// Counts the clips that have begun: another start is another clip.
    count: u32,
}

impl Playing {
    /// Whether `act`, a tick after this was stepped on by one, is still the same playing of it.
    fn goes_on(&self, act: &Act, dt: f32) -> bool {
        let long = self.act.clip.duration();
        let mut off = act.seconds - self.act.seconds;
        if act.ends == Ends::Loops && long > 0.0 {
            off -= (off / long).round() * long;
        }
        self.act.key == act.key
            && (off.abs() <= 1.5 * dt * act.rate.abs().max(1.0)
                || !(0.0..long).contains(&self.act.seconds))
    }
}

#[derive(Clone, Debug, Default)]
struct Hold {
    clip: Option<Arc<Clip>>,
    /// How far into the clip it is.
    seconds: f32,
    share: Damped,
}

/// A critically damped approach.
#[derive(Clone, Copy, Debug, Default)]
struct Damped {
    value: f32,
    rate: f32,
}

impl Damped {
    fn step(self, goal: f32, dt: f32, half_life: f32) -> Self {
        let stiff = 2.0 * std::f32::consts::LN_2 / half_life;
        let off = self.value - goal;
        let pull = self.rate + off * stiff;
        let fade = (-stiff * dt).exp();
        Self {
            value: goal + (off + pull * dt) * fade,
            rate: (self.rate - pull * stiff * dt) * fade,
        }
    }
}

#[derive(Clone, Debug, Default)]
struct State {
    playing: Option<Playing>,
    holds: [Hold; 2],
    /// The way it aims, to the left and up, and how much of it.
    aim: [Damped; 2],
    aims: Damped,
    look: [Damped; 2],
    under: u128,
    change: Option<Change>,
}

#[derive(Clone, Debug)]
struct Change {
    difference: Arc<Transition>,
    /// Seconds since it began, at the tick.
    since: f32,
}

/// What one body does over its walk, advanced by published ticks.
#[derive(Clone, Debug)]
pub struct Acts {
    dt: f32,
    previous: State,
    current: State,
}

impl Acts {
    /// For a body whose ticks are `dt` seconds apart.
    #[must_use]
    pub fn new(dt: f32) -> Self {
        Self {
            dt,
            previous: State::default(),
            current: State::default(),
        }
    }

    /// The same for one that comes to be doing what is `asked`: nothing is eased.
    #[must_use]
    pub fn doing(locomotion: &Locomotion, asked: &Asked, dt: f32) -> Self {
        let mut state = State::default();
        let arms = !asked.quiet();
        for (hold, clip) in state.holds.iter_mut().zip(&asked.arms) {
            hold.clip.clone_from(clip);
            hold.share.value = f32::from(u8::from(arms && clip.is_some()));
        }
        // Long enough for every eased part to have come to rest.
        for _ in 0..4 {
            state.aim_at(locomotion, asked, 10.0);
        }
        state.take(locomotion, asked, dt);
        Self {
            dt,
            previous: state.clone(),
            current: state,
        }
    }

    /// Whether it adds nothing to the pose under it.
    #[must_use]
    pub fn rests(&self) -> bool {
        self.previous.rests() && self.current.rests()
    }

    /// Whether a clip has the whole body in the picture of this tick, so that the feet are where
    /// the clip has them.
    #[must_use]
    pub fn whole(&self) -> bool {
        self.previous.whole() || self.previous.under != 0
    }

    /// What lies under it in the picture of this tick, by the name it was asked for.
    #[must_use]
    pub fn under(&self) -> u128 {
        self.previous.under
    }

    /// The clip that plays, as its caller keyed it.
    #[must_use]
    pub fn playing(&self) -> Option<u128> {
        self.current.playing.as_ref().map(|on| on.act.key)
    }

    /// Advance by one tick to what is `asked`. `body` gives the poses that lie under it at either
    /// end of the tick that has passed, for what lay under it then, by its name, and for what lies
    /// under it from now on.
    pub fn advance(
        &mut self,
        locomotion: &Locomotion,
        asked: &Asked,
        body: &mut dyn FnMut(u128, End, &mut Pose),
    ) {
        let dt = self.dt;
        let before = self.current.clone();
        let mut next = before.stepped(dt);
        next.aim_at(locomotion, asked, dt);
        let quiet = asked.quiet();
        for (hold, clip) in next.holds.iter_mut().zip(&asked.arms) {
            let same = |own: &Arc<Clip>, clip| Arc::ptr_eq(own, clip);
            if let Some(clip) = clip
                && !hold.clip.as_ref().is_some_and(|own| same(own, clip))
            {
                hold.seconds = 0.0;
                hold.clip = Some(Arc::clone(clip));
            }
            let goal = f32::from(u8::from(clip.is_some() && !quiet));
            hold.share = hold.share.step(goal, dt, ARM_HALF_LIFE);
            if clip.is_none() && hold.share.value < 1e-3 {
                *hold = Hold::default();
            }
        }
        next.take(locomotion, asked, dt);
        // An arm that goes from one thing to the next is eased as a clip is.
        let swapped = before.holds.iter().zip(&next.holds).any(|(from, to)| {
            let clips = from.clip.as_ref().zip(to.clip.as_ref());
            clips.is_some_and(|(from, to)| !Arc::ptr_eq(from, to)) && from.share.value > 0.05
        });
        let key = |state: &State| state.playing.as_ref().map(|on| (on.act.key, on.count));
        if key(&next) != key(&before) || next.under != before.under || swapped {
            next.change = Some(self.change(locomotion, &before, &next, body));
        }
        self.previous = std::mem::replace(&mut self.current, next);
    }

    /// The difference between what was shown until now and what is shown from now on.
    fn change(
        &self,
        locomotion: &Locomotion,
        before: &State,
        next: &State,
        body: &mut dyn FnMut(u128, End, &mut Pose),
    ) -> Change {
        let mut poses: [Pose; 4] = Default::default();
        let [old, old_before, new, new_before] = &mut poses;
        let dt = self.dt;
        body(before.under, End::End, old);
        before.towards(next, 1.0).lay(locomotion, dt, old);
        body(before.under, End::Start, old_before);
        before.lay(locomotion, 0.0, old_before);
        let mut from = next.clone();
        from.change = None;
        body(next.under, End::End, new);
        from.lay(locomotion, 0.0, new);
        // What comes next, a tick sooner and eased as far as it was then.
        from.aim = before.aim;
        from.aims = before.aims;
        from.look = before.look;
        for (own, was) in from.holds.iter_mut().zip(&before.holds) {
            own.share = was.share;
        }
        body(next.under, End::Start, new_before);
        from.lay(locomotion, -dt, new_before);
        let whole = before.whole() || next.whole() || before.under != next.under;
        let plays = next.playing.as_ref().or(before.playing.as_ref());
        let blend = plays.map_or(BLEND, |on| on.act.blend);
        let longest = if before.under != 0 && next.under != before.under {
            // It lay however it fell, which may be the other way round.
            LONGEST_TRANSITION_SECONDS
        } else {
            blend * if whole { WHOLE_BLENDS } else { OVER_BLENDS }
        };
        let own = |_| None;
        let difference = Transition::record(0, dt, old, old_before, new, new_before, longest, own);
        Change {
            difference: Arc::new(difference),
            since: 0.0,
        }
    }

    /// Lay what the body does over `pose`, which is what lies under it at `alpha` between the last
    /// two ticks. The pose's matrices follow.
    pub fn pose(&self, locomotion: &Locomotion, alpha: f32, flinches: &[Flinch], pose: &mut Pose) {
        if self.rests() && flinches.is_empty() {
            return;
        }
        let shown = self.previous.towards(&self.current, alpha);
        shown.lay(locomotion, alpha * self.dt, pose);
        if !shown.whole() && shown.under == 0 {
            for flinch in flinches {
                bend(locomotion, *flinch, pose);
            }
        }
    }
}

impl State {
    fn rests(&self) -> bool {
        self.playing.is_none()
            && self.change.is_none()
            && self.under == 0
            && self.holds.iter().all(|hold| hold.clip.is_none())
            && self.aims.value < 1e-3
            && self.look.iter().all(|way| way.value.abs() < 1e-4)
    }

    fn whole(&self) -> bool {
        self.playing.as_ref().is_some_and(|on| on.act.whole)
    }

    /// The same things one tick later.
    fn stepped(&self, dt: f32) -> Self {
        let mut next = self.clone();
        if let Some(on) = &mut next.playing {
            on.act.seconds += dt * on.act.rate;
        }
        for hold in &mut next.holds {
            hold.seconds += dt;
        }
        if let Some(change) = &mut next.change {
            change.since += dt;
        }
        next.change = next
            .change
            .filter(|change| !change.difference.finished(change.since));
        next
    }

    /// The eased parts of a state on the way to the next.
    fn towards(&self, to: &Self, alpha: f32) -> Self {
        let lerp = |a: Damped, b: Damped| Damped {
            value: a.value + (b.value - a.value) * alpha,
            rate: 0.0,
        };
        let mut shown = self.clone();
        for (own, to) in shown.holds.iter_mut().zip(&to.holds) {
            own.share = lerp(own.share, to.share);
            // One that is taken up at this tick comes in as it eases.
            if own.clip.is_none() {
                own.clip.clone_from(&to.clip);
            }
        }
        shown.aims = lerp(self.aims, to.aims);
        for (own, to) in shown.aim.iter_mut().zip(&to.aim) {
            *own = lerp(*own, *to);
        }
        for (own, to) in shown.look.iter_mut().zip(&to.look) {
            *own = lerp(*own, *to);
        }
        shown
    }

    /// Take up the clip that is asked for, or let one go that has ended.
    fn take(&mut self, locomotion: &Locomotion, asked: &Asked, dt: f32) {
        self.under = asked.under;
        let over = |act: &Act| act.ends == Ends::Leaves && act.seconds >= act.clip.duration();
        let Some(act) = &asked.act else {
            self.playing = None;
            return;
        };
        if over(act) {
            self.playing = None;
            return;
        }
        match &mut self.playing {
            Some(on) if on.goes_on(act, dt) => on.act = act.clone(),
            on => {
                *on = Some(Playing {
                    takes: takes(locomotion, &act.clip),
                    act: act.clone(),
                    count: on.as_ref().map_or(0, |on| on.count + 1),
                });
            }
        }
    }

    /// Ease the chest and the head to what they are asked to face.
    fn aim_at(&mut self, locomotion: &Locomotion, asked: &Asked, dt: f32) {
        let quiet = asked.quiet();
        let aim = asked.aim.filter(|_| !quiet);
        if let Some(target) = aim {
            let arms = self.holds.iter().map(|hold| hold.clip.as_ref());
            let wanted = aimed(locomotion, arms, target, self.aim[0].value);
            if self.aims.value < 1e-3 && self.aims.rate.abs() < 1e-3 {
                self.aim = wanted.map(|value| Damped { value, rate: 0.0 });
            } else {
                for (way, wanted) in self.aim.iter_mut().zip(wanted) {
                    *way = way.step(wanted, dt, FOLLOW_HALF_LIFE);
                }
            }
        }
        let goal = f32::from(u8::from(aim.is_some()));
        self.aims = self.aims.step(goal, dt, AIM_HALF_LIFE);
        // What the chest has turned already the neck need not. One that aims looks along it.
        let share = self.aims.value;
        let look = asked.look.filter(|_| !quiet);
        let wanted = look.or(aim).map_or([0.0; 2], |target| {
            let eyes = &locomotion.acts().eyes;
            let from = eyes.get(asked.set).or(eyes.first());
            let from = from.copied().unwrap_or_default();
            let held = self.look[0].value;
            let [yaw, pitch] = faced(locomotion.forward(), target - from);
            let span: f32 = locomotion
                .set()
                .look()
                .iter()
                .map(|joint| joint.limit)
                .sum();
            let yaw = behind(yaw - self.aim[0].value * share, held, span);
            let pitch = pitch - self.aim[1].value * share * BACK_SHARE;
            [yaw, pitch.clamp(-0.6 * span, 0.6 * span)]
        });
        for (way, wanted) in self.look.iter_mut().zip(wanted) {
            *way = way.step(wanted, dt, crate::LOOK_HALF_LIFE);
        }
    }

    /// Lay the state over `pose`, `later` seconds after its tick.
    fn lay(&self, locomotion: &Locomotion, later: f32, pose: &mut Pose) {
        let parents = locomotion.parents();
        let parts = locomotion.acts();
        let mut own = SCRATCH.take();
        let mut takes = [false; 2];
        if let Some(on) = &self.playing {
            let act = &on.act;
            let looping = act.ends == Ends::Loops;
            sample(&act.clip, act.seconds + later * act.rate, looping, &mut own);
            own.globals(parents);
            if act.whole {
                pose.rotations.clone_from(&own.rotations);
                pose.translations.clone_from(&own.translations);
                pose.scales.clone_from(&own.scales);
                pose.model.clone_from(&own.model);
            } else {
                takes = on.takes;
                let holds = |arm: usize| !takes[arm] && self.holds[arm].share.value > 0.0;
                let held = |joint: usize| parts.arm_of[joint].is_some_and(holds);
                for &joint in &parts.over {
                    if held(joint) {
                        continue;
                    }
                    pose.rotations[joint] = own.rotations[joint];
                    if !parts.roots.contains(&joint) {
                        pose.translations[joint] = own.translations[joint];
                    }
                    pose.scales[joint] = own.scales[joint];
                }
                // The back is turned in the body's space, so that a swaying hip does not tip it.
                for &joint in &parts.roots {
                    if let Some(above) = parents[joint] {
                        let above = pose.model_rotation(above);
                        let turned = own.model_rotation(joint);
                        pose.rotations[joint] = (above.inverse() * turned).normalize();
                    }
                }
                pose.globals(parents);
            }
        }
        let aims = self.aims.value.clamp(0.0, 1.0);
        let [yaw, pitch] = [0, 1].map(|way: usize| self.aim[way].value * aims);
        if aims > 1e-3 {
            let torso = locomotion.set().torso();
            let count = f32::from(u8::try_from(torso.len()).unwrap_or(u8::MAX)).max(1.0);
            let own = [yaw / count, pitch * BACK_SHARE / count];
            let mut at = 0.0;
            for &joint in torso {
                at += own[0];
                turn(locomotion, joint as usize, at, own, pose);
            }
        }
        self.arms(
            locomotion,
            later,
            (yaw, pitch, aims),
            takes,
            (&mut own, pose),
        );
        SCRATCH.set(own);
        let [side, up] = [0, 1].map(|way: usize| self.look[way].value);
        if side.abs() + up.abs() > 1e-4 {
            crate::look::turn(locomotion, side, up, pose);
        }
        if let Some(change) = &self.change {
            change.difference.apply(change.since + later, pose);
        }
        pose.globals(parents);
    }

    /// Hold the arms in their poses, along the aim as far as the body aims.
    fn arms(
        &self,
        locomotion: &Locomotion,
        later: f32,
        (yaw, pitch, aims): (f32, f32, f32),
        takes: [bool; 2],
        (own, pose): (&mut Pose, &mut Pose),
    ) {
        let parents = locomotion.parents();
        let parts = locomotion.acts();
        let lateral = locomotion.forward().cross(Vec3::Y);
        let along = Quat::from_rotation_y(yaw) * Quat::from_axis_angle(lateral, pitch);
        // Where each hand is in the clip that holds it.
        let mut held: [Option<Mat4>; 2] = [None; 2];
        for (side, (arm, hold)) in parts.arms.iter().zip(&self.holds).enumerate() {
            let share = hold.share.value.clamp(0.0, 1.0);
            let top = arm.chain.joints[0] as usize;
            if takes[side] {
                // The clip has the arm, and what the chest's turn leaves of the aim goes to it.
                if aims > 1e-3 && share > 1e-3 {
                    let above = parents[top].map_or(Quat::IDENTITY, |up| pose.model_rotation(up));
                    let rest = Quat::from_axis_angle(
                        Quat::from_rotation_y(yaw) * lateral,
                        pitch * (1.0 - BACK_SHARE),
                    );
                    pose.rotations[top] =
                        (above.inverse() * rest * above * pose.rotations[top]).normalize();
                    pose.globals_of(parents, top..=locomotion.lasts()[top]);
                }
                continue;
            }
            let Some(clip) = hold.clip.as_ref().filter(|_| share > 1e-4) else {
                continue;
            };
            sample(clip, hold.seconds + later, true, own);
            own.globals(parents);
            for &joint in &arm.joints {
                let mut wanted = own.rotations[joint];
                if joint == top && aims > 1e-3 {
                    let above = parents[top].map_or(Quat::IDENTITY, |up| pose.model_rotation(up));
                    let level = above.inverse() * along * own.model_rotation(top);
                    wanted = wanted.slerp(short(wanted, level), aims);
                }
                let from = pose.rotations[joint];
                pose.rotations[joint] = from.slerp(short(from, wanted), share).normalize();
                pose.globals_of(parents, joint..=joint);
            }
            held[side] = Some(own.model[arm.chain.joints[2] as usize]);
        }
        // Both hands on one thing: the left one stays where it is on it.
        let one = match (&self.holds[0].clip, &self.holds[1].clip) {
            (Some(left), Some(right)) => Arc::ptr_eq(left, right),
            _ => false,
        };
        if let ([Some(left), Some(right)], [left_arm, right_arm], true) =
            (held, &parts.arms[..], one)
        {
            let share = self.holds[0].share.value.min(self.holds[1].share.value);
            let now = pose.model[right_arm.chain.joints[2] as usize];
            let wanted = now * right.inverse() * left;
            let hand = left_arm.chain.joints[2] as usize;
            let at = pose.model_position(hand);
            let to = at.lerp(wanted.w_axis.truncate(), share.clamp(0.0, 1.0));
            let turned = pose.model_rotation(hand);
            let grip = Quat::from_mat4(&wanted).normalize();
            let grip = turned.slerp(short(turned, grip), share.clamp(0.0, 1.0));
            leg::solve_about(
                pose,
                (parents, locomotion.lasts()),
                &left_arm.chain,
                to,
                grip,
                None,
                false,
            );
        }
    }
}

/// `to` on the short way round from `from`.
fn short(from: Quat, to: Quat) -> Quat {
    if from.dot(to) < 0.0 { -to } else { to }
}

/// Turn `joint` to the left and up by `by` in the model's space, where it faces `at` to the left.
fn turn(locomotion: &Locomotion, joint: usize, at: f32, by: [f32; 2], pose: &mut Pose) {
    let lateral = locomotion.forward().cross(Vec3::Y);
    let up = Quat::from_axis_angle(Quat::from_rotation_y(at) * lateral, by[1]);
    turn_by(locomotion, joint, up * Quat::from_rotation_y(by[0]), pose);
}

/// Turn `joint` and what hangs from it by `by`, in the model's space.
fn turn_by(locomotion: &Locomotion, joint: usize, by: Quat, pose: &mut Pose) {
    let parents = locomotion.parents();
    let above = parents[joint].map_or(Quat::IDENTITY, |up| pose.model_rotation(up));
    pose.rotations[joint] = (above.inverse() * by * above * pose.rotations[joint]).normalize();
    pose.globals_of(parents, joint..=locomotion.lasts()[joint]);
}

/// How far `way` is to the left of `forward`, and how far up, in radians.
fn faced(forward: Vec3, way: Vec3) -> [f32; 2] {
    let left = Vec3::Y.cross(forward);
    let (along, side) = (way.dot(forward), way.dot(left));
    [side.atan2(along), way.y.atan2(along.hypot(side))]
}

/// A turn of at most `span`. What passes behind is still faced on the side that it was `held` on.
fn behind(yaw: f32, held: f32, span: f32) -> f32 {
    let yaw = crate::wrap(yaw);
    let far = yaw.abs() > span + crate::LOOK_SIDE_MARGIN;
    if far && held.abs() > 1e-3 && yaw.signum() != held.signum() {
        return held.signum() * span;
    }
    yaw.clamp(-span, span)
}

/// The way a chest turns so that what the arms hold points at `target`: the hand is beside the line
/// from the body to it, so the two are found together.
fn aimed<'a>(
    locomotion: &Locomotion,
    holds: impl Iterator<Item = Option<&'a Arc<Clip>>>,
    target: Vec3,
    held: f32,
) -> [f32; 2] {
    let parts = locomotion.acts();
    let mut from = Vec::new();
    let mut own = Pose::default();
    for (arm, clip) in parts.arms.iter().zip(holds) {
        let Some(clip) = clip else { continue };
        sample(clip, 0.0, true, &mut own);
        own.globals(locomotion.parents());
        let hand = own.model_position(arm.chain.joints[2] as usize);
        from.push((
            arm.shoulder,
            hand - own.model_position(arm.chain.joints[0] as usize),
        ));
    }
    // A thing in both hands is held by the right one.
    let (shoulder, reach) = match (from.last(), parts.eyes.first()) {
        (Some(&own), _) => own,
        (None, Some(&eyes)) => (eyes, Vec3::ZERO),
        (None, None) => (Vec3::Y, Vec3::ZERO),
    };
    let forward = locomotion.forward();
    let lateral = forward.cross(Vec3::Y);
    let mut way = faced(forward, target - shoulder);
    for _ in 0..3 {
        let yaw = Quat::from_rotation_y(way[0].clamp(-AIM_REACH, AIM_REACH));
        let hand = yaw * (shoulder + Quat::from_axis_angle(lateral, way[1]) * reach);
        let line = target - hand;
        // Something nearer than the hand is aimed at from the shoulder.
        if line.dot(target - shoulder) <= 0.0 {
            break;
        }
        way = faced(forward, line);
    }
    [
        behind(way[0], held, AIM_REACH),
        way[1].clamp(-AIM_REACH, AIM_REACH),
    ]
}

/// The arms that `clip` moves, which are its own while it plays.
fn takes(locomotion: &Locomotion, clip: &Clip) -> [bool; 2] {
    let joints = locomotion.joint_count();
    let samples = clip.samples();
    let mut takes = [false; 2];
    for (arm, taken) in locomotion.acts().arms.iter().zip(&mut takes) {
        let turned = |joint: usize| {
            let first = Quat::from_array(samples[joint].rotation);
            samples[joint..].iter().step_by(joints).any(|frame| {
                let turn = Quat::from_array(frame.rotation).normalize();
                turn.angle_between(first.normalize()) > MOVES
            })
        };
        let chain = arm.chain.joints[..3].iter();
        *taken = chain.map(|&joint| joint as usize).any(turned);
    }
    takes
}

/// Bend the back as a blow does: at once, over a tenth of a second, and back past where it was.
fn bend(locomotion: &Locomotion, flinch: Flinch, pose: &mut Pose) {
    let level = flinch.push.with_y(0.0);
    let hard = flinch.push.length();
    if hard < 1e-4 || !(0.0..FLINCH_SECONDS).contains(&flinch.since) {
        return;
    }
    let way = level.normalize_or(-locomotion.forward());
    let axis = Vec3::Y.cross(way);
    let most = MOST_FLINCH * (1.0 - (-hard * FLINCH / MOST_FLINCH).exp());
    // A spring that was struck while it stood still, at 1 where it swings furthest.
    let swing = |since: f32| {
        if since <= 0.0 {
            return 0.0;
        }
        let free = FLINCH_RATE * (1.0 - FLINCH_DAMPING * FLINCH_DAMPING).sqrt();
        let peak = (free / (FLINCH_RATE * FLINCH_DAMPING)).atan() / free;
        let at = |t: f32| (-FLINCH_RATE * FLINCH_DAMPING * t).exp() * (free * t).sin();
        at(since) / at(peak)
    };
    let torso = locomotion.set().torso();
    let count = f32::from(u8::try_from(torso.len()).unwrap_or(u8::MAX)).max(1.0);
    for &joint in torso {
        let by = Quat::from_axis_angle(axis, most * swing(flinch.since) / count);
        turn_by(locomotion, joint as usize, by, pose);
    }
    // The head stays where it was for a moment, and then follows further than the chest.
    let chain = locomotion.set().look();
    let count = f32::from(u8::try_from(chain.len()).unwrap_or(u8::MAX)).max(1.0);
    let whips = 0.9 * swing(flinch.since - 0.07) - 0.55 * swing(flinch.since);
    for joint in chain {
        let by = Quat::from_axis_angle(axis, most * whips / count);
        turn_by(locomotion, joint.joint as usize, by, pose);
    }
}

/// Write `clip` at `seconds` into `pose`'s local transforms, as the renderer plays it.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "a time within the clip, scaled by a small frame count"
)]
pub fn sample(clip: &Clip, seconds: f32, looping: bool, pose: &mut Pose) {
    let joints = clip.joints();
    let samples = clip.samples();
    let count = samples.len() / joints;
    pose.resize(joints);
    let share = seconds / clip.duration();
    let at = if looping {
        share.rem_euclid(1.0) * count as f32
    } else {
        share.clamp(0.0, 1.0) * (count - 1) as f32
    };
    let first = (at as usize).min(count - 1);
    let next = if looping {
        (first + 1) % count
    } else {
        (first + 1).min(count - 1)
    };
    let between = at - first as f32;
    let frame = |frame: usize| &samples[frame * joints..(frame + 1) * joints];
    for (joint, (a, b)) in frame(first).iter().zip(frame(next)).enumerate() {
        let turned = |record: &JointTransform| Quat::from_array(record.rotation).normalize();
        let from = turned(a);
        let to = short(from, turned(b));
        pose.rotations[joint] = from.lerp(to, between).normalize();
        pose.translations[joint] =
            Vec3::from(a.translation).lerp(Vec3::from(b.translation), between);
        pose.scales[joint] = Vec3::from(a.scale).lerp(Vec3::from(b.scale), between);
    }
}
