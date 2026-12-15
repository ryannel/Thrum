//! WP10.1: Step lifetime, engine steps, custom step, wants give-back across all four endings,
//! pace and query filter, and single evaluation of read-only argument functions.

use thrum_core::profile::{Digest, StateDecode, StateDecodeError, StateEncode, StateReader};
use thrum_npc::{
    About, ActInput, ActOutbox, ActState, ActivityId, Arg, CharacterWants, Cursor, CustomStepCtx,
    Doing, EndStepCtx, Ending, Entity, FailReason, GestureId, GoTarget, LookTarget, OptionId, Pace,
    QueryFilter, ReachTarget, Repeat, RouteStatus, RouteWant, Routine, RoutineId, RoutineSet,
    Spots, StanceId, SteeringWant, Step, StepKind, StepOutcome, StepView, SupportId, Want,
    act_character, start_routine,
};
use thrum_sim3d::Vector3 as V;

use crate::support::n;

const DT_TICKS: i32 = 10;

fn dt() -> thrum_core::profile::Number {
    thrum_core::profile::Number::ONE / n(DT_TICKS)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct MyState {
    runs: u32,
    total_dt: u64,
    was_default_at_start: bool,
}

impl StateEncode for MyState {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.runs.encode(digest);
        self.total_dt.encode(digest);
        self.was_default_at_start.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for MyState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            runs: u32::decode(reader)?,
            total_dt: u64::decode(reader)?,
            was_default_at_start: bool::decode(reader)?,
        })
    }
}

#[derive(Clone, Debug, Default)]
struct CharLog {
    endings: Vec<Ending>,
    last_dt_ticks: Vec<u64>,
    started_default: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct FixtureCtx {
    condition: bool,
    finish_custom: Option<StepOutcome>,
}

fn custom_set_all_wants(
    ctx: &mut CustomStepCtx<'_, FixtureCtx, CharLog, (), u32>,
    state: &mut MyState,
    ticks_since: u64,
) -> StepOutcome {
    if state.runs == 0 {
        state.was_default_at_start = state.total_dt == 0;
        ctx.character_data.started_default = state.was_default_at_start;
    }
    state.runs += 1;
    state.total_dt += ticks_since;
    ctx.character_data.last_dt_ticks.push(ticks_since);
    ctx.set_route(RouteWant {
        target: V::new(n(9), n(0), n(0)),
        filter: Some(QueryFilter(7)),
    });
    ctx.set_steering(SteeringWant::at(
        Want::Seek(V::new(n(9), n(0), n(0))),
        Pace::RUN,
    ));
    ctx.set_activity(ActivityId(5));
    ctx.set_stance(StanceId(3));
    ctx.set_look(LookTarget::Point(V::new(n(1), n(2), n(3))));
    ctx.set_gesture(GestureId(4));
    ctx.set_reach(ReachTarget::Point(V::new(n(4), n(5), n(6))));
    ctx.set_support(SupportId(8));
    ctx.view()
        .world
        .finish_custom
        .unwrap_or(StepOutcome::Running)
}

fn custom_end(
    ctx: &mut EndStepCtx<'_, FixtureCtx, CharLog, (), u32>,
    ending: Ending,
    _state: &MyState,
) {
    ctx.character_data.endings.push(ending);
}

fn base_wants() -> CharacterWants {
    let mut w = CharacterWants::default();
    w.write_route(Some(RouteWant {
        target: V::new(n(1), n(0), n(0)),
        filter: Some(QueryFilter(1)),
    }));
    w.write_steering(Some(SteeringWant::at(
        Want::Seek(V::new(n(1), n(0), n(0))),
        Pace::WALK,
    )));
    w.write_activity(Some(ActivityId(1)));
    w.write_stance(Some(StanceId(1)));
    w.write_look(Some(LookTarget::Point(V::ZERO)));
    w.write_gesture(Some(GestureId(1)));
    w.write_reach(Some(ReachTarget::Point(V::ZERO)));
    w.write_support(Some(SupportId(1)));
    w
}

#[test]
fn custom_step_lifetime_and_all_eight_wants_given_back_on_all_four_endings() {
    let mut set: RoutineSet<FixtureCtx, CharLog, MyState, (), u32> = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "custom",
        vec![
            Step::new(
                "my step",
                StepKind::Custom {
                    run: custom_set_all_wants,
                    end: Some(custom_end),
                },
            )
            .with_time_limit(3),
        ],
    ))
    .unwrap();
    set.declare(Routine::named(
        2,
        "other",
        vec![Step::new(
            "wait",
            StepKind::Wait {
                duration: Arg::Value(5),
            },
        )],
    ))
    .unwrap();

    let spots = Spots::new();
    let no_entity = |_: Entity| None;

    for expected in [
        Ending::Succeeded,
        Ending::Failed(FailReason::Game(9)),
        Ending::TimedOut,
        Ending::Interrupted,
    ] {
        let mut cursor = Cursor::new();
        let mut wants = base_wants();
        let before_rule = wants.rule;
        let mut log = CharLog::default();
        let mut outbox = ActOutbox::default();
        let ctx_run = FixtureCtx::default();

        let input = ActInput {
            character: Entity(1),
            position: V::ZERO,
            tick: 1,
            dt: dt(),
            seed: 42,
            route_status: RouteStatus::None,
            spots: &spots,
            world: &ctx_run,
            entity_place: &no_entity,
        };
        start_routine(
            &set,
            &input,
            &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
            RoutineId::Named(1),
            About::Nothing,
            (),
        )
        .unwrap();

        // While running, all eight wants show the step's values.
        assert!(log.started_default);
        assert_eq!(wants.route().unwrap().filter, Some(QueryFilter(7)));
        assert_eq!(wants.steering().unwrap().pace(), Pace::RUN);
        assert_eq!(wants.activity(), Some(ActivityId(5)));
        assert_eq!(wants.stance(), Some(StanceId(3)));
        assert_eq!(
            wants.look(),
            Some(LookTarget::Point(V::new(n(1), n(2), n(3))))
        );
        assert_eq!(wants.gesture(), Some(GestureId(4)));
        assert_eq!(
            wants.reach(),
            Some(ReachTarget::Point(V::new(n(4), n(5), n(6))))
        );
        assert_eq!(wants.support(), Some(SupportId(8)));

        match expected {
            Ending::Succeeded => {
                let ctx_end = FixtureCtx {
                    finish_custom: Some(StepOutcome::Succeeded),
                    ..FixtureCtx::default()
                };
                let inp2 = ActInput {
                    tick: 2,
                    world: &ctx_end,
                    ..input
                };
                act_character(
                    &set,
                    &inp2,
                    &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
                );
                assert_eq!(log.last_dt_ticks, vec![0, 1]);
            }
            Ending::Failed(reason) => {
                let ctx_end = FixtureCtx {
                    finish_custom: Some(StepOutcome::Failed(reason)),
                    ..FixtureCtx::default()
                };
                let inp2 = ActInput {
                    tick: 2,
                    world: &ctx_end,
                    ..input
                };
                act_character(
                    &set,
                    &inp2,
                    &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
                );
            }
            Ending::TimedOut => {
                for t in 2..=5 {
                    let inp_t = ActInput { tick: t, ..input };
                    act_character(
                        &set,
                        &inp_t,
                        &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
                    );
                }
                // Started at tick 1, limit 3 -> times out on tick 5 (elapsed = 4 > 3).
            }
            Ending::Interrupted => {
                let inp2 = ActInput { tick: 2, ..input };
                start_routine(
                    &set,
                    &inp2,
                    &mut ActState::new(&mut cursor, &mut wants, &mut log, &mut outbox),
                    RoutineId::Named(2),
                    About::Nothing,
                    (),
                )
                .unwrap();
            }
        }

        // Ending function called exactly once with the expected ending.
        assert_eq!(log.endings, vec![expected], "ending {expected:?}");
        // Every one of the eight wants is restored to what stood before the step began.
        assert_eq!(wants.route(), before_rule.route, "route {expected:?}");
        assert_eq!(
            wants.steering(),
            before_rule.steering,
            "steering {expected:?}"
        );
        assert_eq!(
            wants.activity(),
            before_rule.activity,
            "activity {expected:?}"
        );
        assert_eq!(wants.stance(), before_rule.stance, "stance {expected:?}");
        assert_eq!(wants.look(), before_rule.look, "look {expected:?}");
        assert_eq!(wants.gesture(), before_rule.gesture, "gesture {expected:?}");
        assert_eq!(wants.reach(), before_rule.reach, "reach {expected:?}");
        assert_eq!(wants.support(), before_rule.support, "support {expected:?}");
    }
}

fn build_engine_step_set() -> RoutineSet<FixtureCtx, (), (), (), u32> {
    fn ask_place(view: &StepView<'_, FixtureCtx, ()>) -> V {
        V::new(n(i32::try_from(view.tick).expect("small tick")), n(0), n(0))
    }
    fn ask_activity(view: &StepView<'_, FixtureCtx, ()>) -> ActivityId {
        ActivityId(u16::try_from(view.tick).expect("small tick"))
    }
    fn check_cond(view: &StepView<'_, FixtureCtx, ()>) -> bool {
        view.world.condition
    }

    let trot = Pace::new(2_000);
    let mut set: RoutineSet<FixtureCtx, (), (), (), u32> = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "walk_and_act",
        vec![
            Step::new(
                "go",
                StepKind::GoTo {
                    target: GoTarget::Asked(ask_place),
                    arrival: n(1),
                    pace: Some(Arg::Value(trot)),
                    filter: Some(Arg::Value(QueryFilter(42))),
                    succeed_when_gone: false,
                },
            ),
            Step::new(
                "wait",
                StepKind::Wait {
                    duration: Arg::Value(3),
                },
            ),
            Step::new(
                "act_for",
                StepKind::ActivityFor {
                    activity: Arg::Ask(ask_activity),
                    duration: Arg::Value(2),
                },
            ),
            Step::new(
                "act_until",
                StepKind::ActivityUntil {
                    activity: Arg::Value(ActivityId(99)),
                    until: check_cond,
                },
            ),
            Step::new(
                "emit",
                StepKind::SendEvent {
                    make: |view| Some(u32::try_from(view.tick).expect("small tick")),
                },
            ),
        ],
    ))
    .expect("walk_and_act");
    set.declare(
        Routine::named(
            2,
            "routine_timeout",
            vec![Step::new(
                "long_wait",
                StepKind::Wait {
                    duration: Arg::Value(100),
                },
            )],
        )
        .with_time_limit(4),
    )
    .expect("routine_timeout");
    set
}

#[test]
fn engine_steps_go_to_wait_activity_and_single_ask() {
    let set = build_engine_step_set();
    let trot = Pace::new(2_000);

    let spots = Spots::new();
    let mut cursor = Cursor::new();
    let mut wants = CharacterWants::default();
    let mut outbox = ActOutbox::default();
    let mut ctx = FixtureCtx::default();

    // Tick 10: begin go-to (asked place = (10, 0, 0)).
    start_routine(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            10,
            RouteStatus::None,
            &spots,
            &ctx,
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox),
        RoutineId::Named(1),
        About::Nothing,
        (),
    )
    .unwrap();
    assert_eq!(
        wants.route(),
        Some(RouteWant {
            target: V::new(n(10), n(0), n(0)),
            filter: Some(QueryFilter(42)),
        })
    );
    assert_eq!(wants.steering().unwrap().pace(), trot);

    // Tick 11: still walking; target MUST stay (10, 0, 0), not re-asked as (11, 0, 0).
    act_character(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::new(n(5), n(0), n(0)),
            11,
            RouteStatus::None,
            &spots,
            &ctx,
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox),
    );
    assert_eq!(wants.route().unwrap().target, V::new(n(10), n(0), n(0)));

    // Tick 12: arrive within 1 -> advances to wait(3) on tick 12, route & steering given back!
    act_character(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::new(n(10), n(0), n(0)),
            12,
            RouteStatus::None,
            &spots,
            &ctx,
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox),
    );
    assert_eq!(wants.route(), None);
    assert_eq!(wants.steering(), None);

    // Tick 13, 14: still waiting. Tick 15: wait succeeds (15 - 12 == 3), act_for begins with ActivityId(15).
    for t in 13..=15 {
        act_character(
            &set,
            &crate::support::act_input(
                Entity(1),
                V::new(n(10), n(0), n(0)),
                t,
                RouteStatus::None,
                &spots,
                &ctx,
                &crate::support::no_entity,
            ),
            &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox),
        );
    }
    assert_eq!(wants.activity(), Some(ActivityId(15)));

    // Tick 16: still ActivityId(15) (not re-asked!).
    act_character(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::new(n(10), n(0), n(0)),
            16,
            RouteStatus::None,
            &spots,
            &ctx,
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox),
    );
    assert_eq!(wants.activity(), Some(ActivityId(15)));

    // Tick 17: act_for(2) succeeds, act_until begins with ActivityId(99).
    act_character(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::new(n(10), n(0), n(0)),
            17,
            RouteStatus::None,
            &spots,
            &ctx,
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox),
    );
    assert_eq!(wants.activity(), Some(ActivityId(99)));

    // Tick 18: condition becomes true -> act_until succeeds, emit sends event(18), routine succeeds!
    ctx.condition = true;
    act_character(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::new(n(10), n(0), n(0)),
            18,
            RouteStatus::None,
            &spots,
            &ctx,
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox),
    );
    assert!(!cursor.is_running());
    assert_eq!(wants.activity(), None);
    assert_eq!(outbox.step_events, vec![(Entity(1), 18)]);
    assert_eq!(outbox.ended.len(), 1);
    assert_eq!(outbox.ended[0].ending, Ending::Succeeded);
}

#[test]
fn go_to_no_way_and_routine_time_limit() {
    let set = build_engine_step_set();
    let spots = Spots::new();
    let mut cursor = Cursor::new();
    let mut wants = CharacterWants::default();
    let mut outbox = ActOutbox::default();
    let ctx = FixtureCtx::default();

    // Go-to fails with NoWay when host reports RouteStatus::NoWay on the next tick.
    outbox.clear();
    start_routine(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            20,
            RouteStatus::None,
            &spots,
            &ctx,
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox),
        RoutineId::Named(1),
        About::Nothing,
        (),
    )
    .unwrap();
    act_character(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            21,
            RouteStatus::NoWay,
            &spots,
            &ctx,
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox),
    );
    assert!(!cursor.is_running());
    assert_eq!(wants.route(), None);
    assert_eq!(outbox.ended[0].ending, Ending::Failed(FailReason::NoWay));

    // Routine-wide time limit times out its running step on the first tick past the limit.
    outbox.clear();
    start_routine(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            30,
            RouteStatus::None,
            &spots,
            &ctx,
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox),
        RoutineId::Named(2),
        About::Nothing,
        (),
    )
    .unwrap();
    for t in 31..=34 {
        act_character(
            &set,
            &crate::support::act_input(
                Entity(1),
                V::ZERO,
                t,
                RouteStatus::None,
                &spots,
                &ctx,
                &crate::support::no_entity,
            ),
            &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox),
        );
        assert!(cursor.is_running(), "still within limit at tick {t}");
    }
    act_character(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            35,
            RouteStatus::None,
            &spots,
            &ctx,
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox),
    );
    assert!(!cursor.is_running());
    assert_eq!(outbox.ended[0].ending, Ending::TimedOut);
    assert_eq!(outbox.ended[0].step, Some("long_wait"));
}

#[test]
fn option_id_routine_smoke() {
    let mut set: RoutineSet = RoutineSet::new();
    set.declare(Routine::for_option(
        OptionId(0),
        "idle",
        vec![Step::new(
            "wait",
            StepKind::Wait {
                duration: Arg::Value(1),
            },
        )],
    ))
    .unwrap();
    assert!(set.has_option(OptionId(0)));
}

#[test]
fn start_routine_before_act_runs_first_step_once_and_unbegun_side_never_ends() {
    #[derive(Default)]
    struct LocalState([u8; 16]);

    #[derive(Default)]
    struct Counts {
        runs: u32,
        ends: Vec<Ending>,
    }

    fn count_run(
        ctx: &mut CustomStepCtx<'_, (), Counts, (), ()>,
        state: &mut LocalState,
        _ticks_since: u64,
    ) -> StepOutcome {
        state.0[0] = state.0[0].wrapping_add(1);
        ctx.character_data.runs += 1;
        if ctx.character_data.runs >= 2 {
            StepOutcome::Succeeded
        } else {
            StepOutcome::Running
        }
    }

    fn count_end(
        ctx: &mut EndStepCtx<'_, (), Counts, (), ()>,
        ending: Ending,
        _state: &LocalState,
    ) {
        ctx.character_data.ends.push(ending);
    }

    let mut set: RoutineSet<(), Counts, LocalState, ()> = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "count_once",
        vec![Step::new(
            "counter",
            StepKind::Custom {
                run: count_run,
                end: Some(count_end),
            },
        )],
    ))
    .unwrap();
    set.declare(Routine::named(
        2,
        "zero_main_alongside",
        vec![Step::new(
            "along",
            StepKind::Alongside {
                main: Box::new(Step::new(
                    "zero_sub",
                    StepKind::SubRoutine {
                        steps: vec![Step::new(
                            "w",
                            StepKind::Wait {
                                duration: Arg::Value(1),
                            },
                        )],
                        repeat: Repeat::Times(0),
                    },
                )),
                side: Box::new(Step::new(
                    "unbegun_side",
                    StepKind::Custom {
                        run: count_run,
                        end: Some(count_end),
                    },
                )),
            },
        )],
    ))
    .unwrap();

    let spots = Spots::new();
    let mut cursor = Cursor::new();
    let mut wants = CharacterWants::default();
    let mut data = Counts::default();
    let mut outbox = ActOutbox::default();

    // 1. start_routine called from a rule on tick 1, then act_character on tick 1:
    // custom first step runs once on tick 1, then once on tick 2 and succeeds.
    let inp1 = crate::support::act_input(
        Entity(1),
        V::ZERO,
        1,
        RouteStatus::None,
        &spots,
        &(),
        &crate::support::no_entity,
    );
    start_routine(
        &set,
        &inp1,
        &mut ActState::new(&mut cursor, &mut wants, &mut data, &mut outbox),
        RoutineId::Named(1),
        About::Nothing,
        (),
    )
    .unwrap();
    assert_eq!(data.runs, 1);
    act_character(
        &set,
        &inp1,
        &mut ActState::new(&mut cursor, &mut wants, &mut data, &mut outbox),
    );
    assert_eq!(data.runs, 1, "act_character must not double-step tick 1");
    assert_eq!(data.ends.len(), 0);

    let inp2 = crate::support::act_input(
        Entity(1),
        V::ZERO,
        2,
        RouteStatus::None,
        &spots,
        &(),
        &crate::support::no_entity,
    );
    act_character(
        &set,
        &inp2,
        &mut ActState::new(&mut cursor, &mut wants, &mut data, &mut outbox),
    );
    assert_eq!(data.runs, 2);
    assert_eq!(data.ends, vec![Ending::Succeeded]);

    // 2. Alongside whose main finishes during descent before side ever begins:
    // side's run and end callbacks are called 0 times and Doing records no side ending.
    let mut cursor = Cursor::new();
    let mut wants = CharacterWants::default();
    let mut data = Counts::default();
    let mut outbox = ActOutbox::default();
    let mut doing = Doing::default();
    start_routine(
        &set,
        &inp1,
        &mut ActState::new(&mut cursor, &mut wants, &mut data, &mut outbox)
            .with_doing(Some(&mut doing)),
        RoutineId::Named(2),
        About::Nothing,
        (),
    )
    .unwrap();
    assert_eq!(data.runs, 0, "side step never began");
    assert!(data.ends.is_empty(), "unbegun side must not call end");
    assert!(
        doing.recent_steps.iter().all(|r| r.name != "unbegun_side"),
        "Doing must not record an unbegun side ending: {:?}",
        doing.recent_steps
    );
}
