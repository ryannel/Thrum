//! A tree of boxes, so that a ray tests a few of many things.
//!
//! One kind of tree serves both levels: the things of a scene, and the triangles of one mesh. Each
//! node holds the boxes of the two ways on, so a ray reads one node to choose between them.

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
/// Where the box round nothing starts and ends. No ray meets it, and it can still be multiplied by
/// the inverse of a direction.
const NOWHERE: f32 = 1e15;
/// Places on each axis at which a set of items may be parted.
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
        points.into_iter().fold(Self::NOTHING, |all, point| Self {
            low: all.low.min(point),
            high: all.high.max(point),
        })
    }

    pub(super) fn with(self, other: Self) -> Self {
        Self {
            low: self.low.min(other.low),
            high: self.high.max(other.high),
        }
    }

    pub(super) fn is_nothing(self) -> bool {
        self.low.x > self.high.x
    }

    /// Half the box's surface. A ray's chance of meeting the box goes by it.
    fn area(self) -> f32 {
        if self.is_nothing() {
            return 0.0;
        }
        let size = self.high - self.low;
        size.x * size.y + size.y * size.z + size.z * size.x
    }

    pub(super) fn branch(self, leads_to: u32) -> RayBranch {
        RayBranch {
            low: self.low.to_array(),
            leads_to,
            high: self.high.to_array(),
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

/// Items of the order that still wait for their node.
struct Waiting {
    /// The node and the branch that lead to them, or none for the root.
    from: Option<(usize, usize)>,
    items: std::ops::Range<usize>,
    depth: u32,
}

/// Make a tree over `boxes` with at most `leaf` of them in each leaf. The first node is the root,
/// and there always is one.
pub(super) fn grow(boxes: &[Bounds], leaf: usize) -> Tree {
    debug_assert!((1..=LEAF_MOST).contains(&leaf) && boxes.len() < 1 << MORE_SHIFT);
    let mut order: Vec<u32> = (0..number(boxes.len())).collect();
    let mut nodes = Vec::with_capacity(boxes.len().max(1));
    let mut waiting = vec![Waiting {
        from: None,
        items: 0..boxes.len(),
        depth: 0,
    }];
    while let Some(Waiting { from, items, depth }) = waiting.pop() {
        let at = nodes.len();
        if let Some((node, branch)) = from {
            let node: &mut RayNode = &mut nodes[node];
            node.branches[branch].leads_to = number(at);
        }
        // A tree of one leaf has a node too, so that a ray reads every tree alike.
        let first = if items.len() <= leaf {
            items.len()
        } else {
            part(boxes, &mut order[items.clone()], depth, leaf)
        };
        let middle = items.start + first;
        let halves = [items.start..middle, middle..items.end];
        let branches = halves.clone().map(|half| {
            let bounds = order[half.clone()]
                .iter()
                .fold(Bounds::NOTHING, |all, &item| all.with(boxes[item as usize]));
            let more = number(half.len().saturating_sub(1));
            bounds.branch(LEAF | more << MORE_SHIFT | number(half.start))
        });
        nodes.push(RayNode { branches });
        // The last to wait is the first to go on, so the first branch follows its node in memory.
        for (branch, half) in halves.into_iter().enumerate().rev() {
            if half.len() > leaf {
                waiting.push(Waiting {
                    from: Some((at, branch)),
                    items: half,
                    depth: depth + 1,
                });
            }
        }
    }
    Tree { nodes, order }
}

/// Order `items` in two parts that rays are least likely to need together, and say how many are in
/// the first. Neither part is empty.
fn part(boxes: &[Bounds], items: &mut [u32], depth: u32, leaf: usize) -> usize {
    let centre = |item: u32| {
        let each = boxes[item as usize];
        each.low + each.high
    };
    let spread = Bounds::round(items.iter().map(|&item| centre(item)));
    let size = spread.high - spread.low;
    // Halving from here on just reaches the leaves in the room there is.
    let halvings = items.len().div_ceil(leaf).next_power_of_two().ilog2();
    if size.max_element() <= 0.0 || depth + halvings >= DEEPEST {
        let middle = items.len() / 2;
        let axis = size.max_position();
        items.select_nth_unstable_by(middle, |&a, &b| centre(a)[axis].total_cmp(&centre(b)[axis]));
        return middle;
    }
    let scale = Vec3::from_array(size.to_array().map(|size| {
        if size > 0.0 {
            // Just short of the last bin's end, where the furthest centre would be past it.
            BINS as f32 * 0.9999 / size
        } else {
            0.0
        }
    }));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "each centre is between the start of the first bin and the end of the last"
    )]
    let bins_of = |item: u32| {
        let at = (centre(item) - spread.low) * scale;
        at.to_array().map(|at| at as usize)
    };
    let mut bins = [[(Bounds::NOTHING, 0_u32); BINS]; 3];
    for &item in &*items {
        let at = bins_of(item);
        for axis in 0..3 {
            let (held, count) = &mut bins[axis][at[axis].min(BINS - 1)];
            *held = held.with(boxes[item as usize]);
            *count += 1;
        }
    }
    let mut best = (f32::INFINITY, 0, 0);
    for (axis, bins) in bins.iter().enumerate() {
        let mut after = [(Bounds::NOTHING, 0); BINS];
        for bin in (1..BINS).rev() {
            let (bounds, count) = after.get(bin + 1).copied().unwrap_or((Bounds::NOTHING, 0));
            after[bin] = (bounds.with(bins[bin].0), count + bins[bin].1);
        }
        let mut before = (Bounds::NOTHING, 0);
        for bin in 1..BINS {
            before = (before.0.with(bins[bin - 1].0), before.1 + bins[bin - 1].1);
            if before.1 == 0 || after[bin].1 == 0 {
                continue;
            }
            let cost = [before, after[bin]]
                .map(|(bounds, count)| bounds.area() * count as f32)
                .iter()
                .sum::<f32>();
            if cost < best.0 {
                best = (cost, axis, bin);
            }
        }
    }
    let (_, axis, bin) = best;
    let mut first = 0;
    for at in 0..items.len() {
        if bins_of(items[at])[axis] < bin {
            items.swap(first, at);
            first += 1;
        }
    }
    first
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

    /// Every item a branch holds, and how many nodes the way to the furthest of them has.
    fn held_by(nodes: &[RayNode], leads_to: u32) -> (Vec<u32>, u32) {
        if let Some(items) = leaf(leads_to) {
            return (items.collect(), 0);
        }
        let mut items = Vec::new();
        let mut deepest = 0;
        for branch in nodes[leads_to as usize].branches {
            if branch.low[0] > branch.high[0] {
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
            for branch in node
                .branches
                .iter()
                .filter(|each| each.low[0] <= each.high[0])
            {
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
        // Each is ten times as far out as the last, so parting by size takes one at a time.
        let row: Vec<_> = (0..200_u8)
            .map(|at| unit_box(Vec3::X * 1.4_f32.powi(i32::from(at))))
            .collect();
        check(&row, 1);
    }
}
