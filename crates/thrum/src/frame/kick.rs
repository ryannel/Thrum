//! Movements that settle by themselves: the kicks of a camera or a model, and a maker's own spring.
//!
//! Both are the exact answer of a damped oscillator. A kick is a function of its age alone and a
//! spring takes a whole picture in one step, so neither can tell how many pictures a second there
//! are.
use std::f32::consts::PI;

use glam::{EulerRot, Quat, Vec3 as Point};

use crate::{Frame, Seconds};

use super::particle::{mix64, unit_f32};

/// The kicks a camera or a model keeps. A new one takes the place of the oldest.
const MOST: usize = 16;

/// A sudden movement that settles by itself, for [`Camera3d::kick`](crate::Camera3d::kick) and
/// [`ShownModel::kick`](crate::ShownModel::kick).
///
/// Turns are in degrees and moves in metres. Any part starts a kick and the others, which are in
/// [`KickParts`], add to it. It takes a quarter of a second and swings a tenth of its peak past.
///
/// ```
/// use thrum::prelude::*;
/// const LANDING: Kick = Kick::lift(-0.06).lasting(Seconds::lit(0.3));
/// fn shot(mut camera: Screen<Camera3d>) {
///     camera.kick(Kick::up(1.5).side_between(-0.4, 0.4).back(0.02));
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kick {
    /// The least and the most of each part, in the order of [`Part`].
    parts: [[f32; 2]; 6],
    lasting: Seconds,
    bounce: f32,
}

#[derive(Clone, Copy)]
enum Part {
    Up,
    Side,
    Roll,
    Shift,
    Lift,
    Back,
}

impl Kick {
    const fn of(part: Part, amount: [f32; 2]) -> Self {
        let mut parts = [[0.0; 2]; 6];
        parts[part as usize] = amount;
        Self {
            parts,
            lasting: Seconds::lit(0.25),
            bounce: 0.1,
        }
    }

    fn add(mut self, part: Part, [least, most]: [f32; 2]) -> Self {
        let [low, high] = &mut self.parts[part as usize];
        *low += least;
        *high += most;
        self
    }

    /// Look up by an angle in degrees, or lift a model's front.
    ///
    /// ```
    /// let _shot = thrum::Kick::up(1.5);
    /// ```
    pub const fn up(degrees: f32) -> Self {
        Self::of(Part::Up, [degrees; 2])
    }

    /// Turn to the left by an angle in degrees, or to the right for a negative one.
    ///
    /// ```
    /// let _from_the_right = thrum::Kick::side(2.0);
    /// ```
    pub const fn side(degrees: f32) -> Self {
        Self::of(Part::Side, [degrees; 2])
    }

    /// Turn to the left by an angle between two, another in each kick.
    ///
    /// ```
    /// let _rattle = thrum::Kick::side_between(-0.5, 0.5);
    /// ```
    pub const fn side_between(least: f32, most: f32) -> Self {
        Self::of(Part::Side, [least, most])
    }

    /// Lean to the left by an angle in degrees.
    ///
    /// ```
    /// let _blow = thrum::Kick::roll(-5.0);
    /// ```
    pub const fn roll(degrees: f32) -> Self {
        Self::of(Part::Roll, [degrees; 2])
    }

    /// Move to the right, in metres.
    ///
    /// ```
    /// let _shove = thrum::Kick::shift(0.05);
    /// ```
    pub const fn shift(metres: f32) -> Self {
        Self::of(Part::Shift, [metres; 2])
    }

    /// Move up, in metres, or down for a landing.
    ///
    /// ```
    /// let _landing = thrum::Kick::lift(-0.06);
    /// ```
    pub const fn lift(metres: f32) -> Self {
        Self::of(Part::Lift, [metres; 2])
    }

    /// Move back, in metres.
    ///
    /// ```
    /// let _recoil = thrum::Kick::back(0.05);
    /// ```
    pub const fn back(metres: f32) -> Self {
        Self::of(Part::Back, [metres; 2])
    }

    /// How long it takes to settle: 0.25 seconds unless set.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _slow = Kick::up(3.0).lasting(seconds(0.5));
    /// ```
    #[must_use]
    pub const fn lasting(mut self, time: Seconds) -> Self {
        self.lasting = time;
        self
    }

    /// How far it swings past, as a share of its peak: 0.1 unless set, and 0 for not at all.
    ///
    /// ```
    /// let _loose = thrum::Kick::up(3.0).bounce(0.3);
    /// ```
    #[must_use]
    pub const fn bounce(mut self, share: f32) -> Self {
        self.bounce = share;
        self
    }

    /// The parts of the kick that is the `count`th of its owner, with each range drawn.
    fn drawn(&self, count: u32) -> Moved {
        let seed = mix64(u64::from(count) ^ 0x517c_c1b7_2722_0a95);
        let mut channel = 0;
        Moved(self.parts.map(|[least, most]| {
            channel += 1;
            let amount = least + (most - least) * unit_f32(seed, channel);
            if amount.is_finite() { amount } else { 0.0 }
        }))
    }
}

/// The parts that add to a [`Kick`]. They have the names of the calls that start one, and the
/// prelude brings them.
///
/// ```
/// use thrum::prelude::*;
/// let _shot = Kick::back(0.05).up(4.0);
/// ```
pub trait KickParts: Sized {
    /// Look up as well, in degrees. See [`Kick::up`].
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _shot = Kick::back(0.05).up(4.0);
    /// ```
    #[must_use]
    fn up(self, degrees: f32) -> Self;
    /// Turn to the left as well, in degrees. See [`Kick::side`].
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _shot = Kick::up(4.0).side(-1.0);
    /// ```
    #[must_use]
    fn side(self, degrees: f32) -> Self;
    /// Turn to the left as well, by another angle in each kick. See [`Kick::side_between`].
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _shot = Kick::up(4.0).side_between(-0.5, 0.5);
    /// ```
    #[must_use]
    fn side_between(self, least: f32, most: f32) -> Self;
    /// Lean to the left as well, in degrees. See [`Kick::roll`].
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _step = Kick::lift(0.01).roll(0.5);
    /// ```
    #[must_use]
    fn roll(self, degrees: f32) -> Self;
    /// Move to the right as well, in metres. See [`Kick::shift`].
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _blow = Kick::roll(4.0).shift(-0.03);
    /// ```
    #[must_use]
    fn shift(self, metres: f32) -> Self;
    /// Move up as well, in metres. See [`Kick::lift`].
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _shot = Kick::back(0.05).lift(0.01);
    /// ```
    #[must_use]
    fn lift(self, metres: f32) -> Self;
    /// Move back as well, in metres. See [`Kick::back`].
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _shot = Kick::up(1.5).back(0.02);
    /// ```
    #[must_use]
    fn back(self, metres: f32) -> Self;
}

impl KickParts for Kick {
    fn up(self, degrees: f32) -> Self {
        self.add(Part::Up, [degrees; 2])
    }
    fn side(self, degrees: f32) -> Self {
        self.add(Part::Side, [degrees; 2])
    }
    fn side_between(self, least: f32, most: f32) -> Self {
        self.add(Part::Side, [least, most])
    }
    fn roll(self, degrees: f32) -> Self {
        self.add(Part::Roll, [degrees; 2])
    }
    fn shift(self, metres: f32) -> Self {
        self.add(Part::Shift, [metres; 2])
    }
    fn lift(self, metres: f32) -> Self {
        self.add(Part::Lift, [metres; 2])
    }
    fn back(self, metres: f32) -> Self {
        self.add(Part::Back, [metres; 2])
    }
}

/// How far kicks have a thing from where it settles, a number for each [`Part`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Moved([f32; 6]);

impl Moved {
    fn add(&mut self, other: Self, share: f32) {
        for (sum, part) in self.0.iter_mut().zip(other.0) {
            *sum += part * share;
        }
    }

    /// The turn about the thing's own axes.
    pub(crate) fn turn(self) -> Quat {
        let [up, side, roll, ..] = self.0.map(f32::to_radians);
        Quat::from_euler(EulerRot::YXZ, side, up, roll)
    }

    /// The move along the thing's own axes: to the right, up and back.
    pub(crate) fn shift(self) -> Point {
        let [.., shift, lift, back] = self.0;
        Point::new(shift, lift, back)
    }
}

/// How an oscillator that swings `bounce` of its peak past is damped.
fn damping(bounce: f32) -> f32 {
    // Past nine tenths it would hardly settle, and under a thousandth nobody sees it swing.
    if bounce.is_nan() || bounce < 1e-3 {
        return 1.0;
    }
    let log = bounce.min(0.9).ln();
    -log / PI.hypot(log)
}

#[derive(Clone, Copy)]
struct Running {
    peak: Moved,
    lasting: f32,
    damping: f32,
    /// On the screen's clock, `None` until a picture has shown it.
    start: Option<f64>,
}

impl Running {
    /// How much of its peak the kick shows at an age.
    fn share(&self, age: f32) -> f32 {
        let damping = self.damping;
        let rate = (4.0 / damping).max(7.0) / self.lasting;
        if damping >= 1.0 {
            let turned = rate * age;
            return turned * (1.0 - turned).exp();
        }
        // The first peak comes when the swing has turned by the damping's own angle.
        let swing = (1.0 - damping * damping).sqrt();
        let peak = (-damping * damping.acos() / swing).exp() * swing;
        (-damping * rate * age).exp() * (rate * swing * age).sin() / peak
    }
}

/// The kicks of one camera or model.
#[derive(Clone, Copy)]
pub(crate) struct Kicks {
    running: [Option<Running>; MOST],
    /// How many there have been.
    count: u32,
    /// What this picture's nudges add up to.
    nudged: Moved,
}

impl Default for Kicks {
    fn default() -> Self {
        Self::NONE
    }
}

impl Kicks {
    pub(crate) const NONE: Self = Self {
        running: [None; MOST],
        count: 0,
        nudged: Moved([0.0; 6]),
    };

    pub(crate) fn kick(&mut self, kick: &Kick) {
        let place = self.count as usize % MOST;
        let lasting = kick.lasting.num().float();
        self.running[place] = (lasting > 0.0).then(|| Running {
            peak: kick.drawn(self.count),
            lasting,
            damping: damping(kick.bounce),
            start: None,
        });
        self.count = self.count.wrapping_add(1);
    }

    pub(crate) fn nudge(&mut self, nudge: &Kick) {
        // Nudges come with each picture, so counting them would tie what the next kick draws to
        // the picture rate.
        self.nudged.add(nudge.drawn(self.count), 1.0);
    }

    /// Go on with what another camera's kicks were at, beside these.
    pub(crate) fn carry(&mut self, from: &Self) {
        for running in from.running.iter().flatten() {
            if let Some(room) = self.running.iter_mut().find(|place| place.is_none()) {
                *room = Some(*running);
            }
        }
        self.count = self.count.wrapping_add(from.count);
    }

    /// What the kicks and this picture's nudges come to, or `None` when nothing moves.
    pub(crate) fn settle(&mut self, clock: f64) -> Option<Moved> {
        let nudged = std::mem::take(&mut self.nudged);
        let mut sum = nudged;
        let mut any = nudged != Moved::default();
        for place in &mut self.running {
            let Some(running) = place else { continue };
            let start = *running.start.get_or_insert(clock);
            #[expect(clippy::cast_possible_truncation, reason = "a kick is seconds old")]
            let age = (clock - start).max(0.0) as f32;
            if age > 2.0 * running.lasting {
                *place = None;
                continue;
            }
            sum.add(running.peak, running.share(age));
            any = true;
        }
        any.then_some(sum)
    }

    pub(crate) fn clear(&mut self) {
        self.running = [None; MOST];
    }
}

/// A number that moves to a target without a jump, the same at any picture rate.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Default)]
/// struct Zoom(Spring);
/// fn zoom(mut zoom: Screen<Zoom>, mut camera: Screen<Camera3d>, frame: Frame) {
///     camera.fov = zoom.0.toward(40.0, seconds(0.2), frame);
/// }
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spring {
    /// How far it swings past its target, as a share of the way it came: 0 unless set.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut loose = Spring::at(1.0);
    /// loose.bounce = 0.2;
    /// ```
    pub bounce: f32,
    at: f32,
    speed: f32,
}

impl Spring {
    /// A spring at rest at a number. `Spring::default()` rests at zero.
    ///
    /// ```
    /// assert_eq!(thrum::Spring::at(70.0).value(), 70.0);
    /// ```
    pub const fn at(value: f32) -> Self {
        Self {
            bounce: 0.0,
            at: value,
            speed: 0.0,
        }
    }

    /// Where the last call left it.
    ///
    /// ```
    /// fn is_up(spring: &thrum::Spring) -> bool { spring.value() > 0.9 }
    /// ```
    pub const fn value(self) -> f32 {
        self.at
    }

    /// Move toward a target for this picture, and give the number there. It is there after `time`,
    /// however often the target changes on the way.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn lower(gun: &mut Spring, frame: Frame) -> f32 { gun.toward(0.0, seconds(0.2), frame) }
    /// ```
    pub fn toward(&mut self, target: f32, time: Seconds, frame: Frame) -> f32 {
        self.step(target, time.num().float(), frame.dt());
        self.at
    }

    pub(crate) fn step(&mut self, target: f32, time: f32, dt: f32) {
        if !target.is_finite() {
            return;
        }
        if time <= 0.0 {
            *self = Self {
                bounce: self.bounce,
                ..Self::at(target)
            };
            return;
        }
        let damping = damping(self.bounce);
        let rate = (4.0 / damping).max(5.8) / time;
        let (away, speed, dt) = (self.at - target, self.speed, dt.max(0.0));
        let fade = (-damping * rate * dt).exp();
        let (away, speed) = if damping >= 1.0 {
            let run = speed + rate * away;
            (away + run * dt, speed - rate * run * dt)
        } else {
            let turning = rate * (1.0 - damping * damping).sqrt();
            let (sin, cos) = (turning * dt).sin_cos();
            let run = (speed + damping * rate * away) / turning;
            let pull = (damping * rate * speed + rate * rate * away) / turning;
            (away * cos + run * sin, speed * cos - pull * sin)
        };
        self.at = target + away * fade;
        self.speed = speed * fade;
    }

    /// Come after a target that went steadily from `from` to `to` in `dt`, never more than `most`
    /// behind it. This is the exact answer too, so a hand trails a turn alike at any picture rate.
    pub(super) fn follow(&mut self, from: f32, to: f32, time: f32, most: f32, dt: f32) {
        let rate = 5.8 / time;
        let pace = (to - from) / dt;
        // Where it settles behind a target at this pace.
        let lag = 2.0 * pace / rate;
        let away = self.at - from + lag;
        let run = self.speed - pace + rate * away;
        let fade = (-rate * dt).exp();
        let at = to - lag + (away + run * dt) * fade;
        self.speed = pace + (self.speed - pace - rate * run * dt) * fade;
        self.at = at.clamp(to - most, to + most);
    }
}

#[cfg(test)]
mod tests;
