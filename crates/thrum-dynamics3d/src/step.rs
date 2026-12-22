//! The 3D step: a soft-constraint solver with sub-steps in the portable rules profile.
//!
//! Each tick rebuilds `SIM-3D`'s derived `ColliderIndex` with every body's exact placed
//! part shapes, finds candidate pairs from it using motion- and margin-widened query boxes
//! clipped to the query domain, and solves them serially in one fixed order, by the two
//! bodies' stable identities. Each sub-step advances velocities with damping, warm-starts
//! from the impulses each contact point held last time, solves each contact once as a soft
//! constraint, advances positions and turns, and relaxes. Bounce is applied at the end of
//! the tick.
use std::fmt;

use thrum_core::{
    StableId,
    profile::{Number as N, StateEncode},
};
use thrum_sim3d::{
    Collider, ColliderIndex, DOMAIN_BOUND, Neighbor, PartSlot, PlacedPart, Shape, Vector3, distance,
};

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
    /// Declared maximum number of bodies admitted by a step.
    pub max_bodies: u32,
    /// Declared maximum number of active contact pairs admitted by a step.
    pub max_contact_pairs: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tick: N::ONE / N::from_i32(60),
            substeps: 4,
            gravity: Vector3::new(N::ZERO, N::literal(-9.81), N::ZERO),
            max_bodies: u32::MAX,
            max_contact_pairs: u32::MAX,
        }
    }
}

/// One body paired with its stable identity.
#[derive(Clone, Debug, PartialEq)]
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
    /// A body is not finite, has an invalid pose, or has a placed part outside the index's domain.
    Body(StableId),
    /// The tick, sub-steps or gravity is invalid.
    Settings,
    /// The body count exceeds the declared `Settings::max_bodies` capacity.
    BodyCapacity {
        /// Bodies supplied to the step.
        count: u32,
        /// Declared maximum allowed.
        limit: u32,
    },
    /// Active contact pairs exceed the declared `Settings::max_contact_pairs` capacity.
    ContactPairCapacity {
        /// Active pairs discovered in the step.
        count: u32,
        /// Declared maximum allowed.
        limit: u32,
    },
    /// Two overlapping bodies have shapes whose 3D contact manifold is not yet supported.
    UnsupportedPair(StableId, StableId),
}

impl fmt::Display for StepError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate(id) => write!(f, "duplicate body identity {}", id.0),
            Self::Body(id) => write!(f, "invalid body {}", id.0),
            Self::Settings => f.write_str("invalid step settings"),
            Self::BodyCapacity { count, limit } => {
                write!(f, "body count {count} exceeds capacity limit {limit}")
            }
            Self::ContactPairCapacity { count, limit } => {
                write!(
                    f,
                    "contact pair count {count} exceeds capacity limit {limit}"
                )
            }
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
    /// Exact placed part shapes registered in the tick-start `ColliderIndex`.
    pub indexed_parts: usize,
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
    placed_scratch: Vec<PlacedPart>,
    colliders: Vec<Collider>,
    slots: Vec<PartSlot>,
    slot_ranks: Vec<usize>,
    body_part_ranges: Vec<(usize, usize)>,
    next_colliders: Vec<Collider>,
    next_slots: Vec<PartSlot>,
    next_slot_ranks: Vec<usize>,
    next_part_ranges: Vec<(usize, usize)>,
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

fn shape_aabb(shape: Shape) -> (Vector3, Vector3) {
    match shape {
        Shape::Sphere { center, radius } => {
            let ext = Vector3::new(radius, radius, radius);
            (center - ext, center + ext)
        }
        Shape::Capsule { ends, radius } => {
            let ext = Vector3::new(radius, radius, radius);
            let min = Vector3::new(
                ends[0].x.min(ends[1].x),
                ends[0].y.min(ends[1].y),
                ends[0].z.min(ends[1].z),
            ) - ext;
            let max = Vector3::new(
                ends[0].x.max(ends[1].x),
                ends[0].y.max(ends[1].y),
                ends[0].z.max(ends[1].z),
            ) + ext;
            (min, max)
        }
        Shape::Cuboid { center, half_edges } => {
            let ex = half_edges[0].x.abs() + half_edges[1].x.abs() + half_edges[2].x.abs();
            let ey = half_edges[0].y.abs() + half_edges[1].y.abs() + half_edges[2].y.abs();
            let ez = half_edges[0].z.abs() + half_edges[1].z.abs() + half_edges[2].z.abs();
            let ext = Vector3::new(ex, ey, ez);
            (center - ext, center + ext)
        }
        Shape::Triangle { corners } => {
            let min = Vector3::new(
                corners[0].x.min(corners[1].x).min(corners[2].x),
                corners[0].y.min(corners[1].y).min(corners[2].y),
                corners[0].z.min(corners[1].z).min(corners[2].z),
            );
            let max = Vector3::new(
                corners[0].x.max(corners[1].x).max(corners[2].x),
                corners[0].y.max(corners[1].y).max(corners[2].y),
                corners[0].z.max(corners[1].z).max(corners[2].z),
            );
            (min, max)
        }
    }
}

fn clipped_query_box(shape: Shape, widen: N) -> Shape {
    let (min, max) = shape_aabb(shape);
    let bound = N::from_i32(DOMAIN_BOUND);
    let neg_bound = -bound;
    let lo_x = (min.x - widen).clamp(neg_bound, bound);
    let lo_y = (min.y - widen).clamp(neg_bound, bound);
    let lo_z = (min.z - widen).clamp(neg_bound, bound);
    let hi_x = (max.x + widen).clamp(neg_bound, bound);
    let hi_y = (max.y + widen).clamp(neg_bound, bound);
    let hi_z = (max.z + widen).clamp(neg_bound, bound);
    let half = N::ONE / N::from_i32(2);
    let cx = (lo_x + hi_x) * half;
    let cy = (lo_y + hi_y) * half;
    let cz = (lo_z + hi_z) * half;
    let hx = ((hi_x - lo_x) * half)
        .min((bound - cx).max(N::ZERO))
        .min((cx - neg_bound).max(N::ZERO));
    let hy = ((hi_y - lo_y) * half)
        .min((bound - cy).max(N::ZERO))
        .min((cy - neg_bound).max(N::ZERO));
    let hz = ((hi_z - lo_z) * half)
        .min((bound - cz).max(N::ZERO))
        .min((cz - neg_bound).max(N::ZERO));
    Shape::Cuboid {
        center: Vector3::new(cx, cy, cz),
        half_edges: [
            Vector3::new(hx, N::ZERO, N::ZERO),
            Vector3::new(N::ZERO, hy, N::ZERO),
            Vector3::new(N::ZERO, N::ZERO, hz),
        ],
    }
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
    let separation = dist - (*ra + *rb);
    if separation > margin {
        return None;
    }
    let normal = if dist > N::ZERO {
        delta / dist
    } else {
        Vector3::AXES[0]
    };
    let half = N::ONE / N::from_i32(2);
    let point = a.position + normal * (*ra + separation * half);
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
            placed_scratch: Vec::new(),
            colliders: Vec::new(),
            slots: Vec::new(),
            slot_ranks: Vec::new(),
            body_part_ranges: Vec::new(),
            next_colliders: Vec::new(),
            next_slots: Vec::new(),
            next_slot_ranks: Vec::new(),
            next_part_ranges: Vec::new(),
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

    /// The derived `SIM-3D` [`ColliderIndex`] containing every body's exact placed part shapes.
    pub fn index(&self) -> &ColliderIndex {
        &self.index
    }

    /// Map a `ColliderIndex` slot back to its owning `(body_id, part_id)`.
    pub fn resolve_slot(&self, slot: u32) -> Option<PartSlot> {
        self.slots.get(slot as usize).copied()
    }

    /// All indexed part slot mappings in ascending slot order.
    pub fn slots(&self) -> &[PartSlot] {
        &self.slots
    }

    /// Rebuild the derived `ColliderIndex` from the current body poses without stepping time.
    ///
    /// Preserves the previous index on refusal.
    ///
    /// # Errors
    /// Refuses duplicate identities, invalid bodies, or placed parts outside the query domain.
    ///
    /// # Panics
    /// More than `u32::MAX` placed parts.
    pub fn rebuild_index(&mut self, bodies: &[BodyEntry]) -> Result<(), StepError> {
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
        self.build_exact_index(bodies)
    }

    fn build_exact_index(&mut self, bodies: &[BodyEntry]) -> Result<(), StepError> {
        self.next_colliders.clear();
        self.next_slots.clear();
        self.next_slot_ranks.clear();
        self.next_part_ranges.clear();

        for (rank, &index) in self.order.iter().enumerate() {
            let entry = &bodies[index];
            self.placed_scratch.clear();
            entry
                .body
                .shape()
                .place_parts(
                    entry.body.position,
                    entry.body.turn,
                    &mut self.placed_scratch,
                )
                .map_err(|_| StepError::Body(entry.id))?;
            let start = self.next_colliders.len();
            for &part in &self.placed_scratch {
                let slot =
                    u32::try_from(self.next_colliders.len()).expect("placed part count fits u32");
                self.next_colliders.push(Collider {
                    slot,
                    shape: part.shape,
                });
                self.next_slots.push(PartSlot {
                    body_id: entry.id,
                    part_id: part.part_id,
                });
                self.next_slot_ranks.push(rank);
            }
            self.next_part_ranges
                .push((start, self.next_colliders.len()));
        }

        self.index
            .build(&self.next_colliders)
            .map_err(|error| match error {
                thrum_sim3d::BuildError::SlotOrder(slot)
                | thrum_sim3d::BuildError::Triangle(slot)
                | thrum_sim3d::BuildError::InvalidShape(slot, _) => {
                    let rank = self.next_slot_ranks[slot as usize];
                    StepError::Body(bodies[self.order[rank]].id)
                }
            })?;
        std::mem::swap(&mut self.colliders, &mut self.next_colliders);
        std::mem::swap(&mut self.slots, &mut self.next_slots);
        std::mem::swap(&mut self.slot_ranks, &mut self.next_slot_ranks);
        std::mem::swap(&mut self.body_part_ranges, &mut self.next_part_ranges);
        Ok(())
    }

    /// Advance every body one tick and keep each pair's contact in `contacts`.
    ///
    /// Bodies may come in any order: the step orders them by stable identity, so the
    /// result for each body does not depend on it. Forces and torques are cleared.
    /// A world with no body and no contact does no work.
    ///
    /// # Errors
    /// Invalid settings, capacity overflow, a repeated identity, a body that is not finite
    /// or has a placed part outside the index's domain, or an overlapping non-sphere pair.
    /// Nothing is changed on refusal.
    ///
    /// # Panics
    /// More than `u32::MAX` bodies or placed parts.
    pub fn step(
        &mut self,
        settings: &Settings,
        bodies: &mut [BodyEntry],
        contacts: &mut Contacts,
    ) -> Result<(), StepError> {
        let valid = settings.tick.is_finite()
            && settings.tick > N::ZERO
            && settings.substeps > 0
            && settings.substeps <= 64
            && vec_is_finite(settings.gravity);
        if !valid {
            return Err(StepError::Settings);
        }
        let body_count = u32::try_from(bodies.len()).expect("body count fits u32");
        if body_count > settings.max_bodies {
            return Err(StepError::BodyCapacity {
                count: body_count,
                limit: settings.max_bodies,
            });
        }
        if bodies.is_empty() && contacts.pairs.is_empty() {
            self.stats = StepStats::default();
            return Ok(());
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

        self.build_exact_index(bodies)?;

        let dt = settings.tick;
        self.margins.clear();
        let mut max_travel = N::ZERO;
        for &index in &self.order {
            let body = &bodies[index].body;
            let reach = body.shape().max_reach_from(body.local_centre());
            let travel = if body.kind() == BodyKind::Static {
                N::ZERO
            } else {
                (body.linear.length() + body.angular.length() * reach) * dt
            };
            max_travel = max_travel.max(travel);
            self.margins.push(travel);
        }

        self.find_pairs(bodies, max_travel)?;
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
        self.stats.indexed_parts = self.slots.len();
        Ok(())
    }

    fn find_pairs(&mut self, bodies: &[BodyEntry], max_travel: N) -> Result<(), StepError> {
        self.candidates.clear();
        for rank in 0..self.order.len() {
            let body = &bodies[self.order[rank]].body;
            if body.kind() == BodyKind::Static {
                continue;
            }
            let widen = self.margins[rank] + max_travel + SPECULATIVE;
            let (start, end) = self.body_part_ranges[rank];
            for slot in start..end {
                let query_box = clipped_query_box(self.colliders[slot].shape, widen);
                self.index
                    .overlap(query_box, None, &mut self.neighbors)
                    .map_err(|_| StepError::Body(bodies[self.order[rank]].id))?;
                for &neighbor in &self.neighbors {
                    let other_rank = self.slot_ranks[neighbor.slot as usize];
                    if other_rank == rank {
                        continue;
                    }
                    let other_kind = bodies[self.order[other_rank]].body.kind();
                    let dynamic =
                        body.kind() == BodyKind::Dynamic || other_kind == BodyKind::Dynamic;
                    let once = other_kind == BodyKind::Static || other_rank > rank;
                    if dynamic && once {
                        self.candidates
                            .push((rank.min(other_rank), rank.max(other_rank)));
                    }
                }
            }
        }
        self.candidates.sort_unstable();
        self.candidates.dedup();
        Ok(())
    }

    fn parts_within_margin(&self, rank_a: usize, rank_b: usize, margin: N) -> bool {
        let (sa, ea) = self.body_part_ranges[rank_a];
        let (sb, eb) = self.body_part_ranges[rank_b];
        for collider_a in &self.colliders[sa..ea] {
            for collider_b in &self.colliders[sb..eb] {
                if let Ok(gap) = distance(collider_a.shape, collider_b.shape)
                    && gap <= margin
                {
                    return true;
                }
            }
        }
        false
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
            indexed_parts: self.slots.len(),
            ..StepStats::default()
        };
        let mut cursor = 0;
        for &(rank_a, rank_b) in &self.candidates {
            let entry_a = &bodies[self.order[rank_a]];
            let entry_b = &bodies[self.order[rank_b]];
            let margin = SPECULATIVE + self.margins[rank_a] + self.margins[rank_b];
            let both_spheres = matches!(
                (entry_a.body.shape(), entry_b.body.shape()),
                (BodyShape::Sphere { .. }, BodyShape::Sphere { .. })
            );
            if !both_spheres {
                if self.parts_within_margin(rank_a, rank_b, margin) {
                    return Err(StepError::UnsupportedPair(entry_a.id, entry_b.id));
                }
                continue;
            }
            let Some(found) = collide_spheres(&entry_a.body, &entry_b.body, margin) else {
                continue;
            };
            let next_count =
                u32::try_from(self.constraints.len() + 1).expect("constraint count fits u32");
            if next_count > settings.max_contact_pairs {
                return Err(StepError::ContactPairCapacity {
                    count: next_count,
                    limit: settings.max_contact_pairs,
                });
            }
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
                if body.linear_damping > N::ZERO {
                    motion.linear = motion.linear / (N::ONE + h * body.linear_damping);
                }
                let push = force * motion.inverse_mass + gravity * body.gravity_scale;
                motion.linear = motion.linear + push * h;
                if body.angular_damping > N::ZERO {
                    motion.angular = motion.angular / (N::ONE + h * body.angular_damping);
                }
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
