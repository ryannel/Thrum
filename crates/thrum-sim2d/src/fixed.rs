use thrum_core::profile::{Number as N, Vector};

use crate::{QueryError, Shape};

mod box_union;

/// Fixed shapes indexed by their bounds, identified by their input positions.
/// The index can be shared by every world tick with the same fixed shapes.
#[derive(Debug, Default)]
pub struct FixedCollision {
    nodes: Vec<Node>,
}

#[derive(Clone, Copy, Debug)]
struct Bounds {
    min: Vector,
    max: Vector,
}

impl Bounds {
    fn of(shape: Shape) -> Self {
        let (min, max) = shape.bounds();
        Self { min, max }
    }

    fn cover(self, other: Self) -> Self {
        Self {
            min: Vector {
                x: self.min.x.min(other.min.x),
                y: self.min.y.min(other.min.y),
            },
            max: Vector {
                x: self.max.x.max(other.max.x),
                y: self.max.y.max(other.max.y),
            },
        }
    }

    fn overlaps(self, other: Self) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
    }

    fn scale(self) -> N {
        self.min
            .x
            .abs()
            .max(self.min.y.abs())
            .max(self.max.x.abs())
            .max(self.max.y.abs())
    }

    fn expanded(self, pad: N) -> Self {
        Self {
            min: Vector {
                x: self.min.x - pad,
                y: self.min.y - pad,
            },
            max: Vector {
                x: self.max.x + pad,
                y: self.max.y + pad,
            },
        }
    }
}

#[derive(Debug)]
struct Node {
    bounds: Bounds,
    kind: Kind,
}

#[derive(Debug)]
enum Kind {
    Shape(usize),
    Split { left: usize, right: usize },
}

impl FixedCollision {
    /// Build from fixed shapes in recipe order.
    ///
    /// # Errors
    /// A shape lies outside the spatial query domain or has inverted bounds.
    pub fn new(shapes: impl IntoIterator<Item = Shape>) -> Result<Self, QueryError> {
        let mut entries = shapes
            .into_iter()
            .enumerate()
            .map(|(index, shape)| {
                if shape.valid() {
                    Ok((index, Bounds::of(shape)))
                } else {
                    Err(QueryError::Query)
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut result = Self {
            nodes: Vec::with_capacity(entries.len().saturating_mul(2)),
        };
        if !entries.is_empty() {
            result.split(&mut entries);
        }
        Ok(result)
    }

    fn split(&mut self, entries: &mut [(usize, Bounds)]) -> usize {
        let bounds = entries
            .iter()
            .map(|&(_, bounds)| bounds)
            .reduce(Bounds::cover)
            .expect("nonempty collision branch");
        let index = self.nodes.len();
        self.nodes.push(Node {
            bounds,
            kind: Kind::Shape(entries[0].0),
        });
        if entries.len() > 1 {
            let wider = bounds.max.x - bounds.min.x >= bounds.max.y - bounds.min.y;
            let centre = |bounds: Bounds| {
                if wider {
                    bounds.min.x + bounds.max.x
                } else {
                    bounds.min.y + bounds.max.y
                }
            };
            let middle = entries.len() / 2;
            entries.select_nth_unstable_by(middle, |&(a, first), &(b, second)| {
                centre(first)
                    .partial_cmp(&centre(second))
                    .expect("finite bounds")
                    .then(a.cmp(&b))
            });
            let (left, right) = entries.split_at_mut(middle);
            let left = self.split(left);
            let right = self.split(right);
            self.nodes[index].kind = Kind::Split { left, right };
        }
        index
    }

    /// Visit the shape positions whose bounds intersect the swept bounds.
    /// The traversal uses no heap storage. Break ties by input position.
    pub fn visit(&self, minimum: Vector, maximum: Vector, mut visit: impl FnMut(usize)) {
        if let Some(root) = self.nodes.first() {
            let query = Bounds {
                min: minimum,
                max: maximum,
            };
            let pad = query.scale().max(root.bounds.scale()).max(N::ONE) * crate::CONTACT_TOLERANCE;
            self.visit_branch(0, query.expanded(pad), &mut visit);
        }
    }

    fn visit_branch(&self, index: usize, query: Bounds, visit: &mut impl FnMut(usize)) {
        let node = &self.nodes[index];
        if node.bounds.overlaps(query) {
            match node.kind {
                Kind::Shape(shape) => visit(shape),
                Kind::Split { left, right } => {
                    self.visit_branch(left, query, visit);
                    self.visit_branch(right, query, visit);
                }
            }
        }
    }
}
