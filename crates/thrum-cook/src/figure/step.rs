//! When each point of a foot stands in a clip, and how far the body goes meanwhile.
//!
//! A clip that stays in place carries a standing foot against the way its body goes. So the speed
//! of the points near the floor is the speed of the ground, and a point stands while it is near the
//! floor and moves as the ground does. Captured feet do neither quite: a point has to come close to
//! count as standing, and then stands until it is clearly away.

use glam::Vec3;
use thrum_asset::animation::Contact;

/// The heel and the ball of one foot.
pub(crate) type Points = [Vec3; 2];

/// What carries the feet of a clip.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Way {
    /// Nothing: the body stands.
    Still,
    /// Nothing, in a clip that is played once and whose last frame is its end.
    Once,
    /// The body goes this way.
    Along(Vec3),
    /// The body turns on the spot.
    About,
}

/// How a clip stands on its feet.
#[derive(Clone, Debug, Default)]
pub(crate) struct Step {
    /// When each foot is down on either of its points.
    pub(crate) contacts: Vec<Contact>,
    /// How far the ground goes by in one cycle: metres, or radians for a turn to the left.
    pub(crate) cover: f32,
    /// How far above the floor its feet stand.
    pub(crate) stands: f32,
    /// The part of the cycle from one frame to the next.
    pub(crate) frame: f32,
}

/// A point this near the floor may have come to stand, as a share of the leg's length.
const NEAR: f32 = 0.02;
/// And one further than this no longer stands.
const FAR: f32 = 0.04;
/// How far off the ground's own speed a point may be to have come to stand, as shares of that speed
/// and of the leg's length in a second.
const STILL: (f32, f32) = (0.3, 0.12);
/// And to stand on.
const DRIFTS: (f32, f32) = (0.6, 0.3);
/// The rules may double this many times for a foot that would never stand.
const DOUBLINGS: u8 = 3;

#[expect(
    clippy::cast_precision_loss,
    reason = "a clip has a few hundred frames"
)]
fn share(frames: usize, of: usize) -> f32 {
    frames as f32 / of.max(1) as f32
}

/// The clip whose feet are at `points`, by frame and then by leg.
struct Track<'p> {
    points: &'p [Vec<Points>],
    way: Way,
    /// Seconds from one frame to the next.
    dt: f32,
    leg: f32,
}

impl Track<'_> {
    fn once(&self) -> bool {
        matches!(self.way, Way::Once)
    }

    /// How fast a point goes from the frame before `frame` and to the one after it. A foot that comes
    /// down stands from that frame on, and one that lifts has stood until then.
    fn velocities(&self, frame: usize, leg: usize, point: usize) -> [Option<Vec3>; 2] {
        let count = self.points.len();
        let at = |frame: usize| self.points[frame % count][leg][point];
        let step = |from: usize| (at(from + 1) - at(from)) / self.dt;
        let ends = self.once() || count < 2;
        [
            (!ends || frame > 0).then(|| step(frame + count - 1)),
            (!ends || frame + 1 < count).then(|| step(frame)),
        ]
    }

    /// How the ground goes under `at` when the body goes at one.
    fn ground(&self, at: Vec3) -> Vec3 {
        match self.way {
            Way::Still | Way::Once => Vec3::ZERO,
            Way::Along(way) => -way,
            Way::About => at.cross(Vec3::Y).with_y(0.0),
        }
    }

    fn floor(&self, leg: usize) -> f32 {
        let heights = self.points.iter().flat_map(|feet| feet[leg]);
        heights.map(|at| at.y).fold(f32::INFINITY, f32::min)
    }

    /// The speed of the ground, from the points nearest the floor.
    fn pace(&self, legs: usize) -> f32 {
        if matches!(self.way, Way::Still | Way::Once) {
            return 0.0;
        }
        let mut speeds = Vec::new();
        for leg in 0..legs {
            let floor = self.floor(leg);
            for (frame, feet) in self.points.iter().enumerate() {
                for (point, &at) in feet[leg].iter().enumerate() {
                    let along = self.ground(at);
                    if at.y > floor + FAR * self.leg || along.length_squared() < 1e-8 {
                        continue;
                    }
                    let after = self.velocities(frame, leg, point)[1];
                    speeds.extend(after.map(|speed| speed.dot(along) / along.length_squared()));
                }
            }
        }
        // A foot that swings low goes the other way. What is left is mostly standing.
        let forward = |speeds: &Vec<f32>| speeds.iter().filter(|speed| **speed > 0.0).count();
        let backwards = matches!(self.way, Way::About) && 2 * forward(&speeds) < speeds.len();
        speeds.retain(|speed| (*speed > 0.0) != backwards);
        speeds.sort_by(f32::total_cmp);
        speeds.get(speeds.len() / 2).copied().unwrap_or(0.0)
    }

    /// Whether a point stands in each frame, on ground of this speed.
    fn stands(&self, leg: usize, point: usize, pace: f32, eased: f32) -> Vec<bool> {
        let count = self.points.len();
        let floor = self.floor(leg);
        let within = |frame: usize, near: f32, (of_pace, of_leg): (f32, f32)| {
            let at = self.points[frame][leg][point];
            let ground = self.ground(at) * pace;
            let off = self.velocities(frame, leg, point);
            let off = off
                .into_iter()
                .flatten()
                .map(|speed| (speed - ground).length());
            let off = off.fold(f32::INFINITY, f32::min);
            at.y <= floor + near * eased * self.leg
                && off <= (of_pace * ground.length() + of_leg * self.leg) * eased
        };
        let mut down: Vec<bool> = (0..count).map(|frame| within(frame, NEAR, STILL)).collect();
        let loose: Vec<bool> = (0..count).map(|frame| within(frame, FAR, DRIFTS)).collect();
        for back in [false, true] {
            // Twice round, so that a stand spreads over the end of the cycle.
            for step in 1..2 * count {
                let frame = if back { 2 * count - 1 - step } else { step };
                let from = if back { frame + 1 } else { frame - 1 };
                let wraps = frame / count != from / count;
                if !(wraps && self.once()) {
                    down[frame % count] |= down[from % count] && loose[frame % count];
                }
            }
        }
        // It comes down when it is near the floor, and has left it when it no longer is: what it
        // wanders in between is the take's own trembling.
        for back in [false, true] {
            for step in 1..2 * count {
                let frame = if back { 2 * count - 1 - step } else { step };
                let from = if back { frame + 1 } else { frame - 1 };
                let wraps = frame / count != from / count;
                let alone = !down[from % count] || (wraps && self.once());
                if alone
                    && self.points[frame % count][leg][point].y > floor + NEAR * eased * self.leg
                {
                    down[frame % count] = false;
                }
            }
        }
        down
    }
}

/// The longest run of `true`, over the end of a cycle unless the clip is played `once`: its first
/// frame and its length. A gap of one frame does not end it.
fn longest(down: &[bool], once: bool) -> Option<(usize, usize)> {
    let count = down.len();
    let mut down = down.to_vec();
    for frame in 1..count.saturating_sub(1) {
        down[frame] |= down[frame - 1] && down[frame + 1];
    }
    if down.iter().all(|down| *down) {
        return Some((0, count));
    }
    let first = if once {
        0
    } else {
        down.iter().position(|down| !down)?
    };
    let mut best: Option<(usize, usize)> = None;
    let mut run = 0;
    for step in 0..=count {
        if step < count && down[(first + step) % count] {
            run += 1;
            continue;
        }
        if run > best.map_or(0, |(_, length)| length) {
            best = Some(((first + step - run) % count, run));
        }
        run = 0;
    }
    best
}

/// A run of frames as a part of the cycle.
fn contact(run: Option<(usize, usize)>, count: usize, once: bool) -> Contact {
    match run {
        None => Contact::default(),
        Some((_, length)) if length >= count => Contact {
            start: 0.0,
            end: 1.0,
        },
        Some((first, length)) if once => Contact {
            start: share(first, count - 1),
            end: share(first + length, count - 1).min(1.0),
        },
        Some((first, length)) => Contact {
            start: share(first, count),
            end: share((first + length) % count, count),
        },
    }
}

/// From where the earlier of two runs that touch begins to where the later ends.
fn joined(
    heel: Option<(usize, usize)>,
    ball: Option<(usize, usize)>,
    count: usize,
) -> Option<(usize, usize)> {
    let (Some(a), Some(b)) = (heel, ball) else {
        return heel.or(ball);
    };
    let reach = |from: (usize, usize), to: (usize, usize)| {
        let ahead = (to.0 + count - from.0) % count;
        (ahead <= from.1 + 2).then(|| (from.0, (ahead + to.1).max(from.1).min(count)))
    };
    match (reach(a, b), reach(b, a)) {
        (Some(one), Some(other)) if other.1 < one.1 => Some(other),
        (Some(one), _) => Some(one),
        (None, Some(other)) => Some(other),
        (None, None) => Some(if a.1 >= b.1 { a } else { b }),
    }
}

/// How the clip whose `points` are given by frame and then by leg stands on them. `dt` is the time
/// from one frame to the next and `leg` the length of its legs.
///
/// # Errors
/// The place of a leg whose foot never stands in a clip that goes somewhere.
pub(crate) fn find(points: &[Vec<Points>], way: Way, dt: f32, leg: f32) -> Result<Step, usize> {
    let track = Track {
        points,
        way,
        dt,
        leg,
    };
    let count = points.len();
    let legs = points.first().map_or(0, Vec::len);
    let once = track.once();
    let mut step = Step {
        frame: share(1, count),
        ..Step::default()
    };
    let mut pace = track.pace(legs);
    let place = |frame: usize, leg: usize, point: usize| points[frame][leg][point];
    // The ground's speed is known better once it is known who stands.
    for _ in 0..2 {
        step.contacts.clear();
        let mut speeds = Vec::new();
        let mut heights = Vec::new();
        for leg in 0..legs {
            let mut runs = [None; 2];
            for eased in 0..=DOUBLINGS {
                let eased = f32::from(1_u8 << eased);
                runs = [0, 1].map(|point| longest(&track.stands(leg, point, pace, eased), once));
                // One frame gives no step to measure a stride by.
                if runs.iter().flatten().any(|(_, length)| *length > 1) {
                    break;
                }
            }
            let goes = matches!(way, Way::Along(_) | Way::About);
            let both = joined(runs[0], runs[1], count);
            if goes && both.is_none_or(|(_, length)| length < 2) {
                return Err(leg);
            }
            step.contacts.push(contact(both, count, once));
            for (point, run) in runs.into_iter().enumerate() {
                for (step, frame) in run.into_iter().flat_map(|(first, length)| {
                    (first..first + length)
                        .enumerate()
                        .map(move |(step, frame)| (length - step, frame))
                }) {
                    let frame = frame % count;
                    let at = place(frame, leg, point);
                    let along = track.ground(at);
                    heights.push(at.y);
                    // What it does after its last frame is no standing.
                    let after = track.velocities(frame, leg, point)[1].filter(|_| step > 1);
                    if let Some(after) = after
                        && along.length_squared() > 1e-8
                    {
                        speeds.push(after.dot(along) / along.length_squared());
                    }
                }
            }
        }
        heights.sort_by(f32::total_cmp);
        step.stands = heights.get(heights.len() / 2).copied().unwrap_or(0.0);
        speeds.sort_by(f32::total_cmp);
        if let Some(speed) = speeds.get(speeds.len() / 2) {
            pace = *speed;
        }
    }
    step.cover = pace * dt * share(count, 1);
    Ok(step)
}

/// The same clip from its last frame to its first.
pub(crate) fn reversed(step: &Step) -> Step {
    // A foot that lifts has stood until the frame after its last, and backwards comes down on that.
    let back = |contact: Contact| {
        if contact.duty() >= 1.0 || contact.duty() <= 0.0 {
            contact
        } else {
            Contact {
                start: (1.0 - contact.end + step.frame).rem_euclid(1.0),
                end: (1.0 - contact.start).rem_euclid(1.0),
            }
        }
    };
    Step {
        contacts: step.contacts.iter().copied().map(back).collect(),
        ..step.clone()
    }
}

/// A foot that moves over the ground while it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Slide {
    pub(crate) leg: usize,
    /// How far it gets, in metres.
    pub(crate) far: f32,
    /// The seconds of the clip in which it does, from when to when.
    pub(crate) from: f32,
    pub(crate) to: f32,
    /// It still moves as it comes down, or already as it lifts.
    pub(crate) landing: bool,
}

/// How far each foot of a clip slides by itself, before anything holds it still: the worst of them.
/// It stands on its lower point, as a body's foot does.
pub(crate) fn slides(points: &[Vec<Points>], way: Way, dt: f32, step: &Step) -> Option<Slide> {
    let count = points.len();
    let track = Track {
        points,
        way,
        dt,
        leg: 1.0,
    };
    let pace = step.cover / (dt * share(count, 1));
    let mut worst: Option<Slide> = None;
    for (leg, contact) in step.contacts.iter().enumerate() {
        let down = |frame: &usize| contact.down((share(frame % count, count) + 1e-4) % 1.0);
        let up = (0..count).find(|frame| !down(frame)).unwrap_or(0);
        let run: Vec<usize> = (up..up + count).filter(down).collect();
        let mut off = vec![Vec3::ZERO];
        for pair in run.windows(2) {
            let frame = pair[0] % count;
            let [heel, ball] = points[frame][leg];
            let point = usize::from(ball.y < heel.y);
            let ground = track.ground(points[frame][leg][point]) * pace;
            let after = track.velocities(frame, leg, point)[1];
            let drift = after.unwrap_or(ground) - ground;
            off.push(off[off.len() - 1] + drift.with_y(0.0) * dt);
        }
        // Where it is for longest is where it stands.
        let home = off[off.len() / 2];
        let (index, far) =
            off.iter()
                .map(|at| at.distance(home))
                .enumerate()
                .fold(
                    (0, 0.0),
                    |best, next| if next.1 > best.1 { next } else { best },
                );
        if run.is_empty() || worst.is_some_and(|worst| worst.far >= far) {
            continue;
        }
        let landing = index < off.len() / 2;
        let settled = |at: &Vec3| at.distance(home) < far * 0.3;
        let ends = if landing {
            [0, off.iter().position(settled).unwrap_or(1)]
        } else {
            let last = off.iter().rposition(settled).unwrap_or(0);
            [last, off.len() - 1]
        };
        let second = |index: usize| share(run[index.min(run.len() - 1)] % count, 1) * dt;
        worst = Some(Slide {
            leg,
            far,
            from: second(ends[0]),
            to: second(ends[1]),
            landing,
        });
    }
    worst
}
