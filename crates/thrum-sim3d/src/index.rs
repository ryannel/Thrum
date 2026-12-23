use std::{cmp::Ordering, fmt};

use thrum_core::profile::{Number, StateEncode};

use crate::{
    QueryError, RayHit, Shape, SweepGap, SweepHit, Vector3,
    pair::near_pair,
    predicates::squared_gap,
    query::{Hits, center},
    ray::{ray_validated, validate_ray},
    shape::validate_point,
    sweep::{sweep_validated, validate_motions},
    tree::{Bounds, Tree, compare},
};

/// One collider in a layer, identified by its slot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Collider {
    /// Unique slot within this layer.
    pub slot: u32,
    /// A sphere, capsule or cuboid in world coordinates.
    pub shape: Shape,
}

/// Why a collider index refused a replacement list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildError {
    /// The slot is equal to or below the preceding slot.
    SlotOrder(u32),
    /// The slot contains a triangle rather than a sphere, capsule or cuboid.
    Triangle(u32),
    /// The shape at this slot is invalid.
    InvalidShape(u32, QueryError),
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SlotOrder(slot) => write!(f, "collider slot {slot} does not ascend"),
            Self::Triangle(slot) => write!(f, "collider slot {slot} contains a triangle"),
            Self::InvalidShape(slot, error) => write!(f, "collider slot {slot}: {error}"),
        }
    }
}

impl std::error::Error for BuildError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidShape(_, error) => Some(error),
            _ => None,
        }
    }
}

/// Work done by an individual query.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QueryCounts {
    /// Tree boxes tested against the query, including inner boxes and leaves.
    pub boxes_examined: usize,
    /// Narrow-phase tests, including centre distance tests for nearest queries.
    pub pair_tests: usize,
}

/// A collider found by an overlap or a nearest query.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Neighbor {
    /// Slot of the collider.
    pub slot: u32,
    /// Squared distance from the query centre or point to the collider centre.
    pub distance_squared: Number,
}

/// A ray or sweep answer paired with the slot it hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IndexedHit<T> {
    /// Slot of the struck collider.
    pub slot: u32,
    /// The pair test's contact.
    pub hit: T,
}

/// Which ray hits to return.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RayMode {
    /// Every hit.
    All,
    /// Only the first hit.
    First,
}

/// Which sweep hits to return.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SweepMode {
    /// Every hit.
    All,
    /// Only the first hit, including a contact at the start.
    First,
    /// All initial contacts and the earliest hit with a positive fraction.
    FirstAlongPath,
}

/// A rebuildable collider index for one layer.
///
/// Successful queries replace the caller's answers and retain their capacity.
/// Answers are ordered by distance or fraction, with ascending slot breaking ties.
#[derive(Default)]
pub struct ColliderIndex {
    colliders: Vec<Collider>,
    tree: Tree,
}

impl ColliderIndex {
    /// Replace the contents with a list in strictly ascending slot order.
    ///
    /// # Errors
    /// Reports the first invalid slot and preserves the previous index on refusal.
    pub fn build(&mut self, colliders: &[Collider]) -> Result<(), BuildError> {
        let mut previous = None;
        for &Collider { slot, shape } in colliders {
            if previous.is_some_and(|prior| prior >= slot) {
                return Err(BuildError::SlotOrder(slot));
            }
            if matches!(shape, Shape::Triangle { .. }) {
                return Err(BuildError::Triangle(slot));
            }
            shape
                .validate()
                .map_err(|error| BuildError::InvalidShape(slot, error))?;
            previous = Some(slot);
        }

        self.tree
            .build(colliders.iter().map(|entry| Bounds::shape(entry.shape)));
        self.colliders.clear();
        self.colliders.extend_from_slice(colliders);
        Ok(())
    }

    /// Find every collider touching or crossing the query shape.
    ///
    /// # Errors
    /// Returns the input fault if the query shape is invalid.
    pub fn overlap(
        &self,
        shape: Shape,
        omit: Option<u32>,
        out: &mut Vec<Neighbor>,
    ) -> Result<QueryCounts, QueryError> {
        shape.validate()?;
        let point = center(shape);
        out.clear();
        let counts = self.visit(Bounds::shape(shape), omit.as_slice(), |collider| {
            if near_pair(shape, collider.shape, Number::ZERO).is_some() {
                out.push(neighbor(collider, point));
            }
        });
        sort_neighbors(out);
        Ok(counts)
    }

    /// Find up to `k` collider centres within the inclusive radius of a point.
    ///
    /// # Errors
    /// Returns the input fault if the point or radius is invalid.
    pub fn nearest(
        &self,
        point: Vector3,
        radius: Number,
        k: usize,
        omit: Option<u32>,
        out: &mut Vec<Neighbor>,
    ) -> Result<QueryCounts, QueryError> {
        validate_point(point)?;
        if !radius.is_finite() {
            return Err(QueryError::NonFinite);
        }
        if radius < Number::ZERO {
            return Err(QueryError::NegativeRadius);
        }
        out.clear();
        if k == 0 {
            return Ok(QueryCounts::default());
        }
        let radius_squared = radius * radius;
        let tiny_radius = radius_squared < Number::literal(f32::MIN_POSITIVE);
        let counts = self.visit(
            Bounds::point(point).widen(radius),
            omit.as_slice(),
            |collider| {
                let center = center(collider.shape);
                let offset = center - point;
                let distance_squared = offset.dot(offset);
                // A rounded square can vanish before the distance does.
                let within = if tiny_radius {
                    squared_gap(center, point, radius) <= Number::ZERO
                } else {
                    distance_squared <= radius_squared
                };
                if within {
                    out.push(Neighbor {
                        slot: collider.slot,
                        distance_squared,
                    });
                }
            },
        );
        if out.len() > k {
            out.select_nth_unstable_by(k, |a, b| neighbor_order(*a, *b));
            out.truncate(k);
        }
        sort_neighbors(out);
        Ok(counts)
    }

    /// Cast a ray along the entire supplied motion.
    ///
    /// # Errors
    /// Returns the input fault if the start or motion is invalid.
    pub fn ray(
        &self,
        start: Vector3,
        motion: Vector3,
        mode: RayMode,
        omit: Option<u32>,
        out: &mut Vec<IndexedHit<RayHit>>,
    ) -> Result<QueryCounts, QueryError> {
        validate_ray(start, motion)?;
        let bounds = Bounds::point(start).union(Bounds::point(start + motion));
        let selection = match mode {
            RayMode::All => SweepMode::All,
            RayMode::First => SweepMode::First,
        };
        let mut hits = Hits::new(out, selection, |entry: IndexedHit<RayHit>| {
            (entry.hit.fraction, entry.slot)
        });
        let counts = self.visit(bounds, omit.as_slice(), |collider| {
            if let Some(hit) = ray_validated(start, motion, collider.shape) {
                hits.push(IndexedHit {
                    slot: collider.slot,
                    hit,
                });
            }
        });
        hits.finish();
        Ok(counts)
    }

    /// Sweep a shape along the entire supplied motion.
    ///
    /// # Errors
    /// Returns the input fault if the moving shape or motion is invalid.
    pub fn sweep(
        &self,
        shape: Shape,
        motion: Vector3,
        gap: SweepGap,
        mode: SweepMode,
        omit: Option<u32>,
        out: &mut Vec<IndexedHit<SweepHit>>,
    ) -> Result<QueryCounts, QueryError> {
        shape.validate()?;
        validate_motions(shape, motion, None, gap)?;
        let bounds = Bounds::shape(shape).union(Bounds::shape(shape.translated(motion)));
        let mut hits = Hits::new(out, mode, |entry: IndexedHit<SweepHit>| {
            (entry.hit.fraction, entry.slot)
        });
        let counts = self.visit(bounds, omit.as_slice(), |collider| {
            if let Some(hit) = sweep_validated(shape, motion, collider.shape, Vector3::ZERO, gap) {
                hits.push(IndexedHit {
                    slot: collider.slot,
                    hit,
                });
            }
        });
        hits.finish();
        Ok(counts)
    }

    /// Colliders in ascending slot order.
    #[must_use]
    pub fn colliders(&self) -> &[Collider] {
        &self.colliders
    }

    /// Give every collider within a gap of the query shape, in the index's fixed order.
    ///
    /// # Errors
    /// Returns the input fault if the query shape is invalid.
    pub fn each_near(
        &self,
        shape: Shape,
        gap: Number,
        mut found: impl FnMut(u32),
    ) -> Result<(), QueryError> {
        shape.validate()?;
        self.visit(Bounds::shape(shape).widen(gap), &[], |collider| {
            if near_pair(shape, collider.shape, gap).is_some() {
                found(collider.slot);
            }
        });
        Ok(())
    }

    /// Give every ray hit, in the index's fixed order.
    ///
    /// # Errors
    /// Returns the input fault if the start or motion is invalid.
    pub fn each_ray(
        &self,
        start: Vector3,
        motion: Vector3,
        mut hit: impl FnMut(u32, RayHit),
    ) -> Result<(), QueryError> {
        validate_ray(start, motion)?;
        let bounds = Bounds::point(start).union(Bounds::point(start + motion));
        self.visit(bounds, &[], |collider| {
            if let Some(found) = ray_validated(start, motion, collider.shape) {
                hit(collider.slot, found);
            }
        });
        Ok(())
    }

    /// Give every hit of a sweep to the contact tolerance, in the index's fixed order.
    ///
    /// # Errors
    /// Returns the input fault if the moving shape or motion is invalid.
    pub fn each_sweep(
        &self,
        shape: Shape,
        motion: Vector3,
        mut hit: impl FnMut(u32, SweepHit),
    ) -> Result<(), QueryError> {
        let gap = SweepGap::Tolerance;
        shape.validate()?;
        validate_motions(shape, motion, None, gap)?;
        let bounds = Bounds::shape(shape).union(Bounds::shape(shape.translated(motion)));
        self.visit(bounds, &[], |collider| {
            if let Some(found) = sweep_validated(shape, motion, collider.shape, Vector3::ZERO, gap)
            {
                hit(collider.slot, found);
            }
        });
        Ok(())
    }

    /// Give the slot of every collider whose own bounds reach the closed box from `min` to
    /// `max`, once each, in the index's fixed order.
    ///
    /// The bounds are tested as they are, on all three axes and with no tolerance. A caller with
    /// its own test for a pair uses this to find the pairs worth testing.
    pub fn visit_bounds(&self, min: Vector3, max: Vector3, mut visit: impl FnMut(u32)) {
        let query = Bounds { min, max };
        self.tree.visit(query, |position| {
            let collider = self.colliders[position];
            if Bounds::shape(collider.shape).reaches(query) {
                visit(collider.slot);
            }
        });
    }

    pub(crate) fn visit(
        &self,
        bounds: Bounds,
        omit: &[u32],
        mut test: impl FnMut(Collider),
    ) -> QueryCounts {
        let mut pair_tests = 0;
        let boxes_examined = self.tree.visit(bounds, |position| {
            let collider = self.colliders[position];
            if !omit.contains(&collider.slot) {
                pair_tests += 1;
                test(collider);
            }
        });
        QueryCounts {
            boxes_examined,
            pair_tests,
        }
    }
}

fn neighbor(collider: Collider, point: Vector3) -> Neighbor {
    let offset = center(collider.shape) - point;
    Neighbor {
        slot: collider.slot,
        distance_squared: offset.dot(offset),
    }
}

fn sort_neighbors(out: &mut [Neighbor]) {
    out.sort_unstable_by(|a, b| neighbor_order(*a, *b));
}

fn neighbor_order(a: Neighbor, b: Neighbor) -> Ordering {
    compare(a.distance_squared, b.distance_squared).then(a.slot.cmp(&b.slot))
}
