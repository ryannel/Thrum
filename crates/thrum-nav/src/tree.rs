//! One goal's ways: a tree grown from the goal over the ground, shared by all who go there.

use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::{
    PolyRef,
    ground::{Ground, Spot},
    query::{closest_on_segment, cross2, flat_distance_squared},
    table::Table,
};

/// A polygon whose way to the goal is known.
#[derive(Clone, Copy, Debug)]
struct Node {
    poly: PolyRef,
    /// The node one step nearer the goal. The goal's own polygon is the first and names itself.
    toward: u32,
    /// The gap to walk through into that node, from its left end to its right going there.
    gap: [Vector3; 2],
    /// Where the way here crosses the gap, and how far it is from there to the goal.
    at: Vector3,
    distance: Number,
}

/// A gap found and not yet taken, nearest the goal first.
#[derive(Clone, Copy, Debug)]
struct Open(Node);

impl Open {
    /// Distances are never negative, so their bits order as they do. Equal ones go by polygon.
    fn key(&self) -> (u32, PolyRef, u32) {
        (self.0.distance.to_bits(), self.0.poly, self.0.toward)
    }
}

/// The ways from everywhere near a goal to it, as far out as anybody has asked.
#[derive(Clone, Default, Debug)]
pub struct Tree {
    nodes: Vec<Node>,
    at: Table<PolyRef>,
    /// A binary heap.
    open: Vec<Open>,
}

/// Where to walk next on the way to a goal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lead {
    /// The next corner, or the goal itself.
    pub corner: Vector3,
    /// The corner after it, unless `corner` is the goal.
    pub after: Option<Vector3>,
}

impl Tree {
    /// The beginning of a tree: its goal's polygon, not yet settled.
    pub fn new(ground: &Ground, goal: PolyRef) -> Self {
        let mut tree = Self::default();
        if let Some(at) = ground.middle(goal) {
            tree.push(Open(Node {
                poly: goal,
                toward: 0,
                gap: [at; 2],
                at,
                distance: Number::ZERO,
            }));
        }
        tree
    }

    /// How many polygons are settled. The same number on the same ground is the same tree.
    pub fn settled(&self) -> u32 {
        u32::try_from(self.nodes.len()).unwrap_or(u32::MAX)
    }

    /// Whether the way from a polygon is known.
    pub fn has(&self, poly: PolyRef) -> bool {
        self.at.get(poly).is_some()
    }

    /// Whether a polygon of these sorted tiles is in the tree.
    pub fn touches(&self, tiles: &[[i32; 2]]) -> bool {
        self.nodes
            .iter()
            .any(|node| tiles.binary_search(&node.poly.tile).is_ok())
    }

    /// Settle one more polygon. False once everything joined to the goal is settled.
    pub fn grow(&mut self, ground: &Ground) -> bool {
        while let Some(Open(node)) = self.pop() {
            if self.at.get(node.poly).is_some() {
                continue;
            }
            let index = self.nodes.len();
            self.at.put(node.poly, index);
            self.nodes.push(node);
            let edges = ground.part(node.poly.tile);
            let edges = edges.map_or(&[][..], |part| part.edges(usize::from(node.poly.poly)));
            for edge in edges {
                let Some(next) = Ground::past(node.poly.tile, edge.to) else {
                    continue;
                };
                if self.at.get(next).is_some() || !ground.has(next) {
                    continue;
                }
                let (_, at) = closest_on_segment(edge.a, edge.b, node.at);
                self.push(Open(Node {
                    poly: next,
                    toward: u32::try_from(index).unwrap_or(u32::MAX),
                    // The edge has the node on its left, so whoever comes in has `a` on his left.
                    gap: [edge.a, edge.b],
                    at,
                    distance: node.distance + (at - node.at).length(),
                }));
            }
            return true;
        }
        false
    }

    /// Grow until a polygon is in the tree, by at most `most` polygons, which is counted down.
    pub fn grow_to(&mut self, ground: &Ground, poly: PolyRef, most: &mut u32) -> bool {
        while !self.has(poly) {
            if *most == 0 || !self.grow(ground) {
                return false;
            }
            *most -= 1;
        }
        true
    }

    fn push(&mut self, entry: Open) {
        self.open.push(entry);
        let mut at = self.open.len() - 1;
        while at > 0 {
            let above = (at - 1) / 2;
            if self.open[above].key() <= self.open[at].key() {
                break;
            }
            self.open.swap(above, at);
            at = above;
        }
    }

    fn pop(&mut self) -> Option<Open> {
        let last = self.open.len().checked_sub(1)?;
        self.open.swap(0, last);
        let first = self.open.pop();
        let mut at = 0;
        loop {
            let mut least = at;
            for below in [2 * at + 1, 2 * at + 2] {
                if below < self.open.len() && self.open[below].key() < self.open[least].key() {
                    least = below;
                }
            }
            if least == at {
                return first;
            }
            self.open.swap(at, least);
            at = least;
        }
    }

    /// The gaps on the way from a node to the goal.
    fn gaps(&self, from: usize) -> impl Iterator<Item = [Vector3; 2]> + '_ {
        let mut at = from;
        std::iter::from_fn(move || {
            let node = self.nodes.get(at)?;
            if at == 0 {
                return None;
            }
            at = node.toward as usize;
            Some(node.gap)
        })
    }

    /// The gap to leave a polygon by and the node beyond it, for somebody at a spot of his own in it.
    /// The tree knows the best gap for one who stood where the way comes in, which is not the best
    /// for everybody. Only nodes settled before this one are asked, whose ways never lead back here.
    fn leave(&self, ground: &Ground, from: Spot) -> Option<(usize, Option<[Vector3; 2]>)> {
        let here = self.at.get(from.poly)?;
        if here == 0 {
            return Some((0, None));
        }
        let own = &self.nodes[here];
        let mut best = (own.toward as usize, own.gap);
        let mut least: Option<Number> = None;
        let part = ground.part(from.poly.tile)?;
        for edge in part.edges(usize::from(from.poly.poly)) {
            let next = Ground::past(from.poly.tile, edge.to).and_then(|next| self.at.get(next));
            let Some(next) = next.filter(|&next| next < here) else {
                continue;
            };
            let node = &self.nodes[next];
            let at = through(from.at, node.at, [edge.a, edge.b]);
            let length = (at - from.at).length() + (node.at - at).length() + node.distance;
            if least.is_none_or(|least| length < least) {
                least = Some(length);
                // The edge has this polygon on its left, so going out `b` is on the left.
                best = (next, [edge.b, edge.a]);
            }
        }
        Some((best.0, Some(best.1)))
    }

    /// The next two corners for somebody at a spot in the tree who goes to a place in the goal's
    /// polygon.
    pub fn lead(&self, ground: &Ground, from: Spot, goal: Vector3) -> Option<Lead> {
        let start = self.leave(ground, from)?;
        let mut corners = [goal; 2];
        let mut found = 0;
        self.pull(start, from.at, goal, |corner| {
            corners[found] = corner;
            found += 1;
            found < 2
        });
        Some(Lead {
            corner: corners[0],
            after: (found == 2).then_some(corners[1]),
        })
    }

    /// How far it is to walk from a spot in the tree to a place in the goal's polygon.
    pub fn walk(&self, ground: &Ground, from: Spot, goal: Vector3) -> Option<Number> {
        let corners = self.corners(ground, from, goal)?;
        Some(
            corners
                .windows(2)
                .fold(Number::ZERO, |sum, pair| sum + (pair[1] - pair[0]).length()),
        )
    }

    /// The way from a spot in the tree to a place in the goal's polygon: where it begins, each corner
    /// it turns at and where it ends.
    pub fn corners(&self, ground: &Ground, from: Spot, goal: Vector3) -> Option<Vec<Vector3>> {
        let start = self.leave(ground, from)?;
        let mut corners = vec![from.at];
        self.pull(start, from.at, goal, |corner| {
            corners.push(corner);
            true
        });
        Some(corners)
    }

    /// Pull a string tight along the gaps and give the corners it turns at and then the goal, until
    /// `corner` says that is enough.
    fn pull(
        &self,
        (start, gap): (usize, Option<[Vector3; 2]>),
        from: Vector3,
        goal: Vector3,
        mut corner: impl FnMut(Vector3) -> bool,
    ) {
        let same = |a: Vector3, b: Vector3| {
            flat_distance_squared(a, b) <= Number::literal(1.0 / 1_048_576.0)
        };
        // Only as many gaps are read as the corners asked for need.
        let mut rest = gap.into_iter().chain(self.gaps(start)).chain([[goal; 2]]);
        let mut gaps: Vec<[Vector3; 2]> = Vec::new();
        let mut apex = from;
        let [mut left, mut right] = [apex; 2];
        let (mut left_at, mut right_at) = (0, 0);
        let mut i = 0;
        loop {
            let [l, r] = if let Some(&gap) = gaps.get(i) {
                gap
            } else if let Some(gap) = rest.next() {
                gaps.push(gap);
                gap
            } else {
                break;
            };
            if cross2(apex, right, r) >= Number::ZERO {
                if same(apex, right) || cross2(apex, left, r) <= Number::ZERO {
                    right = r;
                    right_at = i;
                } else {
                    if !same(apex, left) && !corner(left) {
                        return;
                    }
                    apex = left;
                    (right, right_at) = (apex, left_at);
                    i = left_at + 1;
                    continue;
                }
            }
            if cross2(apex, left, l) <= Number::ZERO {
                if same(apex, left) || cross2(apex, right, l) >= Number::ZERO {
                    left = l;
                    left_at = i;
                } else {
                    if !same(apex, right) && !corner(right) {
                        return;
                    }
                    apex = right;
                    (left, left_at) = (apex, right_at);
                    i = right_at + 1;
                    continue;
                }
            }
            i += 1;
        }
        corner(goal);
    }
}

/// Where somebody going from one point to another crosses a gap, or the end of it he passes nearest.
fn through(from: Vector3, to: Vector3, [a, b]: [Vector3; 2]) -> Vector3 {
    let [near, far] = [cross2(a, b, from), cross2(a, b, to)];
    let apart = near - far;
    if apart.abs() <= Number::literal(1.0 / 1_048_576.0) {
        return closest_on_segment(a, b, from).1;
    }
    let at = from + (to - from) * (near / apart).clamp(Number::ZERO, Number::ONE);
    closest_on_segment(a, b, at).1
}
