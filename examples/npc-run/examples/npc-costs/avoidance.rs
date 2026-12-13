//! WP2's rows: the avoidance kernel alone, at the reference crowd's density, and the density
//! record of opposing groups sent through one doorway two bodies wide.

use std::hint::black_box;

use serde_json::{Value, json};
use thrum_core::profile::{Number as N, Vector, folded_random};
use thrum_npc::{
    AvoidCounts, AvoidRequest, AvoidSettings, AvoidancePass, Avoider, Edge, EdgeKind, EdgeList,
    EdgeSource, Group, Limits, NeighbourPass, arrive, edge_distance,
};
use thrum_sim2d::{Circle, CircleIndex};
use thrum_sim3d::{Collider, ColliderIndex, Shape, Vector3 as V};

use crate::native::{executor, milliseconds, n};

/// The reference crowd's seeding lattice: one body to each 1.6 by 1.6 square.
fn spacing() -> N {
    n(8) / n(5)
}
fn radius() -> N {
    N::ONE / n(2)
}
fn dt() -> N {
    N::ONE / n(10)
}
fn speed() -> N {
    n(3)
}
/// The reference crowd's settings.
fn settings() -> AvoidSettings {
    AvoidSettings::new(n(2), N::ONE, dt()).expect("avoidance settings")
}
/// The reference crowd's group.
fn group() -> Group {
    Group {
        radius: n(6),
        count: 10,
    }
}

/// Walls along lines of constant y, every `row` units, each broken by a gap of 3.6 every
/// `row` units, as the reference crowd's wall is.
struct Walls {
    row: N,
    lines: i32,
    edges: Vec<Vec<Edge>>,
}

impl Walls {
    fn new(side: N) -> Self {
        let row = n(16);
        let half = side / n(2);
        let lines = (side / row).floor().to_i32();
        let gap = n(9) / n(5);
        let edges = (0..lines)
            .map(|line| {
                let y = -half + row * (n(line) + N::ONE / n(2));
                (0..lines)
                    .map(|piece| {
                        let x = -half + row * n(piece);
                        Edge {
                            a: Vector { x: x + gap, y },
                            b: Vector {
                                x: x + row - gap,
                                y,
                            },
                        }
                    })
                    .collect()
            })
            .collect();
        Self { row, lines, edges }
    }

    fn half(&self) -> N {
        self.row * n(self.lines) / n(2)
    }
}

impl EdgeSource for Walls {
    fn kind(&self) -> EdgeKind {
        EdgeKind::Wall
    }

    fn edges_near(&self, point: Vector, reach: N, out: &mut Vec<Edge>) {
        out.clear();
        let cell = |value: N| ((value + self.half()) / self.row).floor().to_i32();
        let rows = cell(point.y - reach - self.row / n(2))..=cell(point.y + reach);
        let pieces = cell(point.x - reach)..=cell(point.x + reach);
        for line in rows.filter(|line| (0..self.lines).contains(line)) {
            for piece in pieces
                .clone()
                .filter(|piece| (0..self.lines).contains(piece))
            {
                let at = |i: i32| usize::try_from(i).expect("inside the walls");
                let edge = self.edges[at(line)][at(piece)];
                if edge_distance(point, edge) <= reach {
                    out.push(edge);
                }
            }
        }
    }
}

/// Bodies in a square at the crowd's density, with keyed random places, committed velocities
/// and wanted velocities at the crowd's speed.
fn bodies(count: u32) -> (N, Vec<AvoidRequest>) {
    let side = (spacing() * spacing() * n(i32::try_from(count).expect("bodies"))).sqrt();
    let requests = (0..count)
        .map(|i| {
            let draw = |stream: u32| folded_random(0x4156_4f44, 0, u128::from(i), stream);
            let along = |stream: u32| (draw(stream) - N::ONE / n(2)) * side;
            // A keyed direction: a random offset in a square, made unit.
            let turn = |stream: u32| {
                let (x, y) = (
                    draw(stream) - N::ONE / n(2),
                    draw(stream + 10) - N::ONE / n(2),
                );
                let length = (x * x + y * y).sqrt().max(N::ONE / n(100));
                Vector {
                    x: x / length,
                    y: y / length,
                }
            };
            let committed = turn(2);
            let wanted = turn(3);
            AvoidRequest {
                me: Avoider {
                    position: Vector {
                        x: along(0),
                        y: along(1),
                    },
                    velocity: Vector {
                        x: committed.x * speed() * draw(4),
                        y: committed.y * speed() * draw(4),
                    },
                    radius: radius(),
                    avoids: true,
                    priority: 0,
                    order: i,
                    remaining: N::ZERO,
                },
                wanted: Vector {
                    x: wanted.x * speed(),
                    y: wanted.y * speed(),
                },
                speed: speed(),
            }
        })
        .collect();
    (side, requests)
}

fn counts_json(counts: AvoidCounts) -> Value {
    json!({"solved": counts.solved, "sources_asked": counts.sources_asked,
           "neighbours": counts.neighbours, "edges": counts.edges, "steps": counts.steps})
}

fn kernel(rows: &mut Vec<Value>, name: &str, bodies_: u32) {
    let three_d = name == "3d";
    let (side, requests) = bodies(bodies_);
    let walls = Walls::new(side);
    let mut pass = NeighbourPass::default();
    let members2: Vec<(u32, Vector)> = requests
        .iter()
        .map(|r| (r.me.order, r.me.position))
        .collect();
    // A ground body in 3D stands on flat ground, its centre a radius up.
    let members3: Vec<(u32, V)> = members2
        .iter()
        .map(|&(slot, p)| (slot, V::new(p.x, radius(), p.y)))
        .collect();
    if three_d {
        let colliders: Vec<Collider> = members3
            .iter()
            .map(|&(slot, center)| Collider {
                slot,
                shape: Shape::Sphere {
                    center,
                    radius: radius(),
                },
            })
            .collect();
        let mut index = ColliderIndex::default();
        index.build(&colliders).expect("3D index");
        pass.gather_3d(group(), &index, &members3, executor(false))
            .expect("gather");
    } else {
        let circles: Vec<Circle> = members2
            .iter()
            .map(|&(slot, centre)| Circle {
                slot,
                centre,
                radius: radius(),
            })
            .collect();
        let mut index = CircleIndex::new(n(4)).expect("grid");
        index.build(&circles).expect("2D index");
        pass.gather_2d(group(), &index, &members2, executor(false))
            .expect("gather");
    }
    let avoiders: Vec<Avoider> = requests.iter().map(|r| r.me).collect();
    for (workers, all) in [("one", false), ("all", true)] {
        let executor = executor(all);
        let mut avoidance = AvoidancePass::default();
        let mut solve = || {
            avoidance
                .solve(
                    &requests,
                    &pass,
                    |entry| avoiders[entry.slot as usize],
                    &walls,
                    settings(),
                    executor,
                )
                .expect("avoidance")
        };
        let counts = solve();
        let (ms, samples) = milliseconds(|| {
            black_box(solve());
        });
        rows.push(json!({"kind": "avoidance", "level": name, "bodies": bodies_,
                         "workers": workers, "mode": format!("{:?}", executor.mode()),
                         "ms": ms, "samples_ms": samples, "counts": counts_json(counts),
                         "density": "one body to each 1.6 by 1.6 square, the reference crowd's seeding lattice",
                         "walls": "lines of wall edges every 16 units, each with a gap of 3.6 every 16 units",
                         "timed": "the avoidance pass alone, from gathered lists, with the edge source's answers"}));
    }
}

/// One body of the doorway run: where it is, which side it comes from and where it goes.
#[derive(Clone, Copy)]
struct Walker {
    position: Vector,
    velocity: Vector,
    side: N,
    goal: Vector,
    through: bool,
}

impl Walker {
    /// The doorway until the body is through it, then its goal.
    fn heading_for(&self) -> Vector {
        if self.through {
            self.goal
        } else {
            Vector {
                x: -self.side * n(3) / n(2),
                y: N::ZERO,
            }
        }
    }
}

const DENSITY_TICKS: usize = 3_000;

/// Opposing groups of `per_group` bodies each, either side of a line of wall edges along x = 0
/// with one doorway two bodies wide, each sent through the doorway to a goal beyond it, moved by
/// exactly the velocity avoidance gave it.
fn doorway(per_group: i32) -> Value {
    let columns = (per_group).min(8);
    let half_door = radius() * n(2);
    let walls = EdgeList::new(
        EdgeKind::Wall,
        vec![
            Edge {
                a: Vector {
                    x: N::ZERO,
                    y: n(-60),
                },
                b: Vector {
                    x: N::ZERO,
                    y: -half_door,
                },
            },
            Edge {
                a: Vector {
                    x: N::ZERO,
                    y: half_door,
                },
                b: Vector {
                    x: N::ZERO,
                    y: n(60),
                },
            },
        ],
    );
    let mut walkers: Vec<Walker> = (0..2 * per_group)
        .map(|i| {
            let side = if i < per_group { -N::ONE } else { N::ONE };
            let k = i % per_group;
            let (row, column) = (k / columns, k % columns);
            let across = (n(column) - n(columns - 1) / n(2)) * n(3) / n(2);
            // The front rows go farthest, so none walks through those already arrived.
            let rows = (per_group + columns - 1) / columns;
            Walker {
                position: Vector {
                    x: side * (n(3) + n(row) * n(3) / n(2)),
                    y: across,
                },
                velocity: Vector::default(),
                side,
                goal: Vector {
                    x: -side * (n(4) + n(rows - row) * n(5) / n(2)),
                    y: across - side * n(14),
                },
                through: false,
            }
        })
        .collect();
    let count = walkers.len();
    let executor = executor(false);
    let limits = Limits::new(speed(), n(6), N::ONE / n(2), dt()).expect("limits");
    let mut pass = NeighbourPass::default();
    let mut avoidance = AvoidancePass::default();
    let mut index = CircleIndex::new(n(4)).expect("grid");
    let mut overlaps = 0u64;
    let mut closest = n(1_000);
    let mut finished = None;
    let mut wall_closest = n(1_000);
    let mut first_overlap = None;
    for tick in 1..=DENSITY_TICKS {
        let circles: Vec<Circle> = walkers
            .iter()
            .enumerate()
            .map(|(slot, w)| Circle {
                slot: u32::try_from(slot).expect("bodies"),
                centre: w.position,
                radius: radius(),
            })
            .collect();
        index.build(&circles).expect("index");
        let members: Vec<(u32, Vector)> = circles.iter().map(|c| (c.slot, c.centre)).collect();
        pass.gather_2d(group(), &index, &members, executor)
            .expect("gather");
        let avoiders: Vec<Avoider> = walkers
            .iter()
            .enumerate()
            .map(|(slot, w)| {
                let place = w.heading_for();
                let (dx, dy) = (place.x - w.position.x, place.y - w.position.y);
                Avoider {
                    position: w.position,
                    velocity: w.velocity,
                    radius: radius(),
                    avoids: true,
                    priority: 0,
                    order: u32::try_from(slot).expect("bodies"),
                    remaining: (dx * dx + dy * dy).sqrt(),
                }
            })
            .collect();
        let requests: Vec<AvoidRequest> = walkers
            .iter()
            .zip(&avoiders)
            .map(|(w, me)| {
                let target = w.heading_for();
                let at = |p: Vector| V::new(p.x, N::ZERO, p.y);
                let wanted = arrive(at(w.position), at(target), speed(), n(2), dt());
                let velocity = limits.apply(at(w.velocity), wanted);
                AvoidRequest {
                    me: *me,
                    wanted: Vector {
                        x: velocity.x,
                        y: velocity.z,
                    },
                    speed: limits.speed(),
                }
            })
            .collect();
        avoidance
            .solve(
                &requests,
                &pass,
                |entry| avoiders[entry.slot as usize],
                &walls,
                settings(),
                executor,
            )
            .expect("avoidance");
        for (member, w) in walkers.iter_mut().enumerate() {
            let velocity = avoidance.answer(member).velocity;
            w.velocity = velocity;
            w.position = Vector {
                x: w.position.x + velocity.x * dt(),
                y: w.position.y + velocity.y * dt(),
            };
            w.through |= w.position.x * -w.side >= radius();
        }
        for a in 0..count {
            for b in a + 1..count {
                let (p, q) = (walkers[a].position, walkers[b].position);
                let (dx, dy) = (p.x - q.x, p.y - q.y);
                let gap = (dx * dx + dy * dy).sqrt() - radius() * n(2);
                closest = closest.min(gap);
                overlaps += u64::from(gap < -N::ONE / n(1_000));
                if gap < -N::ONE / n(1_000) && first_overlap.is_none() {
                    first_overlap = Some(tick);
                }
            }
            for edge in walls.edges() {
                wall_closest =
                    wall_closest.min(edge_distance(walkers[a].position, *edge) - radius());
            }
        }
        if walkers.iter().all(|w| w.through) {
            finished = Some(tick);
            break;
        }
    }
    let passed = walkers.iter().filter(|w| w.through).count();
    json!({"kind": "density", "group": per_group, "bodies": count, "doorway_width": 2,
           "body_width": 1, "ticks_until_through": finished, "locked": finished.is_none(),
           "passed": passed, "ticks_run": finished.unwrap_or(DENSITY_TICKS), "tick_s": 0.1,
           "overlaps": overlaps, "first_overlap": first_overlap,
           "closest": f32::from_bits(closest.to_bits()),
           "wall_closest": f32::from_bits(wall_closest.to_bits()),
           "setup": "two groups of this many, either side of a line of wall edges with one doorway two \
                     bodies wide, each body arriving at the doorway and then at a goal beyond it, moved by \
                     exactly the velocity avoidance gave it"})
}

pub(super) fn costs() -> String {
    let mut rows = vec![];
    kernel(&mut rows, "3d", 2_000);
    kernel(&mut rows, "2d", 10_000);
    for per_group in [4, 16, 64] {
        rows.push(doorway(per_group));
    }
    json!(rows).to_string()
}
