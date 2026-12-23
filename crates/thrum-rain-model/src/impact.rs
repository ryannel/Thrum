//! Drop trajectories and first contact. The lattice is anchored at the
//! entry plane, so a change of wind cannot move any part of a drop's past.
use crate::{DropHistory, ShelterGrid, ShelterHit};

/// One candidate from a world cell and a time bin. Times are world seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FallingDrop {
    /// World point on the entry plane in metres.
    pub start: [f64; 3],
    /// Time the drop passes the entry plane.
    pub time: f64,
    /// Positive terminal speed downwards, metres per second.
    pub fall: f64,
    /// Ring table and visible size class.
    pub class: usize,
    /// Uniform arrival threshold, reused for all visible phases.
    pub birth: f64,
    /// Uniform throughfall threshold for all partial shelter crossings.
    pub shelter: f64,
}

/// What first received a drop. The material of an intercepted crown does
/// not produce a ground splash or a ring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Receiver {
    /// Land or paving.
    Ground,
    /// Free surface, including standing film. Still depth in metres.
    Water(f64),
    /// Solid top or wall. Index in the shelter grid.
    Shelter(usize),
    /// Drop captured inside a partial shelter.
    Crown(usize),
}

/// A base surface at a world x/z and time, supplied by the physical provider.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropSurface {
    /// Height in metres.
    pub height: f64,
    /// Unit outward world normal.
    pub normal: [f64; 3],
    /// Ground, standing film or water.
    pub receiver: Receiver,
}

/// All three visible phases share this first hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    /// Identifying data, also used to reconstruct any earlier shutter endpoint.
    pub drop: FallingDrop,
    /// World position in metres.
    pub point: [f64; 3],
    /// World instant of contact.
    pub time: f64,
    /// Outward normal at the contact.
    pub normal: [f64; 3],
    /// Fraction reaching this receiver after all earlier partial crossings.
    pub arrival_share: f64,
    /// Which material received the drop.
    pub receiver: Receiver,
}

/// A stateless evaluation at display time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DropPhases {
    /// Motion segment, head then tail. The head stops at the hit.
    pub streak: Option<[[f64; 3]; 2]>,
    /// Age of a live splash in seconds.
    pub splash: Option<f64>,
    /// Age of a live water ring in seconds.
    pub ring: Option<f64>,
}

impl FallingDrop {
    /// Position along the committed piecewise-linear wind path.
    pub fn point(self, history: &DropHistory, time: f64) -> Option<[f64; 3]> {
        self.point_from(history, history.drift(self.time)?, time)
    }

    pub(crate) fn point_from(
        self,
        history: &DropHistory,
        a: [f64; 2],
        time: f64,
    ) -> Option<[f64; 3]> {
        Some(self.displaced(a, history.drift(time)?, time))
    }

    pub(crate) fn displaced(self, a: [f64; 2], b: [f64; 2], time: f64) -> [f64; 3] {
        [
            self.start[0] + (b[0] - a[0]),
            self.start[1] - self.fall * (time - self.time),
            self.start[2] + (b[1] - a[1]),
        ]
    }

    /// Trace from the entry plane to ground or water. Follow every wind
    /// bend at its actual world time. The scratch vectors can be reused
    /// across all candidates in a frame.
    pub fn trace(
        self,
        history: &DropHistory,
        grid: &ShelterGrid,
        scratch: &mut DropScratch,
        receiver: impl Fn([f64; 2], f64) -> Option<DropSurface>,
    ) -> Option<Impact> {
        self.trace_from(history, history.drift(self.time)?, grid, scratch, receiver)
    }

    // The schedule already read the wind integral at release to place
    // the anchor. Reuse it for every surface iteration and wind bend.
    pub(crate) fn trace_from(
        self,
        history: &DropHistory,
        release: [f64; 2],
        grid: &ShelterGrid,
        scratch: &mut DropScratch,
        receiver: impl Fn([f64; 2], f64) -> Option<DropSurface>,
    ) -> Option<Impact> {
        if self.fall <= 0.0 || !self.fall.is_finite() {
            return None;
        }
        let mut time = self.time;
        let mut point = self.start;
        // Intersect the actual still surface rather than a fixed datum.
        // On level ground or standing water this converges in one update.
        let mut base = None;
        for _ in 0..8 {
            let at = receiver([point[0], point[2]], time)?;
            let target = self.time + (self.start[1] - at.height) / self.fall;
            if target < self.time {
                return None;
            }
            let delta = (time - target).abs();
            time = target;
            point = self.point_from(history, release, time)?;
            if delta * self.fall < 1e-5 {
                base = Some(at);
                break;
            }
        }
        let base = base?;
        let mut result = Impact {
            drop: self,
            time,
            point,
            normal: base.normal,
            receiver: base.receiver,
            arrival_share: 1.0,
        };
        if grid.ceiling() < point[1] {
            return Some(result);
        }
        scratch.path.clear();
        let mut end = time;
        let mut lower = point;
        while end > self.time {
            let begin = history.previous_change(end)?.max(self.time);
            if begin >= end {
                return None;
            }
            let upper = if begin <= self.time {
                self.start
            } else {
                self.point_from(history, release, begin)?
            };
            grid.crossings(upper, lower, &mut scratch.segment);
            for &hit in &scratch.segment {
                let t = begin + (end - begin) * hit.fraction;
                if let Some(old) = scratch
                    .path
                    .iter_mut()
                    .find(|(_, h)| h.shelter == hit.shelter)
                {
                    if t < old.0 {
                        *old = (t, hit);
                    }
                } else {
                    scratch.path.push((t, hit));
                }
            }
            if upper[1] > grid.ceiling() {
                break;
            }
            lower = upper;
            end = begin;
        }
        scratch
            .path
            .sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.shelter.cmp(&b.1.shelter)));
        let mut transmitted = 1.0;
        for &(t, hit) in &scratch.path {
            let before = transmitted;
            transmitted *= hit.share;
            result.arrival_share = transmitted;
            if self.shelter >= transmitted {
                result = Impact {
                    drop: self,
                    time: t,
                    point: hit.point,
                    normal: hit.normal,
                    arrival_share: before - transmitted,
                    receiver: if hit.share == 0.0 {
                        Receiver::Shelter(hit.shelter)
                    } else {
                        Receiver::Crown(hit.shelter)
                    },
                };
                break;
            }
        }
        Some(result)
    }
}

/// Reusable scratch space, never a particle history.
#[derive(Default)]
pub struct DropScratch {
    pub(crate) segment: Vec<ShelterHit>,
    path: Vec<(f64, ShelterHit)>,
}

impl Impact {
    pub(crate) const SPLASH_LIFE: f64 = 0.12;
    /// Incident world velocity immediately before contact, in metres
    /// per second. A later gust cannot redirect an existing splash.
    pub fn velocity(self, history: &DropHistory) -> Option<[f64; 3]> {
        let [x, z] = history.incoming(self.time)?;
        Some([x, -self.drop.fall, z])
    }

    /// Read all phases from the same event. No current exposure mask may
    /// erase an in-flight drop or a spreading ring after a wind change.
    pub fn phases(self, history: &DropHistory, now: f64, shutter: f64) -> DropPhases {
        let mut out = DropPhases::default();
        if now >= self.drop.time && now <= self.time {
            let head = if now >= self.time {
                Some(self.point)
            } else {
                self.drop.point(history, now)
            };
            let tail = self
                .drop
                .point(history, (now - shutter.max(0.0)).max(self.drop.time));
            out.streak = head.zip(tail).map(|(h, t)| [h, t]);
        }
        let age = now - self.time;
        if (0.0..Self::SPLASH_LIFE).contains(&age) && !matches!(self.receiver, Receiver::Crown(_)) {
            out.splash = Some(age);
        }
        if (0.0..1.0).contains(&age) && matches!(self.receiver, Receiver::Water(_)) {
            out.ring = Some(age);
        }
        out
    }
}
