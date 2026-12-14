//! Mechanism 5: read-only questions of the mesh as it stands.

use std::collections::{BTreeMap, BTreeSet};

use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::{
    NavFilter, NavMesh, PolyRef,
    coarse::Coarse,
    mesh::{Loaded, corners},
    n,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchMode {
    Fine,
    Long,
    /// The route limit includes the backward traversal.
    Route,
}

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
    /// A finished search found no way: the goal cannot be reached, or it has
    /// no nearest point and lies inside the built tiles, off the mesh. The
    /// path leads to the reachable point nearest the goal.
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
    /// The search's cost to the end of the path: each stretch's length times
    /// its area's multiplier, plus each shut gate's added cost.
    pub cost: Number,
    /// Each nav gate the path enters, in path order.
    pub crossings: Vec<GateCrossing>,
    /// Each nav link the path crosses, in path order.
    pub links: Vec<LinkStep>,
    /// The filter the path was found under.
    pub filter: NavFilter,
}

/// A nav link a path crosses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinkStep {
    /// The link's identity.
    pub link: u32,
    /// Its generation when the path was found.
    pub generation: u32,
    /// Its kind, the game's number.
    pub kind: u32,
    /// Near end, as attached on the mesh.
    pub near: Vector3,
    /// Far end, as attached on the mesh.
    pub far: Vector3,
    /// The link's cost in path length units.
    pub cost: Number,
    /// Index in the path's corners of the far end (`corner - 1` is the near end).
    pub corner: usize,
    /// Index in the corridor of the polygon at the far end.
    pub entry: usize,
}

/// A usable nav link with at least one end near a queried point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NearLink {
    /// Its identity.
    pub id: u32,
    /// Its kind, the game's number.
    pub kind: u32,
    /// Start end, as attached on the mesh.
    pub start: Vector3,
    /// Far end, as attached on the mesh.
    pub end: Vector3,
    /// Whether it may be taken in both directions.
    pub bidirectional: bool,
}

/// A nav gate a path enters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GateCrossing {
    /// The gate.
    pub gate: u16,
    /// Its generation when the path was found.
    pub generation: u32,
    /// The gate stop: where the path enters the gate's ground.
    pub stop: Vector3,
    /// Index in the path's corners of the first corner after the stop.
    /// While the gate was shut when the path was found, the stop is a corner
    /// itself, just before this one.
    pub corner: usize,
    /// Whether the stop is one of the path's corners, because the gate was
    /// shut when the path was found.
    pub in_corners: bool,
    /// Index in the corridor of the first polygon of the gate's ground.
    pub entry: usize,
}

impl NavPath {
    /// Whether the path reaches the goal.
    pub fn is_complete(&self) -> bool {
        self.outcome == PathOutcome::Complete
    }

    /// Sum of the walked legs' straight distances plus each nav link's cost.
    pub fn length(&self) -> Number {
        let mut sum = Number::ZERO;
        for (i, pair) in self.corners.windows(2).enumerate() {
            if let Some(step) = self.links.iter().find(|l| l.corner == i + 1) {
                sum = sum + step.cost;
            } else {
                sum = sum + (pair[1] - pair[0]).length();
            }
        }
        sum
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
    /// The corner ahead is a nav link's far end. The game makes the move.
    Link {
        /// The link's identity.
        link: u32,
        /// Its kind, the game's number.
        kind: u32,
        /// The near end, as attached on the mesh.
        near: Vector3,
        /// The far end, as attached on the mesh.
        far: Vector3,
        /// Whether the far end ends the path.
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
struct LinkEdge {
    id: u32,
    kind: u32,
    generation: u32,
    near: Vector3,
    far: Vector3,
    cost: Number,
}

#[derive(Clone, Copy)]
struct Node {
    poly: PolyRef,
    position: Vector3,
    cost: Number,
    total: Number,
    parent: Option<usize>,
    via_link: Option<LinkEdge>,
    closed: bool,
}

/// Open-list key of a nonnegative total: its bits order like the number.
fn key(total: Number) -> u32 {
    total.max(Number::ZERO).to_bits()
}

/// One generation key per distinct tile, in save order.
pub(crate) fn corridor_tiles(corridor: &[PolyRef]) -> Vec<[i32; 2]> {
    let mut tiles: Vec<_> = corridor.iter().map(|p| p.tile).collect();
    tiles.sort_unstable();
    tiles.dedup();
    tiles
}

impl NavMesh {
    fn epsilon(&self) -> Number {
        self.grid.cs / n(64)
    }

    /// A polygon's nav area and nav gate.
    pub(crate) fn tags(&self, poly: PolyRef) -> (u8, Option<u16>) {
        self.loaded(poly.tile)
            .and_then(|loaded| loaded.tile.polygons.get(usize::from(poly.poly)))
            .map_or((0, None), |polygon| (polygon.area, polygon.gate))
    }

    /// Whether a search under the filter may step from one polygon into the
    /// next, and the cost a shut gate adds there.
    fn admits(&self, filter: &NavFilter, from: PolyRef, to: PolyRef) -> Option<Number> {
        let (area, gate) = self.tags(to);
        if filter.refuses(area) {
            return None;
        }
        match gate {
            Some(gate) if self.tags(from).1 != Some(gate) => match self.state().gate(gate) {
                Some(state) => filter.crosses(state.open, state.lock),
                None => Some(Number::ZERO),
            },
            _ => Some(Number::ZERO),
        }
    }

    /// Whether stepping from one polygon to the next enters the ground of a
    /// nav gate that is shut.
    fn enters_shut_gate(&self, from: PolyRef, to: PolyRef) -> bool {
        match self.tags(to).1 {
            Some(gate) if self.tags(from).1 != Some(gate) => {
                self.state().gate(gate).is_some_and(|state| !state.open)
            }
            _ => false,
        }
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
        self.path_with(start, goal, limit, SearchMode::Fine, &NavFilter::new())
    }

    /// A path under a query filter.
    pub fn path_filtered(
        &self,
        start: Vector3,
        goal: Vector3,
        limit: usize,
        filter: &NavFilter,
    ) -> Option<NavPath> {
        self.path_with(start, goal, limit, SearchMode::Fine, filter)
    }

    /// A long path under a query filter, its estimate scaled by the lowest
    /// multiplier the filter holds so it stays a lower bound.
    pub fn long_path_filtered(
        &self,
        start: Vector3,
        goal: Vector3,
        limit: usize,
        filter: &NavFilter,
    ) -> Option<NavPath> {
        self.path_with(start, goal, limit, SearchMode::Long, filter)
    }

    /// A path whose search first runs on the coarse graph of tile components
    /// from the goal backwards and uses that as its estimate, so it does not
    /// flood the mesh to get round a lake. The estimate never exceeds the
    /// search's own remaining cost, so it finds as cheap a way as
    /// [`Self::path`]. A goal within two tiles across the ground is searched
    /// as [`Self::path`] searches it.
    pub fn long_path(&self, start: Vector3, goal: Vector3, limit: usize) -> Option<NavPath> {
        self.path_with(start, goal, limit, SearchMode::Long, &NavFilter::new())
    }

    pub(crate) fn path_with(
        &self,
        start: Vector3,
        goal: Vector3,
        limit: usize,
        mode: SearchMode,
        filter: &NavFilter,
    ) -> Option<NavPath> {
        let from = self.nearest_point(start)?;
        let to = self.nearest_point(goal);
        let target = to.map_or(goal, |point| point.at);
        // A long search pays for backward traversal only where it steers: a goal more than two
        // tiles away across the ground.
        let reach = self.agent.tile_size() * Number::from_i32(2);
        let (dx, dz) = (target.x - from.at.x, target.z - from.at.z);
        let far = dx * dx + dz * dz > reach * reach;
        let coarse = if mode != SearchMode::Fine && far {
            let budget = if mode == SearchMode::Route {
                // Guidance must leave at least half the route budget for
                // advancing the corridor, even just above the graph size.
                limit / 2
            } else {
                usize::MAX
            };
            to.and_then(|to| self.coarse(to, budget, filter))
        } else {
            None
        };
        let limit = if mode == SearchMode::Route {
            limit - coarse.as_ref().map_or(0, |c| c.settled)
        } else {
            limit
        };
        let (nodes, last, outcome, visited) =
            self.search(from, to, target, limit, coarse.as_ref(), mode, filter);
        let mut corridor = Vec::new();
        let mut corridor_links = Vec::new();
        let mut at = Some(last);
        while let Some(index) = at {
            corridor.push(nodes[index].poly);
            corridor_links.push(nodes[index].via_link);
            at = nodes[index].parent;
        }
        corridor.reverse();
        corridor_links.reverse();
        let end = if outcome == PathOutcome::Complete {
            target
        } else {
            let poly = nodes[last].poly;
            let points = self.polygon(poly).unwrap_or_default();
            closest_on_polygon(&points, target)
        };
        let (mut corners, mut links) =
            self.funnel_with_links(&corridor, &corridor_links, from.at, end);
        let crossings = self.crossings(&corridor, &mut corners, &mut links);
        let generations = corridor_tiles(&corridor)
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
            cost: nodes[last].cost,
            crossings,
            links,
            filter: filter.clone(),
        })
    }

    /// Pull a corridor that may contain nav link transitions into corners.
    fn funnel_with_links(
        &self,
        corridor: &[PolyRef],
        corridor_links: &[Option<LinkEdge>],
        start: Vector3,
        end: Vector3,
    ) -> (Vec<Vector3>, Vec<LinkStep>) {
        if corridor_links.iter().all(Option::is_none) {
            return (self.funnel(corridor, start, end), Vec::new());
        }
        let mut corners = Vec::new();
        let mut links = Vec::new();
        let mut seg_start = 0usize;
        let mut cur_pos = start;
        for (i, link) in corridor_links.iter().enumerate() {
            let Some(edge) = *link else {
                continue;
            };
            let stretch = self.funnel(&corridor[seg_start..i], cur_pos, edge.near);
            if corners.is_empty() {
                if stretch.len() == 2 && stretch[0] == stretch[1] {
                    corners.push(stretch[0]);
                } else {
                    corners.extend(stretch);
                }
            } else if stretch.len() == 2 && stretch[0] == stretch[1] {
                // Already at cur_pos == edge.near.
            } else {
                corners.extend(stretch.into_iter().skip(1));
            }
            let corner = corners.len();
            corners.push(edge.far);
            links.push(LinkStep {
                link: edge.id,
                generation: edge.generation,
                kind: edge.kind,
                near: edge.near,
                far: edge.far,
                cost: edge.cost,
                corner,
                entry: i,
            });
            seg_start = i;
            cur_pos = edge.far;
        }
        let tail = self.funnel(&corridor[seg_start..], cur_pos, end);
        if !(tail.len() == 2 && tail[0] == tail[1]) {
            corners.extend(tail.into_iter().skip(1));
        }
        if corners.len() < 2 {
            corners.push(end);
        }
        (corners, links)
    }

    /// Each nav gate the corridor enters, with its gate stop where the
    /// corners cross the portal into the gate's ground. The stop of a gate
    /// shut now is put in the corners.
    fn crossings(
        &self,
        corridor: &[PolyRef],
        corners: &mut Vec<Vector3>,
        links: &mut [LinkStep],
    ) -> Vec<GateCrossing> {
        let mut out: Vec<GateCrossing> = Vec::new();
        let mut segment = 0;
        for (entry, pair) in corridor.windows(2).enumerate() {
            let (from, to) = (pair[0], pair[1]);
            let Some(gate) = self.tags(to).1 else {
                continue;
            };
            if self.tags(from).1 == Some(gate) {
                continue;
            }
            let Some((l, r)) = self.portal(from, to) else {
                continue;
            };
            let Some(state) = self.state().gate(gate) else {
                continue;
            };
            let (j, stop) = gate_stop(corners, segment, corners[segment], l, r);
            let shut = !state.open;
            let mut corner = j + 1;
            if shut {
                corners.insert(corner, stop);
                for link in links.iter_mut() {
                    if link.corner >= corner {
                        link.corner += 1;
                    }
                }
                corner += 1;
            }
            segment = corner - 1;
            out.push(GateCrossing {
                gate,
                generation: state.generation,
                stop,
                corner,
                in_corners: shut,
                entry: entry + 1,
            });
        }
        out
    }

    fn straight_heuristic_scale(&self, filter: &NavFilter, h: Number) -> Number {
        if !self.has_shortcut_link {
            return h;
        }
        let mut ratio = Number::ONE;
        for link in &self.attached_links {
            if !link.open || filter.refuses_link(link.kind) {
                continue;
            }
            let dist = (link.end.at - link.start.at).length();
            if dist > Number::ZERO {
                ratio = ratio.min(link.cost / dist);
            } else {
                ratio = Number::ZERO;
            }
        }
        h * ratio
    }

    #[expect(
        clippy::too_many_lines,
        reason = "A* search over polygon portals and nav links shares one open list and node table"
    )]
    fn search(
        &self,
        from: NavPoint,
        to: Option<NavPoint>,
        target: Vector3,
        limit: usize,
        coarse: Option<&Coarse>,
        mode: SearchMode,
        filter: &NavFilter,
    ) -> (Vec<Node>, usize, PathOutcome, usize) {
        let lowest = if self.attached_links.is_empty() {
            filter.lowest()
        } else {
            filter.lowest().min(Number::ONE)
        };
        let h = heuristic_scale() * lowest;
        let straight_h = self.straight_heuristic_scale(filter, h);
        let start_estimate = coarse.and_then(|c| c.estimate(self, from.poly, from.at));
        // Prune by the coarse graph only when it joins the start to the goal.
        let coarse = coarse.filter(|_| start_estimate.is_some());
        let start_total = match start_estimate {
            Some(est) if coarse.is_some() => est * h,
            _ => (target - from.at).length() * straight_h,
        };
        let mut nodes = vec![Node {
            poly: from.poly,
            position: from.at,
            cost: Number::ZERO,
            total: start_total,
            parent: None,
            via_link: None,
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
                // With a reachable candidate goal, continue towards the
                // best open portal. A closed polygon may be nearer to the
                // goal yet lead straight back to the same obstacle.
                if mode == SearchMode::Route && goal_poly.is_some() && coarse.is_none() {
                    best.1 = index[&poly];
                }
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
            let here = filter.multiplier(self.tags(poly).0).unwrap_or(Number::ONE);
            for (next, l, r) in found {
                if Some(next) == parent_poly {
                    continue;
                }
                let Some(gate_cost) = self.admits(filter, poly, next) else {
                    continue;
                };
                let middle = (l + r) / n(2);
                let mut cost = node.cost + (middle - node.position).length() * here;
                if gate_cost > Number::ZERO {
                    cost = cost + gate_cost;
                }
                let heuristic = if Some(next) == goal_poly {
                    let there = filter.multiplier(self.tags(next).0).unwrap_or(Number::ONE);
                    cost = cost + (target - middle).length() * there;
                    Number::ZERO
                } else if let Some(coarse) = coarse {
                    let Some(estimate) = coarse.estimate(self, next, middle) else {
                        continue;
                    };
                    estimate * h
                } else {
                    (target - middle).length() * straight_h
                };
                let total = cost + heuristic;
                if let Some(&existing) = index.get(&next) {
                    let other = nodes[existing];
                    // Route reservations count each polygon once.
                    if (mode == SearchMode::Route && other.closed) || total >= other.total {
                        continue;
                    }
                    open.remove(&(key(other.total), next));
                    nodes[existing] = Node {
                        poly: next,
                        position: middle,
                        cost,
                        total,
                        parent: Some(current),
                        via_link: None,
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
                        via_link: None,
                        closed: false,
                    });
                }
                open.insert((key(total), next));
                let distance = (target - middle).length() * h;
                if distance < best.0 {
                    best = (distance, index[&next]);
                }
            }
            if let Some(outgoing) = self.links_from.get(&poly) {
                for &(link_idx, forward) in outgoing {
                    let link = &self.attached_links[link_idx];
                    let Some(scale) = filter.link_multiplier(link.kind) else {
                        continue;
                    };
                    let (near, far, next) = if forward {
                        (link.start.at, link.end.at, link.end.poly)
                    } else {
                        (link.end.at, link.start.at, link.start.poly)
                    };
                    if Some(next) == parent_poly || next == poly {
                        continue;
                    }
                    let Some(gate_cost) = self.admits(filter, poly, next) else {
                        continue;
                    };
                    let mut cost =
                        node.cost + (near - node.position).length() * here + link.cost * scale;
                    if gate_cost > Number::ZERO {
                        cost = cost + gate_cost;
                    }
                    let heuristic = if Some(next) == goal_poly {
                        let there = filter.multiplier(self.tags(next).0).unwrap_or(Number::ONE);
                        cost = cost + (target - far).length() * there;
                        Number::ZERO
                    } else if let Some(coarse) = coarse {
                        let Some(estimate) = coarse.estimate(self, next, far) else {
                            continue;
                        };
                        estimate * h
                    } else {
                        (target - far).length() * straight_h
                    };
                    let total = cost + heuristic;
                    let via = Some(LinkEdge {
                        id: link.id,
                        kind: link.kind,
                        generation: link.generation,
                        near,
                        far,
                        cost: link.cost,
                    });
                    if let Some(&existing) = index.get(&next) {
                        let other = nodes[existing];
                        if (mode == SearchMode::Route && other.closed) || total >= other.total {
                            continue;
                        }
                        open.remove(&(key(other.total), next));
                        nodes[existing] = Node {
                            poly: next,
                            position: far,
                            cost,
                            total,
                            parent: Some(current),
                            via_link: via,
                            closed: false,
                        };
                    } else {
                        index.insert(next, nodes.len());
                        nodes.push(Node {
                            poly: next,
                            position: far,
                            cost,
                            total,
                            parent: Some(current),
                            via_link: via,
                            closed: false,
                        });
                    }
                    open.insert((key(total), next));
                    let distance = (target - far).length() * h;
                    if distance < best.0 {
                        best = (distance, index[&next]);
                    }
                }
            }
        }
        // A goal with no nearest point is never reached. Inside the built
        // tiles it is off the mesh, and a finished search knows there is no
        // way to it; only a goal beyond them is waited for.
        let beyond = to.is_none()
            && self
                .loaded(self.agent.tile_of(target.x, target.z))
                .is_none();
        if beyond {
            outcome = PathOutcome::Incomplete;
        }
        if goal_poly.is_none() || outcome == PathOutcome::NoWay {
            // A portal midpoint ranks progress during a bounded search.
            // When the goal is unreachable, even on another mesh island,
            // compare the actual ground reachable on every explored polygon.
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
    pub(crate) fn portal(&self, from: PolyRef, to: PolyRef) -> Option<(Vector3, Vector3)> {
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
        if self.gate_refuses(path).is_some() {
            return Err(Stale);
        }
        for step in &path.links {
            if self
                .state()
                .link(step.link)
                .is_none_or(|l| !l.open || l.generation != step.generation)
            {
                return Err(Stale);
            }
        }
        let corners = &path.corners;
        if corners.len() < 2 {
            return Ok(NextCorner::Arrived);
        }
        let has_links = !path.links.is_empty();
        let mut best = (Number::ZERO, 0);
        for (segment, pair) in corners.windows(2).enumerate() {
            let (_, point) = closest_on_segment(pair[0], pair[1], position);
            let distance = if has_links {
                let d = point - position;
                d.dot(d)
            } else {
                flat_distance_squared(point, position)
            };
            if segment == 0 || distance <= best.0 {
                best = (distance, segment);
            }
        }
        let mut next = best.1 + 1;
        let at_corner = |corner: Vector3| {
            flat_distance_squared(corner, position) <= reach * reach
                && (!has_links || (corner.y - position.y).abs() <= self.agent.height)
        };
        loop {
            if let Some(step) = path.links.iter().find(|s| s.corner == next) {
                let near_d = (step.near - position).dot(step.near - position);
                let far_d = (step.far - position).dot(step.far - position);
                if at_corner(step.far) && far_d < near_d {
                    if next + 1 == corners.len() {
                        return Ok(NextCorner::Arrived);
                    }
                    next += 1;
                    continue;
                }
                return Ok(NextCorner::Link {
                    link: step.link,
                    kind: step.kind,
                    near: step.near,
                    far: step.far,
                    last: next + 1 == corners.len(),
                });
            }
            if at_corner(corners[next]) {
                if next + 1 == corners.len() {
                    return Ok(NextCorner::Arrived);
                }
                next += 1;
                continue;
            }
            break;
        }
        Ok(NextCorner::Corner {
            at: corners[next],
            last: next + 1 == corners.len(),
        })
    }

    /// Usable nav links with at least one attached end within `radius` of
    /// `position`, each listed once in identity order.
    pub fn links_near(&self, position: Vector3, radius: Number) -> Vec<NearLink> {
        let r2 = radius * radius;
        let mut out = Vec::new();
        for link in &self.attached_links {
            if !link.open {
                continue;
            }
            let ds = link.start.at - position;
            let de = link.end.at - position;
            if ds.dot(ds) <= r2 || de.dot(de) <= r2 {
                out.push(NearLink {
                    id: link.id,
                    kind: link.kind,
                    start: link.start.at,
                    end: link.end.at,
                    bidirectional: link.bidirectional,
                });
            }
        }
        out
    }

    /// The first gate the path enters whose change since the path was found
    /// leaves it refusing the path's filter, as an index into its crossings.
    /// A gate that opens, or that shuts on a filter that may open it, makes
    /// no path stale.
    pub(crate) fn gate_refuses(&self, path: &NavPath) -> Option<usize> {
        path.crossings
            .iter()
            .position(|crossing| match self.state().gate(crossing.gate) {
                Some(state) if state.generation == crossing.generation => false,
                Some(state) => path.filter.crosses(state.open, state.lock).is_none(),
                None => true,
            })
    }

    /// A point on the mesh within `radius` across the ground of `place`,
    /// reachable from it under the filter without leaving that circle, chosen
    /// by a keyed random draw so the same key gives the same point. None when
    /// `place` has no nearest point.
    pub fn random_point(
        &self,
        place: Vector3,
        radius: Number,
        filter: &NavFilter,
        key: u64,
    ) -> Option<NavPoint> {
        let from = self.nearest_point(place)?;
        let near = |a: Vector3, b: Vector3| {
            let (_, point) = closest_on_segment(a, b, place);
            flat_distance_squared(point, place) <= radius * radius
        };
        let mut seen = BTreeSet::from([from.poly]);
        let mut queue = vec![from.poly];
        while let Some(poly) = queue.pop() {
            self.neighbors(poly, |next, l, r| {
                if !seen.contains(&next) && near(l, r) && self.admits(filter, poly, next).is_some()
                {
                    seen.insert(next);
                    queue.push(next);
                }
            });
        }
        // Each reached polygon weighted by its area on the ground.
        let polygons: Vec<(PolyRef, Vec<Vector3>, Number)> = seen
            .into_iter()
            .filter_map(|poly| {
                let points = self.polygon(poly)?;
                let area = (1..points.len().saturating_sub(1))
                    .map(|i| cross2(points[0], points[i], points[i + 1]).abs())
                    .fold(Number::ZERO, |sum, a| sum + a);
                Some((poly, points, area))
            })
            .collect();
        let total = polygons
            .iter()
            .fold(Number::ZERO, |sum, (_, _, area)| sum + *area);
        let draw = |stream: u32| thrum_core::profile::folded_random(key, 0, 0, stream);
        let mut chosen = 0;
        for attempt in 0..16u32 {
            let mut pick = draw(attempt * 4) * total;
            chosen = polygons.len() - 1;
            for (index, (_, _, area)) in polygons.iter().enumerate() {
                if pick < *area {
                    chosen = index;
                    break;
                }
                pick = pick - *area;
            }
            let (poly, points, area) = &polygons[chosen];
            let mut pick = draw(attempt * 4 + 1) * *area;
            let mut triangle = points.len().saturating_sub(3);
            for i in 1..points.len().saturating_sub(1) {
                let part = cross2(points[0], points[i], points[i + 1]).abs();
                if pick < part {
                    triangle = i - 1;
                    break;
                }
                pick = pick - part;
            }
            let (a, b, c) = (points[0], points[triangle + 1], points[triangle + 2]);
            let (mut u, mut v) = (draw(attempt * 4 + 2), draw(attempt * 4 + 3));
            if u + v > Number::ONE {
                (u, v) = (Number::ONE - u, Number::ONE - v);
            }
            let at = a + (b - a) * u + (c - a) * v;
            if flat_distance_squared(at, place) <= radius * radius {
                let (area, gate) = self.tags(*poly);
                return Some(NavPoint {
                    at,
                    poly: *poly,
                    area,
                    gate,
                });
            }
        }
        // Every draw fell outside the circle: the chosen polygon's point
        // nearest the place, which a polygon reached inside the circle has.
        let (poly, points, _) = &polygons[chosen];
        let at = closest_on_polygon(points, place);
        let (area, gate) = self.tags(*poly);
        Some(NavPoint {
            at,
            poly: *poly,
            area,
            gate,
        })
    }

    /// Whether the mesh joins the two positions' nearest points.
    pub fn reachable(&self, a: Vector3, b: Vector3) -> bool {
        self.reachable_filtered(a, b, &NavFilter::new())
    }

    /// Whether the mesh joins the two positions' nearest points under a filter.
    pub fn reachable_filtered(&self, a: Vector3, b: Vector3, filter: &NavFilter) -> bool {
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
                if self.admits(filter, poly, next).is_some() && seen.insert(next) {
                    queue.push(next);
                }
            });
            if let Some(outgoing) = self.links_from.get(&poly) {
                for &(link_idx, forward) in outgoing {
                    let link = &self.attached_links[link_idx];
                    if filter.link_multiplier(link.kind).is_none() {
                        continue;
                    }
                    let next = if forward {
                        link.end.poly
                    } else {
                        link.start.poly
                    };
                    if self.admits(filter, poly, next).is_some() && seen.insert(next) {
                        queue.push(next);
                    }
                }
            }
        }
        false
    }

    /// Whether a walker can go straight from one position's nearest point to
    /// the other's without leaving the mesh.
    pub fn straight_walk(&self, a: Vector3, b: Vector3) -> bool {
        self.straight_walk_filtered(a, b, &NavFilter::new())
    }

    /// Whether a walker can go straight between two positions' nearest
    /// points without leaving the mesh or crossing what the filter refuses.
    pub fn straight_walk_filtered(&self, a: Vector3, b: Vector3, filter: &NavFilter) -> bool {
        self.straight_walk_with(a, b, filter, false)
    }

    /// Whether a walker can go straight between two positions' nearest
    /// points under the filter without entering the ground of a shut nav
    /// gate: a gate the filter may open still has to be stopped at, so a
    /// straight walk never passes it.
    pub(crate) fn straight_walk_unstopped(
        &self,
        a: Vector3,
        b: Vector3,
        filter: &NavFilter,
    ) -> bool {
        self.straight_walk_with(a, b, filter, true)
    }

    fn straight_walk_with(
        &self,
        a: Vector3,
        b: Vector3,
        filter: &NavFilter,
        stop_at_shut: bool,
    ) -> bool {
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
                if seen.contains(&next)
                    || self.admits(filter, poly, next).is_none()
                    || (stop_at_shut && self.enters_shut_gate(poly, next))
                {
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

/// The first stretch crossing the entry portal, or the projection used
/// when rounding leaves no intersection. A prior shut gate may shorten
/// the first stretch without changing its end.
pub(crate) fn gate_stop(
    corners: &[Vector3],
    segment: usize,
    start: Vector3,
    l: Vector3,
    r: Vector3,
) -> (usize, Vector3) {
    let mut from = start;
    for (j, &to) in corners.iter().enumerate().skip(segment + 1) {
        if let Some(point) = crossing_point(from, to, l, r) {
            return (j - 1, point);
        }
        from = to;
    }
    let (_, point) = closest_on_segment(start, corners[segment + 1], (l + r) / n(2));
    (segment, point)
}

/// Where the stretch from `a` to `b` crosses the portal from `l` to `r` on
/// the ground, lifted onto the stretch, if it does.
fn crossing_point(a: Vector3, b: Vector3, l: Vector3, r: Vector3) -> Option<Vector3> {
    let (dx, dz) = (b.x - a.x, b.z - a.z);
    let (ex, ez) = (r.x - l.x, r.z - l.z);
    let denominator = dx * ez - dz * ex;
    if denominator == Number::ZERO {
        return None;
    }
    let (fx, fz) = (l.x - a.x, l.z - a.z);
    let t = (fx * ez - fz * ex) / denominator;
    let u = (fx * dz - fz * dx) / denominator;
    let slack = n(1) / n(1 << 10);
    let inside = |v: Number| v >= -slack && v <= Number::ONE + slack;
    (inside(t) && inside(u)).then(|| a + (b - a) * t.clamp(Number::ZERO, Number::ONE))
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
