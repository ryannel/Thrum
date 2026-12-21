use thrum_core::profile::{
    Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_sim3d::Vector3;

/// Stable identity of one deformable particle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParticleId(pub u64);

impl StateEncode for ParticleId {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.0.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for ParticleId {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self(u64::decode(reader)?))
    }
}

/// Stable identity of one deformable constraint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConstraintId(pub u64);

impl StateEncode for ConstraintId {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.0.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for ConstraintId {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self(u64::decode(reader)?))
    }
}

/// Encode a 3D profile vector canonically.
pub(crate) fn encode_vec3(v: Vector3, digest: &mut Digest<'_>) {
    v.x.encode(digest);
    v.y.encode(digest);
    v.z.encode(digest);
}

/// Check whether all components of a 3D profile vector are finite.
pub(crate) fn vec3_is_finite(v: Vector3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

/// Decode a 3D profile vector canonically.
pub(crate) fn decode_vec3(reader: &mut StateReader<'_>) -> Result<Vector3, StateDecodeError> {
    let x = Number::decode(reader)?;
    let y = Number::decode(reader)?;
    let z = Number::decode(reader)?;
    Ok(Vector3::new(x, y, z))
}

/// Authoritative state of a single particle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Particle {
    /// Stable identity of this particle.
    pub id: ParticleId,
    /// Current world position.
    pub position: Vector3,
    /// Current world velocity.
    pub velocity: Vector3,
    /// Positive mass in kilograms.
    pub mass: Number,
    /// Reciprocal mass (`1 / mass`).
    pub inv_mass: Number,
    /// Collision radius in world units.
    pub radius: Number,
}

impl StateEncode for Particle {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.id.encode(digest);
        encode_vec3(self.position, digest);
        encode_vec3(self.velocity, digest);
        self.mass.encode(digest);
        self.inv_mass.encode(digest);
        self.radius.encode(digest);
    }
    fn is_finite(&self) -> bool {
        vec3_is_finite(self.position)
            && vec3_is_finite(self.velocity)
            && self.mass.is_finite()
            && self.inv_mass.is_finite()
            && self.radius.is_finite()
    }
}

impl StateDecode for Particle {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let id = ParticleId::decode(reader)?;
        let position = decode_vec3(reader)?;
        let velocity = decode_vec3(reader)?;
        let mass = Number::decode(reader)?;
        let inv_mass = Number::decode(reader)?;
        let radius = Number::decode(reader)?;
        if mass <= Number::ZERO
            || inv_mass <= Number::ZERO
            || inv_mass != Number::ONE / mass
            || radius < Number::ZERO
        {
            return Err(StateDecodeError::Invalid);
        }
        Ok(Self {
            id,
            position,
            velocity,
            mass,
            inv_mass,
            radius,
        })
    }
}

/// One XPBD constraint connecting particles or pinning a particle to a target point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ConstraintKind {
    /// Pin a particle to a world-space target point.
    Pin {
        /// Pinned particle.
        particle: ParticleId,
        /// World-space target position.
        target: Vector3,
        /// XPBD compliance (`0` for a rigid pin).
        compliance: Number,
    },
    /// Distance constraint between two particles.
    Distance {
        /// The two endpoint particles.
        particles: [ParticleId; 2],
        /// Positive rest length.
        rest_length: Number,
        /// XPBD compliance.
        compliance: Number,
    },
    /// Unilateral bend limit on two consecutive strand segments `(p0 -> p1)` and `(p1 -> p2)`.
    /// Enforces `dot(u_hat, v_hat) >= max_cos`.
    StrandBend {
        /// Three consecutive particles along the strand.
        particles: [ParticleId; 3],
        /// Minimum allowed cosine of the turn angle (`0` for a 90° limit).
        max_cos: Number,
        /// XPBD compliance.
        compliance: Number,
    },
    /// Unilateral dihedral bend limit between triangles `(p0, p1, p2)` and `(p1, p0, p3)`.
    /// Enforces `dot(n1_hat, n2_hat) >= max_cos`.
    DihedralBend {
        /// Four particles: shared edge `[p0, p1]` and opposite corners `p2`, `p3`.
        particles: [ParticleId; 4],
        /// Minimum allowed cosine of the dihedral normal turn (`0` for a 90° limit).
        max_cos: Number,
        /// XPBD compliance.
        compliance: Number,
    },
    /// Signed volume constraint on a tetrahedron `[p0, p1, p2, p3]`.
    Volume {
        /// Four vertices of a positively oriented tetrahedron.
        particles: [ParticleId; 4],
        /// Positive rest volume.
        rest_volume: Number,
        /// XPBD compliance.
        compliance: Number,
    },
}

impl StateEncode for ConstraintKind {
    fn encode(&self, digest: &mut Digest<'_>) {
        match *self {
            Self::Pin {
                particle,
                target,
                compliance,
            } => {
                0_u8.encode(digest);
                particle.encode(digest);
                encode_vec3(target, digest);
                compliance.encode(digest);
            }
            Self::Distance {
                particles,
                rest_length,
                compliance,
            } => {
                1_u8.encode(digest);
                particles.encode(digest);
                rest_length.encode(digest);
                compliance.encode(digest);
            }
            Self::StrandBend {
                particles,
                max_cos,
                compliance,
            } => {
                2_u8.encode(digest);
                particles.encode(digest);
                max_cos.encode(digest);
                compliance.encode(digest);
            }
            Self::DihedralBend {
                particles,
                max_cos,
                compliance,
            } => {
                3_u8.encode(digest);
                particles.encode(digest);
                max_cos.encode(digest);
                compliance.encode(digest);
            }
            Self::Volume {
                particles,
                rest_volume,
                compliance,
            } => {
                4_u8.encode(digest);
                particles.encode(digest);
                rest_volume.encode(digest);
                compliance.encode(digest);
            }
        }
    }

    fn is_finite(&self) -> bool {
        match *self {
            Self::Pin {
                target, compliance, ..
            } => vec3_is_finite(target) && compliance.is_finite(),
            Self::Distance {
                rest_length,
                compliance,
                ..
            } => rest_length.is_finite() && compliance.is_finite(),
            Self::StrandBend {
                max_cos,
                compliance,
                ..
            }
            | Self::DihedralBend {
                max_cos,
                compliance,
                ..
            } => max_cos.is_finite() && compliance.is_finite(),
            Self::Volume {
                rest_volume,
                compliance,
                ..
            } => rest_volume.is_finite() && compliance.is_finite(),
        }
    }
}

impl StateDecode for ConstraintKind {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let tag = u8::decode(reader)?;
        match tag {
            0 => {
                let particle = ParticleId::decode(reader)?;
                let target = decode_vec3(reader)?;
                let compliance = Number::decode(reader)?;
                if compliance < Number::ZERO {
                    return Err(StateDecodeError::Invalid);
                }
                Ok(Self::Pin {
                    particle,
                    target,
                    compliance,
                })
            }
            1 => {
                let particles = <[ParticleId; 2]>::decode(reader)?;
                let rest_length = Number::decode(reader)?;
                let compliance = Number::decode(reader)?;
                if particles[0] == particles[1]
                    || rest_length <= Number::ZERO
                    || compliance < Number::ZERO
                {
                    return Err(StateDecodeError::Invalid);
                }
                Ok(Self::Distance {
                    particles,
                    rest_length,
                    compliance,
                })
            }
            2 => {
                let particles = <[ParticleId; 3]>::decode(reader)?;
                let max_cos = Number::decode(reader)?;
                let compliance = Number::decode(reader)?;
                if particles[0] == particles[1]
                    || particles[1] == particles[2]
                    || particles[0] == particles[2]
                    || max_cos < -Number::ONE
                    || max_cos > Number::ONE
                    || compliance < Number::ZERO
                {
                    return Err(StateDecodeError::Invalid);
                }
                Ok(Self::StrandBend {
                    particles,
                    max_cos,
                    compliance,
                })
            }
            3 => {
                let particles = <[ParticleId; 4]>::decode(reader)?;
                let max_cos = Number::decode(reader)?;
                let compliance = Number::decode(reader)?;
                if !all_distinct_four(particles)
                    || max_cos < -Number::ONE
                    || max_cos > Number::ONE
                    || compliance < Number::ZERO
                {
                    return Err(StateDecodeError::Invalid);
                }
                Ok(Self::DihedralBend {
                    particles,
                    max_cos,
                    compliance,
                })
            }
            4 => {
                let particles = <[ParticleId; 4]>::decode(reader)?;
                let rest_volume = Number::decode(reader)?;
                let compliance = Number::decode(reader)?;
                if !all_distinct_four(particles)
                    || rest_volume <= Number::ZERO
                    || compliance < Number::ZERO
                {
                    return Err(StateDecodeError::Invalid);
                }
                Ok(Self::Volume {
                    particles,
                    rest_volume,
                    compliance,
                })
            }
            _ => Err(StateDecodeError::Invalid),
        }
    }
}

fn all_distinct_four(p: [ParticleId; 4]) -> bool {
    p[0] != p[1] && p[0] != p[2] && p[0] != p[3] && p[1] != p[2] && p[1] != p[3] && p[2] != p[3]
}

/// One constraint with its stable identity and last sub-step Lagrange multiplier.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Constraint {
    /// Stable identity determining canonical solve order.
    pub id: ConstraintId,
    /// Constraint parameters and participating particles.
    pub kind: ConstraintKind,
    /// Last sub-step Lagrange multiplier carried in authoritative state.
    pub lambda: Number,
}

impl StateEncode for Constraint {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.id.encode(digest);
        self.kind.encode(digest);
        self.lambda.encode(digest);
    }
    fn is_finite(&self) -> bool {
        self.kind.is_finite() && self.lambda.is_finite()
    }
}

impl StateDecode for Constraint {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let id = ConstraintId::decode(reader)?;
        let kind = ConstraintKind::decode(reader)?;
        let lambda = Number::decode(reader)?;
        Ok(Self { id, kind, lambda })
    }
}

/// Parameters for advancing one authoritative tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepConfig {
    /// Tick duration in seconds. Zero preserves world state identically.
    pub dt: Number,
    /// Number of XPBD sub-steps per tick.
    pub substeps: u32,
    /// Constant world acceleration (gravity).
    pub gravity: Vector3,
    /// Linear velocity damping rate in `1/s`.
    pub damping: Number,
    /// Fixed-collision layer mask.
    pub collision_layers: u64,
    /// Tangential contact friction factor in `[0, 1]`.
    pub friction: Number,
}

impl Default for StepConfig {
    fn default() -> Self {
        Self {
            dt: Number::ONE / Number::from_i32(60),
            substeps: crate::DEFAULT_SUBSTEPS,
            gravity: Vector3::new(Number::ZERO, Number::literal(-9.81), Number::ZERO),
            damping: Number::literal(0.15),
            collision_layers: 1,
            friction: Number::literal(0.25),
        }
    }
}

/// Per-tick diagnostics, work counts and tick-end constraint error peaks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepMetrics {
    /// Number of particle updates executed across all sub-steps.
    pub particles_visited: usize,
    /// Number of constraint solves executed across all sub-steps.
    pub constraints_visited: usize,
    /// Number of fixed-collision primitive tests executed across all sub-steps.
    pub contacts_visited: usize,
    /// Number of fixed-collision position corrections applied across all sub-steps.
    pub contact_corrections: usize,
    /// Number of distance constraints that shortened a stretched span across all sub-steps.
    pub shortening_corrections: usize,
    /// Worst tick-end stretch fraction `max(0, (len - rest) / rest)` over all distance constraints.
    pub max_stretch_error: Number,
    /// Minimum tick-end cosine over all bend constraints (`1` when straight/flat, `0` at 90°, `-0.5` at 120°).
    pub min_bend_cos: Number,
    /// Worst tick-end volume error `|V - rest| / rest` over all volume constraints.
    pub max_volume_error: Number,
    /// Worst tick-end penetration depth into fixed collision over all particles.
    pub max_penetration: Number,
    /// Bitmask of fixed-level piece indices `0..64` that produced contact corrections this tick.
    pub contacted_pieces: u64,
}

impl Default for StepMetrics {
    fn default() -> Self {
        Self {
            particles_visited: 0,
            constraints_visited: 0,
            contacts_visited: 0,
            contact_corrections: 0,
            shortening_corrections: 0,
            max_stretch_error: Number::ZERO,
            min_bend_cos: Number::ONE,
            max_volume_error: Number::ZERO,
            max_penetration: Number::ZERO,
            contacted_pieces: 0,
        }
    }
}
