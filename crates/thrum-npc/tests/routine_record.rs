//! WP10.5: The record of what a character is doing (`Doing`), as plain data and as lines of text
//! beside `Why`.

use thrum_npc::{
    About, ActOutbox, ActState, ActivityId, Arg, CharacterWants, ClaimTarget, Cursor, Doing,
    Ending, Entity, MAX_RECENT, Names, OptionId, Owner, Pose, Repeat, RouteStatus, Routine,
    RoutineId, RoutineNames, RoutineSet, Spot, SpotRef, SpotTag, Spots, Step, StepKind, Why,
    act_character, finish_character_claim, settle_act_pass, start_routine, why_and_doing_lines,
};
use thrum_sim3d::Vector3 as V;

use crate::support::n;

const DRINK: SpotTag = SpotTag::bit(0);

#[test]
fn doing_record_holds_running_nested_steps_time_spot_and_last_four_endings() {
    let mut set: RoutineSet = RoutineSet::new();
    set.declare(Routine::for_option(
        OptionId(0),
        "Drink",
        vec![
            Step::new(
                "claim water",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(DRINK),
                        radius: n(10),
                        least: n(0),
                        owner: None,
                        refuse: None,
                    },
                    keep: false,
                },
            ),
            Step::new(
                "drink",
                StepKind::ActivityFor {
                    activity: Arg::Value(ActivityId(0)),
                    duration: Arg::Value(100),
                },
            ),
        ],
    ))
    .unwrap();
    set.declare(Routine::named(
        2,
        "Search",
        vec![Step::new(
            "sweep",
            StepKind::SubRoutine {
                steps: vec![
                    Step::new(
                        "step_a",
                        StepKind::Wait {
                            duration: Arg::Value(1),
                        },
                    ),
                    Step::new(
                        "step_b",
                        StepKind::Wait {
                            duration: Arg::Value(1),
                        },
                    ),
                ],
                repeat: Repeat::Times(3),
            },
        )],
    ))
    .unwrap();

    let mut spots = Spots::new();
    spots
        .place(
            Owner::Piece(1),
            Pose::at(V::ZERO),
            &[Spot::at(V::ZERO, DRINK)],
        )
        .unwrap();
    let spot0 = SpotRef {
        owner: Owner::Piece(1),
        index: 0,
    };

    let mut cursor = Cursor::new();
    let mut wants = CharacterWants::default();
    let mut doing = Doing::default();
    let mut outbox = ActOutbox::default();
    let mut claim_ended = Vec::new();

    start_routine(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            1,
            RouteStatus::None,
            &spots,
            &(),
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
            .with_doing(Some(&mut doing)),
        RoutineId::Option(OptionId(0)),
        About::Spot(spot0),
        (),
    )
    .unwrap();
    settle_act_pass(&set, &mut spots, &mut outbox, &mut claim_ended, |s, ob| {
        finish_character_claim(
            &set,
            &crate::support::act_input(
                Entity(1),
                V::ZERO,
                1,
                RouteStatus::None,
                s,
                &(),
                &crate::support::no_entity,
            ),
            &mut ActState::new(&mut cursor, &mut wants, &mut (), ob).with_doing(Some(&mut doing)),
        );
    });

    // Step 32 ticks (3.2 s of 10.0 s).
    for t in 2..=33 {
        act_character(
            &set,
            &crate::support::act_input(
                Entity(1),
                V::ZERO,
                t,
                RouteStatus::None,
                &spots,
                &(),
                &crate::support::no_entity,
            ),
            &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
                .with_doing(Some(&mut doing)),
        );
    }

    let run = doing.running.as_ref().expect("running record");
    assert_eq!(run.routine_name, "Drink");
    assert_eq!(run.steps.len(), 1);
    assert_eq!(run.steps[0].name, "drink");
    assert_eq!(run.steps[0].elapsed_ticks, 32);
    assert_eq!(run.steps[0].limit_ticks, Some(100));
    assert_eq!(run.held_spot, Some(spot0));

    let routine_names = RoutineNames {
        activities: &["drinking"],
        fail_reasons: &[],
        spot: &|s| format!("drinking spot {}", s.index + 1),
        entity: &thrum_npc::default_entity_label,
    };
    let choice_names = Names {
        options: &["Drink"],
        about: &|_| "water".to_owned(),
    };
    let why = Why {
        character: Entity(1),
        tick: 1,
        ..Why::default()
    };
    let combined = why_and_doing_lines(Some(&why), Some(&doing), &choice_names, &routine_names);
    let joined = combined.join("\n");
    assert!(
        joined.contains("Drink -> drink, 3.2 s of 10.0 s"),
        "{joined}"
    );
    assert!(joined.contains("holding drinking spot 1"), "{joined}");

    // Start Search (6 steps total) to verify nested steps & last-4 cap on recent_steps.
    start_routine(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            34,
            RouteStatus::None,
            &spots,
            &(),
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
            .with_doing(Some(&mut doing)),
        RoutineId::Named(2),
        About::Nothing,
        (),
    )
    .unwrap();
    let run2 = doing.running.as_ref().unwrap();
    assert_eq!(run2.steps.len(), 2);
    assert_eq!(run2.steps[0].name, "sweep");
    assert_eq!(run2.steps[1].name, "step_a");
    for t in 35..=42 {
        act_character(
            &set,
            &crate::support::act_input(
                Entity(1),
                V::ZERO,
                t,
                RouteStatus::None,
                &spots,
                &(),
                &crate::support::no_entity,
            ),
            &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
                .with_doing(Some(&mut doing)),
        );
    }
    assert!(doing.recent_steps.len() <= MAX_RECENT);
    assert_eq!(doing.recent_steps.len(), MAX_RECENT);
    assert_eq!(
        doing.recent_routines.last().unwrap().ending,
        Ending::Succeeded
    );
}
