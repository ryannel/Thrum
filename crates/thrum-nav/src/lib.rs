//! Navigation meshes built from fixed 3D collision, and the path queries over
//! them, in the portable rules profile.
//!
//! The method is Recast's (voxelise, filter, erode, partition, trace, polygonise)
//! and Detour's (polygon search and funnel), ported under their zlib licence as
//! `docs/provenance/NAVIGATION.md` records.

mod agent;
mod coarse;
mod contour;
mod field;
mod filter;
mod ground;
mod input;
mod mesh;
mod overlay;
mod poly;
mod query;
mod raster;
mod region;
mod route;
mod state;
mod table;
mod tile;
mod tree;

pub use agent::{
    AgentError, BORDER_CELLS, CELL_DIVISIONS, HEIGHT_DIVISIONS, MAX_AREA, NavAgent, TILE_CELLS,
};
pub use filter::NavFilter;
pub use ground::{Around, Ground, MadeTile, Spot};
pub use input::{
    AreaBox, NavBox, NavGate, NavLevel, NavLink, NavSolid, TileId, TilePrice, tile_price,
    tile_price_for_version,
};
pub use mesh::{
    BuildJob, Demand, Interest, MemoryStore, NavMesh, NoStore, PolyRef, ReadyCounts, StepReport,
    TileStore, level_tiles, level_tiles_within,
};
pub use overlay::{
    LinkFault, OverlayGate, OverlayGeometry, OverlayLink, OverlayLinkState, OverlayPolygon,
    OverlayRoute, OverlayTile, OverlayTileState,
};
pub use query::{
    GateCrossing, LinkStep, NavPath, NavPoint, NearLink, NextCorner, PathOutcome, Stale,
};
pub use route::{
    DEFAULT_ROUTE_ALLOWANCE, DEFAULT_SEARCH_LIMIT, Next, RoutePassReport, RouteRequest,
    RouteSearch, RouteView,
};
pub use state::{GateState, LinkState, NavState, Queued, TileSlot, TileStatus};
pub use tile::{
    BUILDER_VERSION, BuildCounts, BuildStep, MAX_VERTS, NavTile, Polygon, TileBuilder, TileError,
};
pub use tree::{Lead, Tree};

use thrum_core::profile::Number;

fn n(value: i32) -> Number {
    Number::from_i32(value)
}
