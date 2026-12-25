//! The spheres of the heaped cells in view, kept from one refresh to the next.
//!
//! The clouds are drawn again a strip or a part at a time, many times a second, and each time from
//! the same cells. A cell's spheres do not change while it lives, so they are worked out when it
//! first shows. Every refresh adds the cell's strength and rise of the moment.
use std::collections::{HashMap, hash_map::Entry};
use thrum_cloud_model::{Field, HeapedCell, HeapedShape};

/// Spheres kept before those that the present refresh does not show are dropped, about 8 MiB.
const MOST_SPHERES: usize = 1 << 18;

/// How far a sphere may miss a lattice point and still be kept, in metres. The exact test follows.
const SLACK: f64 = 0.01;

struct Kept {
    shape: HeapedShape,
    refresh: u64,
}

/// The points at which a reader samples the cells: cell centres of this spacing about an origin.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Lattice {
    pub(crate) spacing: f64,
    pub(crate) origin: [f64; 2],
}

impl Lattice {
    /// Whether `other` samples the same points, wherever its own origin is.
    fn covers(self, other: Self) -> bool {
        self.spacing.total_cmp(&other.spacing).is_eq()
            && (0..2).all(|axis| {
                let steps = (other.origin[axis] - self.origin[axis]) / self.spacing;
                (steps - steps.round()).abs() * self.spacing < 0.5 * SLACK
            })
    }

    /// Whether a circle holds any of the points.
    fn meets(self, centre: [f64; 2], radius: f64) -> bool {
        let gap: [f64; 2] = std::array::from_fn(|axis| {
            let local = (centre[axis] - self.origin[axis]) / self.spacing;
            (local - (local.floor() + 0.5)) * self.spacing
        });
        gap[0].hypot(gap[1]) <= radius + SLACK
    }
}

/// The shapes of one reader, whose field never changes.
#[derive(Default)]
pub(crate) struct CellShapes {
    kept: HashMap<[i64; 3], Kept>,
    spheres: usize,
    refresh: u64,
    lattice: Option<Lattice>,
    #[cfg(test)]
    made: u64,
}

impl CellShapes {
    /// Begin a refresh by a reader that sees only the points of `lattice`, or every point.
    /// Spheres between the points are not kept: a distant map has far more of those than others.
    pub(crate) fn begin(&mut self, lattice: Option<Lattice>) {
        self.refresh += 1;
        let same = match (self.lattice, lattice) {
            (Some(old), Some(new)) => old.covers(new),
            (old, new) => old == new,
        };
        if !same {
            self.kept.clear();
            self.spheres = 0;
            self.lattice = lattice;
        }
    }

    /// The shape of a cell, worked out unless it is kept.
    pub(crate) fn of(&mut self, field: &Field, cell: &HeapedCell) -> &HeapedShape {
        if self.spheres > MOST_SPHERES {
            let refresh = self.refresh;
            self.kept.retain(|_, kept| kept.refresh == refresh);
            self.spheres = self
                .kept
                .values()
                .map(|kept| kept.shape.spheres.len())
                .sum();
        }
        let refresh = self.refresh;
        let kept = match self.kept.entry(cell.identity()) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let mut shape = field.heaped_shape(cell);
                if let Some(lattice) = self.lattice {
                    shape.spheres.retain(|sphere| {
                        lattice.meets([sphere.centre[0], sphere.centre[2]], sphere.radius)
                    });
                    shape.spheres.shrink_to_fit();
                }
                self.spheres += shape.spheres.len();
                #[cfg(test)]
                {
                    self.made += 1;
                }
                entry.insert(Kept { shape, refresh })
            }
        };
        kept.refresh = refresh;
        &kept.shape
    }
}

#[cfg(test)]
mod tests;
