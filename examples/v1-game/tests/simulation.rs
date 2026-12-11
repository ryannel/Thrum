//! Running-game authority checks after the G2 boundary migration.
#![allow(unsafe_code, reason = "test counting allocator delegates to System")]

use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    hash::{Hash, Hasher},
    num::{NonZeroU32, NonZeroUsize},
};

use thrum_core::{
    ActorId, Origin, PeerId, StableId, WorldEpoch,
    sim::{ExecutionMode, InputFrame, InputFrameError},
};
use v1_game::simulation::{
    Command, ComponentEntity, Ownership, Position, PublishedPage, SimAction, SimConfig, SimError,
    Simulation, SimulationHistory, Velocity,
};
use v1_game::simulation_with_count;

thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
    static ALLOCATIONS: Cell<u64> = const { Cell::new(0) };
}

struct CountingAllocator;

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

// SAFETY: All operations forward their original arguments to System.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        COUNTING.with(|active| {
            if active.get() {
                ALLOCATIONS.with(|count| count.set(count.get() + 1));
            }
        });
        // SAFETY: The same layout is forwarded to System.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: The original pointer and layout are forwarded to System.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        COUNTING.with(|active| {
            if active.get() {
                ALLOCATIONS.with(|count| count.set(count.get() + 1));
            }
        });
        // SAFETY: The original pointer and layout are forwarded to System.
        unsafe { System.realloc(ptr, layout, size) }
    }
}

fn config(capacity: usize) -> SimConfig {
    SimConfig {
        tick_hz: NonZeroU32::new(60).expect("nonzero rate"),
        entity_capacity: capacity,
        peer_capacity: 4,
        actions_per_frame: 8,
        movement_speed: 6.0,
    }
}

fn entity(id: u128, speed: f64) -> ComponentEntity {
    ComponentEntity {
        id: StableId(id),
        position: Position::default(),
        velocity: Velocity([speed, 0.0, 0.0]),
        health: 100,
        ownership: None,
        visual: Some(2),
    }
}

fn whole_world_hash(sim: &Simulation, ids: &[StableId]) -> u64 {
    assert_eq!(ids.len(), sim.len(), "hash must cover every live identity");
    let mut ids = ids.to_vec();
    ids.sort_unstable_by_key(|id| id.0);
    assert!(
        ids.windows(2).all(|pair| pair[0] != pair[1]),
        "hash identities must be unique"
    );
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    // The game capture hashes engine metadata (identity, generations, free
    // order, change ticks, exact presence for every registered column) and
    // every game resource: resource revision, peer bindings, handles,
    // sequences, axes and pending frames. get() below contributes all five
    // declared V1 component values. Excluded: derived pages, per-tick report
    // scratch rebuilt every tick, and intentionally distinct runtime and
    // replay-branch identities.
    sim.capture().hash_authority_metadata(&mut hash);
    sim.len().hash(&mut hash);
    sim.tick().hash(&mut hash);
    for id in ids {
        let handle = sim.handle(id).expect("tracked world identity");
        let row = sim.get(handle).expect("committed world row");
        id.0.hash(&mut hash);
        handle.hash(&mut hash);
        row.position.0.map(f64::to_bits).hash(&mut hash);
        row.velocity.0.map(f64::to_bits).hash(&mut hash);
        row.health.hash(&mut hash);
        row.ownership
            .map(|owner| (owner.peer.0, owner.connection_epoch, owner.actor.0))
            .hash(&mut hash);
        row.visual.hash(&mut hash);
    }
    hash.finish()
}

fn randomized_replay_hashes(mode: ExecutionMode) -> Vec<u64> {
    let mut sim = simulation_with_count(256).expect("four-peer game");
    sim.set_execution_mode(mode);
    let mut history = sim
        .begin_history(NonZeroUsize::new(16).expect("window"))
        .expect("committed endpoint");
    let mut ids = (0..256_u128).map(StableId).collect::<Vec<_>>();
    let mut random = 0x9e37_79b9_7f4a_7c15_u64;
    let mut hashes = Vec::with_capacity(125);
    for (next_id, tick) in (256_u128..).zip(1..=1_000_u64) {
        random = random
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        let churn_index = 8 + usize::try_from(random % 244).expect("small index");
        let old = sim.handle(ids[churn_index]).expect("churned row");
        let replacement = ComponentEntity {
            id: StableId(next_id),
            position: Position([f64::from((random & 127) as u8), 0.0, 0.0]),
            velocity: Velocity([if tick % 3 == 0 { 0.05 } else { 0.0 }, 0.0, 0.0]),
            health: 100,
            ownership: None,
            visual: Some(random & 3),
        };
        let health = sim.handle(ids[4]).expect("health target");
        let commands = [
            Command::Despawn(old),
            Command::Spawn(replacement),
            Command::SetHealth(health, u16::try_from(random & 127).expect("health")),
        ];
        for peer in 1..=4_u64 {
            let mut frame = InputFrame::new(
                Origin {
                    peer: PeerId(peer),
                    connection_epoch: 1,
                    sequence: tick,
                },
                ActorId(peer),
                tick,
                [
                    f32::from(u8::try_from((random >> peer) & 0xff).expect("byte")) / 255.0,
                    0.0,
                    0.0,
                ],
            );
            if peer == 1 && tick % 7 == 0 {
                frame.actions.push(SimAction::Damage(1));
            }
            sim.admit_frame(frame).expect("fresh randomized peer input");
        }
        history.step(&mut sim, &commands).expect("randomized tick");
        ids[churn_index] = StableId(next_id);
        if tick % 8 == 0 {
            let expected = whole_world_hash(&sim, &ids);
            history.rewind(&mut sim, 8).expect("retained eight ticks");
            for _ in 0..8 {
                assert!(history.replay_next(&mut sim).expect("valid retained input"));
            }
            assert_eq!(
                whole_world_hash(&sim, &ids),
                expected,
                "mode {mode:?} tick {tick}"
            );
            hashes.push(expected);
        }
    }
    hashes
}

#[test]
fn thousand_randomized_world_ticks_replay_identically_in_serial_and_rayon() {
    // Proves a route across threads, so it asks for its own width (GATE-TIME WP35).
    four_wide(|| {
        assert_eq!(
            randomized_replay_hashes(ExecutionMode::Serial),
            randomized_replay_hashes(ExecutionMode::RayonForced),
        );
    });
}

#[test]
fn repeated_mover_preimages_restore_the_first_state_and_replay() {
    // Proves a route across threads, so it asks for its own width (GATE-TIME WP35).
    four_wide(|| {
        for mode in [ExecutionMode::Serial, ExecutionMode::RayonForced] {
            let mut sim = simulation_with_count(256).expect("game");
            sim.set_execution_mode(mode);
            let ids = (0..256_u128).map(StableId).collect::<Vec<_>>();
            let before = whole_world_hash(&sim, &ids);
            let mut history = sim
                .begin_history(NonZeroUsize::new(16).expect("window"))
                .expect("history");
            for _ in 0..8 {
                history.step(&mut sim, &[]).expect("moving tick");
            }
            let after = whole_world_hash(&sim, &ids);
            assert_ne!(before, after, "mode {mode:?} did not exercise movement");
            history.rewind(&mut sim, 8).expect("eight-tick rewind");
            assert_eq!(whole_world_hash(&sim, &ids), before, "mode {mode:?}");
            for _ in 0..8 {
                assert!(history.replay_next(&mut sim).expect("retained tick"));
            }
            assert_eq!(whole_world_hash(&sim, &ids), after, "mode {mode:?}");
        }
    });
}

#[test]
fn rewind_after_partial_replay_retains_the_remaining_future() {
    let mut sim = simulation_with_count(32).expect("game");
    let ids = (0..32_u128).map(StableId).collect::<Vec<_>>();
    let mut history = sim
        .begin_history(NonZeroUsize::new(16).expect("window"))
        .expect("history");
    for _ in 0..8 {
        history.step(&mut sim, &[]).expect("record");
    }
    let expected = whole_world_hash(&sim, &ids);
    history.rewind(&mut sim, 4).expect("first rewind");
    for _ in 0..2 {
        assert!(history.replay_next(&mut sim).expect("first replay"));
    }
    history.rewind(&mut sim, 2).expect("second rewind");
    for _ in 0..4 {
        assert!(history.replay_next(&mut sim).expect("retained replay"));
    }
    assert!(!history.replay_next(&mut sim).expect("future exhausted"));
    assert_eq!(whole_world_hash(&sim, &ids), expected);
}

#[test]
fn corrected_retained_peer_input_matches_the_straight_player_row() {
    let mut predicted = simulation_with_count(4).expect("predicted game");
    let mut straight = simulation_with_count(4).expect("straight game");
    let mut history = predicted
        .begin_history(NonZeroUsize::new(16).expect("window"))
        .expect("history");
    let player = StableId(3);
    for tick in 1..=8 {
        let origin = Origin {
            peer: PeerId(1),
            connection_epoch: 1,
            sequence: tick,
        };
        let predicted_frame = InputFrame::new(origin, ActorId(1), tick, [0.25, 0.0, 0.0]);
        let straight_frame = InputFrame::new(
            origin,
            ActorId(1),
            tick,
            [if tick == 1 { 1.0 } else { 0.25 }, 0.0, 0.0],
        );
        predicted
            .admit_frame(predicted_frame)
            .expect("predicted input");
        straight
            .admit_frame(straight_frame)
            .expect("corrected input");
        history.step(&mut predicted, &[]).expect("recorded tick");
        straight.step(&[]).expect("straight tick");
    }
    history
        .rewind(&mut predicted, 8)
        .expect("rewind to correction");
    let corrected = InputFrame::new(
        Origin {
            peer: PeerId(1),
            connection_epoch: 1,
            sequence: 1,
        },
        ActorId(1),
        1,
        [1.0, 0.0, 0.0],
    );
    let mut invalid = corrected.clone();
    invalid.actor = ActorId(2);
    assert_eq!(
        history.amend_input(&predicted, invalid),
        Err(SimError::InvalidInput)
    );
    history
        .amend_input(&predicted, corrected)
        .expect("valid correction");
    for _ in 0..8 {
        assert!(
            history
                .replay_next(&mut predicted)
                .expect("retained replay")
        );
    }
    let predicted_row = predicted
        .get(predicted.handle(player).expect("predicted player"))
        .expect("predicted row");
    let straight_row = straight
        .get(straight.handle(player).expect("straight player"))
        .expect("straight row");
    assert_eq!(predicted_row, straight_row);
    let ids = (0..4_u128).map(StableId).collect::<Vec<_>>();
    assert_eq!(
        whole_world_hash(&predicted, &ids),
        whole_world_hash(&straight, &ids),
        "corrected replay differs from a straight run in world metadata or component values"
    );
    assert_eq!(predicted.tick(), 8);
    assert_eq!(
        predicted
            .published_page()
            .expect("corrected page")
            .id()
            .tick,
        8
    );
}

fn correction_frame(peer: u64, tick: u64, corrected: bool) -> InputFrame<SimAction> {
    let correction = corrected && peer == 2 && tick == 5;
    let mut frame = InputFrame::new(
        Origin {
            peer: PeerId(peer),
            connection_epoch: 1,
            sequence: tick,
        },
        ActorId(peer),
        tick,
        if correction {
            [0.75, -0.25, 0.0]
        } else {
            [0.25, 0.0, 0.0]
        },
    );
    if peer == 1 {
        frame.actions.push(SimAction::Damage(1));
    }
    if correction {
        frame.actions.push(SimAction::Impulse([0.125, 0.0, 0.0]));
        frame.actions.push(SimAction::Damage(2));
    }
    frame
}

#[test]
fn ten_thousand_entity_retained_correction_matches_the_straight_complete_world() {
    // Proves a route across threads, so it asks for its own width (GATE-TIME WP35).
    four_wide(|| {
        let ids = (0..10_000_u128).map(StableId).collect::<Vec<_>>();
        let mut reversed_ids = ids.clone();
        reversed_ids.reverse();
        for mode in [ExecutionMode::Serial, ExecutionMode::RayonForced] {
            let mut predicted = simulation_with_count(10_000).expect("predicted 10k game");
            let mut straight = simulation_with_count(10_000).expect("straight corrected 10k game");
            predicted.set_execution_mode(mode);
            straight.set_execution_mode(mode);
            let mut history = predicted
                .begin_history(NonZeroUsize::new(16).expect("retained window"))
                .expect("history");
            for tick in 1..=12 {
                for peer in 1..=4 {
                    predicted
                        .admit_frame(correction_frame(peer, tick, false))
                        .expect("predicted peer input");
                    straight
                        .admit_frame(correction_frame(peer, tick, true))
                        .expect("straight corrected peer input");
                }
                let health = 80 + u16::try_from(tick).expect("bounded tick");
                let velocity = Velocity([if tick % 2 == 0 { 0.0 } else { 0.5 }, 0.0, 0.0]);
                // A non-peer health row and an initially static mover exercise
                // unrelated values and Velocity insertion/removal during replay.
                let predicted_commands = [
                    Command::SetHealth(predicted.handle(StableId(7)).expect("health row"), health),
                    Command::SetVelocity(
                        predicted.handle(StableId(1_700)).expect("static row"),
                        velocity,
                    ),
                ];
                let straight_commands = [
                    Command::SetHealth(straight.handle(StableId(7)).expect("health row"), health),
                    Command::SetVelocity(
                        straight.handle(StableId(1_700)).expect("static row"),
                        velocity,
                    ),
                ];
                history
                    .step(&mut predicted, &predicted_commands)
                    .expect("retained complete tick");
                straight
                    .step(&straight_commands)
                    .expect("straight complete tick");
            }
            assert_ne!(
                whole_world_hash(&predicted, &ids),
                whole_world_hash(&straight, &reversed_ids),
                "correction must change the endpoint in {mode:?}"
            );
            history
                .rewind(&mut predicted, 8)
                .expect("retain and rewind exactly eight ticks");
            assert_eq!(predicted.tick(), 4);
            history
                .amend_input(&predicted, correction_frame(2, 5, true))
                .expect("amend one retained peer input");
            for _ in 0..8 {
                assert!(
                    history
                        .replay_next(&mut predicted)
                        .expect("corrected retained replay")
                );
            }
            assert!(
                !history
                    .replay_next(&mut predicted)
                    .expect("future exhausted")
            );
            assert_eq!(
                (predicted.tick(), straight.tick(), predicted.len()),
                (12, 12, 10_000)
            );
            assert_eq!(
                whole_world_hash(&predicted, &ids),
                whole_world_hash(&straight, &reversed_ids),
                "10k corrected world differs in component values/presence, identities or authority metadata in {mode:?}"
            );
            let corrected_page = predicted
                .published_page()
                .expect("final reconstructed publication");
            let straight_page = straight.published_page().expect("straight publication");
            assert_eq!(corrected_page.id(), straight_page.id());
            assert_eq!(corrected_page.len(), 10_000);
            assert_ne!(
                corrected_page.timeline(),
                straight_page.timeline(),
                "replay branch identity remains distinct"
            );
            corrected_page.visit(|handle, id, position, visual| {
                assert_eq!(straight_page.handle(handle.slot), Some(handle));
                assert_eq!(straight_page.stable_id(handle.slot), Some(id));
                assert_eq!(straight_page.position(handle), Some(position));
                assert_eq!(straight_page.visual(handle), visual);
            });
        }
    });
}

#[test]
fn rejected_retained_correction_keeps_original_replay_record() {
    let mut sim = simulation_with_count(4).expect("game");
    let mut history = sim
        .begin_history(NonZeroUsize::new(4).expect("window"))
        .expect("history");
    let original = InputFrame::new(
        Origin {
            peer: PeerId(1),
            connection_epoch: 1,
            sequence: 1,
        },
        ActorId(1),
        1,
        [0.25, 0.0, 0.0],
    );
    sim.admit_frame(original.clone()).expect("input");
    history.step(&mut sim, &[]).expect("recorded tick");
    let player = sim.handle(StableId(3)).expect("controlled player");
    let expected = sim.get(player).expect("original endpoint");
    history.rewind(&mut sim, 1).expect("rewind");
    let mut invalid = original;
    invalid.axes = [2.0, 0.0, 0.0];
    assert_eq!(
        history.amend_input(&sim, invalid),
        Err(SimError::InvalidInput)
    );
    assert!(
        history
            .replay_next(&mut sim)
            .expect("original retained input")
    );
    assert_eq!(sim.get(player).expect("replayed endpoint"), expected);
}

#[test]
fn replay_publishes_only_the_final_reconstructed_tick() {
    let mut sim = simulation_with_count(32).expect("game");
    let mut history = sim
        .begin_history(NonZeroUsize::new(8).expect("window"))
        .expect("history");
    for _ in 0..4 {
        history.step(&mut sim, &[]).expect("record");
    }
    history.rewind(&mut sim, 4).expect("branch point");
    for tick in 1..=4 {
        assert!(history.replay_next(&mut sim).expect("replay"));
        assert_eq!(sim.has_current_page(), tick == 4);
    }
    assert_eq!(sim.published_page().expect("final page").id().tick, 4);
}

#[test]
fn rewind_patch_restores_changed_peer_health_and_velocity() {
    let mut sim = simulation_with_count(4).expect("four-peer game");
    let player = sim.handle(StableId(3)).expect("controlled row");
    let mut history = sim
        .begin_history(NonZeroUsize::new(4).expect("window"))
        .expect("history");
    let mut frame = InputFrame::new(
        Origin {
            peer: PeerId(1),
            connection_epoch: 1,
            sequence: 1,
        },
        ActorId(1),
        1,
        [1.0, 0.0, 0.0],
    );
    frame.actions.push(SimAction::Damage(7));
    sim.admit_frame(frame).expect("input");
    history.step(&mut sim, &[]).expect("changed tick");
    history.step(&mut sim, &[]).expect("later tick");
    assert_eq!(
        sim.published_page().expect("future").health(player),
        Some(93)
    );
    history.rewind(&mut sim, 2).expect("rewind");
    let patched = sim.published_page().expect("inverse page");
    assert_eq!(patched.health(player), Some(100));
    assert_eq!(patched.velocity(player), Some(Velocity::default()));
    assert!(patched.dirty().health().contains(&player.slot));
    assert!(patched.dirty().velocity().contains(&player.slot));
}

#[test]
fn failed_game_tick_preserves_input_and_page_then_churn_reuses_checked_slot() {
    let mut sim = Simulation::new(WorldEpoch(9), config(2)).expect("game");
    let owned = Ownership {
        peer: PeerId(1),
        connection_epoch: 1,
        actor: ActorId(1),
    };
    let mut player = entity(1, 0.0);
    player.ownership = Some(owned);
    let player_handle = sim.seed(player).expect("player");
    let old = sim.seed(entity(2, 1.0)).expect("mover");
    sim.register_peer(owned, player_handle).expect("binding");
    let retained = sim.published_page().expect("baseline");
    let mut frame = InputFrame::new(
        Origin {
            peer: owned.peer,
            connection_epoch: owned.connection_epoch,
            sequence: 1,
        },
        owned.actor,
        1,
        [1.0, 0.0, 0.0],
    );
    frame.actions.push(SimAction::Damage(7));
    sim.admit_frame(frame).expect("admitted frame");
    assert_eq!(
        sim.step(&[Command::SetPosition(old, Position([f64::NAN, 0.0, 0.0]))]),
        Err(SimError::NonFinite)
    );
    assert_eq!(sim.tick(), 0);
    assert_eq!(retained.id().tick, 0);
    assert_eq!(sim.get(player_handle).expect("player").health, 100);
    assert_eq!(
        sim.get(player_handle)
            .expect("tentative input rolled back")
            .velocity,
        Velocity::default()
    );

    let committed = sim
        .step(&[Command::Despawn(old), Command::Spawn(entity(3, 2.0))])
        .expect("whole tick");
    assert_eq!(committed.tick, 1);
    assert_eq!(committed.committed_inputs.len(), 1);
    let replacement = sim.handle(StableId(3)).expect("new entity");
    assert_eq!(replacement.slot, old.slot);
    assert_ne!(replacement.generation, old.generation);
    assert_eq!(sim.get(old), Err(SimError::InvalidHandle));
    assert_eq!(sim.get(player_handle).expect("player").health, 93);
    assert_eq!(retained.stable_id(old.slot), Some(StableId(2)));
    let current = sim.published_page().expect("committed page");
    assert_eq!(current.stable_id(old.slot), Some(StableId(3)));
    assert_eq!(current.id().tick, 1);
}

#[test]
fn damage_then_health_command_rewinds_to_the_original_value() {
    let mut sim = Simulation::new(WorldEpoch(91), config(1)).expect("game");
    let owner = Ownership {
        peer: PeerId(1),
        connection_epoch: 1,
        actor: ActorId(1),
    };
    let mut player = entity(1, 0.0);
    player.ownership = Some(owner);
    let handle = sim.seed(player).expect("owned player");
    sim.register_peer(owner, handle).expect("peer binding");
    let mut history = sim
        .begin_history(NonZeroUsize::new(4).expect("window"))
        .expect("history");
    let mut input = InputFrame::new(
        Origin {
            peer: owner.peer,
            connection_epoch: 1,
            sequence: 1,
        },
        owner.actor,
        1,
        [0.0; 3],
    );
    input.actions.push(SimAction::Damage(7));
    sim.admit_frame(input).expect("input");
    history
        .step(&mut sim, &[Command::SetHealth(handle, 80)])
        .expect("damage then command");
    assert_eq!(sim.get(handle).expect("committed player").health, 80);
    assert_eq!(sim.published_page().expect("page").health(handle), Some(80));
    history.rewind(&mut sim, 1).expect("rewind");
    assert_eq!(sim.get(handle).expect("restored player").health, 100);
    assert!(history.replay_next(&mut sim).expect("replay"));
    assert_eq!(sim.get(handle).expect("replayed player").health, 80);
}

#[test]
fn ten_thousand_running_game_ticks_reuse_allocations() {
    let mut sim = Simulation::new(WorldEpoch(4), config(10_000)).expect("game");
    for index in 0usize..10_000 {
        let speed = if index < 1_500 { 1.0 } else { 0.0 };
        sim.seed(entity(index as u128, speed)).expect("seed");
    }
    for _ in 0..60 {
        sim.step(&[]).expect("warmup");
    }
    COUNTING.with(|active| active.set(true));
    for _ in 0..100 {
        sim.step(&[]).expect("steady tick");
    }
    COUNTING.with(|active| active.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    assert_eq!(sim.tick(), 160);
    assert_eq!(sim.published_page().expect("page").len(), 10_000);
}

#[test]
fn warmed_spawn_churn_reuses_tick_storage() {
    let mut sim = Simulation::new(WorldEpoch(18), config(2)).expect("game");
    let mut old = sim.seed(entity(1, 1.0)).expect("mover");
    for next_id in 2..22 {
        sim.step(&[Command::Despawn(old), Command::Spawn(entity(next_id, 1.0))])
            .expect("warm churn");
        old = sim.handle(StableId(next_id)).expect("new handle");
    }
    ALLOCATIONS.with(|count| count.set(0));
    COUNTING.with(|active| active.set(true));
    for next_id in 22..122 {
        sim.step(&[Command::Despawn(old), Command::Spawn(entity(next_id, 1.0))])
            .expect("steady churn");
        old = sim.handle(StableId(next_id)).expect("new handle");
    }
    COUNTING.with(|active| active.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
}

#[test]
fn ten_thousand_recorded_churn_ticks_reuse_undo_and_page_storage() {
    let mut sim = simulation_with_count(10_000).expect("running fixture");
    let mut history = sim
        .begin_history(NonZeroUsize::new(16).expect("window"))
        .expect("history");
    let mut id = StableId(9_995);
    let mut handle = sim.handle(id).expect("static churn target");
    for iteration in 0..200_u128 {
        let replacement = ComponentEntity {
            id: StableId(10_001 + iteration),
            position: Position::default(),
            velocity: Velocity::default(),
            health: 100,
            ownership: None,
            visual: Some(1),
        };
        if iteration == 100 {
            ALLOCATIONS.with(|count| count.set(0));
            COUNTING.with(|active| active.set(true));
        }
        history
            .step(
                &mut sim,
                &[Command::Despawn(handle), Command::Spawn(replacement)],
            )
            .expect("recorded churn tick");
        id = replacement.id;
        handle = sim.handle(id).expect("replacement handle");
    }
    COUNTING.with(|active| active.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    assert_eq!(sim.published_page().expect("latest page").len(), 10_000);
}

#[test]
fn capture_after_churn_replays_input_and_structure_to_the_same_endpoint() {
    // Proves a route across threads, so it asks for its own width (GATE-TIME WP35).
    four_wide(|| {
        let mut sim = Simulation::new(WorldEpoch(12), config(3)).expect("game");
        let owned = Ownership {
            peer: PeerId(5),
            connection_epoch: 2,
            actor: ActorId(9),
        };
        let mut player = entity(1, 0.0);
        player.ownership = Some(owned);
        let player_handle = sim.seed(player).expect("player");
        let old = sim.seed(entity(2, 1.0)).expect("mover");
        sim.register_peer(owned, player_handle).expect("binding");
        sim.step(&[Command::Despawn(old), Command::Spawn(entity(3, 2.0))])
            .expect("churn before capture");
        let replacement = sim.handle(StableId(3)).expect("replacement");
        let capture = sim.capture();
        let mut input = InputFrame::new(
            Origin {
                peer: owned.peer,
                connection_epoch: owned.connection_epoch,
                sequence: 8,
            },
            owned.actor,
            2,
            [1.0, 0.0, 0.0],
        );
        input.actions.push(SimAction::Damage(11));
        let replay = |sim: &mut Simulation| {
            sim.admit_frame(input.clone()).expect("same admitted input");
            sim.step(&[Command::SetVelocity(replacement, Velocity([3.0, 0.0, 0.0]))])
                .expect("resolved velocity");
            sim.step(&[
                Command::Despawn(replacement),
                Command::Spawn(entity(4, 4.0)),
            ])
            .expect("second churn");
            let page = sim.published_page().expect("endpoint");
            let mut rows = Vec::new();
            page.visit(|handle, id, position, visual| {
                rows.push((id, handle, position, page.health(handle), visual));
            });
            (
                page.id(),
                rows,
                page.dirty().position().to_vec(),
                page.dirty().velocity().to_vec(),
                page.dirty().health().to_vec(),
                page.dirty().structural().to_vec(),
                page.structural_events().to_vec(),
            )
        };
        let expected = replay(&mut sim);
        sim.restore(&capture).expect("compatible committed capture");
        sim.set_execution_mode(ExecutionMode::RayonForced);
        assert_eq!(sim.tick(), 1);
        assert_eq!(sim.handle(StableId(3)), Some(replacement));
        assert_eq!(sim.get(old), Err(SimError::InvalidHandle));
        assert_eq!(replay(&mut sim), expected);
    });
}

#[test]
fn rolling_history_reuses_deltas_and_replays_after_churn() {
    let mut sim = Simulation::new(WorldEpoch(24), config(3)).expect("game");
    let owned = Ownership {
        peer: PeerId(2),
        connection_epoch: 1,
        actor: ActorId(7),
    };
    let mut player = entity(1, 0.0);
    player.ownership = Some(owned);
    let player_handle = sim.seed(player).expect("player");
    let old = sim.seed(entity(2, 1.0)).expect("mover");
    sim.register_peer(owned, player_handle).expect("peer");
    let mut history = sim
        .begin_history(NonZeroUsize::new(4).expect("window"))
        .expect("committed endpoint");
    history
        .step(
            &mut sim,
            &[Command::Despawn(old), Command::Spawn(entity(3, 2.0))],
        )
        .expect("churn");
    let replacement = sim.handle(StableId(3)).expect("replacement");
    let mut frame = InputFrame::new(
        Origin {
            peer: owned.peer,
            connection_epoch: 1,
            sequence: 1,
        },
        owned.actor,
        2,
        [1.0, 0.0, 0.0],
    );
    frame.actions.push(SimAction::Damage(9));
    sim.admit_frame(frame).expect("admitted");
    history.step(&mut sim, &[]).expect("input tick");
    for _ in 0..2 {
        history.step(&mut sim, &[]).expect("moving tick");
    }
    let target = sim.tick();
    assert_eq!(target, 4);
    let at_target = sim.published_page().expect("target endpoint");
    let command = Command::SetVelocity(replacement, Velocity([3.0, 0.0, 0.0]));
    history.step(&mut sim, &[command]).expect("future tick");
    let expected = sim.published_page().expect("future page");
    history.step(&mut sim, &[]).expect("advance window");
    assert_eq!((history.oldest_tick(), history.latest_tick()), (2, 6));
    history
        .rewind(
            &mut sim,
            usize::try_from(history.latest_tick() - target).expect("retained count"),
        )
        .expect("retained endpoint");
    let patched = sim.published_page().expect("rewound endpoint");
    assert!(!patched.is_baseline());
    assert_eq!(patched.id().tick, target);
    let mut original_rows = Vec::new();
    at_target.visit(|handle, id, position, visual| {
        original_rows.push((handle, id, position, visual));
    });
    let mut restored_rows = Vec::new();
    patched.visit(|handle, id, position, visual| {
        restored_rows.push((handle, id, position, visual));
    });
    assert_eq!(restored_rows, original_rows);
    assert_eq!(patched.len(), at_target.len());
    assert_eq!(sim.tick(), 4);
    history.step(&mut sim, &[command]).expect("replayed future");
    let actual = sim.published_page().expect("replayed page");
    assert_eq!(actual.position(replacement), expected.position(replacement));
    assert_eq!(actual.velocity(replacement), expected.velocity(replacement));
    assert_eq!(actual.health(player_handle), expected.health(player_handle));
    assert_eq!(actual.structural_events(), expected.structural_events());
    assert_eq!(history.latest_tick(), 5);
}

#[test]
fn rewind_with_every_page_leased_keeps_authority_live_and_defers_view() {
    let mut sim = Simulation::new(WorldEpoch(31), config(1)).expect("game");
    sim.seed(entity(1, 0.0)).expect("entity");
    let mut history = sim
        .begin_history(NonZeroUsize::new(8).expect("window"))
        .expect("committed endpoint");
    let mut held = vec![sim.published_page().expect("tick zero")];
    for _ in 0..3 {
        history.step(&mut sim, &[]).expect("tick");
        held.push(sim.published_page().expect("held page"));
    }
    ALLOCATIONS.with(|count| count.set(0));
    COUNTING.with(|active| active.set(true));
    history
        .rewind(
            &mut sim,
            usize::try_from(history.latest_tick() - 1).expect("retained count"),
        )
        .expect("authority rewind");
    COUNTING.with(|active| active.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    assert!(!sim.has_current_page());
    assert!(matches!(
        sim.published_page(),
        Err(SimError::PublicationBusy)
    ));
    history.step(&mut sim, &[]).expect("authority advances");
    assert_eq!(sim.tick(), 2);
    drop(held);
    let first = sim.published_page().expect("released page catch-up");
    assert_eq!(first.id().tick, 2);
    assert!(!first.is_baseline());
}

#[test]
fn rolling_history_has_bounded_reused_storage_at_game_scales() {
    for count in [10_000, 100_000] {
        let mut sim = simulation_with_count(count).expect("game fixture");
        let full_bytes = sim.capture().reserved_bytes();
        let mut history = sim
            .begin_history(NonZeroUsize::new(64).expect("window"))
            .expect("committed endpoint");
        for _ in 0..65 {
            history.step(&mut sim, &[]).expect("warm tick");
        }
        let retained_bytes = history.reserved_bytes();
        assert!(retained_bytes < full_bytes * 6);
        ALLOCATIONS.with(|count| count.set(0));
        COUNTING.with(|active| active.set(true));
        for _ in 0..100 {
            history.step(&mut sim, &[]).expect("steady tick");
        }
        COUNTING.with(|active| active.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        let target = history.latest_tick() - 8;
        ALLOCATIONS.with(|count| count.set(0));
        COUNTING.with(|active| active.set(true));
        history
            .rewind(
                &mut sim,
                usize::try_from(history.latest_tick() - target).expect("retained count"),
            )
            .expect("eight retained ticks restore");
        COUNTING.with(|active| active.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        assert_eq!(sim.tick(), target);
    }
}

#[test]
fn rolling_history_refuses_a_divergent_same_tick_future() {
    let mut sim = Simulation::new(WorldEpoch(30), config(2)).expect("game");
    let moving = sim.seed(entity(1, 1.0)).expect("moving entity");
    let mut history = sim
        .begin_history(NonZeroUsize::new(4).expect("window"))
        .expect("committed endpoint");
    history.step(&mut sim, &[]).expect("tick one");
    let saved = sim.capture();
    history
        .step(
            &mut sim,
            &[Command::SetVelocity(moving, Velocity([2.0, 0.0, 0.0]))],
        )
        .expect("first future");
    sim.restore(&saved).expect("branch point");
    sim.step(&[Command::SetVelocity(moving, Velocity([3.0, 0.0, 0.0]))])
        .expect("divergent future");
    assert_eq!(sim.tick(), history.latest_tick());
    assert_eq!(history.step(&mut sim, &[]), Err(SimError::InvalidSnapshot));
    assert_eq!(
        history.rewind(
            &mut sim,
            usize::try_from(history.latest_tick() - 1).expect("retained count")
        ),
        Err(SimError::InvalidSnapshot)
    );
    assert_eq!(history.latest_tick(), 2);
}

#[test]
fn leased_pages_drop_publication_but_never_block_authority_or_lose_recovery_baseline() {
    let mut sim = Simulation::new(WorldEpoch(15), config(2)).expect("game");
    let owned = Ownership {
        peer: PeerId(3),
        connection_epoch: 1,
        actor: ActorId(3),
    };
    let mut body = entity(1, 0.0);
    body.ownership = Some(owned);
    let handle = sim.seed(body).expect("body");
    sim.seed(entity(2, 0.0)).expect("second body");
    sim.register_peer(owned, handle).expect("peer");
    let zero = sim.published_page().expect("baseline");
    sim.step(&[]).expect("tick one");
    let one = sim.published_page().expect("tick one page");
    sim.step(&[]).expect("tick two");
    let two = sim.published_page().expect("tick two page");
    sim.step(&[]).expect("tick three");
    let three = sim.published_page().expect("tick three page");
    let input = InputFrame::<SimAction>::new(
        Origin {
            peer: owned.peer,
            connection_epoch: owned.connection_epoch,
            sequence: 1,
        },
        owned.actor,
        4,
        [1.0, 0.0, 0.0],
    );
    sim.admit_frame(input)
        .expect("publication pressure does not block input");
    sim.step(&[])
        .expect("tick four commits without a free page");
    assert_eq!(sim.tick(), 4);
    assert!(!sim.has_current_page());
    assert!(matches!(
        sim.published_page(),
        Err(SimError::PublicationBusy)
    ));
    let second = sim.handle(StableId(2)).expect("second handle");
    sim.step(&[Command::Despawn(second)])
        .expect("churn commits while pages are held");
    sim.step(&[Command::Spawn(entity(3, 0.0))])
        .expect("replacement commits while pages are held");
    assert_eq!(sim.tick(), 6);
    assert_eq!(zero.id().tick, 0);
    assert_eq!(one.id().tick, 1);
    assert_eq!(two.id().tick, 2);
    assert_eq!(three.id().tick, 3);
    drop(zero);
    let recovered = sim.published_page().expect("zero-tick recovery page");
    assert_eq!(sim.tick(), 6, "recovery cannot apply the tick twice");
    assert_eq!(recovered.id().tick, 6);
    assert!(!recovered.is_baseline());
    assert_eq!(recovered.len(), 2);
    assert!(recovered.position(handle).expect("moving body").0[0] > 0.0);
    assert!(recovered.stable_id(second.slot).is_some());
    assert_eq!(recovered.stable_id(second.slot), Some(StableId(3)));
    assert_eq!(recovered.dirty().position().len(), 2);
    assert_eq!(recovered.structural_events().len(), 2);
    drop(one);
    sim.step(&[]).expect("authority continues after release");
    assert_eq!(sim.tick(), 7);
    assert!(!sim.published_page().expect("adjacent page").is_baseline());
    assert_eq!(two.id().tick, 2);
    assert_eq!(three.id().tick, 3);
}

#[test]
fn restore_with_every_old_page_leased_keeps_old_views_and_publishes_a_new_baseline() {
    let mut sim = Simulation::new(WorldEpoch(16), config(2)).expect("game");
    let handle = sim.seed(entity(1, 0.0)).expect("body");
    let old = std::array::from_fn::<_, 4, _>(|index| {
        if index != 0 {
            sim.step(&[Command::SetPosition(
                handle,
                Position([index as f64, 0.0, 0.0]),
            )])
            .expect("next tick");
        }
        sim.published_page().expect("held endpoint")
    });
    let saved = sim.capture();
    sim.step(&[Command::SetPosition(handle, Position([9.0, 0.0, 0.0]))])
        .expect("unpublished future tick");
    sim.restore(&saved).expect("restore with full old ring");
    let current = sim.published_page().expect("new baseline");
    assert!(current.is_baseline());
    assert_eq!(current.id().tick, 3);
    assert_eq!(current.position(handle).expect("restored body").0[0], 3.0);
    for (tick, page) in old.iter().enumerate() {
        assert_eq!(page.id().tick, tick as u64);
        assert_eq!(page.position(handle).expect("old body").0[0], tick as f64);
    }
}

#[test]
fn restore_rebuilds_warm_unleased_pages_from_cold_authority() {
    let mut sim = Simulation::new(WorldEpoch(160), config(1)).expect("game");
    let handle = sim.seed(entity(1, 0.0)).expect("body");
    sim.published_page().expect("initial page");
    sim.step(&[Command::SetPosition(handle, Position([1.0, 0.0, 0.0]))])
        .expect("saved tick");
    let saved = sim.capture();
    sim.step(&[Command::SetPosition(handle, Position([9.0, 0.0, 0.0]))])
        .expect("future tick");
    sim.restore(&saved).expect("cold restore");
    let restored = sim.published_page().expect("restored baseline");
    assert_eq!(restored.position(handle), Some(Position([1.0, 0.0, 0.0])));
    assert!(restored.is_baseline());
}

#[test]
fn delayed_publication_retains_adjacent_previous_transform() {
    let mut sim = Simulation::new(WorldEpoch(161), config(1)).expect("game");
    let handle = sim.seed(entity(1, 1.0)).expect("mover");
    let held = std::array::from_fn::<_, 4, _>(|index| {
        if index != 0 {
            sim.step(&[]).expect("published tick");
        }
        sim.published_page().expect("held page")
    });
    let previous = sim.get(handle).expect("live body").position;
    sim.step(&[]).expect("authority tick while pages are held");
    assert!(!sim.has_current_page());
    drop(held);
    let recovered = sim.published_page().expect("delayed publication");
    assert_eq!(recovered.id().tick, 4);
    assert_eq!(recovered.previous_position(handle), Some(previous));
}

#[test]
fn recorded_delayed_publication_retains_adjacent_previous_transform() {
    let mut sim = Simulation::new(WorldEpoch(162), config(1)).expect("game");
    let handle = sim.seed(entity(1, 1.0)).expect("mover");
    let mut history = sim
        .begin_history(NonZeroUsize::new(8).expect("window"))
        .expect("history");
    let held = std::array::from_fn::<_, 4, _>(|index| {
        if index != 0 {
            history.step(&mut sim, &[]).expect("published history tick");
        }
        sim.published_page().expect("held page")
    });
    let previous = sim.get(handle).expect("live body").position;
    history.step(&mut sim, &[]).expect("recorded delayed tick");
    drop(held);
    let recovered = sim.published_page().expect("delayed recorded page");
    assert_eq!(recovered.previous_position(handle), Some(previous));
}

#[test]
fn mover_index_tracks_velocity_replacement_and_history_replay() {
    let mut sim = Simulation::new(WorldEpoch(163), config(1)).expect("game");
    let handle = sim.seed(entity(1, 0.0)).expect("static body");
    let mut history = sim
        .begin_history(NonZeroUsize::new(8).expect("window"))
        .expect("history");
    history
        .step(
            &mut sim,
            &[Command::SetVelocity(handle, Velocity([3.0, 0.0, 0.0]))],
        )
        .expect("start moving");
    let started = sim.get(handle).expect("mover").position;
    history.step(&mut sim, &[]).expect("moving tick");
    let moved = sim.get(handle).expect("mover").position;
    assert!(moved.0[0] > started.0[0]);
    history
        .step(
            &mut sim,
            &[Command::SetVelocity(handle, Velocity::default())],
        )
        .expect("stop moving");
    let stopped = sim.get(handle).expect("stopped body").position;
    history.step(&mut sim, &[]).expect("stationary tick");
    assert_eq!(sim.get(handle).expect("stationary body").position, stopped);
    history
        .rewind(&mut sim, 3)
        .expect("rewind to moving branch");
    for _ in 0..3 {
        assert!(history.replay_next(&mut sim).expect("replay"));
    }
    assert_eq!(
        sim.get(handle).expect("replayed static body").position,
        stopped
    );
}

#[test]
fn old_page_reuse_after_journal_horizon_refreshes_membership_without_a_baseline() {
    let mut sim = Simulation::new(WorldEpoch(31), config(2)).expect("game");
    let old = sim.seed(entity(1, 1.0)).expect("mover");
    sim.seed(entity(2, 0.0)).expect("static");
    let held = sim.published_page().expect("tick-zero page");
    for _ in 0..6 {
        sim.step(&[]).expect("advance while old page held");
    }
    sim.step(&[Command::Despawn(old), Command::Spawn(entity(3, 2.0))])
        .expect("change membership beyond held page horizon");
    let replacement = sim.handle(StableId(3)).expect("replacement");
    assert_eq!(replacement.slot, old.slot);
    drop(held);
    for _ in 0..8 {
        sim.step(&[]).expect("reuse old page");
        let page = sim.published_page().expect("published endpoint");
        assert!(!page.is_baseline(), "adjacent endpoints remain incremental");
        assert_eq!(page.stable_id(old.slot), Some(StableId(3)));
        assert_eq!(
            page.position(replacement),
            Some(sim.get(replacement).expect("live").position)
        );
    }
}

#[test]
fn four_tick_page_catch_up_keeps_old_lease_and_current_dirty_flags() {
    let mut sim = Simulation::new(WorldEpoch(32), config(1)).expect("game");
    let old = sim.seed(entity(1, 1.0)).expect("mover");
    drop(sim.published_page().expect("tick-zero page"));
    sim.step(&[]).expect("first tick");
    let held = sim.published_page().expect("immutable tick-one lease");
    let held_position = held.position(old).expect("old body");
    sim.step(&[Command::Despawn(old), Command::Spawn(entity(2, 2.0))])
        .expect("same-slot churn");
    let replacement = sim.handle(StableId(2)).expect("replacement");
    sim.step(&[]).expect("third tick");
    sim.step(&[]).expect("reuse tick-zero page at tick four");
    let current = sim.published_page().expect("caught-up page");
    assert!(!current.is_baseline());
    assert_eq!(current.stable_id(old.slot), Some(StableId(2)));
    assert_eq!(
        current.position(replacement),
        Some(sim.get(replacement).expect("live").position)
    );
    assert_eq!(current.dirty().position(), &[old.slot]);
    assert_eq!(current.dirty().structural(), [0_u32; 0]);
    assert_eq!(held.stable_id(old.slot), Some(StableId(1)));
    assert_eq!(held.position(old), Some(held_position));
}

#[test]
fn reused_page_recovers_an_older_position_edit_without_republishing_it() {
    let mut sim = Simulation::new(WorldEpoch(33), config(2)).expect("game");
    let stationary = sim.seed(entity(1, 0.0)).expect("stationary body");
    let moving = sim.seed(entity(2, 1.0)).expect("moving body");
    drop(sim.published_page().expect("tick-zero page"));
    sim.step(&[Command::SetPosition(stationary, Position([5.0, 0.0, 0.0]))])
        .expect("older position edit");
    for _ in 0..3 {
        sim.step(&[]).expect("advance to page reuse");
    }
    let page = sim.published_page().expect("reused page");
    assert_eq!(page.position(stationary), Some(Position([5.0, 0.0, 0.0])));
    assert_eq!(
        page.position(moving),
        Some(sim.get(moving).expect("live").position)
    );
    assert_eq!(page.dirty().position(), &[moving.slot]);
}

#[test]
fn admission_rejects_finite_motion_beyond_game_speed_limit_without_consuming_sequence() {
    let mut sim = Simulation::new(WorldEpoch(341), config(1)).expect("game");
    let owner = Ownership {
        peer: PeerId(1),
        connection_epoch: 1,
        actor: ActorId(1),
    };
    let mut player = entity(1, 0.0);
    player.ownership = Some(owner);
    let handle = sim.seed(player).expect("player");
    sim.register_peer(owner, handle).expect("binding");
    let mut frame = InputFrame::new(
        Origin {
            peer: owner.peer,
            connection_epoch: owner.connection_epoch,
            sequence: 1,
        },
        owner.actor,
        1,
        [1.0, 0.0, 0.0],
    );
    frame.actions.push(SimAction::Impulse([600.0, 0.0, 0.0]));
    frame.actions.push(SimAction::Impulse([600.0, 0.0, 0.0]));
    assert_eq!(
        sim.admit_frame(frame.clone()),
        Err(InputFrameError::InvalidAction)
    );
    assert_eq!(sim.tick(), 0);
    assert_eq!(
        sim.get(handle).expect("unchanged player").velocity,
        Velocity::default()
    );

    frame.actions.truncate(1);
    sim.admit_frame(frame)
        .expect("same sequence remains available");
    sim.step(&[]).expect("admitted motion commits once");
    assert_eq!(
        sim.get(handle).expect("player").velocity,
        Velocity([606.0, 0.0, 0.0])
    );
}

#[test]
fn direct_query_refusal_restores_earlier_rows_and_keeps_the_tick_retriable() {
    let mut sim = Simulation::new(WorldEpoch(342), config(2)).expect("game");
    let first = sim.seed(entity(1, 1.0)).expect("first mover");
    let mut overflowing = entity(2, f64::MAX);
    overflowing.position = Position([f64::MAX, 0.0, 0.0]);
    let second = sim.seed(overflowing).expect("second mover");
    let baseline = sim.published_page().expect("initial page");
    let before = sim.get(first).expect("first row");
    assert_eq!(sim.step(&[]), Err(SimError::NonFinite));
    assert_eq!(sim.tick(), 0);
    assert_eq!(sim.get(first).expect("restored first row"), before);
    assert_eq!(
        sim.get(second).expect("restored second row").position,
        overflowing.position
    );
    assert_eq!(baseline.id().tick, 0);

    sim.step(&[Command::Despawn(second)])
        .expect("retire invalid mover and retry tick");
    assert_eq!(sim.tick(), 1);
    assert_ne!(
        sim.get(first).expect("moving row").position,
        before.position
    );
}

#[test]
fn unchanged_mutable_query_row_does_not_publish_a_position_change() {
    let mut sim = Simulation::new(WorldEpoch(343), config(1)).expect("game");
    let owned = Ownership {
        peer: PeerId(1),
        connection_epoch: 1,
        actor: ActorId(1),
    };
    let mut player = entity(1, 0.0);
    player.ownership = Some(owned);
    let handle = sim.seed(player).expect("player with velocity column");
    sim.register_peer(owned, handle).expect("peer");
    sim.published_page().expect("initial page");
    assert_eq!(sim.step(&[]).expect("no-op tick").changed_positions, 0);
    let page = sim.published_page().expect("committed page");
    assert_eq!(page.dirty().position(), [0_u32; 0]);
    assert_eq!(page.position(handle), Some(Position::default()));
}

#[test]
fn position_command_overrides_motion_without_a_false_change_or_double_count() {
    let mut diagnostic = Simulation::new(WorldEpoch(345), config(1)).expect("game");
    let diagnostic_handle = diagnostic.seed(entity(1, 6.0)).expect("mover");
    assert_eq!(
        diagnostic
            .step(&[Command::SetPosition(diagnostic_handle, Position::default(),)])
            .expect("overridden motion")
            .changed_positions,
        0
    );
    let mut sim = Simulation::new(WorldEpoch(344), config(1)).expect("game");
    let handle = sim.seed(entity(1, 6.0)).expect("mover");
    sim.published_page().expect("initial page");
    let mut history = sim
        .begin_history(NonZeroUsize::new(4).expect("window"))
        .expect("history");
    let commands = [Command::SetPosition(handle, Position::default())];
    history
        .step(&mut sim, &commands)
        .expect("overridden motion");
    assert_eq!(
        sim.get(handle).expect("live mover").position,
        Position::default()
    );
    assert_eq!(
        sim.published_page().expect("page").dirty().position(),
        [0_u32; 0]
    );
    history.rewind(&mut sim, 1).expect("rewind no-op position");
    assert_eq!(
        sim.get(handle).expect("restored mover").position,
        Position::default()
    );
    assert!(
        history
            .replay_next(&mut sim)
            .expect("replay retained command")
    );
    assert_eq!(
        sim.get(handle).expect("replayed mover").position,
        Position::default()
    );
}

#[test]
fn one_tick_impulse_reverts_to_held_axes_on_the_following_tick() {
    let mut sim = Simulation::new(WorldEpoch(34), config(1)).expect("game");
    let owned = Ownership {
        peer: PeerId(1),
        connection_epoch: 1,
        actor: ActorId(1),
    };
    let mut player = entity(1, 0.0);
    player.ownership = Some(owned);
    let handle = sim.seed(player).expect("player");
    sim.register_peer(owned, handle).expect("binding");
    let mut frame = InputFrame::new(
        Origin {
            peer: owned.peer,
            connection_epoch: owned.connection_epoch,
            sequence: 1,
        },
        owned.actor,
        1,
        [1.0, 0.0, 0.0],
    );
    frame.actions.push(SimAction::Impulse([2.0, 0.0, 0.0]));
    sim.admit_frame(frame).expect("impulse input");
    sim.step(&[]).expect("impulse tick");
    assert_eq!(
        sim.get(handle).expect("player").velocity,
        Velocity([8.0, 0.0, 0.0])
    );
    sim.step(&[]).expect("held axes tick");
    assert_eq!(
        sim.get(handle).expect("player").velocity,
        Velocity([6.0, 0.0, 0.0])
    );
    sim.step(&[]).expect("steady held axes tick");
    assert_eq!(
        sim.get(handle).expect("player").velocity,
        Velocity([6.0, 0.0, 0.0])
    );
}

#[test]
fn held_control_reasserts_after_a_game_velocity_command() {
    let mut sim = Simulation::new(WorldEpoch(35), config(1)).expect("game");
    let owned = Ownership {
        peer: PeerId(1),
        connection_epoch: 1,
        actor: ActorId(1),
    };
    let mut player = entity(1, 0.0);
    player.ownership = Some(owned);
    let handle = sim.seed(player).expect("player");
    sim.register_peer(owned, handle).expect("binding");
    sim.step(&[Command::SetVelocity(handle, Velocity([3.0, 0.0, 0.0]))])
        .expect("game velocity command");
    assert_eq!(
        sim.get(handle).expect("player").velocity,
        Velocity([3.0, 0.0, 0.0])
    );
    sim.step(&[]).expect("held zero axes reasserted");
    assert_eq!(
        sim.get(handle).expect("player").velocity,
        Velocity::default()
    );
}

#[test]
fn four_peer_ten_thousand_entity_serial_and_rayon_replay_match() {
    // Proves a route across threads, so it asks for its own width (GATE-TIME WP35).
    four_wide(|| {
        let mut sim = simulation_with_count(10_000).expect("running game fixture");
        let old = sim.handle(StableId(9_995)).expect("static body");
        let capture = sim.capture();
        let run = |sim: &mut Simulation| {
            for peer_number in 1..=4u64 {
                let mut frame = InputFrame::new(
                    Origin {
                        peer: PeerId(peer_number),
                        connection_epoch: 1,
                        sequence: 1,
                    },
                    ActorId(peer_number),
                    1,
                    [0.25, 0.0, 0.0],
                );
                frame.actions.push(SimAction::Damage(1));
                sim.admit_frame(frame).expect("one frame per peer");
            }
            assert_eq!(
                sim.step(&[Command::SetVelocity(old, Velocity([f64::NAN, 0.0, 0.0]))]),
                Err(SimError::NonFinite)
            );
            let first = sim
                .step(&[Command::Despawn(old), Command::Spawn(entity(20_000, 1.0))])
                .expect("whole churn tick");
            let origins = first.committed_inputs.to_vec();
            sim.step(&[]).expect("held controls tick");
            let page = sim.published_page().expect("complete endpoint");
            let mut rows = Vec::with_capacity(10_000);
            page.visit(|handle, id, position, visual| {
                rows.push((
                    id,
                    handle,
                    position.0.map(f64::to_bits),
                    page.velocity(handle)
                        .map(|velocity| velocity.0.map(f64::to_bits)),
                    page.health(handle),
                    page.ownership(handle),
                    visual,
                ));
            });
            let positions = page.dirty().position().to_vec();
            assert!(positions.windows(2).all(|slots| slots[0] < slots[1]));
            let velocities = page.dirty().velocity().to_vec();
            assert!(velocities.windows(2).all(|slots| slots[0] < slots[1]));
            let health = page.dirty().health().to_vec();
            assert!(health.windows(2).all(|slots| slots[0] < slots[1]));
            let structural = page.dirty().structural().to_vec();
            assert!(structural.windows(2).all(|slots| slots[0] < slots[1]));
            (
                page.id(),
                origins,
                rows,
                positions,
                velocities,
                health,
                structural,
                page.structural_events().to_vec(),
            )
        };
        let serial = run(&mut sim);
        sim.restore(&capture).expect("tick-zero capture");
        sim.set_execution_mode(ExecutionMode::RayonForced);
        assert_eq!(run(&mut sim), serial);
    });
}

#[test]
fn sparse_history_readmits_four_peer_inputs_once_after_churn() {
    let mut sim = simulation_with_count(10_000).expect("running game");
    let old = sim.handle(StableId(9_995)).expect("churn target");
    let mut history = sim
        .begin_history(NonZeroUsize::new(8).expect("window"))
        .expect("committed endpoint");
    for tick in 1..=3 {
        if tick <= 2 {
            for peer_number in 1..=4_u64 {
                let mut frame = InputFrame::new(
                    Origin {
                        peer: PeerId(peer_number),
                        connection_epoch: 1,
                        sequence: tick,
                    },
                    ActorId(peer_number),
                    tick,
                    [0.25 * tick as f32, 0.0, 0.0],
                );
                frame.actions.push(SimAction::Damage(1));
                sim.admit_frame(frame).expect("input");
            }
        }
        let commands = if tick == 1 {
            vec![Command::Despawn(old), Command::Spawn(entity(20_000, 1.0))]
        } else {
            Vec::new()
        };
        history.step(&mut sim, &commands).expect("committed tick");
    }
    let expected = sim.published_page().expect("future page");
    let mut expected_rows = Vec::new();
    expected.visit(|handle, id, position, _| {
        expected_rows.push((
            handle,
            id,
            position.0.map(f64::to_bits),
            expected.health(handle),
        ));
    });
    history
        .rewind(
            &mut sim,
            usize::try_from(history.latest_tick()).expect("retained count"),
        )
        .expect("rewind branch");
    for _ in 0..3 {
        assert!(history.replay_next(&mut sim).expect("retained tick"));
    }
    assert!(!history.replay_next(&mut sim).expect("drained replay"));
    let actual = sim.published_page().expect("replayed page");
    let mut actual_rows = Vec::new();
    actual.visit(|handle, id, position, _| {
        actual_rows.push((
            handle,
            id,
            position.0.map(f64::to_bits),
            actual.health(handle),
        ));
    });
    assert_eq!(actual_rows, expected_rows);
    assert_eq!(history.latest_tick(), 3);
}

#[test]
fn retained_replay_refuses_fourth_peer_conflict_without_partial_admission() {
    let mut sim = simulation_with_count(10_000).expect("running game");
    let mut history = sim
        .begin_history(NonZeroUsize::new(2).expect("window"))
        .expect("history");
    for peer_number in 1..=4_u64 {
        sim.admit_frame(InputFrame::new(
            Origin {
                peer: PeerId(peer_number),
                connection_epoch: 1,
                sequence: 1,
            },
            ActorId(peer_number),
            1,
            [0.25, 0.0, 0.0],
        ))
        .expect("original input");
    }
    history.step(&mut sim, &[]).expect("original tick");
    history
        .rewind(
            &mut sim,
            usize::try_from(history.latest_tick()).expect("retained count"),
        )
        .expect("branch point");
    sim.admit_frame(InputFrame::new(
        Origin {
            peer: PeerId(4),
            connection_epoch: 1,
            sequence: 1,
        },
        ActorId(4),
        1,
        [0.5, 0.0, 0.0],
    ))
    .expect("conflicting correction");
    assert_eq!(
        history.replay_next(&mut sim),
        Err(SimError::InvalidSnapshot)
    );
    sim.admit_frame(InputFrame::new(
        Origin {
            peer: PeerId(1),
            connection_epoch: 1,
            sequence: 1,
        },
        ActorId(1),
        1,
        [0.25, 0.0, 0.0],
    ))
    .expect("earlier peer remained unadmitted");
}

#[test]
fn history_seals_setup_and_detects_external_peer_registration() {
    let mut sim = Simulation::new(WorldEpoch(33), config(2)).expect("game");
    let binding = Ownership {
        peer: PeerId(1),
        connection_epoch: 1,
        actor: ActorId(1),
    };
    let mut player = entity(1, 0.0);
    player.ownership = Some(binding);
    let handle = sim.seed(player).expect("player");
    let mut history = sim
        .begin_history(NonZeroUsize::new(2).expect("window"))
        .expect("sealed setup");
    assert_eq!(sim.seed(entity(2, 0.0)), Err(SimError::AlreadyStarted));
    sim.register_peer(binding, handle)
        .expect("external peer registration");
    assert_eq!(history.step(&mut sim, &[]), Err(SimError::InvalidSnapshot));
    assert_eq!(sim.tick(), 0);
}

#[test]
fn history_rejects_same_numeric_resource_revision_on_restored_branch() {
    let mut sim = Simulation::new(WorldEpoch(34), config(2)).expect("game");
    let first = Ownership {
        peer: PeerId(1),
        connection_epoch: 1,
        actor: ActorId(1),
    };
    let second = Ownership {
        peer: PeerId(2),
        connection_epoch: 1,
        actor: ActorId(2),
    };
    let mut a = entity(1, 0.0);
    a.ownership = Some(first);
    let a_handle = sim.seed(a).expect("first player");
    let mut b = entity(2, 0.0);
    b.ownership = Some(second);
    let b_handle = sim.seed(b).expect("second player");
    let before_registration = sim.capture();
    sim.register_peer(first, a_handle)
        .expect("first branch peer");
    let mut history = sim
        .begin_history(NonZeroUsize::new(2).expect("window"))
        .expect("history");
    sim.restore(&before_registration).expect("old branch");
    sim.register_peer(second, b_handle)
        .expect("different peer at same revision number");
    assert_eq!(sim.tick(), history.latest_tick());
    assert_eq!(history.step(&mut sim, &[]), Err(SimError::InvalidSnapshot));
}

#[test]
fn restore_after_swap_remove_preserves_canonical_dirty_order() {
    let mut sim = Simulation::new(WorldEpoch(24), config(6)).expect("game");
    for id in 1..=6 {
        sim.seed(entity(id, 1.0)).expect("moving entity");
    }
    sim.published_page().expect("baseline");
    let retired = sim.handle(StableId(2)).expect("retired handle");
    sim.step(&[Command::Despawn(retired), Command::Spawn(entity(7, 1.0))])
        .expect("swap-remove churn");
    let capture = sim.capture();
    sim.step(&[]).expect("first future tick");
    let expected = sim
        .published_page()
        .expect("first future page")
        .dirty()
        .position()
        .to_vec();
    sim.restore(&capture).expect("restore after churn");
    sim.step(&[]).expect("replayed future tick");
    let replayed = sim
        .published_page()
        .expect("replayed page")
        .dirty()
        .position()
        .to_vec();
    assert_eq!(
        replayed, expected,
        "restore cannot change the published order"
    );
    assert_eq!(replayed.as_slice(), &[0, 1, 2, 3, 4, 5]);
}

/// Live identities of the 100k corrected run at a replayed tick after tick 3:
/// churn from later ticks has not happened yet.
fn replay_ids(ids: &[StableId], tick: u64) -> Vec<StableId> {
    let mut live = ids.to_vec();
    for later in tick + 1..=12 {
        let churned = 50_000 + usize::try_from(later).expect("small tick");
        live[churned] = StableId(churned as u128);
    }
    live
}

/// One G2S qualification run over the 100k fixture: its 15k movers fill four
/// 4,096-row kernel chunks, which `RayonForced` dispatches in parallel. It
/// includes a kernel refusal from one chunk, a Resolve refusal after every
/// chunk wrote, structural churn and an amended retained input.
fn parallel_corrected_run(mode: ExecutionMode) -> (u64, u64) {
    const COUNT: usize = 100_000;
    const OVERFLOW: u128 = 900_000;
    let mut predicted = simulation_with_count(COUNT).expect("predicted 100k game");
    let mut straight = simulation_with_count(COUNT).expect("straight corrected 100k game");
    predicted.set_execution_mode(mode);
    let mut ids = (0..COUNT as u128).map(StableId).collect::<Vec<_>>();
    let mut history = predicted
        .begin_history(NonZeroUsize::new(16).expect("retained window"))
        .expect("history");
    let mut overflow_ticks = 0;
    for tick in 1..=12_u64 {
        for peer in 1..=4 {
            predicted
                .admit_frame(correction_frame(peer, tick, false))
                .expect("predicted peer input");
            straight
                .admit_frame(correction_frame(peer, tick, true))
                .expect("straight corrected peer input");
        }
        let churned = 50_000 + usize::try_from(tick).expect("small tick");
        let replacement = 100_000 + u128::from(tick);
        let commands = |sim: &Simulation, overflow: bool| {
            let mut commands = vec![
                Command::Despawn(sim.handle(ids[churned]).expect("churned static")),
                Command::Spawn(entity(replacement, 0.05)),
                Command::SetHealth(
                    sim.handle(StableId(7)).expect("health row"),
                    80 + u16::try_from(tick).expect("tick"),
                ),
            ];
            if overflow {
                // Free one more slot so the world stays within capacity.
                commands.push(Command::Despawn(
                    sim.handle(StableId(60_000)).expect("static row"),
                ));
                let mut body = entity(OVERFLOW, f64::MAX);
                body.position = Position([f64::MAX, 0.0, 0.0]);
                commands.push(Command::Spawn(body));
            }
            if let Some(handle) = sim.handle(StableId(OVERFLOW)) {
                commands.push(Command::Despawn(handle));
            }
            commands
        };
        if tick == 4 {
            // The overflowing mover spawned at tick 3 refuses inside its kernel
            // chunk; every other chunk has written by then.
            let mut live = ids.clone();
            live.push(StableId(OVERFLOW));
            let before = whole_world_hash(&predicted, &live);
            assert_eq!(history.step(&mut predicted, &[]), Err(SimError::NonFinite));
            assert_eq!(
                whole_world_hash(&predicted, &live),
                before,
                "kernel refusal restores every chunk"
            );
            assert_eq!(straight.step(&[]), Err(SimError::NonFinite));
            overflow_ticks += 1;
        }
        if tick == 7 {
            // Resolve refuses after the whole mover kernel wrote tentatively.
            let nan = [Command::SetVelocity(
                predicted.handle(StableId(9)).expect("row"),
                Velocity([f64::NAN, 0.0, 0.0]),
            )];
            let before = whole_world_hash(&predicted, &ids);
            assert_eq!(history.step(&mut predicted, &nan), Err(SimError::NonFinite));
            assert_eq!(
                whole_world_hash(&predicted, &ids),
                before,
                "Resolve refusal restores every chunk"
            );
            let nan = [Command::SetVelocity(
                straight.handle(StableId(9)).expect("row"),
                Velocity([f64::NAN, 0.0, 0.0]),
            )];
            assert_eq!(straight.step(&nan), Err(SimError::NonFinite));
            assert_eq!(predicted.tick(), 6);
        }
        let predicted_commands = commands(&predicted, tick == 3);
        let straight_commands = commands(&straight, tick == 3);
        history
            .step(&mut predicted, &predicted_commands)
            .expect("retained complete tick");
        straight
            .step(&straight_commands)
            .expect("straight complete tick");
        ids[churned] = StableId(replacement);
        if tick == 3 {
            ids.retain(|id| *id != StableId(60_000));
        }
    }
    assert_eq!(overflow_ticks, 1);
    assert_eq!(predicted.handle(StableId(OVERFLOW)), None);
    assert_ne!(
        whole_world_hash(&predicted, &ids),
        whole_world_hash(&straight, &ids),
        "correction must change the endpoint in {mode:?}"
    );
    history
        .rewind(&mut predicted, 8)
        .expect("rewind eight ticks");
    history
        .amend_input(&predicted, correction_frame(2, 5, true))
        .expect("amend one retained peer input");
    for replayed in 0..8 {
        if replayed == 4 {
            // A refusal inside the corrected-replay window, on a deferred
            // publication branch: authority, the deferred page's preimages
            // and the remaining retained ticks all survive it.
            let nan = [Command::SetVelocity(
                predicted.handle(StableId(9)).expect("row"),
                Velocity([f64::NAN, 0.0, 0.0]),
            )];
            let tick = predicted.tick();
            let before = whole_world_hash(&predicted, &replay_ids(&ids, tick));
            assert_eq!(history.step(&mut predicted, &nan), Err(SimError::NonFinite));
            assert_eq!(predicted.tick(), tick);
            assert_eq!(
                whole_world_hash(&predicted, &replay_ids(&ids, tick)),
                before,
                "refusal inside corrected replay restores every chunk"
            );
        }
        assert!(
            history
                .replay_next(&mut predicted)
                .expect("corrected replay")
        );
    }
    assert_eq!((predicted.tick(), predicted.len()), (12, COUNT - 1));
    // Which kernel path ran: 12 forward ticks plus 8 replayed ones commit.
    let dispatched = predicted.kernel_dispatches();
    match mode {
        ExecutionMode::Serial => assert_eq!(dispatched, 0),
        // Fails once a crossover is promoted, forcing this row to prove the
        // requested path instead of fallback routing.
        ExecutionMode::Rayon => assert_eq!(dispatched, 0, "requested Rayon is a serial fallback"),
        ExecutionMode::RayonForced => assert_eq!(dispatched, 20, "every committed tick dispatched"),
    }
    let corrected = whole_world_hash(&predicted, &ids);
    let reference = whole_world_hash(&straight, &ids);
    assert_eq!(
        corrected, reference,
        "{mode:?} corrected replay differs from the straight corrected run"
    );
    let corrected_page = predicted.published_page().expect("corrected page");
    let straight_page = straight.published_page().expect("straight page");
    assert_eq!(corrected_page.id(), straight_page.id());
    corrected_page.visit(|handle, id, position, visual| {
        assert_eq!(straight_page.stable_id(handle.slot), Some(id));
        assert_eq!(straight_page.position(handle), Some(position));
        assert_eq!(
            straight_page.velocity(handle),
            corrected_page.velocity(handle)
        );
        assert_eq!(straight_page.visual(handle), visual);
    });
    (corrected, reference)
}

#[test]
#[ignore = "long: 100,000-entity corrected replay runs in the main tier"]
fn parallel_movers_match_the_straight_corrected_run_after_churn_and_refusal() {
    let serial = parallel_corrected_run(ExecutionMode::Serial);
    // Requested Rayon is a serial fallback while its crossover is None: this
    // row checks routing only. RayonForced runs the parallel path.
    assert_eq!(parallel_corrected_run(ExecutionMode::Rayon), serial);
    assert_eq!(parallel_corrected_run(ExecutionMode::RayonForced), serial);
}

const COMPACT_REPLAY_MOVERS: usize = 4_096 + 1;

fn compact_replay_world() -> Simulation {
    let mut sim =
        Simulation::new(WorldEpoch(25), config(COMPACT_REPLAY_MOVERS)).expect("compact replay");
    let binding = |id| Ownership {
        peer: PeerId(id),
        connection_epoch: 1,
        actor: ActorId(id),
    };
    for id in 0..COMPACT_REPLAY_MOVERS as u64 {
        let mut mover = entity(u128::from(id), 0.05);
        mover.visual = Some(id);
        mover.ownership = (1..=4).contains(&id).then(|| binding(id));
        sim.seed(mover).expect("mover");
    }
    for id in 1..=4 {
        let handle = sim.handle(StableId(u128::from(id))).expect("peer mover");
        sim.register_peer(binding(id), handle)
            .expect("peer binding");
    }
    sim
}

fn assert_replay_refusal_preserves_authority(
    sim: &mut Simulation,
    history: &mut SimulationHistory,
    ids: &[StableId],
    commands: &[Command],
    stage: &str,
) {
    let before = whole_world_hash(sim, ids);
    assert_eq!(
        history.step(sim, commands),
        Err(SimError::NonFinite),
        "{stage} must refuse"
    );
    assert_eq!(whole_world_hash(sim, ids), before, "{stage} refusal");
}

fn nonfinite_velocity(sim: &Simulation) -> [Command; 1] {
    [Command::SetVelocity(
        sim.handle(StableId(9)).expect("mover"),
        Velocity([f64::NAN, 0.0, 0.0]),
    )]
}

#[test]
fn parallel_movers_match_the_straight_corrected_run_in_a_small_world() {
    // Proves a route across threads, so it asks for its own width (GATE-TIME WP35).
    four_wide(|| {
        const OVERFLOW_TICK: u64 = 3;
        const REPLAY_REFUSAL_TICK: u64 = 8;
        // One full production chunk and one partial chunk, even after slot reuse.
        for (mode, expected_dispatches) in [
            (ExecutionMode::Serial, 0),
            (ExecutionMode::Rayon, 0), // the requested path falls back to serial
            (ExecutionMode::RayonForced, 20), // 12 forward ticks and 8 replayed ticks
        ] {
            let mut predicted = compact_replay_world();
            let mut straight = compact_replay_world();
            predicted.set_execution_mode(mode);
            let mut history = predicted
                .begin_history(NonZeroUsize::new(16).expect("retained window"))
                .expect("history");
            let mut ids = (0..COMPACT_REPLAY_MOVERS as u128)
                .map(StableId)
                .collect::<Vec<_>>();
            let mut replay_refusal_ids = Vec::new();
            for tick in 1..=12_u64 {
                for peer in 1..=4 {
                    predicted
                        .admit_frame(correction_frame(peer, tick, false))
                        .expect("predicted input");
                    straight
                        .admit_frame(correction_frame(peer, tick, true))
                        .expect("straight corrected input");
                }
                if tick == OVERFLOW_TICK + 1 {
                    // The replacement appended at tick 3 overflows in the second chunk.
                    assert_replay_refusal_preserves_authority(
                        &mut predicted,
                        &mut history,
                        &ids,
                        &[],
                        "kernel",
                    );
                }
                if tick == 7 {
                    // Resolve rejects the command after the mover kernel wrote tentatively.
                    let nan = nonfinite_velocity(&predicted);
                    assert_replay_refusal_preserves_authority(
                        &mut predicted,
                        &mut history,
                        &ids,
                        &nan,
                        "Resolve",
                    );
                }

                // Tick 4 retires the overflowing mover before it can integrate again.
                let victim_tick = if tick == OVERFLOW_TICK + 1 {
                    OVERFLOW_TICK
                } else {
                    tick
                };
                let slot = 32 + usize::try_from(victim_tick).expect("small tick");
                let victim = ids[slot];
                let mut replacement =
                    entity(COMPACT_REPLAY_MOVERS as u128 + u128::from(tick), 0.05);
                replacement.visual = Some(tick);
                if tick == OVERFLOW_TICK {
                    replacement.position = Position([f64::MAX, 0.0, 0.0]);
                    replacement.velocity = Velocity([f64::MAX, 0.0, 0.0]);
                }
                let commands = |sim: &Simulation| {
                    [
                        Command::Despawn(sim.handle(victim).expect("live victim")),
                        Command::Spawn(replacement),
                    ]
                };
                let old_handle = predicted.handle(victim).expect("live victim");
                let predicted_commands = commands(&predicted);
                history
                    .step(&mut predicted, &predicted_commands)
                    .expect("retained tick");
                straight.step(&commands(&straight)).expect("straight tick");
                let new_handle = predicted.handle(replacement.id).expect("replacement");
                assert_eq!(new_handle.slot, old_handle.slot);
                assert_ne!(new_handle, old_handle, "reuse advances the slot generation");
                assert_eq!(predicted.handle(victim), None);
                ids[slot] = replacement.id;
                if tick == REPLAY_REFUSAL_TICK {
                    replay_refusal_ids.clone_from(&ids);
                }
            }

            let reference = whole_world_hash(&straight, &ids);
            assert_ne!(
                whole_world_hash(&predicted, &ids),
                reference,
                "correction must change the endpoint in {mode:?}"
            );
            history
                .rewind(&mut predicted, 8)
                .expect("rewind eight ticks");
            history
                .amend_input(&predicted, correction_frame(2, 5, true))
                .expect("amend retained input");
            for tick in 4..12 {
                assert_eq!(predicted.tick(), tick);
                if tick == REPLAY_REFUSAL_TICK {
                    let nan = nonfinite_velocity(&predicted);
                    assert_replay_refusal_preserves_authority(
                        &mut predicted,
                        &mut history,
                        &replay_refusal_ids,
                        &nan,
                        "corrected replay",
                    );
                }
                assert!(
                    history
                        .replay_next(&mut predicted)
                        .expect("corrected replay")
                );
            }
            assert!(
                !history
                    .replay_next(&mut predicted)
                    .expect("future exhausted")
            );
            assert_eq!(predicted.tick(), 12);
            assert_eq!(
                predicted.kernel_dispatches(),
                expected_dispatches,
                "{mode:?}"
            );
            assert_eq!(whole_world_hash(&predicted, &ids), reference, "{mode:?}");
            let corrected_page = predicted.published_page().expect("corrected page");
            let straight_page = straight.published_page().expect("straight page");
            assert_eq!(corrected_page.id(), straight_page.id());
            assert_eq!(corrected_page.len(), COMPACT_REPLAY_MOVERS);
            assert_eq!(straight_page.len(), corrected_page.len());
            corrected_page.visit(|handle, id, position, visual| {
                assert_eq!(straight_page.stable_id(handle.slot), Some(id));
                assert_eq!(straight_page.position(handle), Some(position));
                assert_eq!(
                    straight_page.velocity(handle),
                    corrected_page.velocity(handle)
                );
                assert_eq!(straight_page.visual(handle), visual);
            });
        }
    });
}

#[test]
fn refused_tick_keeps_the_deferred_publication_previous_transform() {
    // Ultra review #1: a refused tick after an unrecorded deferred commit must
    // not discard the preimages that publication needs for previous values.
    let mut sim = Simulation::new(WorldEpoch(163), config(2)).expect("game");
    let handle = sim.seed(entity(1, 1.0)).expect("mover");
    let held = std::array::from_fn::<_, 4, _>(|index| {
        if index != 0 {
            sim.step(&[]).expect("published tick");
        }
        sim.published_page().expect("held page")
    });
    let previous = sim.get(handle).expect("live body").position;
    // The deferred tick spawns a body whose next integration overflows, so
    // the following tick refuses inside the engine step.
    let mut overflowing = entity(2, f64::MAX);
    overflowing.position = Position([f64::MAX, 0.0, 0.0]);
    sim.step(&[Command::Spawn(overflowing)])
        .expect("authority tick while pages are held");
    assert!(!sim.has_current_page());
    assert_eq!(sim.step(&[]), Err(SimError::NonFinite));
    assert_eq!(sim.tick(), 4);
    drop(held);
    let recovered = sim.published_page().expect("delayed publication");
    assert_eq!(recovered.id().tick, 4);
    assert_ne!(recovered.position(handle), Some(previous));
    assert_eq!(recovered.previous_position(handle), Some(previous));
}

/// Everything a reader can observe on one published page: identity, endpoint
/// source, every live row's current and previous values, the dirty lists and
/// the structural events.
type PageSignature = (
    (u64, u64, bool),
    Vec<(
        u32,
        Option<thrum_core::Handle>,
        Option<StableId>,
        Option<Position>,
        Option<Position>,
        Option<Velocity>,
        Option<u16>,
    )>,
    [Vec<u32>; 5],
    usize,
);

fn page_signature(page: &PublishedPage, capacity: u32) -> PageSignature {
    let rows = (0..capacity)
        .map(|slot| {
            let handle = page.handle(slot);
            (
                slot,
                handle,
                page.stable_id(slot),
                handle.and_then(|handle| page.position(handle)),
                handle.and_then(|handle| page.previous_position(handle)),
                handle.and_then(|handle| page.velocity(handle)),
                handle.and_then(|handle| page.health(handle)),
            )
        })
        .collect();
    let dirty = page.dirty();
    (
        (page.id().tick, page.timeline(), page.is_baseline()),
        rows,
        [
            dirty.position().to_vec(),
            dirty.position_pair().to_vec(),
            dirty.velocity().to_vec(),
            dirty.health().to_vec(),
            dirty.structural().to_vec(),
        ],
        page.structural_events().len(),
    )
}

#[test]
fn parallel_page_capture_publishes_identical_pages_in_every_mode() {
    // Proves a route across threads, so it asks for its own width (GATE-TIME WP35).
    four_wide(|| {
        // 40k page rows: ten 4,096-row capture chunks, the last one partial, and
        // about 6,000 movers, past the forced-dispatch candidate floor.
        const COUNT: usize = 40_000;
        let capacity = u32::try_from(COUNT).expect("slot range");
        let modes = [
            ExecutionMode::Serial,
            ExecutionMode::Rayon,
            ExecutionMode::RayonForced,
        ];
        let mut worlds = modes.map(|mode| {
            let mut sim = simulation_with_count(COUNT).expect("fixture");
            sim.set_execution_mode(mode);
            let history = sim
                .begin_history(NonZeroUsize::new(8).expect("window"))
                .expect("committed endpoint");
            (sim, history, Vec::new())
        });
        let commands = |sim: &Simulation, tick: u64, speed: f64| {
            let victim = StableId(u128::from(tick * 3_917 % 39_000));
            let moved = sim.handle(StableId(u128::from(tick * 1_231 % 39_000 + 1)));
            let mut commands = vec![Command::Spawn(entity(u128::from(1_000_000 + tick), speed))];
            if let Some(victim) = sim.handle(victim) {
                commands.insert(0, Command::Despawn(victim));
            }
            if let Some(moved) = moved {
                commands.push(Command::SetPosition(moved, Position([0.25, 0.5, 0.0])));
            }
            commands
        };
        let compare = |worlds: &mut [(Simulation, SimulationHistory, Vec<PublishedPage>); 3],
                       what: &str,
                       dispatched: &mut [usize; 3]| {
            let serial = worlds[0].0.published_page().expect("serial page");
            dispatched[0] += serial.parallel_capture_columns();
            let expected = page_signature(&serial, capacity);
            for (index, (sim, _, _)) in worlds.iter_mut().enumerate().skip(1) {
                let page = sim.published_page().expect("page");
                dispatched[index] += page.parallel_capture_columns();
                let actual = page_signature(&page, capacity);
                assert!(
                    actual == expected,
                    "{what}: {:?} page differs from Serial",
                    modes[index]
                );
            }
        };
        let mut dispatched = [0; 3];
        compare(&mut worlds, "tick zero", &mut dispatched);
        for tick in 1..=12 {
            for (sim, history, held) in &mut worlds {
                let commands = commands(sim, tick, 1.5);
                history.step(sim, &commands).expect("churn tick");
                if tick % 4 == 1 {
                    held.push(sim.published_page().expect("held page"));
                }
                if tick == 7 {
                    held.clear();
                }
            }
            compare(
                &mut worlds,
                &format!("forward tick {tick}"),
                &mut dispatched,
            );
        }
        for (sim, history, _) in &mut worlds {
            history.rewind(sim, 5).expect("retained rewind");
        }
        compare(&mut worlds, "rewind patch", &mut dispatched);
        let forward = dispatched;
        for tick in 8..=12 {
            for (sim, history, _) in &mut worlds {
                let commands = commands(sim, tick, -2.0);
                history.step(sim, &commands).expect("amended replay");
            }
            compare(
                &mut worlds,
                &format!("amended tick {tick}"),
                &mut dispatched,
            );
        }
        // The comparison above proves nothing unless the parallel path ran:
        // Serial and requested Rayon (serial fallback) never dispatch capture,
        // RayonForced dispatches on warm forward ticks and on the amended replay.
        assert_eq!((dispatched[0], dispatched[1]), (0, 0));
        assert!(forward[2] >= 8, "forward capture dispatches {}", forward[2]);
        assert!(
            dispatched[2] > forward[2],
            "amended replay never captured in parallel"
        );
    });
}

/// Runs `op` on a Rayon pool four threads wide. `./dev check` runs tests with the default pool one
/// thread wide (GATE-TIME WP35), so a test that proves a route across threads asks for its width
/// here and declares weight four in `.config/nextest.toml`.
fn four_wide<R: Send>(op: impl FnOnce() -> R + Send) -> R {
    rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .expect("four-wide test pool")
        .install(op)
}
