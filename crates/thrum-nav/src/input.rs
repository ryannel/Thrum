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

/// A box that only navigation sees, which gives the ground inside it a nav area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AreaBox {
    /// Lowest corner.
    pub min: Vector3,
    /// Highest corner.
    pub max: Vector3,
    /// The nav area of the walkable ground whose surface lies inside, from 1
    /// through [`crate::MAX_AREA`].
    pub area: u8,
}

/// A doorway whose state is nav state: a box along the level's axes across a
/// passage. The ground inside it becomes polygons of the gate's own, and
/// collision wholly inside it is its leaf, which no tile reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavGate {
    /// The gate's identity, which its polygons carry.
    pub id: u16,
    /// Centre of the box.
    pub center: Vector3,
    /// Edge lengths of the box along x, y and z.
    pub size: Vector3,
    /// What sort of gate it is, the game's number, which the engine carries
    /// and never reads.
    pub kind: u32,
    /// The lock number a filter must hold to pass it shut, zero for none,
    /// when the gate is declared. A rule may change it while the game runs.
    pub lock: u32,
    /// Whether it is open when declared.
    pub open: bool,
}

impl NavGate {
    /// Lowest corner of the box.
    pub fn min(&self) -> Vector3 {
        self.center - self.size * Number::literal(0.5)
    }

    /// Highest corner of the box.
    pub fn max(&self) -> Vector3 {
        self.center + self.size * Number::literal(0.5)
    }

    /// Whether bounds lie wholly inside the box, faces on its faces included,
    /// with no tolerance.
    pub fn holds(&self, min: Vector3, max: Vector3) -> bool {
        let (low, high) = (self.min(), self.max());
        min.x >= low.x
            && min.y >= low.y
            && min.z >= low.z
            && max.x <= high.x
            && max.y <= high.y
            && max.z <= high.z
    }
}

/// A nav link declared with a level or added by a rule: a way between two
/// places that the mesh does not join and that a character crosses by a move
/// of its game's own (a jump, a drop or a ladder).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavLink {
    /// The link's identity.
    pub id: u32,
    /// Near end (the start of a one-way link).
    pub start: Vector3,
    /// Far end.
    pub end: Vector3,
    /// What sort of link it is, the game's number, which the engine carries
    /// and never reads.
    pub kind: u32,
    /// Whether the link may be taken in both directions.
    pub bidirectional: bool,
    /// Cost in the units of a path's length, or none for the straight
    /// distance between the attached ends.
    pub cost: Option<Number>,
    /// Whether the link is open when declared.
    pub open: bool,
}

impl NavLink {
    /// A two-way nav link open by default, costing the straight distance
    /// between its ends.
    pub fn two_way(id: u32, start: Vector3, end: Vector3, kind: u32) -> Self {
        Self {
            id,
            start,
            end,
            kind,
            bidirectional: true,
            cost: None,
            open: true,
        }
    }

    /// A one-way nav link from `start` to `end`, open by default, costing the
    /// straight distance between its ends.
    pub fn one_way(id: u32, start: Vector3, end: Vector3, kind: u32) -> Self {
        Self {
            id,
            start,
            end,
            kind,
            bidirectional: false,
            cost: None,
            open: true,
        }
    }

    /// The same link with a given cost in path length units.
    #[must_use]
    pub fn with_cost(self, cost: Number) -> Self {
        Self {
            cost: Some(cost),
            ..self
        }
    }

    /// The same link starting open or closed.
    #[must_use]
    pub fn with_open(self, open: bool) -> Self {
        Self { open, ..self }
    }
}

/// A box at any angle that is ground and wall although the level does not hold it,
/// such as a crate at rest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavSolid {
    /// Its middle.
    pub center: Vector3,
    /// From the middle to the middle of three of its faces.
    pub half_edges: [Vector3; 3],
}

impl NavSolid {
    /// Lowest and highest corners of its bounds.
    pub fn bounds(&self) -> [Vector3; 2] {
        let reach = |axis: fn(&Vector3) -> Number| {
            self.half_edges
                .iter()
                .fold(Number::ZERO, |sum, edge| sum + axis(edge).abs())
        };
        let half = Vector3::new(reach(|v| v.x), reach(|v| v.y), reach(|v| v.z));
        [self.center - half, self.center + half]
    }
}

/// What a nav build reads: a fixed level's collision and the pieces only
/// navigation sees.
#[derive(Clone, Copy)]
pub struct NavLevel<'a> {
    /// Fixed collision, read through its visitor.
    pub fixed: &'a FixedLevel,
    /// Boxes only navigation sees, which remove ground.
    pub nav_boxes: &'a [NavBox],
    /// Boxes only navigation sees, which give ground a nav area.
    pub area_boxes: &'a [AreaBox],
    /// Nav gates, in any order.
    pub gates: &'a [NavGate],
    /// Nav links declared for this nav agent, in any order.
    pub links: &'a [NavLink],
    /// Solids that stand on the level without being part of it, in any order.
    pub solids: &'a [NavSolid],
    /// The collision layers read in place of the nav agent's, for a level that numbers its layers
    /// anew when it changes. A tile's identity then tells of what is there and not of the numbers.
    pub layers: Option<u64>,
}

impl<'a> NavLevel<'a> {
    /// A level with no pieces only navigation sees.
    pub fn new(fixed: &'a FixedLevel) -> Self {
        Self {
            fixed,
            nav_boxes: &[],
            area_boxes: &[],
            gates: &[],
            links: &[],
            solids: &[],
            layers: None,
        }
    }

    /// The same level with these boxes that remove ground.
    #[must_use]
    pub fn with_nav_boxes(self, nav_boxes: &'a [NavBox]) -> Self {
        Self { nav_boxes, ..self }
    }

    /// The same level with these area boxes.
    #[must_use]
    pub fn with_area_boxes(self, area_boxes: &'a [AreaBox]) -> Self {
        Self { area_boxes, ..self }
    }

    /// The same level with these nav gates.
    #[must_use]
    pub fn with_gates(self, gates: &'a [NavGate]) -> Self {
        Self { gates, ..self }
    }

    /// The same level with these nav links.
    #[must_use]
    pub fn with_links(self, links: &'a [NavLink]) -> Self {
        Self { links, ..self }
    }

    /// The same level with these solids standing on it.
    #[must_use]
    pub fn with_solids(self, solids: &'a [NavSolid]) -> Self {
        Self { solids, ..self }
    }

    /// The same level read on these collision layers, whatever the nav agent's are.
    #[must_use]
    pub fn on(self, layers: u64) -> Self {
        Self {
            layers: Some(layers),
            ..self
        }
    }

    /// The collision layers a nav agent's tiles read.
    pub(crate) fn read_layers(&self, agent: &NavAgent) -> u64 {
        self.layers.unwrap_or(agent.layers)
    }

    /// The gate with an identity.
    pub fn gate(&self, id: u16) -> Option<&NavGate> {
        self.gates.iter().find(|gate| gate.id == id)
    }

    /// The nav link with an identity.
    pub fn link(&self, id: u32) -> Option<&NavLink> {
        self.links.iter().find(|link| link.id == id)
    }

    /// Whether collision with these bounds is a gate's leaf.
    pub fn is_leaf(&self, min: Vector3, max: Vector3) -> bool {
        self.gates.iter().any(|gate| gate.holds(min, max))
    }
}

/// One primitive of a tile input.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Primitive {
    Triangle([Vector3; 3], u8),
    Cell([Vector3; 4], u8),
    Solid {
        center: Vector3,
        half_edges: [Vector3; 3],
        area: u8,
    },
    Removed(NavBox),
    Area(AreaBox),
    Gate {
        id: u16,
        min: Vector3,
        max: Vector3,
    },
}

impl Primitive {
    fn kind(&self) -> u8 {
        match self {
            Self::Triangle(..) => 0,
            Self::Cell(..) => 1,
            Self::Solid { .. } => 2,
            Self::Removed(_) => 3,
            Self::Area(_) => 4,
            Self::Gate { .. } => 5,
        }
    }

    /// The whole numbers a primitive carries besides its geometry: the nav
    /// area of collision on a mapped layer, an area box's area or a gate's
    /// identity. Plain ground carries none, so a level with no areas or
    /// gates keeps the identities it had before they existed.
    fn tags(&self) -> Option<u32> {
        match *self {
            Self::Triangle(_, area) | Self::Cell(_, area) | Self::Solid { area, .. } => {
                (area != 0).then_some(u32::from(area))
            }
            Self::Removed(_) => None,
            Self::Area(area_box) => Some(u32::from(area_box.area)),
            Self::Gate { id, .. } => Some(u32::from(id)),
        }
    }

    /// Its numbers as they are compared and digested, and how many of the twelve it has. One kind
    /// always has as many.
    fn keys(&self) -> ([u32; 12], usize) {
        let (mut keys, mut count) = ([0; 12], 0);
        let mut take = |points: &[Vector3]| {
            for value in points.iter().flat_map(|p| [p.x, p.y, p.z]) {
                keys[count] = key(value);
                count += 1;
            }
        };
        match self {
            Self::Triangle(corners, _) => take(corners),
            Self::Cell(corners, _) => take(corners),
            Self::Solid {
                center, half_edges, ..
            } => take(&[*center, half_edges[0], half_edges[1], half_edges[2]]),
            Self::Removed(nav_box) => take(&[nav_box.min, nav_box.max]),
            Self::Area(area_box) => take(&[area_box.min, area_box.max]),
            Self::Gate { min, max, .. } => take(&[*min, *max]),
        }
        (keys, count)
    }

    /// What a tile's input is ordered by: only values, so that the order of a level's pieces is no
    /// part of a tile.
    fn order(&self) -> (u8, [u32; 12], Option<u32>) {
        (self.kind(), self.keys().0, self.tags())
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

/// Lowest and highest corners of a primitive's own bounds.
fn bounds(primitive: &FixedPrimitive) -> (Vector3, Vector3) {
    let fold = |points: &[Vector3]| {
        points
            .iter()
            .skip(1)
            .fold((points[0], points[0]), |(lo, hi), p| {
                (
                    Vector3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
                    Vector3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
                )
            })
    };
    match primitive {
        FixedPrimitive::Triangle(corners) => fold(corners),
        FixedPrimitive::TerrainCell(corners) => fold(corners),
        FixedPrimitive::Box { center, half_edges } => {
            let reach = |axis: fn(&Vector3) -> Number| {
                half_edges
                    .iter()
                    .fold(Number::ZERO, |sum, edge| sum + axis(edge).abs())
            };
            let half = Vector3::new(reach(|v| v.x), reach(|v| v.y), reach(|v| v.z));
            (*center - half, *center + half)
        }
    }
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
    let pieces = level.fixed.pieces();
    level
        .fixed
        .visit_primitives(min, max, level.read_layers(agent), |id, primitive| {
            if !level.gates.is_empty() {
                let (low, high) = bounds(&primitive);
                if level.is_leaf(low, high) {
                    return;
                }
            }
            let area = pieces
                .get(id.piece)
                .map_or(0, |piece| agent.layer_area(piece.layer()));
            out.push(match primitive {
                FixedPrimitive::Triangle(corners) => Primitive::Triangle(corners, area),
                FixedPrimitive::TerrainCell(corners) => Primitive::Cell(corners, area),
                FixedPrimitive::Box { center, half_edges } => Primitive::Solid {
                    center,
                    half_edges,
                    area,
                },
            });
        });
    let reaches = |low: Vector3, high: Vector3| {
        low.x <= max_x && high.x >= min_x && low.z <= max_z && high.z >= min_z
    };
    for solid in level.solids {
        let [low, high] = solid.bounds();
        if reaches(low, high) {
            out.push(Primitive::Solid {
                center: solid.center,
                half_edges: solid.half_edges,
                area: 0,
            });
        }
    }
    for nav_box in level.nav_boxes {
        if reaches(nav_box.min, nav_box.max) {
            out.push(Primitive::Removed(*nav_box));
        }
    }
    for area_box in level.area_boxes {
        if reaches(area_box.min, area_box.max) {
            out.push(Primitive::Area(*area_box));
        }
    }
    for gate in level.gates {
        let (low, high) = (gate.min(), gate.max());
        if reaches(low, high) {
            out.push(Primitive::Gate {
                id: gate.id,
                min: low,
                max: high,
            });
        }
    }
    out.sort_by_cached_key(Primitive::order);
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
            Self::Triangle(corners, _) => corners.iter().copied().for_each(&mut take),
            Self::Cell(corners, _) => corners.iter().copied().for_each(&mut take),
            Self::Solid {
                center, half_edges, ..
            } => {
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
            Self::Area(area_box) => {
                take(area_box.min);
                take(area_box.max);
            }
            Self::Gate { min, max, .. } => {
                take(*min);
                take(*max);
            }
        }
        bounds.unwrap_or(([Number::ZERO; 2], [Number::ZERO; 2]))
    }

    fn digest_into(&self, digest: &mut Digest<'_>) {
        digest.bytes(&[self.kind()]);
        let (keys, count) = self.keys();
        for key in &keys[..count] {
            digest.bytes(&key.to_le_bytes());
        }
        if let Some(tag) = self.tags() {
            digest.bytes(&tag.to_le_bytes());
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

/// The admitted cost and identity of one tile of a level for a nav agent,
/// worked out from the tile input without building the tile.
pub fn tile_price(level: NavLevel<'_>, agent: &NavAgent, coord: [i32; 2]) -> TilePrice {
    price(level, agent, coord, &mut Vec::new())
}

/// [`tile_price`] as a builder of another version would give it. Only for
/// proving that the builder's version is part of a tile's identity.
#[doc(hidden)]
pub fn tile_price_for_version(
    level: NavLevel<'_>,
    agent: &NavAgent,
    coord: [i32; 2],
    version: u32,
) -> TilePrice {
    price_for_version(level, agent, coord, &mut Vec::new(), version)
}

/// Price a tile from its tile input.
pub(crate) fn price(
    level: NavLevel<'_>,
    agent: &NavAgent,
    coord: [i32; 2],
    scratch: &mut Vec<Primitive>,
) -> TilePrice {
    price_for_version(level, agent, coord, scratch, crate::BUILDER_VERSION)
}

fn price_for_version(
    level: NavLevel<'_>,
    agent: &NavAgent,
    coord: [i32; 2],
    scratch: &mut Vec<Primitive>,
    version: u32,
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
        digest.bytes(&version.to_le_bytes());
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
        // Layer areas join the identity only when one is set, so a nav agent
        // with none keeps the identities it had before they existed.
        if agent.layer_areas.iter().any(|&area| area != 0) {
            digest.bytes(b"layer areas");
            digest.bytes(&agent.layer_areas);
        }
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
