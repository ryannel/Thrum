//! Replays the template's cloak on one recorded run of poses, for a digest that is the same on every
//! machine, and times it.
//!
//! `tests/fixtures/deformables/cloak.bin` has the two nets and, for each tick, where the limbs and
//! the held points were. `thrum-animation`'s test `cloak::record` writes it in the order [`Reader`]
//! reads it here: places in 8,192ths of a metre, numbers of things in `u32` or `u16`, the rest `f32`.

mod costs;

use std::fmt::Write;

use thrum_core::profile::{Digest, Number, StateEncode as _};
use thrum_deformables::{
    COARSE_PACE, Cloth, FULL_PACE, Fabric, Length, Limb, Net, NetParts, Wearer, Went,
};
use thrum_sim3d::Vector3;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

pub use costs::costs;

const RECORDING: &[u8] = include_bytes!("../../../tests/fixtures/deformables/cloak.bin");
const RATE: i32 = 60;

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> [u8; N] {
        let (first, rest) = self.0.split_first_chunk().expect("a whole recording");
        self.0 = rest;
        *first
    }

    fn count(&mut self) -> usize {
        u32::from_le_bytes(self.take()) as usize
    }

    fn index(&mut self) -> u32 {
        u16::from_le_bytes(self.take()).into()
    }

    fn number(&mut self) -> Number {
        Number::literal(f32::from_le_bytes(self.take()))
    }

    fn short(&mut self) -> Number {
        Number::from_i32(i16::from_le_bytes(self.take()).into()) / Number::from_i32(8_192)
    }

    fn point(&mut self) -> Vector3 {
        Vector3::new(self.number(), self.number(), self.number())
    }

    fn place(&mut self) -> Vector3 {
        Vector3::new(self.short(), self.short(), self.short())
    }

    fn many<T>(&mut self, count: usize, mut read: impl FnMut(&mut Self) -> T) -> Vec<T> {
        (0..count).map(|_| read(self)).collect()
    }
}

/// What the wearer did in one tick.
struct Tick {
    went: Went,
    limbs: Vec<Limb>,
    held: Vec<Vector3>,
    floor: Option<Number>,
}

/// A cloak and what its wearer did.
struct Recording {
    /// The coarse net and the full one, with the pace of each.
    nets: [(Net, i32); 2],
    start: Vec<Vector3>,
    reach: Number,
    ticks: Vec<Tick>,
}

impl Recording {
    fn read() -> Self {
        let mut from = Reader(RECORDING);
        let points = [from.count(), from.count()];
        let [limbs, held, ticks] = [from.count(), from.count(), from.count()];
        let (unit, reach) = (from.number(), from.number());
        let rest = from.many(points[1], Reader::point);
        let start = from.many(points[1], Reader::place);
        let radii = from.many(limbs, |from| [from.number(), from.number()]);
        let held_points = from.many(held, Reader::index);
        let room = from.many(limbs * points[1], Reader::short);
        let paces = [COARSE_PACE, FULL_PACE];
        let nets = [0, 1].map(|level| {
            let own = points[level];
            let counts = [(); 4].map(|()| from.count());
            let mut lengths = |count, bends| {
                from.many(count, |from| Length {
                    points: [from.index(), from.index()],
                    rest: from.number(),
                    bends,
                })
            };
            let mut both = lengths(counts[0], false);
            both.extend(lengths(counts[1], true));
            let leashes = lengths(counts[2], false);
            let parts = NetParts {
                rest: rest[..own].to_vec(),
                lengths: both,
                leashes,
                faces: from.many(counts[3], |from| [from.index(), from.index(), from.index()]),
                held: held_points
                    .iter()
                    .copied()
                    .filter(|&point| (point as usize) < own)
                    .collect(),
                room: room
                    .chunks_exact(points[1])
                    .flat_map(|limb| &limb[..own])
                    .copied()
                    .collect(),
            };
            (Net::new(parts, unit).expect("a recorded net"), paces[level])
        });
        let ticks = from.many(ticks, |from| Tick {
            went: Went {
                by: from.place(),
                turned: [from.short(), from.short()],
                put: false,
            },
            floor: (from.short() > Number::ZERO).then_some(Number::ZERO),
            limbs: radii
                .iter()
                .map(|&radii| Limb {
                    ends: [from.place(), from.place()],
                    radii,
                })
                .collect(),
            held: from.many(held, Reader::place),
        });
        assert!(from.0.is_empty(), "a recording and no more");
        Self {
            nets,
            start,
            reach,
            ticks,
        }
    }

    fn wearer<'a>(&'a self, net: &Net, tick: &'a Tick) -> Wearer<'a> {
        Wearer {
            went: tick.went,
            limbs: &tick.limbs,
            held: &tick.held[..net.held().len()],
            reach: self.reach,
            wind: Vector3::ZERO,
            floor: tick.floor,
        }
    }

    /// Wear one of the nets through the run, and tell `each` of the cloth after every tick.
    fn wear(&self, (net, pace): &(Net, i32), mut each: impl FnMut(usize, &Cloth)) {
        let dt = Number::ONE / Number::from_i32(RATE);
        let first = self.wearer(net, &self.ticks[0]);
        let mut cloth = Cloth::new(net, &self.start[..net.points()], Vector3::ZERO, &first);
        for (index, tick) in self.ticks.iter().enumerate() {
            cloth.step(net, &Fabric::WOOL, &self.wearer(net, tick), dt, *pace);
            each(index + 1, &cloth);
        }
    }
}

/// Wear both nets through the recorded run, and give one digest of each at every tick: of its
/// points, their speeds and the frames of a picture halfway to them.
///
/// # Panics
/// The recording is not whole.
#[must_use]
pub fn digests() -> String {
    let recording = Recording::read();
    let mut output = String::new();
    for (name, net) in ["coarse", "full"].into_iter().zip(&recording.nets) {
        let half = Number::ONE / Number::from_i32(2);
        let mut frames = Vec::new();
        recording.wear(net, |tick, cloth| {
            let mut digest = Digest::default();
            cloth.digest(&mut digest);
            cloth.frames(&net.0, half, &mut frames);
            for number in frames.iter().flatten().flatten() {
                number.encode(&mut digest);
            }
            let digest = digest.finish();
            writeln!(output, "{name} {tick} {digest:016x}").expect("writing to String");
        });
    }
    output
}

/// [`digests`] in Chrome, as a string in JSON.
///
/// # Panics
/// The recording is not whole.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
#[must_use]
pub fn run() -> String {
    serde_json::to_string(&digests()).expect("string encodes to JSON")
}

/// [`costs`] in Chrome, of the person whose bytes are written in hexadecimal.
///
/// # Panics
/// `person` is not one that the recorder wrote.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
#[must_use]
pub fn timed(person: &str) -> String {
    let digits = person.as_bytes().chunks_exact(2);
    let byte = |pair: &[u8]| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok();
    let person: Option<Vec<u8>> = digits.map(byte).collect();
    costs(&person.expect("bytes in hexadecimal"))
}
