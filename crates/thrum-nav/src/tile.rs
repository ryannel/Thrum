//! A nav tile, its byte form, and the builder that makes one from a level.

use thrum_core::profile::{Digest, Number};

use crate::{
    NavAgent, NavLevel, TILE_CELLS,
    agent::Grid,
    contour::Contours,
    field::Field,
    input::{Primitive, TileId, tile_input},
    n,
    poly::{PolyBuilder, PolyMesh},
    raster::{Frame, Mark, Raster, RawSpan, Removal},
    region::Regions,
};

/// Most corners of one polygon.
pub const MAX_VERTS: usize = 6;
/// A polygon edge with nothing beyond it.
pub(crate) const NO_NEIGHBOR: u16 = u16::MAX;
/// Marks an edge on a side of the tile's square, with the side in the low bits.
pub(crate) const PORTAL: u16 = 0x8000;

const MAGIC: u32 = u32::from_le_bytes(*b"NAVT");
/// Opens a tile's stored form, which carries its identity.
const STORED_MAGIC: u32 = u32::from_le_bytes(*b"NAVS");
/// Version of the builder and the byte form.
pub const BUILDER_VERSION: u32 = 2;

/// One convex polygon of a tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Polygon {
    /// Indices into the tile's vertices, in order round the polygon.
    pub vertices: [u16; MAX_VERTS],
    /// For each edge: a polygon of this tile, a portal to a side, or nothing.
    pub neighbors: [u16; MAX_VERTS],
    /// Number of corners, from three through six.
    pub count: u8,
    /// Nav area, zero for plain ground.
    pub area: u8,
    /// Nav gate whose ground this is, if any.
    pub gate: Option<u16>,
}

impl Polygon {
    /// The edge's neighbour in this tile, if it has one.
    pub fn inner_neighbor(&self, edge: usize) -> Option<u16> {
        let value = self.neighbors[edge];
        (value & PORTAL == 0).then_some(value)
    }

    /// The side of the tile the edge lies along, if it is a portal: 0 is -x,
    /// 1 is +z, 2 is +x and 3 is -z.
    pub fn portal_side(&self, edge: usize) -> Option<usize> {
        let value = self.neighbors[edge];
        (value != NO_NEIGHBOR && value & PORTAL != 0).then_some(usize::from(value & 3))
    }
}

/// Why tile bytes were refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileError {
    /// The bytes end early or have bytes left over.
    Length,
    /// Another byte form or builder version.
    Version,
    /// The bytes are another tile's.
    Identity,
    /// A polygon names a vertex or neighbour outside the tile, or has a bad count.
    Index,
    /// A corner lies outside the tile's square or its height outside the
    /// padded bounds' vertical extent.
    Corner,
}

/// The mesh of one square of the tile grid. Vertices are x and z in cells
/// from the tile's corner and y in vertical cells from the world origin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavTile {
    /// Place on the tile grid.
    pub coord: [i32; 2],
    /// Corners.
    pub vertices: Vec<[i32; 3]>,
    /// Convex polygons.
    pub polygons: Vec<Polygon>,
}

impl NavTile {
    /// Encode as little-endian words: magic, version, x and z, vertex and
    /// polygon counts, each vertex's x, y and z, and each polygon's count,
    /// area and gate (0xffff for none), corners and neighbours.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes =
            Vec::with_capacity(24 + self.vertices.len() * 12 + self.polygons.len() * 28);
        for word in [MAGIC, BUILDER_VERSION] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        for word in self.coord {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        for count in [self.vertices.len(), self.polygons.len()] {
            bytes.extend_from_slice(&u32::try_from(count).unwrap_or(u32::MAX).to_le_bytes());
        }
        for vertex in &self.vertices {
            for word in vertex {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
        }
        for polygon in &self.polygons {
            bytes.push(polygon.count);
            bytes.push(polygon.area);
            bytes.extend_from_slice(&polygon.gate.unwrap_or(u16::MAX).to_le_bytes());
            for word in polygon.vertices.iter().chain(&polygon.neighbors) {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
        }
        bytes
    }

    /// Decode bytes for the tile at `coord`, checking every length and index.
    ///
    /// # Errors
    /// Refuses bytes that are cut short or too long, of another version, of
    /// another tile, or whose polygons point outside the tile.
    pub fn from_bytes(coord: [i32; 2], bytes: &[u8]) -> Result<Self, TileError> {
        let mut reader = Reader { bytes, at: 0 };
        if reader.u32()? != MAGIC || reader.u32()? != BUILDER_VERSION {
            return Err(TileError::Version);
        }
        reader.body(coord, i32::MIN..=i32::MAX)
    }

    /// The stored form, as a tile store holds it: magic, version and the
    /// tile's identity, then the byte form after its own magic and version.
    pub fn to_stored(&self, identity: TileId) -> Vec<u8> {
        let body = self.to_bytes();
        let mut bytes = Vec::with_capacity(body.len() + 16);
        for word in [STORED_MAGIC, BUILDER_VERSION] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        for word in identity.0 {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes.extend_from_slice(&body[8..]);
        bytes
    }

    /// Decode a store's bytes for the tile of `agent` at `coord` with
    /// `identity`. Bytes from a store are input from outside: every length,
    /// index and corner is checked before use, and every allocation is
    /// bounded by the length of `bytes`.
    ///
    /// # Errors
    /// Refuses bytes that are cut short or too long, of another form or
    /// builder version, that carry another tile's identity or place, whose
    /// polygons or portals point outside the tile, or with a corner outside
    /// the tile's square or the vertical extent of its padded bounds.
    pub fn from_stored(
        agent: &NavAgent,
        coord: [i32; 2],
        identity: TileId,
        bytes: &[u8],
    ) -> Result<Self, TileError> {
        let mut reader = Reader { bytes, at: 0 };
        if reader.u32()? != STORED_MAGIC || reader.u32()? != BUILDER_VERSION {
            return Err(TileError::Version);
        }
        if [reader.u64()?, reader.u64()?] != identity.0 {
            return Err(TileError::Identity);
        }
        reader.body(coord, stored_heights(agent))
    }

    /// Digest of the byte form.
    pub fn digest(&self) -> u64 {
        let mut digest = Digest::default();
        digest.bytes(&self.to_bytes());
        digest.finish()
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

/// Vertical cells a corner may lie at: the padded bounds' vertical extent,
/// SIM-3D's domain, in the nav agent's cell height.
fn stored_heights(agent: &NavAgent) -> std::ops::RangeInclusive<i32> {
    let limit = (n(thrum_sim3d::DOMAIN_BOUND) / Grid::new(agent).ch)
        .ceil()
        .to_i32();
    -limit..=limit
}

impl Reader<'_> {
    /// Everything after the magic and version: place, counts, corners and polygons.
    fn body(
        &mut self,
        coord: [i32; 2],
        heights: std::ops::RangeInclusive<i32>,
    ) -> Result<NavTile, TileError> {
        if [self.i32()?, self.i32()?] != coord {
            return Err(TileError::Identity);
        }
        let vertex_count = self.u32()? as usize;
        let polygon_count = self.u32()? as usize;
        let expected = vertex_count
            .checked_mul(12)
            .and_then(|v| polygon_count.checked_mul(28).and_then(|p| v.checked_add(p)))
            .ok_or(TileError::Length)?;
        if self.bytes.len() - self.at != expected {
            return Err(TileError::Length);
        }
        let mut vertices = Vec::with_capacity(vertex_count);
        for _ in 0..vertex_count {
            let vertex = [self.i32()?, self.i32()?, self.i32()?];
            if !(0..=TILE_CELLS).contains(&vertex[0])
                || !(0..=TILE_CELLS).contains(&vertex[2])
                || !heights.contains(&vertex[1])
            {
                return Err(TileError::Corner);
            }
            vertices.push(vertex);
        }
        let mut polygons = Vec::with_capacity(polygon_count);
        for _ in 0..polygon_count {
            let count = self.u8()?;
            let area = self.u8()?;
            let gate = self.u16()?;
            let mut polygon = Polygon {
                vertices: [0; MAX_VERTS],
                neighbors: [NO_NEIGHBOR; MAX_VERTS],
                count,
                area,
                gate: (gate != u16::MAX).then_some(gate),
            };
            for slot in polygon.vertices.iter_mut().chain(&mut polygon.neighbors) {
                *slot = self.u16()?;
            }
            let used = usize::from(count);
            if !(3..=MAX_VERTS).contains(&used)
                || polygon.vertices[..used]
                    .iter()
                    .any(|&v| usize::from(v) >= vertex_count)
                || polygon.neighbors[..used].iter().any(|&nb| {
                    nb != NO_NEIGHBOR
                        && if nb & PORTAL == 0 {
                            usize::from(nb) >= polygon_count
                        } else {
                            nb & !PORTAL > 3
                        }
                })
            {
                return Err(TileError::Index);
            }
            polygons.push(polygon);
        }
        Ok(NavTile {
            coord,
            vertices,
            polygons,
        })
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N], TileError> {
        let end = self.at.checked_add(N).ok_or(TileError::Length)?;
        let slice = self.bytes.get(self.at..end).ok_or(TileError::Length)?;
        self.at = end;
        slice.try_into().map_err(|_| TileError::Length)
    }
    fn u8(&mut self) -> Result<u8, TileError> {
        Ok(self.take::<1>()?[0])
    }
    fn u16(&mut self) -> Result<u16, TileError> {
        Ok(u16::from_le_bytes(self.take()?))
    }
    fn u32(&mut self) -> Result<u32, TileError> {
        Ok(u32::from_le_bytes(self.take()?))
    }
    fn i32(&mut self) -> Result<i32, TileError> {
        Ok(i32::from_le_bytes(self.take()?))
    }
    fn u64(&mut self) -> Result<u64, TileError> {
        Ok(u64::from_le_bytes(self.take()?))
    }
}

/// What one tile build did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BuildCounts {
    /// Primitives in the tile input.
    pub primitives: usize,
    /// Solid spans rasterised.
    pub cells: usize,
    /// Walkable open spans.
    pub open_spans: usize,
}

/// One of the five steps of a tile build, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildStep {
    /// Rasterise the tile input into solid spans.
    Rasterise,
    /// Mark walkable tops and join neighbours.
    Walkable,
    /// Pull the walkable area back by the body's radius.
    Erode,
    /// Partition into regions and trace their outlines.
    Outline,
    /// Turn the outlines into convex polygons.
    Polygons,
}

impl BuildStep {
    /// The five steps in build order.
    pub const ALL: [Self; 5] = [
        Self::Rasterise,
        Self::Walkable,
        Self::Erode,
        Self::Outline,
        Self::Polygons,
    ];
}

/// Builds tiles, keeping its working memory between builds. One builder per worker.
#[derive(Default)]
pub struct TileBuilder {
    input: Vec<Primitive>,
    raster: Raster,
    raw: Vec<RawSpan>,
    removals: Vec<Removal>,
    marks: Vec<Mark>,
    field: Field,
    regions: Regions,
    contours: Contours,
    polys: PolyBuilder,
}

impl TileBuilder {
    /// Build the tile at `coord` from the level, reading nothing else.
    pub fn build(&mut self, level: NavLevel<'_>, agent: &NavAgent, coord: [i32; 2]) -> NavTile {
        self.build_counted(level, agent, coord).0
    }

    /// Build a tile and count its work.
    pub fn build_counted(
        &mut self,
        level: NavLevel<'_>,
        agent: &NavAgent,
        coord: [i32; 2],
    ) -> (NavTile, BuildCounts) {
        self.build_stepped(level, agent, coord, &mut |_| {})
    }

    /// Build a tile and count its work, telling `done` as each of the five
    /// steps ends, so a caller outside the rules can time them. Reading the
    /// tile input belongs to the first step.
    pub fn build_stepped(
        &mut self,
        level: NavLevel<'_>,
        agent: &NavAgent,
        coord: [i32; 2],
        done: &mut dyn FnMut(BuildStep),
    ) -> (NavTile, BuildCounts) {
        let grid = Grid::new(agent);
        tile_input(level, agent, coord, &mut self.input);
        let origin = coord.map(|t| t * TILE_CELLS - grid.border);
        let frame = Frame {
            origin,
            width: grid.width,
            grid,
        };
        self.raw.clear();
        self.removals.clear();
        self.marks.clear();
        for primitive in &self.input {
            self.raster.primitive(
                frame,
                primitive,
                &mut self.raw,
                &mut self.removals,
                &mut self.marks,
            );
        }
        let cells = self.raw.len();
        done(BuildStep::Rasterise);
        self.field
            .build(&grid, origin, &mut self.raw, &self.removals);
        let open_spans = self.field.spans.len();
        done(BuildStep::Walkable);
        self.field.erode(grid.radius);
        self.field.mark(origin, &self.marks);
        done(BuildStep::Erode);
        let min_area = usize::try_from(4 * grid.radius * grid.radius).unwrap_or(0);
        self.regions.build(&mut self.field, grid.border, min_area);
        self.contours.build(&self.field, grid.border, Number::ONE);
        done(BuildStep::Outline);
        let mut mesh = PolyMesh {
            vertices: Vec::new(),
            polygons: Vec::new(),
        };
        self.polys.build(&self.contours, grid.border, &mut mesh);
        done(BuildStep::Polygons);
        let tile = NavTile {
            coord,
            vertices: mesh.vertices,
            polygons: mesh.polygons,
        };
        let counts = BuildCounts {
            primitives: self.input.len(),
            cells,
            open_spans,
        };
        (tile, counts)
    }
}

/// World position of a tile vertex.
pub(crate) fn world(agent_grid: (Number, Number), coord: [i32; 2], v: [i32; 3]) -> [Number; 3] {
    let (cs, ch) = agent_grid;
    [
        n(coord[0] * TILE_CELLS + v[0]) * cs,
        n(v[1]) * ch,
        n(coord[1] * TILE_CELLS + v[2]) * cs,
    ]
}
