//! Mechanism 7's overlay geometry: plain lists in the profile's numbers that
//! a renderer draws and a headless test reads. Reading it changes nothing.

use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::{NavMesh, NavPath, PolyRef, TileStatus, mesh::corners, n};

/// One polygon of the mesh.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayPolygon {
    /// Its identity.
    pub poly: PolyRef,
    /// Corners in world space, in order round it.
    pub corners: Vec<Vector3>,
    /// Its nav area.
    pub area: u8,
    /// Its nav gate, if it is a gate's ground.
    pub gate: Option<u16>,
}

/// What the overlay shows of a tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayTileState {
    /// It answers queries.
    Usable,
    /// It waits in the queue, or was admitted and becomes usable next tick.
    Queued,
    /// The nav state does not hold it.
    Absent,
}

/// One square of the tile grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayTile {
    /// Place on the grid.
    pub coord: [i32; 2],
    /// Lowest x and z of its square.
    pub min: [Number; 2],
    /// Highest x and z of its square.
    pub max: [Number; 2],
    /// Its state.
    pub state: OverlayTileState,
}

/// What the overlay draws.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OverlayGeometry {
    /// Every polygon of the usable tiles in the range, once, in grid then index order.
    pub polygons: Vec<OverlayPolygon>,
    /// Every portal between two polygons, inside a tile or across tiles, once.
    pub portals: Vec<[Vector3; 2]>,
    /// Every tile of the range, with its state.
    pub tiles: Vec<OverlayTile>,
    /// The corners of the path asked for.
    pub path: Vec<Vector3>,
}

impl NavMesh {
    /// The overlay geometry of the tiles from `low` to `high` on the grid,
    /// both included, and of a path if one is given.
    pub fn overlay(
        &self,
        low: [i32; 2],
        high: [i32; 2],
        path: Option<&NavPath>,
    ) -> OverlayGeometry {
        let mut out = OverlayGeometry {
            path: path.map(|p| p.corners.clone()).unwrap_or_default(),
            ..OverlayGeometry::default()
        };
        let size = self.agent.tile_size();
        for z in low[1]..=high[1] {
            for x in low[0]..=high[0] {
                let coord = [x, z];
                let state = match self.state().slot(coord).map(|s| s.status) {
                    Some(TileStatus::Usable) if self.loaded(coord).is_some() => {
                        OverlayTileState::Usable
                    }
                    Some(TileStatus::Usable) | None => OverlayTileState::Absent,
                    Some(_) => OverlayTileState::Queued,
                };
                out.tiles.push(OverlayTile {
                    coord,
                    min: [n(x) * size, n(z) * size],
                    max: [n(x + 1) * size, n(z + 1) * size],
                    state,
                });
                let Some(loaded) = self.loaded(coord) else {
                    continue;
                };
                for (index, polygon) in loaded.tile.polygons.iter().enumerate() {
                    let poly = PolyRef {
                        tile: coord,
                        poly: u16::try_from(index).unwrap_or(u16::MAX),
                    };
                    out.polygons.push(OverlayPolygon {
                        poly,
                        corners: corners(loaded, polygon).collect(),
                        area: polygon.area,
                        gate: polygon.gate,
                    });
                    self.neighbors(poly, |next, left, right| {
                        if next > poly {
                            out.portals.push([left, right]);
                        }
                    });
                }
            }
        }
        out
    }
}
