mod heightfield;
mod piece;
mod source;

pub use heightfield::{HeightTiles, Heightfield, TILE_CELLS};
pub use piece::{MeshPlacement, MeshShape, Piece, PieceBuilder};
pub use source::{MeshSource, SourceError};

use thrum_core::profile::Number;

use crate::{
    DOMAIN_BOUND, QueryCounts, QueryError, RayHit, RayMode, Shape, SweepGap, SweepHit, SweepMode,
    Vector3, n,
    pair::near_pair,
    query::{Hits, center, order},
    ray::{ray_validated, validate_ray},
    sweep::{approach, sweep_validated, validate_motions},
    tree::{Bounds, Reach, Tree, compare},
};

/// Identifies a primitive in one level recipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PrimitiveId {
    /// Zero-based position of the piece in the level recipe.
    pub piece: usize,
    /// Zero-based source triangle ID, or absent for a solid box.
    pub triangle: Option<usize>,
}

/// A primitive of the fixed level as it was placed, given by
/// [`FixedLevel::visit_primitives`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FixedPrimitive {
    /// A placed mesh triangle.
    Triangle([Vector3; 3]),
    /// One cell of a heightfield, with corners at local (x, z) offsets
    /// (0, 0), (0, 1), (1, 1) and (1, 0). It is the triangles (00, 01, 11) and
    /// (00, 11, 10).
    TerrainCell([Vector3; 4]),
    /// A solid oriented box.
    Box {
        /// Box centre.
        center: Vector3,
        /// Half-edge vectors.
        half_edges: [Vector3; 3],
    },
}

/// A primitive overlapping the query shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixedNeighbor {
    /// Identity of the overlapping primitive.
    pub id: PrimitiveId,
    /// Squared distance between the query and primitive centres.
    pub distance_squared: Number,
}

/// A contact returned by a fixed-collision cast.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixedHit<T> {
    /// Identity of the contacted primitive.
    pub id: PrimitiveId,
    /// The pair test's contact.
    pub hit: T,
}

/// Immutable fixed collision assembled from a level recipe.
///
/// Layers are selected by a bit mask, with bit zero selecting layer zero.
/// Successful queries replace the caller's answers and retain their capacity.
/// Ties in distance or fraction follow recipe order, then triangle ID.
#[derive(Default)]
pub struct FixedLevel {
    pieces: Vec<Piece>,
    tree: Tree,
}

impl FixedLevel {
    /// Assemble a level from shared piece handles in recipe order.
    #[must_use]
    pub fn assemble(pieces: &[Piece]) -> Self {
        let mut tree = Tree::default();
        tree.build(pieces.iter().map(Piece::bounds));
        Self {
            pieces: pieces.to_vec(),
            tree,
        }
    }

    /// Find all overlapping primitives in ascending squared centre distance.
    ///
    /// # Errors
    /// Reports an invalid query shape.
    pub fn overlap(
        &self,
        shape: Shape,
        layers: u64,
        out: &mut Vec<FixedNeighbor>,
    ) -> Result<QueryCounts, QueryError> {
        shape.validate()?;
        let point = center(shape);
        out.clear();
        let counts = self.visit(Bounds::shape(shape), layers, |id, struck| {
            if near_pair(shape, struck, Number::ZERO).is_some() {
                let offset = center(struck) - point;
                out.push(FixedNeighbor {
                    id,
                    distance_squared: offset.dot(offset),
                });
            }
        });
        out.sort_unstable_by(|a, b| {
            compare(a.distance_squared, b.distance_squared).then(a.id.cmp(&b.id))
        });
        Ok(counts)
    }

    /// Cast the full supplied motion, returning all hits or just the first.
    ///
    /// # Errors
    /// Reports an invalid ray start or motion.
    pub fn ray(
        &self,
        start: Vector3,
        motion: Vector3,
        layers: u64,
        mode: RayMode,
        out: &mut Vec<FixedHit<RayHit>>,
    ) -> Result<QueryCounts, QueryError> {
        validate_ray(start, motion)?;
        let mode = match mode {
            RayMode::All => SweepMode::All,
            RayMode::First => SweepMode::First,
        };
        let mut hits = Hits::new(out, mode, ray_key);
        let counts = self.cast_ray(start, motion, layers, |hit| hits.push(hit));
        hits.finish();
        Ok(counts)
    }

    /// Sweep the shape along the full motion, returning hits by ascending fraction.
    ///
    /// # Errors
    /// Reports an invalid mover or motion.
    pub fn sweep(
        &self,
        shape: Shape,
        motion: Vector3,
        layers: u64,
        gap: SweepGap,
        mode: SweepMode,
        out: &mut Vec<FixedHit<SweepHit>>,
    ) -> Result<QueryCounts, QueryError> {
        shape.validate()?;
        validate_motions(shape, motion, None, gap)?;
        let way = Reach::along(Bounds::shape(shape), motion);
        let mut hits = Hits::new(out, mode, |entry: FixedHit<SweepHit>| {
            (entry.hit.fraction, entry.id)
        });
        let counts = self.visit(way, layers, |id, struck| {
            if let Some(hit) = sweep_validated(shape, motion, struck, Vector3::ZERO, gap) {
                hits.push(FixedHit { id, hit });
            }
        });
        hits.finish();
        Ok(counts)
    }

    /// Give every primitive within a gap of the query shape, in the level's fixed order.
    ///
    /// # Errors
    /// Reports an invalid query shape.
    pub fn each_near(
        &self,
        shape: Shape,
        gap: Number,
        layers: u64,
        mut found: impl FnMut(PrimitiveId),
    ) -> Result<(), QueryError> {
        shape.validate()?;
        self.visit(Bounds::shape(shape).widen(gap), layers, |id, struck| {
            if near_pair(shape, struck, gap).is_some() {
                found(id);
            }
        });
        Ok(())
    }

    /// Give every ray hit, in the level's fixed order.
    ///
    /// # Errors
    /// Reports an invalid ray start or motion.
    pub fn each_ray(
        &self,
        start: Vector3,
        motion: Vector3,
        layers: u64,
        hit: impl FnMut(FixedHit<RayHit>),
    ) -> Result<(), QueryError> {
        validate_ray(start, motion)?;
        self.cast_ray(start, motion, layers, hit);
        Ok(())
    }

    /// Give every hit of a sweep to the contact tolerance, in the level's fixed order.
    ///
    /// # Errors
    /// Reports an invalid mover or motion.
    pub fn each_sweep(
        &self,
        shape: Shape,
        motion: Vector3,
        layers: u64,
        mut hit: impl FnMut(FixedHit<SweepHit>),
    ) -> Result<(), QueryError> {
        let gap = SweepGap::Tolerance;
        shape.validate()?;
        validate_motions(shape, motion, None, gap)?;
        let way = Reach::along(Bounds::shape(shape), motion);
        self.visit(way, layers, |id, struck| {
            if let Some(found) = sweep_validated(shape, motion, struck, Vector3::ZERO, gap) {
                hit(FixedHit { id, hit: found });
            }
        });
        Ok(())
    }

    /// Give each shape on the selected layers that a sweep meets, with the fraction of the motion
    /// at which the mover comes within the whole contact tolerance of it.
    ///
    /// The fraction of [`Self::each_sweep`] is anywhere within that tolerance and can jump by all
    /// of it as the start moves. This one follows the start smoothly, for what a person watches.
    ///
    /// # Errors
    /// Reports what [`Self::each_sweep`] reports.
    pub fn each_approach(
        &self,
        shape: Shape,
        motion: Vector3,
        layers: u64,
        mut hit: impl FnMut(FixedHit<Number>),
    ) -> Result<(), QueryError> {
        let gap = SweepGap::Tolerance;
        shape.validate()?;
        validate_motions(shape, motion, None, gap)?;
        let way = Reach::along(Bounds::shape(shape), motion);
        self.visit(way, layers, |id, struck| {
            if let Some(found) = approach(shape, motion, struck, gap) {
                hit(FixedHit { id, hit: found });
            }
        });
        Ok(())
    }

    /// Height of the first hit of a vertical ray from the top domain face to
    /// the bottom domain face, or no height if the selected layers miss.
    ///
    /// # Errors
    /// Reports a non-finite or out-of-domain x or z coordinate.
    pub fn ground_height(
        &self,
        x: Number,
        z: Number,
        layers: u64,
    ) -> Result<Option<Number>, QueryError> {
        let start = Vector3::new(x, n(DOMAIN_BOUND), z);
        let motion = Vector3::AXES[1] * n(-2 * DOMAIN_BOUND);
        validate_ray(start, motion)?;
        let mut first = None;
        self.cast_ray(start, motion, layers, |hit| {
            if first.is_none_or(|best| order(ray_key(hit), ray_key(best)).is_lt()) {
                first = Some(hit);
            }
        });
        Ok(first.map(|entry| entry.hit.point.y))
    }

    fn cast_ray(
        &self,
        start: Vector3,
        motion: Vector3,
        layers: u64,
        mut hit: impl FnMut(FixedHit<RayHit>),
    ) -> QueryCounts {
        let way = Reach::along(Bounds::point(start), motion);
        self.visit(way, layers, |id, struck| {
            if let Some(contact) = ray_validated(start, motion, struck) {
                hit(FixedHit { id, hit: contact });
            }
        })
    }

    /// Pieces in recipe order.
    #[must_use]
    pub fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    /// Give every primitive on the selected layers whose own bounds reach the
    /// closed box from `min` to `max`, once each, in the index's fixed order.
    ///
    /// A primitive's bounds are tested as they are, on all three axes and with
    /// no tolerance. A copy of a shared mesh may leave out a triangle that has no part in the box.
    /// A terrain cell's identity is its first triangle's ID.
    pub fn visit_primitives(
        &self,
        min: Vector3,
        max: Vector3,
        layers: u64,
        mut visit: impl FnMut(PrimitiveId, FixedPrimitive),
    ) {
        let query = Bounds { min, max };
        if layers == 0 {
            return;
        }
        self.tree.visit(query, |piece| {
            let candidate = &self.pieces[piece];
            if candidate.selected(layers) {
                candidate.visit_exact(query, |triangle, primitive| {
                    visit(PrimitiveId { piece, triangle }, primitive);
                });
            }
        });
    }

    pub(crate) fn visit(
        &self,
        reach: impl Into<Reach>,
        layers: u64,
        mut test: impl FnMut(PrimitiveId, Shape),
    ) -> QueryCounts {
        let reach = reach.into();
        let mut counts = QueryCounts::default();
        if layers != 0 {
            let examined = self.tree.visit_reach(&reach, |piece| {
                let candidate = &self.pieces[piece];
                if candidate.selected(layers) {
                    counts.boxes_examined += candidate.visit(&reach, |triangle, shape| {
                        counts.pair_tests += 1;
                        test(PrimitiveId { piece, triangle }, shape);
                    });
                }
            });
            counts.boxes_examined += examined;
        }
        counts
    }
}

fn ray_key(entry: FixedHit<RayHit>) -> (Number, PrimitiveId) {
    (entry.hit.fraction, entry.id)
}
