//! Optimal reciprocal collision avoidance for ground characters, solved in a plane.
//!
//! Each body takes its share of the responsibility for each neighbour, which gives one half-plane
//! of allowed velocities per neighbour, and fixed edges give half-planes that take no share. The
//! allowed velocity nearest the one steering wanted is found by a small linear program. This is
//! the algorithm of van den Berg, Guy, Lin and Manocha's "Reciprocal n-body collision
//! avoidance" (2011), as RVO2 builds it, with segments in place of polygons.

use thrum_core::{
    profile::{Number, StateEncode, Vector},
    sim::Executor,
};
use thrum_sim3d::Vector3;

use crate::{
    BodyMover, Neighbour, NeighbourPass, NpcError, SteeringOutput,
    edges::{Edge, EdgeKind, EdgeSource},
    n,
    plane::P,
};

/// What avoidance reads of a body: its committed place and velocity in the plane, its radius,
/// whether it runs avoidance of its own, and its avoidance priority.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Avoider {
    /// Centre in the plane: the level's plane in 2D, the horizontal plane for a ground body in 3D.
    pub position: Vector,
    /// Committed velocity in the plane.
    pub velocity: Vector,
    /// Radius of the body's disc.
    pub radius: Number,
    /// Whether the body runs avoidance. One that does not, such as a player's walker, a body that
    /// stands still or one moved by the game, takes no share: its neighbours take it all.
    pub avoids: bool,
    /// Avoidance priority from the body's limits. Of two that both avoid, the lower takes the
    /// whole responsibility and the higher none; equal priorities share it by halves.
    pub priority: u8,
    /// The body's place in entity order, which breaks ties: of two held up against each other
    /// with equal priorities and equal distances left, the later yields.
    pub order: u32,
    /// Distance left to the place the body heads for now, such as its next corner or its goal,
    /// from committed state. Of two held up against each other with equal priorities, the one
    /// nearer its place goes first. Bodies heading for one opening are then ordered by how near
    /// they are to it, so none is pressed between two that go before it, which entity order
    /// alone allows and which holds a jam at the opening for good. Zero for all, as the
    /// default, leaves entity order to decide.
    pub remaining: Number,
}

/// How far ahead avoidance looks, and the tick it moves bodies over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AvoidSettings {
    horizon: Number,
    edge_horizon: Number,
    dt: Number,
    held_up: Number,
    room: Number,
}

impl AvoidSettings {
    /// Look `horizon` seconds ahead for other bodies and `edge_horizon` seconds ahead for fixed
    /// edges, for a tick of `dt` seconds. Each horizon must be at least one tick, so a body that
    /// moves by the answer for one tick never reaches what the answer kept it from.
    ///
    /// A body counts as held up below a committed speed of one twentieth of a unit a second, and
    /// one that yields leaves a quarter of a unit of room.
    ///
    /// # Errors
    /// Refuses a horizon or tick that is not finite, or a horizon shorter than the tick.
    pub fn new(horizon: Number, edge_horizon: Number, dt: Number) -> Result<Self, NpcError> {
        let valid = |value: Number| value.is_finite() && value > Number::ZERO;
        if !(valid(horizon) && valid(edge_horizon) && valid(dt))
            || horizon < dt
            || edge_horizon < dt
        {
            return Err(NpcError::Avoidance);
        }
        Ok(Self {
            horizon,
            edge_horizon,
            dt,
            held_up: Number::ONE / n(20),
            room: Number::ONE / n(4),
        })
    }

    /// These settings with another speed below which a body counts as held up.
    ///
    /// # Errors
    /// Refuses a speed that is negative or not finite.
    pub fn with_held_up(mut self, speed: Number) -> Result<Self, NpcError> {
        if !speed.is_finite() || speed < Number::ZERO {
            return Err(NpcError::Avoidance);
        }
        self.held_up = speed;
        Ok(self)
    }

    /// How far from a body's centre an edge can matter to a body of this speed and radius.
    pub fn edge_reach(self, speed: Number, radius: Number) -> Number {
        self.edge_horizon * speed + radius
    }
}

/// The answer for one body and what it read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Avoided {
    /// The allowed velocity nearest the wanted one, no faster than the speed given.
    pub velocity: Vector,
    /// Neighbours read.
    pub neighbours: u32,
    /// Edges read.
    pub edges: u32,
    /// Half-planes the solver had to move its answer onto: the steps it took.
    pub steps: u32,
}

#[derive(Clone, Copy, Debug)]
struct Line {
    point: P,
    direction: P,
}

/// Reusable half-planes for one body's solve.
#[derive(Default)]
pub struct AvoidScratch {
    lines: Vec<Line>,
    projected: Vec<Line>,
}

/// How near contact the hard half-planes let a body close: on a neighbour, or on a wall edge.
///
/// A tick-by-tick guarantee that closes only a share of the room left approaches a fit with no
/// room to spare, such as two bodies side by side in a corridor exactly two bodies wide, and never
/// reaches it. Letting the hard half-planes close to within this of contact lets such a fit be
/// reached, and is the most two discs, or a disc and a wall edge, ever overlap through avoidance.
fn contact() -> Number {
    Number::ONE / n(1 << 11)
}

/// How near an edge a centre counts as touching it, beyond its radius.
fn touch_band() -> Number {
    Number::ONE / n(64)
}

fn epsilon() -> Number {
    Number::ONE / n(100_000)
}

/// Solve one body.
///
/// The answer depends only on the arguments: the request (the body's committed state, the
/// velocity steering wanted and its speed limit), its neighbours in the order given and the
/// edges of this kind in the order given. A body with no neighbour and no edge gets exactly the
/// wanted velocity, scaled down to the speed when it is faster.
pub fn avoid(
    request: AvoidRequest,
    neighbours: &[Avoider],
    (edges, kind): (&[Edge], EdgeKind),
    settings: AvoidSettings,
    scratch: &mut AvoidScratch,
) -> Avoided {
    let AvoidRequest { me, wanted, speed } = request;
    let wanted = P::from(wanted);
    let mut steps = 0;
    let lines = &mut scratch.lines;
    lines.clear();
    let edge_radius = match kind {
        EdgeKind::Wall => me.radius - contact(),
        // No radius is added, but a centre is kept a rounding margin off a boundary edge, so a
        // move that grazes an edge's end at no distance cannot round onto its far side.
        EdgeKind::Boundary => Number::ONE / n(1 << 10),
    };
    for &edge in edges {
        edge_line(me, edge, edge_radius, settings, lines);
    }
    let edge_lines = lines.len();
    let held_up = |body: &Avoider| P::from(body.velocity).length() < settings.held_up;
    // How a body shares the responsibility for one neighbour: its share of the hard gap
    // half-plane, and its share of the soft half-plane with the room it leaves the neighbour.
    let share = |other: &Avoider| -> Option<(Number, Option<(Number, Number)>)> {
        if !other.avoids || other.priority > me.priority {
            Some((Number::ONE, Some((Number::ONE, Number::ZERO))))
        } else if other.priority < me.priority {
            None
        } else if held_up(&me) && held_up(other) {
            // Two held up against each other would hold each other forever. Both still keep
            // their halves of the gap, so neither can overlap the other, but the one nearer its
            // place, else the earlier in entity order, goes on as if the other did not look
            // ahead, and the other yields: it takes the whole soft responsibility and leaves the
            // first room.
            let half = Number::ONE / n(2);
            let first = me.remaining < other.remaining
                || (me.remaining == other.remaining && me.order < other.order);
            if first {
                Some((half, None))
            } else {
                Some((half, Some((Number::ONE, settings.room))))
            }
        } else {
            let half = Number::ONE / n(2);
            Some((half, Some((half, Number::ZERO))))
        }
    };
    for other in neighbours {
        if let Some((gap, _)) = share(other) {
            lines.push(gap_line(me, *other, gap, settings.dt));
        }
    }
    let fixed = lines.len();
    for other in neighbours {
        if let Some((_, Some((part, room)))) = share(other) {
            let mut wider = *other;
            wider.radius = wider.radius + room;
            lines.push(neighbour_line(me, wider, part, settings));
        }
    }
    let velocity = if lines
        .iter()
        .all(|line| line.direction.det(line.point - wanted) <= Number::ZERO)
    {
        // Steering's velocity breaks no half-plane, so it is the answer: exactly, within the speed.
        wanted.clamp_length(speed)
    } else {
        // Every body leans to its own right when it must give way to another body, so two
        // bodies in a mirror image of each other, which reciprocity alone leaves sliding
        // together, part. The lean has no part along an edge the wanted velocity presses into:
        // against an edge met nearly square it would outweigh the slide and hold the body off to
        // one side of an opening.
        let breaks_a_body = lines[edge_lines..]
            .iter()
            .any(|line| line.direction.det(line.point - wanted) > Number::ZERO);
        let optimum = if breaks_a_body {
            keep_right(wanted, &lines[..edge_lines])
        } else {
            wanted
        };
        let (failed, mut result) = program2(lines, speed, optimum, false, &mut steps);
        if failed < lines.len() {
            // Keep as many of the hard half-planes as can be met together: the edges' and the
            // gaps', breaking the bodies' look-ahead by the least amount. When the hard ones
            // cannot all be met, as a body pressed out of an edge against a neighbour, the
            // look-ahead is set aside and the gaps' are broken by the least amount, keeping the
            // edges' if they can be met.
            let (hard, considered) = if failed >= fixed {
                (fixed, lines.len())
            } else if failed >= edge_lines {
                (edge_lines, fixed)
            } else {
                (0, fixed)
            };
            program3(
                &lines[..considered],
                hard,
                failed,
                speed,
                &mut result,
                &mut scratch.projected,
                &mut steps,
            );
        }
        result.clamp_length(speed)
    };
    Avoided {
        velocity: velocity.into(),
        neighbours: u32::try_from(neighbours.len()).unwrap_or(u32::MAX),
        edges: u32::try_from(edges.len()).unwrap_or(u32::MAX),
        steps,
    }
}

/// The hard half-plane that keeps two discs apart over the coming tick: the body closes along
/// the line of centres by no more than its share of the gap between them, counting what a
/// neighbour that takes no share does at its committed velocity. Two bodies that each keep it
/// cannot overlap after the tick, because the distance between centres is never less than its
/// part along the old line of centres. It is kept, with the edges, when the bodies' half-planes
/// cannot all be met. A gap rounding has taken below zero counts as none, so standing still
/// always meets every gap's half-plane and a body wedged among others is not forced to break
/// them; the bodies' own half-planes part an overlap.
fn gap_line(me: Avoider, other: Avoider, share: Number, dt: Number) -> Line {
    let offset = P::from(other.position) - P::from(me.position);
    let gap = (offset.length() - me.radius - other.radius + contact()).max(Number::ZERO);
    let normal = offset.unit().unwrap_or(P::new(Number::ONE, Number::ZERO));
    let mut limit = gap * share / dt;
    if share == Number::ONE {
        limit = limit + normal.dot(P::from(other.velocity));
    }
    // Allowed: normal . v <= limit, the left side of a line along the normal turned left.
    Line {
        point: normal * limit,
        direction: normal.left(),
    }
}

/// The wanted velocity turned a little to its right, keeping its length, with no part of the turn
/// along an edge's line that the wanted velocity breaks.
fn keep_right(wanted: P, edges: &[Line]) -> P {
    let mut lean = -wanted.left() * (Number::ONE / n(8));
    for line in edges {
        if line.direction.det(line.point - wanted) > Number::ZERO {
            lean = lean - line.direction * line.direction.dot(lean);
        }
    }
    match (wanted + lean).unit() {
        Some(direction) => direction * wanted.length(),
        None => wanted,
    }
}

fn neighbour_line(me: Avoider, other: Avoider, share: Number, settings: AvoidSettings) -> Line {
    let velocity = P::from(me.velocity);
    let relative_position = P::from(other.position) - P::from(me.position);
    let relative_velocity = velocity - P::from(other.velocity);
    let distance_sq = relative_position.abs_sq();
    let combined = me.radius + other.radius;
    let combined_sq = combined * combined;
    let (direction, u) = if distance_sq > combined_sq {
        let inverse = Number::ONE / settings.horizon;
        // From the cutoff circle's centre to the relative velocity.
        let w = relative_velocity - relative_position * inverse;
        let w_sq = w.abs_sq();
        let along = w.dot(relative_position);
        if along < Number::ZERO && along * along > combined_sq * w_sq {
            // Project on the cutoff circle.
            let length = w_sq.sqrt();
            let unit_w = w * (Number::ONE / length);
            (
                P::new(unit_w.y, -unit_w.x),
                unit_w * (combined * inverse - length),
            )
        } else {
            // Project on a leg. An exact tie, two bodies meeting exactly head on, takes the
            // right leg in each body's own frame, so both turn to their own right.
            let leg = (distance_sq - combined_sq).sqrt();
            let direction = if relative_position.det(w) > Number::ZERO {
                P::new(
                    relative_position.x * leg - relative_position.y * combined,
                    relative_position.x * combined + relative_position.y * leg,
                ) * (Number::ONE / distance_sq)
            } else {
                -P::new(
                    relative_position.x * leg + relative_position.y * combined,
                    -relative_position.x * combined + relative_position.y * leg,
                ) * (Number::ONE / distance_sq)
            };
            let along = relative_velocity.dot(direction);
            (direction, direction * along - relative_velocity)
        }
    } else {
        // Already overlapping: separate within the tick.
        let inverse = Number::ONE / settings.dt;
        let w = relative_velocity - relative_position * inverse;
        let length = w.length();
        let unit_w = w.unit().unwrap_or_else(|| {
            // Same centre and velocity: part along a fixed axis, by which body is which.
            relative_position
                .unit()
                .unwrap_or(P::new(Number::ONE, Number::ZERO))
        });
        (
            P::new(unit_w.y, -unit_w.x),
            unit_w * (combined * inverse - length),
        )
    };
    Line {
        point: velocity + u * share,
        direction,
    }
}

/// The half-plane a fixed edge gives, which takes no share, as RVO2 builds it for an isolated
/// segment: both ends convex, each the other's neighbour.
fn edge_line(
    me: Avoider,
    edge: Edge,
    radius: Number,
    settings: AvoidSettings,
    lines: &mut Vec<Line>,
) {
    let position = P::from(me.position);
    let velocity = P::from(me.velocity);
    let (a, b) = (P::from(edge.a), P::from(edge.b));
    let Some(along) = (b - a).unit() else {
        return;
    };
    // Face the edge from the body's side: the body stands to the right of first -> second.
    let (first, second, unit) = if (a - position).det(b - a) > Number::ZERO {
        (b, a, -along)
    } else {
        (a, b, along)
    };
    let inverse = Number::ONE / settings.edge_horizon;
    let relative1 = first - position;
    let relative2 = second - position;
    // Already covered by an earlier edge's half-plane.
    let covered = lines.iter().any(|line| {
        (relative1 * inverse - line.point).det(line.direction) - inverse * radius >= -epsilon()
            && (relative2 * inverse - line.point).det(line.direction) - inverse * radius
                >= -epsilon()
    });
    if covered {
        return;
    }
    let distance1 = relative1.abs_sq();
    let distance2 = relative2.abs_sq();
    let radius_sq = radius * radius;
    let edge_vector = second - first;
    let s = (-relative1).dot(edge_vector) / edge_vector.abs_sq();
    let distance_line = (-relative1 - edge_vector * s).abs_sq();
    // Touching, or within a band of it: the centre closes on the edge by no more than the room
    // left this tick, and a centre already nearer than its radius, as a kinematic move's slide on
    // a slope can leave it, goes back out within a tick. Near contact the look-ahead line below
    // is ill-conditioned, so this one governs there.
    let touching_sq = (radius + touch_band()) * (radius + touch_band());
    let touching = |direction: P, distance_sq: Number| {
        let inside = radius - distance_sq.sqrt();
        Line {
            point: direction.left() * (inside / settings.dt),
            direction,
        }
    };
    if s < Number::ZERO && distance1 <= touching_sq {
        // Touching the first end.
        lines.push(touching(
            relative1.left().unit().unwrap_or(-unit),
            distance1,
        ));
        return;
    }
    if s > Number::ONE && distance2 <= touching_sq {
        // Touching the second end.
        if relative2.det(-unit) >= Number::ZERO {
            lines.push(touching(
                relative2.left().unit().unwrap_or(-unit),
                distance2,
            ));
        }
        return;
    }
    if s >= Number::ZERO && s <= Number::ONE && distance_line <= touching_sq {
        // Touching the edge between its ends.
        lines.push(touching(-unit, distance_line));
        return;
    }
    let tangent_left = |relative: P, distance: Number| {
        let leg = (distance - radius_sq).sqrt();
        P::new(
            relative.x * leg - relative.y * radius,
            relative.x * radius + relative.y * leg,
        ) * (Number::ONE / distance)
    };
    let tangent_right = |relative: P, distance: Number| {
        let leg = (distance - radius_sq).sqrt();
        P::new(
            relative.x * leg + relative.y * radius,
            -relative.x * radius + relative.y * leg,
        ) * (Number::ONE / distance)
    };
    // Seen end on, both legs come from one end. RVO2's isolated segment has two convex ends,
    // each the other's neighbour; `previous` is the direction its first end's neighbour leaves
    // along, reversed, and `onward` the direction its second end leaves along.
    let (one_end, cut1, cut2, mut left_leg, mut right_leg, previous, onward) =
        if s < Number::ZERO && distance_line <= radius_sq {
            let (left, right) = (
                tangent_left(relative1, distance1),
                tangent_right(relative1, distance1),
            );
            (true, first, first, left, right, unit, unit)
        } else if s > Number::ONE && distance_line <= radius_sq {
            let (left, right) = (
                tangent_left(relative2, distance2),
                tangent_right(relative2, distance2),
            );
            (true, second, second, left, right, -unit, -unit)
        } else {
            (
                false,
                first,
                second,
                tangent_left(relative1, distance1),
                tangent_right(relative2, distance2),
                unit,
                -unit,
            )
        };
    // A leg that points into the segment is foreign: the segment itself bounds there.
    let mut left_foreign = false;
    let mut right_foreign = false;
    if left_leg.det(previous) >= Number::ZERO {
        left_leg = previous;
        left_foreign = true;
    }
    if right_leg.det(onward) <= Number::ZERO {
        right_leg = onward;
        right_foreign = true;
    }
    let left_cutoff = (cut1 - position) * inverse;
    let right_cutoff = (cut2 - position) * inverse;
    let cutoff = right_cutoff - left_cutoff;
    let t = if one_end {
        Number::ONE / n(2)
    } else {
        (velocity - left_cutoff).dot(cutoff) / cutoff.abs_sq()
    };
    let t_left = (velocity - left_cutoff).dot(left_leg);
    let t_right = (velocity - right_cutoff).dot(right_leg);
    let on_circle = |centre: P| {
        let unit_w = (velocity - centre).unit().unwrap_or(-unit.left());
        Line {
            point: centre + unit_w * (radius * inverse),
            direction: P::new(unit_w.y, -unit_w.x),
        }
    };
    if (t < Number::ZERO && t_left < Number::ZERO)
        || (one_end && t_left < Number::ZERO && t_right < Number::ZERO)
    {
        lines.push(on_circle(left_cutoff));
        return;
    }
    if t > Number::ONE && t_right < Number::ZERO {
        lines.push(on_circle(right_cutoff));
        return;
    }
    let far = Number::literal(f32::MAX);
    let distance_cutoff = if t < Number::ZERO || t > Number::ONE || one_end {
        far
    } else {
        (velocity - (left_cutoff + cutoff * t)).abs_sq()
    };
    let distance_left = if t_left < Number::ZERO {
        far
    } else {
        (velocity - (left_cutoff + left_leg * t_left)).abs_sq()
    };
    let distance_right = if t_right < Number::ZERO {
        far
    } else {
        (velocity - (right_cutoff + right_leg * t_right)).abs_sq()
    };
    let offset = |direction: P| direction.left() * (radius * inverse);
    if distance_cutoff <= distance_left && distance_cutoff <= distance_right {
        let direction = -unit;
        lines.push(Line {
            point: left_cutoff + offset(direction),
            direction,
        });
    } else if distance_left <= distance_right {
        if !left_foreign {
            lines.push(Line {
                point: left_cutoff + offset(left_leg),
                direction: left_leg,
            });
        }
    } else if !right_foreign {
        let direction = -right_leg;
        lines.push(Line {
            point: right_cutoff + offset(direction),
            direction,
        });
    }
}

/// The point on line `index` nearest the optimum, within the speed and every earlier line.
fn program1(
    lines: &[Line],
    index: usize,
    radius: Number,
    optimum: P,
    direction_only: bool,
    steps: &mut u32,
) -> Option<P> {
    *steps += 1;
    let line = lines[index];
    let dot = line.point.dot(line.direction);
    let discriminant = dot * dot + radius * radius - line.point.abs_sq();
    if discriminant < Number::ZERO {
        // The speed's disc misses the line.
        return None;
    }
    let root = discriminant.sqrt();
    let mut t_left = -dot - root;
    let mut t_right = -dot + root;
    for other in &lines[..index] {
        let denominator = line.direction.det(other.direction);
        let numerator = other.direction.det(line.point - other.point);
        if denominator.abs() <= epsilon() {
            // Parallel lines.
            if numerator < Number::ZERO {
                return None;
            }
            continue;
        }
        let t = numerator / denominator;
        if denominator >= Number::ZERO {
            t_right = t_right.min(t);
        } else {
            t_left = t_left.max(t);
        }
        if t_left > t_right {
            return None;
        }
    }
    let at = |t: Number| line.point + line.direction * t;
    Some(if direction_only {
        if optimum.dot(line.direction) > Number::ZERO {
            at(t_right)
        } else {
            at(t_left)
        }
    } else {
        let t = line.direction.dot(optimum - line.point);
        at(t.clamp(t_left, t_right))
    })
}

/// The velocity nearest the optimum within the speed and every line, or the first line that
/// cannot be met with the answer so far.
fn program2(
    lines: &[Line],
    radius: Number,
    optimum: P,
    direction_only: bool,
    steps: &mut u32,
) -> (usize, P) {
    let mut result = if direction_only {
        optimum * radius
    } else {
        optimum.clamp_length(radius)
    };
    for (index, line) in lines.iter().enumerate() {
        if line.direction.det(line.point - result) > Number::ZERO {
            match program1(lines, index, radius, optimum, direction_only, steps) {
                Some(found) => result = found,
                None => return (index, result),
            }
        }
    }
    (lines.len(), result)
}

/// With no velocity meeting every line, keep the fixed edges' lines and break the bodies' lines
/// by the least amount.
fn program3(
    lines: &[Line],
    fixed: usize,
    begin: usize,
    radius: Number,
    result: &mut P,
    projected: &mut Vec<Line>,
    steps: &mut u32,
) {
    let mut distance = Number::ZERO;
    for index in begin..lines.len() {
        let line = lines[index];
        if line.direction.det(line.point - *result) <= distance {
            continue;
        }
        projected.clear();
        projected.extend_from_slice(&lines[..fixed]);
        for other in &lines[fixed..index] {
            let determinant = line.direction.det(other.direction);
            let point = if determinant.abs() <= epsilon() {
                if line.direction.dot(other.direction) > Number::ZERO {
                    // Same direction.
                    continue;
                }
                (line.point + other.point) * (Number::ONE / n(2))
            } else {
                line.point
                    + line.direction * (other.direction.det(line.point - other.point) / determinant)
            };
            let Some(direction) = (other.direction - line.direction).unit() else {
                continue;
            };
            projected.push(Line { point, direction });
        }
        let kept = *result;
        let (failed, found) = program2(
            projected,
            radius,
            P::new(-line.direction.y, line.direction.x),
            true,
            steps,
        );
        *result = if failed < projected.len() {
            kept
        } else {
            found
        };
        distance = line.direction.det(line.point - *result);
    }
}

/// One body's request to the pass.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AvoidRequest {
    /// The body itself.
    pub me: Avoider,
    /// The velocity steering wanted, in the plane.
    pub wanted: Vector,
    /// The speed limit of the want's pace.
    pub speed: Number,
}

/// The work one pass did, summed over its bodies.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AvoidCounts {
    /// Bodies solved: those that run avoidance.
    pub solved: u64,
    /// Times the edge source was asked, once for each body solved.
    pub sources_asked: u64,
    /// Neighbours read.
    pub neighbours: u64,
    /// Edges read.
    pub edges: u64,
    /// Steps the solver took.
    pub steps: u64,
}

#[derive(Default)]
struct Row {
    member: usize,
    request: AvoidRequest,
    mover: BodyMover,
    has_want: bool,
    neighbours: Vec<Avoider>,
    edges: Vec<Edge>,
    scratch: AvoidScratch,
    answer: Avoided,
    asked: bool,
    intent_written: bool,
}

/// Reusable rows for one group's avoidance pass.
///
/// Each body that runs avoidance reads its neighbours in its list's order, asks the edge source
/// once, and writes only its own answer, so the order bodies are processed in cannot change it.
/// A body that runs none is given exactly what steering wanted, and is not moved by its
/// neighbours.
#[derive(Default)]
pub struct AvoidancePass {
    rows: Vec<Row>,
}

impl AvoidancePass {
    /// Solve every request, one row per member of `lists`' last gather.
    ///
    /// `neighbour` gives the body a list entry names, from committed state.
    ///
    /// # Errors
    /// Refuses requests that do not match the gather's members, or a speed or radius that is
    /// negative or not finite.
    pub fn solve(
        &mut self,
        requests: &[AvoidRequest],
        lists: &NeighbourPass,
        neighbour: impl Fn(Neighbour) -> Avoider + Sync,
        source: &dyn EdgeSource,
        settings: AvoidSettings,
        executor: Executor,
    ) -> Result<AvoidCounts, NpcError> {
        if requests.len() != lists.len() {
            return Err(NpcError::Avoidance);
        }
        let valid = |value: Number| value.is_finite() && value >= Number::ZERO;
        if requests
            .iter()
            .any(|request| !valid(request.speed) || !valid(request.me.radius))
        {
            return Err(NpcError::Avoidance);
        }
        self.rows.truncate(requests.len());
        self.rows.resize_with(requests.len(), Row::default);
        for (member, (row, request)) in self.rows.iter_mut().zip(requests).enumerate() {
            row.member = member;
            row.request = *request;
        }
        let kind = source.kind();
        executor.for_each_query_row(&mut self.rows, |row| {
            let request = row.request;
            row.asked = false;
            row.neighbours.clear();
            row.edges.clear();
            if !request.me.avoids {
                row.answer = Avoided {
                    velocity: request.wanted,
                    ..Avoided::default()
                };
                return;
            }
            row.neighbours
                .extend(lists.list(row.member).iter().map(|&entry| neighbour(entry)));
            source.edges_near(
                request.me.position,
                settings.edge_reach(request.speed, request.me.radius),
                &mut row.edges,
            );
            row.asked = true;
            row.answer = avoid(
                request,
                &row.neighbours,
                (&row.edges, kind),
                settings,
                &mut row.scratch,
            );
        });
        let mut counts = AvoidCounts::default();
        for row in &self.rows {
            counts.solved += u64::from(row.request.me.avoids);
            counts.sources_asked += u64::from(row.asked);
            counts.neighbours += u64::from(row.answer.neighbours);
            counts.edges += u64::from(row.answer.edges);
            counts.steps += u64::from(row.answer.steps);
        }
        Ok(counts)
    }

    /// Solve every request under simulation level of detail.
    ///
    /// Local avoidance runs only for [`crate::Tier::Full`] and [`crate::Tier::Reduced`].
    /// [`crate::Tier::Far`] bodies skip avoidance and keep their steered `wanted` velocity
    /// unchanged. [`crate::Tier::Dormant`] bodies skip avoidance and receive zero velocity.
    /// Records per-tier solve counts in `tier_counts.avoidance`.
    ///
    /// # Errors
    /// Refuses mismatched lengths, or a speed or radius that is negative or not finite.
    pub fn solve_tiered(
        &mut self,
        requests: &[AvoidRequest],
        tiered: (&[crate::Tier], &crate::TierConfig, &mut crate::TierCounts),
        lists: &NeighbourPass,
        neighbour: impl Fn(Neighbour) -> Avoider + Sync,
        source: &dyn EdgeSource,
        settings: AvoidSettings,
        executor: Executor,
    ) -> Result<AvoidCounts, NpcError> {
        let (tiers, _config, tier_counts) = tiered;
        if requests.len() != lists.len() || tiers.len() != lists.len() {
            return Err(NpcError::Avoidance);
        }
        let valid = |value: Number| value.is_finite() && value >= Number::ZERO;
        if requests
            .iter()
            .any(|request| !valid(request.speed) || !valid(request.me.radius))
        {
            return Err(NpcError::Avoidance);
        }
        self.rows.truncate(requests.len());
        self.rows.resize_with(requests.len(), Row::default);
        for (member, ((row, request), &tier)) in
            self.rows.iter_mut().zip(requests).zip(tiers).enumerate()
        {
            row.member = member;
            row.request = *request;
            if !crate::TierConfig::runs_avoidance(tier) {
                row.request.me.avoids = false;
                if tier == crate::Tier::Dormant {
                    row.request.wanted = Vector {
                        x: Number::ZERO,
                        y: Number::ZERO,
                    };
                }
            }
        }
        let kind = source.kind();
        executor.for_each_query_row(&mut self.rows, |row| {
            let request = row.request;
            row.asked = false;
            row.neighbours.clear();
            row.edges.clear();
            if !request.me.avoids {
                row.answer = Avoided {
                    velocity: request.wanted,
                    ..Avoided::default()
                };
                return;
            }
            row.neighbours
                .extend(lists.list(row.member).iter().map(|&entry| neighbour(entry)));
            source.edges_near(
                request.me.position,
                settings.edge_reach(request.speed, request.me.radius),
                &mut row.edges,
            );
            row.asked = true;
            row.answer = avoid(
                request,
                &row.neighbours,
                (&row.edges, kind),
                settings,
                &mut row.scratch,
            );
        });
        let mut counts = AvoidCounts::default();
        for (row, &tier) in self.rows.iter().zip(tiers) {
            let solved = row.request.me.avoids;
            if solved {
                tier_counts.avoidance[tier.index()] += 1;
            }
            counts.solved += u64::from(solved);
            counts.sources_asked += u64::from(row.asked);
            counts.neighbours += u64::from(row.answer.neighbours);
            counts.edges += u64::from(row.answer.edges);
            counts.steps += u64::from(row.answer.steps);
        }
        Ok(counts)
    }

    /// Solve every request using the single mover decision ([`BodyMover`]) for each member and
    /// each neighbour.
    ///
    /// A body whose [`BodyMover::runs_steering`] is false (such as [`BodyMover::Game`],
    /// [`crate::HoldMode::Still`], or [`crate::HoldMode::Carried`]) gets no intent written, asks
    /// no edge source, and appears to its neighbours with `avoids = false` so they take the whole
    /// responsibility.
    ///
    /// # Errors
    /// Refuses mismatched lengths, or a speed or radius that is negative or not finite.
    pub fn solve_with_movers(
        &mut self,
        requests: &[Option<AvoidRequest>],
        movers: &[BodyMover],
        lists: &NeighbourPass,
        neighbour: impl Fn(Neighbour) -> (Avoider, BodyMover) + Sync,
        source: &dyn EdgeSource,
        settings: AvoidSettings,
        executor: Executor,
    ) -> Result<AvoidCounts, NpcError> {
        if requests.len() != lists.len() || movers.len() != lists.len() {
            return Err(NpcError::Avoidance);
        }
        let valid = |value: Number| value.is_finite() && value >= Number::ZERO;
        for req in requests.iter().flatten() {
            if !valid(req.speed) || !valid(req.me.radius) {
                return Err(NpcError::Avoidance);
            }
        }
        self.rows.truncate(requests.len());
        self.rows.resize_with(requests.len(), Row::default);
        for (member, ((row, req), &mover)) in
            self.rows.iter_mut().zip(requests).zip(movers).enumerate()
        {
            row.member = member;
            row.mover = mover;
            if let Some(r) = *req {
                row.has_want = true;
                row.request = r;
            } else {
                row.has_want = false;
                row.request = AvoidRequest::default();
            }
        }
        let kind = source.kind();
        executor.for_each_query_row(&mut self.rows, |row| {
            row.asked = false;
            row.intent_written = false;
            row.neighbours.clear();
            row.edges.clear();
            row.answer = Avoided::default();
            if !row.mover.runs_steering() || !row.has_want {
                return;
            }
            let request = row.request;
            row.intent_written = true;
            if !request.me.avoids {
                row.answer = Avoided {
                    velocity: request.wanted,
                    ..Avoided::default()
                };
                return;
            }
            row.neighbours
                .extend(lists.list(row.member).iter().map(|&entry| {
                    let (mut body, body_mover) = neighbour(entry);
                    body.avoids = body.avoids && body_mover.avoids_neighbours();
                    body
                }));
            source.edges_near(
                request.me.position,
                settings.edge_reach(request.speed, request.me.radius),
                &mut row.edges,
            );
            row.asked = true;
            row.answer = avoid(
                request,
                &row.neighbours,
                (&row.edges, kind),
                settings,
                &mut row.scratch,
            );
        });
        let mut counts = AvoidCounts::default();
        for row in &self.rows {
            counts.solved += u64::from(row.asked);
            counts.sources_asked += u64::from(row.asked);
            counts.neighbours += u64::from(row.answer.neighbours);
            counts.edges += u64::from(row.answer.edges);
            counts.steps += u64::from(row.answer.steps);
        }
        Ok(counts)
    }

    /// The [`SteeringOutput`] for `member` from the last [`Self::solve_with_movers`] call, mapping
    /// the solved horizontal plane velocity `(x, z)` back to 3D `(x, 0, z)`.
    ///
    /// Returns [`SteeringOutput::None`] whenever no intent was written (e.g. moved by the game).
    pub fn output_for_3d(&self, member: usize, previous_facing: Vector3) -> SteeringOutput {
        let row = &self.rows[member];
        if !row.intent_written {
            return SteeringOutput::None;
        }
        let vel = Vector3::new(row.answer.velocity.x, Number::ZERO, row.answer.velocity.y);
        SteeringOutput::for_mover(row.mover, vel, previous_facing)
    }

    /// The answer for the member at this position in the last solve.
    ///
    /// # Panics
    /// If the position is not a member of the last solve.
    pub fn answer(&self, member: usize) -> Avoided {
        self.rows[member].answer
    }
}
