use std::fmt;

use thrum_sim3d::{QueryError, SourceError};

use crate::{ConstraintId, ParticleId};

/// Failure to construct or step a deformable world.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeformableError {
    /// A particle identity was added more than once.
    DuplicateParticle(ParticleId),
    /// A constraint identity was added more than once.
    DuplicateConstraint(ConstraintId),
    /// A constraint references a particle identity not present in the world.
    UnknownParticle(ParticleId),
    /// A particle was given zero, negative, or non-finite mass.
    InvalidMass {
        /// Offending particle identity.
        particle: ParticleId,
    },
    /// A particle was given a negative or non-finite collision radius.
    InvalidRadius {
        /// Offending particle identity.
        particle: ParticleId,
    },
    /// A particle was given a non-finite position or velocity.
    InvalidParticleState {
        /// Offending particle identity.
        particle: ParticleId,
    },
    /// A distance constraint has zero, negative, or non-finite rest length, or coincident endpoints.
    ZeroLengthConstraint {
        /// Offending constraint identity.
        constraint: ConstraintId,
    },
    /// A constraint has negative or non-finite compliance.
    InvalidCompliance {
        /// Offending constraint identity.
        constraint: ConstraintId,
    },
    /// A triangle has zero area or degenerate vertices.
    ZeroAreaTriangle {
        /// Offending constraint identity.
        constraint: ConstraintId,
    },
    /// A tetrahedron has zero, negative, or non-finite signed volume.
    InvalidTetrahedronVolume {
        /// Offending constraint identity.
        constraint: ConstraintId,
    },
    /// A bend constraint was given an invalid cosine limit or duplicate particles.
    InvalidBendConstraint {
        /// Offending constraint identity.
        constraint: ConstraintId,
    },
    /// Step parameters contain negative or non-finite values, or zero sub-steps.
    InvalidStepParameters,
    /// A fixed-collision query returned an error.
    Collision(QueryError),
    /// Fixed-collision fixture construction returned an error.
    CollisionSource(SourceError),
}

impl fmt::Display for DeformableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateParticle(id) => write!(f, "duplicate particle {}", id.0),
            Self::DuplicateConstraint(id) => write!(f, "duplicate constraint {}", id.0),
            Self::UnknownParticle(id) => write!(f, "unknown particle {}", id.0),
            Self::InvalidMass { particle } => {
                write!(
                    f,
                    "particle {} mass must be finite and positive",
                    particle.0
                )
            }
            Self::InvalidRadius { particle } => {
                write!(
                    f,
                    "particle {} radius must be finite and nonnegative",
                    particle.0
                )
            }
            Self::InvalidParticleState { particle } => {
                write!(
                    f,
                    "particle {} position and velocity must be finite",
                    particle.0
                )
            }
            Self::ZeroLengthConstraint { constraint } => {
                write!(
                    f,
                    "zero-length constraint {}: rest length must be finite and positive with distinct particles",
                    constraint.0
                )
            }
            Self::InvalidCompliance { constraint } => {
                write!(
                    f,
                    "constraint {} compliance must be finite and nonnegative",
                    constraint.0
                )
            }
            Self::ZeroAreaTriangle { constraint } => {
                write!(f, "zero-area triangle in constraint {}", constraint.0)
            }
            Self::InvalidTetrahedronVolume { constraint } => {
                write!(
                    f,
                    "tetrahedron in constraint {} must have finite positive volume",
                    constraint.0
                )
            }
            Self::InvalidBendConstraint { constraint } => {
                write!(
                    f,
                    "bend constraint {} has invalid limit or duplicate particles",
                    constraint.0
                )
            }
            Self::InvalidStepParameters => f.write_str(
                "step parameters must be finite with nonnegative dt and positive sub-steps",
            ),
            Self::Collision(error) => write!(f, "fixed collision query failed: {error}"),
            Self::CollisionSource(error) => write!(f, "fixed collision source failed: {error}"),
        }
    }
}

impl std::error::Error for DeformableError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Collision(error) => Some(error),
            Self::CollisionSource(error) => Some(error),
            _ => None,
        }
    }
}

impl From<QueryError> for DeformableError {
    fn from(error: QueryError) -> Self {
        Self::Collision(error)
    }
}

impl From<SourceError> for DeformableError {
    fn from(error: SourceError) -> Self {
        Self::CollisionSource(error)
    }
}
