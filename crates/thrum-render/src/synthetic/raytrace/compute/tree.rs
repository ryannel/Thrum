//! A tree of boxes, so that a ray tests a few of many things.
//!
//! One kind of tree serves both levels: the things of a scene, and the triangles of one mesh. Each
//! node holds the boxes of the two ways on, so a ray reads one node to choose between them.

use std::ops::Range;

use glam::Vec3;

use crate::records::{RayBranch, RayNode};

/// The most nodes between a tree's root and a leaf. `trace.wgsl` has this much room for each of the
/// two levels.
pub(super) const DEEPEST: u32 = 24;
/// Marks a branch that ends in a leaf. The leaf's first item is in the low bits, and how many more
/// it holds in the three between.
const LEAF: u32 = 1 << 31;
const MORE_SHIFT: u32 = 28;
/// The most items one leaf holds.
pub(super) const LEAF_MOST: usize = 1 << (31 - MORE_SHIFT);
/// How far out along each axis the box round nothing is. No ray goes as far, and it can still be
/// multiplied by the inverse of a direction.
const NOWHERE: f32 = 1e15;
/// Places along an axis at which a set of items may be parted.
const BINS: usize = 12;

/// A box along the axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Bounds {
    pub(super) low: Vec3,
    pub(super) high: Vec3,
}

impl Bounds {
    pub(super) const NOTHING: Self = Self {
        low: Vec3::splat(NOWHERE),
        high: Vec3::splat(-NOWHERE),
    };

    pub(super) fn round(points: impl IntoIterator<Item = Vec3>) -> Self {
        points.into_iter().fold(Self::NOTHING, Self::reaching)
    }

    fn reaching(self, point: Vec3) -> Self {
        Self {
            low: self.low.min(point),
            high: self.high.max(point),
        }
    }

    pub(super) fn with(self, other: Self) -> Self {
        Self {
            low: self.low.min(other.low),
            high: self.high.max(other.high),
        }
    }

    /// Twice the middle, which orders boxes as the middle does.
    fn centre(self) -> Vec3 {
        self.low + self.high
    }

    /// Half the box's surface. A ray's chance of meeting the box goes by it.
    fn area(self) -> f32 {
        let size = (self.high - self.low).max(Vec3::ZERO);
        size.x * size.y + size.y * size.z + size.z * size.x
    }

    /// The way on to what the box holds. A ray puts a box's two ends in order, so the box round
    /// nothing, whose ends are the wrong way about, would take in every ray. It becomes a point.
    pub(super) fn branch(self, leads_to: u32) -> RayBranch {
        RayBranch {
            low: self.low.to_array(),
            leads_to,
            high: self.high.max(self.low).to_array(),
            padding: 0,
        }
    }
}

/// A finished tree. Its leaves name places in `order`, which names the items.
#[derive(Debug, Default)]
pub(super) struct Tree {
    pub(super) nodes: Vec<RayNode>,
    pub(super) order: Vec<u32>,
}

/// An item with its box beside it, so that those of one part lie together in memory.
#[derive(Clone, Copy)]
struct Item {
    bounds: Bounds,
    number: u32,
}

/// The box round some items and the box round their centres.
#[derive(Clone, Copy)]
struct Part {
    bounds: Bounds,
    centres: Bounds,
}

impl Part {
    const NOTHING: Self = Self {
        bounds: Bounds::NOTHING,
        centres: Bounds::NOTHING,
    };

    fn of(items: &[Item]) -> Self {
        items.iter().fold(Self::NOTHING, Self::with)
    }

    fn with(self, item: &Item) -> Self {
        Self {
            bounds: self.bounds.with(item.bounds),
            centres: self.centres.reaching(item.bounds.centre()),
        }
    }
}

/// Items that still wait for their node.
struct Waiting {
    /// The node and the branch that lead to them, or none for the root.
    from: Option<(usize, usize)>,
    items: Range<usize>,
    centres: Bounds,
    depth: u32,
}

/// Make a tree over `boxes` with at most `leaf` of them in each leaf. The first node is the root,
/// and there always is one.
pub(super) fn grow(boxes: &[Bounds], leaf: usize) -> Tree {
    debug_assert!((1..=LEAF_MOST).contains(&leaf) && boxes.len() < 1 << MORE_SHIFT);
    let mut items: Vec<_> = (0..)
        .zip(boxes)
        .map(|(number, &bounds)| Item { bounds, number })
        .collect();
    let all = Part::of(&items);
    let mut nodes = Vec::with_capacity(boxes.len().max(1));
    let mut waiting = vec![Waiting {
        from: None,
        items: 0..items.len(),
        centres: all.centres,
        depth: 0,
    }];
    while let Some(next) = waiting.pop() {
        let at = nodes.len();
        if let Some((node, branch)) = next.from {
            let node: &mut RayNode = &mut nodes[node];
            node.branches[branch].leads_to = number(at);
        }
        let Range { start, end } = next.items;
        // A tree of one leaf has a node too, so that a ray reads every tree alike.
        let (first, parts) = if end - start <= leaf {
            (end - start, [all, Part::NOTHING])
        } else {
            split(&mut items[start..end], next.centres, next.depth, leaf)
        };
        let halves = [start..start + first, start + first..end];
        nodes.push(RayNode {
            branches: std::array::from_fn(|branch| {
                let half = &halves[branch];
                let more = number(half.len().saturating_sub(1));
                let leads_to = LEAF | more << MORE_SHIFT | number(half.start);
                parts[branch].bounds.branch(leads_to)
            }),
        });
        // The last to wait is the first to go on, so the first branch follows its node in memory.
        for (branch, half) in halves.into_iter().enumerate().rev() {
            if half.len() > leaf {
                waiting.push(Waiting {
                    from: Some((at, branch)),
                    items: half,
                    centres: parts[branch].centres,
                    depth: next.depth + 1,
                });
            }
        }
    }
    Tree {
        nodes,
        order: items.iter().map(|item| item.number).collect(),
    }
}

/// Order `items` in two parts that rays are least likely to need together, and say how many are in
/// the first and what both hold. Neither part is empty. They are parted along the axis on which
/// their centres lie furthest apart: to try all three takes twice as long and saves a ray a few
/// boxes in a hundred.
fn split(items: &mut [Item], centres: Bounds, depth: u32, leaf: usize) -> (usize, [Part; 2]) {
    let size = centres.high - centres.low;
    let axis = size.max_position();
    // Halving from here on just reaches the leaves in the room there is.
    let halvings = items.len().div_ceil(leaf).next_power_of_two().ilog2();
    if size[axis] <= 0.0 || depth + halvings >= DEEPEST {
        let middle = items.len() / 2;
        let along = |item: &Item| item.bounds.centre()[axis];
        items.select_nth_unstable_by(middle, |a, b| along(a).total_cmp(&along(b)));
        let (first, second) = items.split_at(middle);
        return (middle, [Part::of(first), Part::of(second)]);
    }
    // Just short of the last bin's end, where the furthest centre would be past it.
    let scale = BINS as f32 * 0.9999 / size[axis];
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "each centre is between the start of the first bin and the end of the last"
    )]
    let bin_of = |item: &Item| {
        let along = item.bounds.centre()[axis] - centres.low[axis];
        ((along * scale) as usize).min(BINS - 1)
    };
    let mut bins = [(Bounds::NOTHING, 0_u32); BINS];
    for item in &*items {
        let (held, count) = &mut bins[bin_of(item)];
        *held = held.with(item.bounds);
        *count += 1;
    }
    // What the bins hold from each one on, and then up to it. The outermost two hold something, so
    // neither part is ever empty.
    let add = |(held, count): (Bounds, u32), bin: (Bounds, u32)| (held.with(bin.0), count + bin.1);
    let cost = |(held, count): (Bounds, u32)| held.area() * count as f32;
    let mut after = [0.0; BINS];
    let mut held = (Bounds::NOTHING, 0);
    for bin in (1..BINS).rev() {
        held = add(held, bins[bin]);
        after[bin] = cost(held);
    }
    let mut best = (f32::INFINITY, 1);
    held = (Bounds::NOTHING, 0);
    for bin in 1..BINS {
        held = add(held, bins[bin - 1]);
        let both = cost(held) + after[bin];
        if both < best.0 {
            best = (both, bin);
        }
    }
    let mut parts = [Part::NOTHING; 2];
    let mut first = 0;
    for at in 0..items.len() {
        let item = items[at];
        let half = usize::from(bin_of(&item) >= best.1);
        parts[half] = parts[half].with(&item);
        if half == 0 {
            items.swap(first, at);
            first += 1;
        }
    }
    (first, parts)
}

/// The same node with what its branches lead to moved: to `nodes` nodes and `items` items further on.
pub(super) fn moved(node: &RayNode, nodes: u32, items: u32) -> RayNode {
    RayNode {
        branches: node.branches.map(|branch| RayBranch {
            leads_to: branch.leads_to
                + if branch.leads_to & LEAF == 0 {
                    nodes
                } else {
                    items
                },
            ..branch
        }),
    }
}

fn number(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// The items of the leaf a branch leads to, if it leads to one.
    pub(in super::super) fn leaf(leads_to: u32) -> Option<std::ops::RangeInclusive<u32>> {
        let first = leads_to & ((1 << MORE_SHIFT) - 1);
        let more = (leads_to & !LEAF) >> MORE_SHIFT;
        (leads_to & LEAF != 0).then_some(first..=first + more)
    }

    fn holds_something(branch: &RayBranch) -> bool {
        assert!(branch.low[0] <= branch.high[0], "a ray would sort its ends");
        branch.low[0] < NOWHERE
    }

    /// Every item a branch holds, and how many nodes the way to the furthest of them has.
    fn held_by(nodes: &[RayNode], leads_to: u32) -> (Vec<u32>, u32) {
        if let Some(items) = leaf(leads_to) {
            return (items.collect(), 0);
        }
        let mut items = Vec::new();
        let mut deepest = 0;
        for branch in nodes[leads_to as usize].branches {
            if !holds_something(&branch) {
                continue;
            }
            let (held, depth) = held_by(nodes, branch.leads_to);
            items.extend(held);
            deepest = deepest.max(depth);
        }
        (items, deepest + 1)
    }

    fn check(boxes: &[Bounds], leaf: usize) -> Tree {
        let tree = grow(boxes, leaf);
        let (mut items, deepest) = held_by(&tree.nodes, 0);
        assert!(deepest <= DEEPEST, "{deepest} nodes deep");
        items.sort_unstable();
        assert_eq!(items, (0..number(boxes.len())).collect::<Vec<_>>());
        let mut order = tree.order.clone();
        order.sort_unstable();
        assert_eq!(order, items, "each item has one place");
        for node in &tree.nodes {
            for branch in node.branches.iter().filter(|each| holds_something(each)) {
                for item in held_by(&tree.nodes, branch.leads_to).0 {
                    let inside = boxes[tree.order[item as usize] as usize];
                    assert!(inside.low.cmpge(Vec3::from_array(branch.low)).all());
                    assert!(inside.high.cmple(Vec3::from_array(branch.high)).all());
                }
            }
        }
        tree
    }

    fn unit_box(centre: Vec3) -> Bounds {
        Bounds {
            low: centre - 0.5,
            high: centre + 0.5,
        }
    }

    #[test]
    fn a_tree_holds_each_item_once_in_boxes_that_hold_it() {
        assert_eq!(check(&[], 1).nodes.len(), 1);
        assert_eq!(check(&[unit_box(Vec3::ONE)], 1).nodes.len(), 1);
        // A town: rows of houses on a ground that is far larger than all of them.
        let mut town: Vec<_> = (0..900_u16)
            .map(|at| {
                let at = f32::from(at);
                unit_box(Vec3::new(
                    (at * 0.618).fract() * 300.0,
                    (at * 0.414).fract() * 12.0,
                    (at * 0.732).fract() * 300.0,
                ))
            })
            .collect();
        town.push(Bounds {
            low: Vec3::new(-32_000.0, -1.0, -32_000.0),
            high: Vec3::new(32_000.0, 0.0, 32_000.0),
        });
        for leaf in [1, 4] {
            check(&town, leaf);
        }
    }

    #[test]
    fn a_crowd_in_one_place_and_a_row_that_thins_out_stay_shallow() {
        check(&vec![unit_box(Vec3::ZERO); 3000], 1);
        // Each is nearly half as far out again as the last, so parting by size takes a few at a time.
        let row: Vec<_> = (0..100_u8)
            .map(|at| unit_box(Vec3::X * 1.4_f32.powi(i32::from(at))))
            .collect();
        check(&row, 1);
    }
}
