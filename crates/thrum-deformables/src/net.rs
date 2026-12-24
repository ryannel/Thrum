use thrum_core::profile::{Number, StateEncode};
use thrum_sim3d::Vector3;

use crate::{
    NetError,
    cloth::{length, unit},
};

/// How far apart two points of a net lie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Length {
    /// The points at its ends.
    pub points: [u32; 2],
    /// How far apart they are in the file.
    pub rest: Number,
    /// It goes across two faces, and gives as the fabric bends. The others are threads, which are
    /// pulled back to their length once in a sub-step: a hard turn still stretches a few of them.
    pub bends: bool,
}

/// A thing that follows four points of a net, each by a share of one.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Share {
    /// The points.
    pub points: [u32; 4],
    /// How much it follows each.
    pub weights: [Number; 4],
}

/// What a net is made of, as the cook wrote it: lengths in the units of the model's file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NetParts {
    /// Where each point is in the file.
    pub rest: Vec<Vector3>,
    /// Threads first and then bends, in the order they are solved.
    pub lengths: Vec<Length>,
    /// The way along the cloth from a point to the nearest held one: nothing hangs further away.
    pub leashes: Vec<Length>,
    /// Triangles, facing as the drawn cloth does.
    pub faces: Vec<[u32; 3]>,
    /// The points that go where their wearer takes them.
    pub held: Vec<u32>,
    /// For each limb, and in it for each point, how far inside the limb's reach the file has it:
    /// it may always be that close.
    pub room: Vec<Number>,
}

/// What a cloth is made of. It never changes while the cloth moves, and any number share it.
#[derive(Debug, Clone)]
pub struct Net {
    pub(crate) rest: Vec<Vector3>,
    /// Metres in one unit of the file.
    pub(crate) unit: Number,
    /// In metres.
    pub(crate) lengths: Vec<Length>,
    pub(crate) leashes: Vec<Length>,
    pub(crate) faces: Vec<[u32; 3]>,
    pub(crate) held: Vec<u32>,
    pub(crate) free: Vec<bool>,
    pub(crate) limbs: usize,
    pub(crate) room: Vec<Number>,
    /// In square metres.
    pub(crate) area: Number,
    /// For each point the way it faces in the file, and what turns the sums of
    /// [`crate::Cloth::frames`] into a frame.
    pub(crate) fits: Vec<(Vector3, [Vector3; 3])>,
    /// How much the way a point faces counts beside the threads that leave it.
    pub(crate) upright: Number,
}

fn symmetric_inverse([a, b, c]: [Vector3; 3]) -> Option<[Vector3; 3]> {
    let (x, y, z) = (b.cross(c), c.cross(a), a.cross(b));
    let size = a.dot(x);
    (size > Number::ZERO).then(|| [x / size, y / size, z / size])
}

/// Add the product of `left` and the row `right` to a matrix kept by columns.
pub(crate) fn add_outer(to: &mut [Vector3; 3], left: Vector3, right: Vector3) {
    to[0] = to[0] + left * right.x;
    to[1] = to[1] + left * right.y;
    to[2] = to[2] + left * right.z;
}

impl Net {
    /// The most points one net has.
    pub const MOST_POINTS: usize = 1_024;
    /// The most limbs one net keeps out of.
    pub const MOST_LIMBS: usize = 64;

    /// A net whose file has `unit` metres to a unit.
    ///
    /// # Errors
    /// The parts name a point that is not there, or are too many or no numbers.
    pub fn new(parts: NetParts, unit_metres: Number) -> Result<Self, NetError> {
        let count = parts.rest.len();
        if count == 0 || count > Self::MOST_POINTS {
            return Err(NetError::Points(count));
        }
        let limbs = parts.room.len() / count;
        if limbs * count != parts.room.len() {
            return Err(NetError::Room {
                wanted: (limbs + 1) * count,
                given: parts.room.len(),
            });
        }
        if limbs > Self::MOST_LIMBS {
            return Err(NetError::Limbs(limbs));
        }
        let ends = parts.lengths.iter().chain(&parts.leashes);
        let named = ends
            .clone()
            .flat_map(|length| length.points)
            .chain(parts.faces.iter().copied().flatten())
            .chain(parts.held.iter().copied());
        if let Some(point) = named.into_iter().find(|&point| point as usize >= count) {
            return Err(NetError::UnknownPoint(point));
        }
        let finite = parts
            .rest
            .iter()
            .flat_map(|at| [at.x, at.y, at.z])
            .chain(parts.room.iter().copied())
            .chain([unit_metres])
            .all(|number| number.is_finite());
        let long = ends
            .map(|length| length.rest)
            .chain([unit_metres])
            .all(|rest| rest.is_finite() && rest > Number::ZERO);
        if !finite || !long {
            return Err(NetError::Number);
        }

        let mut free = vec![true; count];
        for &point in &parts.held {
            free[point as usize] = false;
        }
        let metres = |lengths: Vec<Length>| -> Vec<Length> {
            let scaled = |length: Length| Length {
                rest: length.rest * unit_metres,
                ..length
            };
            lengths.into_iter().map(scaled).collect()
        };
        let rest = parts.rest;
        let corners = |face: &[u32; 3]| face.map(|point| rest[point as usize]);
        let half = Number::ONE / Number::from_i32(2);
        let mut area = Number::ZERO;
        let mut normals = vec![Vector3::ZERO; count];
        let mut sums = vec![[Vector3::ZERO; 3]; count];
        let mut squares = Number::ZERO;
        for face in &parts.faces {
            let [a, b, c] = corners(face);
            let normal = (b - a).cross(c - a);
            area = area + length(normal) * half;
            for (corner, &point) in face.iter().enumerate() {
                let point = point as usize;
                normals[point] = normals[point] + normal;
                let other = face[(corner + 1) % 3] as usize;
                let way = rest[other] - rest[point];
                squares = squares + way.dot(way);
                add_outer(&mut sums[point], way, way);
                add_outer(&mut sums[other], way, way);
            }
        }
        // As much as three threads of the usual length.
        let edges = i32::try_from(parts.faces.len()).unwrap_or(i32::MAX);
        let upright = squares / Number::from_i32(edges.max(1));
        let upright = upright.max(Number::literal(1e-6));
        let fits = normals
            .into_iter()
            .zip(sums)
            .map(|(normal, mut sum)| {
                let normal = unit(normal);
                add_outer(&mut sum, normal * upright, normal);
                // A point on a straight strip has one way with nothing to go by, and keeps its size.
                let least = upright * Number::literal(1e-3);
                for (column, axis) in sum.iter_mut().zip(Vector3::AXES) {
                    *column = *column + axis * least;
                }
                let flat = Vector3::AXES.map(|axis| axis / upright);
                (normal, symmetric_inverse(sum).unwrap_or(flat))
            })
            .collect();
        Ok(Self {
            fits,
            upright,
            area: area * unit_metres * unit_metres,
            lengths: metres(parts.lengths),
            leashes: metres(parts.leashes),
            faces: parts.faces,
            held: parts.held,
            free,
            limbs,
            room: parts
                .room
                .into_iter()
                .map(|room| room * unit_metres)
                .collect(),
            unit: unit_metres,
            rest,
        })
    }

    /// How many points it has.
    pub fn points(&self) -> usize {
        self.rest.len()
    }

    /// The points that go where their wearer takes them.
    pub fn held(&self) -> &[u32] {
        &self.held
    }

    /// Where the file has each point.
    pub fn rest(&self) -> &[Vector3] {
        &self.rest
    }

    /// How many limbs it keeps out of.
    pub fn limbs(&self) -> usize {
        self.limbs
    }

    /// How much closer to limb `limb` than the reach point `point` may always be, in metres.
    pub(crate) fn room(&self, limb: usize, point: usize) -> Number {
        self.room[limb * self.rest.len() + point]
    }
}
