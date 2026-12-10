use std::cmp::Ordering;

use thrum_core::profile::Number;
use thrum_sim3d::{DOMAIN_BOUND, FixedLevel, FixedPrimitive, Vector3};

use crate::{NavAgent, n};

/// A box that only navigation sees. It removes the ground inside it from the mesh.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavBox {
    /// Lowest corner.
    pub min: Vector3,
    /// Highest corner.
    pub max: Vector3,
}

/// What a nav build reads: a fixed level's collision and the pieces only
/// navigation sees.
#[derive(Clone, Copy)]
pub struct NavLevel<'a> {
    /// Fixed collision, read through its visitor.
    pub fixed: &'a FixedLevel,
    /// Boxes only navigation sees.
    pub nav_boxes: &'a [NavBox],
}

impl<'a> NavLevel<'a> {
    /// A level with no pieces only navigation sees.
    pub fn new(fixed: &'a FixedLevel) -> Self {
        Self {
            fixed,
            nav_boxes: &[],
        }
    }
}

/// One primitive of a tile input.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Primitive {
    Triangle([Vector3; 3]),
    Cell([Vector3; 4]),
    Solid {
        center: Vector3,
        half_edges: [Vector3; 3],
    },
    Removed(NavBox),
}

impl Primitive {
    fn kind(&self) -> u8 {
        match self {
            Self::Triangle(_) => 0,
            Self::Cell(_) => 1,
            Self::Solid { .. } => 2,
            Self::Removed(_) => 3,
        }
    }

    fn numbers(&self) -> Vec<Number> {
        let flat = |points: &[Vector3]| {
            points
                .iter()
                .flat_map(|p| [p.x, p.y, p.z])
                .collect::<Vec<_>>()
        };
        match self {
            Self::Triangle(corners) => flat(corners),
            Self::Cell(corners) => flat(corners),
            Self::Solid { center, half_edges } => {
                flat(&[*center, half_edges[0], half_edges[1], half_edges[2]])
            }
            Self::Removed(nav_box) => flat(&[nav_box.min, nav_box.max]),
        }
    }
}

/// Order key of a number in which both zeros are one value.
fn key(value: Number) -> u32 {
    let bits = if value == Number::ZERO {
        0
    } else {
        value.to_bits()
    };
    if bits & 0x8000_0000 == 0 {
        bits | 0x8000_0000
    } else {
        !bits
    }
}

fn compare(a: &Primitive, b: &Primitive) -> Ordering {
    a.kind().cmp(&b.kind()).then_with(|| {
        let (a, b) = (a.numbers(), b.numbers());
        a.iter().map(|v| key(*v)).cmp(b.iter().map(|v| key(*v)))
    })
}

/// Collect a tile's input: every primitive whose own bounds reach the tile's
/// padded bounds, in an order of the primitives' own values.
pub(crate) fn tile_input(
    level: NavLevel<'_>,
    agent: &NavAgent,
    tile: [i32; 2],
    out: &mut Vec<Primitive>,
) {
    out.clear();
    let ([min_x, min_z], [max_x, max_z]) = agent.padded_bounds(tile);
    let bound = n(DOMAIN_BOUND);
    let min = Vector3::new(min_x, -bound, min_z);
    let max = Vector3::new(max_x, bound, max_z);
    level
        .fixed
        .visit_primitives(min, max, agent.layers, |_, primitive| {
            out.push(match primitive {
                FixedPrimitive::Triangle(corners) => Primitive::Triangle(corners),
                FixedPrimitive::TerrainCell(corners) => Primitive::Cell(corners),
                FixedPrimitive::Box { center, half_edges } => {
                    Primitive::Solid { center, half_edges }
                }
            });
        });
    for nav_box in level.nav_boxes {
        if nav_box.min.x <= max_x
            && nav_box.max.x >= min_x
            && nav_box.min.z <= max_z
            && nav_box.max.z >= min_z
        {
            out.push(Primitive::Removed(*nav_box));
        }
    }
    out.sort_by(compare);
}
