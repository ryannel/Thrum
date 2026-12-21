//! Deterministic XPBD ropes, cloth and soft bodies in the portable rules profile.

mod error;
pub mod fixtures;
mod runtime;
mod solver;
mod types;
mod world;

pub use error::DeformableError;
pub use runtime::{DeformableCandidate, DeformableGame, FixtureTick};
pub use types::{
    Constraint, ConstraintId, ConstraintKind, Particle, ParticleId, StepConfig, StepMetrics,
};
pub use world::DeformableWorld;

/// Default sub-steps per 60 Hz tick, chosen from the WP1 sub-step error table.
pub const DEFAULT_SUBSTEPS: u32 = 8;
