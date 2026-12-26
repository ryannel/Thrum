//! Collision pair tests, collider queries and fixed collision in the portable rules profile.

mod apart;
mod compound;
mod convex;
mod fixed;
mod hull;
mod index;
mod manifold;
mod movement;
mod pair;
mod predicates;
mod query;
mod ray;
mod shape;
mod sweep;
mod tree;
mod vector;

pub use compound::{
    CompoundBuildError, CompoundError, CompoundIndex, CompoundPlacement, CompoundShape, PartShape,
    PartSlot, PlacedPart, ShapePart, UnitTurn,
};
pub use convex::{ConvexHull, HullError, Hulls, MAX_HULL_CORNERS};
pub use fixed::{
    FixedHit, FixedLevel, FixedNeighbor, FixedPrimitive, HeightTiles, Heightfield, MeshPlacement,
    MeshShape, MeshSource, Piece, PieceBuilder, PrimitiveId, SourceError, TILE_CELLS,
};
pub use index::{
    BuildError, Collider, ColliderIndex, IndexedHit, Neighbor, QueryCounts, RayMode, SweepMode,
};
pub use manifold::{ContactManifold, ManifoldPoint, contact_manifold, face_contact_manifold};
pub use movement::{
    MAX_MOVE_CONTACTS, MAX_MOVE_LEGS, MAX_MOVE_MOTION, MOVE_SKIN_DENOMINATOR, MoveContact,
    MoveIndex, MoveLeg, MoveResting, MoveResult, MoveScene, MoveSettings, MoveSurface, MoveTarget,
    Surface, move_shape,
};
pub use pair::{Penetration, depth, distance, overlap};
pub use ray::{RayHit, ray};
pub use shape::{DOMAIN_BOUND, QueryError, Shape};
pub use sweep::{
    CONTACT_TOLERANCE_DENOMINATOR, MAX_HALF_GAP_MOTION, SweepGap, SweepHit, sweep, sweep_two,
};
pub use vector::Vector3;

use thrum_core::profile::Number;

#[doc(hidden)]
pub const SIMULATION_BUILD: &str = env!("THRUM_SIMULATION_BUILD");

fn n(value: i32) -> Number {
    Number::from_i32(value)
}
