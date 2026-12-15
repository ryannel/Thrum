//! WP10.4: Routine progress is world state and nothing else: distinct encodings across steps,
//! repeats, and held spots; mid-step decode reproduces identical digests; 1 worker vs many
//! workers match; reading `Doing` does not affect digests.

use thrum_core::profile::{
    Digest, StateBytes, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_npc::{
    About, ActInput, ActOutbox, ActState, ActivityId, Arg, CharacterWants, ClaimTarget, Cursor,
    CustomStepCtx, Doing, Empty, Entity, GoTarget, Owner, Pose, Repeat, RouteStatus, Routine,
    RoutineId, RoutineSet, Spot, SpotRef, SpotTag, Spots, Step, StepKind, StepOutcome,
    act_character, finish_character_claim, settle_act_pass, start_routine,
};
use thrum_sim3d::Vector3 as V;

use crate::support::n;

const DRINK: SpotTag = SpotTag::bit(0);

fn dt() -> thrum_core::profile::Number {
    thrum_core::profile::Number::ONE / n(10)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct CounterState {
    acc: u32,
}

impl StateEncode for CounterState {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.acc.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for CounterState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            acc: u32::decode(reader)?,
        })
    }
}

fn count_to_four(
    _ctx: &mut CustomStepCtx<'_, (), (), Empty, ()>,
    state: &mut CounterState,
    _dt: u64,
) -> StepOutcome {
    state.acc += 1;
    if state.acc >= 4 {
        StepOutcome::Succeeded
    } else {
        StepOutcome::Running
    }
}

fn encode_one<T: StateEncode>(value: &T) -> Vec<u8> {
    let mut bytes = StateBytes::new(1 << 16);
    bytes.record(|digest| value.encode(digest));
    bytes.into_bytes().expect("within limit")
}

fn encode_world(
    cursor: &Cursor<CounterState, Empty>,
    wants: &CharacterWants,
    spots: &Spots,
) -> Vec<u8> {
    let mut bytes = StateBytes::new(1 << 16);
    bytes.record(|digest| {
        cursor.encode(digest);
        wants.encode(digest);
        spots.encode(digest);
    });
    bytes.into_bytes().expect("within limit")
}

fn build_set() -> RoutineSet<(), (), CounterState, Empty, ()> {
    let mut set = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "full",
        vec![
            Step::new(
                "claim",
                StepKind::ClaimAndGo {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(DRINK),
                        radius: n(20),
                        least: n(0),
                        owner: None,
                        refuse: None,
                    },
                    arrival: n(1),
                    pace: None,
                    filter: None,
                    keep: false,
                },
            ),
            Step::new(
                "repeat_custom",
                StepKind::SubRoutine {
                    steps: vec![
                        Step::new(
                            "custom",
                            StepKind::Custom {
                                run: count_to_four,
                                end: None,
                            },
                        ),
                        Step::new(
                            "act",
                            StepKind::ActivityFor {
                                activity: Arg::Value(ActivityId(2)),
                                duration: Arg::Value(2),
                            },
                        ),
                    ],
                    repeat: Repeat::Times(2),
                },
            ),
            Step::new("leave", StepKind::LeaveSpot),
            Step::new(
                "walk_away",
                StepKind::GoTo {
                    target: GoTarget::Point(V::new(n(10), n(0), n(0))),
                    arrival: n(1),
                    pace: None,
                    filter: None,
                    succeed_when_gone: false,
                },
            ),
            Step::new(
                "rest",
                StepKind::Wait {
                    duration: Arg::Value(3),
                },
            ),
        ],
    ))
    .expect("declare routine");
    set
}

#[test]
fn encoding_differs_across_steps_repeats_and_spot_and_mid_step_decode_reproduces_digests() {
    let set = build_set();
    let mut base_spots = Spots::new();
    base_spots
        .place(
            Owner::Piece(1),
            Pose::at(V::ZERO),
            &[Spot::at(V::new(n(2), n(0), n(0)), DRINK)],
        )
        .expect("declare routine");

    let run_ticks = |record_doing: bool| -> Vec<(Vec<u8>, Vec<u8>)> {
        let mut spots = base_spots.clone();
        let mut cursor = Cursor::new();
        let mut wants = CharacterWants::default();
        let mut doing = Doing::default();
        let mut outbox = ActOutbox::default();
        let mut claim_ended = Vec::new();
        let no_e = |_: Entity| None;
        let mut pos = V::ZERO;
        let mut snaps = Vec::new();

        for tick in 1..=25 {
            outbox.clear();
            if let Some(route) = wants.route() {
                let d = route.target - pos;
                if d.length() <= n(1) {
                    pos = route.target;
                } else {
                    pos = pos + d / d.length();
                }
            }
            {
                let input = ActInput {
                    character: Entity(1),
                    position: pos,
                    tick,
                    dt: dt(),
                    seed: 7,
                    route_status: RouteStatus::None,
                    spots: &spots,
                    world: &(),
                    entity_place: &no_e,
                };
                if tick == 1 {
                    start_routine(
                        &set,
                        &input,
                        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
                            .with_doing(record_doing.then_some(&mut doing)),
                        RoutineId::Named(1),
                        About::Nothing,
                        Empty,
                    )
                    .expect("declare routine");
                } else {
                    act_character(
                        &set,
                        &input,
                        &mut ActState::new(&mut cursor, &mut wants, &mut (), &mut outbox)
                            .with_doing(record_doing.then_some(&mut doing)),
                    );
                }
            }
            settle_act_pass(&set, &mut spots, &mut outbox, &mut claim_ended, |s, ob| {
                let inp2 = ActInput {
                    character: Entity(1),
                    position: pos,
                    tick,
                    dt: dt(),
                    seed: 7,
                    route_status: RouteStatus::None,
                    spots: s,
                    world: &(),
                    entity_place: &no_e,
                };
                finish_character_claim(
                    &set,
                    &inp2,
                    &mut ActState::new(&mut cursor, &mut wants, &mut (), ob)
                        .with_doing(record_doing.then_some(&mut doing)),
                );
            });
            snaps.push((encode_one(&cursor), encode_world(&cursor, &wants, &spots)));
        }
        snaps
    };

    let without_doing = run_ticks(false);
    let with_doing = run_ticks(true);
    assert_eq!(without_doing, with_doing);

    let bytes_tick_1 = &without_doing[0].0;
    let bytes_repeat_1 = &without_doing[4].0;
    let bytes_repeat_2 = &without_doing[10].0;
    let bytes_no_spot = &without_doing[18].0;
    assert_ne!(bytes_tick_1, bytes_repeat_1);
    assert_ne!(bytes_repeat_1, bytes_repeat_2);
    assert_ne!(bytes_repeat_1, bytes_no_spot);

    // Mid-step decode at tick 4 (inside custom step with non-default CounterState acc == 3).
    let mut reader = StateReader::new(&without_doing[3].0, 1 << 20).unwrap();
    let mut decoded_cursor: Cursor<CounterState, Empty> = Cursor::decode(&mut reader).unwrap();
    assert_eq!(
        decoded_cursor
            .active
            .as_ref()
            .unwrap()
            .frames
            .last()
            .unwrap()
            .step_state
            .acc,
        3
    );

    let mut spots2 = base_spots.clone();
    spots2
        .claim(
            SpotRef {
                owner: Owner::Piece(1),
                index: 0,
            },
            Entity(1),
        )
        .expect("declare routine");
    let mut wants2 = CharacterWants {
        step: decoded_cursor.active.as_ref().unwrap().merged_wants(),
        ..CharacterWants::default()
    };
    let mut pos2 = V::new(n(1), n(0), n(0));
    let mut outbox2 = ActOutbox::default();
    let mut claim_ended2 = Vec::new();
    let no_e = |_: Entity| None;

    for tick in 5..=25 {
        outbox2.clear();
        if let Some(route) = wants2.route() {
            let d = route.target - pos2;
            if d.length() <= n(1) {
                pos2 = route.target;
            } else {
                pos2 = pos2 + d / d.length();
            }
        }
        {
            let input = ActInput {
                character: Entity(1),
                position: pos2,
                tick,
                dt: dt(),
                seed: 7,
                route_status: RouteStatus::None,
                spots: &spots2,
                world: &(),
                entity_place: &no_e,
            };
            act_character(
                &set,
                &input,
                &mut ActState::new(&mut decoded_cursor, &mut wants2, &mut (), &mut outbox2),
            );
        }
        settle_act_pass(
            &set,
            &mut spots2,
            &mut outbox2,
            &mut claim_ended2,
            |s, ob| {
                let inp2 = ActInput {
                    character: Entity(1),
                    position: pos2,
                    tick,
                    dt: dt(),
                    seed: 7,
                    route_status: RouteStatus::None,
                    spots: s,
                    world: &(),
                    entity_place: &no_e,
                };
                finish_character_claim(
                    &set,
                    &inp2,
                    &mut ActState::new(&mut decoded_cursor, &mut wants2, &mut (), ob),
                );
            },
        );
        let world_bytes = encode_world(&decoded_cursor, &wants2, &spots2);
        assert_eq!(
            world_bytes,
            without_doing[usize::try_from(tick - 1).unwrap()].1,
            "tick {tick}"
        );
    }
}

#[test]
fn act_pass_gives_same_digests_with_one_worker_and_many_workers() {
    let set = build_set();
    let mut base_spots = Spots::new();
    base_spots
        .place(
            Owner::Piece(1),
            Pose::at(V::ZERO),
            &[
                Spot::at(V::new(n(2), n(0), n(0)), DRINK),
                Spot::at(V::new(n(4), n(0), n(0)), DRINK),
            ],
        )
        .expect("declare routine");

    let run = |reverse_order: bool| -> Vec<Vec<u8>> {
        let mut spots = base_spots.clone();
        let mut cursors: Vec<Cursor<CounterState, Empty>> = (0..4).map(|_| Cursor::new()).collect();
        let mut wants: Vec<CharacterWants> = (0..4).map(|_| CharacterWants::default()).collect();
        let mut claim_ended = Vec::new();
        let no_e = |_: Entity| None;
        let mut snaps = Vec::new();

        for tick in 1..=10 {
            let mut merged = ActOutbox::default();
            let order: Vec<usize> = if reverse_order {
                (0..4).rev().collect()
            } else {
                (0..4).collect()
            };
            for i in order {
                let mut worker_out = ActOutbox::default();
                let input = ActInput {
                    character: Entity(u32::try_from(i).unwrap()),
                    position: V::ZERO,
                    tick,
                    dt: dt(),
                    seed: 1,
                    route_status: RouteStatus::None,
                    spots: &spots,
                    world: &(),
                    entity_place: &no_e,
                };
                if tick == 1 {
                    start_routine(
                        &set,
                        &input,
                        &mut ActState::new(
                            &mut cursors[i],
                            &mut wants[i],
                            &mut (),
                            &mut worker_out,
                        ),
                        RoutineId::Named(1),
                        About::Nothing,
                        Empty,
                    )
                    .expect("declare routine");
                } else {
                    act_character(
                        &set,
                        &input,
                        &mut ActState::new(
                            &mut cursors[i],
                            &mut wants[i],
                            &mut (),
                            &mut worker_out,
                        ),
                    );
                }
                merged.append(&mut worker_out);
            }
            settle_act_pass(&set, &mut spots, &mut merged, &mut claim_ended, |s, ob| {
                for i in 0..4 {
                    let input = ActInput {
                        character: Entity(u32::try_from(i).unwrap()),
                        position: V::ZERO,
                        tick,
                        dt: dt(),
                        seed: 1,
                        route_status: RouteStatus::None,
                        spots: s,
                        world: &(),
                        entity_place: &no_e,
                    };
                    finish_character_claim(
                        &set,
                        &input,
                        &mut ActState::new(&mut cursors[i], &mut wants[i], &mut (), ob),
                    );
                }
            });
            let mut bytes = StateBytes::new(1 << 16);
            bytes.record(|d| {
                for i in 0..4 {
                    cursors[i].encode(d);
                    wants[i].encode(d);
                }
                spots.encode(d);
            });
            snaps.push(bytes.into_bytes().expect("within limit"));
        }
        snaps
    };

    assert_eq!(run(false), run(true));
}

#[test]
fn consecutive_claims_encode_and_decode_mid_routine_with_per_tick_outbox() {
    let tag = DRINK;
    let mut set: RoutineSet<(), (), Empty, Empty> = RoutineSet::new();
    set.declare(Routine::named(
        1,
        "two_claims",
        vec![
            Step::new(
                "first",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(tag),
                        radius: n(20),
                        least: n(0),
                        owner: Some(Owner::Piece(1)),
                        refuse: None,
                    },
                    keep: false,
                },
            ),
            Step::new(
                "second",
                StepKind::ClaimSpot {
                    target: ClaimTarget::Nearest {
                        tag: Arg::Value(tag),
                        radius: n(20),
                        least: n(0),
                        owner: Some(Owner::Piece(2)),
                        refuse: None,
                    },
                    keep: false,
                },
            ),
            Step::new(
                "hold",
                StepKind::Wait {
                    duration: Arg::Value(2),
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
            &[Spot::at(V::new(n(1), n(0), n(0)), tag)],
        )
        .unwrap();
    let s1 = SpotRef {
        owner: Owner::Piece(1),
        index: 0,
    };
    spots
        .place(
            Owner::Piece(2),
            Pose::at(V::ZERO),
            &[Spot::at(V::new(n(2), n(0), n(0)), tag)],
        )
        .unwrap();
    let s2 = SpotRef {
        owner: Owner::Piece(2),
        index: 0,
    };

    let step_tick =
        |cur: &mut Cursor<Empty, Empty>, w: &mut CharacterWants, sp: &mut Spots, tick: u64| {
            let mut ob = ActOutbox::default();
            let mut ce = Vec::new();
            let inp = crate::support::act_input(
                Entity(1),
                V::ZERO,
                tick,
                RouteStatus::None,
                sp,
                &(),
                &crate::support::no_entity,
            );
            if tick == 1 {
                start_routine(
                    &set,
                    &inp,
                    &mut ActState::new(cur, w, &mut (), &mut ob),
                    RoutineId::Named(1),
                    About::Nothing,
                    Empty,
                )
                .unwrap();
            }
            act_character(&set, &inp, &mut ActState::new(cur, w, &mut (), &mut ob));
            settle_act_pass(&set, sp, &mut ob, &mut ce, |s, ob| {
                let inp_s = crate::support::act_input(
                    Entity(1),
                    V::ZERO,
                    tick,
                    RouteStatus::None,
                    s,
                    &(),
                    &crate::support::no_entity,
                );
                finish_character_claim(&set, &inp_s, &mut ActState::new(cur, w, &mut (), ob));
            });
            assert!(ob.claims.is_empty(), "no stranded claims after settle");
            assert!(ob.releases.is_empty(), "no stranded releases after settle");
            let mut bytes = StateBytes::new(1 << 16);
            bytes.record(|d| {
                cur.encode(d);
                w.encode(d);
                sp.encode(d);
            });
            bytes.into_bytes().expect("within limit")
        };

    let mut cur_a = Cursor::new();
    let mut w_a = CharacterWants::default();
    let mut sp_a = spots.clone();
    let snap1 = step_tick(&mut cur_a, &mut w_a, &mut sp_a, 1);
    assert_eq!(sp_a.holder(s1), None, "s1 must be freed on tick 1");
    assert_eq!(
        sp_a.holder(s2),
        Some(Entity(1)),
        "s2 must be held on tick 1"
    );
    assert!(cur_a.is_running());

    // Decode from the tick-1 snapshot and step both runs through ticks 2..=4.
    let mut reader = StateReader::new(&snap1, 1 << 16).unwrap();
    let mut cur_b: Cursor<Empty, Empty> = Cursor::decode(&mut reader).unwrap();
    let mut w_b = CharacterWants::decode(&mut reader).unwrap();
    let mut sp_b = Spots::decode(&mut reader).unwrap();
    for tick in 2..=4 {
        let a = step_tick(&mut cur_a, &mut w_a, &mut sp_a, tick);
        let b = step_tick(&mut cur_b, &mut w_b, &mut sp_b, tick);
        assert_eq!(a, b, "decoded run diverged on tick {tick}");
    }
    assert!(!cur_a.is_running());
    assert_eq!(sp_a.holder(s2), None);
}
