//! A two-legged stop: wait for double support, then move one lock at a time.
//! All probes and decisions happen on the committed tick. A draw interpolates one interval.
use super::{Body, Damped, Locomotion, Pose, Quat, Snapshot, Support, Vec3, ground, smooth};
use glam::Mat4;
use thrum_asset::animation::LoopRole;

/// Let a brief hitch pass without shuffling the feet.
const DWELL: f32 = 0.1;
/// About 27 mm on the clearing walker, between the standing sway and a change of stance.
const TOLERANCE: f32 = 0.033;
/// A short step from rest to rest.
const DURATION: f32 = 0.25;

type Plant = (Vec3, Quat);

#[derive(Clone, Copy, Debug)]
pub(super) struct Step {
    pub(super) leg: usize,
    from: Plant,
    pub(super) to: Plant,
    age: f32,
}

impl Step {
    pub(super) fn planted(self) -> bool {
        self.age >= DURATION
    }

    pub(super) fn velocity(self, dt: f32) -> Vec3 {
        (self.to.0 - self.from.0) / dt
    }

    // Continue the step's velocity into the new gait. Just before touchdown, that
    // velocity can carry the sole through the floor in less than a tick.
    fn redirect(self, floor: impl FnOnce(Vec3) -> f32) -> Self {
        let mut next = self.to.0 + (self.to.0 - self.from.0);
        next.y = next.y.max(floor(next));
        Self {
            from: self.to,
            to: (next, self.to.1),
            age: DURATION,
            ..self
        }
    }

    fn advance(
        self,
        destination: Plant,
        scale: f32,
        dt: f32,
        floor: impl FnOnce(Vec3) -> Option<(f32, Quat)>,
    ) -> Self {
        let age = (self.age + dt).min(DURATION);
        let u = self.age / DURATION;
        let v = age / DURATION;
        // The remaining part of a smoothstep, so a stance change can move the landing.
        let fraction = if v >= 1.0 {
            1.0
        } else {
            ((smooth(v) - smooth(u)) / (1.0 - smooth(u)).max(f32::EPSILON)).clamp(0.0, 1.0)
        };
        let lift = |x: f32| 0.045 * scale * (4.0 * x * (1.0 - x)).powi(2);
        let mut p = (self.to.0 - Vec3::Y * lift(u)).lerp(destination.0, fraction);
        let mut rotation = destination.1;
        if let Some((height, tilt)) = floor(p) {
            // Use the surface *along* the arc. A clamp against the landing point would
            // snap an uphill foot up on takeoff and let a downhill one cut the slope.
            p.y = height;
            rotation = tilt * rotation;
        }
        p.y += lift(v);
        Self {
            leg: self.leg,
            from: self.to,
            to: (p, self.to.1.slerp(rotation, fraction)),
            age,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Stop {
    dwell: f32,
    slowed: f32,
    pub(super) step: Option<Step>,
    balance: Balance,
}

/// Transfer the body's weight before the swing, then let its momentum carry
/// it back towards the landing. The entity and the foot targets never move.
#[derive(Clone, Copy, Debug, Default)]
struct Balance {
    before: Vec3,
    axes: [Damped; 3],
}

impl Balance {
    fn now(self) -> Vec3 {
        Vec3::from_array(self.axes.map(|d| d.value))
    }

    fn advance(self, goal: Vec3, dt: f32) -> Self {
        let before = self.now();
        if goal == Vec3::ZERO
            && before.length_squared() < 1e-14
            && self.axes.iter().all(|d| d.rate.abs() < 1e-6)
        {
            return Self::default();
        }
        let axes = std::array::from_fn(|i| self.axes[i].step(goal[i], dt, 0.060));
        Self { before, axes }
    }
}

impl Stop {
    /// Move with the ground the body stands on.
    pub(super) fn ride(&mut self, by: &Mat4) {
        if let Some(step) = &mut self.step {
            let turn = Quat::from_mat4(by).normalize();
            for (position, rotation) in [&mut step.from, &mut step.to] {
                *position = by.transform_point3(*position);
                *rotation = turn * *rotation;
            }
        }
    }

    /// A stop that a jump cut short: the weight comes back off the leg it was on.
    pub(super) fn left(self, dt: f32) -> Self {
        Self {
            balance: self.balance.advance(Vec3::ZERO, dt),
            ..Self::default()
        }
    }

    pub(super) fn shift(self, alpha: f32) -> Vec3 {
        self.balance.before.lerp(self.balance.now(), alpha)
    }

    pub(super) fn standing(self) -> bool {
        self.dwell > 0.0
    }

    pub(super) fn redirected(self) -> bool {
        self.dwell == 0.0 && self.step.is_some()
    }

    fn active(self) -> Option<Step> {
        self.step.filter(|s| !s.planted())
    }

    pub(super) fn sample(self, leg: usize, alpha: f32) -> Option<Plant> {
        self.step
            .filter(|s| s.leg == leg)
            .map(|s| (s.from.0.lerp(s.to.0, alpha), s.from.1.slerp(s.to.1, alpha)))
    }

    /// Where gait `playing` starts for a step under way. Keep the ordinary entity phase on a
    /// two-foot start.
    pub(super) fn phase(self, loc: &Locomotion, playing: usize) -> Option<f32> {
        swinging(loc, playing, self.active()?.leg)
    }
}

/// Where gait `playing` has `leg` swinging and the other planted. Intersect the lifted foot's swing
/// with the supporting foot's contact, including a contact across phase zero.
fn swinging(loc: &Locomotion, playing: usize, leg: usize) -> Option<f32> {
    let lifted = loc.set().contact(playing, leg);
    let planted = loc.set().contact(playing, 1 - leg);
    let start = (planted.start - lifted.end).rem_euclid(1.0);
    let mut longest = 0.0;
    let mut phase = None;
    for begin in [start - 1.0, start] {
        let lo = begin.max(0.0);
        let hi = (begin + planted.duty()).min(1.0 - lifted.duty());
        if hi - lo > longest {
            longest = hi - lo;
            phase = Some((lifted.end + lo + 0.5 * longest).rem_euclid(1.0));
        }
    }
    phase
}

fn further(held: [Plant; 2], target: [Plant; 2], pelvis: Vec3, reach: f32) -> Option<usize> {
    let horizontal = |a: Vec3, b: Vec3| (a - b).with_y(0.0).length();
    let errors = [0, 1].map(|i| {
        // Twist about world up ignores the sole's tilt onto the slope.
        let q = held[i].1 * target[i].1.inverse();
        let twist = 2.0 * q.y.abs().atan2(q.w.abs());
        horizontal(held[i].0, target[i].0).hypot(0.18 * reach * twist)
    });
    let span = |feet: [Plant; 2]| horizontal(feet[0].0, feet[1].0);
    let drift = (span(held) - span(target)).abs();
    if errors[0].max(errors[1]).max(drift) <= TOLERANCE * reach {
        return None;
    }
    let right = if (errors[0] - errors[1]).abs() < reach * 1e-5 {
        horizontal(held[1].0, pelvis) > horizontal(held[0].0, pelvis) + reach * 1e-5
    } else {
        errors[1] > errors[0]
    };
    Some(usize::from(right))
}

impl Body {
    /// Begin taking the load on the last planted leg during braking, while
    /// the slower gait clock still regards the body as walking.
    fn braking(&self, loc: &Locomotion, at: &Snapshot) -> f32 {
        let gait = loc.set().loops()[at.playing];
        if !gait.role().goes() {
            return 0.0;
        }
        let speed = (at.at.position - self.current.at.position)
            .with_y(0.0)
            .length()
            / self.dt;
        let edge = (gait.band_low * self.scale * super::START_SHARE).max(f32::EPSILON);
        smooth(1.0 - speed / edge) * smooth(2.0 * (at.pace.value - speed) / edge)
    }

    /// Where gait `playing` starts for a figure that stands and takes a `step`: the foot that is up
    /// already swings, or else the hinder one, and the other bears it. At another moment of the gait
    /// both could leave the ground at once, and the figure would leap.
    pub(super) fn sets_off(
        &self,
        loc: &Locomotion,
        now: &Snapshot,
        playing: usize,
        step: Vec3,
    ) -> Option<f32> {
        let set = loc.set();
        let stood = now.at.support == Support::Ground && !set.loops()[now.playing].role().goes();
        if !stood || set.legs().len() != 2 || set.soles().is_empty() {
            return None;
        }
        let leg = match [now.feet[0].held, now.feet[1].held] {
            [Some((left, _)), Some((right, _))] => usize::from((right - left).dot(step) < 0.0),
            [None, Some(_)] => 0,
            [Some(_), None] => 1,
            [None, None] => return None,
        };
        swinging(loc, playing, leg)
    }

    /// The clip positions here have no decaying transition, lean, ground fit or IK.
    pub(super) fn settle(&self, loc: &Locomotion, at: &Snapshot, raw: &Pose) -> Stop {
        let set = loc.set();
        let standing = matches!(
            set.loops()[at.playing].role(),
            LoopRole::Idle | LoopRole::Activity
        ) && (0..2).all(|i| set.contact(at.playing, i).down(at.phase));
        let turned = at.at.rotation() * self.base_rotation;
        let surface = |leg, p: Vec3| {
            let ground = self.ground.as_ref()?;
            self.under(loc, leg, (p, turned), p.y + self.scale, ground)
                .map(|floor| {
                    (
                        self.joint_over(loc, leg, floor.hit),
                        ground::tilt(ground::limited(floor.hit.normal)),
                    )
                })
        };
        let brake = self.braking(loc, at);
        if !standing && (brake == 0.0 || self.stop.active().is_some()) {
            return Stop {
                dwell: 0.0,
                slowed: 0.0,
                balance: self.stop.balance.advance(Vec3::ZERO, self.dt),
                step: self.stop.active().map(|step| {
                    step.redirect(|p| {
                        surface(step.leg, p).map_or_else(
                            || {
                                at.at
                                    .world(self.base)
                                    .transform_point3(Vec3::Y * loc.grounds()[step.leg])
                                    .y
                            },
                            |(height, _)| height,
                        )
                    })
                }),
            };
        }
        // The last planted leg can already be taking the load while the
        // gait clock catches up. Don't wait out a second dwell in idle.
        let dwell = if standing {
            ((self.stop.dwell + self.stop.slowed) + self.dt).min(DWELL)
        } else {
            0.0
        };
        let mut stop = Stop {
            dwell,
            slowed: if standing {
                0.0
            } else {
                (self.stop.slowed + self.dt * brake).min(0.18)
            },
            ..Stop::default()
        };
        let world = at.at.world(self.base);
        let rotation = turned;
        let target = |i: usize| {
            let foot = set.legs()[i].foot() as usize;
            (
                world.transform_point3(raw.model_position(foot)),
                rotation * raw.model_rotation(foot),
            )
        };
        let reach = loc.leg_reach() * self.scale;
        let [left, right] = [0, 1].map(|i| raw.model_position(set.legs()[i].chain()[0] as usize));
        let pelvis = world.transform_point3((left + right) * 0.5);
        let held = [at.feet[0].held, at.feet[1].held];
        let mut supporting = held.iter().position(Option::is_some);
        if let Some(mut step) = self.stop.active() {
            let destination = target(step.leg);
            // A new standing pose can move the landing just before touchdown. Return
            // to the same height on the rising half of the symmetric arc, leaving
            // enough swing to reach the new mark without dragging a sole sideways.
            if self.current.playing != at.playing
                && (destination.0 - step.to.0).with_y(0.0).length() > TOLERANCE * reach
            {
                step.age = step.age.min(DURATION - step.age);
            }
            stop.step =
                Some(step.advance(destination, self.scale, self.dt, |p| surface(step.leg, p)));
            supporting = Some(1 - step.leg);
        } else if let [Some(a), Some(b)] = held {
            let held = [a, b];
            let next = further(held, [0, 1].map(target), pelvis, reach);
            supporting = next.map(|leg| 1 - leg);
            if let Some(leg) = next.filter(|_| dwell >= DWELL) {
                stop.step = Some(Step {
                    leg,
                    from: held[leg],
                    to: held[leg],
                    age: 0.0,
                });
            }
        }
        let phase = stop.step.map_or(0.0, |step| step.age / DURATION);
        // A short double support transfers the load onto the newly planted
        // leg before the second lifts. No pause if there is no second step.
        if stop.step.is_some_and(Step::planted) {
            stop.dwell = 0.035;
        }
        let load = 1.0 - smooth((phase - 0.33) / 0.5);
        let weight = if standing { 1.0 } else { brake };
        let follow = if standing {
            1.0
        } else {
            smooth(stop.slowed / 0.18)
        };
        let goal = supporting
            .and_then(|i| held[i])
            .map_or(Vec3::ZERO, |(point, _)| {
                let toward = (point - pelvis).with_y(0.0);
                let support = (0.78 * toward).clamp_length_max(0.13 * reach);
                let momentum = rotation * loc.forward() * (0.042 * reach);
                let shift = momentum.lerp(support, follow);
                (shift - Vec3::Y * (0.035 * reach)) * (load * weight)
            });
        stop.balance = self.stop.balance.advance(goal, self.dt);
        stop
    }
}
