//! The step: a soft-constraint solver with sub-steps, after Box2D 3's soft step.
//!
//! Each tick rebuilds the derived index, finds pairs from it, and solves them serially
//! in one fixed order, by the two bodies' stable identities. Each sub-step advances
//! velocities, applies the impulses each contact point held last time, solves each
//! contact once as a soft constraint, advances positions and relaxes. Bounce is applied
//! at the end of the tick.
use super::collide::{Manifold, collide};
use super::contacts::{ContactEvent, ContactEventKind, Contacts, KeptPoint, Pair};
use super::math::{add, cross, dot, half, length, scale, spin, sub, vector};
use super::{Body, BodyEntry, BodyKind, Rotation, Settings};
use crate::{Circle, CircleIndex};
use thrum_core::{
    StableId,
    profile::{Number as N, StateEncode, Vector},
};

/// Overlap a resting contact is allowed.
const SLOP: N = N::literal(0.005);
/// Gap within which a pair keeps contact points before either moves.
pub(super) const SPECULATIVE: N = N::literal(0.02);
/// Stiffness of a contact between two moving bodies, capped at a quarter of the sub-step rate.
const CONTACT_HERTZ: N = N::literal(60.0);
/// Damping ratio of a contact.
const DAMPING_RATIO: N = N::literal(20.0);
/// Fastest an overlap is pushed apart, in units a second.
const PUSH_OUT: N = N::literal(3.0);
/// Below this speed of approach a pair does not bounce.
const RESTITUTION_THRESHOLD: N = N::ONE;
/// A body slower than this, in units a second at its rim, counts as still.
const SLEEP_SPEED: N = N::literal(0.05);
/// An island whose every body has been still this many seconds sleeps.
const TIME_TO_SLEEP: N = N::literal(0.5);

/// A step refused before it changed anything.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepError {
    /// Two bodies share a stable identity.
    Duplicate(StableId),
    /// A body is not finite or is outside the index's domain.
    Body(StableId),
    /// The tick, sub-steps, gravity, threshold or cell size is invalid.
    Settings,
}

impl std::fmt::Display for StepError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for StepError {}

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
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Motion {
    pub(super) linear: Vector,
    angular: N,
    moved: Vector,
    turned: Rotation,
    pub(super) inverse_mass: N,
    inverse_inertia: N,
    /// How fast the moving floor under it goes, for a body that its floor takes along. Damping slows
    /// it toward this.
    pub(super) floor: Vector,
}

impl Motion {
    /// Go on for a sub-step at the velocities it has.
    fn advance(&mut self, h: N) {
        self.moved = add(self.moved, scale(self.linear, h));
        self.turned = self.turned.advance(h * self.angular);
    }
}

impl Body {
    /// Where a tick takes a body that nothing pushes, at the velocities it has. A kinematic body
    /// ends a step here to the bit.
    pub fn coasted(&self, settings: &Settings) -> (Vector, Rotation) {
        let mut motion = Motion {
            linear: self.linear,
            angular: self.angular,
            ..Motion::default()
        };
        let h = settings.substep();
        for _ in 0..settings.substeps {
            motion.advance(h);
        }
        (
            add(self.position, motion.moved),
            self.rotation.then(motion.turned),
        )
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Point {
    anchor_a: Vector,
    anchor_b: Vector,
    base_separation: N,
    separation: N,
    normal_mass: N,
    tangent_mass: N,
    normal_impulse: N,
    tangent_impulse: N,
    max_normal_impulse: N,
    relative_velocity: N,
    lift: N,
    total_impulse: N,
    feature: u32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Constraint {
    pub(super) a: usize,
    pub(super) b: usize,
    pub(super) normal: Vector,
    pub(super) centre: Vector,
    pub(super) friction: N,
    restitution: N,
    /// What to add to the speed at which its sides slide, along the tangent, for a moving floor that
    /// has yet to give a part of its speed to the body on it.
    held_back: N,
    soft: Soft,
    count: usize,
    points: [Point; 2],
}

impl Constraint {
    /// How hard its points press for a sub-step.
    pub(super) fn load(&self) -> N {
        let points = self.points[..self.count].iter();
        points.fold(N::ZERO, |sum, point| sum + point.normal_impulse)
    }

    /// Let the floor under this body rub on it as if it went slower by so much.
    pub(super) fn hold_back(&mut self, rank: usize, by: Vector) {
        if by != Vector::default() {
            let by = dot(by, tangent(self.normal));
            self.held_back = if self.a == rank { -by } else { by };
        }
    }

    /// Whether its bodies pressed each other in the tick.
    pub(super) fn pushed(&self) -> bool {
        let mut points = self.points[..self.count].iter();
        points.any(|point| point.total_impulse > N::ZERO)
    }

    /// How hard they did, over the tick.
    pub(super) fn pressed(&self) -> N {
        let points = self.points[..self.count].iter();
        points.fold(N::ZERO, |sum, point| sum + point.total_impulse)
    }
}

/// The moving floor under a body.
#[derive(Clone, Copy)]
pub(super) struct Floor {
    /// Its contact, among the tick's constraints.
    pub(super) contact: usize,
    /// How fast it goes where the body stands, and where the body will be half-way through the tick,
    /// so that a body goes round with a platform that turns and not off along the tangent.
    pub(super) velocity: Vector,
    pub(super) ahead: Vector,
    /// The part of that which the body has.
    pub(super) given: Vector,
    /// The same before anything held the body back.
    pub(super) gave: Vector,
    /// Whether it takes the body along, and does not leave it to friction alone.
    pub(super) takes: bool,
}

/// What the last step did, for tests, witnesses and costs. Not world state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepStats {
    /// Dynamic bodies the step moved.
    pub awake: usize,
    /// Dynamic bodies that slept through it.
    pub asleep: usize,
    /// Contacts the solver solved.
    pub solved: usize,
    /// Bodies that fell asleep at its end.
    pub slept: usize,
    /// The deepest overlap of any solved contact at the end of the step, in units.
    pub deepest: N,
    /// Sleeping bodies it woke.
    pub woke: usize,
}

/// Reusable work for [`BodyStep::step`]. Holds nothing a later tick depends on.
pub struct BodyStep {
    pub(super) order: Vec<usize>,
    ids: Vec<StableId>,
    /// Whether each body, by rank, moves this tick and so looks for pairs.
    pub(super) active: Vec<bool>,
    /// Island parents, by rank.
    parents: Vec<usize>,
    /// Least time still in each island, by root rank.
    least: Vec<N>,
    stats: StepStats,
    circles: Vec<Circle>,
    margins: Vec<N>,
    index: Option<(N, CircleIndex)>,
    candidates: Vec<(usize, usize)>,
    pub(super) constraints: Vec<Constraint>,
    pub(super) motions: Vec<Motion>,
    /// The moving floor under each body, by rank.
    pub(super) floors: Vec<Option<Floor>>,
    pairs: Vec<Pair>,
}

impl Default for BodyStep {
    fn default() -> Self {
        Self::new()
    }
}

fn apply(motion: &mut [Motion], (ra, rb): (usize, usize), point: &Point, impulse: Vector) {
    let a = &mut motion[ra];
    a.linear = sub(a.linear, scale(impulse, a.inverse_mass));
    a.angular = a.angular - a.inverse_inertia * cross(point.anchor_a, impulse);
    let b = &mut motion[rb];
    b.linear = add(b.linear, scale(impulse, b.inverse_mass));
    b.angular = b.angular + b.inverse_inertia * cross(point.anchor_b, impulse);
}

fn relative(motion: &[Motion], (ra, rb): (usize, usize), point: &Point) -> Vector {
    let a = &motion[ra];
    let b = &motion[rb];
    sub(
        add(b.linear, spin(b.angular, point.anchor_b)),
        add(a.linear, spin(a.angular, point.anchor_a)),
    )
}

fn root(parents: &mut [usize], mut rank: usize) -> usize {
    while parents[rank] != rank {
        let parent = parents[rank];
        parents[rank] = parents[parent];
        rank = parent;
    }
    rank
}

/// Join two islands. The lesser rank is the root, so islands do not depend on the order
/// of joins.
fn join(parents: &mut [usize], a: usize, b: usize) {
    let (a, b) = (root(parents, a), root(parents, b));
    if a != b {
        parents[a.max(b)] = a.min(b);
    }
}

/// A contact point's separation after the bodies have moved and turned by `a` and `b`.
fn separation(a: &Motion, b: &Motion, normal: Vector, point: &Point) -> N {
    let d = add(
        sub(b.moved, a.moved),
        sub(
            b.turned.rotate(point.anchor_b),
            a.turned.rotate(point.anchor_a),
        ),
    );
    dot(d, normal) + point.base_separation
}

fn tangent(normal: Vector) -> Vector {
    vector(normal.y, -normal.x)
}

impl BodyStep {
    /// Empty work buffers; they grow to the largest world stepped.
    pub fn new() -> Self {
        Self {
            order: Vec::new(),
            ids: Vec::new(),
            active: Vec::new(),
            parents: Vec::new(),
            least: Vec::new(),
            stats: StepStats::default(),
            circles: Vec::new(),
            margins: Vec::new(),
            index: None,
            candidates: Vec::new(),
            constraints: Vec::new(),
            motions: Vec::new(),
            floors: Vec::new(),
            pairs: Vec::new(),
        }
    }

    /// Advance every body one tick, keep each pair's contact in `contacts`, and append
    /// the tick's contact events to `events` in the pairs' fixed order.
    ///
    /// Bodies may come in any order: the step orders them by stable identity, so the
    /// result for each body does not depend on it. Forces and torques are cleared.
    /// A world with no body and no contact does no work.
    ///
    /// # Errors
    /// Invalid settings, a repeated identity, or a body that is not finite or is outside
    /// the index's domain. Nothing is changed on refusal.
    ///
    /// # Panics
    /// More than `u32::MAX` bodies.
    pub fn step(
        &mut self,
        settings: &Settings,
        bodies: &mut [BodyEntry],
        contacts: &mut Contacts,
        events: &mut Vec<ContactEvent>,
    ) -> Result<(), StepError> {
        self.run(settings, bodies, contacts, events)
    }

    pub(super) fn run(
        &mut self,
        settings: &Settings,
        bodies: &mut [BodyEntry],
        contacts: &mut Contacts,
        events: &mut Vec<ContactEvent>,
    ) -> Result<(), StepError> {
        if bodies.is_empty() && contacts.pairs.is_empty() {
            return Ok(());
        }
        let valid = settings.tick.is_finite()
            && settings.tick > N::ZERO
            && settings.substeps > 0
            && settings.substeps <= 64
            && settings.gravity.is_finite()
            && settings.report_threshold.is_finite();
        if !valid {
            return Err(StepError::Settings);
        }
        if self
            .index
            .as_ref()
            .is_none_or(|(cell, _)| *cell != settings.cell)
        {
            let index = CircleIndex::new(settings.cell).map_err(|_| StepError::Settings)?;
            self.index = Some((settings.cell, index));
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
            if !bodies[index].body.is_finite() {
                return Err(StepError::Body(bodies[index].id));
            }
        }
        self.stats = StepStats::default();
        self.ids.clear();
        self.ids
            .extend(self.order.iter().map(|&index| bodies[index].id));
        self.wake(bodies, contacts);
        let dt = settings.tick;
        self.circles.clear();
        self.margins.clear();
        for (rank, &index) in self.order.iter().enumerate() {
            let body = &bodies[index].body;
            let bound = body.shape.bound();
            let travel = if self.active[rank] {
                (length(body.linear) + body.angular.abs() * bound) * dt
            } else {
                N::ZERO
            };
            self.margins.push(travel);
            self.circles.push(Circle {
                slot: u32::try_from(rank).expect("body count fits u32"),
                centre: body.position,
                radius: bound + travel + SPECULATIVE * half(),
            });
        }
        self.candidates.clear();
        if self.active.contains(&true) {
            let (_, index) = self.index.as_mut().expect("index made above");
            index.build(&self.circles).map_err(|error| match error {
                crate::QueryError::Body(slot) => {
                    StepError::Body(bodies[self.order[slot as usize]].id)
                }
                _ => StepError::Settings,
            })?;
            if bodies.iter().any(|entry| entry.body.asleep) {
                self.wake_touched(bodies);
            }
            self.find_pairs(bodies);
        }
        self.prepare(settings, bodies, contacts);
        self.ride(settings, bodies);
        self.solve(settings, bodies);
        self.hold_carried(bodies);
        self.report(settings, bodies, contacts, events);
        std::mem::swap(&mut contacts.pairs, &mut self.pairs);
        for (rank, &index) in self.order.iter().enumerate() {
            let body = &mut bodies[index].body;
            let motion = &self.motions[rank];
            if self.active[rank] {
                body.position = add(body.position, motion.moved);
                // An upright body keeps its turn bit for bit: no renormalisation drifts it.
                if !body.is_upright() {
                    body.rotation = body.rotation.then(motion.turned);
                }
                body.linear = motion.linear;
                if body.kind == BodyKind::Dynamic {
                    body.rides = self.rides(rank);
                }
                body.angular = if body.is_upright() {
                    N::ZERO
                } else {
                    motion.angular
                };
            }
            body.force = Vector::default();
            body.torque = N::ZERO;
        }
        self.sleep(settings, bodies, contacts);
        if let Some(ids) = &mut contacts.supports {
            ids.clear();
            ids.extend(
                self.order
                    .iter()
                    .map(|&i| &bodies[i])
                    .filter(|entry| entry.body.kind != BodyKind::Dynamic)
                    .map(|entry| entry.id),
            );
        }
        Ok(())
    }

    /// What the last step did.
    pub fn stats(&self) -> StepStats {
        self.stats
    }

    fn root(&mut self, rank: usize) -> usize {
        root(&mut self.parents, rank)
    }

    /// Mark which bodies move this tick. A sleeping island wakes whole when a rule stirs
    /// one of its bodies or a body one of them touched is gone.
    fn wake(&mut self, bodies: &mut [BodyEntry], contacts: &Contacts) {
        let count = self.order.len();
        self.parents.clear();
        self.parents.extend(0..count);
        self.active.clear();
        let mut sleepers = false;
        for &index in &self.order {
            let body = &bodies[index].body;
            let moving = match body.kind {
                BodyKind::Static => false,
                BodyKind::Kinematic => body.linear != Vector::default() || body.angular != N::ZERO,
                BodyKind::Dynamic => !body.asleep,
            };
            sleepers |= body.asleep;
            let added = body.kind != BodyKind::Dynamic
                && contacts
                    .supports
                    .as_ref()
                    .is_some_and(|ids| ids.binary_search(&bodies[index].id).is_err());
            self.active.push(moving || added);
        }
        if !sleepers {
            return;
        }
        // Sleeping islands, from the pairs they kept: every pair two sleeping bodies keep
        // had contact points when they fell asleep.
        let order = &self.order;
        let sleeping = |rank: usize| bodies[order[rank]].body.asleep;
        let mut stirred = Vec::new();
        for pair in &contacts.pairs {
            let ids = &self.ids;
            let rank = |id| ids.binary_search(&id).ok();
            match (rank(pair.a), rank(pair.b)) {
                (Some(a), Some(b)) => {
                    if sleeping(a) && sleeping(b) {
                        join(&mut self.parents, a, b);
                    } else if sleeping(a) && self.active[b] {
                        stirred.push(a);
                    } else if sleeping(b) && self.active[a] {
                        stirred.push(b);
                    }
                }
                (Some(left), None) | (None, Some(left)) => {
                    if sleeping(left) {
                        stirred.push(left);
                    }
                }
                (None, None) => {}
            }
        }
        for (rank, &index) in self.order.iter().enumerate() {
            if bodies[index].body.asleep && bodies[index].body.stirred() {
                stirred.push(rank);
            }
        }
        self.wake_islands(bodies, &stirred);
    }

    /// Wake every sleeping body in the islands of `ranks`.
    fn wake_islands(&mut self, bodies: &mut [BodyEntry], ranks: &[usize]) {
        if ranks.is_empty() {
            return;
        }
        let mut roots: Vec<usize> = ranks.iter().map(|&rank| self.root(rank)).collect();
        roots.sort_unstable();
        roots.dedup();
        for rank in 0..self.order.len() {
            let body = &mut bodies[self.order[rank]].body;
            if !body.asleep {
                continue;
            }
            let root = self.root(rank);
            if roots.binary_search(&root).is_ok() {
                let body = &mut bodies[self.order[rank]].body;
                body.wake();
                self.active[rank] = true;
                self.stats.woke += 1;
            }
        }
    }

    /// Wake each sleeping island a moving body reaches this tick.
    fn wake_touched(&mut self, bodies: &mut [BodyEntry]) {
        let (_, index) = self.index.as_ref().expect("index built");
        let mut touched = Vec::new();
        for rank in 0..self.order.len() {
            if !self.active[rank] {
                continue;
            }
            let body = &bodies[self.order[rank]].body;
            let circle = self.circles[rank];
            let order = &self.order;
            let margins = &self.margins;
            index
                .overlap(circle.centre, circle.radius, |other| {
                    let other_rank = other.slot as usize;
                    let other_body = &bodies[order[other_rank]].body;
                    if other_body.asleep {
                        let margin = SPECULATIVE + margins[rank] + margins[other_rank];
                        if collide(body, other_body, margin).count > 0 {
                            touched.push(other_rank);
                        }
                    }
                })
                .expect("validated circles");
        }
        self.wake_islands(bodies, &touched);
    }

    /// Count each awake body's time still, and put to sleep each island whose every body
    /// has been still long enough. Islands join dynamic bodies through touching pairs.
    fn sleep(&mut self, settings: &Settings, bodies: &mut [BodyEntry], contacts: &Contacts) {
        let count = self.order.len();
        self.parents.clear();
        self.parents.extend(0..count);
        let dt = settings.tick;
        let mut awake = 0;
        for (rank, &index) in self.order.iter().enumerate() {
            let body = &mut bodies[index].body;
            if body.kind != BodyKind::Dynamic {
                continue;
            }
            if body.asleep {
                self.stats.asleep += 1;
                continue;
            }
            awake += 1;
            let bound = body.shape.bound();
            let motion = &self.motions[rank];
            let speed = length(body.linear) + bound * body.angular.abs();
            let shift = (length(motion.moved) + bound * motion.turned.sin.abs()) / dt * half();
            let still = speed.max(shift) < SLEEP_SPEED;
            body.set_still_for(if still {
                (body.still_for() + dt).min(TIME_TO_SLEEP)
            } else {
                N::ZERO
            });
        }
        self.stats.awake = awake;
        if awake == 0 {
            return;
        }
        // A pair with contact points, touching or about to, joins two dynamic bodies into one
        // island, as Box2D 3's speculative contacts do: a body resting a hair from a pile
        // sleeps and wakes with it.
        for c in &self.constraints {
            let (a, b) = (c.a, c.b);
            let kind = |rank: usize| bodies[self.order[rank]].body.kind;
            let touching = || {
                contacts
                    .pairs
                    .binary_search_by_key(&(self.ids[a], self.ids[b]), |pair| (pair.a, pair.b))
                    .is_ok_and(|at| contacts.pairs[at].touching)
            };
            match (kind(a), kind(b)) {
                (BodyKind::Dynamic, BodyKind::Dynamic) => join(&mut self.parents, a, b),
                // A body a moving kinematic body touches is kept awake.
                (BodyKind::Kinematic, BodyKind::Dynamic) if self.active[a] && touching() => {
                    bodies[self.order[b]].body.set_still_for(N::ZERO);
                }
                (BodyKind::Dynamic, BodyKind::Kinematic) if self.active[b] && touching() => {
                    bodies[self.order[a]].body.set_still_for(N::ZERO);
                }
                _ => {}
            }
        }
        self.least.clear();
        self.least.resize(count, TIME_TO_SLEEP);
        for rank in 0..count {
            let body = &bodies[self.order[rank]].body;
            if body.kind == BodyKind::Dynamic && !body.asleep {
                let root = self.root(rank);
                self.least[root] = self.least[root].min(body.still_for());
            }
        }
        for rank in 0..count {
            let body = &bodies[self.order[rank]].body;
            if body.kind != BodyKind::Dynamic || body.asleep {
                continue;
            }
            let root = self.root(rank);
            if self.least[root] >= TIME_TO_SLEEP {
                bodies[self.order[rank]].body.fall_asleep();
                self.stats.slept += 1;
            }
        }
    }

    fn find_pairs(&mut self, bodies: &[BodyEntry]) {
        let (_, index) = self.index.as_ref().expect("index built");
        for (rank, &body_index) in self.order.iter().enumerate() {
            if !self.active[rank] {
                continue;
            }
            let body = &bodies[body_index].body;
            let circle = self.circles[rank];
            let order = &self.order;
            let active = &self.active;
            let candidates = &mut self.candidates;
            index
                .overlap(circle.centre, circle.radius, |other| {
                    let other_rank = other.slot as usize;
                    if other_rank == rank {
                        return;
                    }
                    let other_kind = bodies[order[other_rank]].body.kind;
                    let dynamic = body.kind == BodyKind::Dynamic || other_kind == BodyKind::Dynamic;
                    let once = !active[other_rank] || other_rank > rank;
                    if dynamic && once {
                        candidates.push((rank.min(other_rank), rank.max(other_rank)));
                    }
                })
                .expect("validated circles");
        }
        self.candidates.sort_unstable();
    }

    fn prepare(&mut self, settings: &Settings, bodies: &[BodyEntry], contacts: &Contacts) {
        let substeps = N::from_i32(i32::try_from(settings.substeps).expect("bounded substeps"));
        let h = settings.substep();
        let hertz = CONTACT_HERTZ.min(substeps / settings.tick / N::from_i32(4));
        let moving_soft = Soft::new(hertz, DAMPING_RATIO, h);
        let fixed_soft = Soft::new(hertz * N::from_i32(2), DAMPING_RATIO, h);
        self.motions.clear();
        for (rank, &index) in self.order.iter().enumerate() {
            let body = &bodies[index].body;
            let still = !self.active[rank];
            self.motions.push(Motion {
                linear: if still {
                    Vector::default()
                } else {
                    body.linear
                },
                angular: if still { N::ZERO } else { body.angular },
                moved: Vector::default(),
                turned: Rotation::IDENTITY,
                inverse_mass: body.inverse_mass(),
                inverse_inertia: body.inverse_inertia(),
                floor: Vector::default(),
            });
        }
        self.constraints.clear();
        let mut cursor = 0;
        for &(rank_a, rank_b) in &self.candidates {
            let entry_a = &bodies[self.order[rank_a]];
            let entry_b = &bodies[self.order[rank_b]];
            if entry_a.body.asleep || entry_b.body.asleep {
                continue;
            }
            let margin = SPECULATIVE + self.margins[rank_a] + self.margins[rank_b];
            let manifold: Manifold = collide(&entry_a.body, &entry_b.body, margin);
            if manifold.count == 0 {
                continue;
            }
            let key = (entry_a.id, entry_b.id);
            while cursor < contacts.pairs.len()
                && (contacts.pairs[cursor].a, contacts.pairs[cursor].b) < key
            {
                cursor += 1;
            }
            let kept: &[KeptPoint] = contacts
                .pairs
                .get(cursor)
                .filter(|pair| (pair.a, pair.b) == key)
                .map_or(&[], Pair::kept);
            let (ma, ia) = (
                self.motions[rank_a].inverse_mass,
                self.motions[rank_a].inverse_inertia,
            );
            let (mb, ib) = (
                self.motions[rank_b].inverse_mass,
                self.motions[rank_b].inverse_inertia,
            );
            let normal = manifold.normal;
            let fall = |entry: &BodyEntry| {
                if entry.body.kind() == BodyKind::Dynamic {
                    scale(settings.gravity, entry.body.gravity_scale)
                } else {
                    Vector::default()
                }
            };
            let (fall_a, fall_b) = (fall(entry_a), fall(entry_b));
            let mut constraint = Constraint {
                a: rank_a,
                b: rank_b,
                normal,
                centre: Vector::default(),
                friction: (entry_a.body.friction * entry_b.body.friction).sqrt(),
                restitution: entry_a.body.restitution.max(entry_b.body.restitution),
                held_back: N::ZERO,
                soft: if ma == N::ZERO || mb == N::ZERO {
                    fixed_soft
                } else {
                    moving_soft
                },
                count: manifold.count,
                points: [Point::default(); 2],
            };
            let mut centre = Vector::default();
            for (slot, found) in manifold.points[..manifold.count].iter().enumerate() {
                let anchor_a = sub(found.point, entry_a.body.position);
                let anchor_b = sub(found.point, entry_b.body.position);
                let rna = cross(anchor_a, normal);
                let rnb = cross(anchor_b, normal);
                let along = mb + ma + ia * rna * rna + ib * rnb * rnb;
                let t = tangent(normal);
                let rta = cross(anchor_a, t);
                let rtb = cross(anchor_b, t);
                let across = ma + mb + ia * rta * rta + ib * rtb * rtb;
                let carried = kept.iter().find(|point| point.feature == found.feature);
                let mut point = Point {
                    anchor_a,
                    anchor_b,
                    base_separation: found.separation - dot(sub(anchor_b, anchor_a), normal),
                    separation: found.separation,
                    normal_mass: if along > N::ZERO {
                        N::ONE / along
                    } else {
                        N::ZERO
                    },
                    tangent_mass: if across > N::ZERO {
                        N::ONE / across
                    } else {
                        N::ZERO
                    },
                    normal_impulse: carried.map_or(N::ZERO, |p| p.normal_impulse),
                    tangent_impulse: carried.map_or(N::ZERO, |p| p.tangent_impulse),
                    feature: found.feature,
                    ..Point::default()
                };
                // The speed the pair will meet at: the speed of approach at the start of the
                // tick, quickened by gravity across the gap. Bounce keeps this speed, so a
                // ball that is stopped at the surface mid-tick loses none of its fall.
                let approach = dot(normal, relative(&self.motions, (rank_a, rank_b), &point));
                let pull = dot(sub(fall_a, fall_b), normal);
                point.relative_velocity =
                    if approach < N::ZERO && pull > N::ZERO && found.separation > N::ZERO {
                        -(approach * approach + N::from_i32(2) * pull * found.separation).sqrt()
                    } else {
                        approach
                    };
                // A sub-step advances velocity before position, so a body leaving the
                // surface loses one sub-step of the pull before it moves. A bounce gives
                // it back, so a bounce of 1 keeps its height.
                point.lift = pull.max(N::ZERO) * h;
                constraint.points[slot] = point;
                centre = add(centre, found.point);
            }
            constraint.centre = if manifold.count == 2 {
                scale(centre, half())
            } else {
                centre
            };
            self.constraints.push(constraint);
        }
    }

    fn solve(&mut self, settings: &Settings, bodies: &[BodyEntry]) {
        let substeps = N::from_i32(i32::try_from(settings.substeps).expect("bounded substeps"));
        let h = settings.substep();
        let inverse_h = substeps / settings.tick;
        let gravity = settings.gravity;
        self.stats.solved = self
            .constraints
            .iter()
            .map(|constraint| constraint.count)
            .sum();
        for substep in 0..settings.substeps {
            for (rank, &index) in self.order.iter().enumerate() {
                let body = &bodies[index].body;
                if body.kind != BodyKind::Dynamic || !self.active[rank] {
                    continue;
                }
                let motion = &mut self.motions[rank];
                let linear_damping = N::ONE / (N::ONE + h * body.linear_damping);
                let angular_damping = N::ONE / (N::ONE + h * body.angular_damping);
                let mut push = add(
                    scale(body.force, motion.inverse_mass),
                    scale(gravity, body.gravity_scale),
                );
                let acceleration = bodies[index].acceleration;
                if acceleration != Vector::default() {
                    push = add(push, acceleration);
                }
                let slowed = if motion.floor == Vector::default() {
                    scale(motion.linear, linear_damping)
                } else {
                    let own = sub(motion.linear, motion.floor);
                    add(scale(own, linear_damping), motion.floor)
                };
                motion.linear = add(slowed, scale(push, h));
                motion.angular =
                    motion.angular * angular_damping + h * motion.inverse_inertia * body.torque;
            }
            for c in &self.constraints {
                let t = tangent(c.normal);
                for point in &c.points[..c.count] {
                    let impulse = add(
                        scale(c.normal, point.normal_impulse),
                        scale(t, point.tangent_impulse),
                    );
                    apply(&mut self.motions, (c.a, c.b), point, impulse);
                }
            }
            self.solve_contacts(inverse_h, true, substep % 2 == 1);
            for rank in 0..self.order.len() {
                if !self.active[rank] {
                    continue;
                }
                self.motions[rank].advance(h);
            }
            self.solve_contacts(inverse_h, false, substep % 2 == 1);
            for c in &mut self.constraints {
                for point in &mut c.points[..c.count] {
                    point.total_impulse = point.total_impulse + point.normal_impulse;
                }
            }
        }
        self.restitution();
    }

    /// Solve each contact once. `turn` alternates the order of a pair's two points from
    /// one sub-step to the next, so a box on two points does not lean toward the first.
    fn solve_contacts(&mut self, inverse_h: N, bias: bool, turn: bool) {
        let motions = &mut self.motions;
        for c in &mut self.constraints {
            let (a, b) = (motions[c.a], motions[c.b]);
            let order: [usize; 2] = if turn && c.count == 2 { [1, 0] } else { [0, 1] };
            for &slot in &order[..c.count] {
                let point = &mut c.points[slot];
                let separation = separation(&a, &b, c.normal, point);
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
                let speed = dot(relative(motions, (c.a, c.b), point), c.normal);
                let change = -(point.normal_mass * mass_scale * (speed + velocity_bias))
                    - impulse_scale * point.normal_impulse;
                let total = (point.normal_impulse + change).max(N::ZERO);
                let applied = total - point.normal_impulse;
                point.normal_impulse = total;
                point.max_normal_impulse = point.max_normal_impulse.max(applied);
                apply(motions, (c.a, c.b), point, scale(c.normal, applied));
            }
            let t = tangent(c.normal);
            for &slot in &order[..c.count] {
                let point = &mut c.points[slot];
                let mut speed = dot(relative(motions, (c.a, c.b), point), t);
                if c.held_back != N::ZERO {
                    speed = speed + c.held_back;
                }
                let limit = c.friction * point.normal_impulse;
                let total =
                    (point.tangent_impulse - point.tangent_mass * speed).clamp(-limit, limit);
                let applied = total - point.tangent_impulse;
                point.tangent_impulse = total;
                apply(motions, (c.a, c.b), point, scale(t, applied));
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
                let speed = dot(relative(motions, (c.a, c.b), point), c.normal);
                let change = -(point.normal_mass
                    * (speed + c.restitution * point.relative_velocity - point.lift));
                let total = (point.normal_impulse + change).max(N::ZERO);
                let applied = total - point.normal_impulse;
                point.normal_impulse = total;
                point.max_normal_impulse = point.max_normal_impulse.max(applied);
                point.total_impulse = point.total_impulse + applied;
                apply(motions, (c.a, c.b), point, scale(c.normal, applied));
            }
        }
    }

    fn report(
        &mut self,
        settings: &Settings,
        bodies: &[BodyEntry],
        contacts: &Contacts,
        events: &mut Vec<ContactEvent>,
    ) {
        self.pairs.clear();
        let mut old = contacts.pairs.iter().peekable();
        // A pair neither of whose bodies moves this tick is kept as it was.
        let mut kept_pairs = std::mem::take(&mut self.pairs);
        let (ids, active) = (&self.ids, &self.active);
        let dormant = |pair: &Pair| {
            let rank = |id| ids.binary_search(&id).ok();
            match (rank(pair.a), rank(pair.b)) {
                (Some(a), Some(b)) => !active[a] && !active[b],
                _ => false,
            }
        };
        let end = |pair: &Pair, events: &mut Vec<ContactEvent>, kept: &mut Vec<Pair>| {
            if dormant(pair) {
                kept.push(*pair);
                return;
            }
            if pair.touching {
                events.push(ContactEvent {
                    kind: ContactEventKind::End,
                    a: pair.a,
                    b: pair.b,
                    point: pair.centre,
                    normal: pair.normal,
                    speed: N::ZERO,
                    impulse: N::ZERO,
                });
            }
        };
        for c in &self.constraints {
            let a = bodies[self.order[c.a]].id;
            let b = bodies[self.order[c.b]].id;
            let mut was = false;
            while let Some(pair) = old.next_if(|pair| (pair.a, pair.b) <= (a, b)) {
                if (pair.a, pair.b) == (a, b) {
                    was = pair.touching;
                } else {
                    end(pair, events, &mut kept_pairs);
                }
            }
            let points = &c.points[..c.count];
            for point in points {
                let overlap = -separation(&self.motions[c.a], &self.motions[c.b], c.normal, point);
                self.stats.deepest = self.stats.deepest.max(overlap);
            }
            let impulse = points
                .iter()
                .fold(N::ZERO, |sum, point| sum + point.total_impulse);
            let closest = points
                .iter()
                .fold(points[0].separation, |low, point| low.min(point.separation));
            let touching = impulse > N::ZERO || closest <= SLOP;
            let event = |kind| ContactEvent {
                kind,
                a,
                b,
                point: c.centre,
                normal: c.normal,
                speed: points
                    .iter()
                    .fold(N::ZERO, |fast, point| fast.max(-point.relative_velocity)),
                impulse,
            };
            if touching && !was {
                events.push(event(ContactEventKind::Begin));
            }
            if touching && impulse > settings.report_threshold {
                events.push(event(ContactEventKind::Pressed));
            }
            if was && !touching {
                events.push(event(ContactEventKind::End));
            }
            let mut kept = [KeptPoint::default(); 2];
            for (slot, point) in points.iter().enumerate() {
                kept[slot] = KeptPoint {
                    feature: point.feature,
                    normal_impulse: point.normal_impulse,
                    tangent_impulse: point.tangent_impulse,
                };
            }
            kept_pairs.push(Pair {
                a,
                b,
                touching,
                centre: if contacts.supports.is_some() {
                    c.centre
                } else {
                    Vector::default()
                },
                normal: if contacts.supports.is_some() {
                    c.normal
                } else {
                    Vector::default()
                },
                count: u8::try_from(c.count).expect("two points"),
                points: kept,
            });
        }
        for pair in old {
            end(pair, events, &mut kept_pairs);
        }
        self.pairs = kept_pairs;
    }
}
