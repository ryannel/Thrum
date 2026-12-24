//! What every joint of a group holds, as one matrix that says how each push moves every row.
//!
//! It has a block of at most six rows for each joint, and one more for each two joints that share
//! a body that can be pushed. It is factored by Cholesky, the joint with the fewest ties first, so
//! a chain costs as much for each link as a single joint does and a loop only a little more. The
//! joints on one hub are all tied to each other, and cost with the cube of their number.
//!
//! A group is all that ties lead to from one joint. It has a run of places to itself and is
//! factored and solved alone, because no push in it moves a row of another.
//!
//! Two hinges on one door hold some ways twice, and such a matrix has no inverse. A row whose
//! pivot shows that the rows before it already say all it says is marked as spare and left out.
use std::{collections::BTreeSet, ops::Range};

use thrum_core::profile::Number as N;

use super::super::solver::{Motion, Row};
use super::rows::{Live, Slot};

type Block = [[N; 6]; 6];
const EMPTY: Block = [[N::ZERO; 6]; 6];

/// A pivot below this share of its row's own diagonal says nothing new. At a sixteenth of it, two
/// hinges on a door still fight each other.
const SPARE: N = N::literal(1.0 / 131_072.0);

/// The blocks of one tick, by the joint's place in the order they are eliminated in.
#[derive(Default)]
pub(super) struct Matrix {
    /// What each joint is tied by: the ranks of its two bodies, if they can be pushed.
    ties_of: Vec<[Option<usize>; 2]>,
    /// The joint at each place.
    order: Vec<usize>,
    /// The places of each group.
    groups: Vec<Range<usize>>,
    /// The first tie of each place, and past the last.
    starts: Vec<usize>,
    /// The later place that each tie leads to, in order.
    later: Vec<usize>,
    pivots: Vec<Block>,
    /// The block of each tie: rows of the later joint and columns of the earlier.
    below: Vec<Block>,
    /// Bits of the rows at each place that are spare.
    spare: Vec<u8>,
    /// A number for each row at each place: what is to be solved for, and then its answer.
    pub(super) values: Vec<[N; 6]>,
}

/// How a push of row `b` moves row `a`.
fn give(a: &Row, b: &Row, motions: &[Motion], (first, second): (usize, usize)) -> N {
    let sides = [&motions[first], &motions[second]];
    a.gives(b, 0, 0, sides[0]) + a.gives(b, 1, 1, sides[1])
}

impl Matrix {
    /// Choose the order of the joints and find the ties that it fills in. The order is kept while
    /// the same joints tie the same bodies.
    pub(super) fn plan(&mut self, ties: impl Iterator<Item = [Option<usize>; 2]> + Clone) {
        if self.ties_of.iter().copied().eq(ties.clone()) {
            return;
        }
        self.ties_of.clear();
        self.ties_of.extend(ties);
        let count = self.ties_of.len();
        let mut near = vec![Vec::new(); count];
        let mut of: Vec<(usize, usize)> = Vec::new();
        for (joint, ranks) in self.ties_of.iter().enumerate() {
            of.extend(ranks.iter().flatten().map(|&rank| (rank, joint)));
        }
        of.sort_unstable();
        for of_body in of.chunk_by(|a, b| a.0 == b.0) {
            for (at, &(_, a)) in of_body.iter().enumerate() {
                for &(_, b) in &of_body[at + 1..] {
                    tie(&mut near, a, b);
                }
            }
        }
        let mut waiting: BTreeSet<_> = near.iter().map(Vec::len).zip(0..).collect();
        let mut later = Vec::with_capacity(count);
        while let Some((_, next)) = waiting.pop_first() {
            let mut left = std::mem::take(&mut near[next]);
            left.sort_unstable();
            for &joint in &left {
                waiting.remove(&(near[joint].len(), joint));
                near[joint].retain(|&other| other != next);
            }
            for (at, &a) in left.iter().enumerate() {
                for &b in &left[at + 1..] {
                    tie(&mut near, a, b);
                }
            }
            waiting.extend(left.iter().map(|&joint| (near[joint].len(), joint)));
            later.push((next, left));
        }
        // The last joint of each group is tied to no later one, and all the others lead to it.
        let mut last_of: Vec<usize> = (0..count).collect();
        for (joint, left) in later.iter().rev() {
            if let Some(&next) = left.first() {
                last_of[*joint] = last_of[next];
            }
        }
        later.sort_by_key(|&(joint, _)| last_of[joint]);
        self.order.clear();
        self.order.extend(later.iter().map(|&(joint, _)| joint));
        self.groups.clear();
        let mut place = vec![0; count];
        for group in self.order.chunk_by(|&a, &b| last_of[a] == last_of[b]) {
            let first = self.groups.last().map_or(0, |group| group.end);
            self.groups.push(first..first + group.len());
        }
        for (at, &joint) in self.order.iter().enumerate() {
            place[joint] = at;
        }
        self.starts.clear();
        self.later.clear();
        for (_, joints) in later {
            self.starts.push(self.later.len());
            let first = self.later.len();
            self.later.extend(joints.iter().map(|&joint| place[joint]));
            self.later[first..].sort_unstable();
        }
        self.starts.push(self.later.len());
        self.below.resize(self.later.len(), EMPTY);
        self.pivots.resize(count, EMPTY);
        self.spare.resize(count, 0);
        self.values.resize(count, [N::ZERO; 6]);
    }

    /// The joint at a place.
    pub(super) fn joint(&self, place: usize) -> usize {
        self.order[place]
    }

    /// How many groups of joints there are that move each other.
    pub(super) fn groups(&self) -> usize {
        self.groups.len()
    }

    /// The places of a group.
    pub(super) fn places(&self, group: usize) -> Range<usize> {
        self.groups[group].clone()
    }

    pub(super) fn has_spare(&self, places: Range<usize>) -> bool {
        self.spare[places].iter().any(|&bits| bits != 0)
    }

    pub(super) fn is_spare(&self, place: usize, row: usize) -> bool {
        self.spare[place] >> row & 1 == 1
    }

    /// Write the blocks of a group where the bodies are now, and factor them.
    pub(super) fn factor(&mut self, places: Range<usize>, live: &mut [Live], motions: &[Motion]) {
        for &joint in &self.order[places.clone()] {
            soften(&mut live[joint], motions);
        }
        let live = &*live;
        // The diagonal of each row before anything is taken from it.
        let mut whole = [N::ZERO; 6];
        for at in places.clone() {
            let joint = &live[self.order[at]];
            let held = joint.held();
            for (row, a) in held.iter().enumerate() {
                for (column, b) in held[..=row].iter().enumerate() {
                    self.pivots[at][row][column] = give(&a.row, &b.row, motions, joint.ranks);
                }
                self.pivots[at][row][row] = self.pivots[at][row][row] + a.soft;
            }
            for tie in self.starts[at]..self.starts[at + 1] {
                let other = &live[self.order[self.later[tie]]];
                self.below[tie] = between(other, joint, motions);
            }
        }
        for at in places {
            let joint = &live[self.order[at]];
            let held = joint.held();
            for (whole, a) in whole.iter_mut().zip(held) {
                *whole = give(&a.row, &a.row, motions, joint.ranks) + a.soft;
            }
            self.spare[at] = cholesky(&mut self.pivots[at], held.len(), &whole);
            self.eliminate(at, held.len(), live);
        }
    }

    /// Take what the joint at a place says from every later joint that it is tied to.
    fn eliminate(&mut self, at: usize, count: usize, live: &[Live]) {
        let ties = self.starts[at]..self.starts[at + 1];
        let pivot = self.pivots[at];
        let rows = |place: usize, order: &[usize]| live[order[place]].held().len();
        for tie in ties.clone() {
            let rows = rows(self.later[tie], &self.order);
            divide(&mut self.below[tie], &pivot, rows, count);
        }
        for tie in ties.clone() {
            let place = self.later[tie];
            let across = self.below[tie];
            let columns = rows(place, &self.order);
            take(
                &mut self.pivots[place],
                (&across, &across),
                (columns, columns),
                count,
            );
            for next in tie + 1..ties.end {
                let further = self.later[next];
                let filled = &self.later[self.starts[place]..self.starts[place + 1]];
                let filled = filled.binary_search(&further).expect("a tie filled in");
                let down = self.below[next];
                let rows = rows(further, &self.order);
                take(
                    &mut self.below[self.starts[place] + filled],
                    (&down, &across),
                    (rows, columns),
                    count,
                );
            }
        }
    }

    /// Solve for the values of a group, in their place.
    pub(super) fn solve(&mut self, places: Range<usize>, live: &[Live]) {
        let count = |place: usize, order: &[usize]| live[order[place]].held().len();
        for at in places.clone() {
            let (rows, pivot) = (count(at, &self.order), &self.pivots[at]);
            let mut known = self.values[at];
            for row in 0..rows {
                let less = sum(&pivot[row][..row], &known[..row]);
                known[row] = (known[row] - less) * pivot[row][row];
            }
            self.values[at] = known;
            for tie in self.starts[at]..self.starts[at + 1] {
                let place = self.later[tie];
                let further = count(place, &self.order);
                let values = self.values[place][..further].iter_mut();
                for (value, across) in values.zip(&self.below[tie]) {
                    *value = *value - sum(&across[..rows], &known[..rows]);
                }
            }
        }
        for at in places.rev() {
            let (rows, pivot) = (count(at, &self.order), &self.pivots[at]);
            let mut known = self.values[at];
            for tie in self.starts[at]..self.starts[at + 1] {
                let place = self.later[tie];
                let further = &self.values[place][..count(place, &self.order)];
                for (across, &value) in self.below[tie].iter().zip(further) {
                    for (known, &across) in known[..rows].iter_mut().zip(across) {
                        *known = *known - across * value;
                    }
                }
            }
            for row in (0..rows).rev() {
                let mut value = known[row];
                for below in row + 1..rows {
                    value = value - pivot[below][row] * known[below];
                }
                known[row] = value * pivot[row][row];
            }
            self.values[at] = known;
        }
    }
}

fn tie(near: &mut [Vec<usize>], a: usize, b: usize) {
    if a != b && !near[a].contains(&b) {
        near[a].push(b);
        near[b].push(a);
    }
}

/// Give a sprung joint the softness that makes it swing at its own pace, which depends on how
/// freely it moves with what the joint itself holds. A door turns about its hinge, and not about
/// its middle.
fn soften(joint: &mut Live, motions: &[Motion]) {
    let held = joint.held();
    let Some(at) = held
        .iter()
        .position(|held| held.slot == Slot::Drive && held.share > N::ZERO)
    else {
        return;
    };
    let (mut own, mut whole) = (EMPTY, [N::ZERO; 6]);
    for (row, a) in held[..=at].iter().enumerate() {
        for (column, b) in held[..=row].iter().enumerate() {
            own[row][column] = give(&a.row, &b.row, motions, joint.ranks);
        }
        whole[row] = own[row][row];
    }
    let spare = cholesky(&mut own, at + 1, &whole);
    let free = if spare >> at & 1 == 1 {
        whole[at]
    } else {
        N::ONE / (own[at][at] * own[at][at])
    };
    let soft = held[at].share * free;
    joint.soften(at, soft);
}

/// How the rows of `b` push those of `a`, through each body that both hold.
fn between(a: &Live, b: &Live, motions: &[Motion]) -> Block {
    let mut block = EMPTY;
    for (side_a, rank_a) in [a.ranks.0, a.ranks.1].into_iter().enumerate() {
        for (side_b, rank_b) in [b.ranks.0, b.ranks.1].into_iter().enumerate() {
            let shared = &motions[rank_a];
            if rank_a != rank_b || !shared.is_pushed() {
                continue;
            }
            for (row, a) in block.iter_mut().zip(a.held()) {
                for (cell, b) in row.iter_mut().zip(b.held()) {
                    let gives = a.row.gives(&b.row, side_a, side_b, shared);
                    *cell = if side_a == side_b {
                        *cell + gives
                    } else {
                        *cell - gives
                    };
                }
            }
        }
    }
    block
}

fn sum(a: &[N], b: &[N]) -> N {
    let pairs = a.iter().zip(b);
    pairs.fold(N::ZERO, |sum, (&a, &b)| sum + a * b)
}

/// Factor a block into its lower half, with the inverse of each diagonal in its place. Returns the
/// bits of the rows that are spare, whose inverse is left at nothing.
fn cholesky(block: &mut Block, count: usize, whole: &[N; 6]) -> u8 {
    let mut spare = 0;
    for column in 0..count {
        let done = block[column];
        let pivot = done[column] - sum(&done[..column], &done[..column]);
        let inverse = if pivot > whole[column] * SPARE {
            N::ONE / pivot.sqrt()
        } else {
            spare |= 1 << column;
            N::ZERO
        };
        block[column][column] = inverse;
        for row in &mut block[column + 1..count] {
            row[column] = (row[column] - sum(&row[..column], &done[..column])) * inverse;
        }
    }
    spare
}

/// Divide a block from the right by a factored one.
fn divide(block: &mut Block, pivot: &Block, rows: usize, count: usize) {
    for row in &mut block[..rows] {
        for column in 0..count {
            let less = sum(&row[..column], &pivot[column][..column]);
            row[column] = (row[column] - less) * pivot[column][column];
        }
    }
}

/// Take the product of one block and the other turned over from a third.
fn take(out: &mut Block, (a, b): (&Block, &Block), (rows, columns): (usize, usize), count: usize) {
    for (out, a) in out[..rows].iter_mut().zip(a) {
        for (cell, b) in out[..columns].iter_mut().zip(b) {
            *cell = *cell - sum(&a[..count], &b[..count]);
        }
    }
}
