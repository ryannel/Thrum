//! A two-legged stop: wait for double support, then move one lock at a time.
//! All probes and decisions happen on the committed tick. A draw interpolates one interval.
use super::{Body, GroundHit, Locomotion, Pose, Quat, Snapshot, Vec3, ground, smooth};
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
    pub(super) step: Option<Step>,
}

impl Stop {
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

    /// Intersect the lifted foot's swing with the supporting foot's contact, including
    /// a contact across phase zero. Keep the ordinary entity phase on a two-foot start.
    pub(super) fn phase(self, loc: &Locomotion, playing: usize) -> Option<f32> {
        let step = self.active()?;
        let lifted = loc.set().contact(playing, step.leg);
        let planted = loc.set().contact(playing, 1 - step.leg);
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
    /// The clip positions here have no decaying transition, lean, ground fit or IK.
    pub(super) fn settle(&self, loc: &Locomotion, at: &Snapshot, raw: &Pose) -> Stop {
        let set = loc.set();
        let standing = matches!(
            set.loops()[at.playing].role(),
            LoopRole::Idle | LoopRole::Activity
        ) && (0..2).all(|i| set.contact(at.playing, i).down(at.phase));
        let surface = |leg, p: Vec3| {
            self.ground
                .as_ref()?
                .probe(p.x, p.z, p.y + self.scale)
                .map(|hit: GroundHit| {
                    (
                        self.joint_over(loc, leg, hit),
                        ground::tilt(ground::limited(hit.normal)),
                    )
                })
        };
        if !standing {
            return Stop {
                dwell: 0.0,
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
        let dwell = (self.stop.dwell + self.dt).min(DWELL);
        let mut stop = Stop { dwell, step: None };
        if dwell < DWELL {
            return stop;
        }
        let world = at.at.world(self.base);
        let rotation = at.at.rotation() * self.base_rotation;
        let target = |i: usize| {
            let foot = set.legs()[i].foot() as usize;
            (
                world.transform_point3(raw.model_position(foot)),
                rotation * raw.model_rotation(foot),
            )
        };
        if let Some(mut step) = self.stop.active() {
            let destination = target(step.leg);
            // A new standing pose can move the landing just before touchdown. Return
            // to the same height on the rising half of the symmetric arc, leaving
            // enough swing to reach the new mark without dragging a sole sideways.
            if self.current.playing != at.playing
                && (destination.0 - step.to.0).with_y(0.0).length()
                    > TOLERANCE * loc.leg_reach() * self.scale
            {
                step.age = step.age.min(DURATION - step.age);
            }
            stop.step =
                Some(step.advance(destination, self.scale, self.dt, |p| surface(step.leg, p)));
        } else if let (Some(a), Some(b)) = (at.feet[0].held, at.feet[1].held) {
            let held = [a, b];
            let reach = loc.leg_reach() * self.scale;
            let [left, right] =
                [0, 1].map(|i| raw.model_position(set.legs()[i].chain()[0] as usize));
            let pelvis = world.transform_point3((left + right) * 0.5);
            if let Some(leg) = further(held, [0, 1].map(target), pelvis, reach) {
                stop.step = Some(Step {
                    leg,
                    from: held[leg],
                    to: held[leg],
                    age: 0.0,
                });
            }
        }
        stop
    }
}
