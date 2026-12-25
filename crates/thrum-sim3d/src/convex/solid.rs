//! A shape as corners and faces, where a query has put it.

use std::sync::OnceLock;

use thrum_core::profile::Number;

use super::{Edge, MAX_HULL_CORNERS, Net};
use crate::{Shape, Vector3};

/// The core of a shape about an origin: its corners, and how they make faces.
pub(crate) struct Solid {
    corners: [Vector3; MAX_HULL_CORNERS],
    count: usize,
    /// None for a point or a line, which has no face.
    net: Option<&'static Net>,
}

/// An edge of a solid, with the directions that say which axes it is the farthest along.
#[derive(Clone, Copy, Default)]
pub(crate) struct Rim {
    pub(crate) index: usize,
    pub(crate) start: Vector3,
    pub(crate) along: Vector3,
    past: [Vector3; 2],
}

impl Rim {
    /// Whether no part of the solid is farther along `axis`, a direction square to the edge.
    pub(crate) fn leads(&self, axis: Vector3) -> bool {
        axis.dot(self.past[0]) >= Number::ZERO && axis.dot(self.past[1]) >= Number::ZERO
    }
}

fn cube() -> &'static Net {
    static NET: OnceLock<Net> = OnceLock::new();
    NET.get_or_init(|| {
        // Bit `i` of a corner says on which side it is of axis `i`.
        let faces = [
            [1, 3, 7, 5],
            [0, 4, 6, 2],
            [2, 6, 7, 3],
            [0, 1, 5, 4],
            [4, 5, 7, 6],
            [0, 2, 3, 1],
        ];
        Net::new(&faces.map(Vec::from)).expect("a cube is closed")
    })
}

fn plate() -> &'static Net {
    static NET: OnceLock<Net> = OnceLock::new();
    NET.get_or_init(|| Net::new(&[vec![0, 1, 2], vec![2, 1, 0]]).expect("a triangle has two sides"))
}

impl Solid {
    pub(crate) fn new(shape: Shape, origin: Vector3) -> Self {
        let mut corners = [Vector3::ZERO; MAX_HULL_CORNERS];
        let (count, net) = match shape {
            Shape::Sphere { center, .. } => {
                corners[0] = center - origin;
                (1, None)
            }
            Shape::Capsule { ends, .. } => {
                corners[..2].copy_from_slice(&ends.map(|end| end - origin));
                (2, None)
            }
            Shape::Cuboid { center, half_edges } => {
                let center = center - origin;
                for (corner, at) in corners[..8].iter_mut().enumerate() {
                    *at = half_edges
                        .iter()
                        .enumerate()
                        .fold(center, |at, (axis, &edge)| {
                            if corner >> axis & 1 == 0 {
                                at - edge
                            } else {
                                at + edge
                            }
                        });
                }
                (8, Some(cube()))
            }
            Shape::Hull { hull, center, axes } => {
                let center = center - origin;
                for (at, &corner) in corners.iter_mut().zip(hull.corners()) {
                    *at = center + axes[0] * corner.x + axes[1] * corner.y + axes[2] * corner.z;
                }
                (hull.corners().len(), Some(&hull.net))
            }
            Shape::Triangle { corners: own } => {
                corners[..3].copy_from_slice(&own.map(|corner| corner - origin));
                (3, Some(plate()))
            }
        };
        Self {
            corners,
            count,
            net,
        }
    }

    pub(crate) fn corners(&self) -> &[Vector3] {
        &self.corners[..self.count]
    }

    pub(crate) fn faces(&self) -> impl Iterator<Item = &'static [u8]> + use<> {
        self.net.into_iter().flat_map(Net::faces)
    }

    pub(crate) fn corner(&self, corner: u8) -> Vector3 {
        self.corners[usize::from(corner)]
    }

    /// Out of a face. None for one that has no area.
    pub(crate) fn normal(&self, face: &[u8]) -> Option<Vector3> {
        // The widest turn of a polygon's corners is the least harmed by rounding.
        let from = self.corner(face[0]);
        let whole = face.windows(2).skip(1).fold(Vector3::ZERO, |whole, pair| {
            whole + (self.corner(pair[0]) - from).cross(self.corner(pair[1]) - from)
        });
        whole.unit()
    }

    /// The edges, or the line itself for a shape that is one, which leads along any axis.
    pub(crate) fn rims(&self) -> impl Iterator<Item = Rim> + '_ {
        let line = (self.net.is_none() && self.count == 2).then(|| Rim {
            index: 0,
            start: self.corners[0],
            along: self.corners[1] - self.corners[0],
            past: [Vector3::ZERO; 2],
        });
        let net = self.net.into_iter();
        let edges = net.flat_map(|net| net.edges.iter().map(move |edge| (net, edge)));
        let rims = edges
            .enumerate()
            .map(|(index, (net, &Edge { ends, faces }))| {
                let start = self.corner(ends[0]);
                let along = self.corner(ends[1]) - start;
                let normal =
                    |face: u8| self.normal(net.face(usize::from(face))).unwrap_or_default();
                Rim {
                    index,
                    start,
                    along,
                    past: [along.cross(normal(faces[0])), normal(faces[1]).cross(along)],
                }
            });
        line.into_iter().chain(rims)
    }

    /// The corner farthest along a direction.
    pub(crate) fn farthest(&self, along: Vector3) -> usize {
        let mut best = 0;
        let mut most = self.corners[0].dot(along);
        for (index, corner) in self.corners().iter().enumerate().skip(1) {
            let reach = corner.dot(along);
            if reach > most {
                most = reach;
                best = index;
            }
        }
        best
    }

    /// How far it reaches along a direction.
    pub(crate) fn reach(&self, along: Vector3) -> Number {
        self.corners[self.farthest(along)].dot(along)
    }

    /// The face that looks the most against a direction, with its normal.
    pub(crate) fn facing(&self, against: Vector3) -> Option<(usize, &'static [u8], Vector3)> {
        let mut best: Option<(Number, (usize, &[u8], Vector3))> = None;
        for (index, face) in self.faces().enumerate() {
            let Some(normal) = self.normal(face) else {
                continue;
            };
            let along = normal.dot(against);
            if best.is_none_or(|(least, _)| along < least) {
                best = Some((along, (index, face, normal)));
            }
        }
        best.map(|(_, face)| face)
    }
}
