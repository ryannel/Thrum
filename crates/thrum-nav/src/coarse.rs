//! Mechanism 5's long paths. Each tile records which of its polygons its
//! inner edges join into components. Those components and the portals that
//! cross tile edges between them are a coarse graph of the whole built mesh.
//!
//! A coarse node is one portal across a tile edge, at its midpoint, which is
//! the point the fine search itself measures through. Within a component, two
//! nodes are joined at their straight distance, which no walk through the
//! component's portal midpoints can beat. So a search backwards from the goal
//! over the coarse graph gives each component a cost to the goal that never
//! exceeds the fine search's own, and the fine search, guided by it, goes
//! round a lake without flooding the near shore and still finds the cheapest way.

use std::collections::{BTreeMap, BTreeSet};

use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::{NavMesh, NavPoint, NavTile, PolyRef};

/// Label polygons by the component their inner edges join them into.
pub(crate) fn components(tile: &NavTile) -> Vec<u16> {
    let mut label = vec![u16::MAX; tile.polygons.len()];
    let mut next = 0u16;
    for start in 0..tile.polygons.len() {
        if label[start] != u16::MAX {
            continue;
        }
        label[start] = next;
        let mut stack = vec![start];
        while let Some(index) = stack.pop() {
            let polygon = &tile.polygons[index];
            for edge in 0..usize::from(polygon.count) {
                if let Some(other) = polygon.inner_neighbor(edge) {
                    let other = usize::from(other);
                    if other < label.len() && label[other] == u16::MAX {
                        label[other] = next;
                        stack.push(other);
                    }
                }
            }
        }
        next = next.saturating_add(1);
    }
    label
}

type Component = ([i32; 2], u16);

/// Lower bounds of the fine search's cost from each coarse node to the goal.
pub(crate) struct Coarse {
    goal: Vector3,
    goal_component: Component,
    /// Each component's portals across tile edges, as node indices.
    incident: BTreeMap<Component, Vec<usize>>,
    middles: Vec<Vector3>,
    to_goal: Vec<Option<Number>>,
    /// Coarse nodes settled, for the search's counts.
    pub(crate) settled: usize,
}

/// Order key of a nonnegative number.
fn key(value: Number) -> u32 {
    value.max(Number::ZERO).to_bits()
}

const OFFSETS: [[i32; 2]; 4] = [[-1, 0], [0, 1], [1, 0], [0, -1]];

impl NavMesh {
    fn component_of(&self, poly: PolyRef) -> Option<Component> {
        let loaded = self.loaded(poly.tile)?;
        Some((poly.tile, *loaded.component.get(usize::from(poly.poly))?))
    }

    /// Search the coarse graph backwards from the goal.
    pub(crate) fn coarse(&self, goal: NavPoint, budget: usize) -> Option<Coarse> {
        let goal_component = self.component_of(goal.poly)?;
        let mut middles = Vec::new();
        let mut ends: Vec<[Component; 2]> = Vec::new();
        let mut incident: BTreeMap<Component, Vec<usize>> = BTreeMap::new();
        // Each portal across a tile edge once, from the tile on its -x or -z side.
        for tile in self.tiles() {
            let coord = tile.coord;
            let Some(here) = self.loaded(coord) else {
                continue;
            };
            for side in [1usize, 2] {
                let offset = OFFSETS[side];
                let beyond = [coord[0] + offset[0], coord[1] + offset[1]];
                let Some(there) = self.loaded(beyond) else {
                    continue;
                };
                for mine in &here.sides[side] {
                    let polygon = &here.tile.polygons[usize::from(mine.poly)];
                    let count = usize::from(polygon.count);
                    let e = usize::from(mine.edge);
                    let va = here.world[usize::from(polygon.vertices[e])];
                    let vb = here.world[usize::from(polygon.vertices[(e + 1) % count])];
                    for theirs in &there.sides[(side + 2) % 4] {
                        let Some((t0, t1)) = self.overlap(*mine, *theirs) else {
                            continue;
                        };
                        let a = va + (vb - va) * t0;
                        let b = va + (vb - va) * t1;
                        // A partial backward traversal cannot safely prune
                        // the fine search. If the full graph might consume
                        // the limit, use the whole limit for polygons.
                        if middles.len() + 1 >= budget {
                            return None;
                        }
                        let node = middles.len();
                        middles.push((a + b) / crate::n(2));
                        let pair = [
                            (coord, here.component[usize::from(mine.poly)]),
                            (beyond, there.component[usize::from(theirs.poly)]),
                        ];
                        ends.push(pair);
                        for component in pair {
                            incident.entry(component).or_default().push(node);
                        }
                    }
                }
            }
        }
        let mut to_goal: Vec<Option<Number>> = vec![None; middles.len()];
        let mut open: BTreeSet<(u32, usize)> = BTreeSet::new();
        for &node in incident.get(&goal_component).map_or(&[][..], Vec::as_slice) {
            let cost = (middles[node] - goal.at).length();
            to_goal[node] = Some(cost);
            open.insert((key(cost), node));
        }
        let mut settled = 0;
        while let Some((_, node)) = open.pop_first() {
            settled += 1;
            let cost = to_goal[node].unwrap_or(Number::ZERO);
            for component in ends[node] {
                for &other in incident.get(&component).map_or(&[][..], Vec::as_slice) {
                    if other == node {
                        continue;
                    }
                    let value = cost + (middles[other] - middles[node]).length();
                    if to_goal[other].is_none_or(|old| value < old) {
                        if let Some(old) = to_goal[other] {
                            open.remove(&(key(old), other));
                        }
                        to_goal[other] = Some(value);
                        open.insert((key(value), other));
                    }
                }
            }
        }
        Some(Coarse {
            goal: goal.at,
            goal_component,
            incident,
            middles,
            to_goal,
            settled,
        })
    }
}

impl Coarse {
    /// A lower bound of the fine search's cost from a point on a polygon to
    /// the goal, or none when the coarse graph joins the polygon's component
    /// to nothing that reaches the goal.
    pub(crate) fn estimate(&self, mesh: &NavMesh, poly: PolyRef, at: Vector3) -> Option<Number> {
        let straight = (at - self.goal).length();
        let component = mesh.component_of(poly)?;
        if component == self.goal_component {
            return Some(straight);
        }
        let mut bound: Option<Number> = None;
        for &node in self.incident.get(&component)? {
            if let Some(rest) = self.to_goal[node] {
                let value = (self.middles[node] - at).length() + rest;
                bound = Some(bound.map_or(value, |b: Number| b.min(value)));
            }
        }
        bound.map(|b| b.max(straight))
    }
}
