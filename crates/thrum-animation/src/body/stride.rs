//! How a figure's gait is fitted to the way and the speed it goes: longer or shorter steps, and
//! hips that turn under an upright chest when it goes another way than it faces.
use super::{Damped, Quat, Vec3, wrap};
use crate::Locomotion;

/// The steps of a gait grow and shrink by the square root of how much faster or slower than its own
/// speed it goes, between these. Its feet take the rest by coming down more or less often.
const SHORTEST: f32 = 0.7;
const LONGEST: f32 = 1.25;
/// The furthest the hips turn from the way the chest faces, in radians.
const HIPS: f32 = std::f32::consts::FRAC_PI_3;
/// A figure goes on forwards or backwards until its way has been against that for this long, in
/// seconds.
const OPPOSED_SECONDS: f32 = 0.35;
/// How far past a quarter turn its way has to be to count as against it, in radians.
const ASTRIDE: f32 = 0.17;
/// The hips, the aim of the steps and their length follow the way with this half-life, in seconds.
const EASE: f32 = 0.08;

/// What a figure remembers of the way it goes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Stride {
    /// It goes by its backward gaits.
    pub(super) back: bool,
    opposed: f32,
    hips: Damped,
    aim: Damped,
    length: Damped,
}

impl Default for Stride {
    fn default() -> Self {
        let length = Damped {
            value: 1.0,
            rate: 0.0,
        };
        Self {
            back: false,
            opposed: 0.0,
            hips: Damped::default(),
            aim: Damped::default(),
            length,
        }
    }
}

/// The stride at one moment.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shape {
    /// How far the hips are turned from the chest, to the left positive.
    pub(super) hips: f32,
    /// How much further round the feet go than the hips face.
    aim: f32,
    pub(super) length: f32,
}

/// How a body moved over the ground in one tick.
#[derive(Clone, Copy, Debug)]
pub(super) struct Way {
    /// The way it went from the way it faces, to the left positive, if it went anywhere.
    pub(super) angle: Option<f32>,
    /// How much further it is still turning to face the way it is told to.
    pub(super) turning: f32,
    /// Its speed over the speed of the gait that plays, if one does.
    pub(super) haste: Option<f32>,
    /// It has not come up to a gait's speed.
    pub(super) slow: bool,
}

impl Stride {
    pub(super) fn step(self, locomotion: &Locomotion, way: Way, dt: f32) -> Self {
        let set = locomotion.set();
        if set.soles().is_empty() {
            return self;
        }
        let mut next = self;
        if let Some(angle) = way.angle {
            // One that is still turning round to go is not backing away.
            let angle = wrap(angle - way.turning);
            let quarter = std::f32::consts::FRAC_PI_2;
            let against = if self.back {
                angle.abs() < quarter - ASTRIDE
            } else {
                angle.abs() > quarter + ASTRIDE
            };
            next.opposed = if against { self.opposed + dt } else { 0.0 };
            if against
                && (way.slow || next.opposed >= OPPOSED_SECONDS)
                && !set.back_in(0).is_empty()
            {
                next.back = !self.back;
                next.opposed = 0.0;
            }
        }
        let turned = if next.back { std::f32::consts::PI } else { 0.0 };
        let off = way.angle.filter(|_| next.opposed == 0.0);
        let off = off.map(|angle| wrap(angle - turned));
        let most = if set.torso().is_empty() { 0.0 } else { HIPS };
        let (hips, aim) = match off {
            Some(off) => {
                let hips = off.clamp(-most, most);
                (hips, off - hips)
            }
            // While its way is against it, its feet hold what they had.
            None if next.opposed > 0.0 => (self.hips.value, self.aim.value),
            None => (0.0, 0.0),
        };
        next.hips = self.hips.step(hips, dt, EASE);
        next.aim = self.aim.step(aim, dt, EASE);
        // The pace swings a little under nothing at the end of a stop.
        let haste = way.haste.map_or(1.0, |haste| haste.max(0.0).sqrt());
        next.length = self.length.step(haste.clamp(SHORTEST, LONGEST), dt, EASE);
        next
    }

    pub(super) fn shape(&self) -> Shape {
        Shape {
            hips: self.hips.value,
            aim: self.aim.value,
            length: self.length.value,
        }
    }

    /// The stride `alpha` of the way to `to`.
    pub(super) fn between(&self, to: &Self, alpha: f32) -> Shape {
        let (a, b) = (self.shape(), to.shape());
        let lerp = |a: f32, b: f32| a + (b - a) * alpha;
        Shape {
            hips: lerp(a.hips, b.hips),
            aim: lerp(a.aim, b.aim),
            length: lerp(a.length, b.length),
        }
    }
}

impl Shape {
    /// Whether it leaves every foot where the clip has it.
    pub(super) fn plain(&self) -> bool {
        self.hips.abs() < 1e-5 && self.aim.abs() < 1e-5 && (self.length - 1.0).abs() < 1e-5
    }

    pub(super) fn turn(&self) -> Quat {
        Quat::from_rotation_y(self.hips)
    }

    /// Where `leg`'s foot goes that the clip, on hips that are turned already, has at `at` in model
    /// space.
    pub(super) fn place(&self, locomotion: &Locomotion, leg: usize, at: Vec3) -> Vec3 {
        if self.aim.abs() < 1e-5 && (self.length - 1.0).abs() < 1e-5 {
            return at;
        }
        let ahead = self.turn() * locomotion.forward();
        let home = locomotion.stance().homes[leg];
        let home = locomotion.hips() + self.turn() * (home - locomotion.hips());
        let along = (at - home).dot(ahead);
        let aimed = Quat::from_rotation_y(self.aim) * ahead;
        at + (aimed * self.length - ahead) * along
    }
}
