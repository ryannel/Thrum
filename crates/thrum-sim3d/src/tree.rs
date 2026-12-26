//! Deterministic broad phase over caller-supplied boxes.

use std::cmp::Ordering;

use thrum_core::profile::Number;

use crate::{Shape, SweepGap, Vector3, convex::Solid, n};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Bounds {
    pub(crate) min: Vector3,
    pub(crate) max: Vector3,
}

impl Bounds {
    pub(crate) fn point(point: Vector3) -> Self {
        Self {
            min: point,
            max: point,
        }
    }

    pub(crate) fn shape(shape: Shape) -> Self {
        match shape {
            Shape::Sphere { center, radius } => Self::point(center).widen(radius),
            Shape::Capsule {
                ends: [a, b],
                radius,
            } => Self::point(a).union(Self::point(b)).widen(radius),
            Shape::Cuboid { center, half_edges } => {
                let extent = half_edges
                    .into_iter()
                    .map(abs)
                    .fold(Vector3::ZERO, |a, b| a + b);
                Self {
                    min: center - extent,
                    max: center + extent,
                }
            }
            Shape::Hull { .. } => {
                let solid = Solid::new(shape, Vector3::ZERO);
                let corners = solid.corners().iter().map(|&corner| Self::point(corner));
                corners
                    .reduce(Self::union)
                    .unwrap_or(Self::point(Vector3::ZERO))
            }
            Shape::Triangle { corners: [a, b, c] } => {
                Self::point(a).union(Self::point(b)).union(Self::point(c))
            }
        }
    }

    pub(crate) fn union(self, other: Self) -> Self {
        Self {
            min: components(self.min, other.min, Number::min),
            max: components(self.max, other.max, Number::max),
        }
    }

    pub(crate) fn widen(self, margin: Number) -> Self {
        let extent = Vector3::new(margin, margin, margin);
        Self {
            min: self.min - extent,
            max: self.max + extent,
        }
    }

    pub(crate) fn padded(self) -> Self {
        // Twice the contact tolerance covers endpoint allowance and rounding
        // in both boxes, including bounds formed at a face of the domain.
        self.widen(n(2) * SweepGap::Tolerance.units())
    }

    fn center(self) -> Vector3 {
        (self.min + self.max) / n(2)
    }

    /// Closed overlap on all three axes, with no tolerance.
    pub(crate) fn reaches(self, query: Self) -> bool {
        self.intersects(query)
    }

    /// Half its size on each axis.
    fn half(self) -> Vector3 {
        (self.max - self.min) / n(2)
    }

    fn intersects(self, query: Self) -> bool {
        self.min.x <= query.max.x
            && self.max.x >= query.min.x
            && self.min.y <= query.max.y
            && self.max.y >= query.min.y
            && self.min.z <= query.max.z
            && self.max.z >= query.min.z
    }
}

/// What a question about boxes reaches: a box, and for a motion only what lies along its way.
#[derive(Clone, Copy)]
pub(crate) struct Reach {
    pub(crate) bounds: Bounds,
    way: Option<Way>,
}

/// The way of a box's middle, for a box that is moved.
#[derive(Clone, Copy)]
struct Way {
    start: Vector3,
    motion: Vector3,
    half: Vector3,
}

impl From<Bounds> for Reach {
    fn from(bounds: Bounds) -> Self {
        Self::still(bounds)
    }
}

impl Reach {
    pub(crate) fn still(bounds: Bounds) -> Self {
        Self { bounds, way: None }
    }

    /// What a box reaches as it moves.
    pub(crate) fn along(from: Bounds, motion: Vector3) -> Self {
        let to = Bounds {
            min: from.min + motion,
            max: from.max + motion,
        };
        Self {
            bounds: from.union(to),
            way: Some(Way {
                start: from.center(),
                motion,
                half: from.half(),
            }),
        }
    }

    /// The same question in a frame whose axes and origin these rows give.
    pub(crate) fn seen_from(self, origin: Vector3, rows: [Vector3; 3]) -> Self {
        let turned = |v: Vector3| Vector3::new(rows[0].dot(v), rows[1].dot(v), rows[2].dot(v));
        let sizes = rows.map(abs);
        let sized = |v: Vector3| Vector3::new(sizes[0].dot(v), sizes[1].dot(v), sizes[2].dot(v));
        let boxed = |bounds: Bounds| {
            let (middle, half) = (turned(bounds.center() - origin), sized(bounds.half()));
            Bounds {
                min: middle - half,
                max: middle + half,
            }
        };
        let Some(way) = self.way else {
            return Self::still(boxed(self.bounds));
        };
        let start = boxed(Bounds {
            min: way.start - way.half,
            max: way.start + way.half,
        });
        Self::along(start, turned(way.motion))
    }

    /// A little more than this, which makes up for the rounding of a change of frame.
    pub(crate) fn padded(mut self) -> Self {
        let before = self.bounds;
        self.bounds = before.padded();
        if let Some(way) = &mut self.way {
            way.half = way.half + (before.min - self.bounds.min);
        }
        self
    }

    /// Whether the moving box may meet this one on its way. The boxes of a tree have a margin that
    /// is far wider than what rounding could take from the answer.
    fn meets(&self, bounds: Bounds) -> bool {
        if !bounds.intersects(self.bounds) {
            return false;
        }
        let Some(way) = self.way else {
            return true;
        };
        let (mut from, mut to) = (Number::ZERO, Number::ONE);
        for (start, motion, half, low, high) in [
            (
                way.start.x,
                way.motion.x,
                way.half.x,
                bounds.min.x,
                bounds.max.x,
            ),
            (
                way.start.y,
                way.motion.y,
                way.half.y,
                bounds.min.y,
                bounds.max.y,
            ),
            (
                way.start.z,
                way.motion.z,
                way.half.z,
                bounds.min.z,
                bounds.max.z,
            ),
        ] {
            // A motion too small to part two boxes on this axis is judged by the bounds above.
            if motion.abs() <= Number::ONE / n(1 << 16) {
                continue;
            }
            let enter = (low - half - start) / motion;
            let leave = (high + half - start) / motion;
            from = from.max(enter.min(leave));
            to = to.min(enter.max(leave));
        }
        from <= to
    }
}

fn components(a: Vector3, b: Vector3, f: impl Fn(Number, Number) -> Number) -> Vector3 {
    Vector3::new(f(a.x, b.x), f(a.y, b.y), f(a.z, b.z))
}

fn abs(v: Vector3) -> Vector3 {
    Vector3::new(v.x.abs(), v.y.abs(), v.z.abs())
}

// Bounds and distance/fraction keys are finite by construction. In particular
// both zero encodings compare equal so slot is the tie-breaker at zero.
pub(crate) fn compare(a: Number, b: Number) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

#[derive(Clone, Copy)]
struct Entry {
    bounds: Bounds,
    center: Vector3,
    payload: usize,
}

enum Children {
    Leaf(usize),
    Branch { left: usize, right: usize },
}

struct Node {
    bounds: Bounds,
    children: Children,
}

#[derive(Default)]
pub(crate) struct Tree {
    entries: Vec<Entry>,
    nodes: Vec<Node>,
}

impl Tree {
    // List position breaks partition ties even for coincident boxes.
    pub(crate) fn build(&mut self, entries: impl ExactSizeIterator<Item = Bounds>) {
        self.entries.clear();
        self.entries.reserve(entries.len());
        self.entries
            .extend(entries.enumerate().map(|(payload, bounds)| Entry {
                bounds: bounds.padded(),
                center: bounds.center(),
                payload,
            }));
        self.nodes.clear();
        if !self.entries.is_empty() {
            self.nodes.reserve(2 * self.entries.len() - 1);
            build_branch(&mut self.nodes, &mut self.entries);
        }
    }

    pub(crate) fn visit(&self, query: Bounds, leaf: impl FnMut(usize)) -> usize {
        self.visit_reach(&Reach::still(query), leaf)
    }

    pub(crate) fn visit_reach(&self, query: &Reach, mut leaf: impl FnMut(usize)) -> usize {
        let mut examined = 0;
        if !self.nodes.is_empty() {
            self.visit_node(0, query, &mut examined, &mut leaf);
        }
        examined
    }

    fn visit_node(
        &self,
        index: usize,
        query: &Reach,
        examined: &mut usize,
        leaf: &mut impl FnMut(usize),
    ) {
        let node = &self.nodes[index];
        *examined += 1;
        if !query.meets(node.bounds) {
            return;
        }
        match node.children {
            Children::Leaf(payload) => leaf(payload),
            Children::Branch { left, right } => {
                self.visit_node(left, query, examined, leaf);
                self.visit_node(right, query, examined, leaf);
            }
        }
    }
}

fn build_branch(nodes: &mut Vec<Node>, entries: &mut [Entry]) -> usize {
    let index = nodes.len();
    let first = entries[0];
    nodes.push(Node {
        bounds: first.bounds,
        children: Children::Leaf(first.payload),
    });
    if entries.len() == 1 {
        return index;
    }

    let centers = entries
        .iter()
        .skip(1)
        .fold(Bounds::point(first.center), |bounds, entry| {
            bounds.union(Bounds::point(entry.center))
        });
    let extent = centers.max - centers.min;
    let coordinate = if extent.x >= extent.y && extent.x >= extent.z {
        |v: Vector3| v.x
    } else if extent.y >= extent.z {
        |v: Vector3| v.y
    } else {
        |v: Vector3| v.z
    };

    let middle = entries.len() / 2;
    entries.select_nth_unstable_by(middle, |a, b| {
        compare(coordinate(a.center), coordinate(b.center)).then(a.payload.cmp(&b.payload))
    });
    let (left, right) = entries.split_at_mut(middle);
    let left = build_branch(nodes, left);
    let right = build_branch(nodes, right);
    nodes[index] = Node {
        bounds: nodes[left].bounds.union(nodes[right].bounds),
        children: Children::Branch { left, right },
    };
    index
}
