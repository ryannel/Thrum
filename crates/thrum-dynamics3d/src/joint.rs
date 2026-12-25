//! A joint: which ways two bodies are held to each other, which are free, and what drives them.
//!
//! A joint has a frame on each of its bodies. What it holds, it keeps the two frames together in.
//! What it leaves free may be stopped, sprung or driven by a motor. The step solves it with the
//! contacts (`step/joints.rs`), and leaves in it the pushes that the next tick starts from.
use std::fmt;

use thrum_core::{
    StableId,
    profile::{Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader},
};
use thrum_sim3d::Vector3;

use crate::{
    BodyState, Turn,
    body::{decode_vector, encode_vector, vec_is_finite},
};

/// Where a joint takes hold of a body and which way it faces there: from the body's origin and in
/// its axes, or in the world's for a joint that holds on to no body.
///
/// X is the axis of a hinge and of a slide, and the line that a ball leans from and twists about.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    /// The point that is held.
    pub at: Vector3,
    /// The way it faces.
    pub turn: Turn,
}

/// What a joint holds. The rest is free.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JointKind {
    /// Holds the two points together and lets the bodies turn every way.
    Ball,
    /// Lets them turn about X alone.
    Hinge,
    /// Lets them move along X alone.
    Slide,
    /// Holds everything.
    Weld,
    /// Holds nothing until the points are this far apart, and lets them go no farther.
    Tether {
        /// In metres.
        length: N,
    },
}

/// What pulls a hinge or a slide back to a place, as so many swings a second whatever it moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    /// Where it rests, in radians or metres.
    pub rest: N,
    /// Swings a second.
    pub hertz: N,
    /// How soon it stops: 1 does not swing past its rest, and less does.
    pub ratio: N,
}

/// What drives a hinge or a slide with a limited strength.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motor {
    /// The most it has, in newton metres or newtons.
    pub most: N,
    /// What it was told to do, or nothing if it lets go.
    pub aim: Option<Aim>,
}

/// What a motor was told to do, in radians or metres and seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    /// Keep to a speed. At none it stands still.
    Speed(N),
    /// Go to a place and stay there.
    Place {
        /// The place.
        at: N,
        /// The fastest it goes there.
        speed: N,
    },
}

/// The pushes a joint gave in the last sub-step, which the next one starts from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pushes {
    /// Along the three axes of the first frame, then about them.
    pub(crate) hold: [N; 6],
    /// Of the lower and the upper stop. A tether's end is its upper stop.
    pub(crate) stops: [N; 2],
    pub(crate) lean: N,
    pub(crate) drive: N,
    /// Of the friction, about the world's axes, or along or about X alone, and across a tether.
    pub(crate) friction: [N; 5],
}

impl Pushes {
    /// How hard the joint's points pull at each other.
    pub(crate) fn pull(&self, kind: JointKind) -> N {
        if matches!(kind, JointKind::Tether { .. }) {
            return self.stops[1];
        }
        Vector3::new(self.hold[0], self.hold[1], self.hold[2]).length()
    }
}

/// All that one step hands to the next of a joint that is made again for each.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Kept {
    pushes: Pushes,
    reading: Reading,
}

/// What a joint did in the last step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    /// How far a hinge or a slide is from where its frames meet, in radians or metres, and how
    /// long a tether is.
    pub place: N,
    /// How fast that grows, a second.
    pub speed: N,
    /// The pull it carried, in newtons.
    pub load: N,
    /// What it bore against turning, in newton metres.
    pub torque: N,
    /// What its motor or spring gave, in newton metres or newtons.
    pub drive: N,
}

/// Which joint this is: the entity that has it, and which of that entity's joints.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct JointId {
    /// Whatever owns the joint.
    pub owner: StableId,
    /// Which of its owner's joints it is.
    pub slot: u8,
}

/// One joint with its identity, which sets the order that joints are solved in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointEntry {
    /// The joint's identity.
    pub id: JointId,
    /// The joint.
    pub joint: Joint,
}

/// A joint between body `b` and body `a`, or between body `b` and the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joint {
    /// What it holds.
    pub kind: JointKind,
    /// The body it holds on to, or none for the world.
    pub a: Option<StableId>,
    /// The body it holds.
    pub b: StableId,
    /// Its frames on `a` and on `b`.
    pub frames: [Frame; 2],
    /// How far a hinge or a slide goes each way, and how far a ball twists, in radians or metres.
    pub stops: Option<[N; 2]>,
    /// How far a ball leans, in radians.
    pub lean: Option<N>,
    /// Pulls a hinge or a slide back while no motor drives it.
    pub spring: Option<Spring>,
    /// Drives a hinge or a slide.
    pub motor: Option<Motor>,
    /// What its pin resists, in newton metres or, along a slide, newtons for each newton of pull.
    /// A tether resists what swings on it by as many newtons, and what turns as a pin does.
    pub friction: N,
    /// The pull that breaks it, in newtons.
    pub breaks_at: Option<N>,
    /// What breaks it by turning, in newton metres.
    pub breaks_at_torque: Option<N>,
    /// Whether the two bodies touch each other as others do.
    pub touching: bool,
    broken: bool,
    /// How far a tether has been let out. It follows the length at an even pace through a tick, so
    /// that what hangs on a winch does not drop and catch at each one.
    pub(crate) wound: N,
    pub(crate) pushes: Pushes,
    pub(crate) reading: Reading,
}

/// Why a joint cannot be.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JointError {
    /// A number of its frames or settings is not finite.
    Number,
    /// It holds a body to itself.
    Itself,
    /// Its lower stop is not below its upper one.
    Stops,
    /// The stops of a joint that turns are more than a whole turn apart.
    Turn,
    /// A length, a lean, a strength, a friction or a load that breaks it is below zero.
    Below,
    /// A spring has no swings a second.
    Spring,
}

impl fmt::Display for JointError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Number => "one of its numbers is not finite",
            Self::Itself => "it joins a body to itself",
            Self::Stops => "its first stop has to be below its second",
            Self::Turn => "its stops have to be no more than a whole turn apart",
            Self::Below => {
                "its length, lean, strength, friction and breaking load have to be zero or more"
            }
            Self::Spring => {
                "its spring needs more than no swings a second, and a damping of zero or more"
            }
        })
    }
}

impl std::error::Error for JointError {}

/// The number of radians in a turn.
pub(crate) const TAU: N = N::literal(std::f32::consts::TAU);

impl Joint {
    /// A joint that holds `b` to `a`, or to the world, with its frames where they are given.
    #[must_use]
    pub fn new(kind: JointKind, a: Option<StableId>, b: StableId, frames: [Frame; 2]) -> Self {
        Self {
            kind,
            a,
            b,
            frames,
            stops: None,
            lean: None,
            spring: None,
            motor: None,
            friction: N::ZERO,
            breaks_at: None,
            breaks_at_torque: None,
            touching: false,
            broken: false,
            wound: kind.length(),
            pushes: Pushes::default(),
            reading: Reading::default(),
        }
    }

    /// The frame on another body, or on the world, that meets a frame on this one as both stand.
    #[must_use]
    pub fn meeting(frame: Frame, on: &BodyState, other: Option<&BodyState>) -> Frame {
        let at = on.position + on.turn.rotate(frame.at);
        let turn = frame.turn.then(on.turn);
        other.map_or(Frame { at, turn }, |other| Frame {
            at: other.turn.unrotate(at - other.position),
            turn: turn.then(other.turn.conjugate()),
        })
    }

    /// What the next step needs of it.
    pub(crate) fn kept(&self) -> Kept {
        Kept {
            pushes: self.pushes,
            reading: self.reading,
        }
    }

    /// Go on from what another step left.
    pub(crate) fn resume(&mut self, kept: Kept) {
        self.pushes = kept.pushes;
        self.reading = kept.reading;
    }

    /// What it did in the last step.
    #[must_use]
    pub fn reading(&self) -> Reading {
        self.reading
    }

    /// Whether it broke, or lost one of its bodies. It holds nothing until it is mended.
    #[must_use]
    pub fn is_broken(&self) -> bool {
        self.broken
    }

    /// Let go for good.
    pub fn break_apart(&mut self) {
        self.broken = true;
        self.pushes = Pushes::default();
        self.reading = Reading::default();
    }

    /// Hold again.
    pub fn mend(&mut self) {
        self.broken = false;
        self.wound = self.kind.length();
    }

    /// Why the step would refuse the joint, if it would.
    ///
    /// # Errors
    /// The first thing that is wrong with it.
    pub fn check(&self) -> Result<(), JointError> {
        if !self.is_finite() {
            return Err(JointError::Number);
        }
        if self.a == Some(self.b) {
            return Err(JointError::Itself);
        }
        if let Some([low, high]) = self.stops {
            if low >= high {
                return Err(JointError::Stops);
            }
            if self.kind != JointKind::Slide && high - low > TAU {
                return Err(JointError::Turn);
            }
        }
        let limits = [
            Some(self.kind.length()),
            self.lean,
            self.motor.map(|motor| motor.most),
            Some(self.friction),
            self.breaks_at,
            self.breaks_at_torque,
        ];
        if limits.into_iter().flatten().any(|limit| limit < N::ZERO) {
            return Err(JointError::Below);
        }
        match self.spring {
            Some(spring) if spring.hertz <= N::ZERO || spring.ratio < N::ZERO => {
                Err(JointError::Spring)
            }
            _ => Ok(()),
        }
    }

    /// What drives it now: the motor while it has an aim, and otherwise the spring.
    pub(crate) fn is_driven(&self) -> bool {
        self.spring.is_some() || self.motor.is_some_and(|motor| motor.aim.is_some())
    }

    /// A place as the joint counts it. The turns that a hinge may have lie evenly about the middle
    /// of its stops, or about where it was made.
    pub(crate) fn settled(&self, place: N) -> N {
        if matches!(self.kind, JointKind::Slide | JointKind::Tether { .. }) {
            return place;
        }
        let middle = self
            .stops
            .map_or(N::ZERO, |[low, high]| (low + high) * N::literal(0.5));
        middle + short_way(place - middle)
    }

    /// How far one place is from another: the short way round for a hinge with no stops between.
    pub(crate) fn off(&self, place: N, from: N) -> N {
        if self.stops.is_some() {
            self.settled(place) - self.settled(from)
        } else if self.kind == JointKind::Hinge {
            short_way(place - from)
        } else {
            place - from
        }
    }
}

/// An angle in radians the short way round, from half a turn back to half a turn on.
pub(crate) fn short_way(angle: N) -> N {
    let half = N::literal(std::f32::consts::PI);
    if angle.abs() <= half {
        return angle;
    }
    let turns = (angle / TAU + N::literal(0.5)).floor();
    angle - turns * TAU
}

impl StateEncode for Frame {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_vector(self.at, digest);
        self.turn.encode(digest);
    }
}

impl StateDecode for Frame {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            at: decode_vector(reader)?,
            turn: Turn::decode(reader)?,
        })
    }
}

/// Write numbers that may be missing, each after a mark that says whether it is there.
fn encode_some<const COUNT: usize>(numbers: Option<[N; COUNT]>, digest: &mut Digest<'_>) {
    numbers.is_some().encode(digest);
    encode_all(numbers.as_ref().map_or(&[], |numbers| numbers), digest);
}

pub(crate) fn encode_all(numbers: &[N], digest: &mut Digest<'_>) {
    for number in numbers {
        number.encode(digest);
    }
}

fn decode_some<const COUNT: usize>(
    reader: &mut StateReader<'_>,
) -> Result<Option<[N; COUNT]>, StateDecodeError> {
    bool::decode(reader)?
        .then(|| decode_all(reader))
        .transpose()
}

pub(crate) fn decode_all<const COUNT: usize>(
    reader: &mut StateReader<'_>,
) -> Result<[N; COUNT], StateDecodeError> {
    let mut numbers = [N::ZERO; COUNT];
    for number in &mut numbers {
        *number = N::decode(reader)?;
        if !number.is_finite() {
            return Err(StateDecodeError::Invalid);
        }
    }
    Ok(numbers)
}

impl Reading {
    fn numbers(self) -> [N; 5] {
        [self.place, self.speed, self.load, self.torque, self.drive]
    }
}

impl JointKind {
    /// The length of a tether. The others have none.
    pub(crate) fn length(self) -> N {
        match self {
            Self::Tether { length } => length,
            _ => N::ZERO,
        }
    }

    fn number(self) -> u8 {
        match self {
            Self::Ball => 0,
            Self::Hinge => 1,
            Self::Slide => 2,
            Self::Weld => 3,
            Self::Tether { .. } => 4,
        }
    }
}

impl Joint {
    fn numbers(&self) -> impl Iterator<Item = N> {
        let spring = self
            .spring
            .map(|spring| [spring.rest, spring.hertz, spring.ratio]);
        let aim = self.motor.map(|motor| match motor.aim {
            None => [motor.most, N::ZERO, N::ZERO],
            Some(Aim::Speed(speed)) => [motor.most, speed, N::ZERO],
            Some(Aim::Place { at, speed }) => [motor.most, at, speed],
        });
        let Pushes {
            hold,
            stops,
            lean,
            drive,
            friction,
        } = self.pushes;
        let reading = self.reading;
        [self.lean, self.breaks_at, self.breaks_at_torque]
            .into_iter()
            .flatten()
            .chain(self.stops.into_iter().flatten())
            .chain(spring.into_iter().flatten())
            .chain(aim.into_iter().flatten())
            .chain(hold)
            .chain(stops)
            .chain(friction)
            .chain([lean, drive, self.friction, self.kind.length(), self.wound])
            .chain(reading.numbers())
    }
}

impl StateEncode for Kept {
    fn encode(&self, digest: &mut Digest<'_>) {
        let pushes = &self.pushes;
        encode_all(&pushes.hold, digest);
        encode_all(&pushes.stops, digest);
        encode_all(&[pushes.lean], digest);
        encode_all(&pushes.friction, digest);
        encode_all(&self.reading.numbers(), digest);
    }
}

impl StateDecode for Kept {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let (hold, stops) = (decode_all(reader)?, decode_all(reader)?);
        let [lean] = decode_all(reader)?;
        let friction = decode_all(reader)?;
        let [place, speed, load, torque, drive] = decode_all(reader)?;
        Ok(Self {
            pushes: Pushes {
                hold,
                stops,
                lean,
                drive: N::ZERO,
                friction,
            },
            reading: Reading {
                place,
                speed,
                load,
                torque,
                drive,
            },
        })
    }
}

impl StateEncode for Joint {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.kind.number().encode(digest);
        if let JointKind::Tether { length } = self.kind {
            encode_all(&[length, self.wound], digest);
        }
        self.a.is_some().encode(digest);
        for id in self.a.into_iter().chain([self.b]) {
            id.0.encode(digest);
        }
        for frame in self.frames {
            frame.encode(digest);
        }
        encode_some(self.stops, digest);
        encode_some(self.lean.map(|lean| [lean]), digest);
        let spring = self.spring;
        encode_some(
            spring.map(|spring| [spring.rest, spring.hertz, spring.ratio]),
            digest,
        );
        encode_some(self.motor.map(|motor| [motor.most]), digest);
        match self.motor.and_then(|motor| motor.aim) {
            None => 0_u8.encode(digest),
            Some(Aim::Speed(speed)) => {
                1_u8.encode(digest);
                speed.encode(digest);
            }
            Some(Aim::Place { at, speed }) => {
                2_u8.encode(digest);
                encode_all(&[at, speed], digest);
            }
        }
        self.friction.encode(digest);
        encode_some(self.breaks_at.map(|most| [most]), digest);
        encode_some(self.breaks_at_torque.map(|most| [most]), digest);
        self.touching.encode(digest);
        self.broken.encode(digest);
        let pushes = &self.pushes;
        encode_all(&pushes.hold, digest);
        encode_all(&pushes.stops, digest);
        encode_all(&[pushes.lean, pushes.drive], digest);
        encode_all(&pushes.friction, digest);
        encode_all(&self.reading.numbers(), digest);
    }

    fn is_finite(&self) -> bool {
        let frames = self.frames.iter();
        frames
            .copied()
            .all(|frame| vec_is_finite(frame.at) && frame.turn.is_unit())
            && self.numbers().all(|number| number.is_finite())
    }
}

impl StateDecode for Joint {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let mut wound = N::ZERO;
        let kind = match u8::decode(reader)? {
            0 => JointKind::Ball,
            1 => JointKind::Hinge,
            2 => JointKind::Slide,
            3 => JointKind::Weld,
            4 => {
                let [length, out] = decode_all(reader)?;
                wound = out;
                JointKind::Tether { length }
            }
            _ => return Err(StateDecodeError::Invalid),
        };
        let a = bool::decode(reader)?
            .then(|| u128::decode(reader))
            .transpose()?
            .map(StableId);
        let b = StableId(u128::decode(reader)?);
        let frames = [Frame::decode(reader)?, Frame::decode(reader)?];
        let stops = decode_some(reader)?;
        let lean = decode_some(reader)?.map(|[lean]| lean);
        let spring = decode_some(reader)?.map(|[rest, hertz, ratio]| Spring { rest, hertz, ratio });
        let most = decode_some(reader)?.map(|[most]| most);
        let aim = match u8::decode(reader)? {
            0 => None,
            1 => Some(Aim::Speed(N::decode(reader)?)),
            2 => Some(Aim::Place {
                at: N::decode(reader)?,
                speed: N::decode(reader)?,
            }),
            _ => return Err(StateDecodeError::Invalid),
        };
        if most.is_none() && aim.is_some() {
            return Err(StateDecodeError::Invalid);
        }
        let friction = N::decode(reader)?;
        let breaks_at = decode_some(reader)?.map(|[most]| most);
        let breaks_at_torque = decode_some(reader)?.map(|[most]| most);
        let (touching, broken) = (bool::decode(reader)?, bool::decode(reader)?);
        let (hold, stops_pushed) = (decode_all(reader)?, decode_all(reader)?);
        let [lean_pushed, drive_pushed] = decode_all(reader)?;
        let rubbed = decode_all(reader)?;
        let [place, speed, load, torque, drive] = decode_all(reader)?;
        let joint = Self {
            kind,
            a,
            b,
            frames,
            stops,
            lean,
            spring,
            motor: most.map(|most| Motor { most, aim }),
            friction,
            breaks_at,
            breaks_at_torque,
            touching,
            broken,
            wound,
            pushes: Pushes {
                hold,
                stops: stops_pushed,
                lean: lean_pushed,
                drive: drive_pushed,
                friction: rubbed,
            },
            reading: Reading {
                place,
                speed,
                load,
                torque,
                drive,
            },
        };
        Ok(joint)
    }
}
