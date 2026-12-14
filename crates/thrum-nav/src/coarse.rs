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
type Order = (Edge, usize);

struct Portal {
    order: Order,
    middle: Vector3,
    ends: [Component; 2],
}

#[derive(Default)]
pub(crate) struct Graph {
    edges: BTreeMap<Edge, Vec<usize>>,
    incident: BTreeMap<Component, Vec<usize>>,
    // Private storage indices can vary with activation order. Only Portal::order
    // breaks ties. Recycle slots so streaming does not grow the graph forever.
    portals: Vec<Portal>,
    free: Vec<usize>,
}

impl Graph {
    fn attach(&mut self, edge: Edge, portals: Vec<Portal>) {
        let mut ids = Vec::with_capacity(portals.len());
        for portal in portals {
            let id = self.free.pop().unwrap_or(self.portals.len());
            for end in portal.ends {
                self.incident.entry(end).or_default().push(id);
            }
            if id == self.portals.len() {
                self.portals.push(portal);
            } else {
                self.portals[id] = portal;
            }
            ids.push(id);
        }
        // Remember empty joins too, including when both tiles activate together.
        self.edges.insert(edge, ids);
    }

    pub(crate) fn detach(&mut self, coord: [i32; 2]) {
        for (edge, _) in borders(coord) {
            if let Some(ids) = self.edges.remove(&edge) {
                for id in ids {
                    for end in self.portals[id].ends {
                        if let Some(nodes) = self.incident.get_mut(&end) {
                            nodes.retain(|&other| other != id);
                            if nodes.is_empty() {
                                self.incident.remove(&end);
                            }
                        }
                    }
                    self.free.push(id);
                }
            }
        }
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

// Allocate only pages reached by this search, even if a large disconnected
// part of the level is resident. Nearby portals usually share a page.
const PAGE: usize = 64;

#[derive(Default)]
struct Distances(BTreeMap<usize, Box<[Option<Number>; PAGE]>>);

impl Distances {
    fn get(&self, id: usize) -> Option<Number> {
        self.0.get(&(id / PAGE))?[id % PAGE]
    }

    fn set(&mut self, id: usize, cost: Number) {
        let page = self
            .0
            .entry(id / PAGE)
            .or_insert_with(|| Box::new([None; PAGE]));
        page[id % PAGE] = Some(cost);
    }
}

pub(crate) struct Coarse {
    goal: Vector3,
    goal_component: Component,
    to_goal: Distances,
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
                        order: (edge, portals.len()),
                        middle: (a + b) / crate::n(2),
                        ends: pair,
                    });
                }
            }
            self.joined_edges += 1;
            self.graph.attach(edge, portals);
        }
    }

    /// Search the coarse graph backwards from the goal.
    pub(crate) fn coarse(&self, goal: NavPoint, budget: usize) -> Option<Coarse> {
        let graph = &self.graph;
        // A partial traversal cannot safely prune the fine search.
        if graph.portals.len() - graph.free.len() > budget {
            return None;
        }
        let goal_component = self.component_of(goal.poly)?;
        let mut to_goal = Distances::default();
        let mut open = BTreeSet::new();
        for &node in graph.incident.get(&goal_component).into_iter().flatten() {
            let cost = (graph.portals[node].middle - goal.at).length();
            to_goal.set(node, cost);
            open.insert((key(cost), graph.portals[node].order, node));
        }
        let mut settled = 0;
        while let Some((_, _, node)) = open.pop_first() {
            settled += 1;
            let cost = to_goal.get(node).unwrap_or(Number::ZERO);
            let portal = &graph.portals[node];
            for component in portal.ends {
                for &other in &graph.incident[&component] {
                    if other == node {
                        continue;
                    }
                    let value = cost + (graph.portals[other].middle - portal.middle).length();
                    let old = to_goal.get(other);
                    if old.is_none_or(|previous| value < previous) {
                        if let Some(old) = old {
                            open.remove(&(key(old), graph.portals[other].order, other));
                        }
                        to_goal.set(other, value);
                        open.insert((key(value), graph.portals[other].order, other));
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
            if let Some(rest) = self.to_goal.get(node) {
                let value = (mesh.graph.portals[node].middle - at).length() + rest;
                bound = Some(bound.map_or(value, |b: Number| b.min(value)));
            }
        }
        bound.map(|b| b.max(straight))
    }
}
