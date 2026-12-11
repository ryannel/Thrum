//! The route trek's registered rule: each tick it applies the orders, steps
//! the nav agent's tiles round every walker, runs the route pass, lets a
//! walker whose filter opens nav gates open the one it stands at, and moves
//! every walker one stride towards the corner its route gives.

use std::any::Any;

use thrum_core::{
    Handle, StableId, WorldEpoch,
    profile::{Number as N, StateDecode},
    sim::{
        Access, AccessKey, AccessMode, ComponentRegistry, ComponentSchemaId, Edit, EditWriter,
        ExecutionMode, Executor, GameRuntime, HistoryGame, InputFrame, ReadPermit,
        RegisteredSystem, RegisteredWorldError, Stage, SystemId, SystemSpec, TickGame, WorldRead,
        WritePermit,
    },
};
use thrum_nav::{
    AreaBox, Demand, Interest, NavFilter, NavGate, NavLevel, NavMesh, Next, NoStore, RouteRequest,
};
use thrum_nav_fixtures::{
    levels::{ratio, walker},
    mover::step_toward,
    routes::{DOOR, LOCK, LOCKED, gate_rooms, room_gates},
};
use thrum_sim3d::{FixedLevel, Vector3 as V};

use crate::state::{FILTERS, RouteTrekState, RouteWalker, WALKERS};

/// An order in the route trek's recorded trace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteOrder {
    /// Give the frame's walker a route to a goal of [`route_goal`], or move
    /// the goal of the route it holds there.
    Goal(u8),
    /// Open (true) or shut a nav gate. Only the warden's frame carries it.
    Gate(u16, bool),
}

/// One frame for each walker, then the warden's.
pub type RouteFrames = [InputFrame<RouteOrder>; WALKERS + 1];

/// Goals the trace sends walkers to.
pub const ROUTE_GOALS: usize = 4;

/// A goal's position: east in the north, east in the south, east in the
/// middle, and west in the north.
pub fn route_goal(index: u8) -> V {
    let v = |x: i32, z: i32| V::new(N::from_i32(x), N::ZERO, N::from_i32(z));
    match index {
        0 => v(36, 30),
        1 => v(36, 6),
        2 => v(40, 20),
        _ => v(8, 36),
    }
}

/// Where each walker starts, all west of the wall.
pub fn route_start(walker: usize) -> V {
    let v = |x: i32, z: i32| V::new(N::from_i32(x), N::ZERO, N::from_i32(z));
    match walker {
        0 => v(6, 30),
        1 => v(4, 8),
        _ => v(4, 20),
    }
}

/// Each walker's query filter.
pub fn route_filter_of(walker: usize) -> u32 {
    u32::from(walker == 1)
}

/// The marsh's nav area.
pub const MARSH: u8 = 4;

/// The marsh, west of the first doorway.
pub fn marsh() -> AreaBox {
    let v = |x: i32, y: i32, z: i32| V::new(N::from_i32(x), N::from_i32(y), N::from_i32(z));
    AreaBox {
        min: v(9, -1, 2),
        max: v(18, 1, 12),
        area: MARSH,
    }
}

/// The two query filters: the keeper's, which finds the marsh dear and
/// opens nav gates, holding the locked one's key; and the default.
pub fn route_filters() -> [NavFilter; FILTERS as usize] {
    [
        NavFilter::new()
            .cost(MARSH, N::from_i32(4))
            .opens_gates(N::from_i32(2))
            .key(LOCK),
        NavFilter::new(),
    ]
}

/// Polygons the route pass may visit in a tick: fewer than one search
/// takes, so a tick with more than one route wanting a search leaves some
/// waiting.
pub const ROUTE_ALLOWANCE: u64 = 2;
/// Credit for tiles on demand added each tick, in admitted cost.
const TILE_ALLOWANCE: u64 = 120_000;

fn id(walker: usize) -> StableId {
    StableId(u128::try_from(walker).unwrap_or(0) + 1)
}

/// What one tick observed, for the witnesses. Not world state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RouteObservations {
    /// Walkers whose route gave Arrived this tick and not the tick before.
    pub arrived: usize,
    /// Walkers whose route gave No way this tick and not the tick before.
    pub no_way: usize,
    /// Walkers that stood at a gate stop last tick and were given a corner
    /// this tick with no search served for them.
    pub walked_on: usize,
    /// Searches served for routes whose held path had gone stale.
    pub stale_searched: usize,
    /// Routes the allowance left waiting.
    pub waiting: usize,
    /// Nav gates shut this tick, with the generation shutting gave them.
    pub shut: Vec<(u16, u32)>,
    /// Searches served this tick: the walker and its goal.
    pub served: Vec<(usize, V)>,
    /// Each walker's route after the tick: its goal and whether it holds a
    /// path found for that goal.
    pub routes: [Option<(V, bool)>; WALKERS],
    /// Tiles made usable this tick.
    pub usable: usize,
    /// Walker moves dispatched to native workers.
    pub parallel_jobs: usize,
}

/// Reusable candidate work: the tile bytes and the staged resources. Only
/// the staged resources are authority.
pub(crate) struct RouteCandidate {
    mesh: NavMesh,
    restores: u64,
    staged: RouteTrekState,
    batch: Vec<(Handle, RouteWalker)>,
    /// What the last tick observed.
    pub observations: RouteObservations,
}

impl RouteCandidate {
    /// The walkers the last tick staged, in slot order.
    pub(crate) fn walkers(&self) -> impl Iterator<Item = RouteWalker> + '_ {
        self.batch.iter().map(|(_, walker)| *walker)
    }
}

fn batch(candidate: &RouteCandidate) -> &dyn Any {
    &candidate.batch
}

/// The route trek's rules and resources.
pub(crate) struct RouteTrek {
    read: ReadPermit<RouteWalker>,
    write: WritePermit<RouteWalker>,
    level: FixedLevel,
    gates: Vec<NavGate>,
    areas: [AreaBox; 1],
    filters: [NavFilter; FILTERS as usize],
    frames: RouteFrames,
    state: RouteTrekState,
    /// Rises on every restore from history, so candidate tile bytes are re-readied.
    restores: u64,
}

impl RouteTrek {
    /// The resources, for the world digest.
    pub(crate) fn resources(&self) -> &RouteTrekState {
        &self.state
    }

    fn level(&self) -> NavLevel<'_> {
        NavLevel::new(&self.level)
            .with_gates(&self.gates)
            .with_area_boxes(&self.areas)
    }

    fn simulate(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        _: u64,
        candidate: &mut RouteCandidate,
        edits: &mut EditWriter<'_, RouteCandidate>,
    ) -> Result<(), RegisteredWorldError> {
        let RouteCandidate {
            mesh,
            restores,
            staged,
            batch: walkers,
            observations,
        } = candidate;
        if *restores != self.restores || mesh.state() != &self.state.nav {
            mesh.restore(&self.state.nav);
        }
        *restores = self.restores;
        let level = self.level();
        let agent = *mesh.agent();
        let column = world.column(&self.read)?;
        let mut feet = Vec::with_capacity(WALKERS);
        for slot in 0..u32::try_from(WALKERS).unwrap_or(0) {
            let live = world
                .live_at_slot(slot)
                .ok_or(RegisteredWorldError::InvalidHandle)?;
            let walker = *column
                .at_slot(slot)
                .ok_or(RegisteredWorldError::InvalidHandle)?;
            feet.push((live.handle(), walker));
        }
        // Orders: routes and their goals, and the warden's nav gates.
        mesh.declare_gates(level);
        for (actor, frame) in self.frames.iter().enumerate() {
            for order in &frame.actions {
                match *order {
                    RouteOrder::Goal(index) => {
                        let goal = route_goal(index);
                        if mesh.route(id(actor)).is_some() {
                            mesh.set_route_goal(id(actor), goal);
                        } else {
                            let filter = self.filters
                                [usize::try_from(feet[actor].1.filter).unwrap_or(0)]
                            .clone();
                            let request = RouteRequest::to(goal, ratio(1, 2)).with_filter(filter);
                            mesh.set_route(id(actor), request);
                        }
                    }
                    RouteOrder::Gate(gate, open) => {
                        let was = mesh.state().gate(gate).map(|g| g.open);
                        mesh.set_gate_open(gate, open);
                        if !open && was == Some(true) {
                            let generation = mesh.state().gate(gate).map_or(0, |g| g.generation);
                            observations.shut.push((gate, generation));
                        }
                    }
                }
            }
        }
        // Tiles round every walker.
        let interests: Vec<Interest> = feet
            .iter()
            .map(|(_, walker)| Interest {
                at: walker.foot,
                radius: N::from_i32(40),
            })
            .collect();
        let demand = Demand {
            allowance: TILE_ALLOWANCE,
            margin: agent.tile_size() / N::from_i32(2),
        };
        let report = mesh.step(level, &interests, demand);
        observations.usable = report.usable.len();
        mesh.ready(level, &NoStore, |jobs, build| {
            executor.for_each_mut(jobs, build);
        });
        // The route pass, from every walker's committed place.
        let before: Vec<Option<Next>> = (0..WALKERS).map(|w| mesh.next_step(id(w))).collect();
        let places: Vec<V> = feet.iter().map(|(_, walker)| walker.foot).collect();
        let place = |who: StableId| {
            usize::try_from(who.0)
                .ok()
                .and_then(|i| i.checked_sub(1))
                .and_then(|i| places.get(i).copied())
        };
        let report = mesh.route_pass(&place, ROUTE_ALLOWANCE, |jobs, run| {
            executor.for_each_mut(jobs, run);
        });
        observations.stale_searched = report.stale;
        observations.waiting = report.waiting;
        for served in &report.served_routes {
            let walker = usize::try_from(served.0).unwrap_or(1) - 1;
            if let Some(view) = mesh.route(*served) {
                observations.served.push((walker, view.request.goal));
            }
        }
        // Each walker's rule reads only its route's next step.
        let mut moves: Vec<(V, Option<V>)> = Vec::with_capacity(WALKERS);
        for (walker, (_, body)) in feet.iter().enumerate() {
            let next = mesh.next_step(id(walker));
            let fresh = |what: fn(&Next) -> bool| {
                next.as_ref().is_some_and(what) && !before[walker].as_ref().is_some_and(what)
            };
            observations.arrived += usize::from(fresh(|n| matches!(n, Next::Arrived)));
            observations.no_way += usize::from(fresh(|n| matches!(n, Next::NoWay { .. })));
            let was_at_gate = matches!(before[walker], Some(Next::Gate { .. }));
            let target = match next {
                Some(Next::Corner { at, .. }) => {
                    let searched = report.served_routes.contains(&id(walker));
                    observations.walked_on += usize::from(was_at_gate && !searched);
                    Some(at)
                }
                Some(Next::Gate { gate, .. }) => {
                    let filter = &self.filters[usize::try_from(body.filter).unwrap_or(0)];
                    let lock = mesh.state().gate(gate).map_or(0, |g| g.lock);
                    if filter.crosses(false, lock).is_some() {
                        mesh.set_gate_open(gate, true);
                    }
                    None
                }
                _ => None,
            };
            moves.push((body.foot, target));
        }
        executor.for_each_mut(&mut moves, |(foot, target)| {
            if let Some(at) = *target {
                *foot = step_toward(&self.level, &agent, agent.layers, *foot, at, N::ONE);
            }
        });
        if executor.mode() == ExecutionMode::RayonForced && !cfg!(target_arch = "wasm32") {
            observations.parallel_jobs = moves.len();
        }
        for (walker, ((handle, body), (foot, _))) in feet.into_iter().zip(moves).enumerate() {
            walkers.push((handle, RouteWalker { foot, ..body }));
            observations.routes[walker] = mesh
                .route(id(walker))
                .map(|view| (view.request.goal, view.outcome.is_some()));
        }
        staged.nav.clone_from(mesh.state());
        edits.push(Edit::replace_batch(&self.write, batch));
        Ok(())
    }
}

impl TickGame for RouteTrek {
    type Error = RegisteredWorldError;
    type Candidate = RouteCandidate;
    type ParallelOutput = ();
    fn reset_candidate(&self, candidate: &mut RouteCandidate) {
        candidate.batch.clear();
        candidate.staged.clone_from(&self.state);
        candidate.observations = RouteObservations::default();
    }
    fn reset_parallel_output(&self, (): &mut ()) {}
    fn profile_resources<'a>(&self, candidate: &'a RouteCandidate) -> Option<&'a dyn StateDecode> {
        Some(&candidate.staged)
    }
    fn merge_parallel(
        &self,
        _: SystemId,
        (): &mut (),
        _: &mut RouteCandidate,
        _: u64,
        _: &mut EditWriter<'_, RouteCandidate>,
    ) {
    }
    fn apply(&mut self, _: &WorldRead<'_>, _: u64, candidate: &RouteCandidate) {
        self.state.clone_from(&candidate.staged);
    }
}

impl HistoryGame for RouteTrek {
    type HistoryState = RouteTrekState;
    type HistoryRecord = RouteFrames;
    type TickRequest = RouteFrames;
    fn history_revision(&self) -> u64 {
        0
    }
    fn history_state(&self) -> &RouteTrekState {
        &self.state
    }
    fn restore_history_state(&mut self, state: &RouteTrekState) {
        self.state.clone_from(state);
        self.restores = self.restores.wrapping_add(1);
    }
    fn new_history_record(&self) -> RouteFrames {
        self.frames.clone()
    }
    fn record_history_tick(&self, request: &RouteFrames, record: &mut RouteFrames) {
        record.clone_from(request);
    }
    fn prepare_history_tick(
        &mut self,
        _: &GameRuntime<Self>,
        tick: u64,
        record: &RouteFrames,
    ) -> Result<(), Self::Error> {
        for (index, frame) in (0u64..).zip(record) {
            let warden = index == u64::try_from(WALKERS).unwrap_or(0);
            let valid = frame.tick == tick
                && frame.actor.0 == index
                && frame.validate_axes().is_ok()
                && frame.actions.iter().all(|order| match order {
                    RouteOrder::Goal(goal) => !warden && usize::from(*goal) < ROUTE_GOALS,
                    RouteOrder::Gate(gate, _) => warden && [DOOR, LOCKED].contains(gate),
                });
            if !valid {
                return Err(RegisteredWorldError::InvalidHandle);
            }
        }
        self.frames.clone_from(record);
        Ok(())
    }
}

/// The registered runtime, the rules and their candidate, with every walker
/// seeded at its start.
///
/// # Panics
/// If the runtime refuses the trek's registration, which a valid build never does.
pub(crate) fn setup(frames: RouteFrames) -> (GameRuntime<RouteTrek>, RouteTrek, RouteCandidate) {
    let mut registry = ComponentRegistry::default();
    let component = registry
        .register_profile::<RouteWalker>(ComponentSchemaId(1))
        .expect("walker schema");
    let system = SystemId(1);
    let mut runtime = GameRuntime::new_published(
        WorldEpoch(1),
        WALKERS,
        registry,
        vec![RegisteredSystem::new(
            SystemSpec {
                id: system,
                stage: Stage::Simulate,
                after: vec![],
                accesses: vec![
                    Access {
                        key: AccessKey::Component(component),
                        mode: AccessMode::Write,
                    },
                    Access {
                        key: AccessKey::External(1),
                        mode: AccessMode::Write,
                    },
                ],
            },
            RouteTrek::simulate,
        )],
    )
    .expect("route trek runtime");
    let mut game = RouteTrek {
        read: runtime.read_permit(system).expect("walker read"),
        write: runtime.write_permit(system).expect("walker write"),
        level: gate_rooms(true, false),
        gates: room_gates(),
        areas: [marsh()],
        filters: route_filters(),
        frames,
        state: RouteTrekState::default(),
        restores: 0,
    };
    for walker in 0..WALKERS {
        let foot = route_start(walker);
        let filter = route_filter_of(walker);
        runtime
            .seed(id(walker), |writer| {
                writer.add(RouteWalker { foot, filter })?;
                Ok(())
            })
            .expect("seed walker");
    }
    let mut candidate = RouteCandidate {
        mesh: NavMesh::new(walker()),
        restores: 0,
        staged: RouteTrekState::default(),
        batch: Vec::with_capacity(WALKERS),
        observations: RouteObservations::default(),
    };
    runtime.publish_initial(&mut game, &mut candidate);
    (runtime, game, candidate)
}
