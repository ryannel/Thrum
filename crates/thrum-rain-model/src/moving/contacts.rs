//! Display-time queries on the same committed drop and pose histories.
use super::{MovingReceiver, ReceiverMotion};
use crate::{
    DropHistory, DropPhases, DropScratch, DropSurface, Impact, RainReceivers, RainRegion, Receiver,
    ReceiverField,
};
use glam::{DQuat, DVec3};

/// World-space geometry of a body-local impact at presentation time.
/// The incident velocity is relative to the surface, carried with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MovingContact {
    /// Streak endpoints in world coordinates and age of a live splash.
    pub phases: DropPhases,
    /// World position of the contact on the moving surface.
    pub point: [f64; 3],
    /// World normal at the contact.
    pub normal: [f64; 3],
    /// Incident velocity in world axes.
    pub velocity: [f64; 3],
}

impl ReceiverMotion {
    fn between(self, b: Self, fraction: f64) -> Self {
        let lerp = |a, b| {
            DVec3::from_array(a)
                .lerp(DVec3::from_array(b), fraction)
                .to_array()
        };
        Self {
            position: lerp(self.position, b.position),
            rotation: DQuat::from_array(self.rotation)
                .slerp(DQuat::from_array(b.rotation), fraction)
                .to_array(),
            velocity: lerp(self.velocity, b.velocity),
            angular: lerp(self.angular, b.angular),
        }
    }

    fn preview(self, dt: f64) -> Self {
        Self {
            position: (DVec3::from_array(self.position) + DVec3::from_array(self.velocity) * dt)
                .to_array(),
            rotation: (DQuat::from_scaled_axis(DVec3::from_array(self.angular) * dt)
                * DQuat::from_array(self.rotation))
            .to_array(),
            ..self
        }
    }
}

impl MovingReceiver {
    pub(super) fn region(&self) -> RainRegion {
        let (origin, step, size) = self.grid().lattice();
        RainRegion {
            origin,
            spacing: step * size[0].max(size[1]) as f64,
            size: [1, 1],
        }
    }

    /// The local wind path used for streaks, shelter crossings and splashes.
    pub fn history(&self) -> &DropHistory {
        &self.history
    }

    /// Pose at a world time. Only an uncommitted preview extends the last
    /// twist. A past contact never uses today's pose in place of its own.
    pub fn pose_at(&self, time: f64) -> Option<ReceiverMotion> {
        if !time.is_finite() {
            return None;
        }
        let end = self.history.end()?;
        if time >= end {
            return Some(self.poses.back()?.preview(time - end));
        }
        let i = self.history.page_index(time)?;
        let dt = self.history.step();
        let phase = ((time - self.history.start()?) / dt - i as f64).clamp(0., 1.);
        Some(self.poses[i].between(self.poses[i + 1], phase))
    }

    /// Convert one boat-lattice impact into a presented contact. The two
    /// shutter endpoints travel with the body at their own times. Once
    /// landed the local point, normal and incoming splash direction stay
    /// fixed. Water outside the silhouette belongs to the world schedule.
    pub fn contact(&self, impact: Impact, now: f64, shutter: f64) -> Option<MovingContact> {
        if !matches!(impact.receiver, Receiver::Shelter(_)) {
            return None;
        }
        let mut phases = impact.phases(&self.history, now, shutter);
        if phases == DropPhases::default() {
            return None;
        }
        let motion = self.pose_at(now)?;
        if let Some([head, tail]) = phases.streak {
            let previous = self.pose_at((now - shutter.max(0.)).max(impact.drop.time))?;
            phases.streak = Some([motion.to_world(head), previous.to_world(tail)]);
        }
        let rotate = |v| (DQuat::from_array(motion.rotation) * DVec3::from_array(v)).to_array();
        Some(MovingContact {
            phases,
            point: motion.to_world(impact.point),
            normal: rotate(impact.normal),
            velocity: rotate(impact.velocity(&self.history)?),
        })
    }

    /// Does a drop on the world lattice hit this body before the lake?
    /// Split at each committed pose and wind bend. In local coordinates
    /// the moving triangle tests then use the same grid as the deck rain.
    /// The lake's ring, once admitted, stays independent of later poses.
    pub fn intercepts(
        &self,
        impact: Impact,
        world: &DropHistory,
        scratch: &mut DropScratch,
    ) -> bool {
        self.crosses(impact, world, &[], scratch)
    }

    fn crosses(
        &self,
        impact: Impact,
        world: &DropHistory,
        knots: &[Knot],
        scratch: &mut DropScratch,
    ) -> bool {
        let drop = impact.drop;
        let (Some(release), Some(start), Some(end)) = (
            world.drift(drop.time),
            self.history.start(),
            self.history.end(),
        ) else {
            return false;
        };
        let dt = self.history.step();
        let mut t = drop.time.max(start);
        let point = |time| drop.point_from(world, release, time);
        let Some(mut local) = self
            .pose_at(t)
            .zip(point(t))
            .map(|(pose, p)| pose.to_local(p))
        else {
            return false;
        };
        let mut next = self
            .history
            .page_index(t)
            .map_or(self.poses.len(), |i| i + 1);
        // A release after the final committed pose starts its own
        // preview. Only extend a shared preview from its actual boundary.
        if t < end {
            for knot in &knots[next.min(knots.len())..] {
                if knot.time > impact.time {
                    break;
                }
                let lower = knot
                    .pose
                    .to_local(drop.displaced(release, knot.drift, knot.time));
                self.grid().crossings(local, lower, &mut scratch.segment);
                if !scratch.segment.is_empty() {
                    return true;
                }
                local = lower;
                t = knot.time;
                next += 1;
            }
        }
        while t < impact.time {
            let boundary = start + next as f64 * dt;
            let (to, pose) = if next < self.poses.len() && boundary <= impact.time {
                let pose = self.poses[next];
                next += 1;
                (boundary, pose)
            } else {
                let to = if t >= end {
                    (t + dt).min(impact.time)
                } else {
                    impact.time
                };
                let Some(pose) = self.pose_at(to) else {
                    return false;
                };
                (to, pose)
            };
            let Some(p) = point(to) else {
                return false;
            };
            let lower = pose.to_local(p);
            self.grid().crossings(local, lower, &mut scratch.segment);
            if !scratch.segment.is_empty() {
                return true;
            }
            t = to;
            local = lower;
        }
        false
    }
}

struct Knot {
    time: f64,
    pose: ReceiverMotion,
    drift: [f64; 2],
}

/// A view shares the committed pose and wind displacement at every tick
/// across all lake drops. Release and contact endpoints are still exact.
#[derive(Default)]
pub(crate) struct InterceptionScratch(Vec<Knot>);

impl InterceptionScratch {
    pub(crate) fn mask(
        &mut self,
        moving: &[MovingReceiver],
        world: &DropHistory,
        visible: &mut [crate::ScheduledImpact],
        scratch: &mut DropScratch,
    ) {
        for body in moving {
            let (Some(start), Some(end)) = (body.history.start(), body.history.end()) else {
                continue;
            };
            let dt = body.history.step();
            self.0.clear();
            for (i, &pose) in body.poses.iter().enumerate() {
                let time = start + i as f64 * dt;
                let Some(drift) = world.drift(time) else {
                    break;
                };
                self.0.push(Knot { time, pose, drift });
            }
            if self.0.len() == body.poses.len() {
                let last = visible.iter().map(|r| r.impact.time).fold(end, f64::max);
                let mut time = self.0.last().expect("committed body").time;
                // Bound scratch to one extra history. Unusual longer
                // flights finish on the scalar path.
                while time >= end && time + dt <= last && self.0.len() < 2 * body.poses.len() {
                    time += dt;
                    let Some(pose) = body.pose_at(time) else {
                        break;
                    };
                    let Some(drift) = world.drift(time) else {
                        break;
                    };
                    self.0.push(Knot { time, pose, drift });
                }
            }
            for item in &mut *visible {
                if !item.intercepted && matches!(item.impact.receiver, Receiver::Water(_)) {
                    item.intercepted = body.crosses(item.impact, world, &self.0, scratch);
                }
            }
        }
    }
}

impl RainReceivers for MovingReceiver {
    fn shelter_only(&self) -> bool {
        true
    }

    fn highest_bed(&self) -> f64 {
        self.grid().ceiling()
    }

    fn field(&self) -> ReceiverField<'_> {
        ReceiverField {
            weather: self.region(),
            region: self.region(),
            shelters: self.grid(),
            exposures: &[1.],
            history: &self.history,
            cursor: self.cursor,
        }
    }

    fn surface_at(&self, _: [f64; 2], _: f64) -> Option<DropSurface> {
        None
    }
}
