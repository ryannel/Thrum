//! One goal's ways: a tree grown from the goal over the ground, shared by all who go there.

use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::{
    PolyRef,
    ground::{Ground, Spot},
    query::{closest_on_segment, cross2, flat_distance_squared},
    table::Table,
};

/// A way out of a polygon to the goal, through one of its sides. A polygon has every way that is the
/// best for somebody in it, so that across open ground the ways are straight.
#[derive(Clone, Copy, Debug)]
struct Node {
    poly: PolyRef,
    /// The node one step nearer the goal. The goal's own polygon is the first and names itself.
    toward: u32,
    /// The gap to walk through into that node, from its left end to its right going there.
    gap: [Vector3; 2],
    /// The part of the gap that has a straight line to the way's next corner.
    seen: [Vector3; 2],
    /// The corners of walls that hide the rest of the gap from it, on either side. Whoever stands
    /// where they hide it goes by them.
    walls: [Vector3; 2],
    /// The next corner, the one after it unless this is the goal, and how far it is from there.
    corner: Vector3,
    after: Option<Vector3>,
    beyond: Number,
    /// How far it is to the goal from the nearest point of the gap.
    distance: Number,
    /// Another way out of the same polygon.
    other: u32,
}

/// No node.
const NONE: u32 = u32::MAX;
/// The most ways that are kept out of one polygon.
const WAYS: usize = 8;

impl Node {
    /// The corner that hides the next one from a place in the polygon.
    fn hides(&self, at: Vector3) -> Option<Vector3> {
        if cross2(self.corner, self.seen[0], at) < Number::ZERO {
            Some(self.walls[0])
        } else if cross2(self.corner, self.seen[1], at) > Number::ZERO {
            Some(self.walls[1])
        } else {
            None
        }
    }

    /// How far it is to the goal this way from a place in the polygon.
    fn from(&self, at: Vector3) -> Number {
        let to = |from: Vector3| (self.corner - from).length() + self.beyond;
        self.hides(at)
            .map_or_else(|| to(at), |wall| (wall - at).length() + to(wall))
    }

    /// The way on through this node into it from the polygon past one of its sides. The polygon has
    /// `a` to `b` on its left.
    fn past(&self, index: usize, poly: PolyRef, [a, b]: [Vector3; 2]) -> Self {
        let mut node = Self {
            poly,
            toward: u32::try_from(index).unwrap_or(NONE),
            // The edge has the node on its left, so whoever comes in has `a` on his left.
            gap: [a, b],
            seen: [a, b],
            walls: [a, b],
            other: NONE,
            ..*self
        };
        if index > 0 {
            if node.hidden(0, self.seen[0], self.walls[0]) {
                node.turn(self.walls[0]);
                // From there he looks through the gap too, and may have to go round its end.
                if node.hidden(0, self.gap[0], self.gap[0]) {
                    node.turn(self.gap[0]);
                }
            } else if node.hidden(1, self.seen[1], self.walls[1]) {
                node.turn(self.walls[1]);
                if node.hidden(1, self.gap[1], self.gap[1]) {
                    node.turn(self.gap[1]);
                }
            }
        }
        let (_, near) = closest_on_segment(node.seen[0], node.seen[1], node.corner);
        node.distance = node.beyond + (near - node.corner).length();
        node
    }

    /// Whether the line from the corner past `end` hides the whole gap on one side of it. When it hides
    /// some, that is no longer seen, for `wall`.
    fn hidden(&mut self, side: usize, end: Vector3, wall: Vector3) -> bool {
        // How far the ends of what is seen are on the open side of the line.
        let open = self.seen.map(|at| {
            let left = cross2(self.corner, end, at);
            if side == 0 { left } else { -left }
        });
        if open[1 - side] < Number::ZERO {
            return true;
        }
        if open[side] < Number::ZERO {
            let [from, to] = [self.seen[side], self.seen[1 - side]];
            self.seen[side] = from + (to - from) * (open[side] / (open[side] - open[1 - side]));
            self.walls[side] = wall;
        }
        false
    }

    /// Go round a wall that hides the whole gap from the corner.
    fn turn(&mut self, wall: Vector3) {
        self.beyond = self.beyond + (wall - self.corner).length();
        self.after = Some(self.corner);
        self.corner = wall;
        (self.seen, self.walls) = (self.gap, self.gap);
    }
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
    /// The first way found out of each polygon, which is the nearest.
    at: Table<PolyRef>,
    /// A binary heap.
    open: Vec<Open>,
    /// How far apart two places in one polygon can be.
    across: Number,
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
        let mut tree = Self {
            across: ground.agent().tile_size() * Number::literal(1.5),
            ..Self::default()
        };
        if let Some(at) = ground.middle(goal) {
            tree.push(Open(Node {
                poly: goal,
                toward: 0,
                gap: [at; 2],
                seen: [at; 2],
                walls: [at; 2],
                corner: at,
                after: None,
                beyond: Number::ZERO,
                distance: Number::ZERO,
                other: NONE,
            }));
        }
        tree
    }

    /// How many ways are settled. The same number on the same ground is the same tree.
    pub fn settled(&self) -> u32 {
        u32::try_from(self.nodes.len()).unwrap_or(u32::MAX)
    }

    /// Whether the ways from a polygon are known, the best one from anywhere in it among them.
    pub fn has(&self, poly: PolyRef) -> bool {
        self.at.get(poly).is_some_and(|first| {
            let far = self.nodes[first].distance + self.across;
            first == 0 || self.open.first().is_none_or(|open| open.0.distance > far)
        })
    }

    /// The ways out of a polygon, the first one found first.
    fn ways(&self, poly: PolyRef) -> impl Iterator<Item = usize> {
        let mut next = self.at.get(poly);
        std::iter::from_fn(move || {
            let here = next?;
            let other = self.nodes[here].other;
            next = (other != NONE).then_some(other as usize);
            Some(here)
        })
    }

    /// Whether a way is worth having beside those there are: it is the shortest for whoever leaves by
    /// the middle of what it sees.
    fn adds(&self, node: &Node) -> bool {
        let middle = (node.seen[0] + node.seen[1]) * Number::literal(0.5);
        let length = node.from(middle);
        let mut count = 0;
        let shortest = self.ways(node.poly).all(|way| {
            count += 1;
            self.nodes[way].from(middle) > length
        });
        shortest && count < WAYS
    }

    /// Whether a polygon of these sorted tiles is in the tree.
    pub fn touches(&self, tiles: &[[i32; 2]]) -> bool {
        self.nodes
            .iter()
            .any(|node| tiles.binary_search(&node.poly.tile).is_ok())
    }

    /// Settle one more way. False once everything joined to the goal is settled.
    pub fn grow(&mut self, ground: &Ground) -> bool {
        let Some(Open(node)) = self.pop() else {
            return false;
        };
        let index = self.nodes.len();
        if let Some(last) = self.ways(node.poly).last() {
            self.nodes[last].other = u32::try_from(index).unwrap_or(NONE);
        } else {
            self.at.put(node.poly, index);
        }
        self.nodes.push(node);
        let from = self.nodes[node.toward as usize].poly;
        let edges = ground.part(node.poly.tile);
        let edges = edges.map_or(&[][..], |part| part.edges(usize::from(node.poly.poly)));
        for edge in edges {
            let Some(next) = Ground::past(node.poly.tile, edge.to) else {
                continue;
            };
            if next == from || !ground.has(next) {
                continue;
            }
            let way = node.past(index, next, [edge.a, edge.b]);
            if self.adds(&way) {
                self.push(Open(way));
            }
        }
        // The nearest gap still open is always one worth having, so that what is known follows from
        // how many ways are settled.
        while self.open.first().is_some_and(|open| !self.adds(&open.0)) {
            self.pop();
        }
        true
    }

    /// Grow until a polygon is in the tree, by at most `most` ways, which is counted down.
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

    /// The best way out of a polygon for somebody at a spot in it.
    fn best(&self, from: Spot) -> Option<usize> {
        let mut best: Option<(Number, usize)> = None;
        for way in self.ways(from.poly) {
            let length = self.nodes[way].from(from.at);
            if best.is_none_or(|(least, _)| length < least) {
                best = Some((length, way));
            }
        }
        best.map(|(_, way)| way)
    }

    /// The next two corners for somebody at a spot in the tree who goes to a place in the goal's
    /// polygon.
    pub fn lead(&self, ground: &Ground, from: Spot, goal: Vector3) -> Option<Lead> {
        let here =
            |at: Vector3| flat_distance_squared(at, from.at) < Number::literal(1.0 / 1_048_576.0);
        let mut way = self.best(from)?;
        let mut node = &self.nodes[way];
        // Whoever stands at an end of the gap is as good as through it, and at a corner he is round it.
        while way != 0
            && [node.gap[0], node.gap[1], node.corner]
                .into_iter()
                .any(here)
        {
            way = node.toward as usize;
            node = &self.nodes[way];
        }
        let lead = |corner, after| Some(Lead { corner, after });
        if way == 0 {
            return lead(goal, None);
        }
        // The ways end in the middle of the goal's polygon. Near it he looks for his own place in it.
        let hides = node.hides(from.at).filter(|&wall| !here(wall));
        let last = node.after.is_none();
        if last && hides.is_none() && (goal - from.at).length() < self.across + self.across {
            let end = ground.straight(from, goal).at;
            if flat_distance_squared(end, goal) < Number::literal(0.000_001) {
                return lead(goal, None);
            }
            let mut corners = [goal; 2];
            let mut found = 0;
            self.pull(way, from.at, goal, |corner| {
                corners[found] = corner;
                found += 1;
                found < 2
            });
            return lead(corners[0], (found == 2).then_some(corners[1]));
        }
        let corner = if last { goal } else { node.corner };
        let (next, after) = match hides {
            Some(wall) => (wall, Some(corner)),
            None => (corner, node.after),
        };
        // Whatever lies beyond it, he leaves by the gap.
        let [left, right] = node.gap;
        if cross2(from.at, left, next) > Number::ZERO {
            lead(left, Some(next))
        } else if cross2(from.at, right, next) < Number::ZERO {
            lead(right, Some(next))
        } else {
            lead(next, after)
        }
    }

    /// How far it is to walk from a spot in the tree to a place in the goal's polygon.
    pub fn walk(&self, from: Spot, goal: Vector3) -> Option<Number> {
        let corners = self.corners(from, goal)?;
        Some(
            corners
                .windows(2)
                .fold(Number::ZERO, |sum, pair| sum + (pair[1] - pair[0]).length()),
        )
    }

    /// The way from a spot in the tree to a place in the goal's polygon: where it begins, each corner
    /// it turns at and where it ends.
    pub fn corners(&self, from: Spot, goal: Vector3) -> Option<Vec<Vector3>> {
        let way = self.best(from)?;
        let mut corners = vec![from.at];
        self.pull(way, from.at, goal, |corner| {
            corners.push(corner);
            true
        });
        Some(corners)
    }

    /// Pull a string tight along the gaps and give the corners it turns at and then the goal, until
    /// `corner` says that is enough.
    fn pull(
        &self,
        way: usize,
        from: Vector3,
        goal: Vector3,
        mut corner: impl FnMut(Vector3) -> bool,
    ) {
        let same = |a: Vector3, b: Vector3| {
            flat_distance_squared(a, b) <= Number::literal(1.0 / 1_048_576.0)
        };
        // Only as many gaps are read as the corners asked for need.
        let mut rest = self.gaps(way).chain([[goal; 2]]);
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
