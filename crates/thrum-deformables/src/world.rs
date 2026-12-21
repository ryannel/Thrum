use std::mem::size_of;

use thrum_core::profile::{
    Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_sim3d::{FixedHit, SweepHit, Vector3};

use crate::{
    Constraint, ConstraintId, ConstraintKind, DeformableError, Particle, ParticleId,
    types::vec3_is_finite,
};

/// Authoritative world state for deformable particles and constraints.
///
/// Particles and constraints are maintained in ascending order of their stable identities so
/// stepping, digesting and serialization are independent of construction order.
#[derive(Debug, Clone, Default)]
pub struct DeformableWorld {
    pub(crate) particles: Vec<Particle>,
    pub(crate) constraints: Vec<Constraint>,
    pub(crate) dirty_indices: bool,
    pub(crate) resolved: Vec<[usize; 4]>,
    pub(crate) pinned_rigid: Vec<bool>,
    pub(crate) prev_positions: Vec<Vector3>,
    pub(crate) sweep_hits: Vec<FixedHit<SweepHit>>,
}

impl PartialEq for DeformableWorld {
    fn eq(&self, other: &Self) -> bool {
        self.particles == other.particles && self.constraints == other.constraints
    }
}

impl DeformableWorld {
    /// Create an empty deformable world.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the world contains no deformable particles.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.particles.is_empty()
    }

    /// Particles in canonical ascending [`ParticleId`] order.
    #[must_use]
    pub fn particles(&self) -> &[Particle] {
        &self.particles
    }

    /// Constraints in canonical ascending [`ConstraintId`] order.
    #[must_use]
    pub fn constraints(&self) -> &[Constraint] {
        &self.constraints
    }

    /// Look up a particle by its stable identity.
    #[must_use]
    pub fn particle(&self, id: ParticleId) -> Option<&Particle> {
        let index = self.particles.binary_search_by_key(&id, |p| p.id).ok()?;
        self.particles.get(index)
    }

    /// Look up a particle's index in canonical order.
    pub(crate) fn particle_index(&self, id: ParticleId) -> Result<usize, DeformableError> {
        self.particles
            .binary_search_by_key(&id, |p| p.id)
            .map_err(|_| DeformableError::UnknownParticle(id))
    }

    /// Add one particle with finite state, positive mass and nonnegative radius.
    ///
    /// # Errors
    /// Rejects duplicate identities, non-finite state, zero/negative/non-finite mass,
    /// or negative/non-finite radius.
    pub fn add_particle(
        &mut self,
        id: ParticleId,
        position: Vector3,
        velocity: Vector3,
        mass: Number,
        radius: Number,
    ) -> Result<(), DeformableError> {
        if !vec3_is_finite(position) || !vec3_is_finite(velocity) {
            return Err(DeformableError::InvalidParticleState { particle: id });
        }
        if !mass.is_finite() || mass <= Number::ZERO {
            return Err(DeformableError::InvalidMass { particle: id });
        }
        let inv_mass = Number::ONE / mass;
        if !inv_mass.is_finite() || inv_mass <= Number::ZERO {
            return Err(DeformableError::InvalidMass { particle: id });
        }
        if !radius.is_finite() || radius < Number::ZERO {
            return Err(DeformableError::InvalidRadius { particle: id });
        }
        let Err(insert_at) = self.particles.binary_search_by_key(&id, |p| p.id) else {
            return Err(DeformableError::DuplicateParticle(id));
        };
        self.particles.insert(
            insert_at,
            Particle {
                id,
                position,
                velocity,
                mass,
                inv_mass,
                radius,
            },
        );
        self.dirty_indices = true;
        Ok(())
    }

    /// Add a pin constraint attaching a particle to a world-space target point.
    ///
    /// # Errors
    /// Rejects duplicate constraint IDs, unknown particles, non-finite targets, or invalid compliance.
    pub fn add_pin(
        &mut self,
        id: ConstraintId,
        particle: ParticleId,
        target: Vector3,
        compliance: Number,
    ) -> Result<(), DeformableError> {
        self.particle_index(particle)?;
        if !vec3_is_finite(target) {
            return Err(DeformableError::InvalidParticleState { particle });
        }
        validate_compliance(id, compliance)?;
        self.insert_constraint(Constraint {
            id,
            kind: ConstraintKind::Pin {
                particle,
                target,
                compliance,
            },
            lambda: Number::ZERO,
        })
    }

    /// Add a distance constraint between two distinct particles.
    ///
    /// # Errors
    /// Rejects zero/non-positive/non-finite rest length, identical particles, unknown particles,
    /// invalid compliance, or duplicate constraint IDs.
    pub fn add_distance(
        &mut self,
        id: ConstraintId,
        particles: [ParticleId; 2],
        rest_length: Number,
        compliance: Number,
    ) -> Result<(), DeformableError> {
        self.particle_index(particles[0])?;
        self.particle_index(particles[1])?;
        if particles[0] == particles[1] || !rest_length.is_finite() || rest_length <= Number::ZERO {
            return Err(DeformableError::ZeroLengthConstraint { constraint: id });
        }
        validate_compliance(id, compliance)?;
        self.insert_constraint(Constraint {
            id,
            kind: ConstraintKind::Distance {
                particles,
                rest_length,
                compliance,
            },
            lambda: Number::ZERO,
        })
    }

    /// Add a unilateral strand bend constraint on three consecutive particles.
    ///
    /// # Errors
    /// Rejects duplicate or unknown particles, out-of-range cosine limits, zero-length segments,
    /// invalid compliance, or duplicate constraint IDs.
    pub fn add_strand_bend(
        &mut self,
        id: ConstraintId,
        particles: [ParticleId; 3],
        max_cos: Number,
        compliance: Number,
    ) -> Result<(), DeformableError> {
        let i0 = self.particle_index(particles[0])?;
        let i1 = self.particle_index(particles[1])?;
        let i2 = self.particle_index(particles[2])?;
        if i0 == i1 || i1 == i2 || i0 == i2 {
            return Err(DeformableError::InvalidBendConstraint { constraint: id });
        }
        if !max_cos.is_finite() || max_cos < -Number::ONE || max_cos > Number::ONE {
            return Err(DeformableError::InvalidBendConstraint { constraint: id });
        }
        let u = self.particles[i1].position - self.particles[i0].position;
        let v = self.particles[i2].position - self.particles[i1].position;
        if u.length() <= Number::ZERO || v.length() <= Number::ZERO {
            return Err(DeformableError::ZeroLengthConstraint { constraint: id });
        }
        validate_compliance(id, compliance)?;
        self.insert_constraint(Constraint {
            id,
            kind: ConstraintKind::StrandBend {
                particles,
                max_cos,
                compliance,
            },
            lambda: Number::ZERO,
        })
    }

    /// Add a unilateral dihedral bend constraint between adjacent triangles `(p0, p1, p2)` and `(p1, p0, p3)`.
    ///
    /// # Errors
    /// Rejects zero-area triangles, duplicate or unknown particles, out-of-range cosine limits,
    /// invalid compliance, or duplicate constraint IDs.
    pub fn add_dihedral_bend(
        &mut self,
        id: ConstraintId,
        particles: [ParticleId; 4],
        max_cos: Number,
        compliance: Number,
    ) -> Result<(), DeformableError> {
        let i0 = self.particle_index(particles[0])?;
        let i1 = self.particle_index(particles[1])?;
        let i2 = self.particle_index(particles[2])?;
        let i3 = self.particle_index(particles[3])?;
        if i0 == i1 || i0 == i2 || i0 == i3 || i1 == i2 || i1 == i3 || i2 == i3 {
            return Err(DeformableError::ZeroAreaTriangle { constraint: id });
        }
        if !max_cos.is_finite() || max_cos < -Number::ONE || max_cos > Number::ONE {
            return Err(DeformableError::InvalidBendConstraint { constraint: id });
        }
        let p0 = self.particles[i0].position;
        let p1 = self.particles[i1].position;
        let p2 = self.particles[i2].position;
        let p3 = self.particles[i3].position;
        let n1 = (p1 - p0).cross(p2 - p0);
        let n2 = (p3 - p0).cross(p1 - p0);
        if n1.dot(n1) <= Number::ZERO || n2.dot(n2) <= Number::ZERO {
            return Err(DeformableError::ZeroAreaTriangle { constraint: id });
        }
        validate_compliance(id, compliance)?;
        self.insert_constraint(Constraint {
            id,
            kind: ConstraintKind::DihedralBend {
                particles,
                max_cos,
                compliance,
            },
            lambda: Number::ZERO,
        })
    }

    /// Add a tetrahedral volume constraint on four particles `[p0, p1, p2, p3]`.
    ///
    /// Validates that the tetrahedron has strictly positive signed volume at construction
    /// and that `rest_volume` is finite and positive.
    ///
    /// # Errors
    /// Rejects zero or negative volume tetrahedra, unknown particles, invalid compliance,
    /// or duplicate constraint IDs.
    pub fn add_volume(
        &mut self,
        id: ConstraintId,
        particles: [ParticleId; 4],
        rest_volume: Number,
        compliance: Number,
    ) -> Result<(), DeformableError> {
        let i0 = self.particle_index(particles[0])?;
        let i1 = self.particle_index(particles[1])?;
        let i2 = self.particle_index(particles[2])?;
        let i3 = self.particle_index(particles[3])?;
        if !rest_volume.is_finite() || rest_volume <= Number::ZERO {
            return Err(DeformableError::InvalidTetrahedronVolume { constraint: id });
        }
        let current_volume = signed_tetrahedron_volume(
            self.particles[i0].position,
            self.particles[i1].position,
            self.particles[i2].position,
            self.particles[i3].position,
        );
        if !current_volume.is_finite() || current_volume <= Number::ZERO {
            return Err(DeformableError::InvalidTetrahedronVolume { constraint: id });
        }
        validate_compliance(id, compliance)?;
        self.insert_constraint(Constraint {
            id,
            kind: ConstraintKind::Volume {
                particles,
                rest_volume,
                compliance,
            },
            lambda: Number::ZERO,
        })
    }

    /// Validate that a triangle formed by three particles has strictly positive area.
    ///
    /// # Errors
    /// Reports [`DeformableError::UnknownParticle`] or [`DeformableError::ZeroAreaTriangle`].
    pub fn validate_triangle(
        &self,
        constraint: ConstraintId,
        particles: [ParticleId; 3],
    ) -> Result<Number, DeformableError> {
        let i0 = self.particle_index(particles[0])?;
        let i1 = self.particle_index(particles[1])?;
        let i2 = self.particle_index(particles[2])?;
        let p0 = self.particles[i0].position;
        let p1 = self.particles[i1].position;
        let p2 = self.particles[i2].position;
        let cross = (p1 - p0).cross(p2 - p0);
        let area_times_two = cross.length();
        if !area_times_two.is_finite() || area_times_two <= Number::ZERO {
            return Err(DeformableError::ZeroAreaTriangle { constraint });
        }
        Ok(area_times_two / Number::from_i32(2))
    }

    fn insert_constraint(&mut self, constraint: Constraint) -> Result<(), DeformableError> {
        let Err(insert_at) = self
            .constraints
            .binary_search_by_key(&constraint.id, |c| c.id)
        else {
            return Err(DeformableError::DuplicateConstraint(constraint.id));
        };
        self.constraints.insert(insert_at, constraint);
        self.dirty_indices = true;
        Ok(())
    }

    pub(crate) fn ensure_resolved(&mut self) -> Result<(), DeformableError> {
        if !self.dirty_indices
            && self.resolved.len() == self.constraints.len()
            && self.pinned_rigid.len() == self.particles.len()
        {
            return Ok(());
        }
        self.pinned_rigid.clear();
        self.pinned_rigid.resize(self.particles.len(), false);
        self.resolved.clear();
        self.resolved.reserve(self.constraints.len());
        for constraint in &self.constraints {
            let indices = match constraint.kind {
                ConstraintKind::Pin {
                    particle,
                    compliance,
                    ..
                } => {
                    let i0 = self.particle_index(particle)?;
                    if compliance == Number::ZERO {
                        self.pinned_rigid[i0] = true;
                    }
                    [i0, 0, 0, 0]
                }
                ConstraintKind::Distance { particles, .. } => {
                    let i0 = self.particle_index(particles[0])?;
                    let i1 = self.particle_index(particles[1])?;
                    [i0, i1, 0, 0]
                }
                ConstraintKind::StrandBend { particles, .. } => {
                    let i0 = self.particle_index(particles[0])?;
                    let i1 = self.particle_index(particles[1])?;
                    let i2 = self.particle_index(particles[2])?;
                    [i0, i1, i2, 0]
                }
                ConstraintKind::DihedralBend { particles, .. }
                | ConstraintKind::Volume { particles, .. } => {
                    let i0 = self.particle_index(particles[0])?;
                    let i1 = self.particle_index(particles[1])?;
                    let i2 = self.particle_index(particles[2])?;
                    let i3 = self.particle_index(particles[3])?;
                    [i0, i1, i2, i3]
                }
            };
            self.resolved.push(indices);
        }
        if self.prev_positions.len() != self.particles.len() {
            self.prev_positions
                .resize(self.particles.len(), Vector3::ZERO);
        }
        self.dirty_indices = false;
        Ok(())
    }
}

/// Signed volume of tetrahedron `(p0, p1, p2, p3)`.
pub(crate) fn signed_tetrahedron_volume(
    p0: Vector3,
    p1: Vector3,
    p2: Vector3,
    p3: Vector3,
) -> Number {
    (p1 - p0).cross(p2 - p0).dot(p3 - p0) / Number::from_i32(6)
}

fn validate_compliance(id: ConstraintId, compliance: Number) -> Result<(), DeformableError> {
    if !compliance.is_finite() || compliance < Number::ZERO {
        return Err(DeformableError::InvalidCompliance { constraint: id });
    }
    Ok(())
}

impl StateEncode for DeformableWorld {
    fn encode(&self, digest: &mut Digest<'_>) {
        u64::try_from(self.particles.len())
            .expect("particle count fits u64")
            .encode(digest);
        for particle in &self.particles {
            particle.encode(digest);
        }
        u64::try_from(self.constraints.len())
            .expect("constraint count fits u64")
            .encode(digest);
        for constraint in &self.constraints {
            constraint.encode(digest);
        }
    }

    fn is_finite(&self) -> bool {
        self.particles.iter().all(StateEncode::is_finite)
            && self.constraints.iter().all(StateEncode::is_finite)
    }
}

impl StateDecode for DeformableWorld {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let particle_count =
            usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
        let particle_bytes = particle_count
            .checked_mul(size_of::<Particle>())
            .ok_or(StateDecodeError::Limit)?;
        reader.charge_allocation(particle_bytes)?;
        let mut particles = Vec::with_capacity(particle_count);
        let mut last_particle: Option<ParticleId> = None;
        for _ in 0..particle_count {
            let particle = Particle::decode(reader)?;
            if let Some(prev) = last_particle
                && particle.id <= prev
            {
                return Err(StateDecodeError::Invalid);
            }
            last_particle = Some(particle.id);
            particles.push(particle);
        }

        let constraint_count =
            usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
        let constraint_bytes = constraint_count
            .checked_mul(size_of::<Constraint>())
            .ok_or(StateDecodeError::Limit)?;
        reader.charge_allocation(constraint_bytes)?;
        let mut constraints = Vec::with_capacity(constraint_count);
        let mut last_constraint: Option<ConstraintId> = None;
        for _ in 0..constraint_count {
            let constraint = Constraint::decode(reader)?;
            if let Some(prev) = last_constraint
                && constraint.id <= prev
            {
                return Err(StateDecodeError::Invalid);
            }
            last_constraint = Some(constraint.id);
            constraints.push(constraint);
        }

        let derived_bytes = constraint_count
            .checked_mul(size_of::<[usize; 4]>())
            .and_then(|b| b.checked_add(particle_count.checked_mul(size_of::<bool>())?))
            .and_then(|b| b.checked_add(particle_count.checked_mul(size_of::<Vector3>())?))
            .ok_or(StateDecodeError::Limit)?;
        reader.charge_allocation(derived_bytes)?;

        let mut world = Self {
            particles,
            constraints,
            dirty_indices: true,
            resolved: Vec::new(),
            pinned_rigid: Vec::new(),
            prev_positions: Vec::new(),
            sweep_hits: Vec::new(),
        };
        world
            .ensure_resolved()
            .map_err(|_| StateDecodeError::Invalid)?;
        Ok(world)
    }
}
