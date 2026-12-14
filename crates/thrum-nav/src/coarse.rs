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

// The same tie order as a fresh scan in tile, side and portal order.
type Edge = ([i32; 2], usize);
type Node = (Edge, usize);

struct Portal {
    middle: Vector3,
    ends: [Component; 2],
}

#[derive(Default)]
pub(crate) struct Graph {
    edges: BTreeMap<Edge, Vec<Portal>>,
    incident: BTreeMap<Component, BTreeSet<Node>>,
    count: usize,
}

impl Graph {
    pub(crate) fn detach(&mut self, coord: [i32; 2]) {
        for (edge, _) in borders(coord) {
            if let Some(portals) = self.edges.remove(&edge) {
                self.count -= portals.len();
                for (index, portal) in portals.iter().enumerate() {
                    for end in portal.ends {
                        if let Some(nodes) = self.incident.get_mut(&end) {
                            nodes.remove(&(edge, index));
                            if nodes.is_empty() {
                                self.incident.remove(&end);
                            }
                        }
                    }
                }
            }
        }
    }

    fn portal(&self, (edge, index): Node) -> &Portal {
        &self.edges[&edge][index]
    }
}

/// Canonical origin and positive side, then the opposite tile.
fn borders([x, z]: [i32; 2]) -> [(Edge, [i32; 2]); 4] {
    [
        (([x, z], 1), [x, z + 1]),
        (([x, z], 2), [x + 1, z]),
        (([x, z - 1], 1), [x, z]),
        (([x - 1, z], 2), [x, z]),
    ]
}

/// Only searches reaching a node pay for its distance.
pub(crate) struct Coarse {
    goal: Vector3,
    goal_component: Component,
    to_goal: BTreeMap<Node, Number>,
    /// Coarse nodes settled, for the search's counts.
    pub(crate) settled: usize,
}

/// Order key of a nonnegative number.
fn key(value: Number) -> u32 {
    value.max(Number::ZERO).to_bits()
}

impl NavMesh {
    fn component_of(&self, poly: PolyRef) -> Option<Component> {
        let loaded = self.loaded(poly.tile)?;
        Some((poly.tile, *loaded.component.get(usize::from(poly.poly))?))
    }

    /// Tile edges whose coarse joins this mesh has computed since creation.
    pub fn coarse_edges_worked(&self) -> u64 {
        self.joined_edges
    }

    pub(crate) fn join_tile(&mut self, tile: [i32; 2]) {
        for (edge @ (coord, side), beyond) in borders(tile) {
            if self.graph.edges.contains_key(&edge) {
                continue;
            }
            let (Some(here), Some(there)) = (self.loaded(coord), self.loaded(beyond)) else {
                continue;
            };
            let mut portals = Vec::new();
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
                    let pair = [
                        (coord, here.component[usize::from(mine.poly)]),
                        (beyond, there.component[usize::from(theirs.poly)]),
                    ];
                    portals.push(Portal {
                        middle: (a + b) / crate::n(2),
                        ends: pair,
                    });
                }
            }
            self.joined_edges += 1;
            for (index, portal) in portals.iter().enumerate() {
                for end in portal.ends {
                    self.graph
                        .incident
                        .entry(end)
                        .or_default()
                        .insert((edge, index));
                }
            }
            self.graph.count += portals.len();
            // Remember empty joins too, including when both tiles activate together.
            self.graph.edges.insert(edge, portals);
        }
    }

    /// Search the coarse graph backwards from the goal.
    pub(crate) fn coarse(&self, goal: NavPoint, budget: usize) -> Option<Coarse> {
        let graph = &self.graph;
        // A partial traversal cannot safely prune the fine search.
        if graph.count > budget {
            return None;
        }
        let goal_component = self.component_of(goal.poly)?;
        let mut to_goal = BTreeMap::new();
        let mut open = BTreeSet::new();
        for &node in graph.incident.get(&goal_component).into_iter().flatten() {
            let cost = (graph.portal(node).middle - goal.at).length();
            to_goal.insert(node, cost);
            open.insert((key(cost), node));
        }
        let mut settled = 0;
        while let Some((_, node)) = open.pop_first() {
            settled += 1;
            let cost = to_goal[&node];
            let portal = graph.portal(node);
            for component in portal.ends {
                for &other in &graph.incident[&component] {
                    if other == node {
                        continue;
                    }
                    let value = cost + (graph.portal(other).middle - portal.middle).length();
                    if to_goal.get(&other).copied().is_none_or(|old| value < old) {
                        if let Some(old) = to_goal.get(&other).copied() {
                            open.remove(&(key(old), other));
                        }
                        to_goal.insert(other, value);
                        open.insert((key(value), other));
                    }
                }
            }
        }
        Some(Coarse {
            goal: goal.at,
            goal_component,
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
        for &node in mesh.graph.incident.get(&component)? {
            if let Some(&rest) = self.to_goal.get(&node) {
                let value = (mesh.graph.portal(node).middle - at).length() + rest;
                bound = Some(bound.map_or(value, |b: Number| b.min(value)));
            }
        }
        bound.map(|b| b.max(straight))
    }
}
