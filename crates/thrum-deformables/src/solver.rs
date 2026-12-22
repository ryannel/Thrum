use thrum_core::profile::{Number, StateEncode};
use thrum_sim3d::{
    FixedHit, FixedLevel, FixedPrimitive, Shape, SweepGap, SweepHit, SweepMode, Vector3, depth,
};

use crate::{
    ConstraintKind, DeformableError, DeformableWorld, Particle, StepConfig, StepMetrics,
    types::vec3_is_finite, world::signed_tetrahedron_volume,
};

impl DeformableWorld {
    /// Advance all particles and constraints by one tick in canonical identity order.
    ///
    /// A world with no deformable particles returns immediately with zero work.
    /// A zero-duration tick (`dt == 0`) leaves all state unchanged.
    ///
    /// # Errors
    /// Rejects invalid step parameters or invalid collision queries.
    pub fn step(
        &mut self,
        config: StepConfig,
        level: Option<&FixedLevel>,
    ) -> Result<StepMetrics, DeformableError> {
        if !config.dt.is_finite()
            || config.dt < Number::ZERO
            || config.substeps == 0
            || !vec3_is_finite(config.gravity)
            || !config.damping.is_finite()
            || config.damping < Number::ZERO
            || !config.friction.is_finite()
            || config.friction < Number::ZERO
            || config.friction > Number::ONE
        {
            return Err(DeformableError::InvalidStepParameters);
        }

        // Empty world does zero work.
        if self.particles.is_empty() {
            return Ok(StepMetrics::default());
        }

        // Zero-duration tick preserves state and digest identically.
        if config.dt == Number::ZERO {
            return self.measure_metrics(level, config.collision_layers);
        }

        self.ensure_resolved()?;

        let substeps_i32 =
            i32::try_from(config.substeps).map_err(|_| DeformableError::InvalidStepParameters)?;
        let h = config.dt / Number::from_i32(substeps_i32);
        let h2 = h * h;
        let damp_factor = (Number::ONE - config.damping * h).max(Number::ZERO);
        let mut metrics = StepMetrics::default();

        for _ in 0..config.substeps {
            // 1. Predict particle positions.
            for (index, particle) in self.particles.iter_mut().enumerate() {
                self.prev_positions[index] = particle.position;
                metrics.particles_visited += 1;
                if self.pinned_rigid[index] {
                    particle.velocity = Vector3::ZERO;
                } else {
                    particle.velocity = (particle.velocity + config.gravity * h) * damp_factor;
                    particle.position = particle.position + particle.velocity * h;
                }
            }

            // 2. Solve all constraints in canonical ConstraintId order.
            for c_idx in 0..self.constraints.len() {
                metrics.constraints_visited += 1;
                let indices = self.resolved[c_idx];
                let kind = self.constraints[c_idx].kind;
                let mut lambda = Number::ZERO;
                let shortened = solve_constraint(
                    &mut self.particles,
                    &self.pinned_rigid,
                    indices,
                    kind,
                    h2,
                    &mut lambda,
                );
                self.constraints[c_idx].lambda = lambda;
                if shortened {
                    metrics.shortening_corrections += 1;
                }
            }

            // 3. Resolve fixed-collision contacts in canonical ParticleId and PrimitiveId order.
            if let Some(fixed) = level
                && config.collision_layers != 0
            {
                resolve_fixed_contacts(
                    &mut self.particles,
                    &self.pinned_rigid,
                    &self.prev_positions,
                    &mut self.sweep_hits,
                    fixed,
                    config.collision_layers,
                    config.friction,
                    &mut metrics,
                )?;
            }

            // 4. Update velocities from solved positions.
            for (index, particle) in self.particles.iter_mut().enumerate() {
                if self.pinned_rigid[index] {
                    particle.velocity = Vector3::ZERO;
                } else {
                    particle.velocity = (particle.position - self.prev_positions[index]) / h;
                }
            }
        }

        let end_peaks = self.measure_metrics(level, config.collision_layers)?;
        metrics.max_stretch_error = end_peaks.max_stretch_error;
        metrics.min_bend_cos = end_peaks.min_bend_cos;
        metrics.max_volume_error = end_peaks.max_volume_error;
        metrics.max_penetration = end_peaks.max_penetration;
        Ok(metrics)
    }

    /// Measure tick-end constraint error peaks and fixed-collision penetration without stepping.
    ///
    /// # Errors
    /// Propagates any fixed-collision query error.
    pub fn measure_metrics(
        &mut self,
        level: Option<&FixedLevel>,
        collision_layers: u64,
    ) -> Result<StepMetrics, DeformableError> {
        if self.particles.is_empty() {
            return Ok(StepMetrics::default());
        }
        self.ensure_resolved()?;
        let mut metrics = StepMetrics::default();

        for (c_idx, constraint) in self.constraints.iter().enumerate() {
            let idx = self.resolved[c_idx];
            match constraint.kind {
                ConstraintKind::Pin { .. } => {}
                ConstraintKind::Distance { rest_length, .. } => {
                    let len = (self.particles[idx[1]].position - self.particles[idx[0]].position)
                        .length();
                    let stretch = ((len - rest_length) / rest_length).max(Number::ZERO);
                    if stretch > metrics.max_stretch_error {
                        metrics.max_stretch_error = stretch;
                    }
                }
                ConstraintKind::StrandBend { .. } => {
                    let u = self.particles[idx[1]].position - self.particles[idx[0]].position;
                    let v = self.particles[idx[2]].position - self.particles[idx[1]].position;
                    let lu = u.length();
                    let lv = v.length();
                    if lu > Number::ZERO && lv > Number::ZERO {
                        let cos_turn = (u / lu).dot(v / lv).clamp(-Number::ONE, Number::ONE);
                        if cos_turn < metrics.min_bend_cos {
                            metrics.min_bend_cos = cos_turn;
                        }
                    }
                }
                ConstraintKind::DihedralBend { .. } => {
                    let p0 = self.particles[idx[0]].position;
                    let p1 = self.particles[idx[1]].position;
                    let p2 = self.particles[idx[2]].position;
                    let p3 = self.particles[idx[3]].position;
                    let n1 = (p1 - p0).cross(p2 - p0);
                    let n2 = (p3 - p0).cross(p1 - p0);
                    let l1 = n1.length();
                    let l2 = n2.length();
                    if l1 > Number::ZERO && l2 > Number::ZERO {
                        let cos_turn = (n1 / l1).dot(n2 / l2).clamp(-Number::ONE, Number::ONE);
                        if cos_turn < metrics.min_bend_cos {
                            metrics.min_bend_cos = cos_turn;
                        }
                    }
                }
                ConstraintKind::Volume { rest_volume, .. } => {
                    let volume = signed_tetrahedron_volume(
                        self.particles[idx[0]].position,
                        self.particles[idx[1]].position,
                        self.particles[idx[2]].position,
                        self.particles[idx[3]].position,
                    );
                    let err = (volume - rest_volume).abs() / rest_volume;
                    if err > metrics.max_volume_error {
                        metrics.max_volume_error = err;
                    }
                }
            }
        }

        if let Some(fixed) = level
            && collision_layers != 0
        {
            let mut query_error: Option<DeformableError> = None;
            for particle in &self.particles {
                let r = particle.radius;
                let ext = Vector3::new(r, r, r);
                let sphere = Shape::Sphere {
                    center: particle.position,
                    radius: r,
                };
                fixed.visit_primitives(
                    particle.position - ext,
                    particle.position + ext,
                    collision_layers,
                    |_, primitive| {
                        if query_error.is_some() {
                            return;
                        }
                        visit_primitive_shapes(primitive, |shape| {
                            if query_error.is_some() {
                                return;
                            }
                            match depth(sphere, shape) {
                                Ok(pen) => {
                                    if pen.depth > metrics.max_penetration {
                                        metrics.max_penetration = pen.depth;
                                    }
                                }
                                Err(err) => query_error = Some(err.into()),
                            }
                        });
                    },
                );
                if let Some(err) = query_error {
                    return Err(err);
                }
            }
        }

        Ok(metrics)
    }
}

fn effective_inv_mass(particles: &[Particle], pinned_rigid: &[bool], index: usize) -> Number {
    if pinned_rigid[index] {
        Number::ZERO
    } else {
        particles[index].inv_mass
    }
}

fn solve_constraint(
    particles: &mut [Particle],
    pinned_rigid: &[bool],
    idx: [usize; 4],
    kind: ConstraintKind,
    h2: Number,
    lambda: &mut Number,
) -> bool {
    match kind {
        ConstraintKind::Pin {
            target, compliance, ..
        } => {
            let i0 = idx[0];
            if compliance == Number::ZERO {
                particles[i0].position = target;
                *lambda = Number::ZERO;
            } else {
                let delta = particles[i0].position - target;
                let len = delta.length();
                if len > Number::ZERO {
                    let w0 = particles[i0].inv_mass;
                    let alpha = compliance / h2;
                    let denom = w0 + alpha;
                    if denom > Number::ZERO {
                        let dl = -(len + alpha * *lambda) / denom;
                        *lambda = *lambda + dl;
                        particles[i0].position = particles[i0].position + (delta / len) * (w0 * dl);
                    }
                }
            }
            false
        }
        ConstraintKind::Distance {
            rest_length,
            compliance,
            ..
        } => solve_distance(
            particles,
            pinned_rigid,
            idx[0],
            idx[1],
            rest_length,
            compliance,
            h2,
            lambda,
        ),
        ConstraintKind::StrandBend {
            max_cos,
            compliance,
            ..
        } => {
            solve_strand_bend(
                particles,
                pinned_rigid,
                [idx[0], idx[1], idx[2]],
                max_cos,
                compliance,
                h2,
                lambda,
            );
            false
        }
        ConstraintKind::DihedralBend {
            max_cos,
            compliance,
            ..
        } => {
            solve_dihedral_bend(
                particles,
                pinned_rigid,
                idx,
                max_cos,
                compliance,
                h2,
                lambda,
            );
            false
        }
        ConstraintKind::Volume {
            rest_volume,
            compliance,
            ..
        } => {
            solve_volume(
                particles,
                pinned_rigid,
                idx,
                rest_volume,
                compliance,
                h2,
                lambda,
            );
            false
        }
    }
}

fn solve_distance(
    particles: &mut [Particle],
    pinned_rigid: &[bool],
    i0: usize,
    i1: usize,
    rest_length: Number,
    compliance: Number,
    h2: Number,
    lambda: &mut Number,
) -> bool {
    let w0 = effective_inv_mass(particles, pinned_rigid, i0);
    let w1 = effective_inv_mass(particles, pinned_rigid, i1);
    let w_sum = w0 + w1;
    if w_sum <= Number::ZERO {
        return false;
    }
    let delta = particles[i1].position - particles[i0].position;
    let len = delta.length();
    if len <= Number::ZERO {
        return false;
    }
    let c = len - rest_length;
    let alpha = compliance / h2;
    let denom = w_sum + alpha;
    if denom <= Number::ZERO {
        return false;
    }
    let dl = -(c + alpha * *lambda) / denom;
    *lambda = *lambda + dl;
    let dir = delta / len;
    particles[i0].position = particles[i0].position - dir * (w0 * dl);
    particles[i1].position = particles[i1].position + dir * (w1 * dl);
    c > Number::ZERO && dl < Number::ZERO
}

fn solve_strand_bend(
    particles: &mut [Particle],
    pinned_rigid: &[bool],
    idx: [usize; 3],
    max_cos: Number,
    compliance: Number,
    h2: Number,
    lambda: &mut Number,
) {
    let p0 = particles[idx[0]].position;
    let p1 = particles[idx[1]].position;
    let p2 = particles[idx[2]].position;
    let u = p1 - p0;
    let v = p2 - p1;
    if max_cos == Number::ZERO && u.dot(v) >= Number::ZERO {
        *lambda = Number::ZERO;
        return;
    }
    let lu = u.length();
    let lv = v.length();
    if lu <= Number::ZERO || lv <= Number::ZERO {
        return;
    }
    let u_hat = u / lu;
    let v_hat = v / lv;
    let d = u_hat.dot(v_hat).clamp(-Number::ONE, Number::ONE);
    let c = d - max_cos;
    if c >= Number::ZERO {
        *lambda = Number::ZERO;
        return;
    }

    let grad_u = (v_hat - u_hat * d) / lu;
    let grad_v = (u_hat - v_hat * d) / lv;
    let g0 = -grad_u;
    let g1 = grad_u - grad_v;
    let g2 = grad_v;

    let w0 = effective_inv_mass(particles, pinned_rigid, idx[0]);
    let w1 = effective_inv_mass(particles, pinned_rigid, idx[1]);
    let w2 = effective_inv_mass(particles, pinned_rigid, idx[2]);
    let weighted = w0 * g0.dot(g0) + w1 * g1.dot(g1) + w2 * g2.dot(g2);
    let alpha = compliance / h2;
    let denom = weighted + alpha;
    if denom <= Number::literal(1e-12) {
        return;
    }
    let dl = -(c + alpha * *lambda) / denom;
    *lambda = *lambda + dl;
    particles[idx[0]].position = p0 + g0 * (w0 * dl);
    particles[idx[1]].position = p1 + g1 * (w1 * dl);
    particles[idx[2]].position = p2 + g2 * (w2 * dl);
}

fn solve_dihedral_bend(
    particles: &mut [Particle],
    pinned_rigid: &[bool],
    idx: [usize; 4],
    max_cos: Number,
    compliance: Number,
    h2: Number,
    lambda: &mut Number,
) {
    let p0 = particles[idx[0]].position;
    let p1 = particles[idx[1]].position;
    let p2 = particles[idx[2]].position;
    let p3 = particles[idx[3]].position;
    let e1 = p1 - p0;
    let e2 = p2 - p0;
    let e3 = p3 - p0;
    let n1 = e1.cross(e2);
    let n2 = e3.cross(e1);
    if max_cos == Number::ZERO && n1.dot(n2) >= Number::ZERO {
        *lambda = Number::ZERO;
        return;
    }
    let l1 = n1.length();
    let l2 = n2.length();
    if l1 <= Number::ZERO || l2 <= Number::ZERO {
        return;
    }
    let n1_hat = n1 / l1;
    let n2_hat = n2 / l2;
    let d = n1_hat.dot(n2_hat).clamp(-Number::ONE, Number::ONE);
    let c = d - max_cos;
    if c >= Number::ZERO {
        *lambda = Number::ZERO;
        return;
    }

    let g2 = (n2_hat - n1_hat * d).cross(e1) / l1;
    let g3 = e1.cross(n1_hat - n2_hat * d) / l2;
    let g1 = e2.cross(n2_hat - n1_hat * d) / l1 + (n1_hat - n2_hat * d).cross(e3) / l2;
    let g0 = -(g1 + g2 + g3);

    let w0 = effective_inv_mass(particles, pinned_rigid, idx[0]);
    let w1 = effective_inv_mass(particles, pinned_rigid, idx[1]);
    let w2 = effective_inv_mass(particles, pinned_rigid, idx[2]);
    let w3 = effective_inv_mass(particles, pinned_rigid, idx[3]);
    let weighted = w0 * g0.dot(g0) + w1 * g1.dot(g1) + w2 * g2.dot(g2) + w3 * g3.dot(g3);
    let alpha = compliance / h2;
    let denom = weighted + alpha;
    if denom <= Number::literal(1e-12) {
        return;
    }
    let dl = -(c + alpha * *lambda) / denom;
    *lambda = *lambda + dl;
    particles[idx[0]].position = p0 + g0 * (w0 * dl);
    particles[idx[1]].position = p1 + g1 * (w1 * dl);
    particles[idx[2]].position = p2 + g2 * (w2 * dl);
    particles[idx[3]].position = p3 + g3 * (w3 * dl);
}

fn solve_volume(
    particles: &mut [Particle],
    pinned_rigid: &[bool],
    idx: [usize; 4],
    rest_volume: Number,
    compliance: Number,
    h2: Number,
    lambda: &mut Number,
) {
    let p0 = particles[idx[0]].position;
    let p1 = particles[idx[1]].position;
    let p2 = particles[idx[2]].position;
    let p3 = particles[idx[3]].position;
    let six = Number::from_i32(6);
    let e1 = p1 - p0;
    let e2 = p2 - p0;
    let e3 = p3 - p0;
    let g1 = e2.cross(e3) / six;
    let g2 = e3.cross(e1) / six;
    let g3 = e1.cross(e2) / six;
    let g0 = -(g1 + g2 + g3);
    let volume = e1.cross(e2).dot(e3) / six;
    let c = volume - rest_volume;

    let w0 = effective_inv_mass(particles, pinned_rigid, idx[0]);
    let w1 = effective_inv_mass(particles, pinned_rigid, idx[1]);
    let w2 = effective_inv_mass(particles, pinned_rigid, idx[2]);
    let w3 = effective_inv_mass(particles, pinned_rigid, idx[3]);
    let weighted = w0 * g0.dot(g0) + w1 * g1.dot(g1) + w2 * g2.dot(g2) + w3 * g3.dot(g3);
    let alpha = compliance / h2;
    let denom = weighted + alpha;
    if denom <= Number::literal(1e-12) {
        return;
    }
    let dl = -(c + alpha * *lambda) / denom;
    *lambda = *lambda + dl;
    particles[idx[0]].position = p0 + g0 * (w0 * dl);
    particles[idx[1]].position = p1 + g1 * (w1 * dl);
    particles[idx[2]].position = p2 + g2 * (w2 * dl);
    particles[idx[3]].position = p3 + g3 * (w3 * dl);
}

fn resolve_fixed_contacts(
    particles: &mut [Particle],
    pinned_rigid: &[bool],
    prev_positions: &[Vector3],
    sweep_hits: &mut Vec<FixedHit<SweepHit>>,
    fixed: &FixedLevel,
    layers: u64,
    friction: Number,
    metrics: &mut StepMetrics,
) -> Result<(), DeformableError> {
    let mut query_error: Option<DeformableError> = None;
    for (index, particle) in particles.iter_mut().enumerate() {
        if pinned_rigid[index] {
            continue;
        }
        let r = particle.radius;
        let prev = prev_positions[index];
        let mut current = prev;
        let mut remaining = particle.position - prev;

        // 1. Continuous unilateral swept-sphere resolution prevents tunneling through thin
        //    two-sided triangles and heightfield cells while allowing free tangential sliding
        //    and upward/outward liftoff from resting surfaces within HalfTolerance.
        let mut swept_tested = false;
        if remaining != Vector3::ZERO {
            for _ in 0..4 {
                let sphere = Shape::Sphere {
                    center: current,
                    radius: r,
                };
                let counts = fixed.sweep(
                    sphere,
                    remaining,
                    layers,
                    SweepGap::HalfTolerance,
                    SweepMode::All,
                    sweep_hits,
                )?;
                metrics.contacts_visited += counts.pair_tests;
                if counts.pair_tests > 0 {
                    swept_tested = true;
                }
                let blocking = sweep_hits.iter().copied().find(|entry| {
                    let h = entry.hit;
                    h.fraction > Number::ZERO
                        || h.depth > Number::ZERO
                        || is_inward(remaining, h.normal)
                });
                if let Some(entry) = blocking {
                    let hit = entry.hit;
                    current = current + remaining * hit.fraction;
                    if hit.depth > Number::ZERO {
                        current = current + hit.normal * hit.depth;
                    }
                    metrics.contact_corrections += 1;
                    if entry.id.piece < 64 {
                        metrics.contacted_pieces |= 1_u64 << entry.id.piece;
                    }
                    let rem_frac = (Number::ONE - hit.fraction).max(Number::ZERO);
                    let mut slide = remaining * rem_frac;
                    let vn = slide.dot(hit.normal);
                    if vn < Number::ZERO {
                        slide = slide - hit.normal * vn;
                    }
                    if friction > Number::ZERO {
                        slide = slide * (Number::ONE - friction);
                    }
                    remaining = slide;
                    if remaining.dot(remaining) <= Number::literal(1e-12) {
                        break;
                    }
                } else {
                    current = current + remaining;
                    break;
                }
            }
            if !swept_tested {
                particle.position = current;
                continue;
            }
        }

        // 2. Resolve any residual static overlap (e.g. a moving fixed obstacle stepping into
        //    a resting particle between ticks).
        let ext = Vector3::new(r, r, r);
        fixed.visit_primitives(
            current - ext,
            current + ext,
            layers,
            |prim_id, primitive| {
                if query_error.is_some() {
                    return;
                }
                visit_primitive_shapes(primitive, |shape| {
                    if query_error.is_some() {
                        return;
                    }
                    metrics.contacts_visited += 1;
                    let sphere = Shape::Sphere {
                        center: current,
                        radius: r,
                    };
                    match depth(sphere, shape) {
                        Ok(pen) => {
                            if pen.depth > Number::ZERO {
                                current = current + pen.normal * pen.depth;
                                metrics.contact_corrections += 1;
                                if prim_id.piece < 64 {
                                    metrics.contacted_pieces |= 1_u64 << prim_id.piece;
                                }
                                if friction > Number::ZERO {
                                    let dx = current - prev;
                                    let dx_n = pen.normal * dx.dot(pen.normal);
                                    let dx_t = dx - dx_n;
                                    current = current - dx_t * friction;
                                }
                            }
                        }
                        Err(err) => query_error = Some(err.into()),
                    }
                });
            },
        );
        if let Some(err) = query_error {
            return Err(err);
        }
        particle.position = current;
    }
    Ok(())
}

fn is_inward(motion: Vector3, normal: Vector3) -> bool {
    let max_comp = motion.x.abs().max(motion.y.abs()).max(motion.z.abs());
    motion.dot(normal) < -max_comp / Number::from_i32(1 << 18)
}

fn visit_primitive_shapes(primitive: FixedPrimitive, mut visit: impl FnMut(Shape)) {
    match primitive {
        FixedPrimitive::Triangle(corners) => visit(Shape::Triangle { corners }),
        FixedPrimitive::Box { center, half_edges } => visit(Shape::Cuboid { center, half_edges }),
        FixedPrimitive::TerrainCell(corners) => {
            visit(Shape::Triangle {
                corners: [corners[0], corners[1], corners[2]],
            });
            visit(Shape::Triangle {
                corners: [corners[0], corners[2], corners[3]],
            });
        }
    }
}
