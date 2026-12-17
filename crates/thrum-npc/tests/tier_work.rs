//! WP6.2: per-tier kernel work and counts, arithmetic itineraries (multi-stop with waits,
//! looping, none, adopted path), coarse dormant grid queries, waking places and events, and
//! scoring elapsed ticks across all four tiers.

use thrum_core::profile::{Number as N, Vector};
use thrum_npc::{
    AvoidRequest, AvoidSettings, AvoidancePass, Avoider, Cadence, Choice, Commitment, Curve,
    EdgeKind, EdgeList, Entity, Find, ForceDormant, Group, Intent, Itinerary, ItineraryCursor,
    ItineraryStop, ItineraryWait, Limits, Memory, MemoryConfig, Mind, NeighbourPass, Observer3d,
    OptionId, Owner, Pose, Scoring, SensePass, SenseState, SenseTarget3d, SenseWorld3d, Senses,
    Sight, Spot, SpotTag, Spots, ThinkCounter, Tier, TierConfig, TierCounts, TierEvent, TierInput,
    TierPass, TierState, WakeReason, evaluate_itinerary, keep_apart, seek, steer_tiered,
    step_itinerary_one_tick, think_tiered,
};
use thrum_sim3d::{Collider, ColliderIndex, FixedLevel, Shape, Vector3 as V};

use crate::support::{dt, executor, n, tt, v};

fn tier_cfg() -> TierConfig {
    TierConfig::new(n(10), n(25), n(50), n(2))
        .expect("cfg")
        .with_reduced(3, 2, 6)
        .expect("reduced")
        .with_far(5, 1, 10)
        .expect("far")
        .with_dormant(10, n(15))
        .expect("dormant")
}

fn build_tier_work_fixture() -> (
    Vec<V>,
    Spots,
    thrum_npc::SpotRef,
    [SenseTarget3d; 2],
    ColliderIndex,
) {
    let mut positions = vec![
        v(2, 0, 0),  // 0: Full
        v(18, 0, 0), // 1: Reduced
        v(38, 0, 0), // 2: Far
        v(90, 0, 0), // 3: Dormant
    ];
    for base in [v(2, 0, 0), v(18, 0, 0), v(38, 0, 0), v(90, 0, 0)] {
        for dx in [-2, -1, 1, 2] {
            positions.push(V::new(base.x + n(dx), N::ZERO, n(1)));
        }
    }
    let mut spots = Spots::new();
    let tag = SpotTag(1);
    spots
        .place(
            Owner::Piece(1),
            Pose::at(v(90, 0, 0)),
            &[Spot::at(v(0, 0, 0), tag)],
        )
        .expect("place spot");
    let dormant_spot = spots
        .find(&Find::nearest(Entity(3), tag, v(90, 0, 0), n(5)), |_| false)
        .expect("find")
        .spot;
    spots.claim(dormant_spot, Entity(3)).expect("claim");
    let targets = [
        SenseTarget3d {
            entity: Entity(100),
            position: v(4, 0, 0),
            layer: 1,
            visibility: N::ONE,
        },
        SenseTarget3d {
            entity: Entity(101),
            position: v(92, 0, 0),
            layer: 1,
            visibility: N::ONE,
        },
    ];
    let target_colliders: Vec<Collider> = targets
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
    let mut target_index = ColliderIndex::default();
    target_index.build(&target_colliders).expect("target index");
    (positions, spots, dormant_spot, targets, target_index)
}

fn build_active_body_index(positions: &[V], tiers: &[Tier]) -> ColliderIndex {
    let active_colliders: Vec<Collider> = positions
        .iter()
        .enumerate()
        .filter(|&(i, _)| tiers[i] != Tier::Dormant)
        .map(|(i, &p)| Collider {
            slot: u32::try_from(i).expect("u32"),
            shape: Shape::Sphere {
                center: p,
                radius: N::ONE,
            },
        })
        .collect();
    let mut body_index = ColliderIndex::default();
    body_index.build(&active_colliders).expect("body index");
    body_index
}

fn make_avoider(pos: V, vel: V, order: u32) -> Avoider {
    Avoider {
        position: Vector { x: pos.x, y: pos.z },
        velocity: Vector { x: vel.x, y: vel.z },
        radius: N::ONE,
        avoids: true,
        priority: 0,
        order,
        remaining: N::ZERO,
    }
}

fn steer_one(pos: V, tick: u64, neighbours: &[thrum_npc::Neighbour], positions: &[V]) -> Intent {
    let goal = V::new(
        pos.x + n(10) + n(i32::try_from(tick).expect("i32")),
        N::ZERO,
        N::ZERO,
    );
    let s_vel = seek(pos, goal, n(4));
    let sep = keep_apart(
        pos,
        neighbours.iter().map(|nb| positions[nb.slot as usize]),
        n(3),
        n(4),
    );
    let lim = Limits::new(n(4), n(8), N::ONE / n(2), dt()).expect("lim");
    Intent {
        velocity: lim.apply(V::ZERO, s_vel + sep),
        facing: v(1, 0, 0),
    }
}

fn make_observers<'a>(
    positions: &[V],
    choices: &[Choice],
    senses: &'a Senses,
    neighbour_pass: &'a NeighbourPass,
) -> Vec<Observer3d<'a>> {
    (0..positions.len())
        .map(|i| Observer3d {
            entity: Entity(u32::try_from(i).expect("u32")),
            position: positions[i],
            facing: v(1, 0, 0),
            look: None,
            number: choices[i].number,
            senses,
            neighbours: neighbour_pass.list(i),
        })
        .collect()
}

fn make_sense_world<'a>(
    tick: u64,
    think_cadence: Cadence,
    fixed: &'a FixedLevel,
    target_index: &'a ColliderIndex,
    targets: &'a [SenseTarget3d],
) -> SenseWorld3d<'a> {
    SenseWorld3d {
        tick,
        think_cadence,
        ray_allowance: 100,
        fixed,
        target_index,
        targets,
        observer_index: None,
        noises: &[],
        resolve_neighbour: None,
        custom_test: None,
    }
}

#[test]
fn each_tier_runs_only_its_table_and_counts_every_kernel() {
    let cfg = tier_cfg();
    let exec = executor(false);
    let (positions, spots, dormant_spot, targets, target_index) = build_tier_work_fixture();
    let count = positions.len();
    let mut states = vec![TierState::new(); count];
    let mut counter = ThinkCounter::default();
    let mut choices: Vec<Choice> = (0..count).map(|_| counter.join(0)).collect();
    let mut tier_pass = TierPass::default();
    let mut neighbour_pass = NeighbourPass::default();
    let mut sense_pass = SensePass::new();
    let mut sense_state = SenseState::new();
    let mut avoid_pass = AvoidancePass::default();
    let fixed = FixedLevel::assemble(&[]);
    let senses = Senses::new(MemoryConfig::new(8, 30))
        .with_sight(Sight::new(n(40), N::ZERO, 1, 1).expect("sight"));
    let mut memories = vec![Memory::new(); count];
    let mind = Mind {
        cadence: Cadence::every(1).expect("1"),
        commitment: Commitment {
            bonus: N::ZERO,
            stay: 0,
        },
        events: &["wake"],
    };
    let mut scoring = Scoring::default();
    let group = Group {
        radius: n(6),
        count: 4,
    };
    let edges = EdgeList::new(EdgeKind::Wall, vec![]);
    let avoid_settings = AvoidSettings::new(n(1), n(1), dt()).expect("avoid settings");
    let poi = [v(0, 0, 0)];

    let mut total_counts = TierCounts::default();
    let mut far_held_vel: Option<V> = None;
    let mut reduced_steer_ticks = Vec::new();
    let mut reduced_think_ticks = Vec::new();
    let mut far_steer_ticks = Vec::new();
    let mut total_rays_dormant_alone = 0_u64;

    for tick in 1..=15_u64 {
        let inputs: Vec<TierInput<'_>> = (0..count)
            .map(|i| TierInput {
                entity: Entity(u32::try_from(i).expect("u32")),
                position: positions[i],
                number: choices[i].number,
                remaining_path: &[],
                path_speed: N::ZERO,
            })
            .collect();
        let mut tick_counts = tier_pass
            .update(
                &cfg,
                tt(tick, None),
                &poi,
                &inputs,
                &mut states,
                Some(&mut choices),
                exec,
            )
            .expect("tiers");
        assert_eq!(
            [
                states[0].tier(),
                states[1].tier(),
                states[2].tier(),
                states[3].tier()
            ],
            [Tier::Full, Tier::Reduced, Tier::Far, Tier::Dormant]
        );
        let tiers: Vec<Tier> = states.iter().map(TierState::tier).collect();
        let body_index = build_active_body_index(&positions, &tiers);
        let members: Vec<(u32, V)> = positions
            .iter()
            .enumerate()
            .map(|(i, &p)| (u32::try_from(i).expect("u32"), p))
            .collect();
        neighbour_pass
            .gather_3d_tiered(
                group,
                (&body_index, &[]),
                &members,
                (&tiers, &cfg, &mut tick_counts),
                exec,
            )
            .expect("neighbours");
        assert_eq!(
            [
                neighbour_pass.list(0).len(),
                neighbour_pass.list(1).len(),
                neighbour_pass.list(2).len(),
                neighbour_pass.list(3).len(),
            ],
            [4, 2, 1, 0]
        );
        for i in 0..count {
            assert!(
                neighbour_pass
                    .list(i)
                    .iter()
                    .all(|nb| tiers[nb.slot as usize] != Tier::Dormant)
            );
        }

        // Senses (ray allowance 100).
        let observers = make_observers(&positions, &choices, &senses, &neighbour_pass);
        let world = make_sense_world(tick, mind.cadence, &fixed, &target_index, &targets);
        let mut choice_refs: Vec<Option<&mut Choice>> = choices.iter_mut().map(Some).collect();
        let mut wake_events = Vec::new();
        let sc = sense_pass
            .step_3d_tiered(
                &world,
                &mut sense_state,
                &observers,
                (&mut memories, &mut choice_refs),
                (&mut states, &cfg, tier_pass.dormant_grid(), tt(tick, None)),
                (&mut wake_events, &mut tick_counts),
                exec,
            )
            .expect("senses");
        // Dormant char 3 never sees target 101 right in front of it.
        assert_eq!(memories[3].percepts(), []);
        if states.iter().all(|s| s.tier() == Tier::Dormant) {
            total_rays_dormant_alone += sc.rays_cast;
        }

        // Think.
        for i in 0..count {
            let ran = think_tiered(
                Entity(u32::try_from(i).expect("u32")),
                &mut choices[i],
                (tiers[i], &cfg, &mut tick_counts),
                tick,
                &mind,
                (&mut scoring, None),
                |_view, s| {
                    let _ = s.score(OptionId(0)).by("base", N::ONE, Curve::plain());
                },
            );
            if i == 1 && ran {
                reduced_think_ticks.push(tick);
            }
        }

        // Steering.
        let mut requests = Vec::with_capacity(count);
        for i in 0..count {
            let prev_steer = tick_counts.steering[tiers[i].index()];
            let intent = steer_tiered(
                &mut states[i],
                &cfg,
                choices[i].number,
                tick,
                &mut tick_counts,
                || steer_one(positions[i], tick, neighbour_pass.list(i), &positions),
            );
            let ran_now = tick_counts.steering[tiers[i].index()] > prev_steer;
            if i == 1 && ran_now {
                reduced_steer_ticks.push(tick);
            }
            if i == 2 {
                if ran_now {
                    far_steer_ticks.push(tick);
                    far_held_vel = Some(intent.velocity);
                } else if let Some(held) = far_held_vel {
                    assert_eq!(
                        intent.velocity, held,
                        "Far wanted velocity must stay identical between intervals"
                    );
                }
            }
            requests.push(AvoidRequest {
                me: make_avoider(
                    positions[i],
                    intent.velocity,
                    u32::try_from(i).expect("u32"),
                ),
                wanted: Vector {
                    x: intent.velocity.x,
                    y: intent.velocity.z,
                },
                speed: n(4),
            });
        }

        // Avoidance.
        avoid_pass
            .solve_tiered(
                &requests,
                (&tiers, &cfg, &mut tick_counts),
                &neighbour_pass,
                |nb| make_avoider(positions[nb.slot as usize], V::ZERO, nb.slot),
                &edges,
                avoid_settings,
                exec,
            )
            .expect("avoidance");

        total_counts.add_assign(&tick_counts);
    }

    assert_tier_work_counts(
        &total_counts,
        total_rays_dormant_alone,
        &reduced_steer_ticks,
        &reduced_think_ticks,
        &far_steer_ticks,
        &spots,
        dormant_spot,
    );
}

fn assert_tier_work_counts(
    total_counts: &TierCounts,
    total_rays_dormant_alone: u64,
    reduced_steer_ticks: &[u64],
    reduced_think_ticks: &[u64],
    far_steer_ticks: &[u64],
    spots: &Spots,
    dormant_spot: thrum_npc::SpotRef,
) {
    assert_eq!(total_rays_dormant_alone, 0);
    // Full: steering & avoidance every tick (5 Full characters * 15 ticks = 75).
    assert_eq!(total_counts.steering[Tier::Full.index()], 5 * 15);
    assert_eq!(total_counts.avoidance[Tier::Full.index()], 5 * 15);
    // Reduced char 1 (number=1, interval=3) runs on ticks 1, 4, 7, 10, 13.
    assert_eq!(reduced_steer_ticks, [1, 4, 7, 10, 13]);
    assert_eq!(reduced_think_ticks, [1, 4, 7, 10, 13]);
    // Reduced senses run at interval 6 (fewer than Full's interval 1).
    assert!(total_counts.senses[Tier::Reduced.index()] < total_counts.senses[Tier::Full.index()]);
    // Far: avoidance NEVER runs; steering runs on interval 5 (char 2, number=2 -> ticks 2, 7, 12).
    assert_eq!(total_counts.avoidance[Tier::Far.index()], 0);
    assert_eq!(far_steer_ticks, [2, 7, 12]);
    // Dormant: zero kernel runs of any kind, and keeps its held spot!
    assert_eq!(total_counts.neighbours[Tier::Dormant.index()], 0);
    assert_eq!(total_counts.senses[Tier::Dormant.index()], 0);
    assert_eq!(total_counts.think[Tier::Dormant.index()], 0);
    assert_eq!(total_counts.steering[Tier::Dormant.index()], 0);
    assert_eq!(total_counts.avoidance[Tier::Dormant.index()], 0);
    assert_eq!(spots.holder(dormant_spot), Some(Entity(3)));
}

#[test]
fn dormant_itineraries_match_tick_by_tick_stepping() {
    let stops = vec![
        ItineraryStop::new(v(10, 0, 0)),
        ItineraryStop::with_wait(v(10, 0, 12), ItineraryWait::Ticks(15)),
        ItineraryStop::new(v(0, 0, 12)),
        ItineraryStop::with_wait(v(0, 0, 0), ItineraryWait::Ticks(20)),
    ];

    for looping in [false, true] {
        let it = Itinerary::new(stops.clone(), n(5), looping).expect("itinerary");
        let mut arith = ItineraryCursor::new(v(0, 0, 0), 0);
        let mut stepped = ItineraryCursor::new(v(0, 0, 0), 0);

        for tick in 1..=200_u64 {
            let p_step = step_itinerary_one_tick(&it, &mut stepped, tick, dt(), None);
            if tick % 17 == 0 || tick == 200 {
                let p_arith = evaluate_itinerary(&it, &mut arith, tick, dt(), None);
                let err = (p_arith - p_step).length();
                assert!(
                    err <= N::ONE / n(1000),
                    "looping={looping} tick={tick}: arith={p_arith:?} vs stepped={p_step:?} (err={err:?})"
                );
            }
        }
    }

    // Character with no itinerary keeps its place.
    let mut state = TierState::new();
    let kept = state.evaluate_place(100, dt(), None, v(7, 0, 9));
    assert_eq!(kept, v(7, 0, 9));
}

#[test]
fn falling_dormant_adopts_remaining_path_and_grid_and_waking_work() {
    let cfg = tier_cfg();
    let exec = executor(false);
    let mut pass = TierPass::default();

    // Start char 0 Full near POI with a remaining path.
    let mut states = vec![TierState::new(); 4];
    let path = [v(10, 0, 0), v(20, 0, 0)];
    let mut positions = [v(0, 0, 0), v(100, 0, 0), v(105, 0, 0), v(140, 0, 0)];
    let make_inputs = |positions: &[V; 4]| {
        [
            TierInput {
                entity: Entity(10),
                position: positions[0],
                number: 0,
                remaining_path: &path,
                path_speed: n(5),
            },
            TierInput {
                entity: Entity(30),
                position: positions[1],
                number: 1,
                remaining_path: &[],
                path_speed: N::ZERO,
            },
            TierInput {
                entity: Entity(20),
                position: positions[2],
                number: 2,
                remaining_path: &[],
                path_speed: N::ZERO,
            },
            TierInput {
                entity: Entity(40),
                position: positions[3],
                number: 3,
                remaining_path: &[],
                path_speed: N::ZERO,
            },
        ]
    };

    // Tick 1: POI at origin -> char 0 is Full, chars 1..3 are Dormant.
    pass.update(
        &cfg,
        tt(1, None),
        &[v(0, 0, 0)],
        &make_inputs(&positions),
        &mut states,
        None,
        exec,
    )
    .expect("t1");
    assert_eq!(states[0].tier(), Tier::Full);

    // Dormant grid query around (102, 0, 0) radius 10 returns Entity(20), Entity(30) in ascending
    // entity order, and excludes Entity(40) at 140.
    let mut found = Vec::new();
    pass.dormant_grid()
        .within_radius(v(102, 0, 0), n(10), &mut found);
    assert_eq!(found, vec![Entity(20), Entity(30)]);

    // Tick 2: POI moves away -> char 0 falls Dormant and adopts `path` as its itinerary.
    pass.update(
        &cfg,
        tt(2, None),
        &[v(500, 0, 0)],
        &make_inputs(&positions),
        &mut states,
        None,
        exec,
    )
    .expect("t2");
    assert_eq!(states[0].tier(), Tier::Dormant);
    assert!(states[0].has_itinerary());

    // Run dormant ticks 3..=21 (updating positions from dormant_places as the host does).
    for tick in 3..=21_u64 {
        pass.update(
            &cfg,
            tt(tick, None),
            &[v(500, 0, 0)],
            &make_inputs(&positions),
            &mut states,
            None,
            exec,
        )
        .expect("dormant step");
        for dp in pass.dormant_places() {
            if dp.character == Entity(10) {
                positions[0] = dp.place;
            }
        }
    }

    // Tick 22 (20 ticks later at speed 5, dt 0.1 -> 10 units): POI returns to wake char 0.
    pass.update(
        &cfg,
        tt(22, None),
        &[v(10, 0, 0)],
        &make_inputs(&positions),
        &mut states,
        None,
        exec,
    )
    .expect("t22");
    assert_eq!(states[0].tier(), Tier::Full);
    let woke = pass
        .events()
        .iter()
        .find_map(|e| match *e {
            TierEvent::Woke {
                character: Entity(10),
                place,
                reason,
                ..
            } => Some((place, reason)),
            _ => None,
        })
        .expect("char 0 woke event");
    assert_eq!(woke.1, WakeReason::PointOfInterest);
    assert!((woke.0 - v(10, 0, 0)).length() <= N::ONE / n(1000));
    positions[0] = woke.0;

    // Also test waking by limit ending (states[1] at 100) and by rule (states[2] forced dormant).
    states[1].make_dormant(ForceDormant::Tick(25));
    states[2].make_dormant(ForceDormant::Woken);
    let it1 = Itinerary::from_path(&[v(110, 0, 0)], n(5)).expect("it1");
    states[1].set_itinerary(it1, v(100, 0, 0), 22);
    pass.update(
        &cfg,
        tt(25, None),
        &[v(100, 0, 0)],
        &make_inputs(&positions),
        &mut states,
        None,
        exec,
    )
    .expect("t25");
    assert!(pass.events().iter().any(|e| matches!(
        e,
        TierEvent::Woke {
            character: Entity(30),
            reason: WakeReason::LimitEnded,
            ..
        }
    )));

    let it2 = Itinerary::from_path(&[v(120, 0, 0)], n(5)).expect("it2");
    states[2].set_itinerary(it2, v(105, 0, 0), 25);
    let rule_ev = states[2]
        .wake_now(
            Entity(20),
            WakeReason::Rule,
            tt(35, None),
            &cfg,
            v(105, 0, 0),
            None,
        )
        .expect("rule wake");
    match rule_ev {
        TierEvent::Woke {
            place,
            reason: WakeReason::Rule,
            ..
        } => {
            // 10 ticks at speed 5, dt 0.1 = 5 units from 105 -> 110.
            assert!((place - v(110, 0, 0)).length() <= N::ONE / n(1000));
        }
        other => panic!("unexpected event: {other:?}"),
    }
}

#[test]
fn scoring_elapsed_ticks_grows_need_equally_in_all_four_tiers() {
    let cfg = tier_cfg();
    let mind = Mind {
        cadence: Cadence::every(1).expect("1"),
        commitment: Commitment {
            bonus: N::ZERO,
            stay: 0,
        },
        events: &["wake"],
    };
    let rate = N::ONE / n(100);
    let mut needs = [N::ZERO; 4];
    let mut c = ThinkCounter::default();
    let mut choices = [c.join(0), c.join(0), c.join(0), c.join(0)];
    for ch in &mut choices {
        ch.number = 0;
    }
    let mut scoring = Scoring::default();
    let mut counts = TierCounts::default();

    // Run 60 ticks:
    // - 0: Full every tick
    // - 1: Reduced every 3 ticks
    // - 2: Far every 5 ticks
    // - 3: Dormant for ticks 1..59, wakes at tick 60 (marked think_now)
    for tick in 1..=60_u64 {
        let tiers = [
            Tier::Full,
            Tier::Reduced,
            Tier::Far,
            if tick < 60 { Tier::Dormant } else { Tier::Full },
        ];
        if tick == 60 {
            choices[3].think_now(0);
        }
        for i in 0..4 {
            think_tiered(
                Entity(u32::try_from(i).expect("u32")),
                &mut choices[i],
                (tiers[i], &cfg, &mut counts),
                tick,
                &mind,
                (&mut scoring, None),
                |view, s| {
                    needs[i] = needs[i] + rate * n(i32::try_from(view.elapsed).expect("i32"));
                    let _ = s.score(OptionId(0)).by("need", needs[i], Curve::plain());
                },
            );
        }
    }

    // All four reach 60 * 0.01 = 0.60 within float rounding.
    let expected = rate * n(60);
    for (i, &val) in needs.iter().enumerate() {
        assert!(
            (val - expected).abs() <= N::ONE / n(1000),
            "tier {i} need {val:?} != {expected:?}"
        );
    }
}

/// One character driven through [`TierPass`] the way a host drives it: it writes every Dormant
/// and waking place the pass gives back to the character's position.
struct OneCharacter {
    pass: TierPass,
    states: [TierState; 1],
    position: V,
}

impl OneCharacter {
    fn new(state: TierState, position: V) -> Self {
        Self {
            pass: TierPass::default(),
            states: [state],
            position,
        }
    }

    /// Step tick `tick` with one point of interest at `poi` and the host's `path`. Returns the
    /// place the pass gave this tick, if any.
    fn step(&mut self, tick: u64, poi: V, path: &[V]) -> Option<V> {
        let inputs = [TierInput {
            entity: Entity(7),
            position: self.position,
            number: 0,
            remaining_path: path,
            path_speed: if path.is_empty() { N::ZERO } else { n(5) },
        }];
        self.pass
            .update(
                &tier_cfg(),
                tt(tick, None),
                &[poi],
                &inputs,
                &mut self.states,
                None,
                executor(false),
            )
            .expect("tier pass");
        let place = self.pass.dormant_places().first().map(|dp| dp.place);
        if let Some(p) = place {
            self.position = p;
        }
        place
    }

    fn tier(&self) -> Tier {
        self.states[0].tier()
    }

    fn woke_place(&self) -> Option<V> {
        self.pass.events().iter().find_map(|e| match *e {
            TierEvent::Woke { place, .. } => Some(place),
            TierEvent::FellDormant { .. } => None,
        })
    }

    fn fell(&self) -> bool {
        self.pass
            .events()
            .iter()
            .any(|e| matches!(e, TierEvent::FellDormant { .. }))
    }
}

fn far_poi() -> V {
    v(500, 0, 0)
}

fn close(a: V, b: V) -> bool {
    (a - b).length() <= N::ONE / n(1000)
}

/// Re-anchor an independent tick-by-tick cursor at a new fall the way the item states it: the
/// spell starts from where the character is, heading for the stop it had not yet reached.
fn reanchor(it: &Itinerary, cursor: &mut ItineraryCursor, position: V, tick: u64) {
    if cursor.waiting && it.stops[cursor.stop as usize].place != position {
        cursor.waiting = false;
        cursor.wait_remaining = 0;
    }
    cursor.position = position;
    cursor.last_tick = tick;
}

#[test]
fn second_fall_restarts_a_game_itinerary_from_where_the_character_is() {
    let it = Itinerary::new(
        vec![
            ItineraryStop::new(v(10, 0, 0)),
            ItineraryStop::with_wait(v(10, 0, 12), ItineraryWait::Ticks(15)),
            ItineraryStop::new(v(0, 0, 12)),
            ItineraryStop::with_wait(v(0, 0, 0), ItineraryWait::Ticks(20)),
        ],
        n(5),
        true,
    )
    .expect("itinerary");
    let mut state = TierState::new();
    state.set_itinerary(it.clone(), v(0, 0, 0), 0);
    let mut ch = OneCharacter::new(state, v(0, 0, 0));
    // The independent account: the same itinerary stepped tick by tick while Dormant.
    let mut stepped = ItineraryCursor::new(v(0, 0, 0), 1);
    let mut checked = 0;

    // First spell: Dormant from tick 1, woken by a point of interest on tick 37.
    for tick in 1..=36_u64 {
        let place = ch.step(tick, far_poi(), &[]);
        assert_eq!(ch.tier(), Tier::Dormant);
        let expected = step_itinerary_one_tick(&it, &mut stepped, tick, dt(), None);
        if let Some(p) = place {
            assert!(close(p, expected), "tick {tick}: {p:?} vs {expected:?}");
            checked += 1;
        }
    }
    let expected = step_itinerary_one_tick(&it, &mut stepped, 37, dt(), None);
    ch.step(37, ch.position, &[]);
    assert_eq!(ch.tier(), Tier::Full);
    let woke = ch.woke_place().expect("first wake");
    assert!(close(woke, expected), "first wake {woke:?} vs {expected:?}");

    // Awake, the host walks it 30 units away along its own route, the point of interest beside it.
    for tick in 38..=87_u64 {
        ch.position = ch.position + V::new(n(6) / n(10), N::ZERO, N::ZERO);
        ch.step(tick, ch.position, &[]);
        assert_eq!(ch.tier(), Tier::Full);
    }
    let fell_at = ch.position;
    assert!((fell_at - woke).length() >= n(29));

    // Second fall on tick 88: the spell starts where it is now, never at the place it woke.
    ch.step(88, far_poi(), &[]);
    assert!(ch.fell());
    reanchor(&it, &mut stepped, fell_at, 88);
    let mut first_after = None;
    for tick in 89..=200_u64 {
        let place = ch.step(tick, far_poi(), &[]);
        let expected = step_itinerary_one_tick(&it, &mut stepped, tick, dt(), None);
        if let Some(p) = place {
            first_after.get_or_insert((tick, p));
            assert!(
                close(p, expected),
                "refall tick {tick}: {p:?} vs {expected:?}"
            );
            checked += 1;
        }
    }
    // No jump: the first place after the second fall is within the ticks walked since it fell.
    let (tick, p) = first_after.expect("an interval after the second fall");
    let walked = n(5) * dt() * N::from_i32(i32::try_from(tick - 88).expect("ticks"));
    assert!(
        (p - fell_at).length() <= walked + N::ONE / n(1000),
        "jumped from {fell_at:?} to {p:?} by tick {tick}"
    );

    // Woken again on tick 201 at the itinerary's place, stepped tick by tick.
    let expected = step_itinerary_one_tick(&it, &mut stepped, 201, dt(), None);
    ch.step(201, ch.position, &[]);
    let woke = ch.woke_place().expect("second wake");
    assert!(
        close(woke, expected),
        "second wake {woke:?} vs {expected:?}"
    );
    assert!(checked >= 14, "{checked} Dormant places checked");
}

#[test]
fn second_fall_adopts_the_hosts_current_route_and_drops_the_old_one() {
    let mut ch = OneCharacter::new(TierState::new(), v(0, 0, 0));
    ch.step(1, v(0, 0, 0), &[]);
    assert_eq!(ch.tier(), Tier::Full);

    // First fall on tick 2 with route A toward +z.
    let route_a = [v(0, 0, 10), v(0, 0, 30)];
    ch.step(2, far_poi(), &route_a);
    assert!(ch.fell());
    assert!(ch.states[0].itinerary_adopted());
    for tick in 3..=20_u64 {
        ch.step(tick, far_poi(), &[]);
    }
    ch.step(21, ch.position, &[]);
    assert_eq!(ch.tier(), Tier::Full);
    assert!(ch.woke_place().expect("woke").z > N::ZERO);
    // Awake, the adopted route is dropped: the host's path owns its movement.
    assert!(!ch.states[0].has_itinerary());

    // Awake, the host walks it to (6, 0, 4).
    for tick in 22..=40_u64 {
        ch.position = v(6, 0, 4);
        ch.step(tick, ch.position, &[]);
    }

    // Second fall on tick 41 with route B toward −z: it follows B from where it is.
    let route_b = [v(6, 0, -10), v(6, 0, -40)];
    ch.step(41, far_poi(), &route_b);
    assert!(ch.fell());
    let it_b = Itinerary::from_path(&route_b, n(5)).expect("route b");
    assert_eq!(ch.states[0].itinerary(), Some(&it_b));
    let mut stepped = ItineraryCursor::new(v(6, 0, 4), 41);
    let mut last_z = n(4);
    let mut checked = 0;
    for tick in 42..=80_u64 {
        let place = ch.step(tick, far_poi(), &[]);
        let expected = step_itinerary_one_tick(&it_b, &mut stepped, tick, dt(), None);
        if let Some(p) = place {
            assert!(close(p, expected), "tick {tick}: {p:?} vs {expected:?}");
            assert!(
                p.z < last_z,
                "tick {tick}: z {:?} did not fall from {last_z:?}",
                p.z
            );
            last_z = p.z;
            checked += 1;
        }
    }
    assert!(checked >= 3);
    let expected = step_itinerary_one_tick(&it_b, &mut stepped, 81, dt(), None);
    ch.step(81, ch.position, &[]);
    assert!(close(ch.woke_place().expect("woke b"), expected));

    // Third fall with no route: it has no itinerary and keeps its place.
    ch.step(82, ch.position, &[]);
    let kept = ch.position;
    ch.step(83, far_poi(), &[]);
    assert!(ch.fell());
    assert!(!ch.states[0].has_itinerary());
    for tick in 84..=120_u64 {
        assert_eq!(ch.step(tick, far_poi(), &[]), None);
    }
    ch.step(121, kept, &[]);
    assert_eq!(ch.woke_place(), Some(kept));
}
