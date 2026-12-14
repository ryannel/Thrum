//! The recorded trace: the orders of every tick, the ticks the predicted run
//! got wrong, and the rewinds that replay them with the corrected orders.

use std::{collections::BTreeSet, num::NonZeroUsize, sync::Arc};

use thrum_core::{
    ActorId, Origin, PeerId,
    sim::{ExecutionMode, GameRuntime, InputFrame, RuntimeHistory},
};
use thrum_nav::{TileStatus, TileStore};

use crate::{
    rules::{Frames, Observations, Order, Trek, setup},
    state::{TrekState, WALKERS, Walker},
};

/// Ticks in the trace.
pub const TICKS: u64 = 120;
/// Ticks of history kept, and the depth of every rewind.
pub const WINDOW: NonZeroUsize = NonZeroUsize::new(8).expect("nonzero history");
const WARDEN: u64 = 2;

/// Orders both runs give: (tick, actor, order).
const COMMON: [(u64, u64, Order); 5] = [
    (1, 0, Order::Goal(0)),
    (1, 1, Order::Goal(1)),
    (24, 1, Order::Goal(2)),
    (52, 1, Order::Goal(3)),
    (50, WARDEN, Order::Gate(false)),
];
/// Orders only the corrected run gives.
const CORRECTED: [(u64, u64, Order); 1] = [(36, WARDEN, Order::Gate(true))];
/// Orders only the predicted run gives, which the rewinds correct.
const PREDICTED: [(u64, u64, Order); 2] = [(8, 1, Order::Goal(4)), (33, WARDEN, Order::Gate(true))];
/// Ticks after which the predicted run rewinds the whole window and replays it.
pub const REWINDS: [u64; 2] = [14, 39];

/// The frames of one tick, as corrected or as first predicted.
pub fn frames(tick: u64, corrected: bool) -> Frames {
    let extra: &[(u64, u64, Order)] = if corrected { &CORRECTED } else { &PREDICTED };
    std::array::from_fn(|index| {
        let actor = u64::try_from(index).unwrap_or(u64::MAX);
        let mut frame = InputFrame::new(
            Origin {
                peer: PeerId(actor),
                connection_epoch: 1,
                sequence: tick,
            },
            ActorId(actor),
            tick,
            [0.0; 3],
        );
        for (at, who, order) in COMMON.iter().chain(extra) {
            if *at == tick && *who == actor {
                frame.actions.push(*order);
            }
        }
        frame
    })
}

/// Ticks whose predicted orders differ from the corrected ones.
pub fn predicted_ticks() -> Vec<u64> {
    let mut ticks: Vec<u64> = CORRECTED
        .iter()
        .chain(&PREDICTED)
        .map(|(tick, _, _)| *tick)
        .filter(|&tick| frames(tick, true) != frames(tick, false))
        .collect();
    ticks.sort_unstable();
    ticks.dedup();
    ticks
}

/// Witnesses the run counts independently on the timeline it ends with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Witnesses {
    /// Tiles queued round a walker that became usable on a later tick.
    pub built_on_demand: usize,
    /// Held paths found stale and replaced.
    pub stale_replaced: usize,
    /// Incomplete held paths replaced by one that ends nearer the goal.
    pub incomplete_extended: usize,
    /// Rewinds whose replay changed a digest.
    pub changed_rewinds: usize,
    /// Rewinds across a tick on which the abandoned run made a tile usable
    /// that the corrected run did not have usable on that tick.
    pub abandoned_usable: usize,
    /// Rewinds across a tick on which the abandoned run gave a tile a
    /// generation, by closing the gate, that the corrected run did not.
    pub abandoned_generation: usize,
}

/// One tick of the timeline the run ends with.
#[derive(Debug, Clone)]
pub struct TickRecord {
    /// World digest.
    pub digest: u64,
    /// Walkers after the tick.
    pub walkers: Vec<Walker>,
    /// Resources after the tick.
    pub state: TrekState,
    /// What the tick observed.
    pub observations: Observations,
}

/// Where the tile bytes of every tick the run stepped came from, abandoned
/// and replayed ticks included, in the order they were stepped.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoreCounts {
    /// Tiles taken from the tile store.
    pub stored: usize,
    /// Tiles built.
    pub built: usize,
    /// Store bytes refused.
    pub refused: usize,
    /// The first step, counting every tick stepped, on which the gate closed.
    pub first_close: Option<u64>,
    /// Tiles built before the gate first closed.
    pub built_before_close: usize,
    /// Tiles built that no change of the gate reached, by nav agent and place.
    pub built_beyond_gate: Vec<(usize, [i32; 2])>,
}

/// The timeline and its witnesses.
#[derive(Debug, Clone)]
pub struct TraceResult {
    /// Every tick, with replayed ticks replacing the abandoned ones.
    pub ticks: Vec<TickRecord>,
    /// The witnesses.
    pub witnesses: Witnesses,
    /// Walker jobs dispatched to native workers on the final timeline.
    pub parallel_jobs: usize,
    /// Where the timeline's tile bytes came from.
    pub store: StoreCounts,
}

impl TraceResult {
    /// World digest of every tick.
    pub fn timeline(&self) -> Vec<u64> {
        self.ticks.iter().map(|tick| tick.digest).collect()
    }
}

fn record(
    runtime: &GameRuntime<Trek>,
    game: &Trek,
    candidate: &crate::rules::Candidate,
) -> TickRecord {
    TickRecord {
        digest: runtime
            .world_digest(game.resources(), |_, _| {})
            .expect("trek schema"),
        walkers: candidate.walkers().collect(),
        state: game.resources().clone(),
        observations: candidate.observations.clone(),
    }
}

/// Whether the abandoned tick made a tile usable that the corrected tick did not have usable.
fn usable_lost(abandoned: &TickRecord, corrected: &TickRecord) -> bool {
    (0..WALKERS).any(|agent| {
        abandoned.observations.usable[agent].iter().any(|&tile| {
            corrected.state.nav[agent]
                .slot(tile)
                .is_none_or(|slot| slot.status != TileStatus::Usable)
        })
    })
}

/// Whether the abandoned tick gave a tile a generation by closing the gate
/// that the corrected tick's tile does not have.
fn generation_lost(abandoned: &TickRecord, corrected: &TickRecord) -> bool {
    (0..WALKERS).any(|agent| {
        abandoned.observations.closed[agent]
            .iter()
            .any(|&(tile, generation)| {
                corrected.state.nav[agent]
                    .slot(tile)
                    .map(|slot| slot.generation)
                    != Some(generation)
            })
    })
}

/// Replay the recorded trace with its predicted orders and rewinds, or run
/// straight with every order corrected from the start.
///
/// # Panics
/// If the registered runtime refuses the trace or its history.
pub fn run(straight: bool, parallel: bool) -> TraceResult {
    run_with_store(straight, parallel, None)
}

/// [`run`] with the nav build's tile store connected to `store`. What the
/// store holds changes no digest.
///
/// # Panics
/// If the registered runtime refuses the trace or its history.
pub fn run_with_store(
    straight: bool,
    parallel: bool,
    store: Option<Arc<dyn TileStore + Send + Sync>>,
) -> TraceResult {
    let (mut runtime, mut game, mut candidate) = setup(frames(0, true), store);
    if parallel {
        runtime.set_execution_mode(ExecutionMode::RayonForced);
    }
    let mut history = RuntimeHistory::new(&runtime, &game, WINDOW);
    let mut ticks: Vec<TickRecord> = Vec::new();
    let mut witnesses = Witnesses::default();
    let mut executed: Vec<Observations> = Vec::new();
    for tick in 1..=TICKS {
        history
            .step(
                &mut runtime,
                &mut game,
                &mut candidate,
                &frames(tick, straight),
            )
            .expect("trek tick");
        ticks.push(record(&runtime, &game, &candidate));
        executed.push(candidate.observations.clone());
        if straight || !REWINDS.contains(&tick) {
            continue;
        }
        history
            .rewind(&mut runtime, &mut game, WINDOW.get())
            .expect("eight-tick rewind");
        let first = tick + 1 - u64::try_from(WINDOW.get()).unwrap_or(0);
        for amended in first..=tick {
            history
                .amend_future(
                    &runtime,
                    &game,
                    amended,
                    |_| Ok(frames(amended, true)),
                    |record, corrected| *record = corrected,
                )
                .expect("correct recorded orders");
        }
        let (mut changed, mut usable, mut generation) = (false, false, false);
        while history
            .replay_next(&mut runtime, &mut game, &mut candidate)
            .expect("replay trek")
        {
            let index = usize::try_from(runtime.tick() - 1).expect("timeline index");
            let corrected = record(&runtime, &game, &candidate);
            let abandoned = &ticks[index];
            changed |= abandoned.digest != corrected.digest;
            usable |= usable_lost(abandoned, &corrected);
            generation |= generation_lost(abandoned, &corrected);
            executed.push(corrected.observations.clone());
            ticks[index] = corrected;
        }
        witnesses.changed_rewinds += usize::from(changed);
        witnesses.abandoned_usable += usize::from(usable);
        witnesses.abandoned_generation += usize::from(generation);
    }
    let mut parallel_jobs = 0;
    for tick in &ticks {
        let seen = &tick.observations;
        witnesses.built_on_demand += seen.usable.iter().map(Vec::len).sum::<usize>();
        witnesses.stale_replaced += seen.stale_replaced;
        witnesses.incomplete_extended += seen.extended;
        parallel_jobs += seen.parallel_jobs;
    }
    let store = store_counts(&executed);
    TraceResult {
        ticks,
        witnesses,
        parallel_jobs,
        store,
    }
}

fn store_counts(executed: &[Observations]) -> StoreCounts {
    let mut counts = StoreCounts::default();
    let mut gate_reached: [BTreeSet<[i32; 2]>; WALKERS] = Default::default();
    for (step, seen) in (1u64..).zip(executed) {
        for (agent, changed) in seen.changed.iter().enumerate() {
            gate_reached[agent].extend(changed.iter().copied());
        }
        if counts.first_close.is_none() && seen.closed.iter().any(|closed| !closed.is_empty()) {
            counts.first_close = Some(step);
        }
        counts.stored += seen.stored;
        counts.built += seen.built;
        counts.refused += seen.refused;
        if counts.first_close.is_none() {
            counts.built_before_close += seen.built;
        }
        for (agent, built) in seen.built_tiles.iter().enumerate() {
            counts.built_beyond_gate.extend(
                built
                    .iter()
                    .filter(|coord| !gate_reached[agent].contains(*coord))
                    .map(|coord| (agent, *coord)),
            );
        }
    }
    counts
}
