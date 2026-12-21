//! The 3D step: a soft-constraint solver with sub-steps in the portable rules profile.
//!
//! Each tick rebuilds `SIM-3D`'s derived `ColliderIndex`, finds candidate pairs from it,
//! and solves them serially in one fixed order, by the two bodies' stable identities.
//! Each sub-step advances velocities, warm-starts from the impulses each contact point
//! held last time, solves each contact once as a soft constraint, advances positions and
//! turns, and relaxes. Bounce is applied at the end of the tick.
use std::fmt;

use thrum_core::{
    StableId,
    profile::{Number as N, StateEncode},
};
use thrum_sim3d::{Collider, ColliderIndex, Neighbor, Shape, Vector3};

use crate::{
    Body, BodyKind, BodyShape, Inertia, Turn,
    body::{apply_inverse_inertia, vec_is_finite},
    contacts::{ContactPair, ContactPoint, Contacts},
};

/// Overlap a resting contact is allowed.
const SLOP: N = N::literal(0.005);
/// Gap within which a pair keeps contact points before either moves.
const SPECULATIVE: N = N::literal(0.02);
/// Stiffness of a contact between two moving bodies, capped at a quarter of the sub-step rate.
const CONTACT_HERTZ: N = N::literal(60.0);
/// Damping ratio of a contact.
const DAMPING_RATIO: N = N::literal(20.0);
/// Fastest an overlap is pushed apart, in metres a second.
const PUSH_OUT: N = N::literal(3.0);
/// Below this speed of approach a pair does not bounce.
const RESTITUTION_THRESHOLD: N = N::ONE;

/// Settings for one physics tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Tick duration in seconds.
    pub tick: N,
    /// Sub-steps per tick, from 1 to 64.
    pub substeps: u32,
    /// World gravity in metres per second squared.
    pub gravity: Vector3,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tick: N::ONE / N::from_i32(60),
            substeps: 4,
            gravity: Vector3::new(N::ZERO, N::literal(-9.81), N::ZERO),
        }
    }
}

/// One body paired with its stable identity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyEntry {
    /// Stable identity governing solver order and contact keys.
    pub id: StableId,
    /// The body's state.
    pub body: Body,
}

/// A step refused before it changed anything.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepError {
    /// Two bodies share a stable identity.
    Duplicate(StableId),
    /// A body is not finite, has an invalid pose, or is outside the index's domain.
    Body(StableId),
    /// The tick, sub-steps or gravity is invalid.
    Settings,
    /// Two overlapping bodies have shapes whose 3D contact manifold is not yet supported.
    UnsupportedPair(StableId, StableId),
}

impl fmt::Display for StepError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate(id) => write!(f, "duplicate body identity {}", id.0),
            Self::Body(id) => write!(f, "invalid body {}", id.0),
            Self::Settings => f.write_str("invalid step settings"),
            Self::UnsupportedPair(a, b) => {
                write!(f, "unsupported contact pair ({}, {})", a.0, b.0)
            }
        }
    }
}

impl std::error::Error for StepError {}

/// What the last step did, for tests, witnesses and costs. Not world state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepStats {
    /// Dynamic bodies the step moved.
    pub awake: usize,
    /// Candidate pairs tested in narrow phase.
    pub pairs: usize,
    /// Contact points the solver solved.
    pub solved: usize,
    /// The deepest overlap of any solved contact at the end of the step, in metres.
    pub deepest: N,
}

#[derive(Clone, Copy, Debug)]
struct Soft {
    bias_rate: N,
    mass_scale: N,
    impulse_scale: N,
}

impl Soft {
    fn new(hertz: N, ratio: N, h: N) -> Self {
        let omega = N::from_i32(2) * N::literal(std::f32::consts::PI) * hertz;
        let a1 = N::from_i32(2) * ratio + h * omega;
        let a2 = h * omega * a1;
        let a3 = N::ONE / (N::ONE + a2);
        Self {
            bias_rate: omega / a1,
            mass_scale: a2 * a3,
            impulse_scale: a3,
        }
    }
}

/// A body's solver state for one tick, held by rank in identity order.
#[derive(Clone, Copy, Debug)]
struct Motion {
    /// Linear velocity of the centre of mass.
    linear: Vector3,
    /// Angular velocity in world axes.
    angular: Vector3,
    /// Centre of mass displacement accumulated over the tick's sub-steps.
    moved: Vector3,
    /// Current orientation of the body during sub-steps.
    turn: Turn,
    /// Orientation at the start of the tick.
    start_turn: Turn,
    inverse_mass: N,
    local_inverse_inertia: Inertia,
}

#[derive(Clone, Copy, Debug, Default)]
struct Point {
    /// Contact offset from body A's centre of mass in body A's local axes at tick start.
    local_anchor_a: Vector3,
    /// Contact offset from body B's centre of mass in body B's local axes at tick start.
    local_anchor_b: Vector3,
    /// Contact offset in world axes at tick start (for effective mass and impulse arms).
    anchor_a: Vector3,
    anchor_b: Vector3,
    base_separation: N,
    separation: N,
    normal_mass: N,
    tangent_mass: [N; 2],
    normal_impulse: N,
    tangent_impulse: [N; 2],
    max_normal_impulse: N,
    relative_velocity: N,
    lift: N,
    total_impulse: N,
    feature: u32,
}

#[derive(Clone, Copy, Debug)]
struct Constraint {
    a: usize,
    b: usize,
    normal: Vector3,
    tangents: [Vector3; 2],
    friction: N,
    restitution: N,
    soft: Soft,
    count: usize,
    points: [Point; 4],
}

/// Reusable work for [`BodyStep::step`]. Holds nothing a later tick depends on.
pub struct BodyStep {
    order: Vec<usize>,
    colliders: Vec<Collider>,
    margins: Vec<N>,
    index: ColliderIndex,
    neighbors: Vec<Neighbor>,
    candidates: Vec<(usize, usize)>,
    constraints: Vec<Constraint>,
    motions: Vec<Motion>,
    pairs: Vec<ContactPair>,
    stats: StepStats,
}

impl Default for BodyStep {
    fn default() -> Self {
        Self::new()
    }
}

fn vec_unit(v: Vector3) -> Option<Vector3> {
    let len = v.length();
    (len.is_finite() && len > N::ZERO).then(|| v / len)
}

fn orthonormal_tangents(normal: Vector3) -> [Vector3; 2] {
    let pick = if normal.x.abs() < N::literal(0.9) {
        Vector3::AXES[0]
    } else {
        Vector3::AXES[1]
    };
    let t0 = vec_unit(normal.cross(pick)).unwrap_or(Vector3::AXES[1]);
    let t1 = vec_unit(normal.cross(t0)).unwrap_or(Vector3::AXES[2]);
    [t0, t1]
}

fn effective_mass(
    a: &Motion,
    b: &Motion,
    anchor_a: Vector3,
    anchor_b: Vector3,
    axis: Vector3,
) -> N {
    let ra_x_n = anchor_a.cross(axis);
    let rb_x_n = anchor_b.cross(axis);
    let ia_term = apply_inverse_inertia(a.start_turn, a.local_inverse_inertia, ra_x_n).dot(ra_x_n);
    let ib_term = apply_inverse_inertia(b.start_turn, b.local_inverse_inertia, rb_x_n).dot(rb_x_n);
    let denom = a.inverse_mass + b.inverse_mass + ia_term + ib_term;
    if denom > N::ZERO {
        N::ONE / denom
    } else {
        N::ZERO
    }
}

fn apply_impulse(motion: &mut [Motion], (ra, rb): (usize, usize), point: &Point, impulse: Vector3) {
    let a = &mut motion[ra];
    if a.inverse_mass > N::ZERO {
        a.linear = a.linear - impulse * a.inverse_mass;
        let torque = point.anchor_a.cross(impulse);
        a.angular = a.angular - apply_inverse_inertia(a.turn, a.local_inverse_inertia, torque);
    }
    let b = &mut motion[rb];
    if b.inverse_mass > N::ZERO {
        b.linear = b.linear + impulse * b.inverse_mass;
        let torque = point.anchor_b.cross(impulse);
        b.angular = b.angular + apply_inverse_inertia(b.turn, b.local_inverse_inertia, torque);
    }
}

fn relative_velocity(motion: &[Motion], (ra, rb): (usize, usize), point: &Point) -> Vector3 {
    let a = &motion[ra];
    let b = &motion[rb];
    let va = a.linear + a.angular.cross(point.anchor_a);
    let vb = b.linear + b.angular.cross(point.anchor_b);
    vb - va
}

fn current_separation(a: &Motion, b: &Motion, normal: Vector3, point: &Point) -> N {
    let cur_a = a.turn.rotate(point.local_anchor_a);
    let cur_b = b.turn.rotate(point.local_anchor_b);
    let d = (b.moved - a.moved) + (cur_b - cur_a);
    d.dot(normal) + point.base_separation
}

struct SphereManifold {
    normal: Vector3,
    point: Vector3,
    separation: N,
    feature: u32,
}

fn collide_spheres(a: &Body, b: &Body, margin: N) -> Option<SphereManifold> {
    let (BodyShape::Sphere { radius: ra }, BodyShape::Sphere { radius: rb }) =
        (a.shape(), b.shape())
    else {
        return None;
    };
    let delta = b.position - a.position;
    let dist = delta.length();
    let separation = dist - (ra + rb);
    if separation > margin {
        return None;
    }
    let normal = if dist > N::ZERO {
        delta / dist
    } else {
        Vector3::AXES[0]
    };
    let half = N::ONE / N::from_i32(2);
    let point = a.position + normal * (ra + separation * half);
    Some(SphereManifold {
        normal,
        point,
        separation,
        feature: 0,
    })
}

impl BodyStep {
    /// Empty work buffers; they grow to the largest world stepped.
    pub fn new() -> Self {
        Self {
            order: Vec::new(),
            colliders: Vec::new(),
            margins: Vec::new(),
            index: ColliderIndex::default(),
            neighbors: Vec::new(),
            candidates: Vec::new(),
            constraints: Vec::new(),
            motions: Vec::new(),
            pairs: Vec::new(),
            stats: StepStats::default(),
        }
    }

    /// What the last step did.
    pub fn stats(&self) -> StepStats {
        self.stats
    }

    /// Advance every body one tick and keep each pair's contact in `contacts`.
    ///
    /// Bodies may come in any order: the step orders them by stable identity, so the
    /// result for each body does not depend on it. Forces and torques are cleared.
    /// A world with no body and no contact does no work.
    ///
    /// # Errors
    /// Invalid settings, a repeated identity, a body that is not finite or is outside
    /// the index's domain, or an overlapping non-sphere pair. Nothing is changed on
    /// refusal.
    ///
    /// # Panics
    /// More than `u32::MAX` bodies.
    pub fn step(
        &mut self,
        settings: &Settings,
        bodies: &mut [BodyEntry],
        contacts: &mut Contacts,
    ) -> Result<(), StepError> {
        if bodies.is_empty() && contacts.pairs.is_empty() {
            self.stats = StepStats::default();
            return Ok(());
        }
        let valid = settings.tick.is_finite()
            && settings.tick > N::ZERO
            && settings.substeps > 0
            && settings.substeps <= 64
            && vec_is_finite(settings.gravity);
        if !valid {
            return Err(StepError::Settings);
        }
        self.order.clear();
        self.order.extend(0..bodies.len());
        self.order.sort_unstable_by_key(|&index| bodies[index].id);
        for pair in self.order.windows(2) {
            if bodies[pair[0]].id == bodies[pair[1]].id {
                return Err(StepError::Duplicate(bodies[pair[0]].id));
            }
        }
        for &index in &self.order {
            if !bodies[index].body.is_valid() {
                return Err(StepError::Body(bodies[index].id));
            }
        }

        let dt = settings.tick;
        let half = N::ONE / N::from_i32(2);
        self.colliders.clear();
        self.margins.clear();
        for (rank, &index) in self.order.iter().enumerate() {
            let body = &bodies[index].body;
            let reach = body.shape().reach() + body.local_centre().length();
            let travel = if body.kind() == BodyKind::Static {
                N::ZERO
            } else {
                (body.linear.length() + body.angular.length() * reach) * dt
            };
            self.margins.push(travel);
            let grow = travel + SPECULATIVE * half;
            let shape = match body.shape() {
                BodyShape::Sphere { .. } => body.shape().placed(body.position, body.turn, grow),
                BodyShape::Cuboid { .. } => Shape::Sphere {
                    center: body.position,
                    radius: body.shape().reach() + grow,
                },
            };
            self.colliders.push(Collider {
                slot: u32::try_from(rank).expect("body count fits u32"),
                shape,
            });
        }
        self.index
            .build(&self.colliders)
            .map_err(|error| match error {
                thrum_sim3d::BuildError::SlotOrder(slot)
                | thrum_sim3d::BuildError::Triangle(slot)
                | thrum_sim3d::BuildError::InvalidShape(slot, _) => {
                    StepError::Body(bodies[self.order[slot as usize]].id)
                }
            })?;

        self.find_pairs(bodies)?;
        self.prepare(settings, bodies, contacts)?;
        self.solve(settings, bodies);
        self.retain(bodies, contacts);

        let mut awake = 0;
        for (rank, &index) in self.order.iter().enumerate() {
            let body = &mut bodies[index].body;
            let motion = &self.motions[rank];
            if body.kind() != BodyKind::Static {
                if body.kind() == BodyKind::Dynamic {
                    awake += 1;
                }
                let start_com = body.centre();
                let new_com = start_com + motion.moved;
                body.turn = motion.turn;
                body.position = new_com - body.turn.rotate(body.local_centre());
                body.linear = motion.linear;
                body.angular = motion.angular;
            }
            body.clear_applied();
        }
        self.stats.awake = awake;
        Ok(())
    }

    fn find_pairs(&mut self, bodies: &[BodyEntry]) -> Result<(), StepError> {
        self.candidates.clear();
        for rank in 0..self.order.len() {
            let body = &bodies[self.order[rank]].body;
            if body.kind() == BodyKind::Static {
                continue;
            }
            let collider = self.colliders[rank];
            self.index
                .overlap(collider.shape, Some(collider.slot), &mut self.neighbors)
                .map_err(|_| StepError::Body(bodies[self.order[rank]].id))?;
            for &neighbor in &self.neighbors {
                let other_rank = neighbor.slot as usize;
                let other_kind = bodies[self.order[other_rank]].body.kind();
                let dynamic = body.kind() == BodyKind::Dynamic || other_kind == BodyKind::Dynamic;
                let once = other_kind == BodyKind::Static || other_rank > rank;
                if dynamic && once {
                    self.candidates
                        .push((rank.min(other_rank), rank.max(other_rank)));
                }
            }
        }
        self.candidates.sort_unstable();
        self.candidates.dedup();
        Ok(())
    }

    fn prepare(
        &mut self,
        settings: &Settings,
        bodies: &[BodyEntry],
        contacts: &Contacts,
    ) -> Result<(), StepError> {
        let substeps = N::from_i32(i32::try_from(settings.substeps).expect("bounded substeps"));
        let h = settings.tick / substeps;
        let hertz = CONTACT_HERTZ.min(substeps / settings.tick / N::from_i32(4));
        let moving_soft = Soft::new(hertz, DAMPING_RATIO, h);
        let fixed_soft = Soft::new(hertz * N::from_i32(2), DAMPING_RATIO, h);

        self.motions.clear();
        for &index in &self.order {
            let body = &bodies[index].body;
            let movable = body.kind() != BodyKind::Static;
            self.motions.push(Motion {
                linear: if movable { body.linear } else { Vector3::ZERO },
                angular: if movable { body.angular } else { Vector3::ZERO },
                moved: Vector3::ZERO,
                turn: body.turn,
                start_turn: body.turn,
                inverse_mass: body.inverse_mass(),
                local_inverse_inertia: body.local_inverse_inertia(),
            });
        }

        self.constraints.clear();
        self.stats = StepStats {
            pairs: self.candidates.len(),
            ..StepStats::default()
        };
        let mut cursor = 0;
        for &(rank_a, rank_b) in &self.candidates {
            let entry_a = &bodies[self.order[rank_a]];
            let entry_b = &bodies[self.order[rank_b]];
            let both_spheres = matches!(
                (entry_a.body.shape(), entry_b.body.shape()),
                (BodyShape::Sphere { .. }, BodyShape::Sphere { .. })
            );
            if !both_spheres {
                return Err(StepError::UnsupportedPair(entry_a.id, entry_b.id));
            }
            let margin = SPECULATIVE + self.margins[rank_a] + self.margins[rank_b];
            let Some(found) = collide_spheres(&entry_a.body, &entry_b.body, margin) else {
                continue;
            };
            let key = (entry_a.id, entry_b.id);
            while cursor < contacts.pairs.len()
                && (contacts.pairs[cursor].a, contacts.pairs[cursor].b) < key
            {
                cursor += 1;
            }
            let kept: &[ContactPoint] = contacts
                .pairs
                .get(cursor)
                .filter(|pair| (pair.a, pair.b) == key)
                .map_or(&[], ContactPair::kept);

            let motion_a = self.motions[rank_a];
            let motion_b = self.motions[rank_b];
            let normal = found.normal;
            let tangents = orthonormal_tangents(normal);
            let anchor_a = found.point - entry_a.body.centre();
            let anchor_b = found.point - entry_b.body.centre();
            let local_anchor_a = entry_a.body.turn.unrotate(anchor_a);
            let local_anchor_b = entry_b.body.turn.unrotate(anchor_b);
            let carried = kept.iter().find(|point| point.feature == found.feature);

            let fall = |entry: &BodyEntry| {
                if entry.body.kind() == BodyKind::Dynamic {
                    settings.gravity * entry.body.gravity_scale
                } else {
                    Vector3::ZERO
                }
            };
            let (fall_a, fall_b) = (fall(entry_a), fall(entry_b));

            let mut point = Point {
                local_anchor_a,
                local_anchor_b,
                anchor_a,
                anchor_b,
                base_separation: found.separation - (anchor_b - anchor_a).dot(normal),
                separation: found.separation,
                normal_mass: effective_mass(&motion_a, &motion_b, anchor_a, anchor_b, normal),
                tangent_mass: [
                    effective_mass(&motion_a, &motion_b, anchor_a, anchor_b, tangents[0]),
                    effective_mass(&motion_a, &motion_b, anchor_a, anchor_b, tangents[1]),
                ],
                normal_impulse: carried.map_or(N::ZERO, |p| p.normal_impulse),
                tangent_impulse: carried.map_or([N::ZERO, N::ZERO], |p| p.tangent_impulse),
                feature: found.feature,
                ..Point::default()
            };
            let approach = normal.dot(relative_velocity(&self.motions, (rank_a, rank_b), &point));
            let pull = (fall_a - fall_b).dot(normal);
            point.relative_velocity =
                if approach < N::ZERO && pull > N::ZERO && found.separation > N::ZERO {
                    -(approach * approach + N::from_i32(2) * pull * found.separation).sqrt()
                } else {
                    approach
                };
            point.lift = pull.max(N::ZERO) * h;

            let mut points = [Point::default(); 4];
            points[0] = point;
            self.constraints.push(Constraint {
                a: rank_a,
                b: rank_b,
                normal,
                tangents,
                friction: (entry_a.body.friction * entry_b.body.friction).sqrt(),
                restitution: entry_a.body.restitution.max(entry_b.body.restitution),
                soft: if motion_a.inverse_mass == N::ZERO || motion_b.inverse_mass == N::ZERO {
                    fixed_soft
                } else {
                    moving_soft
                },
                count: 1,
                points,
            });
        }
        Ok(())
    }

    fn solve(&mut self, settings: &Settings, bodies: &[BodyEntry]) {
        let substeps = N::from_i32(i32::try_from(settings.substeps).expect("bounded substeps"));
        let h = settings.tick / substeps;
        let inverse_h = substeps / settings.tick;
        let gravity = settings.gravity;
        self.stats.solved = self.constraints.iter().map(|c| c.count).sum();

        for _ in 0..settings.substeps {
            for (rank, &index) in self.order.iter().enumerate() {
                let body = &bodies[index].body;
                if body.kind() != BodyKind::Dynamic {
                    continue;
                }
                let (force, torque) = body.applied();
                let motion = &mut self.motions[rank];
                let push = force * motion.inverse_mass + gravity * body.gravity_scale;
                motion.linear = motion.linear + push * h;
                if torque != Vector3::ZERO {
                    motion.angular = motion.angular
                        + apply_inverse_inertia(motion.turn, motion.local_inverse_inertia, torque)
                            * h;
                }
            }
            for c in &self.constraints {
                for point in &c.points[..c.count] {
                    let impulse = c.normal * point.normal_impulse
                        + c.tangents[0] * point.tangent_impulse[0]
                        + c.tangents[1] * point.tangent_impulse[1];
                    apply_impulse(&mut self.motions, (c.a, c.b), point, impulse);
                }
            }
            self.solve_contacts(inverse_h, true);
            for (rank, &index) in self.order.iter().enumerate() {
                if bodies[index].body.kind() == BodyKind::Static {
                    continue;
                }
                let motion = &mut self.motions[rank];
                motion.moved = motion.moved + motion.linear * h;
                motion.turn = motion.turn.advance(motion.angular, h);
            }
            self.solve_contacts(inverse_h, false);
            for c in &mut self.constraints {
                for point in &mut c.points[..c.count] {
                    point.total_impulse = point.total_impulse + point.normal_impulse;
                }
            }
        }
        self.restitution();
    }

    fn solve_contacts(&mut self, inverse_h: N, bias: bool) {
        let motions = &mut self.motions;
        for c in &mut self.constraints {
            let (a, b) = (motions[c.a], motions[c.b]);
            for point in &mut c.points[..c.count] {
                let separation = current_separation(&a, &b, c.normal, point);
                let (velocity_bias, mass_scale, impulse_scale) = if separation > N::ZERO {
                    (separation * inverse_h, N::ONE, N::ZERO)
                } else if bias {
                    (
                        (c.soft.bias_rate * separation).max(-PUSH_OUT),
                        c.soft.mass_scale,
                        c.soft.impulse_scale,
                    )
                } else {
                    (N::ZERO, N::ONE, N::ZERO)
                };
                let speed = relative_velocity(motions, (c.a, c.b), point).dot(c.normal);
                let change = -(point.normal_mass * mass_scale * (speed + velocity_bias))
                    - impulse_scale * point.normal_impulse;
                let total = (point.normal_impulse + change).max(N::ZERO);
                let applied = total - point.normal_impulse;
                point.normal_impulse = total;
                point.max_normal_impulse = point.max_normal_impulse.max(applied);
                apply_impulse(motions, (c.a, c.b), point, c.normal * applied);
            }
            for point in &mut c.points[..c.count] {
                let limit = c.friction * point.normal_impulse;
                for axis in 0..2 {
                    let t = c.tangents[axis];
                    let speed = relative_velocity(motions, (c.a, c.b), point).dot(t);
                    let total = (point.tangent_impulse[axis] - point.tangent_mass[axis] * speed)
                        .clamp(-limit, limit);
                    let applied = total - point.tangent_impulse[axis];
                    point.tangent_impulse[axis] = total;
                    apply_impulse(motions, (c.a, c.b), point, t * applied);
                }
            }
        }
    }

    fn restitution(&mut self) {
        let motions = &mut self.motions;
        for c in &mut self.constraints {
            if c.restitution == N::ZERO {
                continue;
            }
            for point in &mut c.points[..c.count] {
                if point.relative_velocity > -RESTITUTION_THRESHOLD
                    || point.max_normal_impulse == N::ZERO
                {
                    continue;
                }
                let speed = relative_velocity(motions, (c.a, c.b), point).dot(c.normal);
                let change = -(point.normal_mass
                    * (speed + c.restitution * point.relative_velocity - point.lift));
                let total = (point.normal_impulse + change).max(N::ZERO);
                let applied = total - point.normal_impulse;
                point.normal_impulse = total;
                point.max_normal_impulse = point.max_normal_impulse.max(applied);
                point.total_impulse = point.total_impulse + applied;
                apply_impulse(motions, (c.a, c.b), point, c.normal * applied);
            }
        }
    }

    fn retain(&mut self, bodies: &[BodyEntry], contacts: &mut Contacts) {
        self.pairs.clear();
        for c in &self.constraints {
            let a = bodies[self.order[c.a]].id;
            let b = bodies[self.order[c.b]].id;
            let points = &c.points[..c.count];
            for point in points {
                let overlap =
                    -current_separation(&self.motions[c.a], &self.motions[c.b], c.normal, point);
                self.stats.deepest = self.stats.deepest.max(overlap);
            }
            let impulse = points
                .iter()
                .fold(N::ZERO, |sum, point| sum + point.total_impulse);
            let closest = points
                .iter()
                .fold(points[0].separation, |low, point| low.min(point.separation));
            let touching = impulse > N::ZERO || closest <= SLOP;
            let mut kept = [ContactPoint::default(); 4];
            for (slot, point) in points.iter().enumerate() {
                kept[slot] = ContactPoint {
                    feature: point.feature,
                    normal_impulse: point.normal_impulse,
                    tangent_impulse: point.tangent_impulse,
                };
            }
            self.pairs.push(ContactPair {
                a,
                b,
                touching,
                count: u8::try_from(c.count).expect("four points"),
                points: kept,
            });
        }
        std::mem::swap(&mut contacts.pairs, &mut self.pairs);
    }
}
