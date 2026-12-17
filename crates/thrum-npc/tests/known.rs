//! WP12.1: known targets — candidates about percepts, go-to and pursue failing as lost on arrival
//! when unseen, place-only percepts succeeding, candidate identity across renewal/place-only/despawn
//! and fresh percepts, forgotten percepts ending routines as lost (including when think runs before
//! act), held choices without routines, and moving point candidates.

use thrum_core::profile::Number as N;
use thrum_npc::{
    About, ActInput, ActOutbox, ActState, Cadence, CharacterWants, Choice, ClaimTarget, Commitment,
    Cursor, Empty, Ending, Entity, FailReason, GoTarget, Memory, MemoryConfig, Mind, Observer3d,
    OptionId, Owner, PerceptNote, Pose, Reason, RouteStatus, Routine, RoutineId, RoutineSet,
    Scoring, SenseKind, SensePass, SenseState, SenseTarget3d, SenseWorld3d, Senses, Sight, Spot,
    SpotTag, Spots, Step, StepKind, ThinkCounter, Wake, Want, Why, act_character, settle_act_pass,
    think_with_routine, think_with_routine_and_memory,
};
use thrum_sim3d::{
    Collider, ColliderIndex, FixedLevel, PieceBuilder, Shape as Shape3d, Vector3 as V,
};

use crate::support::{dt, executor, n, v};

const WALL_LAYER: u64 = 1 << 0;
const WALKER_LAYER: u64 = 1 << 1;

const OPT_CHASE: OptionId = OptionId(0);
const OPT_IDLE: OptionId = OptionId(1);
const OPT_HOLD_SPOT: OptionId = OptionId(2);
const OPT_SEARCH: OptionId = OptionId(3);

fn wall_level() -> FixedLevel {
    // Wall centred at (0, 1, 5) spanning x in [-4, 4], z in [4.5, 5.5].
    let piece = PieceBuilder::default()
        .solid_box(
            0,
            v(0, 1, 5),
            [
                V::new(n(4), N::ZERO, N::ZERO),
                V::new(N::ZERO, n(2), N::ZERO),
                V::new(N::ZERO, N::ZERO, N::ONE / n(2)),
            ],
        )
        .expect("wall");
    FixedLevel::assemble(&[piece])
}

fn index_targets(targets: &[SenseTarget3d]) -> ColliderIndex {
    let colliders: Vec<Collider> = targets
        .iter()
        .enumerate()
        .map(|(i, t)| Collider {
            slot: u32::try_from(i).expect("slot"),
            shape: Shape3d::Sphere {
                center: t.position,
                radius: N::ONE / n(2),
            },
        })
        .collect();
    let mut idx = ColliderIndex::default();
    idx.build(&colliders).expect("target index");
    idx
}

fn watcher_senses(capacity: usize, lifetime: u64) -> Senses {
    let sight = Sight::new(n(25), N::ZERO, WALKER_LAYER, WALL_LAYER).expect("sight");
    Senses::new(MemoryConfig::new(capacity, lifetime)).with_sight(sight)
}

fn step_sense_one(
    pass: &mut SensePass,
    state: &mut SenseState,
    fixed: &FixedLevel,
    tick: u64,
    watcher_pos: V,
    watcher_facing: V,
    senses: &Senses,
    walker: SenseTarget3d,
    memory: &mut Memory,
    choice: Option<&mut Choice>,
) {
    let targets = [walker];
    let target_index = index_targets(&targets);
    let observers = [Observer3d {
        entity: Entity(0),
        position: watcher_pos,
        facing: watcher_facing,
        look: None,
        number: 0,
        senses,
        neighbours: &[],
    }];
    let world = SenseWorld3d {
        tick,
        think_cadence: Cadence::every(1).expect("cadence"),
        ray_allowance: 8,
        fixed,
        target_index: &target_index,
        targets: &targets,
        observer_index: None,
        noises: &[],
        resolve_neighbour: None,
        custom_test: None,
    };
    let mut memories = [std::mem::take(memory)];
    let mut choices = match choice {
        Some(ch) => vec![Some(ch)],
        None => vec![],
    };
    pass.step_3d(
        &world,
        state,
        &observers,
        &mut memories,
        &mut choices,
        executor(false),
    )
    .expect("sense pass");
    *memory = std::mem::take(&mut memories[0]);
}

fn steering_target(wants: &CharacterWants) -> Option<V> {
    match wants.steering().map(|s| s.want) {
        Some(Want::Seek(p)) => Some(p),
        Some(Want::Pursue { quarry, .. }) => Some(quarry.position),
        _ => None,
    }
}

fn make_chase_routines(use_pursue: bool) -> RoutineSet<(), (), Empty, Empty, ()> {
    let step = if use_pursue {
        Step::new(
            "pursue target",
            StepKind::Pursue {
                target: GoTarget::About,
                arrival: N::ONE,
                horizon: N::ONE / n(2),
                pace: None,
                filter: None,
                succeed_when_gone: false,
            },
        )
    } else {
        Step::new(
            "go to target",
            StepKind::GoTo {
                target: GoTarget::About,
                arrival: N::ONE,
                pace: None,
                filter: None,
                succeed_when_gone: false,
            },
        )
    };
    let mut set = RoutineSet::new();
    set.declare(Routine::for_option(
        OPT_CHASE,
        "chase",
        vec![
            step,
            Step::new(
                "after arrival",
                StepKind::Wait {
                    duration: thrum_npc::Arg::Value(3),
                },
            ),
        ],
    ))
    .expect("chase routine");
    set.declare(Routine::for_option(
        OPT_IDLE,
        "idle",
        vec![Step::new(
            "wait",
            StepKind::Wait {
                duration: thrum_npc::Arg::Value(100),
            },
        )],
    ))
    .expect("idle routine");
    set
}

fn act_one(
    routines: &RoutineSet<(), (), Empty, Empty, ()>,
    character: Entity,
    position: V,
    tick: u64,
    spots: &Spots,
    walker: Entity,
    walker_pos: V,
    cursor: &mut Cursor<Empty, Empty>,
    wants: &mut CharacterWants,
    choice: &mut Choice,
    memory: &mut Memory,
    outbox: &mut ActOutbox<()>,
) {
    outbox.clear();
    let lookup = |e: Entity| (e == walker).then_some(walker_pos);
    let input = ActInput {
        character,
        position,
        tick,
        dt: dt(),
        seed: 1,
        route_status: RouteStatus::None,
        spots,
        world: &(),
        entity_place: &lookup,
    };
    act_character(
        routines,
        &input,
        &mut ActState::new(cursor, wants, &mut (), outbox)
            .with_choice(choice)
            .with_memory(memory),
    );
}

#[test]
fn known_target_go_to_and_pursue_follow_percept_and_fail_lost_at_last_seen() {
    for use_pursue in [false, true] {
        let fixed = wall_level();
        let senses = watcher_senses(8, 100);
        let routines = make_chase_routines(use_pursue);
        let mind = Mind {
            cadence: Cadence::every(1).expect("cadence"),
            commitment: Commitment {
                bonus: N::ZERO,
                stay: 0,
            },
            events: &[],
        };
        let mut pass = SensePass::new();
        let mut sense_state = SenseState::new();
        let mut memory = Memory::new();
        let mut counter = ThinkCounter::default();
        let mut choice = counter.join(0);
        let mut cursor = Cursor::<Empty, Empty>::new();
        let mut wants = CharacterWants::default();
        let mut scoring = Scoring::default();
        let spots = Spots::new();
        let walker = Entity(10);

        let mut watcher_pos = v(0, 1, 0);
        let mut walker_pos = v(0, 1, 3);
        step_sense_one(
            &mut pass,
            &mut sense_state,
            &fixed,
            1,
            watcher_pos,
            v(0, 0, 1),
            &senses,
            SenseTarget3d {
                entity: walker,
                position: walker_pos,
                layer: WALKER_LAYER,
                visibility: N::ONE,
            },
            &mut memory,
            Some(&mut choice),
        );
        let percept = *memory.of(walker).expect("walker seen at tick 1");
        assert_eq!(percept.place, walker_pos);
        assert!(percept.sensed);

        let score_known = |choice: &mut Choice,
                           cursor: &mut Cursor<Empty, Empty>,
                           memory: &Memory,
                           scoring: &mut Scoring,
                           tick: u64| {
            let mut seen_failure = None;
            think_with_routine_and_memory(
                Entity(0),
                &routines,
                (choice, cursor),
                (None, Some(memory)),
                tick,
                &mind,
                scoring,
                |view, s| {
                    seen_failure = view.last_failure;
                    if let Some(p) = memory.of(walker) {
                        let _ = s.score(OPT_CHASE).about(About::from_percept(p));
                    }
                },
                None,
            );
            seen_failure
        };

        assert!(score_known(&mut choice, &mut cursor, &memory, &mut scoring, 1).is_none());
        let mut outbox = ActOutbox::default();
        act_one(
            &routines,
            Entity(0),
            watcher_pos,
            1,
            &spots,
            walker,
            walker_pos,
            &mut cursor,
            &mut wants,
            &mut choice,
            &mut memory,
            &mut outbox,
        );
        assert_eq!(steering_target(&wants), Some(v(0, 1, 3)));

        walker_pos = v(1, 1, 4);
        step_sense_one(
            &mut pass,
            &mut sense_state,
            &fixed,
            2,
            watcher_pos,
            v(0, 0, 1),
            &senses,
            SenseTarget3d {
                entity: walker,
                position: walker_pos,
                layer: WALKER_LAYER,
                visibility: N::ONE,
            },
            &mut memory,
            Some(&mut choice),
        );
        let last_seen = walker_pos;
        assert_eq!(memory.of(walker).expect("seen").place, last_seen);
        act_one(
            &routines,
            Entity(0),
            watcher_pos,
            2,
            &spots,
            walker,
            walker_pos,
            &mut cursor,
            &mut wants,
            &mut choice,
            &mut memory,
            &mut outbox,
        );
        assert_eq!(steering_target(&wants), Some(last_seen));

        for (tick, true_pos) in [(3, v(1, 1, 8)), (4, v(3, 1, 10))] {
            walker_pos = true_pos;
            watcher_pos = v(0, 1, 2);
            step_sense_one(
                &mut pass,
                &mut sense_state,
                &fixed,
                tick,
                watcher_pos,
                v(0, 0, 1),
                &senses,
                SenseTarget3d {
                    entity: walker,
                    position: walker_pos,
                    layer: WALKER_LAYER,
                    visibility: N::ONE,
                },
                &mut memory,
                Some(&mut choice),
            );
            let p = memory.of(walker).expect("remembered");
            assert_eq!(p.place, last_seen);
            assert!(!p.sensed);
            act_one(
                &routines,
                Entity(0),
                watcher_pos,
                tick,
                &spots,
                walker,
                walker_pos,
                &mut cursor,
                &mut wants,
                &mut choice,
                &mut memory,
                &mut outbox,
            );
            assert_eq!(steering_target(&wants), Some(last_seen));
            assert_ne!(steering_target(&wants), Some(walker_pos));
        }

        watcher_pos = last_seen;
        act_one(
            &routines,
            Entity(0),
            watcher_pos,
            5,
            &spots,
            walker,
            walker_pos,
            &mut cursor,
            &mut wants,
            &mut choice,
            &mut memory,
            &mut outbox,
        );
        assert!(!cursor.is_running(), "routine ended on lost arrival");
        assert_eq!(choice.wake, Some(Wake::Done));
        assert_eq!(outbox.ended.len(), 1);
        assert_eq!(outbox.ended[0].ending, Ending::Failed(FailReason::Lost));
        let failure = cursor.last_failure.expect("failure recorded");
        assert_eq!(failure.option, OPT_CHASE);
        assert_eq!(failure.reason, Some(FailReason::Lost));
        assert_eq!(
            routines.step_name(failure.step_index),
            if use_pursue {
                "pursue target"
            } else {
                "go to target"
            }
        );

        let told = score_known(&mut choice, &mut cursor, &memory, &mut scoring, 6);
        assert_eq!(told, Some(failure));
    }
}

#[test]
fn known_target_re_seen_before_arrival_carries_on_and_entity_target_uses_true_place() {
    let fixed = wall_level();
    let senses = watcher_senses(8, 100);
    let routines = make_chase_routines(true);
    let mind = Mind {
        cadence: Cadence::every(1).expect("cadence"),
        commitment: Commitment {
            bonus: N::ZERO,
            stay: 0,
        },
        events: &[],
    };
    let mut pass = SensePass::new();
    let mut sense_state = SenseState::new();
    let mut memory = Memory::new();
    let mut counter = ThinkCounter::default();
    let mut choice = counter.join(0);
    let mut cursor = Cursor::<Empty, Empty>::new();
    let mut wants = CharacterWants::default();
    let mut scoring = Scoring::default();
    let spots = Spots::new();
    let walker = Entity(10);

    // Tick 1: see walker at (0, 1, 3).
    let mut walker_pos = v(0, 1, 3);
    step_sense_one(
        &mut pass,
        &mut sense_state,
        &fixed,
        1,
        v(0, 1, 0),
        v(0, 0, 1),
        &senses,
        SenseTarget3d {
            entity: walker,
            position: walker_pos,
            layer: WALKER_LAYER,
            visibility: N::ONE,
        },
        &mut memory,
        Some(&mut choice),
    );
    think_with_routine_and_memory(
        Entity(0),
        &routines,
        (&mut choice, &mut cursor),
        (None, Some(&memory)),
        1,
        &mind,
        &mut scoring,
        |_, s| {
            let p = memory.of(walker).expect("seen");
            let _ = s.score(OPT_CHASE).about(About::from_percept(p));
        },
        None,
    );
    let mut outbox = ActOutbox::default();
    {
        let lookup = |e: Entity| (e == walker).then_some(walker_pos);
        let input = ActInput {
            character: Entity(0),
            position: v(0, 1, 0),
            tick: 1,
            dt: dt(),
            seed: 1,
            route_status: RouteStatus::None,
            spots: &spots,
            world: &(),
            entity_place: &lookup,
        };
        act_character(
            &routines,
            &input,
            &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
                .with_choice(&mut choice)
                .with_memory(&mut memory),
        );
    }

    // Tick 2: walker hides behind wall.
    walker_pos = v(0, 1, 9);
    step_sense_one(
        &mut pass,
        &mut sense_state,
        &fixed,
        2,
        v(0, 1, 1),
        v(0, 0, 1),
        &senses,
        SenseTarget3d {
            entity: walker,
            position: walker_pos,
            layer: WALKER_LAYER,
            visibility: N::ONE,
        },
        &mut memory,
        Some(&mut choice),
    );
    // Tick 3: walker re-appears in view at (2, 1, 4) before arrival -> step carries on to renewed place.
    walker_pos = v(2, 1, 4);
    step_sense_one(
        &mut pass,
        &mut sense_state,
        &fixed,
        3,
        v(0, 1, 1),
        v(0, 0, 1),
        &senses,
        SenseTarget3d {
            entity: walker,
            position: walker_pos,
            layer: WALKER_LAYER,
            visibility: N::ONE,
        },
        &mut memory,
        Some(&mut choice),
    );
    outbox.clear();
    {
        let lookup = |e: Entity| (e == walker).then_some(walker_pos);
        let input = ActInput {
            character: Entity(0),
            position: v(0, 1, 1),
            tick: 3,
            dt: dt(),
            seed: 1,
            route_status: RouteStatus::None,
            spots: &spots,
            world: &(),
            entity_place: &lookup,
        };
        act_character(
            &routines,
            &input,
            &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
                .with_choice(&mut choice)
                .with_memory(&mut memory),
        );
    }
    assert!(cursor.is_running());
    assert_eq!(steering_target(&wants), Some(v(2, 1, 4)));

    // Same option scored about About::Entity(walker) sets steering target at true place behind wall.
    let mut choice_e = counter.join(0);
    let mut cursor_e = Cursor::<Empty, Empty>::new();
    let mut wants_e = CharacterWants::default();
    walker_pos = v(0, 1, 12); // behind wall
    think_with_routine(
        Entity(1),
        (&mut choice_e, &mut cursor_e),
        4,
        &mind,
        &mut scoring,
        |_, s| {
            let _ = s.score(OPT_CHASE).about(About::Entity(walker));
        },
        None,
    );
    let lookup = |e: Entity| (e == walker).then_some(walker_pos);
    let input_e = ActInput {
        character: Entity(1),
        position: v(0, 1, 0),
        tick: 4,
        dt: dt(),
        seed: 1,
        route_status: RouteStatus::None,
        spots: &spots,
        world: &(),
        entity_place: &lookup,
    };
    outbox.clear();
    act_character(
        &routines,
        &input_e,
        &mut ActState::new(&mut cursor_e, &mut wants_e, &mut (), &mut outbox)
            .with_choice(&mut choice_e),
    );
    assert_eq!(steering_target(&wants_e), Some(v(0, 1, 12)));
}

#[test]
fn place_only_percept_go_to_and_pursue_succeed_on_arrival() {
    for use_pursue in [false, true] {
        let routines = make_chase_routines(use_pursue);
        let config = MemoryConfig::new(8, 100);
        let mut memory = Memory::new();
        let place = v(5, 0, 0);
        let id = memory
            .note(
                PerceptNote {
                    subject: None,
                    place,
                    tick: 1,
                    sense: SenseKind::Noise(1),
                    strength: N::ONE,
                    think_now: None,
                },
                &config,
                None,
            )
            .expect("place percept");

        let mut counter = ThinkCounter::default();
        let mut choice = counter.join(0);
        let mut cursor = Cursor::<Empty, Empty>::new();
        let mut wants = CharacterWants::default();
        let mut scoring = Scoring::default();
        let spots = Spots::new();
        let mind = Mind {
            cadence: Cadence::every(1).expect("cadence"),
            commitment: Commitment {
                bonus: N::ZERO,
                stay: 0,
            },
            events: &[],
        };
        think_with_routine_and_memory(
            Entity(0),
            &routines,
            (&mut choice, &mut cursor),
            (None, Some(&memory)),
            1,
            &mind,
            &mut scoring,
            |_, s| {
                let _ = s.score(OPT_CHASE).about(About::percept(id, place));
            },
            None,
        );
        let lookup = |_: Entity| None;
        let mut outbox = ActOutbox::default();
        // Tick 1: away from place -> heads for place.
        let input = ActInput {
            character: Entity(0),
            position: v(0, 0, 0),
            tick: 1,
            dt: dt(),
            seed: 1,
            route_status: RouteStatus::None,
            spots: &spots,
            world: &(),
            entity_place: &lookup,
        };
        act_character(
            &routines,
            &input,
            &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
                .with_choice(&mut choice)
                .with_memory(&mut memory),
        );
        assert_eq!(steering_target(&wants), Some(place));

        // Tick 2: arrives at place -> step succeeds and routine advances to step 1 ("after arrival").
        let input = ActInput {
            position: place,
            tick: 2,
            ..input
        };
        outbox.clear();
        act_character(
            &routines,
            &input,
            &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
                .with_choice(&mut choice)
                .with_memory(&mut memory),
        );
        assert!(cursor.is_running());
        assert_eq!(cursor.active.as_ref().unwrap().frames[0].step_slot, 1);
        assert_eq!(outbox.ended.len(), 0);
    }
}

#[test]
fn same_candidate_identity_across_renewal_place_only_despawn_and_fresh_percept() {
    let routines = make_chase_routines(false);
    let config = MemoryConfig::new(8, 100);
    let mind = Mind {
        cadence: Cadence::every(1).expect("cadence"),
        commitment: Commitment {
            bonus: N::ONE / n(2),
            stay: 5,
        },
        events: &[],
    };
    let spots = Spots::new();
    let walker = Entity(10);

    // Case 1 & 3: percept of walker renewed, then walker despawns -> still same candidate, cursor
    // carries on without restarting, and step succeeds on arriving at kept place!
    let mut memory = Memory::new();
    let id1 = memory
        .note(
            PerceptNote {
                subject: Some(walker),
                place: v(5, 0, 0),
                tick: 1,
                sense: SenseKind::Sight,
                strength: N::ONE,
                think_now: None,
            },
            &config,
            None,
        )
        .expect("id1");
    let mut counter = ThinkCounter::default();
    let mut choice = counter.join(0);
    let mut cursor = Cursor::<Empty, Empty>::new();
    let mut wants = CharacterWants::default();
    let mut scoring = Scoring::default();
    let mut why = Why::default();

    think_with_routine_and_memory(
        Entity(0),
        &routines,
        (&mut choice, &mut cursor),
        (None, Some(&memory)),
        1,
        &mind,
        &mut scoring,
        |_, s| {
            let p = memory.by_id(id1).unwrap();
            let _ = s.score(OPT_CHASE).about(About::from_percept(p)).by(
                "s",
                N::ONE / n(2),
                thrum_npc::Curve::plain(),
            );
        },
        Some(&mut why),
    );
    let lookup = |_: Entity| None;
    let mut outbox = ActOutbox::default();
    let input = ActInput {
        character: Entity(0),
        position: v(0, 0, 0),
        tick: 1,
        dt: dt(),
        seed: 1,
        route_status: RouteStatus::None,
        spots: &spots,
        world: &(),
        entity_place: &lookup,
    };
    act_character(
        &routines,
        &input,
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
            .with_choice(&mut choice)
            .with_memory(&mut memory),
    );
    assert_eq!(cursor.active.as_ref().unwrap().started_tick, 1);

    // Renew percept at a new place (6, 0, 0) on tick 2; idle scores higher but minimum stay holds.
    let id_renewed = memory
        .note(
            PerceptNote {
                subject: Some(walker),
                place: v(6, 0, 0),
                tick: 2,
                sense: SenseKind::Sight,
                strength: N::ONE,
                think_now: None,
            },
            &config,
            Some(&mut choice),
        )
        .expect("renewed");
    assert_eq!(id_renewed, id1);
    think_with_routine_and_memory(
        Entity(0),
        &routines,
        (&mut choice, &mut cursor),
        (None, Some(&memory)),
        2,
        &mind,
        &mut scoring,
        |_, s| {
            let p = memory.by_id(id1).unwrap();
            let _ = s.score(OPT_CHASE).about(About::from_percept(p)).by(
                "s",
                N::ONE / n(2),
                thrum_npc::Curve::plain(),
            );
            let _ = s.score(OPT_IDLE).by("s", N::ONE, thrum_npc::Curve::plain());
        },
        Some(&mut why),
    );
    assert_eq!(why.reason, Some(Reason::Stay));
    assert!(!choice.changed);

    // Tick 7 (past stay of 5): walker despawns between scorings; bonus still keeps candidate!
    memory.on_despawn(walker);
    assert!(memory.by_id(id1).unwrap().subject.is_none());
    think_with_routine_and_memory(
        Entity(0),
        &routines,
        (&mut choice, &mut cursor),
        (None, Some(&memory)),
        7,
        &mind,
        &mut scoring,
        |_, s| {
            let p = memory.by_id(id1).unwrap();
            let _ = s.score(OPT_CHASE).about(About::from_percept(p)).by(
                "s",
                N::ONE / n(2),
                thrum_npc::Curve::plain(),
            );
            let _ = s
                .score(OPT_IDLE)
                .by("s", n(3) / n(4), thrum_npc::Curve::plain());
        },
        Some(&mut why),
    );
    assert_eq!(why.reason, Some(Reason::Bonus));
    assert!(!choice.changed);

    // Act at tick 7: routine did not restart, still heads for kept place (6, 0, 0).
    outbox.clear();
    act_character(
        &routines,
        &ActInput { tick: 7, ..input },
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
            .with_choice(&mut choice)
            .with_memory(&mut memory),
    );
    assert_eq!(cursor.active.as_ref().unwrap().started_tick, 1);
    assert_eq!(steering_target(&wants), Some(v(6, 0, 0)));

    // Arrive at (6, 0, 0) on tick 8: succeeds (because subject is None after despawn) and enters step 1.
    outbox.clear();
    act_character(
        &routines,
        &ActInput {
            position: v(6, 0, 0),
            tick: 8,
            ..input
        },
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
            .with_choice(&mut choice)
            .with_memory(&mut memory),
    );
    assert_eq!(cursor.active.as_ref().unwrap().frames[0].step_slot, 1);

    check_place_only_and_fresh_percept(
        &routines,
        &config,
        &mind,
        &mut counter,
        &mut scoring,
        walker,
    );
}

fn check_place_only_and_fresh_percept(
    routines: &RoutineSet<(), (), Empty, Empty, ()>,
    config: &MemoryConfig,
    mind: &Mind<'_>,
    counter: &mut ThinkCounter,
    scoring: &mut Scoring,
    walker: Entity,
) {
    let mut why = Why::default();
    let mut mem_place = Memory::new();
    let pid = mem_place
        .note(
            PerceptNote {
                subject: None,
                place: v(8, 0, 0),
                tick: 1,
                sense: SenseKind::Noise(1),
                strength: N::ONE,
                think_now: None,
            },
            config,
            None,
        )
        .expect("place percept");
    let mut ch_p = counter.join(0);
    let mut cur_p = Cursor::<Empty, Empty>::new();
    think_with_routine_and_memory(
        Entity(2),
        routines,
        (&mut ch_p, &mut cur_p),
        (None, Some(&mem_place)),
        1,
        mind,
        scoring,
        |_, s| {
            let p = mem_place.by_id(pid).expect("held");
            let _ = s.score(OPT_CHASE).about(About::from_percept(p)).by(
                "s",
                N::ONE / n(2),
                thrum_npc::Curve::plain(),
            );
        },
        None,
    );
    think_with_routine_and_memory(
        Entity(2),
        routines,
        (&mut ch_p, &mut cur_p),
        (None, Some(&mem_place)),
        2,
        mind,
        scoring,
        |_, s| {
            let p = mem_place.by_id(pid).expect("held");
            let _ = s.score(OPT_CHASE).about(About::from_percept(p)).by(
                "s",
                N::ONE / n(2),
                thrum_npc::Curve::plain(),
            );
            let _ = s.score(OPT_IDLE).by("s", N::ONE, thrum_npc::Curve::plain());
        },
        Some(&mut why),
    );
    assert_eq!(why.reason, Some(Reason::Stay));
    assert!(!ch_p.changed);

    let mut mem_fresh = Memory::new();
    let id_a = mem_fresh
        .note(
            PerceptNote {
                subject: Some(walker),
                place: v(5, 0, 0),
                tick: 1,
                sense: SenseKind::Sight,
                strength: N::ONE,
                think_now: None,
            },
            config,
            None,
        )
        .expect("first percept");
    let mut ch_f = counter.join(0);
    let mut cur_f = Cursor::<Empty, Empty>::new();
    think_with_routine_and_memory(
        Entity(3),
        routines,
        (&mut ch_f, &mut cur_f),
        (None, Some(&mem_fresh)),
        1,
        mind,
        scoring,
        |_, s| {
            let p = mem_fresh.by_id(id_a).expect("first");
            let _ = s.score(OPT_CHASE).about(About::from_percept(p)).by(
                "s",
                N::ONE / n(2),
                thrum_npc::Curve::plain(),
            );
        },
        None,
    );
    mem_fresh.forget_subject(walker);
    let id_b = mem_fresh
        .note(
            PerceptNote {
                subject: Some(walker),
                place: v(5, 0, 0),
                tick: 2,
                sense: SenseKind::Sight,
                strength: N::ONE,
                think_now: None,
            },
            config,
            None,
        )
        .expect("fresh percept");
    assert_ne!(id_a, id_b);
    assert!(!About::percept(id_a, v(5, 0, 0)).same(&About::percept(id_b, v(5, 0, 0))));
    think_with_routine_and_memory(
        Entity(3),
        routines,
        (&mut ch_f, &mut cur_f),
        (None, Some(&mem_fresh)),
        2,
        mind,
        scoring,
        |_, s| {
            let p = mem_fresh.by_id(id_b).expect("fresh");
            let _ = s.score(OPT_CHASE).about(About::from_percept(p)).by(
                "s",
                N::ONE / n(2),
                thrum_npc::Curve::plain(),
            );
        },
        Some(&mut why),
    );
    assert!(ch_f.changed, "fresh percept is a new candidate");
}

fn make_spot_watch_routines() -> RoutineSet<(), (), Empty, Empty, ()> {
    let mut set = RoutineSet::<(), (), Empty, Empty, ()>::new();
    set.declare(Routine::for_option(
        OPT_HOLD_SPOT,
        "watch from spot",
        vec![
            Step::new(
                "claim watch spot",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: thrum_npc::Arg::Value(SpotTag::bit(0)),
                        radius: n(10),
                        least: N::ZERO,
                        owner: None,
                        refuse: None,
                    },
                    keep: false,
                },
            ),
            Step::new(
                "watch target",
                StepKind::Wait {
                    duration: thrum_npc::Arg::Value(50),
                },
            ),
        ],
    ))
    .expect("watch routine");
    set.declare(Routine::for_option(
        OPT_SEARCH,
        "search",
        vec![Step::new(
            "search wait",
            StepKind::Wait {
                duration: thrum_npc::Arg::Value(10),
            },
        )],
    ))
    .expect("search routine");
    set
}

#[test]
fn forgotten_percept_ends_routine_as_lost_in_all_three_ways_and_with_think_before_act() {
    #[derive(Clone, Copy)]
    enum ForgetWay {
        AgeOut,
        Evict,
        RuleForget,
    }

    let set = make_spot_watch_routines();
    for way in [ForgetWay::AgeOut, ForgetWay::Evict, ForgetWay::RuleForget] {
        for think_before_act in [false, true] {
            let mut spots = Spots::new();
            spots
                .place(
                    Owner::Piece(1),
                    Pose::at(v(0, 0, 0)),
                    &[Spot::at(V::ZERO, SpotTag::bit(0))],
                )
                .expect("spot");
            assert_eq!(spots.held_by(Entity(0)).count(), 0);

            let config = MemoryConfig::new(1, 5);
            let mut memory = Memory::new();
            let walker = Entity(10);
            let pid = memory
                .note(
                    PerceptNote {
                        subject: Some(walker),
                        place: v(4, 0, 0),
                        tick: 1,
                        sense: SenseKind::Sight,
                        strength: N::ONE,
                        think_now: None,
                    },
                    &config,
                    None,
                )
                .expect("percept");

            let mind = Mind {
                cadence: Cadence::every(1).expect("cadence"),
                commitment: Commitment {
                    bonus: N::ONE / n(2),
                    stay: 20,
                },
                events: &[],
            };
            let mut counter = ThinkCounter::default();
            let mut choice = counter.join(0);
            let mut cursor = Cursor::<Empty, Empty>::new();
            let mut wants = CharacterWants::default();
            let mut scoring = Scoring::default();
            let lookup = |_: Entity| None;

            // Tick 1: choose OPT_HOLD_SPOT about percept, claim spot and enter "watch target".
            think_with_routine_and_memory(
                Entity(0),
                &set,
                (&mut choice, &mut cursor),
                (None, Some(&memory)),
                1,
                &mind,
                &mut scoring,
                |_, s| {
                    let p = memory.by_id(pid).unwrap();
                    let _ = s.score(OPT_HOLD_SPOT).about(About::from_percept(p));
                },
                None,
            );
            let mut outbox = ActOutbox::default();
            act_one(
                &set,
                Entity(0),
                v(0, 0, 0),
                1,
                &spots,
                walker,
                v(4, 0, 0),
                &mut cursor,
                &mut wants,
                &mut choice,
                &mut memory,
                &mut outbox,
            );
            let mut claim_ended = Vec::new();
            settle_act_pass(&set, &mut spots, &mut outbox, &mut claim_ended, |sp, ob| {
                let in_p2 = ActInput {
                    character: Entity(0),
                    position: v(0, 0, 0),
                    tick: 1,
                    dt: dt(),
                    seed: 1,
                    route_status: RouteStatus::None,
                    spots: sp,
                    world: &(),
                    entity_place: &lookup,
                };
                thrum_npc::finish_character_claim(
                    &set,
                    &in_p2,
                    &mut ActState::new(&mut cursor, &mut wants, &mut (), ob)
                        .with_choice(&mut choice)
                        .with_memory(&mut memory),
                );
            });
            assert_eq!(spots.held_by(Entity(0)).count(), 1, "spot is held");
            assert_eq!(cursor.active.as_ref().unwrap().frames[0].step_slot, 1);

            // Make the percept leave the list on tick 6.
            let forget_tick = 6;
            match way {
                ForgetWay::AgeOut => {
                    assert_eq!(memory.age_out(forget_tick, &config), 1);
                }
                ForgetWay::Evict => {
                    let _ = memory.note(
                        PerceptNote {
                            subject: Some(Entity(20)),
                            place: v(9, 0, 0),
                            tick: forget_tick,
                            sense: SenseKind::Sight,
                            strength: N::ONE,
                            think_now: None,
                        },
                        &config,
                        None,
                    );
                }
                ForgetWay::RuleForget => {
                    assert_eq!(memory.forget_subject(walker), 1);
                }
            }
            assert!(memory.by_id(pid).is_none());

            let mut seen_failure = None;
            if think_before_act {
                // Think runs BEFORE act on forget_tick and another option (OPT_SEARCH) wins.
                think_with_routine_and_memory(
                    Entity(0),
                    &set,
                    (&mut choice, &mut cursor),
                    (None, Some(&memory)),
                    forget_tick,
                    &mind,
                    &mut scoring,
                    |view, s| {
                        seen_failure = view.last_failure;
                        let _ = s.score(OPT_SEARCH);
                    },
                    None,
                );
                assert_eq!(choice.option, Some(OPT_SEARCH));
                let f = seen_failure.expect("think saw lost failure");
                assert_eq!(f.option, OPT_HOLD_SPOT);
                assert_eq!(f.reason, Some(FailReason::Lost));
                assert_eq!(set.step_name(f.step_index), "watch target");
            }

            act_one(
                &set,
                Entity(0),
                v(0, 0, 0),
                forget_tick,
                &spots,
                walker,
                v(4, 0, 0),
                &mut cursor,
                &mut wants,
                &mut choice,
                &mut memory,
                &mut outbox,
            );
            settle_act_pass(&set, &mut spots, &mut outbox, &mut claim_ended, |_, _| {});

            // Spot held by the lost routine is released!
            assert_eq!(spots.held_by(Entity(0)).count(), 0, "held spot released");
            // Routine ended as Failed(Lost) (NEVER Interrupted)!
            assert_eq!(outbox.ended.len(), 1);
            assert_eq!(outbox.ended[0].ending, Ending::Failed(FailReason::Lost));
            assert_eq!(outbox.ended[0].about, About::percept(pid, v(4, 0, 0)));
            assert_eq!(outbox.ended[0].about_place, Some(v(4, 0, 0)));

            if think_before_act {
                assert_eq!(
                    cursor.running_routine(),
                    Some(RoutineId::Option(OPT_SEARCH))
                );
            } else {
                assert!(!cursor.is_running());
                assert_eq!(choice.wake, Some(Wake::Done));
                let f = cursor.last_failure.expect("failure stored for next think");
                assert_eq!(f.option, OPT_HOLD_SPOT);
                assert_eq!(f.reason, Some(FailReason::Lost));
                assert_eq!(set.step_name(f.step_index), "watch target");

                // Next scoring is told (option, step, Lost).
                think_with_routine_and_memory(
                    Entity(0),
                    &set,
                    (&mut choice, &mut cursor),
                    (None, Some(&memory)),
                    forget_tick + 1,
                    &mind,
                    &mut scoring,
                    |view, s| {
                        seen_failure = view.last_failure;
                        let _ = s.score(OPT_SEARCH);
                    },
                    None,
                );
                assert_eq!(seen_failure, Some(f));
            }
        }
    }
}

#[test]
fn held_choice_about_percept_without_routine_stays_held_at_last_place() {
    let config = MemoryConfig::new(8, 5);
    let mut memory = Memory::new();
    let walker = Entity(10);
    let pid = memory
        .note(
            PerceptNote {
                subject: Some(walker),
                place: v(2, 0, 3),
                tick: 1,
                sense: SenseKind::Sight,
                strength: N::ONE,
                think_now: None,
            },
            &config,
            None,
        )
        .unwrap();
    let mut counter = ThinkCounter::default();
    let mut choice = counter.join(0);
    choice.hold(OPT_CHASE, About::percept(pid, v(2, 0, 3)), 1);

    // Renew percept at (7, 0, 8): choice's cached place updates with it.
    memory.note(
        PerceptNote {
            subject: Some(walker),
            place: v(7, 0, 8),
            tick: 2,
            sense: SenseKind::Sight,
            strength: N::ONE,
            think_now: None,
        },
        &config,
        Some(&mut choice),
    );
    // Percept ages out and leaves memory.
    assert_eq!(memory.age_out(10, &config), 1);
    assert!(memory.by_id(pid).is_none());

    // Held choice with no routine stays held at the percept's last place.
    let routines = RoutineSet::<(), (), Empty, Empty, ()>::new();
    let mut cursor = Cursor::<Empty, Empty>::new();
    let mut wants = CharacterWants::default();
    let mut outbox = ActOutbox::default();
    let spots = Spots::new();
    let lookup = |_: Entity| None;
    let input = ActInput {
        character: Entity(0),
        position: v(0, 0, 0),
        tick: 10,
        dt: dt(),
        seed: 1,
        route_status: RouteStatus::None,
        spots: &spots,
        world: &(),
        entity_place: &lookup,
    };
    act_character(
        &routines,
        &input,
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
            .with_choice(&mut choice)
            .with_memory(&mut memory),
    );
    assert!(choice.held);
    assert_eq!(choice.option, Some(OPT_CHASE));
    assert_eq!(choice.about.percept_id(), Some(pid));
    assert_eq!(
        choice
            .about
            .place(Some(&memory), None, |_| Some(v(99, 0, 99))),
        Some(v(7, 0, 8))
    );
}

#[test]
fn moving_point_candidate_is_same_and_step_follows_without_restarting() {
    let routines = make_chase_routines(false);
    let mind = Mind {
        cadence: Cadence::every(1).expect("cadence"),
        commitment: Commitment {
            bonus: N::ONE / n(2),
            stay: 10,
        },
        events: &[],
    };
    let mut counter = ThinkCounter::default();
    let mut choice = counter.join(0);
    let mut cursor = Cursor::<Empty, Empty>::new();
    let mut wants = CharacterWants::default();
    let mut scoring = Scoring::default();
    let mut why = Why::default();
    let spots = Spots::new();
    let lookup = |_: Entity| None;

    // Tick 1: score point at (5, 0, 0).
    think_with_routine(
        Entity(0),
        (&mut choice, &mut cursor),
        1,
        &mind,
        &mut scoring,
        |_, s| {
            let _ = s.score(OPT_CHASE).about(About::Point {
                order: 0,
                place: v(5, 0, 0),
            });
        },
        None,
    );
    let mut outbox = ActOutbox::default();
    let input1 = ActInput {
        character: Entity(0),
        position: v(0, 0, 0),
        tick: 1,
        dt: dt(),
        seed: 1,
        route_status: RouteStatus::None,
        spots: &spots,
        world: &(),
        entity_place: &lookup,
    };
    act_character(
        &routines,
        &input1,
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox).with_choice(&mut choice),
    );
    assert_eq!(cursor.active.as_ref().unwrap().started_tick, 1);
    assert_eq!(steering_target(&wants), Some(v(5, 0, 0)));

    // Tick 2: point moves to (9, 0, 2); same candidate, stay holds, routine does NOT restart,
    // and step heads for the new point!
    think_with_routine(
        Entity(0),
        (&mut choice, &mut cursor),
        2,
        &mind,
        &mut scoring,
        |_, s| {
            let _ = s
                .score(OPT_CHASE)
                .about(About::Point {
                    order: 0,
                    place: v(9, 0, 2),
                })
                .by("s", N::ONE / n(2), thrum_npc::Curve::plain());
            let _ = s.score(OPT_IDLE).by("s", N::ONE, thrum_npc::Curve::plain());
        },
        Some(&mut why),
    );
    assert_eq!(why.reason, Some(Reason::Stay));
    assert!(!choice.changed);

    outbox.clear();
    act_character(
        &routines,
        &ActInput { tick: 2, ..input1 },
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox).with_choice(&mut choice),
    );
    assert_eq!(cursor.active.as_ref().unwrap().started_tick, 1);
    assert_eq!(outbox.ended.len(), 0);
    assert_eq!(steering_target(&wants), Some(v(9, 0, 2)));
}
