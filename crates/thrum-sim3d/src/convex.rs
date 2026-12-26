//! Solids with flat faces and no hollow, which a body shaped by a model is made of.
//!
//! A hull lives for as long as the program does, and a shape names it by reference, so a body made
//! of one is as cheap to copy as a box. Bytes name it by a number worked out from its corners and
//! faces, and whoever reads them brings the [`Hulls`] that it knows.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

use thrum_core::profile::{
    Number, StateDecode as _, StateDecodeError, StateEncode as _, StateReader,
};

use crate::{Vector3, n};

mod near;
mod solid;

pub(crate) use near::{core, pair, ray};
pub(crate) use solid::{Rim, Solid};

/// The most corners of a hull.
pub const MAX_HULL_CORNERS: usize = 32;
/// The most edges a solid of that many corners has.
pub(crate) const MAX_EDGES: usize = 3 * MAX_HULL_CORNERS - 6;

/// An edge between two faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Edge {
    pub(crate) ends: [u8; 2],
    /// The face that has the edge in its own order, and the one that has it the other way round.
    pub(crate) faces: [u8; 2],
}

/// How the corners of a solid make its faces.
#[derive(Debug)]
pub(crate) struct Net {
    /// The corners of all faces, one after the other, each anticlockwise as seen from outside.
    around: Cow<'static, [u8]>,
    /// Where each face ends in that list.
    ends: Cow<'static, [u16]>,
    pub(crate) edges: Cow<'static, [Edge]>,
}

impl Net {
    fn new(faces: &[Vec<u8>]) -> Result<Self, HullError> {
        let mut ends = Vec::new();
        let mut end = 0;
        for face in faces {
            end += u16::try_from(face.len()).map_err(|_| HullError::Face)?;
            ends.push(end);
        }
        Ok(Self {
            around: faces.concat().into(),
            ends: ends.into(),
            edges: edges(faces)?.into(),
        })
    }

    pub(crate) fn faces(&self) -> impl Iterator<Item = &[u8]> {
        (0..self.ends.len()).map(|face| self.face(face))
    }

    pub(crate) fn face(&self, face: usize) -> &[u8] {
        let from = face.checked_sub(1).map_or(0, |last| self.ends[last]);
        &self.around[usize::from(from)..usize::from(self.ends[face])]
    }
}

/// A solid with flat faces and no hollow, about the middle of its mass.
#[derive(Debug)]
pub struct ConvexHull {
    id: u64,
    middle: Vector3,
    corners: Vec<Vector3>,
    /// The box round its corners.
    pub(crate) low: Vector3,
    pub(crate) high: Vector3,
    pub(crate) net: Net,
    volume: Number,
    /// The second moments of its volume about its middle: `xx yy zz xy xz yz`.
    moments: [Number; 6],
}

impl PartialEq for ConvexHull {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

/// Why corners and faces are no hull.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HullError {
    /// It has fewer than four corners or more than [`MAX_HULL_CORNERS`].
    Corners,
    /// A corner is not a number or outside the query domain.
    Place,
    /// A face has fewer than three corners, or names one that is not there.
    Face,
    /// The faces do not close round a volume.
    Open,
}

impl fmt::Display for HullError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Corners => "a hull has from 4 to 32 corners",
            Self::Place => "a corner of a hull is outside the query domain",
            Self::Face => "a face of a hull names a corner that is not there",
            Self::Open => "the faces of a hull do not close round a volume",
        })
    }
}

impl std::error::Error for HullError {}

/// The hulls that a program knows, each kept for good. A [`StateReader`] that is
/// [given](StateReader::give) them reads the shapes that name one.
#[derive(Clone, Debug, Default)]
pub struct Hulls(BTreeMap<u64, &'static ConvexHull>);

impl Hulls {
    /// The hull of these corners and faces, the one that is known if there is one. Each face names
    /// its corners anticlockwise as seen from outside.
    ///
    /// # Errors
    /// Refuses too few or too many corners, a face that names none, and faces that do not close.
    pub fn keep(
        &mut self,
        corners: &[Vector3],
        faces: &[Vec<u8>],
    ) -> Result<&'static ConvexHull, HullError> {
        let id = print(corners, faces);
        if let Some(hull) = self.find(id) {
            return Ok(hull);
        }
        let hull = Box::leak(Box::new(ConvexHull::new(id, corners, faces)?));
        self.0.insert(id, hull);
        Ok(hull)
    }

    /// The hull with this number.
    #[must_use]
    pub fn find(&self, id: u64) -> Option<&'static ConvexHull> {
        self.0.get(&id).copied()
    }

    /// The one whose number comes next in the bytes.
    pub(crate) fn read(
        reader: &mut StateReader<'_>,
    ) -> Result<&'static ConvexHull, StateDecodeError> {
        let id = u64::decode(reader)?;
        let known: Option<&Self> = reader.given();
        known
            .and_then(|hulls| hulls.find(id))
            .ok_or(StateDecodeError::Invalid)
    }
}

impl ConvexHull {
    fn new(id: u64, corners: &[Vector3], faces: &[Vec<u8>]) -> Result<Self, HullError> {
        if !(4..=MAX_HULL_CORNERS).contains(&corners.len()) {
            return Err(HullError::Corners);
        }
        if corners
            .iter()
            .any(|&at| crate::shape::validate_point(at).is_err())
        {
            return Err(HullError::Place);
        }
        let there = |face: &Vec<u8>| {
            face.len() >= 3
                && face
                    .iter()
                    .all(|&corner| usize::from(corner) < corners.len())
        };
        if faces.len() < 4 || faces.len() > MAX_EDGES || !faces.iter().all(there) {
            return Err(HullError::Face);
        }
        let mut hull = Self {
            id,
            middle: Vector3::ZERO,
            corners: corners.to_vec(),
            low: Vector3::ZERO,
            high: Vector3::ZERO,
            net: Net::new(faces)?,
            volume: Number::ZERO,
            moments: [Number::ZERO; 6],
        };
        hull.weigh()?;
        Ok(hull)
    }

    /// Work out its volume, its middle and its moments, and put its corners about the middle.
    fn weigh(&mut self) -> Result<(), HullError> {
        // A corner to start from keeps the numbers of a small hull far from the origin exact.
        let from = self.corners[0];
        let (mut volume, mut middle) = (Number::ZERO, Vector3::ZERO);
        for [a, b, c] in self.triangles() {
            let [a, b, c] = [a - from, b - from, c - from];
            let six = a.dot(b.cross(c));
            volume = volume + six;
            middle = middle + (a + b + c) * six;
        }
        if !volume.is_finite() || volume <= Number::ZERO {
            return Err(HullError::Open);
        }
        let middle = from + middle / (volume * n(4));
        for corner in &mut self.corners {
            *corner = *corner - middle;
            self.low = self.low.least(*corner);
            self.high = self.high.most(*corner);
        }
        let mut moments = [Number::ZERO; 6];
        for [a, b, c] in self.triangles() {
            let six = a.dot(b.cross(c));
            let all = a + b + c;
            // Of a tetrahedron with one corner at the middle.
            let of = |axis: fn(Vector3) -> Number, other: fn(Vector3) -> Number| {
                axis(a) * other(a)
                    + axis(b) * other(b)
                    + axis(c) * other(c)
                    + axis(all) * other(all)
            };
            let (x, y, z) = (|v: Vector3| v.x, |v: Vector3| v.y, |v: Vector3| v.z);
            let own = [of(x, x), of(y, y), of(z, z), of(x, y), of(x, z), of(y, z)];
            for (moment, own) in moments.iter_mut().zip(own) {
                *moment = *moment + own * six;
            }
        }
        self.volume = volume / n(6);
        self.moments = moments.map(|moment| moment / n(120));
        self.middle = middle;
        Ok(())
    }

    /// A number for exactly this hull, the same on every device.
    #[must_use]
    pub fn id(&self) -> u64 {
        self.id
    }

    /// The middle of its mass, as its corners were given.
    #[must_use]
    pub fn middle(&self) -> Vector3 {
        self.middle
    }

    /// Its corners about its middle.
    #[must_use]
    pub fn corners(&self) -> &[Vector3] {
        &self.corners
    }

    /// The corners of each face, anticlockwise as seen from outside.
    pub fn faces(&self) -> impl Iterator<Item = &[u8]> {
        self.net.faces()
    }

    fn triangles(&self) -> impl Iterator<Item = [Vector3; 3]> + '_ {
        self.faces().flat_map(|face| {
            let at = |corner: u8| self.corners[usize::from(corner)];
            face.windows(2)
                .skip(1)
                .map(move |pair| [at(face[0]), at(pair[0]), at(pair[1])])
        })
    }

    /// Its volume at a size along each axis.
    pub fn volume(&self, size: Vector3) -> Number {
        self.volume * (size.x * size.y * size.z).abs()
    }

    /// The second moments of its volume about its middle at a size along each axis, for a density of
    /// one: `xx yy zz xy xz yz`.
    pub fn moments(&self, size: Vector3) -> [Number; 6] {
        let whole = (size.x * size.y * size.z).abs();
        let [xx, yy, zz, xy, xz, yz] = self.moments;
        [
            xx * size.x * size.x,
            yy * size.y * size.y,
            zz * size.z * size.z,
            xy * size.x * size.y,
            xz * size.x * size.z,
            yz * size.y * size.z,
        ]
        .map(|moment| moment * whole)
    }

    /// How far its farthest corner is from its middle at a size along each axis.
    pub fn reach(&self, size: Vector3) -> Number {
        self.corners.iter().fold(Number::ZERO, |reach, corner| {
            let at = Vector3::new(corner.x * size.x, corner.y * size.y, corner.z * size.z);
            reach.max(at.length())
        })
    }
}

fn print(corners: &[Vector3], faces: &[Vec<u8>]) -> u64 {
    let mut print = 0xcbf2_9ce4_8422_2325_u64;
    let mut add = |bytes: &[u8]| {
        for &byte in bytes {
            print = (print ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    for corner in corners {
        for axis in [corner.x, corner.y, corner.z] {
            add(&axis.to_bits().to_le_bytes());
        }
    }
    for face in faces {
        add(&[0xff]);
        add(face);
    }
    print
}

/// Every edge with the two faces that share it.
fn edges(faces: &[Vec<u8>]) -> Result<Vec<Edge>, HullError> {
    let mut half = BTreeMap::new();
    for (index, face) in (0_u8..).zip(faces) {
        for at in 0..face.len() {
            let ends = [face[at], face[(at + 1) % face.len()]];
            if ends[0] == ends[1] || half.insert(ends, index).is_some() {
                return Err(HullError::Open);
            }
        }
    }
    let mut edges = Vec::new();
    for (index, face) in (0_u8..).zip(faces) {
        for at in 0..face.len() {
            let [a, b] = [face[at], face[(at + 1) % face.len()]];
            let other = *half.get(&[b, a]).ok_or(HullError::Open)?;
            if a < b {
                edges.push(Edge {
                    ends: [a, b],
                    faces: [index, other],
                });
            }
        }
    }
    if edges.len() > MAX_EDGES {
        return Err(HullError::Open);
    }
    Ok(edges)
}
