//! One goal's ways: a tree grown from the goal over the ground, shared by all who go there.

use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::{
    PolyRef,
    ground::{Ground, Spot},
    query::{closest_on_segment, cross2, flat_distance_squared},
    table::Table,
};

/// One end of a settled gap: twice its node's number, and one more for its right end.
type End = u32;

/// The ends of a gap whose node is not settled and has no number yet.
const OWN: [End; 2] = [u32::MAX - 2, u32::MAX - 1];
/// No node and no end.
const NONE: u32 = u32::MAX;
/// The most ways that are kept out of one polygon.
const WAYS: usize = 8;

/// A way out of a polygon to the goal, through one of its sides. A polygon has every way that is the
/// best for somebody in it, so that across open ground the ways are straight. A town has a million of
/// them, so a node fills one line of the cache and names its corners by the gaps they end.
#[derive(Clone, Copy, Debug)]
struct Node {
    /// The node one step nearer the goal. The goal's own polygon is the first and names itself.
    toward: u32,
    /// The gap to walk through into that node, from its left end to its right going there.
    gap: [Vector3; 2],
    /// The part of the gap that has a straight line to the way's next corner, from zero up to one.
    seen: [Number; 2],
    /// The corners of walls that hide the rest of the gap from it, on either side. Whoever stands
    /// where they hide it goes by them.
    walls: [End; 2],
    /// The next corner, the one after it unless this is the goal, and how far it is from there.
    corner: End,
    after: End,
    beyond: Number,
    /// How far it is to the goal from the nearest point of the gap.
    distance: Number,
    /// Another way out of the same polygon.
    other: u32,
}

/// A way with its corners looked up, to work with.
#[derive(Clone, Copy)]
struct Way {
    gap: [(End, Vector3); 2],
    seen: [Number; 2],
    walls: [(End, Vector3); 2],
    corner: (End, Vector3),
    after: End,
    beyond: Number,
}

impl Way {
    /// Where what is seen of the gap ends on a side.
    fn seen(&self, side: usize) -> Vector3 {
        let [(_, a), (_, b)] = self.gap;
        let part = self.seen[side];
        if part == Number::ZERO {
            a
        } else if part == Number::ONE {
            b
        } else {
            a + (b - a) * part
        }
    }

    /// The corner that hides the next one from a place in the polygon.
    fn hides(&self, at: Vector3) -> Option<Vector3> {
        if cross2(self.corner.1, self.seen(0), at) < Number::ZERO {
            Some(self.walls[0].1)
        } else if cross2(self.corner.1, self.seen(1), at) > Number::ZERO {
            Some(self.walls[1].1)
        } else {
            None
        }
    }

    /// How far it is to the goal this way from a place in the polygon.
    fn from(&self, at: Vector3) -> Number {
        let to = |from: Vector3| (self.corner.1 - from).length() + self.beyond;
        self.hides(at)
            .map_or_else(|| to(at), |wall| (wall - at).length() + to(wall))
    }

    /// How far it is from the nearest point of what is seen of the gap.
    fn distance(&self) -> Number {
        let (_, near) = closest_on_segment(self.seen(0), self.seen(1), self.corner.1);
        self.beyond + (near - self.corner.1).length()
    }

    /// The way on through this one's polygon from past one of its sides. The polygon has `a` to `b` on
    /// its left, so whoever comes in has `a` on his left. From the goal's own every side is seen.
    fn past(&self, [a, b]: [Vector3; 2], goal: bool) -> Self {
        let gap = [(OWN[0], a), (OWN[1], b)];
        let mut way = Self {
            gap,
            seen: [Number::ZERO, Number::ONE],
            walls: gap,
            ..*self
        };
        if goal {
            return way;
        }
        for side in [0, 1] {
            if way.hidden(side, self.seen(side), self.walls[side]) {
                way.turn(self.walls[side]);
                // From there he looks through the gap too, and may have to go round its end.
                if way.hidden(side, self.gap[side].1, self.gap[side]) {
                    way.turn(self.gap[side]);
                }
                break;
            }
        }
        way
    }

    /// Whether the line from the corner past `end` hides the whole gap on one side of it. When it hides
    /// some, that is no longer seen, for `wall`.
    fn hidden(&mut self, side: usize, end: Vector3, wall: (End, Vector3)) -> bool {
        // How far the ends of what is seen are on the open side of the line.
        let open = [0, 1].map(|at| {
            let left = cross2(self.corner.1, end, self.seen(at));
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
    fn turn(&mut self, wall: (End, Vector3)) {
        self.beyond = self.beyond + (wall.1 - self.corner.1).length();
        self.after = self.corner.0;
        self.corner = wall;
        self.seen = [Number::ZERO, Number::ONE];
        self.walls = self.gap;
    }
}

/// A way found and not yet settled, nearest the goal first.
#[derive(Clone, Copy, Debug)]
struct Open {
    node: Node,
    /// The polygon it leads out of, and the one that it leads into.
    poly: PolyRef,
    into: PolyRef,
}

impl Open {
    /// Distances are never negative, so their bits order as they do. Equal ones go by polygon.
    fn key(&self) -> (u32, PolyRef, u32) {
        (self.node.distance.to_bits(), self.poly, self.node.toward)
    }
}

/// The ways from everywhere near a goal to it, as far out as anybody has asked.
#[derive(Clone, Default, Debug)]
pub struct Tree {
    nodes: Vec<Node>,
    /// Where each tile's polygons are in `firsts`: how many there are, and then for each the first way
    /// found out of it, which is the nearest.
    tiles: Table<[i32; 2]>,
    firsts: Vec<u32>,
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
            tree.push(Open {
                node: Node {
                    toward: 0,
                    gap: [at; 2],
                    seen: [Number::ZERO, Number::ONE],
                    walls: OWN,
                    corner: OWN[0],
                    after: NONE,
                    beyond: Number::ZERO,
                    distance: Number::ZERO,
                    other: NONE,
                },
                poly: goal,
                into: goal,
            });
        }
        tree
    }

    /// How many ways are settled. The same number on the same ground is the same tree.
    pub fn settled(&self) -> u32 {
        u32::try_from(self.nodes.len()).unwrap_or(u32::MAX)
    }

    /// Whether the ways from a polygon are known, the best one from anywhere in it among them.
    pub fn has(&self, poly: PolyRef) -> bool {
        self.first(poly).is_some_and(|first| {
            let far = self.nodes[first].distance + self.across;
            let open = self.open.first();
            first == 0 || open.is_none_or(|open| open.node.distance > far)
        })
    }

    fn first(&self, poly: PolyRef) -> Option<usize> {
        let tile = self.tiles.get(poly.tile)?;
        let count = *self.firsts.get(tile)?;
        let first = self.firsts[tile + 1..][..count as usize].get(usize::from(poly.poly))?;
        (*first != NONE).then_some(*first as usize)
    }

    /// Look up the corners of a way.
    fn way(&self, node: &Node) -> Way {
        let end = |end: End| {
            let own = OWN.iter().position(|&own| own == end);
            let at = own.map_or_else(
                || self.nodes[end as usize / 2].gap[end as usize % 2],
                |side| node.gap[side],
            );
            (end, at)
        };
        Way {
            gap: [(OWN[0], node.gap[0]), (OWN[1], node.gap[1])],
            seen: node.seen,
            walls: node.walls.map(end),
            corner: end(node.corner),
            after: node.after,
            beyond: node.beyond,
        }
    }

    /// The ways out of a polygon, the first one found first.
    fn ways(&self, poly: PolyRef) -> impl Iterator<Item = usize> {
        let mut next = self.first(poly);
        std::iter::from_fn(move || {
            let here = next?;
            let other = self.nodes[here].other;
            next = (other != NONE).then_some(other as usize);
            Some(here)
        })
    }

    /// Whether a way is worth having beside those there are: it is the shortest for whoever leaves by
    /// the middle of what it sees.
    fn adds(&self, poly: PolyRef, way: &Way) -> bool {
        let middle = (way.seen(0) + way.seen(1)) * Number::literal(0.5);
        let length = way.from(middle);
        let mut count = 0;
        let shortest = self.ways(poly).all(|known| {
            count += 1;
            self.way(&self.nodes[known]).from(middle) > length
        });
        shortest && count < WAYS
    }

    /// Whether a polygon of these tiles is in the tree.
    pub fn touches(&self, tiles: &[[i32; 2]]) -> bool {
        tiles.iter().any(|&tile| self.tiles.get(tile).is_some())
    }

    /// Hold a way that is settled, and give its number.
    fn settle(&mut self, ground: &Ground, mut node: Node, poly: PolyRef) -> usize {
        let index = self.nodes.len();
        let number = u32::try_from(index).unwrap_or(NONE);
        for end in node.walls.iter_mut().chain([&mut node.corner]) {
            if let Some(side) = OWN.iter().position(|own| own == end) {
                *end = 2 * number + u32::from(side == 1);
            }
        }
        self.nodes.push(node);
        if let Some(last) = self.ways(poly).last() {
            self.nodes[last].other = number;
            return index;
        }
        let tile = self.tiles.get(poly.tile).unwrap_or_else(|| {
            let start = self.firsts.len();
            let count = ground.part(poly.tile).map_or(0, |part| part.count());
            self.firsts.push(u32::try_from(count).unwrap_or(0));
            self.firsts.resize(start + 1 + count, NONE);
            self.tiles.put(poly.tile, start);
            start
        });
        if let Some(first) = self.firsts.get_mut(tile + 1 + usize::from(poly.poly)) {
            *first = number;
        }
        index
    }

    /// Settle one more way. False once everything joined to the goal is settled.
    pub fn grow(&mut self, ground: &Ground) -> bool {
        let Some(Open { node, poly, into }) = self.pop() else {
            return false;
        };
        let index = self.settle(ground, node, poly);
        let number = u32::try_from(index).unwrap_or(NONE);
        let mut here = self.way(&self.nodes[index]);
        here.gap = [0, 1].map(|side| (2 * number + side, node.gap[side as usize]));
        let edges = ground.part(poly.tile);
        let edges = edges.map_or(&[][..], |part| part.edges(usize::from(poly.poly)));
        for edge in edges {
            let Some(next) = Ground::past(poly.tile, edge.to) else {
                continue;
            };
            if next == into || !ground.has(next) {
                continue;
            }
            let way = here.past([edge.a, edge.b], index == 0);
            if self.adds(next, &way) {
                self.push(Open {
                    node: Node {
                        toward: number,
                        gap: [edge.a, edge.b],
                        seen: way.seen,
                        walls: way.walls.map(|(end, _)| end),
                        corner: way.corner.0,
                        after: way.after,
                        beyond: way.beyond,
                        distance: way.distance(),
                        other: NONE,
                    },
                    poly: next,
                    into: poly,
                });
            }
        }
        // The nearest gap still open is always one worth having, so that what is known follows from
        // how many ways are settled.
        while let Some(open) = self.open.first()
            && !self.adds(open.poly, &self.way(&open.node))
        {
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
            let length = self.way(&self.nodes[way]).from(from.at);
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
        let mut index = self.best(from)?;
        let mut way = self.way(&self.nodes[index]);
        // Whoever stands at an end of the gap is as good as through it, and at a corner he is round it.
        while index != 0 && way.gap.iter().chain([&way.corner]).any(|&(_, at)| here(at)) {
            index = self.nodes[index].toward as usize;
            way = self.way(&self.nodes[index]);
        }
        let lead = |corner, after| Some(Lead { corner, after });
        if index == 0 {
            return lead(goal, None);
        }
        // The ways end in the middle of the goal's polygon. Near it he looks for his own place in it.
        let hides = way.hides(from.at).filter(|&wall| !here(wall));
        let last = way.after == NONE;
        if last && hides.is_none() && (goal - from.at).length() < self.across + self.across {
            let end = ground.straight(from, goal).at;
            if flat_distance_squared(end, goal) < Number::literal(0.000_001) {
                return lead(goal, None);
            }
            let mut corners = [goal; 2];
            let mut found = 0;
            self.pull(index, from.at, goal, |corner| {
                corners[found] = corner;
                found += 1;
                found < 2
            });
            return lead(corners[0], (found == 2).then_some(corners[1]));
        }
        let corner = if last { goal } else { way.corner.1 };
        let after = |end: End| self.nodes[end as usize / 2].gap[end as usize % 2];
        let (next, after) = match hides {
            Some(wall) => (wall, Some(corner)),
            None => (corner, (!last).then(|| after(way.after))),
        };
        // Whatever lies beyond it, he leaves by the gap.
        let [(_, left), (_, right)] = way.gap;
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
