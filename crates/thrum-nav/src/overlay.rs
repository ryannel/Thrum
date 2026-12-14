//! Mechanism 7's overlay geometry: plain lists in the profile's numbers that
//! a renderer draws and a headless test reads. Reading it changes nothing.

use thrum_core::{StableId, profile::Number};
use thrum_sim3d::Vector3;

use crate::{NavLevel, NavMesh, NavPath, Next, PolyRef, TileStatus, mesh::corners, n};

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

/// One nav gate, as the level places it and the nav state holds it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayGate {
    /// Its identity.
    pub id: u16,
    /// Lowest corner of its box.
    pub min: Vector3,
    /// Highest corner of its box.
    pub max: Vector3,
    /// Its kind, as last set.
    pub kind: u32,
    /// Its lock number, as last set; zero for none.
    pub lock: u32,
    /// Whether it is open.
    pub open: bool,
}

/// A named character's route, or none.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayRoute {
    /// The character.
    pub id: StableId,
    /// Its goal, with no route none.
    pub goal: Option<Vector3>,
    /// Its route's status, which is its next step; with no route none.
    pub next: Option<Next>,
    /// The corners left on the path its route holds.
    pub corners: Vec<Vector3>,
}

/// Which end of an unattached nav link has no nearest point on the mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkFault {
    /// The start end has no nearest point.
    Start,
    /// The far end has no nearest point.
    End,
    /// Neither end has a nearest point.
    Both,
}

/// What the overlay shows of a nav link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayLinkState {
    /// Open and both ends attach on usable tiles.
    Usable,
    /// Closed by declaration or by a rule.
    Closed,
    /// One or both ends lie over a tile that is not yet usable.
    WaitingForTile,
    /// One or both ends have no nearest point on the built mesh.
    Unattached(LinkFault),
}

/// One nav link, as the level or a rule placed it and the nav state holds it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayLink {
    /// Its identity.
    pub id: u32,
    /// Start end, snapped to its attached point on the mesh when attached.
    pub start: Vector3,
    /// Far end, snapped to its attached point on the mesh when attached.
    pub end: Vector3,
    /// Its kind, the game's number.
    pub kind: u32,
    /// Whether it may be taken in both directions.
    pub bidirectional: bool,
    /// Its state.
    pub state: OverlayLinkState,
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
    /// Every nav gate of the level once, in identity order.
    pub gates: Vec<OverlayGate>,
    /// Every nav link declared or added once, in identity order.
    pub links: Vec<OverlayLink>,
    /// The routes of the characters asked for, in the order asked.
    pub routes: Vec<OverlayRoute>,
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
            path: path.map_or_else(Vec::new, |p| p.corners.clone()),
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
        for (id, link) in self.state().links() {
            let start_pt = self.nearest_point(link.start);
            let end_pt = self.nearest_point(link.end);
            let start = start_pt.map_or(link.start, |p| p.at);
            let end = end_pt.map_or(link.end, |p| p.at);
            let tile_missing = |p: Vector3| {
                self.loaded(self.agent.tile_of(p.x, p.z)).is_none()
            };
            let state = if !link.open {
                OverlayLinkState::Closed
            } else {
                match (start_pt, end_pt) {
                    (Some(_), Some(_)) => OverlayLinkState::Usable,
                    (None, Some(_)) => {
                        if tile_missing(link.start) {
                            OverlayLinkState::WaitingForTile
                        } else {
                            OverlayLinkState::Unattached(LinkFault::Start)
                        }
                    }
                    (Some(_), None) => {
                        if tile_missing(link.end) {
                            OverlayLinkState::WaitingForTile
                        } else {
                            OverlayLinkState::Unattached(LinkFault::End)
                        }
                    }
                    (None, None) => {
                        if tile_missing(link.start) || tile_missing(link.end) {
                            OverlayLinkState::WaitingForTile
                        } else {
                            OverlayLinkState::Unattached(LinkFault::Both)
                        }
                    }
                }
            };
            out.links.push(OverlayLink {
                id,
                start,
                end,
                kind: link.kind,
                bidirectional: link.bidirectional,
                state,
            });
        }
        out
    }

    /// The overlay geometry of [`NavMesh::overlay`], with the level's nav
    /// gates in their state and the routes of the named characters.
    pub fn overlay_with(
        &self,
        level: NavLevel<'_>,
        low: [i32; 2],
        high: [i32; 2],
        path: Option<&NavPath>,
        characters: &[StableId],
    ) -> OverlayGeometry {
        let mut out = self.overlay(low, high, path);
        let mut gates: Vec<_> = level.gates.iter().collect();
        gates.sort_by_key(|gate| gate.id);
        gates.dedup_by_key(|gate| gate.id);
        out.gates = gates
            .into_iter()
            .map(|gate| {
                let state = self.state().gate(gate.id);
                OverlayGate {
                    id: gate.id,
                    min: gate.min(),
                    max: gate.max(),
                    kind: state.map_or(gate.kind, |s| s.kind),
                    lock: state.map_or(gate.lock, |s| s.lock),
                    open: state.map_or(gate.open, |s| s.open),
                }
            })
            .collect();
        out.routes = characters
            .iter()
            .map(|&id| match self.route(id) {
                Some(view) => OverlayRoute {
                    id,
                    goal: Some(view.request.goal),
                    next: Some(view.next),
                    corners: view.corners_left,
                },
                None => OverlayRoute {
                    id,
                    goal: None,
                    next: None,
                    corners: Vec::new(),
                },
            })
            .collect();
        for (id, link) in self.state().links() {
            let start_pt = self.nearest_point(link.start);
            let end_pt = self.nearest_point(link.end);
            let start = start_pt.map_or(link.start, |p| p.at);
            let end = end_pt.map_or(link.end, |p| p.at);
            let tile_missing = |p: Vector3| {
                self.loaded(self.agent.tile_of(p.x, p.z)).is_none()
            };
            let state = if !link.open {
                OverlayLinkState::Closed
            } else {
                match (start_pt, end_pt) {
                    (Some(_), Some(_)) => OverlayLinkState::Usable,
                    (None, Some(_)) => {
                        if tile_missing(link.start) {
                            OverlayLinkState::WaitingForTile
                        } else {
                            OverlayLinkState::Unattached(LinkFault::Start)
                        }
                    }
                    (Some(_), None) => {
                        if tile_missing(link.end) {
                            OverlayLinkState::WaitingForTile
                        } else {
                            OverlayLinkState::Unattached(LinkFault::End)
                        }
                    }
                    (None, None) => {
                        if tile_missing(link.start) || tile_missing(link.end) {
                            OverlayLinkState::WaitingForTile
                        } else {
                            OverlayLinkState::Unattached(LinkFault::Both)
                        }
                    }
                }
            };
            out.links.push(OverlayLink {
                id,
                start,
                end,
                kind: link.kind,
                bidirectional: link.bidirectional,
                state,
            });
        }
        out
    }
}
