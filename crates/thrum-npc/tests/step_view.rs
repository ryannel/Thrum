//! WP10.13: StepView, single evaluation of all 7 argument functions, None event sends nothing,
//! keyed random independent of character order, following moving entity/spot vs fixed asked
//! place, routine shared value (read/write/encode/decode/reset), ClaimSpot -> GoTo -> HeldSpot,
//! inner subroutine reading outer held spot, and rule writes underneath step wants.

use thrum_core::profile::{
    Digest, StateBytes, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_npc::{
    About, ActOutbox, ActState, ActivityId, Arg, CharacterWants, ClaimTarget, Cursor,
    CustomStepCtx, Empty, Entity, GoTarget, LookTarget, Owner, Pace, Pose, QueryFilter, Repeat,
    RouteStatus, Routine, RoutineId, RoutineSet, Spot, SpotRef, SpotTag, Spots, SteeringWant, Step,
    StepKind, StepOutcome, StepView, Want, act_character, finish_character_claim, settle_act_pass,
    start_routine,
};
use thrum_sim3d::Vector3 as V;

use crate::support::n;

const ANVIL: SpotTag = SpotTag::bit(0);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct SharedVal {
    stage: u32,
    ended_flag: bool,
}

impl StateEncode for SharedVal {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.stage.encode(digest);
        self.ended_flag.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for SharedVal {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            stage: u32::decode(reader)?,
            ended_flag: bool::decode(reader)?,
        })
    }
}

#[test]
fn step_view_all_seven_asked_args_none_event_and_keyed_random() {
    fn ask_place(v: &StepView<'_, (), SharedVal>) -> V {
        let r = v.random(1);
        V::new(n(i32::try_from(v.tick).unwrap()) + r, n(0), n(0))
    }
    fn ask_activity(v: &StepView<'_, (), SharedVal>) -> ActivityId {
        ActivityId(u16::try_from(v.tick).unwrap())
    }
    fn ask_none_event(_v: &StepView<'_, (), SharedVal>) -> Option<u32> {
        None
    }
    fn ask_duration(v: &StepView<'_, (), SharedVal>) -> u64 {
        if v.tick == v.started_tick { 2 } else { 99 }
    }
    fn ask_pace(v: &StepView<'_, (), SharedVal>) -> Pace {
        Pace::new(u16::try_from(1000 + v.tick * 100).unwrap())
    }
    fn ask_filter(v: &StepView<'_, (), SharedVal>) -> QueryFilter {
        QueryFilter(u32::try_from(v.tick).unwrap())
    }
    fn ask_tag(_v: &StepView<'_, (), SharedVal>) -> SpotTag {
        ANVIL
    }

    let mut set: RoutineSet<(), (), (), SharedVal, u32> = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "all_args",
        vec![
            Step::new(
                "claim_tag",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Ask(ask_tag),
                        radius: n(20),
                        least: n(0),
                        owner: None,
                        refuse: None,
                    },
                    keep: false,
                },
            ),
            Step::new(
                "go_asked",
                StepKind::GoTo {
                    target: GoTarget::Asked(ask_place),
                    arrival: n(1) / n(2),
                    pace: Some(Arg::Ask(ask_pace)),
                    filter: Some(Arg::Ask(ask_filter)),
                    succeed_when_gone: false,
                },
            ),
            Step::new(
                "act_asked",
                StepKind::ActivityFor {
                    activity: Arg::Ask(ask_activity),
                    duration: Arg::Ask(ask_duration),
                },
            ),
            Step::new(
                "no_ev",
                StepKind::SendEvent {
                    make: ask_none_event,
                },
            ),
        ],
    ))
    .unwrap();

    let mut spots = Spots::new();
    spots
        .place(
            Owner::Piece(1),
            Pose::at(V::ZERO),
            &[Spot::at(V::ZERO, ANVIL)],
        )
        .unwrap();

    // Keyed random in ask_place gives Character 2 the exact same target whether asked first or second!
    let target_for = |order: [u32; 2]| -> V {
        let mut s = spots.clone();
        s.place(
            Owner::Piece(2),
            Pose::at(V::ZERO),
            &[Spot::at(V::ZERO, ANVIL)],
        )
        .unwrap();
        let mut target_2 = V::ZERO;
        for id in order {
            let mut cur = Cursor::new();
            let mut w = CharacterWants::default();
            let mut ob = ActOutbox::default();
            let mut ce = Vec::new();
            start_routine(
                &set,
                &crate::support::act_input(
                    Entity(id),
                    V::ZERO,
                    5,
                    RouteStatus::None,
                    &s,
                    &(),
                    &crate::support::no_entity,
                ),
                &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
                RoutineId::Named(1),
                About::Nothing,
                SharedVal::default(),
            )
            .unwrap();
            settle_act_pass(&set, &mut s, &mut ob, &mut ce, |sp, ob| {
                finish_character_claim(
                    &set,
                    &crate::support::act_input(
                        Entity(id),
                        V::ZERO,
                        5,
                        RouteStatus::None,
                        sp,
                        &(),
                        &crate::support::no_entity,
                    ),
                    &mut ActState::new(&mut cur, &mut w, &mut (), ob),
                );
            });
            if id == 2 {
                target_2 = w.route().unwrap().target;
                // Also verify pace and filter resolved at tick 5!
                assert_eq!(w.steering().unwrap().pace(), Pace::new(1500));
                assert_eq!(w.route().unwrap().filter, Some(QueryFilter(5)));
            }
        }
        target_2
    };
    assert_eq!(target_for([1, 2]), target_for([2, 1]));

    // Verify activity, duration, and None event.
    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    let mut ob = ActOutbox::default();
    let mut ce = Vec::new();
    start_routine(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            5,
            RouteStatus::None,
            &spots,
            &(),
            &crate::support::no_entity,
        ),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
        RoutineId::Named(1),
        About::Nothing,
        SharedVal::default(),
    )
    .unwrap();
    settle_act_pass(&set, &mut spots, &mut ob, &mut ce, |sp, ob| {
        finish_character_claim(
            &set,
            &crate::support::act_input(
                Entity(1),
                V::ZERO,
                5,
                RouteStatus::None,
                sp,
                &(),
                &crate::support::no_entity,
            ),
            &mut ActState::new(&mut cur, &mut w, &mut (), ob),
        );
    });
    let dest = w.route().unwrap().target;
    // Arrive at tick 6 -> act_asked starts with ActivityId(6), duration 2 -> ends tick 8 -> no_ev sends nothing.
    for t in 6..=8 {
        act_character(
            &set,
            &crate::support::act_input(
                Entity(1),
                dest,
                t,
                RouteStatus::None,
                &spots,
                &(),
                &crate::support::no_entity,
            ),
            &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
        );
        if t < 8 {
            assert_eq!(w.activity(), Some(ActivityId(6)));
        }
    }
    assert!(!cur.is_running());
    assert!(ob.step_events.is_empty(), "None event must send nothing");
}

fn build_smith_set() -> RoutineSet<(), (), Empty, SharedVal, ()> {
    fn write_val(
        ctx: &mut CustomStepCtx<'_, (), (), SharedVal, ()>,
        _s: &mut Empty,
        _dt: u64,
    ) -> StepOutcome {
        assert!(ctx.view().spot.is_some());
        ctx.routine_value.stage += 10;
        StepOutcome::Succeeded
    }
    fn cond_reads_val(v: &StepView<'_, (), SharedVal>) -> bool {
        v.value.stage == 15 && v.value.ended_flag
    }

    let mut set: RoutineSet<(), (), Empty, SharedVal, ()> = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "smith",
        vec![
            Step::new(
                "claim_anvil",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(ANVIL),
                        radius: n(30),
                        least: n(0),
                        owner: None,
                        refuse: None,
                    },
                    keep: false,
                },
            ),
            Step::new(
                "fetch_iron",
                StepKind::GoTo {
                    target: GoTarget::Entity(Entity(50)),
                    arrival: n(1),
                    pace: None,
                    filter: None,
                    succeed_when_gone: false,
                },
            ),
            Step::new(
                "sub_work",
                StepKind::SubRoutine {
                    steps: vec![Step::new(
                        "bump",
                        StepKind::Custom {
                            run: write_val,
                            end: Some(|ctx, _, _| ctx.routine_value.ended_flag = true),
                        },
                    )],
                    repeat: Repeat::Times(1),
                },
            ),
            Step::new(
                "check_val",
                StepKind::ActivityUntil {
                    activity: Arg::Value(ActivityId(3)),
                    until: cond_reads_val,
                },
            ),
            Step::new(
                "return_to_anvil",
                StepKind::GoTo {
                    target: GoTarget::HeldSpot,
                    arrival: n(1),
                    pace: None,
                    filter: None,
                    succeed_when_gone: false,
                },
            ),
        ],
    ))
    .expect("smith routine");
    set
}

#[test]
fn moving_targets_routine_value_claim_then_go_held_spot_and_rule_under_step() {
    let set = build_smith_set();

    let mut spots = Spots::new();
    spots
        .place(
            Owner::Entity(Entity(80)),
            Pose::at(V::new(n(5), n(0), n(0))),
            &[Spot::at(V::ZERO, ANVIL)],
        )
        .unwrap();
    let anvil_spot = SpotRef {
        owner: Owner::Entity(Entity(80)),
        index: 0,
    };

    let mut cur = Cursor::new();
    let mut w = CharacterWants::default();
    let mut ob = ActOutbox::default();
    let mut ce = Vec::new();
    let e_pos_1 = |e: Entity| (e == Entity(50)).then_some(V::new(n(10), n(0), n(0)));

    start_routine(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            1,
            RouteStatus::None,
            &spots,
            &(),
            &e_pos_1,
        ),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
        RoutineId::Named(1),
        About::Nothing,
        SharedVal {
            stage: 5,
            ended_flag: false,
        },
    )
    .unwrap();
    // Before settle, ClaimSpot sets NO steering want!
    assert_eq!(w.steering(), None);
    settle_act_pass(&set, &mut spots, &mut ob, &mut ce, |sp, ob| {
        finish_character_claim(
            &set,
            &crate::support::act_input(Entity(1), V::ZERO, 1, RouteStatus::None, sp, &(), &e_pos_1),
            &mut ActState::new(&mut cur, &mut w, &mut (), ob),
        );
    });
    assert_eq!(spots.holder(anvil_spot), Some(Entity(1)));
    assert_eq!(w.route().unwrap().target, V::new(n(10), n(0), n(0)));

    // Rule writes to steering, look, activity while step holds steering:
    // step's steering still shows; rule's look/activity show; and when step ends rule's latest write shows!
    let rule_steer = SteeringWant::new(Want::Seek(V::new(n(99), n(0), n(0))));
    w.write_steering(Some(rule_steer));
    w.write_look(Some(LookTarget::Point(V::new(n(1), n(2), n(3)))));
    w.write_activity(Some(ActivityId(44)));
    assert_eq!(
        w.steering().unwrap().want,
        Want::Seek(V::new(n(10), n(0), n(0)))
    );

    // Tick 2: Entity 50 moves to (12, 0, 0) -> GoTo(Entity) follows it!
    let e_pos_2 = |e: Entity| (e == Entity(50)).then_some(V::new(n(12), n(0), n(0)));
    act_character(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::ZERO,
            2,
            RouteStatus::None,
            &spots,
            &(),
            &e_pos_2,
        ),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
    );
    assert_eq!(w.route().unwrap().target, V::new(n(12), n(0), n(0)));

    // Encode and decode mid-routine -> SharedVal is preserved!
    let mut sb = StateBytes::new(1 << 16);
    sb.record(|d| cur.encode(d));
    let bytes = sb.into_bytes().unwrap();
    let mut reader = StateReader::new(&bytes, 1 << 20).unwrap();
    let mut cur: Cursor<Empty, SharedVal> = Cursor::decode(&mut reader).unwrap();
    assert_eq!(cur.value().unwrap().stage, 5);

    // Tick 3: arrive at Entity 50 (12,0,0) -> sub_work bumps stage to 15 & sets ended_flag ->
    // check_val immediately succeeds -> return_to_anvil begins toward (5,0,0)!
    act_character(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::new(n(12), n(0), n(0)),
            3,
            RouteStatus::None,
            &spots,
            &(),
            &e_pos_2,
        ),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
    );
    assert_eq!(cur.value().unwrap().stage, 15);
    assert_eq!(w.route().unwrap().target, V::new(n(5), n(0), n(0)));

    // Tick 4: anvil's owner moves to (7, 0, 0) -> GoTo(HeldSpot) follows the moving spot!
    spots
        .set_pose(
            Owner::Entity(Entity(80)),
            Pose::at(V::new(n(7), n(0), n(0))),
        )
        .unwrap();
    act_character(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::new(n(12), n(0), n(0)),
            4,
            RouteStatus::None,
            &spots,
            &(),
            &e_pos_2,
        ),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
    );
    assert_eq!(w.route().unwrap().target, V::new(n(7), n(0), n(0)));

    // Tick 5: arrive at moving anvil (7,0,0) -> routine ends! SharedVal is gone, rule's latest steering shows!
    act_character(
        &set,
        &crate::support::act_input(
            Entity(1),
            V::new(n(7), n(0), n(0)),
            5,
            RouteStatus::None,
            &spots,
            &(),
            &e_pos_2,
        ),
        &mut ActState::new(&mut cur, &mut w, &mut (), &mut ob),
    );
    assert!(!cur.is_running());
    assert_eq!(cur.value(), None);
    assert_eq!(
        w.steering(),
        Some(rule_steer),
        "rule's latest steering shows after step ends"
    );
    assert_eq!(w.look(), Some(LookTarget::Point(V::new(n(1), n(2), n(3)))));
    assert_eq!(w.activity(), Some(ActivityId(44)));
}
