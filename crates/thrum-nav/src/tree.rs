//! One goal's ways: a tree grown from the goal over the ground, shared by all who go there.

use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::{
    PolyRef,
    ground::{Ground, NEAR, Part, Spot},
    query::{closest_on_segment, cross2, flat_distance_squared},
    table::Table,
};

/// No node.
const NONE: u32 = u32::MAX;
/// The most ways that are kept out of one polygon.
const WAYS: usize = 32;
/// A way is kept beside others when it saves somebody at least this much.
const SAVES: Number = Number::literal(0.05);
/// Where in the part a way is for it is held against others.
const LOOKS: [Number; 2] = [Number::literal(0.02), Number::literal(0.98)];
/// How much farther off a way that goes by an end counts, as another may see past that end.
const TURNS: Number = Number::literal(0.5);
/// So little of a side is none.
const ENDS: Number = Number::literal(1.0 / 4_096.0);

/// A way out of a polygon to the goal, through a part of one of its sides from all of which there is a
/// straight line to the way's next corner. Whoever stands where he cannot see that corner through the
/// part goes by an end of it. So a way is always as long as somebody can walk it, and in the polygon he
/// comes into there is one no longer than what is left of the way he followed. What is left falls with
/// every step, whichever ways are kept, and that is what brings him there. Lengths are measured across
/// the ground, as uphill the straight line to a corner need not become shorter.
///
/// A polygon keeps the ways that are the best for somebody in it, so that across open ground they are
/// straight. A town has a million of them, so a node fills one line of the cache.
#[derive(Clone, Copy, Debug)]
struct Node {
    /// The node one step nearer the goal. The goal's own polygon is the first and names itself.
    toward: u32,
    /// The side to walk through into that node, from its left end to its right going there.
    gap: [Vector3; 2],
    /// The part of it that this way is for, from zero up to one.
    part: [Number; 2],
    /// The next corner, or the goal.
    corner: Vector3,
    /// The node that has this corner at an end of its part, or the goal's.
    turns: u32,
    /// The last corner before the goal, if there is one: twice the number of the node that has it at an
    /// end of its part, and one more for the right end.
    last: u32,
    /// How far it is to the goal from the corner.
    beyond: Number,
    /// Another way out of the same polygon.
    other: u32,
}

impl Node {
    /// An end of the part this way is for.
    fn end(&self, side: usize) -> Vector3 {
        self.at(self.part[side])
    }

    fn at(&self, part: Number) -> Vector3 {
        let [a, b] = self.gap;
        if part == Number::ZERO {
            a
        } else if part == Number::ONE {
            b
        } else {
            a + (b - a) * part
        }
    }

    /// The end that somebody in the polygon goes by who does not see the corner through the part.
    fn hides(&self, at: Vector3) -> Option<Vector3> {
        let [left, right] = [self.end(0), self.end(1)];
        if self.corner == left || self.corner == right {
            None
        } else if cross2(self.corner, left, at) < Number::ZERO {
            Some(left)
        } else if cross2(self.corner, right, at) > Number::ZERO {
            Some(right)
        } else {
            None
        }
    }

    /// How far it is to the goal this way from a place in the polygon.
    fn from(&self, at: Vector3) -> Number {
        let to = |from: Vector3| across(from, self.corner) + self.beyond;
        self.hides(at)
            .map_or_else(|| to(at), |end| across(at, end) + to(end))
    }

    /// How far it is to the goal from the nearest point of the part.
    fn distance(&self) -> Number {
        let (_, near) = closest_on_segment(self.end(0), self.end(1), self.corner);
        across(near, self.corner) + self.beyond
    }

    /// The ways on through this one's polygon from past one of its sides, of which this one is `number`.
    /// The polygon has `a` to `b` on its left, so whoever comes in has `a` on his left. Going from `a` to
    /// `b` he first goes by the left end of this way's part, then sees the corner, and then goes by the
    /// right end.
    fn past(&self, number: u32, gap: [Vector3; 2]) -> impl Iterator<Item = Self> {
        let [left, right] = [self.end(0), self.end(1)];
        let from = self.before(left, gap, Number::ZERO);
        let to = self.before(right, gap, Number::ONE).max(from);
        let on = Self {
            toward: number,
            gap,
            part: [from, to],
            other: NONE,
            ..*self
        };
        let by = |end: Vector3, side: u32, part: [Number; 2]| Self {
            part,
            corner: end,
            turns: number,
            last: if self.last == NONE {
                2 * number + side
            } else {
                self.last
            },
            beyond: self.beyond + across(end, self.corner),
            ..on
        };
        [
            on,
            by(left, 0, [Number::ZERO, from]),
            by(right, 1, [to, Number::ONE]),
        ]
        .into_iter()
        .filter(|way| way.part[0] < way.part[1])
    }

    /// How much of a side of the polygon comes before the line from the corner past an end of the part. A
    /// side can begin or stop on that line but for rounding, so the end that is farther off it says which
    /// way it lies. For a side along the line it is `along`.
    fn before(&self, end: Vector3, side: [Vector3; 2], along: Number) -> Number {
        let [first, last] = side.map(|at| cross2(self.corner, end, at));
        let part = if first < Number::ZERO && last > Number::ZERO {
            first / (first - last)
        } else if first + last > Number::ZERO {
            Number::ZERO
        } else if first + last < Number::ZERO {
            Number::ONE
        } else {
            along
        };
        if part < ENDS {
            Number::ZERO
        } else if part > Number::ONE - ENDS {
            Number::ONE
        } else {
            part
        }
    }
}

fn across(a: Vector3, b: Vector3) -> Number {
    flat_distance_squared(a, b).sqrt()
}

/// A way found and not yet settled.
#[derive(Clone, Copy, Debug)]
struct Open {
    node: Node,
    /// How far it is from the goal, and a little more for one that others may be better than.
    order: Number,
    /// The polygon it leads out of, and the one that it leads into.
    poly: PolyRef,
    into: PolyRef,
    /// A few places of the part it is for, how far it is this way from each, and whether that is known
    /// to be the shortest so far.
    looks: [(Vector3, Number, bool); LOOKS.len()],
    /// How many of the ways kept have been looked at from there, and the last of them.
    known: usize,
    last: u32,
}

impl Open {
    /// Distances are never negative, so their bits order as they do. Equal ones go by polygon.
    fn key(&self) -> (u32, PolyRef, u32) {
        (self.order.to_bits(), self.poly, self.node.toward)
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
    /// Where in `waits` the ways are that are found and not yet settled, as a binary heap, nearest the
    /// goal first, each with the bits of its order. Then come the free places.
    open: Vec<(u32, u32)>,
    waits: Vec<Open>,
    free: Vec<u32>,
    /// How far apart two places in one polygon can be.
    wide: Number,
}

/// Where to walk next on the way to a goal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lead {
    /// The next corner, or the goal itself.
    pub corner: Vector3,
    /// The corner after it, unless `corner` is the goal.
    pub after: Option<Vector3>,
}

/// The best way for somebody, how far it is and where he walks next.
#[derive(Clone, Copy)]
struct Best {
    way: usize,
    length: Number,
    lead: Lead,
}

impl Tree {
    /// The beginning of a tree: its goal's polygon, not yet settled.
    pub fn new(ground: &Ground, goal: PolyRef) -> Self {
        let mut tree = Self {
            wide: ground.agent().tile_size() * Number::literal(1.5),
            ..Self::default()
        };
        if let Some(at) = ground.middle(goal) {
            let node = Node {
                toward: 0,
                gap: [at; 2],
                part: [Number::ZERO, Number::ONE],
                corner: at,
                turns: 0,
                last: NONE,
                beyond: Number::ZERO,
                other: NONE,
            };
            tree.offer(node, Number::ZERO, goal, goal);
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
            let far = self.nodes[first as usize].distance() + self.wide;
            let open = self.open.first();
            first == 0 || open.is_none_or(|&(order, _)| order > far.to_bits())
        })
    }

    fn first(&self, poly: PolyRef) -> Option<u32> {
        let tile = self.tiles.get(poly.tile)?;
        let count = *self.firsts.get(tile)?;
        let first = self.firsts[tile + 1..][..count as usize].get(usize::from(poly.poly))?;
        (*first != NONE).then_some(*first)
    }

    /// The ways out of a polygon, the first one found first.
    fn ways(&self, poly: PolyRef) -> impl Iterator<Item = usize> {
        let mut next = self.first(poly);
        std::iter::from_fn(move || {
            let here = next? as usize;
            let other = self.nodes[here].other;
            next = (other != NONE).then_some(other);
            Some(here)
        })
    }

    /// Hold a way that is found, if it is worth having beside those there are.
    fn offer(&mut self, node: Node, order: Number, poly: PolyRef, into: PolyRef) {
        let looks = LOOKS.map(|along| {
            let at = node.at(node.part[0] + (node.part[1] - node.part[0]) * along);
            (at, node.from(at) + SAVES, true)
        });
        let mut open = Open {
            node,
            order,
            poly,
            into,
            looks,
            known: 0,
            last: NONE,
        };
        if self.adds(&mut open) {
            self.push(open);
        }
    }

    /// Whether a way is worth having beside those there are: whether it is the shortest from somewhere in
    /// the part it is for. Each of the others is looked at once.
    fn adds(&self, open: &mut Open) -> bool {
        loop {
            let next = if open.last == NONE {
                self.first(open.poly)
            } else {
                Some(self.nodes[open.last as usize].other).filter(|&next| next != NONE)
            };
            let Some(next) = next else {
                return true;
            };
            let known = &self.nodes[next as usize];
            open.last = next;
            open.known += 1;
            let mut shortest = false;
            for (at, length, still) in &mut open.looks {
                *still = *still && known.from(*at) > *length;
                shortest = shortest || *still;
            }
            if open.known == WAYS || !shortest {
                return false;
            }
        }
    }

    /// Whether a polygon of these tiles is in the tree.
    pub fn touches(&self, tiles: &[[i32; 2]]) -> bool {
        tiles.iter().any(|&tile| self.tiles.get(tile).is_some())
    }

    /// Hold a way that is settled, and give its number.
    fn settle(&mut self, ground: &Ground, node: Node, poly: PolyRef) -> u32 {
        let number = u32::try_from(self.nodes.len()).unwrap_or(NONE);
        self.nodes.push(node);
        if let Some(last) = self.ways(poly).last() {
            self.nodes[last].other = number;
            return number;
        }
        let tile = self.tiles.get(poly.tile).unwrap_or_else(|| {
            let start = self.firsts.len();
            let count = ground.part(poly.tile).map_or(0, Part::count);
            self.firsts.push(u32::try_from(count).unwrap_or(0));
            self.firsts.resize(start + 1 + count, NONE);
            self.tiles.put(poly.tile, start);
            start
        });
        if let Some(first) = self.firsts.get_mut(tile + 1 + usize::from(poly.poly)) {
            *first = number;
        }
        number
    }

    /// Settle one more way. False once everything joined to the goal is settled.
    pub fn grow(&mut self, ground: &Ground) -> bool {
        let Some(Open {
            node, poly, into, ..
        }) = self.pop()
        else {
            return false;
        };
        let number = self.settle(ground, node, poly);
        let edges = ground.part(poly.tile);
        let edges = edges.map_or(&[][..], |part| part.edges(usize::from(poly.poly)));
        for edge in edges {
            let Some(next) = Ground::past(poly.tile, edge.to) else {
                continue;
            };
            if next == into || !ground.has(next) {
                continue;
            }
            for way in node.past(number, [edge.a, edge.b]) {
                let turns = way.corner != node.corner;
                let after = if turns { TURNS } else { Number::ZERO };
                self.offer(way, way.distance() + after, next, poly);
            }
        }
        // The nearest gap still open is always one worth having, so that what is known follows from
        // how many ways are settled.
        while let Some(&(_, at)) = self.open.first() {
            let mut open = self.waits[at as usize];
            if self.adds(&mut open) {
                self.waits[at as usize] = open;
                break;
            }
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

    /// Whether one that waits comes before another.
    fn before(&self, one: (u32, u32), other: (u32, u32)) -> bool {
        let key = |(_, at): (u32, u32)| self.waits[at as usize].key();
        one.0 < other.0 || one.0 == other.0 && key(one) < key(other)
    }

    fn push(&mut self, open: Open) {
        let place = self.free.pop().unwrap_or_else(|| {
            self.waits.push(open);
            u32::try_from(self.waits.len() - 1).unwrap_or(NONE)
        });
        self.waits[place as usize] = open;
        self.open.push((open.order.to_bits(), place));
        let mut at = self.open.len() - 1;
        while at > 0 {
            let above = (at - 1) / 2;
            if !self.before(self.open[at], self.open[above]) {
                break;
            }
            self.open.swap(above, at);
            at = above;
        }
    }

    fn pop(&mut self) -> Option<Open> {
        let last = self.open.len().checked_sub(1)?;
        self.open.swap(0, last);
        let (_, place) = self.open.pop()?;
        let mut at = 0;
        loop {
            let mut least = at;
            for below in [2 * at + 1, 2 * at + 2] {
                if below < last && self.before(self.open[below], self.open[least]) {
                    least = below;
                }
            }
            if least == at {
                break;
            }
            self.open.swap(at, least);
            at = least;
        }
        self.free.push(place);
        Some(self.waits[place as usize])
    }

    /// The way on from a way for somebody who stands on the side it goes through, as he is as good as
    /// past it.
    fn on(&self, mut way: usize, at: Vector3) -> usize {
        while way != 0 {
            let node = &self.nodes[way];
            let (_, on) = closest_on_segment(node.gap[0], node.gap[1], at);
            if flat_distance_squared(on, at) >= NEAR * NEAR {
                break;
            }
            way = node.toward as usize;
        }
        way
    }

    /// The best way for somebody at a spot who goes to a place in the goal's polygon.
    ///
    /// The ways end in the middle of that polygon, so the last stretch is measured anew to his own place.
    /// That leaves the rule standing that what is left falls with every step. Where polygons meet he may
    /// have come from any of them, so the ways out of all of them are looked at.
    fn best(&self, ground: &Ground, from: Spot, goal: Vector3) -> Option<Best> {
        let middle = self.nodes.first()?.corner;
        let off = across(goal, middle);
        let mut best: Option<Best> = None;
        // Most ways out of a polygon have the same last corner, and so the same last stretch.
        let mut known = (NONE, Number::ZERO);
        for way in ground.touching(from).flat_map(|poly| self.ways(poly)) {
            let way = self.on(way, from.at);
            let node = &self.nodes[way];
            let length = node.from(from.at);
            if best.is_some_and(|best| length - off >= best.length) {
                continue;
            }
            let found = if node.last == NONE {
                self.string(way, from.at, goal)
            } else {
                if known.0 != node.last {
                    let last = node.last as usize / 2;
                    let corner = self.nodes[last].end(node.last as usize % 2);
                    let rest = self.string(last, corner, goal).length;
                    known = (node.last, rest - across(corner, middle));
                }
                let hides = node.hides(from.at);
                let turns = &self.nodes[node.turns as usize];
                let next = if turns.last == NONE {
                    goal
                } else {
                    turns.corner
                };
                let corners = match hides {
                    Some(end) if across(end, node.corner) >= NEAR => [end, node.corner],
                    _ => [node.corner, next],
                };
                Best {
                    way,
                    length: length + known.1,
                    lead: Lead {
                        corner: corners[0],
                        after: Some(corners[1]),
                    },
                }
            };
            if best.is_none_or(|best| found.length < best.length) {
                best = Some(found);
            }
        }
        best
    }

    /// A string pulled tight along the gaps of a way.
    fn string(&self, way: usize, from: Vector3, goal: Vector3) -> Best {
        let mut corners = [goal; 2];
        let mut found = 0;
        let (mut at, mut length) = (from, Number::ZERO);
        self.pull(way, from, goal, |corner| {
            length = length + across(at, corner);
            at = corner;
            if found < 2 {
                corners[found] = corner;
            }
            found += 1;
        });
        Best {
            way,
            length,
            lead: Lead {
                corner: corners[0],
                after: (found > 1).then_some(corners[1]),
            },
        }
    }

    /// The next two corners for somebody at a spot in the tree who goes to a place in the goal's
    /// polygon.
    pub fn lead(&self, ground: &Ground, from: Spot, goal: Vector3) -> Option<Lead> {
        // Whoever sees his own place goes straight there, and sees it all the way. It is not the one
        // under a bridge when he is sent onto it.
        let end = ground.straight(from, goal).at;
        if across(end, goal) < NEAR && (end.y - goal.y).abs() < ground.agent().height {
            return Some(Lead {
                corner: goal,
                after: None,
            });
        }
        self.best(ground, from, goal).map(|best| best.lead)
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
        let best = self.best(ground, from, goal)?;
        let mut corners = vec![from.at];
        self.pull(best.way, from.at, goal, |corner| corners.push(corner));
        Some(corners)
    }

    /// Pull a string tight along the gaps and give the corners it turns at and then the goal.
    fn pull(&self, way: usize, from: Vector3, goal: Vector3, mut corner: impl FnMut(Vector3)) {
        let same = |a: Vector3, b: Vector3| flat_distance_squared(a, b) <= NEAR * NEAR;
        let mut apex = from;
        let [mut left, mut right] = [apex; 2];
        // The ways that come after the gaps with those two corners.
        let [mut past_left, mut past_right] = [way; 2];
        let mut at = way;
        loop {
            let node = &self.nodes[at];
            let ([l, r], next) = if at == 0 {
                ([goal; 2], 0)
            } else {
                (node.gap, node.toward as usize)
            };
            if cross2(apex, right, r) >= Number::ZERO {
                if same(apex, right) || cross2(apex, left, r) <= Number::ZERO {
                    (right, past_right) = (r, next);
                } else {
                    if !same(apex, left) {
                        corner(left);
                    }
                    apex = left;
                    (right, past_right) = (apex, past_left);
                    at = past_left;
                    continue;
                }
            }
            if cross2(apex, left, l) <= Number::ZERO {
                if same(apex, left) || cross2(apex, right, l) >= Number::ZERO {
                    (left, past_left) = (l, next);
                } else {
                    if !same(apex, right) {
                        corner(right);
                    }
                    apex = right;
                    (left, past_left) = (apex, past_right);
                    at = past_right;
                    continue;
                }
            }
            if at == 0 {
                break;
            }
            at = next;
        }
        corner(goal);
    }
}
