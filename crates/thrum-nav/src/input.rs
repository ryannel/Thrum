use std::cmp::Ordering;

use thrum_core::profile::{Digest, Number};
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

impl Primitive {
    /// Lowest and highest x and z the primitive's own bounds reach.
    fn ground_bounds(&self) -> ([Number; 2], [Number; 2]) {
        let mut bounds: Option<([Number; 2], [Number; 2])> = None;
        let mut take = |p: Vector3| {
            bounds = Some(bounds.map_or(([p.x, p.z], [p.x, p.z]), |(low, high)| {
                (
                    [low[0].min(p.x), low[1].min(p.z)],
                    [high[0].max(p.x), high[1].max(p.z)],
                )
            }));
        };
        match self {
            Self::Triangle(corners) => corners.iter().copied().for_each(&mut take),
            Self::Cell(corners) => corners.iter().copied().for_each(&mut take),
            Self::Solid { center, half_edges } => {
                let reach = |axis: fn(&Vector3) -> Number| {
                    half_edges
                        .iter()
                        .fold(Number::ZERO, |sum, edge| sum + axis(edge).abs())
                };
                let (rx, rz) = (reach(|v| v.x), reach(|v| v.z));
                take(Vector3::new(center.x - rx, center.y, center.z - rz));
                take(Vector3::new(center.x + rx, center.y, center.z + rz));
            }
            Self::Removed(nav_box) => {
                take(nav_box.min);
                take(nav_box.max);
            }
        }
        bounds.unwrap_or(([Number::ZERO; 2], [Number::ZERO; 2]))
    }

    fn digest_into(&self, digest: &mut Digest<'_>) {
        digest.bytes(&[self.kind()]);
        for value in self.numbers() {
            digest.bytes(&key(value).to_le_bytes());
        }
    }
}

/// A tile's content identity: a digest of its place, the nav agent, every
/// primitive of its tile input in the tile input's order and the builder's
/// version. Equal identities mean equal bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TileId(pub [u64; 2]);

/// The admitted cost and identity of one tile, worked out from the level
/// without building it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TilePrice {
    /// Columns in the padded bounds plus, for each primitive of the tile
    /// input, the columns its bounds cover inside them.
    pub cost: u64,
    /// The tile's identity.
    pub identity: TileId,
    /// Primitives in the tile input.
    pub primitives: usize,
}

/// Price a tile from its tile input.
pub(crate) fn price(
    level: NavLevel<'_>,
    agent: &NavAgent,
    coord: [i32; 2],
    scratch: &mut Vec<Primitive>,
) -> TilePrice {
    tile_input(level, agent, coord, scratch);
    let grid = crate::agent::Grid::new(agent);
    let width = i64::from(grid.width);
    let origin = coord.map(|t| t * crate::TILE_CELLS - grid.border);
    let column = |value: Number, axis: usize| -> i64 {
        let cell = (value / grid.cs).floor().to_i32();
        i64::from(cell.saturating_sub(origin[axis])).clamp(0, width - 1)
    };
    let mut cost = u64::try_from(width * width).unwrap_or(0);
    let mut first = Digest::default();
    let mut second = Digest::default();
    second.bytes(b"thrum-nav tile identity");
    for digest in [&mut first, &mut second] {
        digest.bytes(&crate::BUILDER_VERSION.to_le_bytes());
        for word in coord {
            digest.bytes(&word.to_le_bytes());
        }
        for value in [
            agent.radius,
            agent.height,
            agent.step_height,
            agent.slope_limit,
        ] {
            digest.bytes(&key(value).to_le_bytes());
        }
        digest.bytes(&agent.layers.to_le_bytes());
        digest.bytes(&agent.cell_divisions.to_le_bytes());
        digest.bytes(&(scratch.len() as u64).to_le_bytes());
    }
    for primitive in scratch.iter() {
        let (low, high) = primitive.ground_bounds();
        let span = |axis: usize| column(high[axis], axis) - column(low[axis], axis) + 1;
        cost += u64::try_from(span(0) * span(1)).unwrap_or(0);
        primitive.digest_into(&mut first);
        primitive.digest_into(&mut second);
    }
    TilePrice {
        cost,
        identity: TileId([first.finish(), second.finish()]),
        primitives: scratch.len(),
    }
}
