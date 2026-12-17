//! WP12.2: telling noises, recency rules for hearsay, place-only percepts from rules and
//! makerless noises, rule-noted percept identity held immediately, and `StepKind::Noise` with
//! `tell_target`.

use thrum_core::profile::Number as N;
use thrum_npc::{
    About, ActInput, ActOutbox, ActState, Cadence, CharacterWants, Commitment, Cursor, Empty,
    Entity, HearingEntry, Memory, MemoryConfig, Mind, Noise, Observer3d, OptionId, PerceptNote,
    RouteStatus, Routine, RoutineSet, Scoring, SenseKind, SensePass, SenseState, SenseWorld3d,
    Senses, Spots, Step, StepKind, ThinkCounter, ToldPercept, act_character,
    think_with_routine_and_memory,
};
use thrum_sim3d::{ColliderIndex, FixedLevel};

use crate::support::{dt, executor, n, v};

const SHOUT_KIND: u16 = 7;
const PEBBLE_KIND: u16 = 8;
const OPT_SHOUT: OptionId = OptionId(0);
const OPT_INVESTIGATE: OptionId = OptionId(1);

#[test]
fn noise_telling_percept_gives_maker_and_subject_and_respects_recency() {
    let fixed = FixedLevel::assemble(&[]);
    let target_index = ColliderIndex::default();
    let config = MemoryConfig::new(8, 100);

    // Three characters:
    // - Entity(0): maker who shouts about walker (Entity(99)) seen at (10, 0, 0) on tick 10.
    // - Entity(1): hearer listening for SHOUT_KIND, holds NO prior percept of walker.
    // - Entity(2): hearer listening for SHOUT_KIND, already holds NEWER percept (tick 12, (12, 0, 0)).
    // - Entity(3): hearer listening for SHOUT_KIND, holds OLDER percept (tick 5, (5, 0, 0)).
    // - Entity(4): hearer NOT listening for SHOUT_KIND.
    let s_listen = Senses::new(config.clone()).with_hearing(HearingEntry::new(SHOUT_KIND));
    let s_deaf = Senses::new(config.clone());

    let mut memories = [
        Memory::new(),
        Memory::new(),
        Memory::new(),
        Memory::new(),
        Memory::new(),
    ];
    let walker = Entity(99);
    let maker_percept_id = memories[0]
        .note(
            PerceptNote {
                subject: Some(walker),
                place: v(10, 0, 0),
                tick: 10,
                sense: SenseKind::Sight,
                strength: N::ONE,
                think_now: None,
            },
            &config,
            None,
        )
        .unwrap();
    let maker_percept = *memories[0].by_id(maker_percept_id).unwrap();

    // Entity(2) holds a newer percept of walker at tick 12.
    memories[2].note(
        PerceptNote {
            subject: Some(walker),
            place: v(12, 0, 0),
            tick: 12,
            sense: SenseKind::Sight,
            strength: N::ONE,
            think_now: None,
        },
        &config,
        None,
    );
    // Entity(3) holds an older percept of walker at tick 5.
    let old_id = memories[3]
        .note(
            PerceptNote {
                subject: Some(walker),
                place: v(5, 0, 0),
                tick: 5,
                sense: SenseKind::Sight,
                strength: N::ONE,
                think_now: None,
            },
            &config,
            None,
        )
        .unwrap();

    let noise = Noise::new(v(0, 0, 0), n(30), SHOUT_KIND, Some(Entity(0)))
        .expect("noise")
        .telling(&maker_percept);
    let observers = [
        Observer3d {
            entity: Entity(0),
            position: v(0, 0, 0),
            facing: v(0, 0, 1),
            look: None,
            number: 0,
            senses: &s_listen,
            neighbours: &[],
        },
        Observer3d {
            entity: Entity(1),
            position: v(5, 0, 0),
            facing: v(0, 0, 1),
            look: None,
            number: 1,
            senses: &s_listen,
            neighbours: &[],
        },
        Observer3d {
            entity: Entity(2),
            position: v(6, 0, 0),
            facing: v(0, 0, 1),
            look: None,
            number: 2,
            senses: &s_listen,
            neighbours: &[],
        },
        Observer3d {
            entity: Entity(3),
            position: v(7, 0, 0),
            facing: v(0, 0, 1),
            look: None,
            number: 3,
            senses: &s_listen,
            neighbours: &[],
        },
        Observer3d {
            entity: Entity(4),
            position: v(4, 0, 0),
            facing: v(0, 0, 1),
            look: None,
            number: 4,
            senses: &s_deaf,
            neighbours: &[],
        },
    ];
    let world = SenseWorld3d {
        tick: 15,
        think_cadence: Cadence::every(1).expect("cadence"),
        ray_allowance: 8,
        fixed: &fixed,
        target_index: &target_index,
        targets: &[],
        observer_index: None,
        noises: &[noise],
        resolve_neighbour: None,
        custom_test: None,
    };
    let mut pass = SensePass::new();
    let mut state = SenseState::new();
    let counts = pass
        .step_3d(
            &world,
            &mut state,
            &observers,
            &mut memories,
            &mut [],
            executor(false),
        )
        .expect("sense pass");

    assert_eq!(counts.told_formed, 2);
    assert_eq!(counts.told_refused, 1);

    // Entity(1): gets maker percept at (0,0,0) tick 15 AND subject percept at (10,0,0) tick 10 under SHOUT_KIND.
    let p_maker = memories[1].of(Entity(0)).expect("heard maker");
    assert_eq!(p_maker.place, v(0, 0, 0));
    assert_eq!(p_maker.tick, 15);
    assert_eq!(p_maker.sense, SenseKind::Noise(SHOUT_KIND));
    let p_subj = memories[1].of(walker).expect("told subject");
    assert_eq!(p_subj.place, v(10, 0, 0));
    assert_eq!(p_subj.tick, 10);
    assert_eq!(p_subj.sense, SenseKind::Noise(SHOUT_KIND));
    assert!(!p_subj.sensed);

    // Entity(2): keeps its newer percept of walker (tick 12, (12, 0, 0)) and still heard maker.
    assert!(memories[2].of(Entity(0)).is_some());
    let p2 = memories[2].of(walker).unwrap();
    assert_eq!(p2.place, v(12, 0, 0));
    assert_eq!(p2.tick, 12);
    assert_eq!(p2.sense, SenseKind::Sight);

    // Entity(3): replaces its older percept with told one, keeping the same PerceptId.
    let p3 = memories[3].of(walker).unwrap();
    assert_eq!(p3.id, old_id);
    assert_eq!(p3.place, v(10, 0, 0));
    assert_eq!(p3.tick, 10);
    assert_eq!(p3.sense, SenseKind::Noise(SHOUT_KIND));

    // Entity(4): did not listen for SHOUT_KIND -> gets nothing.
    assert_eq!(memories[4].percepts().len(), 0);
}

#[test]
fn place_only_percepts_from_rule_and_makerless_noise_age_and_make_known_targets() {
    let fixed = FixedLevel::assemble(&[]);
    let target_index = ColliderIndex::default();
    let config = MemoryConfig::new(8, 5);
    let senses = Senses::new(config.clone()).with_hearing(HearingEntry::new(PEBBLE_KIND));
    let mut memories = [Memory::new()];

    // 1. Place-only percept written by a rule.
    let rule_place = v(3, 0, 4);
    let rule_id = memories[0]
        .note(
            PerceptNote {
                subject: None,
                place: rule_place,
                tick: 1,
                sense: SenseKind::Custom(1),
                strength: N::ONE,
                think_now: None,
            },
            &config,
            None,
        )
        .expect("rule place percept");

    // 2. Place-only percept formed by a noise with no maker.
    let noise_place = v(8, 0, 2);
    let noise = Noise::new(noise_place, n(20), PEBBLE_KIND, None).expect("pebble noise");
    let observers = [Observer3d {
        entity: Entity(0),
        position: v(0, 0, 0),
        facing: v(0, 0, 1),
        look: None,
        number: 0,
        senses: &senses,
        neighbours: &[],
    }];
    let mut pass = SensePass::new();
    let mut state = SenseState::new();
    pass.step_3d(
        &SenseWorld3d {
            tick: 2,
            think_cadence: Cadence::every(1).expect("cadence"),
            ray_allowance: 4,
            fixed: &fixed,
            target_index: &target_index,
            targets: &[],
            observer_index: None,
            noises: &[noise],
            resolve_neighbour: None,
            custom_test: None,
        },
        &mut state,
        &observers,
        &mut memories,
        &mut [],
        executor(false),
    )
    .expect("sense pass");

    assert_eq!(memories[0].percepts().len(), 2);
    let noise_percept = *memories[0]
        .percepts()
        .iter()
        .find(|p| p.id != rule_id)
        .expect("noise place percept");
    assert!(noise_percept.subject.is_none());
    assert_eq!(noise_percept.place, noise_place);

    // Candidate about each makes a known target at its place.
    assert_eq!(
        About::percept(rule_id, rule_place).place(Some(&memories[0]), None, |_| None),
        Some(rule_place)
    );
    assert_eq!(
        About::from_percept(&noise_percept).place(Some(&memories[0]), None, |_| None),
        Some(noise_place)
    );

    // Both age out and are forgotten at their lifetime (5 ticks).
    assert_eq!(memories[0].age_out(6, &config), 1); // rule_id (tick 1) aged out at 6
    assert!(memories[0].by_id(rule_id).is_none());
    assert!(memories[0].by_id(noise_percept.id).is_some());
    assert_eq!(memories[0].age_out(7, &config), 1); // noise_percept (tick 2) aged out at 7
    assert_eq!(memories[0].percepts().len(), 0);
}

#[test]
fn rule_noting_percept_gets_identity_and_holds_choice_about_it() {
    let config = MemoryConfig::new(8, 50);
    let mut memory = Memory::new();
    let mut counter = ThinkCounter::default();
    let mut choice = counter.join(0);
    let place = v(11, 0, 13);

    // Rule notes a percept and is given its identity in that call, then holds a choice about it.
    let id = memory
        .note(
            PerceptNote {
                subject: Some(Entity(50)),
                place,
                tick: 3,
                sense: SenseKind::Custom(2),
                strength: N::ONE,
                think_now: None,
            },
            &config,
            None,
        )
        .expect("identity returned");
    choice.hold(OPT_INVESTIGATE, About::percept(id, place), 3);

    assert!(choice.held);
    assert_eq!(choice.about.percept_id(), Some(id));
    assert_eq!(
        choice
            .about
            .place(Some(&memory), None, |_| Some(v(99, 0, 99))),
        Some(place)
    );
}

#[test]
fn make_a_noise_step_tells_target_or_nothing_when_no_percept() {
    let mut routines = RoutineSet::<(), (), Empty, Empty, ()>::new();
    routines
        .declare(Routine::for_option(
            OPT_SHOUT,
            "shout",
            vec![Step::new(
                "shout target",
                StepKind::Noise {
                    kind: SHOUT_KIND,
                    radius: n(25),
                    tell_target: true,
                },
            )],
        ))
        .expect("shout routine");

    let config = MemoryConfig::new(8, 50);
    let mind = Mind {
        cadence: Cadence::every(1).expect("cadence"),
        commitment: Commitment {
            bonus: N::ZERO,
            stay: 0,
        },
        events: &[],
    };
    let spots = Spots::new();
    let lookup = |_: Entity| None;
    let walker = Entity(42);

    // Case 1: choice is about a percept -> step tells that percept.
    let mut memory = Memory::new();
    let pid = memory
        .note(
            PerceptNote {
                subject: Some(walker),
                place: v(7, 0, 9),
                tick: 4,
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
    let mut cursor = Cursor::<Empty, Empty>::new();
    let mut wants = CharacterWants::default();
    let mut scoring = Scoring::default();
    think_with_routine_and_memory(
        Entity(0),
        &routines,
        (&mut choice, &mut cursor),
        (None, Some(&memory)),
        5,
        &mind,
        &mut scoring,
        |_, s| {
            let p = memory.by_id(pid).unwrap();
            let _ = s.score(OPT_SHOUT).about(About::from_percept(p));
        },
        None,
    );
    let mut outbox = ActOutbox::default();
    let input = ActInput {
        character: Entity(0),
        position: v(1, 0, 1),
        tick: 5,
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
    assert_eq!(outbox.noises.len(), 1);
    assert_eq!(
        outbox.noises[0].telling,
        Some(ToldPercept {
            subject: Some(walker),
            place: v(7, 0, 9),
            tick: 4,
        })
    );
    // Converting NoiseRequest -> Noise preserves told knowledge.
    let noise = outbox.noises[0].to_noise().expect("valid noise");
    assert_eq!(noise.telling, outbox.noises[0].telling);

    // Case 2: choice is about an entity the character holds NO percept of -> tells nothing.
    let mut empty_mem = Memory::new();
    let mut choice2 = counter.join(0);
    let mut cursor2 = Cursor::<Empty, Empty>::new();
    let mut wants2 = CharacterWants::default();
    think_with_routine_and_memory(
        Entity(1),
        &routines,
        (&mut choice2, &mut cursor2),
        (None, Some(&empty_mem)),
        5,
        &mind,
        &mut scoring,
        |_, s| {
            let _ = s.score(OPT_SHOUT).about(About::Entity(walker));
        },
        None,
    );
    outbox.clear();
    act_character(
        &routines,
        &ActInput {
            character: Entity(1),
            ..input
        },
        &mut ActState::new(&mut cursor2, &mut wants2, &mut (), &mut outbox)
            .with_choice(&mut choice2)
            .with_memory(&mut empty_mem),
    );
    assert_eq!(outbox.noises.len(), 1);
    assert_eq!(outbox.noises[0].telling, None);
}
