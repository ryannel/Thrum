//! Release cost rows for the neighbour pass and the steering kernels (WP1), or with the argument
//! `avoidance` for the avoidance kernel and the doorway density record (WP2), each timed alone,
//! for 2,000 bodies in a 3D level and 10,000 in a 2D level, on one worker and on every worker the
//! native pool has. The pool's size comes from `RAYON_NUM_THREADS`, which the conformance command
//! sets to the performance cores.

#[cfg(not(target_arch = "wasm32"))]
mod avoidance;
#[cfg(not(target_arch = "wasm32"))]
mod population;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::{hint::black_box, time::Instant};

    use serde_json::{Value, json};
    use thrum_core::{
        WorldEpoch,
        profile::{Number as N, Vector, random},
        sim::{
            ComponentRegistry, EditWriter, ExecutionMode, Executor, GameRuntime, RegisteredSystem,
            RegisteredWorldError, Stage, SystemId, SystemSpec, TickGame, WorldRead,
        },
    };
    use thrum_npc::{
        GatherCounts, Group, Intent, Limits, Mover, Neighbour, NeighbourPass, Weighted, combine,
        keep_apart, keep_together, match_heading, seek,
    };
    use thrum_sim2d::{Circle, CircleIndex};
    use thrum_sim3d::{Collider, ColliderIndex, Shape, Vector3 as V};

    const WARM: usize = 3;
    const SAMPLES: usize = 15;

    struct Probe {
        many: bool,
    }

    impl Probe {
        fn simulate(
            &self,
            _: &WorldRead<'_>,
            executor: Executor,
            _: u64,
            candidate: &mut Option<Executor>,
            _: &mut EditWriter<'_, Option<Executor>>,
        ) -> Result<(), RegisteredWorldError> {
            if (executor.mode() == ExecutionMode::RayonForced) != self.many {
                return Err(RegisteredWorldError::InvalidHandle);
            }
            *candidate = Some(executor);
            Ok(())
        }
    }

    impl TickGame for Probe {
        type Error = RegisteredWorldError;
        type Candidate = Option<Executor>;
        type ParallelOutput = ();
        fn reset_candidate(&self, _: &mut Option<Executor>) {}
        fn reset_parallel_output(&self, (): &mut ()) {}
        fn merge_parallel(
            &self,
            _: SystemId,
            (): &mut (),
            _: &mut Option<Executor>,
            _: u64,
            _: &mut EditWriter<'_, Option<Executor>>,
        ) {
        }
        fn apply(&mut self, _: &WorldRead<'_>, _: u64, _: &Option<Executor>) {}
    }

    /// The executor the registered runtime hands a rule.
    pub(crate) fn executor(all: bool) -> Executor {
        let mut runtime = GameRuntime::new_published(
            WorldEpoch(1),
            1,
            ComponentRegistry::default(),
            vec![RegisteredSystem::new(
                SystemSpec {
                    id: SystemId(1),
                    stage: Stage::Simulate,
                    after: vec![],
                    accesses: vec![],
                },
                Probe::simulate,
            )],
        )
        .expect("probe runtime");
        if all {
            runtime.set_execution_mode(ExecutionMode::RayonForced);
        }
        let mut probe = Probe { many: all };
        let mut candidate = None;
        runtime.publish_initial(&mut probe, &mut candidate);
        runtime
            .step(&mut probe, &mut candidate)
            .expect("probe tick");
        candidate.expect("the rule ran")
    }

    pub(crate) fn n(value: i32) -> N {
        N::from_i32(value)
    }

    pub(crate) fn milliseconds(mut work: impl FnMut()) -> (f64, Vec<f64>) {
        for _ in 0..WARM {
            work();
        }
        let mut samples: Vec<f64> = (0..SAMPLES)
            .map(|_| {
                let start = Instant::now();
                work();
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        let taken = samples.clone();
        samples.sort_by(f64::total_cmp);
        (samples[SAMPLES / 2], taken)
    }

    /// Bodies at the density of a herd: keyed random places in a square of this side, and in 3D
    /// up to ten units above the ground.
    fn movers(count: u32, side: i32, three_d: bool) -> Vec<Mover> {
        (0..count)
            .map(|i| {
                let draw = |stream: u32| random(0x434f_5354, 0, u128::from(i), stream);
                let along = |stream: u32| (draw(stream) - N::ONE / n(2)) * n(side);
                let height = if three_d { draw(2) * n(10) } else { N::ZERO };
                Mover {
                    position: V::new(along(0), height, along(1)),
                    velocity: V::new(draw(3) - N::ONE / n(2), N::ZERO, draw(4)) * n(4),
                }
            })
            .collect()
    }

    fn group() -> Group {
        Group {
            radius: n(6),
            count: 8,
        }
    }

    #[derive(Clone, Copy, Default)]
    struct Job {
        member: usize,
        intent: Intent,
    }

    /// The herd's steering: arrive at a goal, keep apart, match heading and keep together, limited.
    fn steer(job: &mut Job, movers: &[Mover], list: &[Neighbour]) {
        let me = movers[job.member];
        let speed = n(4);
        let places = list.iter().map(|e| movers[e.slot as usize].position);
        let velocities = list.iter().map(|e| movers[e.slot as usize].velocity);
        let wanted = combine(&[
            Weighted {
                weight: N::ONE,
                velocity: seek(me.position, V::ZERO, speed),
            },
            Weighted {
                weight: n(2),
                velocity: keep_apart(me.position, places.clone(), n(2), speed),
            },
            Weighted {
                weight: N::ONE / n(2),
                velocity: match_heading(velocities),
            },
            Weighted {
                weight: N::ONE / n(2),
                velocity: keep_together(me.position, places, n(6), speed),
            },
        ]);
        let limits = Limits::new(speed, n(6), N::ONE / n(2), N::ONE / n(10)).expect("limits");
        job.intent = Intent::new(limits.apply(me.velocity, wanted), V::AXES[0]);
    }

    fn counts_json(counts: GatherCounts) -> Value {
        json!({"queries": counts.queries, "neighbours": counts.neighbours,
               "boxes_examined": counts.boxes_examined, "pair_tests": counts.pair_tests})
    }

    fn level(rows: &mut Vec<Value>, name: &str, bodies: u32, side: i32) {
        let three_d = name == "3d";
        let movers = movers(bodies, side, three_d);
        let slots: Vec<u32> = (0..bodies).collect();
        let mut index3 = ColliderIndex::default();
        let mut index2 = CircleIndex::new(n(4)).expect("grid");
        let members3: Vec<(u32, V)> = slots
            .iter()
            .map(|&s| (s, movers[s as usize].position))
            .collect();
        let members2: Vec<(u32, Vector)> = members3
            .iter()
            .map(|&(s, p)| (s, Vector { x: p.x, y: p.z }))
            .collect();
        if three_d {
            let colliders: Vec<Collider> = members3
                .iter()
                .map(|&(slot, center)| Collider {
                    slot,
                    shape: Shape::Sphere {
                        center,
                        radius: N::ONE / n(2),
                    },
                })
                .collect();
            index3.build(&colliders).expect("3D index");
        } else {
            let circles: Vec<Circle> = members2
                .iter()
                .map(|&(slot, centre)| Circle {
                    slot,
                    centre,
                    radius: N::ONE / n(2),
                })
                .collect();
            index2.build(&circles).expect("2D index");
        }
        for (workers, all) in [("one", false), ("all", true)] {
            let executor = executor(all);
            let mut pass = NeighbourPass::default();
            let mut gather = || {
                if three_d {
                    pass.gather_3d(group(), &index3, &members3, executor)
                } else {
                    pass.gather_2d(group(), &index2, &members2, executor)
                }
                .expect("gather")
            };
            let counts = gather();
            let (ms, samples) = milliseconds(|| {
                black_box(gather());
            });
            rows.push(
                json!({"kind": "neighbours", "level": name, "bodies": bodies,
                             "workers": workers, "mode": format!("{:?}", executor.mode()),
                             "ms": ms, "samples_ms": samples, "counts": counts_json(counts),
                             "timed": "the neighbour pass alone, over an index built beforehand"}),
            );
            let mut jobs: Vec<Job> = (0..movers.len())
                .map(|member| Job {
                    member,
                    intent: Intent::default(),
                })
                .collect();
            let (ms, samples) = milliseconds(|| {
                executor.for_each_query_row(&mut jobs, |job| {
                    steer(job, &movers, pass.list(job.member));
                });
                black_box(&jobs);
            });
            rows.push(json!({"kind": "steering", "level": name, "bodies": bodies,
                             "workers": workers, "mode": format!("{:?}", executor.mode()),
                             "ms": ms, "samples_ms": samples, "terms": 4,
                             "timed": "four weighted terms and the limits for every member, from gathered lists"}));
        }
    }

    pub(super) fn costs() -> String {
        let mut rows = vec![];
        level(&mut rows, "3d", 2_000, 200);
        level(&mut rows, "2d", 10_000, 400);
        json!(rows).to_string()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::io::Result<()> {
    use std::io::Write;
    let rows = match std::env::args().nth(1).as_deref() {
        None => native::costs(),
        Some("avoidance") => avoidance::costs(),
        Some("population") => population::costs(),
        Some(other) => {
            return Err(std::io::Error::other(format!("unknown cost rows {other}")));
        }
    };
    writeln!(std::io::stdout().lock(), "{rows}")
}

#[cfg(target_arch = "wasm32")]
fn main() {}
