//! The tiles of one nav agent, their generations and the queue of tiles waiting.

use std::collections::BTreeMap;

use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::{
    NavAgent, NavLevel, NavTile, TILE_CELLS, TileBuilder,
    agent::Grid,
    n,
    tile::{Polygon, world},
};

/// A polygon's identity: its tile, then its index there. Searches break ties
/// by this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PolyRef {
    /// Tile on the grid.
    pub tile: [i32; 2],
    /// Polygon in the tile.
    pub poly: u16,
}

/// A polygon edge on one side of a tile, along that side's axis in global cells.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SideEdge {
    pub(crate) poly: u16,
    pub(crate) edge: u8,
    /// Global cell coordinates along the side of the edge's start and end.
    pub(crate) along: [i32; 2],
    /// Vertical cells of the edge's start and end.
    pub(crate) height: [i32; 2],
}

pub(crate) struct Loaded {
    pub(crate) tile: NavTile,
    pub(crate) world: Vec<Vector3>,
    pub(crate) bounds: Vec<[Vector3; 2]>,
    /// Whether polygon corners run anticlockwise in (x, z).
    pub(crate) anticlockwise: Vec<bool>,
    pub(crate) sides: [Vec<SideEdge>; 4],
}

struct Slot {
    generation: u32,
    loaded: Option<Loaded>,
}

/// The nav tiles of one nav agent. A tile that has changed answers as absent
/// until it is rebuilt.
pub struct NavMesh {
    pub(crate) agent: NavAgent,
    pub(crate) grid: Grid,
    slots: BTreeMap<[i32; 2], Slot>,
    pending: Vec<[i32; 2]>,
}

impl NavMesh {
    /// An empty mesh for one nav agent.
    pub fn new(agent: NavAgent) -> Self {
        Self {
            grid: Grid::new(&agent),
            agent,
            slots: BTreeMap::new(),
            pending: Vec::new(),
        }
    }

    /// Build every tile of the level's ground: each tile whose square reaches
    /// the bounds of a piece on the agent's layers or of a box only navigation sees.
    pub fn build_whole(level: NavLevel<'_>, agent: NavAgent, builder: &mut TileBuilder) -> Self {
        let mut mesh = Self::new(agent);
        mesh.want(level_tiles(level, &agent));
        mesh.build_pending(level, builder);
        mesh
    }

    /// The nav agent.
    pub fn agent(&self) -> &NavAgent {
        &self.agent
    }

    /// Queue tiles to be built, in the order given, skipping known ones.
    pub fn want(&mut self, tiles: impl IntoIterator<Item = [i32; 2]>) {
        for coord in tiles {
            if let std::collections::btree_map::Entry::Vacant(entry) = self.slots.entry(coord) {
                entry.insert(Slot {
                    generation: 0,
                    loaded: None,
                });
                self.pending.push(coord);
            }
        }
    }

    /// Tiles waiting to be built, in queue order.
    pub fn pending(&self) -> &[[i32; 2]] {
        &self.pending
    }

    /// Build every waiting tile in queue order, returning how many were built.
    pub fn build_pending(&mut self, level: NavLevel<'_>, builder: &mut TileBuilder) -> usize {
        let pending = std::mem::take(&mut self.pending);
        for &coord in &pending {
            let tile = builder.build(level, &self.agent, coord);
            self.insert(tile);
        }
        pending.len()
    }

    /// Make a built tile usable, at the generation its slot holds.
    pub fn insert(&mut self, tile: NavTile) {
        let coord = tile.coord;
        let loaded = self.load(tile);
        let slot = self.slots.entry(coord).or_insert(Slot {
            generation: 0,
            loaded: None,
        });
        slot.loaded = Some(loaded);
        self.pending.retain(|&c| c != coord);
    }

    /// The level changed inside a box: each tile whose padded bounds the box
    /// reaches gets a new generation and waits, at the front of the queue, to be
    /// rebuilt. Returns the tiles changed, in grid order.
    pub fn level_changed(&mut self, min: Vector3, max: Vector3) -> Vec<[i32; 2]> {
        let mut changed = Vec::new();
        for (&coord, slot) in &mut self.slots {
            let ([lx, lz], [hx, hz]) = self.agent.padded_bounds(coord);
            if min.x <= hx && max.x >= lx && min.z <= hz && max.z >= lz {
                slot.generation = slot.generation.wrapping_add(1);
                slot.loaded = None;
                changed.push(coord);
            }
        }
        self.pending.retain(|c| !changed.contains(c));
        let rest = std::mem::take(&mut self.pending);
        self.pending.extend(changed.iter().copied());
        self.pending.extend(rest);
        changed
    }

    /// A tile's generation, if the mesh knows the tile.
    pub fn generation(&self, coord: [i32; 2]) -> Option<u32> {
        self.slots.get(&coord).map(|slot| slot.generation)
    }

    /// A usable tile.
    pub fn tile(&self, coord: [i32; 2]) -> Option<&NavTile> {
        self.loaded(coord).map(|loaded| &loaded.tile)
    }

    /// Usable tiles in grid order.
    pub fn tiles(&self) -> impl Iterator<Item = &NavTile> {
        self.slots
            .values()
            .filter_map(|slot| slot.loaded.as_ref().map(|l| &l.tile))
    }

    /// A polygon's corners in world space.
    pub fn polygon(&self, poly: PolyRef) -> Option<Vec<Vector3>> {
        let loaded = self.loaded(poly.tile)?;
        let polygon = loaded.tile.polygons.get(usize::from(poly.poly))?;
        Some(corners(loaded, polygon).collect())
    }

    pub(crate) fn loaded(&self, coord: [i32; 2]) -> Option<&Loaded> {
        self.slots.get(&coord).and_then(|slot| slot.loaded.as_ref())
    }

    fn load(&self, tile: NavTile) -> Loaded {
        let scale = (self.grid.cs, self.grid.ch);
        let world: Vec<Vector3> = tile
            .vertices
            .iter()
            .map(|&v| {
                let [x, y, z] = world(scale, tile.coord, v);
                Vector3::new(x, y, z)
            })
            .collect();
        let mut bounds = Vec::with_capacity(tile.polygons.len());
        let mut anticlockwise = Vec::with_capacity(tile.polygons.len());
        let mut sides: [Vec<SideEdge>; 4] = Default::default();
        for (index, polygon) in tile.polygons.iter().enumerate() {
            let count = usize::from(polygon.count);
            let points: Vec<Vector3> = polygon.vertices[..count]
                .iter()
                .map(|&v| world[usize::from(v)])
                .collect();
            bounds.push(
                points
                    .iter()
                    .skip(1)
                    .fold([points[0], points[0]], |[lo, hi], p| {
                        [
                            Vector3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
                            Vector3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
                        ]
                    }),
            );
            let mut twice_area = 0i64;
            for e in 0..count {
                let a = tile.vertices[usize::from(polygon.vertices[e])];
                let b = tile.vertices[usize::from(polygon.vertices[(e + 1) % count])];
                twice_area += i64::from(a[0]) * i64::from(b[2]) - i64::from(b[0]) * i64::from(a[2]);
                if let Some(side) = polygon.portal_side(e) {
                    let axis = if side % 2 == 0 { 2 } else { 0 };
                    let base = tile.coord[axis / 2] * TILE_CELLS;
                    sides[side].push(SideEdge {
                        poly: u16::try_from(index).unwrap_or(u16::MAX),
                        edge: u8::try_from(e).unwrap_or(u8::MAX),
                        along: [base + a[axis], base + b[axis]],
                        height: [a[1], b[1]],
                    });
                }
            }
            anticlockwise.push(twice_area > 0);
        }
        Loaded {
            tile,
            world,
            bounds,
            anticlockwise,
            sides,
        }
    }

    /// Polygons beyond one edge, with the portal between them as (left, right)
    /// seen walking out of `from`. Tiles that are absent give none.
    pub(crate) fn neighbors(
        &self,
        from: PolyRef,
        mut visit: impl FnMut(PolyRef, Vector3, Vector3),
    ) {
        let Some(loaded) = self.loaded(from.tile) else {
            return;
        };
        let polygon = &loaded.tile.polygons[usize::from(from.poly)];
        let count = usize::from(polygon.count);
        let ccw = loaded.anticlockwise[usize::from(from.poly)];
        for e in 0..count {
            let va = loaded.world[usize::from(polygon.vertices[e])];
            let vb = loaded.world[usize::from(polygon.vertices[(e + 1) % count])];
            if let Some(inner) = polygon.inner_neighbor(e) {
                let (l, r) = if ccw { (vb, va) } else { (va, vb) };
                visit(
                    PolyRef {
                        tile: from.tile,
                        poly: inner,
                    },
                    l,
                    r,
                );
                continue;
            }
            let Some(side) = polygon.portal_side(e) else {
                continue;
            };
            let offset = [[-1, 0], [0, 1], [1, 0], [0, -1]][side];
            let other = [from.tile[0] + offset[0], from.tile[1] + offset[1]];
            let Some(beyond) = self.loaded(other) else {
                continue;
            };
            let mine = loaded.sides[side]
                .iter()
                .find(|s| usize::from(s.poly) == usize::from(from.poly) && usize::from(s.edge) == e)
                .copied();
            let Some(mine) = mine else { continue };
            for theirs in &beyond.sides[(side + 2) % 4] {
                if let Some((a, b)) = self.overlap(mine, *theirs) {
                    let point = |t: Number| va + (vb - va) * t;
                    let (pa, pb) = (point(a), point(b));
                    let (l, r) = if ccw { (pb, pa) } else { (pa, pb) };
                    visit(
                        PolyRef {
                            tile: other,
                            poly: theirs.poly,
                        },
                        l,
                        r,
                    );
                }
            }
        }
    }

    /// Fractions along a portal edge that a loaded neighbour tile covers,
    /// sorted by start.
    pub(crate) fn portal_cover(
        &self,
        loaded: &Loaded,
        poly: u16,
        edge: usize,
        out: &mut Vec<(Number, Number)>,
    ) {
        out.clear();
        let polygon = &loaded.tile.polygons[usize::from(poly)];
        let Some(side) = polygon.portal_side(edge) else {
            return;
        };
        let offset = [[-1, 0], [0, 1], [1, 0], [0, -1]][side];
        let other = [
            loaded.tile.coord[0] + offset[0],
            loaded.tile.coord[1] + offset[1],
        ];
        let Some(beyond) = self.loaded(other) else {
            return;
        };
        let Some(mine) = loaded.sides[side]
            .iter()
            .find(|s| s.poly == poly && usize::from(s.edge) == edge)
            .copied()
        else {
            return;
        };
        for theirs in &beyond.sides[(side + 2) % 4] {
            if let Some(span) = self.overlap(mine, *theirs) {
                out.push(span);
            }
        }
        out.sort_by(|a, b| {
            let order =
                |x: Number, y: Number| x.partial_cmp(&y).unwrap_or(core::cmp::Ordering::Equal);
            order(a.0, b.0).then(order(a.1, b.1))
        });
    }

    /// Where two side edges overlap by a positive length with floors within a
    /// step, as fractions along the first.
    fn overlap(&self, mine: SideEdge, theirs: SideEdge) -> Option<(Number, Number)> {
        let (a0, a1) = (mine.along[0], mine.along[1]);
        let (lo, hi) = (a0.min(a1), a0.max(a1));
        let (b_lo, b_hi) = (
            theirs.along[0].min(theirs.along[1]),
            theirs.along[0].max(theirs.along[1]),
        );
        let (start, end) = (lo.max(b_lo), hi.min(b_hi));
        if end <= start || a0 == a1 {
            return None;
        }
        let height = |edge: SideEdge, at: i32| {
            let [s, e] = edge.along;
            n(edge.height[0]) + n(edge.height[1] - edge.height[0]) * n(at - s) / n(e - s)
        };
        let climb = n(self.grid.climb);
        for at in [start, end] {
            if (height(mine, at) - height(theirs, at)).abs() > climb {
                return None;
            }
        }
        let fraction = |at: i32| n(at - a0) / n(a1 - a0);
        let (t0, t1) = (fraction(start), fraction(end));
        Some((t0.min(t1), t0.max(t1)))
    }
}

pub(crate) fn corners<'a>(
    loaded: &'a Loaded,
    polygon: &'a Polygon,
) -> impl Iterator<Item = Vector3> + 'a {
    polygon.vertices[..usize::from(polygon.count)]
        .iter()
        .map(|&v| loaded.world[usize::from(v)])
}

/// Every tile whose square reaches a piece on the agent's layers or a box only
/// navigation sees.
pub fn level_tiles(level: NavLevel<'_>, agent: &NavAgent) -> Vec<[i32; 2]> {
    let mut boxes: Vec<(Vector3, Vector3)> = level
        .fixed
        .pieces()
        .iter()
        .filter(|piece| agent.layers & (1 << piece.layer()) != 0)
        .map(thrum_sim3d::Piece::world_bounds)
        .collect();
    boxes.extend(level.nav_boxes.iter().map(|b| (b.min, b.max)));
    let Some(first) = boxes.first().copied() else {
        return Vec::new();
    };
    let (min, max) = boxes.iter().fold(first, |(lo, hi), (a, b)| {
        (
            Vector3::new(lo.x.min(a.x), lo.y.min(a.y), lo.z.min(a.z)),
            Vector3::new(hi.x.max(b.x), hi.y.max(b.y), hi.z.max(b.z)),
        )
    });
    let [x0, z0] = agent.tile_of(min.x, min.z);
    let [x1, z1] = agent.tile_of(max.x, max.z);
    (z0..=z1)
        .flat_map(|z| (x0..=x1).map(move |x| [x, z]))
        .collect()
}
