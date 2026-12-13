//! A small level of avoiding bodies, in 2D through SIM-2D's index or on flat ground in 3D through
//! SIM-3D's, each moved by exactly the velocity avoidance gave it.

use std::sync::mpsc::{self, Receiver, Sender};

use thrum_core::{
    profile::{Number as N, Vector},
    sim::Executor,
};
use thrum_npc::{
    AvoidRequest, AvoidSettings, AvoidancePass, Avoider, Edge, EdgeKind, EdgeList, EdgeSource,
    Group, Limits, Mover, Neighbour, NeighbourPass, Pace, SteeringWant, Want, edge_distance,
};
use thrum_sim2d::{Circle, CircleIndex};
use thrum_sim3d::{Collider, ColliderIndex, Shape, Vector3 as V};

use crate::support::{dt, executor, n};

/// Distances a check allows beyond the sums of radii: one part in a thousand of a unit.
pub(crate) fn tolerance() -> N {
    N::ONE / n(1_000)
}

pub(crate) fn p(x: N, y: N) -> Vector {
    Vector { x, y }
}

pub(crate) fn pi(x: i32, y: i32) -> Vector {
    p(n(x), n(y))
}

pub(crate) fn length(v: Vector) -> N {
    (v.x * v.x + v.y * v.y).sqrt()
}

pub(crate) fn minus(a: Vector, b: Vector) -> Vector {
    p(a.x - b.x, a.y - b.y)
}

/// How a body is moved.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Drive {
    /// Steering wants this, and avoidance corrects it.
    Want(SteeringWant),
    /// A body that runs no avoidance: it stands, or walks at a fixed velocity.
    Fixed(Vector),
    /// Steering wants each target in turn, at the walk, switching within the reach of one.
    Route([Vector; 3], usize, N),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Walker {
    pub position: Vector,
    pub velocity: Vector,
    pub radius: N,
    pub limits: Limits,
    pub drive: Drive,
    /// Zero for the group, one for the named layer, two for a layer the group does not name.
    pub layer: u16,
}

impl Walker {
    /// A body of radius one half that arrives at a goal at its walk of `speed`.
    pub(crate) fn to(position: Vector, goal: Vector, speed: N) -> Self {
        Self {
            position,
            velocity: p(N::ZERO, N::ZERO),
            radius: N::ONE / n(2),
            limits: Limits::new(speed, n(1000), n(1000), dt()).expect("limits"),
            drive: Drive::Want(SteeringWant::new(arrive(goal))),
            layer: 0,
        }
    }

    pub(crate) fn fixed(position: Vector, velocity: Vector) -> Self {
        Self {
            position,
            velocity,
            radius: N::ONE / n(2),
            limits: Limits::new(length(velocity), n(1000), n(1000), dt()).expect("limits"),
            drive: Drive::Fixed(velocity),
            layer: 0,
        }
    }

    fn avoids(&self) -> bool {
        !matches!(self.drive, Drive::Fixed(_))
    }
}

pub(crate) fn arrive(goal: Vector) -> Want {
    Want::Arrive {
        target: V::new(goal.x, N::ZERO, goal.y),
        deceleration: n(2),
    }
}

/// An edge source that counts how often it is asked.
pub(crate) struct Counted {
    pub list: EdgeList,
    asked: Sender<()>,
}

impl EdgeSource for Counted {
    fn kind(&self) -> EdgeKind {
        self.list.kind()
    }
    fn edges_near(&self, point: Vector, reach: N, out: &mut Vec<Edge>) {
        self.asked.send(()).expect("edge query receiver");
        self.list.edges_near(point, reach, out);
    }
}

pub(crate) fn edge(a: Vector, b: Vector) -> Edge {
    Edge { a, b }
}

pub(crate) struct Level {
    pub walkers: Vec<Walker>,
    pub source: Counted,
    pub edge_queries: Receiver<()>,
    pub three_d: bool,
    pub group: Group,
}

impl Level {
    pub(crate) fn new(walkers: Vec<Walker>, three_d: bool) -> Self {
        Self::with_edges(walkers, three_d, EdgeKind::Wall, vec![])
    }

    pub(crate) fn with_edges(
        walkers: Vec<Walker>,
        three_d: bool,
        kind: EdgeKind,
        edges: Vec<Edge>,
    ) -> Self {
        let (asked, edge_queries) = mpsc::channel();
        Self {
            walkers,
            source: Counted {
                list: EdgeList::new(kind, edges),
                asked,
            },
            edge_queries,
            three_d,
            group: Group {
                radius: n(6),
                count: 10,
            },
        }
    }
}

pub(crate) fn settings() -> AvoidSettings {
    AvoidSettings::new(n(2), N::ONE, dt()).expect("settings")
}

/// What a run showed.
#[derive(Debug)]
pub(crate) struct Run {
    /// Every body's place after each tick.
    pub places: Vec<Vec<Vector>>,
    /// Every answer, as bits, for comparing runs.
    pub bits: Vec<u32>,
    /// Least gap between two bodies' discs over the run, and the tick and pair.
    pub closest: (N, usize, usize, usize),
    /// Least distance from a body's centre to an edge, less its radius for wall edges.
    pub edge_closest: N,
    /// Most an answer exceeded its speed limit; never above zero.
    pub over_speed: N,
    /// Each body's answer equalled what steering wanted in these ticks.
    pub exact: Vec<usize>,
    /// Ticks in which a body had no neighbour and no edge within reach.
    pub alone: Vec<usize>,
    /// Bodies solved, summed over the ticks.
    pub solved: u64,
    /// Neighbours, edges and steps, summed.
    pub work: [u64; 3],
    /// Moves that passed from one side of an edge to the other.
    pub crossed: usize,
    /// Nearest each body on a route came to the waypoint it is on.
    pub route_least: Vec<N>,
}

/// Whether a move from `from` to `to` passes from one side of an edge strictly to the other.
fn crosses(from: Vector, to: Vector, e: Edge) -> bool {
    let side = |a: Vector, b: Vector, c: Vector| {
        let (u, v) = (minus(b, a), minus(c, a));
        u.x * v.y - u.y * v.x
    };
    let (s1, s2) = (side(e.a, e.b, from), side(e.a, e.b, to));
    let (s3, s4) = (side(from, to, e.a), side(from, to, e.b));
    let opposite = |a: N, b: N| (a > N::ZERO && b < N::ZERO) || (a < N::ZERO && b > N::ZERO);
    // Beyond the edge's line by more than the tolerance, so rounding on the line is not a pass.
    let beyond = s2.abs() / length(minus(e.b, e.a)) > tolerance();
    opposite(s1, s2) && opposite(s3, s4) && beyond
}

fn plane(v: V) -> Vector {
    p(v.x, v.z)
}

fn space(v: Vector) -> V {
    V::new(v.x, N::ZERO, v.y)
}

/// Gather each member's list over its own layer and the named layer 1; layer 2 is named by
/// no group.
fn gather(
    level: &Level,
    walkers: &[Walker],
    members: &[usize],
    pass: &mut NeighbourPass,
    executor: Executor,
) {
    let count = walkers.len();
    let layer = |l: u16| -> Vec<usize> { (0..count).filter(|&i| walkers[i].layer == l).collect() };
    let named = layer(1);
    let unnamed = layer(2);
    let slot = |i: usize| u32::try_from(i).expect("small");
    if level.three_d {
        let index = |of: &[usize]| {
            let colliders: Vec<Collider> = of
                .iter()
                .map(|&i| Collider {
                    slot: slot(i),
                    shape: Shape::Sphere {
                        center: space(walkers[i].position) + V::AXES[1] * walkers[i].radius,
                        radius: walkers[i].radius,
                    },
                })
                .collect();
            let mut index = ColliderIndex::default();
            index.build(&colliders).expect("3D index");
            index
        };
        let (own, second, third) = (index(members), index(&named), index(&unnamed));
        let centres: Vec<(u32, V)> = members
            .iter()
            .map(|&i| {
                (
                    slot(i),
                    space(walkers[i].position) + V::AXES[1] * walkers[i].radius,
                )
            })
            .collect();
        let _ = &third;
        pass.gather_3d_layers(level.group, &own, &[&second], &centres, executor)
            .expect("gather");
    } else {
        let index = |of: &[usize]| {
            let circles: Vec<Circle> = of
                .iter()
                .map(|&i| Circle {
                    slot: slot(i),
                    centre: walkers[i].position,
                    radius: walkers[i].radius,
                })
                .collect();
            let mut index = CircleIndex::new(n(2)).expect("grid");
            index.build(&circles).expect("2D index");
            index
        };
        let (own, second) = (index(members), index(&named));
        let centres: Vec<(u32, Vector)> = members
            .iter()
            .map(|&i| (slot(i), walkers[i].position))
            .collect();
        pass.gather_2d_layers(level.group, &own, &[&second], &centres, executor)
            .expect("gather");
    }
}

/// Count the gaps between bodies and the distances to edges after a tick.
fn observe(level: &Level, tick: usize, result: &mut Run) {
    let count = level.walkers.len();
    let walkers = &level.walkers;
    for a in 0..count {
        for b in a + 1..count {
            if walkers[a].layer == 2 || walkers[b].layer == 2 {
                continue;
            }
            let gap = length(minus(walkers[a].position, walkers[b].position))
                - walkers[a].radius
                - walkers[b].radius;
            if gap < result.closest.0 {
                result.closest = (gap, tick, a, b);
            }
        }
        let allowance = match level.source.kind() {
            EdgeKind::Wall => walkers[a].radius,
            EdgeKind::Boundary => N::ZERO,
        };
        for &e in level.source.list.edges() {
            let d = edge_distance(walkers[a].position, e) - allowance;
            result.edge_closest = result.edge_closest.min(d);
        }
    }
}

/// Step the level `ticks` times on one worker or on many.
pub(crate) fn run(level: &mut Level, ticks: usize, many: bool) -> Run {
    let executor = executor(many);
    let settings = settings();
    let count = level.walkers.len();
    let mut pass = NeighbourPass::default();
    let mut avoidance = AvoidancePass::default();
    let mut result = Run {
        places: vec![],
        bits: vec![],
        closest: (n(1000), 0, 0, 0),
        edge_closest: n(1000),
        over_speed: N::ZERO - n(1000),
        exact: vec![0; count],
        alone: vec![0; count],
        solved: 0,
        work: [0; 3],
        crossed: 0,
        route_least: vec![n(1000); count],
    };
    for tick in 0..ticks {
        let walkers = level.walkers.clone();
        let members: Vec<usize> = (0..count).filter(|&i| walkers[i].layer == 0).collect();
        gather(level, &walkers, &members, &mut pass, executor);
        let avoider = |w: &Walker, i: usize| Avoider {
            order: u32::try_from(i).expect("small"),
            position: w.position,
            velocity: w.velocity,
            radius: w.radius,
            avoids: w.avoids(),
            priority: w.limits.priority(),
            remaining: heading_for(w).map_or(N::ZERO, |place| length(minus(place, w.position))),
        };
        let mut wanted_of = vec![p(N::ZERO, N::ZERO); count];
        let requests: Vec<AvoidRequest> = members
            .iter()
            .map(|&i| {
                let w = &walkers[i];
                let me = Mover {
                    position: space(w.position),
                    velocity: space(w.velocity),
                };
                let (wanted, speed) = match w.drive {
                    Drive::Want(want) => {
                        let (velocity, limits) = want.wanted(me, w.limits, dt());
                        (plane(limits.apply(me.velocity, velocity)), limits.speed())
                    }
                    Drive::Route(route, at, _) => {
                        let want = SteeringWant::at(arrive(route[at]), Pace::WALK);
                        let (velocity, limits) = want.wanted(me, w.limits, dt());
                        (plane(limits.apply(me.velocity, velocity)), limits.speed())
                    }
                    Drive::Fixed(velocity) => (velocity, length(velocity)),
                };
                wanted_of[i] = wanted;
                AvoidRequest {
                    me: avoider(w, i),
                    wanted,
                    speed,
                }
            })
            .collect();
        let counts = avoidance
            .solve(
                &requests,
                &pass,
                |entry: Neighbour| avoider(&walkers[entry.slot as usize], entry.slot as usize),
                &level.source,
                settings,
                executor,
            )
            .expect("avoidance");
        result.solved += counts.solved;
        result.work[0] += counts.neighbours;
        result.work[1] += counts.edges;
        result.work[2] += counts.steps;
        let mut next = walkers.clone();
        for (row, &i) in members.iter().enumerate() {
            let answer = avoidance.answer(row);
            let velocity = answer.velocity;
            let speed = requests[row].speed;
            result.over_speed = result.over_speed.max(length(velocity) - speed);
            if velocity == wanted_of[i] {
                result.exact[i] += 1;
            }
            if walkers[i].avoids() && answer.neighbours == 0 && answer.edges == 0 {
                result.alone[i] += 1;
                assert_eq!(
                    velocity, wanted_of[i],
                    "tick {tick}: body {i} alone was not given exactly what steering wanted"
                );
            }
            result
                .bits
                .extend([velocity.x.to_bits(), velocity.y.to_bits()]);
            next[i].velocity = velocity;
        }
        for (i, walker) in next.iter_mut().enumerate() {
            if walker.layer != 0
                && let Drive::Fixed(velocity) = walker.drive
            {
                walker.velocity = velocity;
            }
            walker.position = p(
                walker.position.x + walker.velocity.x * dt(),
                walker.position.y + walker.velocity.y * dt(),
            );
            for &e in level.source.list.edges() {
                if crosses(walkers[i].position, walker.position, e) {
                    result.crossed += 1;
                }
            }
            if let Drive::Route(route, at, reach) = &mut walker.drive
                && *at + 1 < route.len()
            {
                let near = length(minus(route[*at], walker.position));
                result.route_least[i] = result.route_least[i].min(near);
                if near <= *reach {
                    *at += 1;
                    result.route_least[i] = n(1000);
                }
            }
        }
        level.walkers = next;
        observe(level, tick, &mut result);
        result
            .places
            .push(level.walkers.iter().map(|w| w.position).collect());
    }
    result
}

/// The place a body heads for now: its arrive's target, or the route's corner it is on.
fn heading_for(w: &Walker) -> Option<Vector> {
    match w.drive {
        Drive::Want(SteeringWant {
            want: Want::Arrive { target, .. },
            ..
        }) => Some(p(target.x, target.z)),
        Drive::Route(route, at, _) => Some(route[at]),
        _ => None,
    }
}

/// Distance from each body's last place to its goal, for those steered to one.
pub(crate) fn misses(level: &Level) -> Vec<N> {
    level
        .walkers
        .iter()
        .filter_map(|w| match w.drive {
            Drive::Want(SteeringWant {
                want: Want::Arrive { target, .. },
                ..
            }) => Some(length(minus(w.position, p(target.x, target.z)))),
            Drive::Route(route, _, _) => Some(length(minus(w.position, route[2]))),
            _ => None,
        })
        .collect()
}

/// Run a level built by `make` with one worker and with many; assert the same bits; return the
/// one-worker run and its level.
pub(crate) fn both(make: impl Fn() -> Level, ticks: usize) -> (Run, Level) {
    let mut one = make();
    let first = run(&mut one, ticks, false);
    let mut many = make();
    let second = run(&mut many, ticks, true);
    assert_eq!(
        first.bits, second.bits,
        "one worker and many gave different bits"
    );
    (first, one)
}
