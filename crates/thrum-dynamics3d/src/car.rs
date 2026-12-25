//! A car: a body on four wheels, and what its driver asks of it.
//!
//! A wheel is no body. It is a disc that the step lets down along its suspension until it stands
//! on something, and a spring and a tyre that push there (`step/cars.rs`). The car keeps its
//! wheels, so whoever keeps the car has all that the next tick starts from.
use std::fmt;

use thrum_core::{
    StableId,
    profile::{Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader},
};
use thrum_sim3d::Vector3;

use crate::{
    ContactPartner,
    body::{decode_vector, encode_vector},
    joint::{decode_all, encode_all},
};

/// Which wheels the engine turns.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Axle {
    /// The two in front.
    Front,
    /// The two behind.
    #[default]
    Rear,
    /// All four.
    Both,
}

/// What a driver asks of a car for one tick. The step uses it up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wish {
    /// How far the gas is down, from 0 to 1.
    pub gas: N,
    /// How far the brake is down, from 0 to 1. From a stand it backs up.
    pub brake: N,
    /// How hard to turn, from -1 for left to 1 for right.
    pub steer: N,
    /// Whether the handbrake holds the back wheels.
    pub handbrake: bool,
}

/// One wheel as the last step left it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wheel {
    /// How far its hub is below the top of its travel.
    pub drop: N,
    /// How fast it turns, in radians a second. Above zero it rolls ahead.
    pub spin: N,
    /// How far round it is, in radians, from 0 to a whole turn.
    pub rolled: N,
    /// What it stands on, or none in the air.
    pub on: Option<ContactPartner>,
    /// Where it touches, in the world.
    pub point: Vector3,
    /// The way out of what it touches there.
    pub normal: Vector3,
    /// What it carried over the tick, in newtons.
    pub load: N,
    /// How far the tyre slides, as a share of the slide at which it grips best. Past 1 it slips.
    pub slip: N,
    /// The pushes of the last sub-step, which the next one starts from: of the spring, of the end
    /// of its travel, and of the tyre to its right and ahead.
    pub(crate) press: N,
    pub(crate) stop: N,
    pub(crate) side: N,
    pub(crate) along: N,
}

impl Wheel {
    /// Everything it holds but what it stands on.
    fn numbers(&self) -> [N; 9] {
        let turning = [self.drop, self.spin, self.rolled, self.load, self.slip];
        let [a, b, c, d, e] = turning;
        [a, b, c, d, e, self.press, self.stop, self.side, self.along]
    }
}

/// What a car did in the last step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarReading {
    /// Metres a second ahead over the ground that carries it, below zero as it backs up.
    pub speed: N,
    /// Radians between where it points and where it goes, above zero as it slides to its right.
    pub drift: N,
    /// The gear it is in, from 1, or 0 as it backs up.
    pub gear: u8,
    /// How fast its engine turns, from 0 to 1.
    pub revs: N,
}

/// Four wheels under a body, in the body's axes: ahead is -Z and right is +X.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Car {
    /// Metres from the middle of the left wheels to the middle of the right ones.
    pub track: N,
    /// Metres from the front wheels to the back ones, with the body's origin half way.
    pub base: N,
    /// The radius of a wheel.
    pub radius: N,
    /// The width of its tread.
    pub width: N,
    /// How far a wheel moves up and down.
    pub travel: N,
    /// The gap under the body at rest.
    pub clearance: N,
    /// The most it reaches on level ground, in metres a second.
    pub top_speed: N,
    /// Seconds to 100 km/h, if its tyres can.
    pub to_hundred: N,
    /// How hard the tyres hold, as a share of what they carry.
    pub grip: N,
    /// The share of its grip that a sliding tyre keeps.
    pub keeps: N,
    /// How much the car helps its driver, from 0 to 1.
    pub steady: N,
    /// Which wheels the engine turns.
    pub driven: Axle,
    /// How many gears it has, for its reading alone.
    pub gears: u8,
    /// What its driver asks of it in the next step.
    pub wish: Wish,
    /// Front left, front right, back left, back right.
    pub(crate) wheels: [Wheel; 4],
    /// How far the front wheels are turned, in radians to the right.
    pub(crate) steered: N,
    /// How long it has lain on its roof or its side.
    pub(crate) over: N,
    pub(crate) reading: CarReading,
}

/// A car with its identity, which is its body's too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarEntry {
    /// The body that it carries.
    pub id: StableId,
    /// The car.
    pub car: Car,
}

/// Why a car cannot be.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CarError {
    /// One of its numbers is not finite.
    Number,
    /// A size, a travel, a top speed or a time to 100 km/h is not above zero.
    Size,
    /// Its clearance or its grip is below zero.
    Below,
    /// What a tyre keeps, or how much it helps, is not from 0 to 1.
    Share,
    /// It has no gears.
    Gears,
}

impl fmt::Display for CarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Number => "one of its numbers is not finite",
            Self::Size => {
                "its track, base, wheels, travel, top speed and time to 100 km/h have to be above \
                 zero"
            }
            Self::Below => "its clearance and its grip have to be zero or more",
            Self::Share => "what it keeps and how steady it is have to be from 0 to 1",
            Self::Gears => "it needs a gear",
        })
    }
}

impl std::error::Error for CarError {}

impl Car {
    /// A car with its wheels this far apart, this far from front to back and of this radius.
    #[must_use]
    pub fn new(track: N, base: N, radius: N) -> Self {
        let mut car = Self {
            track,
            base,
            radius,
            width: radius * N::literal(0.7),
            travel: N::literal(0.25),
            clearance: N::literal(0.2),
            top_speed: N::from_i32(70),
            to_hundred: N::from_i32(4),
            grip: N::literal(1.6),
            keeps: N::literal(0.8),
            steady: N::ONE,
            driven: Axle::Rear,
            gears: 6,
            wish: Wish::default(),
            wheels: [Wheel::default(); 4],
            steered: N::ZERO,
            over: N::ZERO,
            reading: CarReading {
                gear: 1,
                ..CarReading::default()
            },
        };
        car.settle();
        car
    }

    /// Put its wheels half way down, where they stand at rest.
    pub fn settle(&mut self) {
        for wheel in &mut self.wheels {
            wheel.drop = self.travel * N::literal(0.5);
        }
    }

    /// The wheels as the last step left them: front left, front right, back left, back right.
    #[must_use]
    pub fn wheels(&self) -> &[Wheel; 4] {
        &self.wheels
    }

    /// How far the front wheels are turned, in radians to the right.
    pub fn steered(&self) -> N {
        self.steered
    }

    /// What it did in the last step.
    #[must_use]
    pub fn reading(&self) -> CarReading {
        self.reading
    }

    /// Set its wheels turning as if it had been going this fast, and have them push at nothing yet:
    /// it was put where it is.
    pub fn roll(&mut self, speed: N) {
        for wheel in &mut self.wheels {
            wheel.spin = speed / self.radius;
            for push in [
                &mut wheel.press,
                &mut wheel.stop,
                &mut wheel.side,
                &mut wheel.along,
            ] {
                *push = N::ZERO;
            }
        }
    }

    /// Where the hub of a wheel is at the top of its travel, in the axes of a body whose lowest
    /// point is this high.
    #[must_use]
    pub fn mount(&self, wheel: usize, lowest: N) -> Vector3 {
        let half = N::literal(0.5);
        let (right, back) = (wheel % 2 == 1, wheel >= 2);
        let side = |past: bool, apart: N| if past { apart * half } else { -(apart * half) };
        Vector3::new(
            side(right, self.track),
            lowest + self.radius - self.clearance + self.travel * half,
            side(back, self.base),
        )
    }

    fn sizes(&self) -> [N; 7] {
        [
            self.track,
            self.base,
            self.radius,
            self.width,
            self.travel,
            self.top_speed,
            self.to_hundred,
        ]
    }

    fn settings(&self) -> [N; 11] {
        let [a, b, c, d, e, f, g] = self.sizes();
        [
            a,
            b,
            c,
            d,
            e,
            f,
            g,
            self.clearance,
            self.grip,
            self.keeps,
            self.steady,
        ]
    }

    /// Why the step would refuse the car, if it would.
    ///
    /// # Errors
    /// The first thing that is wrong with it.
    pub fn check(&self) -> Result<(), CarError> {
        let shares = [self.keeps, self.steady];
        if !self.is_finite() {
            Err(CarError::Number)
        } else if self.sizes().iter().any(|&size| size <= N::ZERO) {
            Err(CarError::Size)
        } else if self.clearance < N::ZERO || self.grip < N::ZERO {
            Err(CarError::Below)
        } else if shares.iter().any(|&x| x < N::ZERO || x > N::ONE) {
            Err(CarError::Share)
        } else if self.gears == 0 {
            Err(CarError::Gears)
        } else {
            Ok(())
        }
    }
}

impl StateEncode for Axle {
    fn encode(&self, digest: &mut Digest<'_>) {
        let number: u8 = match self {
            Self::Front => 0,
            Self::Rear => 1,
            Self::Both => 2,
        };
        number.encode(digest);
    }
}

impl StateDecode for Axle {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        match u8::decode(reader)? {
            0 => Ok(Self::Front),
            1 => Ok(Self::Rear),
            2 => Ok(Self::Both),
            _ => Err(StateDecodeError::Invalid),
        }
    }
}

impl StateEncode for Wheel {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_all(&self.numbers(), digest);
        match self.on {
            None => 0_u8.encode(digest),
            Some(ContactPartner::Body(id)) => {
                1_u8.encode(digest);
                id.0.encode(digest);
            }
            Some(ContactPartner::LevelPiece(piece)) => {
                2_u8.encode(digest);
                piece.encode(digest);
            }
        }
        if self.on.is_some() {
            encode_vector(self.point, digest);
            encode_vector(self.normal, digest);
        }
    }
}

impl StateDecode for Wheel {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let numbers = decode_all(reader)?;
        let [drop, spin, rolled, load, slip, press, stop, side, along] = numbers;
        let on = match u8::decode(reader)? {
            0 => None,
            1 => Some(ContactPartner::Body(StableId(u128::decode(reader)?))),
            2 => Some(ContactPartner::LevelPiece(u64::decode(reader)?)),
            _ => return Err(StateDecodeError::Invalid),
        };
        let (point, normal) = if on.is_some() {
            (decode_vector(reader)?, decode_vector(reader)?)
        } else {
            (Vector3::ZERO, Vector3::ZERO)
        };
        Ok(Self {
            drop,
            spin,
            rolled,
            on,
            point,
            normal,
            load,
            slip,
            press,
            stop,
            side,
            along,
        })
    }
}

impl StateEncode for Car {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_all(&self.settings(), digest);
        self.driven.encode(digest);
        self.gears.encode(digest);
        encode_all(&[self.wish.gas, self.wish.brake, self.wish.steer], digest);
        self.wish.handbrake.encode(digest);
        for wheel in &self.wheels {
            wheel.encode(digest);
        }
        let reading = &self.reading;
        let kept = [
            self.steered,
            self.over,
            reading.speed,
            reading.drift,
            reading.revs,
        ];
        encode_all(&kept, digest);
        reading.gear.encode(digest);
    }
}

impl StateDecode for Car {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let settings = decode_all(reader)?;
        let [
            track,
            base,
            radius,
            width,
            travel,
            top_speed,
            to_hundred,
            clearance,
            grip,
            keeps,
            steady,
        ] = settings;
        let driven = Axle::decode(reader)?;
        let gears = u8::decode(reader)?;
        let [gas, brake, steer] = decode_all(reader)?;
        let handbrake = bool::decode(reader)?;
        let mut wheels = [Wheel::default(); 4];
        for wheel in &mut wheels {
            *wheel = Wheel::decode(reader)?;
        }
        let [steered, over, speed, drift, revs] = decode_all(reader)?;
        let gear = u8::decode(reader)?;
        Ok(Self {
            track,
            base,
            radius,
            width,
            travel,
            clearance,
            top_speed,
            to_hundred,
            grip,
            keeps,
            steady,
            driven,
            gears,
            wish: Wish {
                gas,
                brake,
                steer,
                handbrake,
            },
            wheels,
            steered,
            over,
            reading: CarReading {
                speed,
                drift,
                gear,
                revs,
            },
        })
    }
}
