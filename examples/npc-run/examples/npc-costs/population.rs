//! Release cost rows for WP6.6: 2,000 characters in a 3D level and 10,000 in a 2D level, each
//! with every character Full and again with the four tiers round two points of interest, on one
//! worker and on all performance cores.

use std::{hint::black_box, time::Instant};

use serde_json::{Value, json};
use thrum_core::{
    profile::{Number as N, Vector, random},
    sim::Executor,
};
use thrum_npc::{
    AvoidRequest, AvoidSettings, AvoidancePass, Avoider, Cadence, Choice, Commitment, Curve,
    EdgeKind, EdgeList, Entity, Group, Intent, Itinerary, ItineraryStop, ItineraryWait, Limits,
    Memory, MemoryConfig, Mind, NeighbourPass, Observer2d, Observer3d, OptionId, Scoring,
    SensePass, SenseState, SenseTarget2d, SenseTarget3d, SenseWorld2d, SenseWorld3d, Senses, Sight,
    ThinkCounter, Tier, TierConfig, TierCounts, TierInput, TierPass, TierState, TierTick,
    keep_apart, seek, steer_tiered, think_tiered,
};
use thrum_sim2d::{Circle, CircleIndex, FixedCollision as Fixed2d, Shape as Shape2d};
use thrum_sim3d::{Collider, ColliderIndex, FixedLevel, Shape, Vector3 as V};

use crate::native::{executor, n};

const WARM: usize = 2;
const SAMPLES: usize = 9;
const TICK: u64 = 30;

fn dt() -> N {
    N::ONE / n(10)
}

fn median_ms(mut work: impl FnMut()) -> f64 {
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
    samples.sort_by(f64::total_cmp);
    samples[SAMPLES / 2]
}

fn make_positions(count: usize, side: i32) -> Vec<V> {
    (0..count)
        .map(|i| {
            let draw = |stream: u32| random(0x504f_5036, 0, i as u128, stream);
            let along = |stream: u32| (draw(stream) - N::ONE / n(2)) * n(side);
            V::new(along(0), N::ZERO, along(1))
        })
        .collect()
}

fn make_itinerary(pos: V) -> Itinerary {
    Itinerary::new(
        vec![
            ItineraryStop::new(V::new(pos.x + n(10), N::ZERO, pos.z)),
            ItineraryStop::with_wait(
                V::new(pos.x + n(10), N::ZERO, pos.z + n(10)),
                ItineraryWait::Ticks(10),
            ),
            ItineraryStop::new(pos),
        ],
        n(4),
        true,
    )
    .expect("itinerary")
}

struct LevelSetup {
    level: &'static str,
    three_d: bool,
    bodies: usize,
    pois: [V; 2],
    ray_allowance: usize,
    positions: Vec<V>,
    base_choices: Vec<Choice>,
    members3: Vec<(u32, V)>,
    members2: Vec<(u32, Vector)>,
    group: Group,
    limits: Limits,
    senses: Senses,
    fixed3: FixedLevel,
    fixed2_shapes: Vec<Shape2d>,
    fixed2: Fixed2d,
    edges: EdgeList,
    avoid_settings: AvoidSettings,
    targets3: Vec<SenseTarget3d>,
    targets2: Vec<SenseTarget2d>,
    target_idx3: ColliderIndex,
    target_idx2: CircleIndex,
}

impl LevelSetup {
    fn new(
        level: &'static str,
        bodies: usize,
        side: i32,
        pois: [V; 2],
        ray_allowance: usize,
    ) -> Self {
        let three_d = level == "3d";
        let positions = make_positions(bodies, side);
        let mut counter = ThinkCounter::default();
        let base_choices: Vec<Choice> = (0..bodies).map(|_| counter.join(0)).collect();
        let members3 = positions
            .iter()
            .enumerate()
            .map(|(i, &p)| (u32::try_from(i).expect("u32"), p))
            .collect();
        let members2 = positions
            .iter()
            .enumerate()
            .map(|(i, &p)| (u32::try_from(i).expect("u32"), Vector { x: p.x, y: p.z }))
            .collect();
        let fixed2_shapes: Vec<Shape2d> = vec![];
        let fixed2 = Fixed2d::new(fixed2_shapes.iter().copied()).expect("fixed 2d");
        let targets3: Vec<SenseTarget3d> = pois
            .iter()
            .enumerate()
            .map(|(i, &p)| SenseTarget3d {
                entity: Entity(100_000 + u32::try_from(i).expect("u32")),
                position: p,
                layer: 1,
                visibility: N::ONE,
            })
            .collect();
        let targets2: Vec<SenseTarget2d> = pois
            .iter()
            .enumerate()
            .map(|(i, &p)| SenseTarget2d {
                entity: Entity(100_000 + u32::try_from(i).expect("u32")),
                position: Vector { x: p.x, y: p.z },
                layer: 1,
                visibility: N::ONE,
            })
            .collect();
        let mut target_idx3 = ColliderIndex::default();
        let mut target_idx2 = CircleIndex::new(n(16)).expect("circle index");
        if three_d {
            let cols: Vec<Collider> = targets3
                .iter()
                .enumerate()
                .map(|(i, t)| Collider {
                    slot: u32::try_from(i).expect("u32"),
                    shape: Shape::Sphere {
                        center: t.position,
                        radius: N::ONE,
                    },
                })
                .collect();
            target_idx3.build(&cols).expect("target idx3");
        } else {
            let circs: Vec<Circle> = targets2
                .iter()
                .enumerate()
                .map(|(i, t)| Circle {
                    slot: u32::try_from(i).expect("u32"),
                    centre: t.position,
                    radius: N::ONE,
                })
                .collect();
            target_idx2.build(&circs).expect("target idx2");
        }
        Self {
            level,
            three_d,
            bodies,
            pois,
            ray_allowance,
            positions,
            base_choices,
            members3,
            members2,
            group: Group {
                radius: n(8),
                count: 6,
            },
            limits: Limits::new(n(4), n(8), N::ONE / n(2), dt()).expect("limits"),
            senses: Senses::new(MemoryConfig::new(4, 30))
                .with_sight(Sight::new(n(25), N::ZERO, 1, 1).expect("sight"))
                .with_interval(Cadence::every(2).expect("sense interval")),
            fixed3: FixedLevel::assemble(&[]),
            fixed2_shapes,
            fixed2,
            edges: EdgeList::new(EdgeKind::Wall, vec![]),
            avoid_settings: AvoidSettings::new(n(1), n(1), dt()).expect("avoid settings"),
            targets3,
            targets2,
            target_idx3,
            target_idx2,
        }
    }

    fn build_body_indexes(&self, cur_tiers: &[Tier]) -> (ColliderIndex, CircleIndex) {
        let mut body_idx3 = ColliderIndex::default();
        let mut body_idx2 = CircleIndex::new(n(16)).expect("circle index");
        if self.three_d {
            let cols: Vec<Collider> = self
                .positions
                .iter()
                .enumerate()
                .filter(|&(i, _)| cur_tiers[i] != Tier::Dormant)
                .map(|(i, &p)| Collider {
                    slot: u32::try_from(i).expect("u32"),
                    shape: Shape::Sphere {
                        center: p,
                        radius: N::ONE / n(2),
                    },
                })
                .collect();
            body_idx3.build(&cols).expect("body idx3");
        } else {
            let circs: Vec<Circle> = self
                .positions
                .iter()
                .enumerate()
                .filter(|&(i, _)| cur_tiers[i] != Tier::Dormant)
                .map(|(i, &p)| Circle {
                    slot: u32::try_from(i).expect("u32"),
                    centre: Vector { x: p.x, y: p.z },
                    radius: N::ONE / n(2),
                })
                .collect();
            body_idx2.build(&circs).expect("body idx2");
        }
        (body_idx3, body_idx2)
    }

    fn time_senses(
        &self,
        cfg: &TierConfig,
        states: &[TierState],
        tier_pass: &TierPass,
        neighbour_pass: &NeighbourPass,
        mind_cadence: Cadence,
        exec: Executor,
    ) -> (f64, TierCounts, u64) {
        let time = TierTick {
            tick: TICK,
            dt: dt(),
            day_clock: None,
        };
        let mut sense_pass = SensePass::new();
        let mut memories = vec![Memory::new(); self.bodies];
        let mut sense_counts = TierCounts::default();
        let mut rays_cast = 0_u64;
        let ms = median_ms(|| {
            let mut sense_state = SenseState::new();
            let mut st_local = states.to_vec();
            let mut wake_events = Vec::new();
            sense_counts = TierCounts::default();
            let mut ch_none: Vec<Option<&mut Choice>> = (0..self.bodies).map(|_| None).collect();
            if self.three_d {
                let obs: Vec<Observer3d<'_>> = (0..self.bodies)
                    .map(|i| Observer3d {
                        entity: Entity(u32::try_from(i).expect("u32")),
                        position: self.positions[i],
                        facing: V::new(N::ONE, N::ZERO, N::ZERO),
                        look: None,
                        number: self.base_choices[i].number,
                        senses: &self.senses,
                        neighbours: neighbour_pass.list(i),
                    })
                    .collect();
                let world = SenseWorld3d {
                    tick: TICK,
                    think_cadence: mind_cadence,
                    ray_allowance: self.ray_allowance,
                    fixed: &self.fixed3,
                    target_index: &self.target_idx3,
                    targets: &self.targets3,
                    observer_index: None,
                    noises: &[],
                    resolve_neighbour: None,
                    custom_test: None,
                };
                rays_cast = sense_pass
                    .step_3d_tiered(
                        &world,
                        &mut sense_state,
                        &obs,
                        (&mut memories, &mut ch_none),
                        (&mut st_local, cfg, tier_pass.dormant_grid(), time),
                        (&mut wake_events, &mut sense_counts),
                        exec,
                    )
                    .expect("senses 3d")
                    .rays_cast;
            } else {
                let obs: Vec<Observer2d<'_>> = (0..self.bodies)
                    .map(|i| Observer2d {
                        entity: Entity(u32::try_from(i).expect("u32")),
                        position: Vector {
                            x: self.positions[i].x,
                            y: self.positions[i].z,
                        },
                        facing: Vector {
                            x: N::ONE,
                            y: N::ZERO,
                        },
                        look: None,
                        number: self.base_choices[i].number,
                        senses: &self.senses,
                        neighbours: neighbour_pass.list(i),
                    })
                    .collect();
                let world = SenseWorld2d {
                    tick: TICK,
                    think_cadence: mind_cadence,
                    ray_allowance: self.ray_allowance,
                    fixed: &self.fixed2,
                    fixed_shapes: &self.fixed2_shapes,
                    target_index: &self.target_idx2,
                    targets: &self.targets2,
                    observer_index: None,
                    noises: &[],
                    resolve_neighbour: None,
                    custom_test: None,
                };
                rays_cast = sense_pass
                    .step_2d_tiered(
                        &world,
                        &mut sense_state,
                        &obs,
                        (&mut memories, &mut ch_none),
                        (&mut st_local, cfg, tier_pass.dormant_grid(), time),
                        (&mut wake_events, &mut sense_counts),
                        exec,
                    )
                    .expect("senses 2d")
                    .rays_cast;
            }
            black_box(rays_cast);
        });
        (ms, sense_counts, rays_cast)
    }

    fn time_scoring(
        &self,
        cfg: &TierConfig,
        cur_tiers: &[Tier],
        mind: &Mind<'_>,
        exec: Executor,
    ) -> (f64, TierCounts) {
        let mut counts = TierCounts::default();
        let mut rows: Vec<(usize, Choice, Scoring, [u64; 4])> = (0..self.bodies)
            .map(|i| (i, self.base_choices[i], Scoring::default(), [0; 4]))
            .collect();
        let ms = median_ms(|| {
            for row in &mut rows {
                row.1 = self.base_choices[row.0];
                row.3 = [0; 4];
            }
            exec.for_each_query_row(&mut rows, |(i, choice, scoring, local)| {
                let mut tc = TierCounts::default();
                think_tiered(
                    Entity(u32::try_from(*i).expect("u32")),
                    choice,
                    (cur_tiers[*i], cfg, &mut tc),
                    TICK,
                    mind,
                    (scoring, None),
                    |view, s| {
                        let v0 =
                            (n(i32::try_from(view.elapsed).expect("i32")) / n(100)).min(N::ONE);
                        let _ = s.score(OptionId(0)).by("a", N::ONE - v0, Curve::plain());
                        let _ = s.score(OptionId(1)).by("b", v0, Curve::plain());
                    },
                );
                *local = tc.think;
            });
            counts = TierCounts::default();
            for row in &rows {
                for t in 0..4 {
                    counts.think[t] += row.3[t];
                }
            }
            black_box(&counts);
        });
        (ms, counts)
    }

    fn time_steering_and_avoidance(
        &self,
        cfg: &TierConfig,
        cur_tiers: &[Tier],
        states: &[TierState],
        neighbour_pass: &NeighbourPass,
        exec: Executor,
    ) -> (f64, TierCounts, f64, TierCounts) {
        let mut steer_counts = TierCounts::default();
        let mut steer_rows: Vec<(usize, TierState, Intent, [u64; 4])> = (0..self.bodies)
            .map(|i| (i, states[i].clone(), Intent::default(), [0; 4]))
            .collect();
        let steering_ms = median_ms(|| {
            for row in &mut steer_rows {
                row.3 = [0; 4];
            }
            exec.for_each_query_row(&mut steer_rows, |(i, st, intent, local)| {
                let mut tc = TierCounts::default();
                let pos = self.positions[*i];
                let goal = V::new(pos.x + n(10), N::ZERO, pos.z);
                *intent =
                    steer_tiered(st, cfg, self.base_choices[*i].number, TICK, &mut tc, || {
                        let desired = seek(pos, goal, n(4));
                        let sep = keep_apart(
                            pos,
                            neighbour_pass
                                .list(*i)
                                .iter()
                                .map(|nb| self.positions[nb.slot as usize]),
                            n(3),
                            n(4),
                        );
                        Intent {
                            velocity: self.limits.apply(V::ZERO, desired + sep),
                            facing: V::new(N::ONE, N::ZERO, N::ZERO),
                        }
                    });
                *local = tc.steering;
            });
            steer_counts = TierCounts::default();
            for row in &steer_rows {
                for t in 0..4 {
                    steer_counts.steering[t] += row.3[t];
                }
            }
            black_box(&steer_counts);
        });

        let requests: Vec<AvoidRequest> = (0..self.bodies)
            .map(|i| AvoidRequest {
                me: Avoider {
                    position: Vector {
                        x: self.positions[i].x,
                        y: self.positions[i].z,
                    },
                    velocity: Vector {
                        x: steer_rows[i].2.velocity.x,
                        y: steer_rows[i].2.velocity.z,
                    },
                    radius: N::ONE / n(2),
                    avoids: true,
                    priority: 0,
                    order: u32::try_from(i).expect("u32"),
                    remaining: N::ZERO,
                },
                wanted: Vector {
                    x: steer_rows[i].2.velocity.x,
                    y: steer_rows[i].2.velocity.z,
                },
                speed: n(4),
            })
            .collect();
        let mut avoid_pass = AvoidancePass::default();
        let mut avoid_counts = TierCounts::default();
        let avoidance_ms = median_ms(|| {
            avoid_counts = TierCounts::default();
            black_box(
                avoid_pass
                    .solve_tiered(
                        &requests,
                        (cur_tiers, cfg, &mut avoid_counts),
                        neighbour_pass,
                        |nb| {
                            let s = nb.slot as usize;
                            Avoider {
                                position: Vector {
                                    x: self.positions[s].x,
                                    y: self.positions[s].z,
                                },
                                velocity: Vector {
                                    x: N::ZERO,
                                    y: N::ZERO,
                                },
                                radius: N::ONE / n(2),
                                avoids: true,
                                priority: 0,
                                order: nb.slot,
                                remaining: N::ZERO,
                            }
                        },
                        &self.edges,
                        self.avoid_settings,
                        exec,
                    )
                    .expect("avoidance"),
            );
        });
        (steering_ms, steer_counts, avoidance_ms, avoid_counts)
    }

    fn measure(&self, rows: &mut Vec<Value>, radii: (i32, i32, i32)) {
        let mind = Mind {
            cadence: Cadence::every(2).expect("cadence"),
            commitment: Commitment {
                bonus: N::ONE / n(10),
                stay: 4,
            },
            events: &["wake"],
        };
        let inputs: Vec<TierInput<'_>> = self
            .positions
            .iter()
            .enumerate()
            .map(|(i, &position)| TierInput {
                entity: Entity(u32::try_from(i).expect("u32")),
                position,
                number: self.base_choices[i].number,
                remaining_path: &[],
                path_speed: N::ZERO,
            })
            .collect();

        for (mode_name, full_only) in [("full", true), ("tiered", false)] {
            let base_cfg = TierConfig::new(n(radii.0), n(radii.1), n(radii.2), n(2))
                .expect("cfg")
                .with_reduced(4, 3, 8)
                .expect("reduced")
                .with_far(12, 1, 24)
                .expect("far")
                .with_dormant(30, n(25))
                .expect("dormant");
            let cfg = if full_only {
                base_cfg.only_full()
            } else {
                base_cfg
            };
            let mut base_states: Vec<TierState> = self
                .positions
                .iter()
                .map(|&p| {
                    let mut s = TierState::new();
                    s.set_itinerary(make_itinerary(p), p, 0);
                    s
                })
                .collect();
            let mut init_pass = TierPass::default();
            init_pass
                .update(
                    &cfg,
                    TierTick {
                        tick: 1,
                        dt: dt(),
                        day_clock: None,
                    },
                    &self.pois,
                    &inputs,
                    &mut base_states,
                    None,
                    executor(false),
                )
                .expect("init tiers");
            let cur_tiers: Vec<Tier> = base_states.iter().map(TierState::tier).collect();
            let (body_idx3, body_idx2) = self.build_body_indexes(&cur_tiers);

            for (workers, all) in [("one", false), ("all", true)] {
                let exec = executor(all);
                let time = TierTick {
                    tick: TICK,
                    dt: dt(),
                    day_clock: None,
                };
                let mut tier_pass = TierPass::default();
                let mut states = base_states.clone();
                let mut tier_counts = TierCounts::default();
                let tiers_ms = median_ms(|| {
                    states.clone_from(&base_states);
                    tier_counts = tier_pass
                        .update(&cfg, time, &self.pois, &inputs, &mut states, None, exec)
                        .expect("tiers");
                    black_box(&tier_counts);
                });

                let mut neighbour_pass = NeighbourPass::default();
                let mut nb_counts = TierCounts::default();
                let neighbours_ms = median_ms(|| {
                    nb_counts = TierCounts::default();
                    if self.three_d {
                        black_box(
                            neighbour_pass
                                .gather_3d_tiered(
                                    self.group,
                                    (&body_idx3, &[]),
                                    &self.members3,
                                    (&cur_tiers, &cfg, &mut nb_counts),
                                    exec,
                                )
                                .expect("nb3"),
                        );
                    } else {
                        black_box(
                            neighbour_pass
                                .gather_2d_tiered(
                                    self.group,
                                    (&body_idx2, &[]),
                                    &self.members2,
                                    (&cur_tiers, &cfg, &mut nb_counts),
                                    exec,
                                )
                                .expect("nb2"),
                        );
                    }
                });

                let (senses_ms, sense_counts, rays_cast) = self.time_senses(
                    &cfg,
                    &states,
                    &tier_pass,
                    &neighbour_pass,
                    mind.cadence,
                    exec,
                );
                let (scoring_ms, think_counts) = self.time_scoring(&cfg, &cur_tiers, &mind, exec);
                let (steering_ms, steer_counts, avoidance_ms, avoid_counts) = self
                    .time_steering_and_avoidance(&cfg, &cur_tiers, &states, &neighbour_pass, exec);

                let total_ms =
                    tiers_ms + neighbours_ms + senses_ms + scoring_ms + steering_ms + avoidance_ms;
                rows.push(json!({
                    "level": self.level,
                    "bodies": self.bodies,
                    "mode": mode_name,
                    "workers": workers,
                    "ms": {
                        "tiers": tiers_ms,
                        "neighbours": neighbours_ms,
                        "senses": senses_ms,
                        "scoring": scoring_ms,
                        "steering": steering_ms,
                        "avoidance": avoidance_ms,
                        "total": total_ms,
                    },
                    "characters_in_tier": tier_counts.characters,
                    "kernel_runs": {
                        "neighbours": nb_counts.neighbours,
                        "senses": sense_counts.senses,
                        "scoring": think_counts.think,
                        "steering": steer_counts.steering,
                        "avoidance": avoid_counts.avoidance,
                    },
                    "rays_cast": rays_cast,
                }));
            }
        }
    }
}

pub(crate) fn costs() -> String {
    let mut rows = Vec::new();
    let setup_3d = LevelSetup::new(
        "3d",
        2_000,
        400,
        [
            V::new(n(-60), N::ZERO, N::ZERO),
            V::new(n(60), N::ZERO, N::ZERO),
        ],
        64,
    );
    setup_3d.measure(&mut rows, (25, 55, 95));

    let setup_2d = LevelSetup::new(
        "2d",
        10_000,
        900,
        [
            V::new(n(-120), N::ZERO, N::ZERO),
            V::new(n(120), N::ZERO, N::ZERO),
        ],
        64,
    );
    setup_2d.measure(&mut rows, (40, 90, 160));
    json!(rows).to_string()
}
