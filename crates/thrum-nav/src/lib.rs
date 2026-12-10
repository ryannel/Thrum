//! Navigation meshes built from fixed 3D collision, and the path queries over
//! them, in the portable rules profile.
//!
//! The method is Recast's (voxelise, filter, erode, partition, trace, polygonise)
//! and Detour's (polygon search and funnel), ported under their zlib licence as
//! `docs/provenance/NAVIGATION.md` records.

mod agent;
mod contour;
mod field;
mod input;
mod mesh;
mod poly;
mod query;
mod raster;
mod region;
mod tile;

pub use agent::{AgentError, BORDER_CELLS, CELL_DIVISIONS, HEIGHT_DIVISIONS, NavAgent, TILE_CELLS};
pub use input::{NavBox, NavLevel};
pub use mesh::{NavMesh, PolyRef, level_tiles};
pub use query::{NavPath, NavPoint, NextCorner, PathOutcome, Stale};
pub use tile::{BUILDER_VERSION, BuildCounts, MAX_VERTS, NavTile, Polygon, TileBuilder, TileError};

use thrum_core::profile::Number;

fn n(value: i32) -> Number {
    Number::from_i32(value)
}
