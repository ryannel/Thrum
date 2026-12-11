//! The route trek's recorded trace: the orders of every tick, the ticks the
//! predicted run got wrong, and the rewinds that replay them corrected.

use std::num::NonZeroUsize;

use thrum_core::{
    ActorId, Origin, PeerId,
    sim::{ExecutionMode, GameRuntime, InputFrame, RuntimeHistory},
};
use thrum_nav_fixtures::routes::{DOOR, LOCKED};

use crate::{
    rules::{RouteCandidate, RouteFrames, RouteObservations, RouteOrder, RouteTrek, setup},
    state::{RouteTrekState, RouteWalker},
};

/// History the runtime keeps for a rewind, in ticks.
pub const WINDOW: NonZeroUsize = NonZeroUsize::new(8).expect("nonzero history");

/// Ticks in the route trek's trace.
pub const ROUTE_TICKS: u64 = 120;
const WARDEN: u64 = 3;

/// Orders both runs give: (tick, actor, order).
const COMMON: [(u64, u64, RouteOrder); 8] = [
    // The keeper heads east through the locked gate; the stray east
    // through the open doorway, across the marsh.
    (9, 0, RouteOrder::Goal(0)),
    (9, 1, RouteOrder::Goal(1)),
    // The warden opens the doorway again, and the stray's goal moves.
    (50, WARDEN, RouteOrder::Gate(DOOR, true)),
    (60, 1, RouteOrder::Goal(2)),
    // The keeper heads back west, and the warden shuts the locked gate
    // before it gets there.
    (70, 0, RouteOrder::Goal(3)),
    (72, WARDEN, RouteOrder::Gate(LOCKED, false)),
    // The third walker's goal moves back west.
    (80, 2, RouteOrder::Goal(3)),
    (100, WARDEN, RouteOrder::Gate(DOOR, false)),
];
/// Orders only the corrected run gives.
const CORRECTED: [(u64, u64, RouteOrder); 2] = [
    (14, WARDEN, RouteOrder::Gate(DOOR, false)),
    (25, 2, RouteOrder::Goal(2)),
];
/// Orders only the predicted run gives, which the rewinds correct.
const PREDICTED: [(u64, u64, RouteOrder); 2] = [
    (11, WARDEN, RouteOrder::Gate(DOOR, false)),
    (20, 2, RouteOrder::Goal(1)),
];
/// Ticks after which the predicted run rewinds the whole window and replays it.
pub const ROUTE_REWINDS: [u64; 2] = [16, 27];

/// The frames of one tick, as corrected or as first predicted.
pub fn route_frames(tick: u64, corrected: bool) -> RouteFrames {
    let extra: &[(u64, u64, RouteOrder)] = if corrected { &CORRECTED } else { &PREDICTED };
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
pub fn route_predicted_ticks() -> Vec<u64> {
    let mut ticks: Vec<u64> = CORRECTED
        .iter()
        .chain(&PREDICTED)
        .map(|(tick, _, _)| *tick)
        .filter(|&tick| route_frames(tick, true) != route_frames(tick, false))
        .collect();
    ticks.sort_unstable();
    ticks.dedup();
    ticks
}

/// The route trek's witnesses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RouteWitnesses {
    /// Routes that gave Arrived.
    pub arrived: usize,
    /// Routes that gave No way.
    pub no_way: usize,
    /// Routes held at a gate stop that walked on after the gate opened, with
    /// no search.
    pub walked_on: usize,
    /// Searches served after a held path went stale.
    pub stale_searched: usize,
    /// Ticks on which the allowance left a route waiting.
    pub waiting_ticks: usize,
    /// Rewinds whose replay changed a digest.
    pub changed_rewinds: usize,
    /// Rewinds across a tick on which the abandoned run shut a nav gate
    /// that the corrected run did not.
    pub abandoned_shut: usize,
    /// Rewinds across a tick on which the abandoned run served a route's
    /// search that the corrected run had not served by that tick.
    pub abandoned_served: usize,
}

/// One tick of the timeline the run ends with.
#[derive(Debug, Clone)]
pub struct RouteTickRecord {
    /// World digest.
    pub digest: u64,
    /// Walkers after the tick.
    pub walkers: Vec<RouteWalker>,
    /// Resources after the tick.
    pub state: RouteTrekState,
    /// What the tick observed.
    pub observations: RouteObservations,
}

/// The timeline and its witnesses.
#[derive(Debug, Clone)]
pub struct RouteTraceResult {
    /// Every tick, with replayed ticks replacing the abandoned ones.
    pub ticks: Vec<RouteTickRecord>,
    /// The witnesses.
    pub witnesses: RouteWitnesses,
    /// Walker moves dispatched to native workers on the final timeline.
    pub parallel_jobs: usize,
}

impl RouteTraceResult {
    /// World digest of every tick.
    pub fn timeline(&self) -> Vec<u64> {
        self.ticks.iter().map(|tick| tick.digest).collect()
    }
}

fn record(
    runtime: &GameRuntime<RouteTrek>,
    game: &RouteTrek,
    candidate: &RouteCandidate,
) -> RouteTickRecord {
    RouteTickRecord {
        digest: runtime
            .world_digest(game.resources(), |_, _| {})
            .expect("route trek schema"),
        walkers: candidate.walkers().collect(),
        state: game.resources().clone(),
        observations: candidate.observations.clone(),
    }
}

/// Whether the abandoned tick shut a nav gate that the corrected tick does
/// not hold shut with that generation.
fn shut_lost(abandoned: &RouteTickRecord, corrected: &RouteTickRecord) -> bool {
    abandoned
        .observations
        .shut
        .iter()
        .any(|&(gate, generation)| {
            corrected
                .state
                .nav
                .gate(gate)
                .map(|state| (state.open, state.generation))
                != Some((false, generation))
        })
}

/// Whether the abandoned tick served a search that the corrected tick's
/// route holds no path for.
fn served_lost(abandoned: &RouteTickRecord, corrected: &RouteTickRecord) -> bool {
    abandoned
        .observations
        .served
        .iter()
        .any(|&(walker, goal)| corrected.observations.routes[walker] != Some((goal, true)))
}

/// Replay the recorded route trace with its predicted orders and rewinds,
/// or run straight with every order corrected from the start.
///
/// # Panics
/// If the registered runtime refuses the trace or its history.
pub fn run_routes(straight: bool, parallel: bool) -> RouteTraceResult {
    let (mut runtime, mut game, mut candidate) = setup(route_frames(0, true));
    if parallel {
        runtime.set_execution_mode(ExecutionMode::RayonForced);
    }
    let mut history = RuntimeHistory::new(&runtime, &game, WINDOW);
    let mut ticks: Vec<RouteTickRecord> = Vec::new();
    let mut witnesses = RouteWitnesses::default();
    for tick in 1..=ROUTE_TICKS {
        history
            .step(
                &mut runtime,
                &mut game,
                &mut candidate,
                &route_frames(tick, straight),
            )
            .expect("route trek tick");
        ticks.push(record(&runtime, &game, &candidate));
        if straight || !ROUTE_REWINDS.contains(&tick) {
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
                    |_| Ok(route_frames(amended, true)),
                    |record, corrected| *record = corrected,
                )
                .expect("correct recorded orders");
        }
        let (mut changed, mut shut, mut served) = (false, false, false);
        while history
            .replay_next(&mut runtime, &mut game, &mut candidate)
            .expect("replay route trek")
        {
            let index = usize::try_from(runtime.tick() - 1).expect("timeline index");
            let corrected = record(&runtime, &game, &candidate);
            let abandoned = &ticks[index];
            changed |= abandoned.digest != corrected.digest;
            shut |= shut_lost(abandoned, &corrected);
            served |= served_lost(abandoned, &corrected);
            ticks[index] = corrected;
        }
        witnesses.changed_rewinds += usize::from(changed);
        witnesses.abandoned_shut += usize::from(shut);
        witnesses.abandoned_served += usize::from(served);
    }
    let mut parallel_jobs = 0;
    for tick in &ticks {
        let seen = &tick.observations;
        witnesses.arrived += seen.arrived;
        witnesses.no_way += seen.no_way;
        witnesses.walked_on += seen.walked_on;
        witnesses.stale_searched += seen.stale_searched;
        witnesses.waiting_ticks += usize::from(seen.waiting > 0);
        parallel_jobs += seen.parallel_jobs;
    }
    RouteTraceResult {
        ticks,
        witnesses,
        parallel_jobs,
    }
}
