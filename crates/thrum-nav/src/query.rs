//! Mechanism 5: read-only questions of the mesh as it stands.

use std::collections::{BTreeMap, BTreeSet};

use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::{
    NavMesh, PolyRef,
    coarse::Coarse,
    mesh::{Loaded, corners},
    n,
};

/// A point on the mesh, with the ground it lies on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavPoint {
    /// The point.
    pub at: Vector3,
    /// The polygon it lies on.
    pub poly: PolyRef,
    /// That polygon's nav area.
    pub area: u8,
    /// That polygon's nav gate, if it is a gate's ground.
    pub gate: Option<u16>,
}

/// How a path search ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathOutcome {
    /// The path reaches the goal's nearest point.
    Complete,
    /// The search reached its work limit, or the goal is beyond the built
    /// tiles. The path is the best way towards the goal; walk it and ask again.
    Incomplete,
    /// A finished search found no way. The path leads to the reachable point
    /// nearest the goal.
    NoWay,
}

/// A path: the polygons it crosses, the corners a walker turns at, and the
/// generation of every tile it crosses.
#[derive(Debug, Clone, PartialEq)]
pub struct NavPath {
    /// Polygons from start to end.
    pub corridor: Vec<PolyRef>,
    /// Points to walk to in turn, from the start point to the end point.
    pub corners: Vec<Vector3>,
    /// How the search ended.
    pub outcome: PathOutcome,
    /// Polygons the search took from its open list.
    pub visited: usize,
    /// Nodes of the coarse graph a long search settled first, zero for a path
    /// found without it.
    pub coarse: usize,
    /// Each tile crossed, with its generation when the path was found.
    pub generations: Vec<([i32; 2], u32)>,
}

impl NavPath {
    /// Whether the path reaches the goal.
    pub fn is_complete(&self) -> bool {
        self.outcome == PathOutcome::Complete
    }

    /// Sum of the straight distances between corners.
    pub fn length(&self) -> Number {
        self.corners
            .windows(2)
            .fold(Number::ZERO, |sum, pair| sum + (pair[1] - pair[0]).length())
    }
}

/// What to walk to next along a held path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NextCorner {
    /// Walk to this point. `last` says it is the end of the path.
    Corner {
        /// The point.
        at: Vector3,
        /// Whether it ends the path.
        last: bool,
    },
    /// The walker stands at the end of the path.
    Arrived,
}

/// A tile the path crosses has changed or is absent. Ask for a new path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stale;

/// Scale applied to the remaining straight distance, so it never exceeds the
/// true cost.
fn heuristic_scale() -> Number {
    n(999) / n(1000)
}

#[derive(Clone, Copy)]
struct Node {
    poly: PolyRef,
    position: Vector3,
    cost: Number,
    total: Number,
    parent: Option<usize>,
    closed: bool,
}

/// Open-list key of a nonnegative total: its bits order like the number.
fn key(total: Number) -> u32 {
    total.max(Number::ZERO).to_bits()
}

impl NavMesh {
    fn epsilon(&self) -> Number {
        self.grid.cs / n(64)
    }

    /// The closest point on the mesh no further than the nav agent's height
    /// above or below the position, nor further than that across the ground.
    pub fn nearest_point(&self, position: Vector3) -> Option<NavPoint> {
        let reach = self.agent.height;
        let mut best: Option<(Number, NavPoint)> = None;
        let [x0, z0] = self.agent.tile_of(position.x - reach, position.z - reach);
        let [x1, z1] = self.agent.tile_of(position.x + reach, position.z + reach);
        for z in z0..=z1 {
            for x in x0..=x1 {
                let Some(loaded) = self.loaded([x, z]) else {
                    continue;
                };
                for (index, polygon) in loaded.tile.polygons.iter().enumerate() {
                    let [lo, hi] = loaded.bounds[index];
                    if position.x < lo.x - reach
                        || position.x > hi.x + reach
                        || position.z < lo.z - reach
                        || position.z > hi.z + reach
                        || position.y < lo.y - reach
                        || position.y > hi.y + reach
                    {
                        continue;
                    }
                    let points: Vec<Vector3> = corners(loaded, polygon).collect();
                    let at = closest_on_polygon(&points, position);
                    let (dx, dz) = (at.x - position.x, at.z - position.z);
                    if (at.y - position.y).abs() > reach || dx * dx + dz * dz > reach * reach {
                        continue;
                    }
                    let offset = at - position;
                    let distance = offset.dot(offset);
                    if best.is_none_or(|(d, _)| distance < d) {
                        best = Some((
                            distance,
                            NavPoint {
                                at,
                                poly: PolyRef {
                                    tile: [x, z],
                                    poly: u16::try_from(index).unwrap_or(u16::MAX),
                                },
                                area: polygon.area,
                                gate: polygon.gate,
                            },
                        ));
                    }
                }
            }
        }
        best.map(|(_, point)| point)
    }

    /// Search from the start's nearest point towards the goal, visiting at
    /// most `limit` polygons, then pull the corridor into corners. None when
    /// the start has no nearest point.
    pub fn path(&self, start: Vector3, goal: Vector3, limit: usize) -> Option<NavPath> {
        self.path_with(start, goal, limit, false)
    }

    /// A path whose search first runs on the coarse graph of tile components
    /// from the goal backwards and uses that as its estimate, so it does not
    /// flood the mesh to get round a lake. The estimate never exceeds the
    /// search's own remaining cost, so it finds as cheap a way as
    /// [`Self::path`]. A goal within two tiles across the ground is searched
    /// as [`Self::path`] searches it.
    pub fn long_path(&self, start: Vector3, goal: Vector3, limit: usize) -> Option<NavPath> {
        self.path_with(start, goal, limit, true)
    }

    fn path_with(
        &self,
        start: Vector3,
        goal: Vector3,
        limit: usize,
        long: bool,
    ) -> Option<NavPath> {
        let from = self.nearest_point(start)?;
        let to = self.nearest_point(goal);
        let target = to.map_or(goal, |point| point.at);
        // The coarse graph is worked out over every usable tile, so a long
        // search pays for it only where it steers: a goal more than two
        // tiles away across the ground.
        let reach = self.agent.tile_size() * Number::from_i32(2);
        let (dx, dz) = (target.x - from.at.x, target.z - from.at.z);
        let far = dx * dx + dz * dz > reach * reach;
        let coarse = if long && far {
            to.and_then(|to| self.coarse(to))
        } else {
            None
        };
        let beyond = to.is_none()
            && self
                .loaded(self.agent.tile_of(target.x, target.z))
                .is_none();
        let (nodes, last, outcome, visited) =
            self.search(from, to, target, limit, coarse.as_ref(), beyond);
        let mut corridor = Vec::new();
        let mut at = Some(last);
        while let Some(index) = at {
            corridor.push(nodes[index].poly);
            at = nodes[index].parent;
        }
        corridor.reverse();
        let end = if outcome == PathOutcome::Complete {
            target
        } else {
            let poly = nodes[last].poly;
            let points = self.polygon(poly).unwrap_or_default();
            closest_on_polygon(&points, target)
        };
        let corners = self.funnel(&corridor, from.at, end);
        let mut tiles: Vec<[i32; 2]> = corridor.iter().map(|p| p.tile).collect();
        tiles.sort_unstable();
        tiles.dedup();
        let generations = tiles
            .into_iter()
            .map(|tile| (tile, self.generation(tile).unwrap_or(0)))
            .collect();
        Some(NavPath {
            corridor,
            corners,
            outcome,
            visited,
            coarse: coarse.map_or(0, |c| c.settled),
            generations,
        })
    }

    fn search(
        &self,
        from: NavPoint,
        to: Option<NavPoint>,
        target: Vector3,
        limit: usize,
        coarse: Option<&Coarse>,
        beyond: bool,
    ) -> (Vec<Node>, usize, PathOutcome, usize) {
        let h = heuristic_scale();
        let start_estimate = coarse.and_then(|c| c.estimate(self, from.poly, from.at));
        // Prune by the coarse graph only when it joins the start to the goal.
        let coarse = coarse.filter(|_| start_estimate.is_some());
        let mut nodes = vec![Node {
            poly: from.poly,
            position: from.at,
            cost: Number::ZERO,
            total: start_estimate.unwrap_or_else(|| (target - from.at).length()) * h,
            parent: None,
            closed: false,
        }];
        let mut index: BTreeMap<PolyRef, usize> = BTreeMap::new();
        index.insert(from.poly, 0);
        let mut open: BTreeSet<(u32, PolyRef)> = BTreeSet::new();
        open.insert((key(nodes[0].total), from.poly));
        let mut best = (nodes[0].total, 0);
        let mut visited = 0;
        let goal_poly = to.map(|p| p.poly);
        let mut outcome = PathOutcome::NoWay;
        while let Some((_, poly)) = open.pop_first() {
            if visited >= limit {
                outcome = PathOutcome::Incomplete;
                break;
            }
            visited += 1;
            let current = index[&poly];
            nodes[current].closed = true;
            if Some(poly) == goal_poly {
                return (nodes, current, PathOutcome::Complete, visited);
            }
            let node = nodes[current];
            let parent_poly = node.parent.map(|p| nodes[p].poly);
            let mut found = Vec::new();
            self.neighbors(poly, |next, l, r| found.push((next, l, r)));
            for (next, l, r) in found {
                if Some(next) == parent_poly {
                    continue;
                }
                let middle = (l + r) / n(2);
                let mut cost = node.cost + (middle - node.position).length();
                let heuristic = if Some(next) == goal_poly {
                    cost = cost + (target - middle).length();
                    Number::ZERO
                } else if let Some(coarse) = coarse {
                    let Some(estimate) = coarse.estimate(self, next, middle) else {
                        continue;
                    };
                    estimate * h
                } else {
                    (target - middle).length() * h
                };
                let total = cost + heuristic;
                if let Some(&existing) = index.get(&next) {
                    let other = nodes[existing];
                    if total >= other.total {
                        continue;
                    }
                    open.remove(&(key(other.total), next));
                    nodes[existing] = Node {
                        poly: next,
                        position: middle,
                        cost,
                        total,
                        parent: Some(current),
                        closed: false,
                    };
                } else {
                    index.insert(next, nodes.len());
                    nodes.push(Node {
                        poly: next,
                        position: middle,
                        cost,
                        total,
                        parent: Some(current),
                        closed: false,
                    });
                }
                open.insert((key(total), next));
                let distance = (target - middle).length() * h;
                if distance < best.0 {
                    best = (distance, index[&next]);
                }
            }
        }
        if goal_poly.is_none() {
            outcome = PathOutcome::Incomplete;
        }
        if beyond {
            // The goal lies beyond the built tiles: end on the polygon whose
            // own closest point to the goal is nearest, the built frontier.
            let mut nearest: Option<(Number, usize)> = None;
            for (index, node) in nodes.iter().enumerate() {
                let points = self.polygon(node.poly).unwrap_or_default();
                let at = closest_on_polygon(&points, target);
                let distance = flat_distance_squared(at, target);
                if nearest.is_none_or(|(d, _)| distance < d) {
                    nearest = Some((distance, index));
                }
            }
            if let Some((_, index)) = nearest {
                best.1 = index;
            }
        }
        (nodes, best.1, outcome, visited)
    }

    /// The portal between two neighbouring polygons, as (left, right).
    fn portal(&self, from: PolyRef, to: PolyRef) -> Option<(Vector3, Vector3)> {
        let mut portal = None;
        self.neighbors(from, |next, l, r| {
            if next == to && portal.is_none() {
                portal = Some((l, r));
            }
        });
        portal
    }

    /// Pull a corridor into the corners a walker turns at.
    fn funnel(&self, corridor: &[PolyRef], start: Vector3, end: Vector3) -> Vec<Vector3> {
        let mut portals = vec![(start, start)];
        for pair in corridor.windows(2) {
            if let Some(portal) = self.portal(pair[0], pair[1]) {
                portals.push(portal);
            }
        }
        portals.push((end, end));
        let eps = self.epsilon();
        let same = |a: Vector3, b: Vector3| {
            let (dx, dz) = (a.x - b.x, a.z - b.z);
            dx * dx + dz * dz <= eps * eps
        };
        let mut corners = vec![start];
        let (mut apex, mut left, mut right) = (start, start, start);
        let (mut left_index, mut right_index) = (0, 0);
        let mut i = 1;
        while i < portals.len() {
            let (l, r) = portals[i];
            if cross2(apex, right, r) >= Number::ZERO {
                if same(apex, right) || cross2(apex, left, r) < Number::ZERO {
                    right = r;
                    right_index = i;
                } else {
                    if !same(*corners.last().unwrap_or(&left), left) {
                        corners.push(left);
                    }
                    apex = left;
                    (right, right_index) = (apex, left_index);
                    i = left_index + 1;
                    continue;
                }
            }
            if cross2(apex, left, l) <= Number::ZERO {
                if same(apex, left) || cross2(apex, right, l) > Number::ZERO {
                    left = l;
                    left_index = i;
                } else {
                    if !same(*corners.last().unwrap_or(&right), right) {
                        corners.push(right);
                    }
                    apex = right;
                    (left, left_index) = (apex, right_index);
                    i = right_index + 1;
                    continue;
                }
            }
            i += 1;
        }
        if corners.last().is_none_or(|&last| !same(last, end)) || corners.len() == 1 {
            corners.push(end);
        }
        // A corner on the straight line between its neighbours is no turn.
        let mut kept = 1;
        for i in 1..corners.len() {
            let last = i + 1 == corners.len();
            if !last {
                let (a, b, c) = (corners[kept - 1], corners[i], corners[i + 1]);
                let span = flat_distance_squared(a, c).sqrt();
                let ahead = (b.x - a.x) * (c.x - a.x) + (b.z - a.z) * (c.z - a.z);
                if cross2(a, b, c).abs() <= eps * span && ahead >= Number::ZERO {
                    continue;
                }
            }
            corners[kept] = corners[i];
            kept += 1;
        }
        corners.truncate(kept);
        corners
    }

    /// Polygons joined to one, through an inner edge or a portal of a usable tile.
    pub fn joined(&self, poly: PolyRef) -> Vec<PolyRef> {
        let mut out = Vec::new();
        self.neighbors(poly, |next, _, _| {
            if !out.contains(&next) {
                out.push(next);
            }
        });
        out
    }

    /// The next corner of a held path for a walker at `position`, or stale
    /// when a tile it crosses has changed. A corner within `reach` across the
    /// ground is passed.
    ///
    /// # Errors
    /// Reports a stale path.
    pub fn next_corner(
        &self,
        path: &NavPath,
        position: Vector3,
        reach: Number,
    ) -> Result<NextCorner, Stale> {
        for &(tile, generation) in &path.generations {
            if self.generation(tile) != Some(generation) || self.loaded(tile).is_none() {
                return Err(Stale);
            }
        }
        let corners = &path.corners;
        if corners.len() < 2 {
            return Ok(NextCorner::Arrived);
        }
        let mut best = (Number::ZERO, 0);
        for (segment, pair) in corners.windows(2).enumerate() {
            let (_, point) = closest_on_segment(pair[0], pair[1], position);
            let distance = flat_distance_squared(point, position);
            if segment == 0 || distance <= best.0 {
                best = (distance, segment);
            }
        }
        let mut next = best.1 + 1;
        while flat_distance_squared(corners[next], position) <= reach * reach {
            if next + 1 == corners.len() {
                return Ok(NextCorner::Arrived);
            }
            next += 1;
        }
        Ok(NextCorner::Corner {
            at: corners[next],
            last: next + 1 == corners.len(),
        })
    }

    /// Whether the mesh joins the two positions' nearest points.
    pub fn reachable(&self, a: Vector3, b: Vector3) -> bool {
        let (Some(from), Some(to)) = (self.nearest_point(a), self.nearest_point(b)) else {
            return false;
        };
        let mut seen = BTreeSet::from([from.poly]);
        let mut queue = vec![from.poly];
        while let Some(poly) = queue.pop() {
            if poly == to.poly {
                return true;
            }
            self.neighbors(poly, |next, _, _| {
                if seen.insert(next) {
                    queue.push(next);
                }
            });
        }
        false
    }

    /// Whether a walker can go straight from one position's nearest point to
    /// the other's without leaving the mesh.
    pub fn straight_walk(&self, a: Vector3, b: Vector3) -> bool {
        let (Some(from), Some(to)) = (self.nearest_point(a), self.nearest_point(b)) else {
            return false;
        };
        let (a, b) = (from.at, to.at);
        let eps = self.epsilon();
        let Some(first) = self.interval(from.poly, a, b, eps) else {
            return false;
        };
        let mut seen = BTreeSet::from([from.poly]);
        let mut queue = vec![(from.poly, first)];
        while let Some((poly, [t0, t1])) = queue.pop() {
            if t1 >= Number::ONE - eps / (b - a).length().max(eps) {
                let points = self.polygon(poly).unwrap_or_default();
                let height = closest_on_polygon(&points, b).y;
                if (height - b.y).abs() <= self.agent.step_height {
                    return true;
                }
            }
            self.neighbors(poly, |next, _, _| {
                if seen.contains(&next) {
                    return;
                }
                if let Some([s0, s1]) = self.interval(next, a, b, eps)
                    && s0 <= t1 + eps
                    && s1 >= t0 - eps
                {
                    seen.insert(next);
                    queue.push((next, [s0, s1]));
                }
            });
        }
        false
    }

    /// The part of the segment from `a` to `b` that lies over a polygon, as
    /// fractions, with `eps` of slack across each edge.
    fn interval(&self, poly: PolyRef, a: Vector3, b: Vector3, eps: Number) -> Option<[Number; 2]> {
        let loaded = self.loaded(poly.tile)?;
        let polygon = loaded.tile.polygons.get(usize::from(poly.poly))?;
        let ccw = loaded.anticlockwise[usize::from(poly.poly)];
        let points: Vec<Vector3> = corners(loaded, polygon).collect();
        let (mut t0, mut t1) = (Number::ZERO, Number::ONE);
        let count = points.len();
        for e in 0..count {
            let (va, vb) = (points[e], points[(e + 1) % count]);
            let length = flat_distance_squared(va, vb).sqrt();
            if length == Number::ZERO {
                continue;
            }
            let sign = if ccw { Number::ONE } else { n(-1) };
            let f0 = sign * cross2(va, vb, a) / length;
            let f1 = sign * cross2(va, vb, b) / length;
            let low = -eps;
            if f0 < low && f1 < low {
                return None;
            }
            if f0 >= low && f1 >= low {
                continue;
            }
            let t = (low - f0) / (f1 - f0);
            if f0 < low {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
        (t0 <= t1).then_some([t0, t1])
    }

    /// Outer edges of the mesh within `radius` across the ground of a
    /// position, and no further above or below it than the nav agent's
    /// height, in grid, polygon and edge order.
    pub fn boundary_edges(&self, position: Vector3, radius: Number, out: &mut Vec<[Vector3; 2]>) {
        out.clear();
        let [x0, z0] = self.agent.tile_of(position.x - radius, position.z - radius);
        let [x1, z1] = self.agent.tile_of(position.x + radius, position.z + radius);
        for z in z0..=z1 {
            for x in x0..=x1 {
                let Some(loaded) = self.loaded([x, z]) else {
                    continue;
                };
                self.tile_boundary(loaded, position, radius, out);
            }
        }
    }

    fn tile_boundary(
        &self,
        loaded: &Loaded,
        position: Vector3,
        radius: Number,
        out: &mut Vec<[Vector3; 2]>,
    ) {
        for (index, polygon) in loaded.tile.polygons.iter().enumerate() {
            let count = usize::from(polygon.count);
            let poly = PolyRef {
                tile: loaded.tile.coord,
                poly: u16::try_from(index).unwrap_or(u16::MAX),
            };
            let mut cover = Vec::new();
            for e in 0..count {
                if polygon.inner_neighbor(e).is_some() {
                    continue;
                }
                let va = loaded.world[usize::from(polygon.vertices[e])];
                let vb = loaded.world[usize::from(polygon.vertices[(e + 1) % count])];
                self.portal_cover(loaded, poly.poly, e, &mut cover);
                // The pieces of the edge no neighbour covers.
                let mut from = Number::ZERO;
                let mut pieces = Vec::new();
                for &(t0, t1) in &cover {
                    if t0 > from {
                        pieces.push((from, t0));
                    }
                    from = from.max(t1);
                }
                if from < Number::ONE {
                    pieces.push((from, Number::ONE));
                }
                for (t0, t1) in pieces {
                    let a = if t0 == Number::ZERO {
                        va
                    } else {
                        va + (vb - va) * t0
                    };
                    let b = if t1 == Number::ONE {
                        vb
                    } else {
                        va + (vb - va) * t1
                    };
                    let (_, point) = closest_on_segment(a, b, position);
                    if flat_distance_squared(point, position) <= radius * radius
                        && (point.y - position.y).abs() <= self.agent.height
                    {
                        out.push([a, b]);
                    }
                }
            }
        }
    }
}

/// Twice the signed area of (a, b, c) on the ground: positive when c lies to
/// the left of a to b.
pub(crate) fn cross2(a: Vector3, b: Vector3, c: Vector3) -> Number {
    (b.x - a.x) * (c.z - a.z) - (b.z - a.z) * (c.x - a.x)
}

fn flat_distance_squared(a: Vector3, b: Vector3) -> Number {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    dx * dx + dz * dz
}

/// Closest point to `p` on the ground projection of a segment, lifted onto it.
fn closest_on_segment(a: Vector3, b: Vector3, p: Vector3) -> (Number, Vector3) {
    let (dx, dz) = (b.x - a.x, b.z - a.z);
    let length = dx * dx + dz * dz;
    let t = if length > Number::ZERO {
        ((p.x - a.x) * dx + (p.z - a.z) * dz) / length
    } else {
        Number::ZERO
    };
    let t = t.clamp(Number::ZERO, Number::ONE);
    (t, a + (b - a) * t)
}

/// Closest point on a convex polygon to `p` across the ground, at the
/// polygon's height there.
pub(crate) fn closest_on_polygon(points: &[Vector3], p: Vector3) -> Vector3 {
    if points.is_empty() {
        return p;
    }
    let count = points.len();
    let mut positive = true;
    let mut negative = true;
    for e in 0..count {
        let side = cross2(points[e], points[(e + 1) % count], p);
        positive &= side >= Number::ZERO;
        negative &= side <= Number::ZERO;
    }
    if positive || negative {
        for i in 1..count - 1 {
            let (a, b, c) = (points[0], points[i], points[i + 1]);
            let area = cross2(a, b, c);
            if area == Number::ZERO {
                continue;
            }
            let u = cross2(b, c, p) / area;
            let v = cross2(c, a, p) / area;
            let w = Number::ONE - u - v;
            let eps = n(-1) / n(1 << 12);
            if u >= eps && v >= eps && w >= eps {
                let y = a.y * u + b.y * v + c.y * w;
                return Vector3::new(p.x, y, p.z);
            }
        }
    }
    let mut best = (Number::ZERO, points[0]);
    for e in 0..count {
        let (_, point) = closest_on_segment(points[e], points[(e + 1) % count], p);
        let distance = flat_distance_squared(point, p);
        if e == 0 || distance < best.0 {
            best = (distance, point);
        }
    }
    best.1
}
