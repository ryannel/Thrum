//! The rows of one joint: the ways it holds its bodies, and what stops, drives and rubs the rest.
//!
//! They are written again in every sub-step, where the bodies are then. What the joint holds, a
//! stop that presses and a motor or spring at work are its held rows, which are solved together
//! with those of every joint in its group. What is left is loose, and is solved alone before them.
use std::ops::Range;

use thrum_core::profile::{Number as N, Vector, direction_turn};
use thrum_sim3d::Vector3;

use super::super::solver::{Motion, Rates, Row, Soft, tangents};
use crate::{
    Body, Turn,
    joint::{Aim, Frame, Joint, JointKind, Pushes, TAU},
};

/// How stiffly a joint closes what has opened in it, in swings a second and as a damping ratio.
const HOLD: (N, N) = (N::literal(60.0), N::literal(2.0));
/// The most of the sub-step rate that anything here swings at.
const SWING_RATE: N = N::literal(0.25);
/// Fastest a held row closes, in metres or radians a second.
const CLOSING: N = N::literal(10.0);
/// Fastest a loose stop is pushed back.
const PUSH_BACK: N = N::literal(3.0);
/// How near its stop a joint that still presses on it counts as held by it.
const AT_STOP: N = N::literal(0.05);
/// The slowest spring, below which its give is more than a number can hold.
const LEAST_SWINGS: N = N::literal(0.001);
/// How near its place a motor or a spring has arrived, in metres or radians: a quarter of a degree.
pub(super) const ARRIVED: N = N::literal(0.0044);
/// How soon a motor slows down for the place it goes to: what is left, this many times a second.
const ARRIVING: N = N::literal(8.0);

/// Where a held row's push is kept in its joint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Slot {
    /// One of the ways the joint holds: along the three axes, then about them.
    Hold(usize),
    Low,
    High,
    Lean,
    Drive,
}

impl Slot {
    /// Whether the row only pushes one way.
    pub(super) fn is_stop(self) -> bool {
        matches!(self, Self::Low | Self::High | Self::Lean)
    }

    pub(super) fn of(self, pushes: &mut Pushes) -> &mut N {
        match self {
            Self::Hold(way) => &mut pushes.hold[way],
            Self::Low => &mut pushes.stops[0],
            Self::High => &mut pushes.stops[1],
            Self::Lean => &mut pushes.lean,
            Self::Drive => &mut pushes.drive,
        }
    }

    pub(super) fn push(self, mut pushes: Pushes) -> N {
        *self.of(&mut pushes)
    }
}

/// A row that is solved with the others of its group.
#[derive(Clone, Copy, Debug)]
pub(super) struct Held {
    pub(super) row: Row,
    /// How far open it is, the room before a stop, or for a drive the speed it is to lose.
    pub(super) off: N,
    /// How much a spring gives, a unit of push, and what share that is of how freely the joint
    /// moves with all else that it holds.
    pub(super) soft: N,
    pub(super) share: N,
    pub(super) slot: Slot,
}

/// What drives a joint in this sub-step.
#[derive(Clone, Copy, Debug)]
struct Drive {
    row: Row,
    /// The speed it is to lose.
    off: N,
    /// A spring's give. A motor has none.
    soft: Option<Soft>,
    /// The most it pushes in a sub-step.
    most: N,
}

/// A joint at work, for one tick.
pub(super) struct Live {
    /// Ranks of the bodies it holds, `a` before `b`. The world is past the last.
    pub(super) ranks: (usize, usize),
    /// Its frames in the axes that each side's motion turns, from the centre of mass.
    frames: [Frame; 2],
    /// From one centre of mass to the other at the start of the tick.
    between: Vector3,
    held: [Held; 6],
    count: usize,
    stops: Option<(Row, [N; 2])>,
    lean: Option<(Row, N)>,
    drive: Option<Drive>,
    /// The friction of turning, or along a slide, and then of swinging on a tether.
    friction: [Row; 5],
    /// How many of the first three there are, and whether there are the last two.
    rubs: (usize, bool),
    /// How fast a tether is let out, and how far it is when the tick ends.
    winds: N,
    out: N,
    /// What it pulled and bore in the sub-steps so far.
    sums: [Vector3; 2],
    /// What its motor or spring gave in them.
    driven: N,
}

/// Where a joint's two frames are in a sub-step.
struct Pose {
    /// From each centre of mass to its own point. A slide's `a` holds the point on `b` wherever
    /// that is along it, so its arm reaches there.
    arms: [Vector3; 2],
    /// From the point on `a` to the point on `b`.
    apart: Vector3,
    /// The axes of the frame on `a`.
    axes: [Vector3; 3],
    /// X of the frame on `b`.
    along: Vector3,
    /// The turn between the frames, the short way round.
    turned: Turn,
}

impl Pose {
    /// How far the second frame has turned about X.
    fn twist(&self) -> N {
        angle(self.turned.w, self.turned.x) * N::from_i32(2)
    }

    /// Where a joint with a free way stands on it.
    fn place(&self, joint: &Joint) -> N {
        match joint.kind {
            JointKind::Tether { .. } => self.apart.length(),
            JointKind::Slide => self.apart.dot(self.axes[0]),
            _ => joint.settled(self.twist()),
        }
    }
}

/// The angle of a direction from X, in radians, exact to the last bits about none.
fn angle(x: N, y: N) -> N {
    let turned = direction_turn(Vector { x, y: y.abs() }) * TAU;
    if y < N::ZERO { -turned } else { turned }
}

impl Live {
    pub(super) fn new(
        joint: &Joint,
        ranks: (usize, usize),
        bodies: [Option<&Body>; 2],
        motions: &[Motion],
    ) -> Self {
        let side = |at: usize| {
            let frame = joint.frames[at];
            let Some(body) = bodies[at] else {
                return (frame, Vector3::ZERO);
            };
            let arm = frame.at - body.local_centre();
            // What does not move this tick has no turn of its own in its motion.
            let stands = [ranks.0, ranks.1].map(|rank| motions[rank].stands)[at];
            let frame = if stands {
                Frame {
                    at: body.turn.rotate(arm),
                    turn: frame.turn.then(body.turn),
                }
            } else {
                Frame { at: arm, ..frame }
            };
            (frame, body.centre())
        };
        let (a, b) = (side(0), side(1));
        let none = Held {
            row: Row::default(),
            off: N::ZERO,
            soft: N::ZERO,
            share: N::ZERO,
            slot: Slot::Drive,
        };
        Self {
            ranks,
            frames: [a.0, b.0],
            between: b.1 - a.1,
            held: [none; 6],
            count: 0,
            stops: None,
            lean: None,
            drive: None,
            friction: [Row::default(); 5],
            rubs: (0, false),
            winds: N::ZERO,
            out: N::ZERO,
            sums: [Vector3::ZERO; 2],
            driven: N::ZERO,
        }
    }

    /// Each body it holds, with how far from the centre of mass it does.
    pub(super) fn arms(&self) -> [(usize, N); 2] {
        let [a, b] = self.frames.map(|frame| frame.at.length());
        [(self.ranks.0, a), (self.ranks.1, b)]
    }

    pub(super) fn held(&self) -> &[Held] {
        &self.held[..self.count]
    }

    fn holds(&self, slot: Slot) -> bool {
        self.held().iter().any(|held| held.slot == slot)
    }

    fn hold(&mut self, row: Row, off: N, slot: Slot) {
        if let Some(held) = self.held.get_mut(self.count) {
            *held = Held {
                row,
                off,
                soft: N::ZERO,
                share: N::ZERO,
                slot,
            };
            self.count += 1;
        }
    }

    /// Hold a row no more. It is solved with the loose ones from now on.
    pub(super) fn let_go(&mut self, at: usize) -> Row {
        let gone = self.held[at].row;
        self.held.copy_within(at + 1..self.count, at);
        self.count -= 1;
        gone
    }

    pub(super) fn soften(&mut self, at: usize, soft: N) {
        self.held[at].soft = soft;
    }

    fn pose(&self, joint: &Joint, motions: &[Motion]) -> Pose {
        let (a, b) = (&motions[self.ranks.0], &motions[self.ranks.1]);
        let first = a.turn.rotate(self.frames[0].at);
        let second = b.turn.rotate(self.frames[1].at);
        let apart = (b.moved - a.moved) + self.between + (second - first);
        let faces = [a, b].map(|side| side.turn);
        let faces = [
            self.frames[0].turn.then(faces[0]),
            self.frames[1].turn.then(faces[1]),
        ];
        let mut turned = faces[1].then(faces[0].conjugate());
        if turned.w < N::ZERO {
            turned = Turn {
                w: -turned.w,
                x: -turned.x,
                y: -turned.y,
                z: -turned.z,
            };
        }
        Pose {
            arms: [
                if joint.kind == JointKind::Slide {
                    first + apart
                } else {
                    first
                },
                second,
            ],
            apart,
            axes: Vector3::AXES.map(|axis| faces[0].rotate(axis)),
            along: faces[1].rotate(Vector3::AXES[0]),
            turned,
        }
    }

    /// Set how fast a tether is let out in this tick: at any speed, and pulled in at a limited one.
    pub(super) fn wind(&mut self, joint: &Joint, tick: N) {
        let length = joint.kind.length();
        self.winds = (length - joint.wound) / tick;
        self.out = length;
        if self.winds < -CLOSING {
            self.winds = -CLOSING;
            self.out = joint.wound - CLOSING * tick;
        }
    }

    /// Whether a tether is let out or pulled in, in this tick.
    pub(super) fn is_wound(&self) -> bool {
        self.winds != N::ZERO
    }

    /// Let it out for a sub-step.
    pub(super) fn pay_out(&self, joint: &mut Joint, h: N) {
        joint.wound = joint.wound + self.winds * h;
    }

    /// Write the rows where the bodies are now.
    pub(super) fn ready(&mut self, joint: &Joint, motions: &[Motion], rates: &Rates) {
        let pose = self.pose(joint, motions);
        let sides = [&motions[self.ranks.0], &motions[self.ranks.1]];
        self.count = 0;
        self.rubs = (0, false);
        (self.stops, self.lean, self.drive) = (None, None, None);
        let along = |axis: Vector3| Row::new(sides, pose.arms, axis);
        let about = |axis: Vector3| Row::about(sides, axis);
        if matches!(joint.kind, JointKind::Tether { .. }) {
            let far = pose.apart.length();
            let way = if far > N::literal(1.0e-6) {
                pose.apart / far
            } else {
                Vector3::AXES[1]
            };
            self.stops = Some((along(way), [N::ONE, joint.wound - far]));
            self.press(joint);
            if joint.friction > N::ZERO {
                let [x, y, z] = Vector3::AXES.map(about);
                let [across, further] = tangents(way).map(along);
                self.friction = [x, y, z, across, further];
                self.rubs = (3, true);
            }
            return;
        }
        let first = usize::from(joint.kind == JointKind::Slide);
        for way in first..3 {
            let axis = pose.axes[way];
            self.hold(along(axis), pose.apart.dot(axis), Slot::Hold(way));
        }
        match joint.kind {
            JointKind::Weld | JointKind::Slide => {
                let turned = [pose.turned.x, pose.turned.y, pose.turned.z];
                for (way, half) in turned.into_iter().enumerate() {
                    let off = half * N::from_i32(2);
                    self.hold(about(pose.axes[way]), off, Slot::Hold(way + 3));
                }
            }
            JointKind::Hinge => {
                let off = pose.axes[0].cross(pose.along);
                for (way, axis) in pose.axes.into_iter().enumerate().skip(1) {
                    self.hold(about(axis), off.dot(axis), Slot::Hold(way + 3));
                }
            }
            _ => {}
        }
        self.free_way(joint, &pose, sides, rates);
        self.press(joint);
        self.drives(joint, rates);
    }

    /// The rows of the way that is free: its stops, how far it leans, its drive and friction.
    fn free_way(&mut self, joint: &Joint, pose: &Pose, sides: [&Motion; 2], rates: &Rates) {
        let axis = pose.axes[0];
        let row = match joint.kind {
            JointKind::Slide => Row::new(sides, pose.arms, axis),
            JointKind::Ball => {
                // A twist is felt about the line half way between the two frames' X.
                let near = N::ONE + axis.dot(pose.along);
                let half = if near > AT_STOP {
                    (axis + pose.along) / near
                } else {
                    axis
                };
                Row::about(sides, half)
            }
            _ => Row::about(sides, axis),
        };
        let place = if joint.stops.is_some() || joint.is_driven() {
            pose.place(joint)
        } else {
            N::ZERO
        };
        self.stops = joint
            .stops
            .map(|[low, high]| (row, [place - low, high - place]));
        self.lean = joint.lean.and_then(|most| {
            let across = axis.cross(pose.along);
            let sine = across.length();
            (sine > N::literal(1.0e-4)).then(|| {
                let leans = angle(axis.dot(pose.along), sine);
                (Row::about(sides, across / sine), most - leans)
            })
        });
        self.drive = match (joint.motor, joint.spring) {
            (Some(motor), _) if motor.aim.is_some() => {
                let speed = match motor.aim {
                    Some(Aim::Place { at, speed }) => {
                        (joint.off(at, place) * ARRIVING).clamp(-speed.abs(), speed.abs())
                    }
                    Some(Aim::Speed(speed)) => speed,
                    None => N::ZERO,
                };
                Some(Drive {
                    row,
                    off: -speed,
                    soft: None,
                    most: motor.most * rates.h,
                })
            }
            (_, Some(spring)) => {
                let swings = spring
                    .hertz
                    .clamp(LEAST_SWINGS, SWING_RATE * rates.inverse_h);
                let soft = Soft::new(swings, spring.ratio, rates.h);
                Some(Drive {
                    row,
                    off: soft.bias_rate * joint.off(place, spring.rest),
                    soft: Some(soft),
                    most: N::literal(f32::MAX),
                })
            }
            _ => None,
        };
        if joint.friction > N::ZERO {
            match joint.kind {
                JointKind::Ball => {
                    let about = Vector3::AXES.map(|axis| Row::about(sides, axis));
                    self.friction[..3].copy_from_slice(&about);
                    self.rubs.0 = 3;
                }
                JointKind::Hinge | JointKind::Slide => {
                    self.friction[0] = row;
                    self.rubs.0 = 1;
                }
                _ => {}
            }
        }
    }

    /// Hold the stops that press.
    fn press(&mut self, joint: &Joint) {
        let presses = |room: N, push: N| (room <= N::ZERO || push > N::ZERO) && room < AT_STOP;
        let pushes = &joint.pushes;
        if let Some((row, [below, above])) = self.stops {
            if presses(below, pushes.stops[0]) {
                self.hold(row, below, Slot::Low);
            }
            if presses(above, pushes.stops[1]) {
                self.hold(row.flipped(), above, Slot::High);
            }
        }
        if let Some((row, room)) = self.lean
            && presses(room, pushes.lean)
        {
            self.hold(row.flipped(), room, Slot::Lean);
        }
    }

    /// Hold the drive, unless a stop holds that way or the motor already gives all it has.
    fn drives(&mut self, joint: &Joint, rates: &Rates) {
        let Some(drive) = self.drive else {
            return;
        };
        let spent = joint.pushes.drive.abs() >= drive.most;
        if spent || self.holds(Slot::Low) || self.holds(Slot::High) || rates.h <= N::ZERO {
            return;
        }
        self.hold(drive.row, drive.off, Slot::Drive);
        if let (Some(soft), Some(held)) = (drive.soft, self.held.get_mut(self.count - 1)) {
            held.share = soft.impulse_scale / soft.mass_scale;
        }
    }

    /// The most the motor or spring pushes in a sub-step.
    pub(super) fn most(&self) -> N {
        self.drive.map_or(N::ZERO, |drive| drive.most)
    }

    /// Every row with the push it holds now.
    fn pushing(&self, pushes: &Pushes) -> impl Iterator<Item = (Row, N)> {
        let held = self.held().iter();
        let held = held.map(|held| (held.row, held.slot.push(*pushes)));
        let loose = |slot| (!self.holds(slot)).then(|| slot.push(*pushes));
        let stops = self.stops.into_iter().flat_map(move |(row, _)| {
            let low = loose(Slot::Low).map(|push| (row, push));
            low.into_iter()
                .chain(loose(Slot::High).map(|push| (row, -push)))
        });
        let lean = self
            .lean
            .and_then(|(row, _)| Some((row, -loose(Slot::Lean)?)));
        let drive = self
            .drive
            .and_then(|drive| Some((drive.row, loose(Slot::Drive)?)));
        let friction = |rows: Range<usize>| {
            let pushes = pushes.friction;
            rows.map(move |at| (self.friction[at], pushes[at]))
        };
        let [turning, swinging] = self.rubbing().map(friction);
        held.chain(stops)
            .chain(lean)
            .chain(drive)
            .chain(turning)
            .chain(swinging)
    }

    /// Give again what the last sub-step gave.
    pub(super) fn warm_start(&self, joint: &Joint, motions: &mut [Motion]) {
        for (row, push) in self.pushing(&joint.pushes) {
            row.push(motions, self.ranks, push);
        }
    }

    /// Add what the joint pulls and bears in this sub-step to the tick's.
    pub(super) fn add_up(&mut self, joint: &Joint) {
        let mut sums = self.sums;
        for (row, push) in self.pushing(&joint.pushes) {
            if row.turns() {
                sums[1] = sums[1] + row.arm() * push;
            } else {
                sums[0] = sums[0] + row.axis() * push;
            }
        }
        self.sums = sums;
        self.driven = self.driven + joint.pushes.drive;
    }

    /// The push on the second body in the tick so far.
    pub(super) fn pulled(&self) -> Vector3 {
        self.sums[0]
    }

    /// Whether what it leaves free may still be on its way: its friction gives all it has, or it has
    /// none, or a spring pulls it from somewhere else. At rest a pin holds with less.
    pub(super) fn slides(&self, joint: &Joint) -> bool {
        if joint.kind == JointKind::Weld {
            return false;
        }
        if let Some(spring) = joint.spring
            && joint.off(joint.reading.place, spring.rest).abs() > ARRIVED
        {
            return true;
        }
        let most = joint.friction * joint.pushes.pull(joint.kind) * N::literal(0.99);
        self.rubbing().into_iter().any(|part| {
            let pushes = joint.pushes.friction[part].iter();
            let square = pushes.fold(N::ZERO, |sum, &push| sum + push * push);
            square >= most * most
        })
    }

    /// Leave in the joint where it is, how fast it moves and what it carried over the tick.
    pub(super) fn read(&self, joint: &mut Joint, motions: &[Motion], tick: N) {
        // The sub-steps' shares round, and could leave it a hair from its length for good.
        joint.wound = self.out;
        let pose = self.pose(joint, motions);
        let sides = [&motions[self.ranks.0], &motions[self.ranks.1]];
        let axis = pose.axes[0];
        let row = match joint.kind {
            JointKind::Slide => Row::new(sides, pose.arms, axis),
            JointKind::Tether { .. } => {
                let far = pose.apart.length();
                let way = if far > N::ZERO {
                    pose.apart / far
                } else {
                    Vector3::ZERO
                };
                Row::new(sides, pose.arms, way)
            }
            _ => Row::about(sides, axis),
        };
        joint.reading.place = pose.place(joint);
        joint.reading.speed = row.speed(motions, self.ranks);
        let [pull, turn] = self.sums.map(|sum| sum.length() / tick);
        (joint.reading.load, joint.reading.torque) = (pull, turn);
        joint.reading.drive = self.driven / tick;
    }

    /// Solve the loose rows one at a time.
    pub(super) fn solve_loose(
        &self,
        joint: &mut Joint,
        motions: &mut [Motion],
        rates: &Rates,
        bias: bool,
    ) {
        self.rub(joint, motions);
        if let Some(drive) = self.drive
            && !self.holds(Slot::Drive)
        {
            let row = &drive.row;
            let was = joint.pushes.drive;
            let speed = row.speed(motions, self.ranks) + drive.off;
            let change = drive.soft.map_or(-(row.mass() * speed), |soft| {
                -(row.mass() * soft.mass_scale * speed) - soft.impulse_scale * was
            });
            let now = (was + change).clamp(-drive.most, drive.most);
            row.push(motions, self.ranks, now - was);
            joint.pushes.drive = now;
        }
        let stops = hold_soft(rates);
        let mut stop = |row: Row, room: N, grows: N, push: &mut N| {
            let (mut close, mut mass, mut give) = (N::ZERO, N::ONE, N::ZERO);
            if room > N::ZERO {
                close = room * rates.inverse_h;
            } else if bias {
                close = (stops.bias_rate * room).max(-PUSH_BACK);
                (mass, give) = (stops.mass_scale, stops.impulse_scale);
            }
            let speed = row.speed(motions, self.ranks) + grows + close;
            let now = (*push - row.mass() * mass * speed - give * *push).max(N::ZERO);
            row.push(motions, self.ranks, now - *push);
            *push = now;
        };
        if let Some((row, [below, above])) = self.stops {
            if !self.holds(Slot::Low) && !matches!(joint.kind, JointKind::Tether { .. }) {
                stop(row, below, N::ZERO, &mut joint.pushes.stops[0]);
            }
            if !self.holds(Slot::High) {
                stop(row.flipped(), above, self.winds, &mut joint.pushes.stops[1]);
            }
        }
        if let Some((row, room)) = self.lean {
            if !self.holds(Slot::Lean) {
                stop(row.flipped(), room, N::ZERO, &mut joint.pushes.lean);
            }
        } else {
            joint.pushes.lean = N::ZERO;
        }
    }

    /// Which rows of friction there are, in the two parts that are each limited.
    fn rubbing(&self) -> [Range<usize>; 2] {
        let (turning, swings) = self.rubs;
        [0..turning, 3..if swings { 5 } else { 3 }]
    }

    /// The friction, at most a share of the pull that the joint carries.
    fn rub(&self, joint: &mut Joint, motions: &mut [Motion]) {
        let most = joint.friction * joint.pushes.pull(joint.kind);
        for part in self.rubbing().into_iter().filter(|part| !part.is_empty()) {
            let rows = &self.friction[part.clone()];
            let kept = &mut joint.pushes.friction[part];
            let mut now = [N::ZERO; 3];
            let mut square = N::ZERO;
            for (now, (row, kept)) in now.iter_mut().zip(rows.iter().zip(&*kept)) {
                *now = *kept - row.mass() * row.speed(motions, self.ranks);
                square = square + *now * *now;
            }
            let share = if square > most * most {
                most / square.sqrt()
            } else {
                N::ONE
            };
            for (now, (row, kept)) in now.into_iter().zip(rows.iter().zip(kept)) {
                let now = now * share;
                row.push(motions, self.ranks, now - *kept);
                *kept = now;
            }
        }
    }

    /// The speed that a held row still has to give, with the push that is to close it or not.
    pub(super) fn wants(
        &self,
        held: &Held,
        joint: &Joint,
        motions: &[Motion],
        rates: &Rates,
        bias: bool,
    ) -> N {
        let speed = held.row.speed(motions, self.ranks);
        if held.slot == Slot::Drive {
            return -(speed + held.off + held.soft * joint.pushes.drive);
        }
        // The room before the end of a line grows as it is let out.
        let speed = if held.slot == Slot::High {
            speed + self.winds
        } else {
            speed
        };
        if !bias {
            return -speed;
        }
        let fastest = if held.slot.is_stop() && held.off > N::ZERO {
            held.off * rates.inverse_h
        } else {
            CLOSING
        };
        -(speed + (hold_soft(rates).bias_rate * held.off).clamp(-CLOSING, fastest))
    }
}

/// How a joint closes, in a sub-step of this length.
fn hold_soft(rates: &Rates) -> Soft {
    let (hertz, ratio) = HOLD;
    Soft::new(hertz.min(SWING_RATE * rates.inverse_h), ratio, rates.h)
}
