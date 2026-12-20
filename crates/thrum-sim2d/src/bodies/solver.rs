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
use super::{BodyEntry, BodyKind, Rotation, Settings};
use crate::{Circle, CircleIndex};
use thrum_core::{
    StableId,
    profile::{Number as N, StateEncode, Vector},
};

/// Overlap a resting contact is allowed.
const SLOP: N = N::literal(0.005);
/// Gap within which a pair keeps contact points before either moves.
const SPECULATIVE: N = N::literal(0.02);
/// Stiffness of a contact between two moving bodies, capped at a quarter of the sub-step rate.
const CONTACT_HERTZ: N = N::literal(30.0);
/// Damping ratio of a contact.
const DAMPING_RATIO: N = N::literal(10.0);
/// Fastest an overlap is pushed apart, in units a second.
const PUSH_OUT: N = N::literal(3.0);
/// Below this speed of approach a pair does not bounce.
const RESTITUTION_THRESHOLD: N = N::ONE;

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
struct Motion {
    linear: Vector,
    angular: N,
    moved: Vector,
    turned: Rotation,
    inverse_mass: N,
    inverse_inertia: N,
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
struct Constraint {
    a: usize,
    b: usize,
    normal: Vector,
    centre: Vector,
    friction: N,
    restitution: N,
    soft: Soft,
    count: usize,
    points: [Point; 2],
}

/// Reusable work for [`BodyStep::step`]. Holds nothing a later tick depends on.
pub struct BodyStep {
    order: Vec<usize>,
    circles: Vec<Circle>,
    margins: Vec<N>,
    index: Option<(N, CircleIndex)>,
    candidates: Vec<(usize, usize)>,
    constraints: Vec<Constraint>,
    motions: Vec<Motion>,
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

fn tangent(normal: Vector) -> Vector {
    vector(normal.y, -normal.x)
}

impl BodyStep {
    /// Empty work buffers; they grow to the largest world stepped.
    pub fn new() -> Self {
        Self {
            order: Vec::new(),
            circles: Vec::new(),
            margins: Vec::new(),
            index: None,
            candidates: Vec::new(),
            constraints: Vec::new(),
            motions: Vec::new(),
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
        let dt = settings.tick;
        self.circles.clear();
        self.margins.clear();
        for (rank, &index) in self.order.iter().enumerate() {
            let body = &bodies[index].body;
            if !body.is_finite() {
                return Err(StepError::Body(bodies[index].id));
            }
            let bound = body.shape.bound();
            let travel = if body.kind == BodyKind::Static {
                N::ZERO
            } else {
                (length(body.linear) + body.angular.abs() * bound) * dt
            };
            self.margins.push(travel);
            self.circles.push(Circle {
                slot: u32::try_from(rank).expect("body count fits u32"),
                centre: body.position,
                radius: bound + travel + SPECULATIVE * half(),
            });
        }
        let (_, index) = self.index.as_mut().expect("index made above");
        index.build(&self.circles).map_err(|error| match error {
            crate::QueryError::Body(slot) => StepError::Body(bodies[self.order[slot as usize]].id),
            _ => StepError::Settings,
        })?;
        self.find_pairs(bodies);
        self.prepare(settings, bodies, contacts);
        self.solve(settings, bodies);
        self.report(settings, bodies, contacts, events);
        std::mem::swap(&mut contacts.pairs, &mut self.pairs);
        for (rank, &index) in self.order.iter().enumerate() {
            let body = &mut bodies[index].body;
            let motion = &self.motions[rank];
            if body.kind != BodyKind::Static {
                body.position = add(body.position, motion.moved);
                body.rotation = body.rotation.then(motion.turned);
                body.linear = motion.linear;
                body.angular = motion.angular;
            }
            body.force = Vector::default();
            body.torque = N::ZERO;
        }
        Ok(())
    }

    fn find_pairs(&mut self, bodies: &[BodyEntry]) {
        let (_, index) = self.index.as_ref().expect("index built");
        self.candidates.clear();
        for (rank, &body_index) in self.order.iter().enumerate() {
            let body = &bodies[body_index].body;
            if body.kind == BodyKind::Static {
                continue;
            }
            let circle = self.circles[rank];
            let order = &self.order;
            let candidates = &mut self.candidates;
            index
                .overlap(circle.centre, circle.radius, |other| {
                    let other_rank = other.slot as usize;
                    if other_rank == rank {
                        return;
                    }
                    let other_kind = bodies[order[other_rank]].body.kind;
                    let dynamic = body.kind == BodyKind::Dynamic || other_kind == BodyKind::Dynamic;
                    let once = other_kind == BodyKind::Static || other_rank > rank;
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
        let h = settings.tick / substeps;
        let hertz = CONTACT_HERTZ.min(substeps / settings.tick / N::from_i32(4));
        let moving_soft = Soft::new(hertz, DAMPING_RATIO, h);
        let fixed_soft = Soft::new(hertz * N::from_i32(2), DAMPING_RATIO, h);
        self.motions.clear();
        for &index in &self.order {
            let body = &bodies[index].body;
            let still = body.kind == BodyKind::Static;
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
            });
        }
        self.constraints.clear();
        let mut cursor = 0;
        for &(rank_a, rank_b) in &self.candidates {
            let entry_a = &bodies[self.order[rank_a]];
            let entry_b = &bodies[self.order[rank_b]];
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
        let h = settings.tick / substeps;
        let inverse_h = substeps / settings.tick;
        let gravity = settings.gravity;
        for _ in 0..settings.substeps {
            for (rank, &index) in self.order.iter().enumerate() {
                let body = &bodies[index].body;
                if body.kind != BodyKind::Dynamic {
                    continue;
                }
                let motion = &mut self.motions[rank];
                let linear_damping = N::ONE / (N::ONE + h * body.linear_damping);
                let angular_damping = N::ONE / (N::ONE + h * body.angular_damping);
                let push = add(
                    scale(body.force, motion.inverse_mass),
                    scale(gravity, body.gravity_scale),
                );
                motion.linear = add(scale(motion.linear, linear_damping), scale(push, h));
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
            self.solve_contacts(inverse_h, true);
            for (rank, &index) in self.order.iter().enumerate() {
                if bodies[index].body.kind == BodyKind::Static {
                    continue;
                }
                let motion = &mut self.motions[rank];
                motion.moved = add(motion.moved, scale(motion.linear, h));
                motion.turned = motion.turned.advance(h * motion.angular);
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
                let d = add(
                    sub(b.moved, a.moved),
                    sub(
                        b.turned.rotate(point.anchor_b),
                        a.turned.rotate(point.anchor_a),
                    ),
                );
                let separation = dot(d, c.normal) + point.base_separation;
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
            for point in &mut c.points[..c.count] {
                let speed = dot(relative(motions, (c.a, c.b), point), t);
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
        let end = |pair: &Pair, events: &mut Vec<ContactEvent>| {
            if pair.touching {
                events.push(ContactEvent {
                    kind: ContactEventKind::End,
                    a: pair.a,
                    b: pair.b,
                    point: Vector::default(),
                    normal: Vector::default(),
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
                    end(pair, events);
                }
            }
            let points = &c.points[..c.count];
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
            self.pairs.push(Pair {
                a,
                b,
                touching,
                count: u8::try_from(c.count).expect("two points"),
                points: kept,
            });
        }
        for pair in old {
            end(pair, events);
        }
    }
}
