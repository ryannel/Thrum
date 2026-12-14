//! The trek's registered rule: each tick a walker of each nav agent steps its
//! nav agent's tiles round itself, readies them, keeps or replaces its held
//! path and takes one kinematic move along it.

use std::{any::Any, sync::Arc};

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
    Demand, Interest, NavAgent, NavLevel, NavMesh, NextCorner, NoStore, PathOutcome, TileStore,
};
use thrum_nav_fixtures::levels::{ratio, small, strip, strip_closed, strip_gate, walker};
use thrum_sim3d::{FixedLevel, MoveScene, Shape, Vector3 as V, move_shape};

use crate::state::{HeldPath, TrekState, WALKERS, Walker};

/// An order in the recorded trace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// Send the frame's walker to a goal of [`goal`].
    Goal(u8),
    /// Close (true) or open the gate. Only the warden's frame carries it.
    Gate(bool),
}

/// One frame for each walker, then the warden's.
pub type Frames = [InputFrame<Order>; WALKERS + 1];

/// Goals the trace sends walkers to.
pub const GOALS: usize = 5;

/// A goal's position: east past the gate, on the terrace, before the gate,
/// east past the gate in the south, and north among the posts.
pub fn goal(index: u8) -> V {
    let v = |x: i32, y: N, z: N| V::new(N::from_i32(x), y, z);
    match index {
        0 => v(76, N::ZERO, ratio(23, 2)),
        1 => v(41, ratio(6, 5), N::from_i32(5)),
        2 => v(46, N::ZERO, ratio(23, 2)),
        3 => v(74, N::ZERO, N::from_i32(4)),
        _ => v(30, N::ZERO, N::from_i32(22)),
    }
}

/// Where each walker starts.
pub fn start(walker: usize) -> V {
    let v = |x: i32, z: i32| V::new(N::from_i32(x), N::ZERO, N::from_i32(z));
    if walker == 0 { v(16, 17) } else { v(26, 2) }
}

/// Credit added each tick, in admitted cost: less than most tiles cost, so
/// tiles take more than one tick.
pub const ALLOWANCE: u64 = 6_000;
/// Path search work limit.
const SEARCH_LIMIT: usize = 4_096;

/// The two nav agents.
pub fn agents() -> [NavAgent; WALKERS] {
    [walker(), small()]
}

/// How far round a walker tiles are wanted, in world units, for both nav agents.
pub const INTEREST_RADIUS: N = N::literal(12.0);

fn radius() -> N {
    INTEREST_RADIUS
}

fn demand(agent: &NavAgent) -> Demand {
    Demand {
        allowance: ALLOWANCE,
        margin: agent.tile_size() / N::from_i32(2),
    }
}

/// Distance a walker moves in one tick.
fn stride() -> N {
    N::ONE
}

fn flat(a: V, b: V) -> N {
    let (dx, dz) = (b.x - a.x, b.z - a.z);
    (dx * dx + dz * dz).sqrt()
}

/// What one tick observed, for the witnesses. Not world state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Observations {
    /// Tiles each nav agent made usable this tick.
    pub usable: [Vec<[i32; 2]>; WALKERS],
    /// Tiles each nav agent gave a new generation by closing the gate this
    /// tick, with that generation.
    pub closed: [Vec<([i32; 2], u32)>; WALKERS],
    /// Tile bytes built this tick, of either nav agent.
    pub built: usize,
    /// Tiles each nav agent built this tick.
    pub built_tiles: [Vec<[i32; 2]>; WALKERS],
    /// Tile bytes taken from the tile store this tick, of either nav agent.
    pub stored: usize,
    /// Store bytes refused this tick, of either nav agent.
    pub refused: usize,
    /// Tiles each nav agent gave a new generation by closing or opening the gate this tick.
    pub changed: [Vec<[i32; 2]>; WALKERS],
    /// Held paths found stale and replaced by a new path.
    pub stale_replaced: usize,
    /// Incomplete held paths replaced by a path that ends nearer the goal.
    pub extended: usize,
    /// Walker jobs dispatched to native workers.
    pub parallel_jobs: usize,
}

/// Why a walker asks for a new path.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ask {
    New,
    Stale,
    Extend,
}

/// One walker's work for the tick, with its nav agent's tiles.
struct WalkerJob<'a> {
    mesh: &'a mut NavMesh,
    store: &'a (dyn TileStore + Sync),
    level: &'a FixedLevel,
    handle: Handle,
    walker: Walker,
    goal: Option<V>,
    held: Option<HeldPath>,
    /// The gate's box, and whether it closes, on a tick it moves.
    gate: Option<(V, V, bool)>,
    usable: Vec<[i32; 2]>,
    closed: Vec<([i32; 2], u32)>,
    changed: Vec<[i32; 2]>,
    built: Vec<[i32; 2]>,
    stored: usize,
    refused: usize,
    stale_replaced: usize,
    extended: usize,
}

impl WalkerJob<'_> {
    fn run(&mut self, executor: Executor) {
        let level = NavLevel::new(self.level);
        let agent = *self.mesh.agent();
        if let Some((min, max, closes)) = self.gate {
            for tile in self.mesh.level_changed(min, max) {
                self.changed.push(tile);
                if closes {
                    let generation = self.mesh.generation(tile).unwrap_or(0);
                    self.closed.push((tile, generation));
                }
            }
        }
        let interest = Interest {
            at: self.walker.foot,
            radius: radius(),
        };
        let report = self
            .mesh
            .step_with_store(level, &[interest], demand(&agent), self.store);
        self.usable = report.usable;
        let built = &mut self.built;
        let counts = self.mesh.ready(level, self.store, |jobs, build| {
            built.extend(jobs.iter().map(|job| job.coord));
            executor.for_each_mut(jobs, build);
        });
        self.stored = counts.stored;
        self.refused = counts.refused;
        self.plan();
        self.walk(&agent);
    }

    fn plan(&mut self) {
        let foot = self.walker.foot;
        let reach = self.mesh.agent().radius / N::from_i32(4);
        let Some(goal) = self.goal else {
            self.held = None;
            return;
        };
        let ask = match &self.held {
            None => Some(Ask::New),
            Some(held) if held.goal != goal => Some(Ask::New),
            Some(held) => match self.mesh.next_corner(&held.path(), foot, reach) {
                Err(_) => Some(Ask::Stale),
                Ok(_) if held.outcome != PathOutcome::Complete && !self.usable.is_empty() => {
                    Some(Ask::Extend)
                }
                Ok(_) => None,
            },
        };
        let Some(ask) = ask else { return };
        let found = self
            .mesh
            .path(foot, goal, SEARCH_LIMIT)
            .map(|path| HeldPath::new(goal, path));
        match ask {
            Ask::Stale => self.stale_replaced += usize::from(found.is_some()),
            Ask::Extend => {
                let old = self
                    .held
                    .as_ref()
                    .filter(|held| held.outcome == PathOutcome::Incomplete);
                let nearer = match (old.and_then(HeldPath::end), found.as_ref()) {
                    (Some(old_end), Some(new)) => new
                        .end()
                        .is_some_and(|new_end| flat(new_end, goal) < flat(old_end, goal)),
                    _ => false,
                };
                self.extended += usize::from(nearer);
            }
            Ask::New => {}
        }
        self.held = found;
    }

    fn walk(&mut self, agent: &NavAgent) {
        let Some(held) = &self.held else { return };
        let foot = self.walker.foot;
        let reach = agent.radius / N::from_i32(4);
        let Ok(NextCorner::Corner { at, .. }) = self.mesh.next_corner(&held.path(), foot, reach)
        else {
            return;
        };
        let offset = V::new(at.x - foot.x, N::ZERO, at.z - foot.z);
        let distance = offset.length();
        if distance <= N::ZERO {
            return;
        }
        let motion = offset * (stride().min(distance) / distance);
        let lift = agent.radius + ratio(1, 64);
        let up = V::AXES[1];
        let bottom = foot + up * lift;
        let shape = Shape::Capsule {
            ends: [bottom, foot + up * (agent.height - agent.radius)],
            radius: agent.radius,
        };
        let scene = MoveScene {
            fixed: Some((self.level, agent.layers)),
            indexes: &[],
        };
        let settings = agent.move_settings();
        let moved =
            move_shape(shape, motion, motion, scene, settings).expect("a valid walker move");
        let mut end = moved.end;
        if moved.resting.floor.is_none() {
            // Off the ground, beyond the move's snap: fall up to a stride.
            let fall = -up * stride();
            let shape = shape.translated(end - bottom);
            end = move_shape(shape, fall, fall, scene, settings)
                .expect("a valid walker fall")
                .end;
        }
        self.walker.foot = foot + (end - bottom);
    }
}

/// Reusable candidate work: the tile bytes of both nav agents and the staged
/// resources. Only the staged resources are authority.
pub(crate) struct Candidate {
    meshes: [NavMesh; WALKERS],
    /// Where tile bytes come from before they are built. Not world state.
    store: Option<Arc<dyn TileStore + Send + Sync>>,
    restores: u64,
    staged: TrekState,
    batch: Vec<(Handle, Walker)>,
    /// What the last tick observed.
    pub observations: Observations,
}

impl Candidate {
    /// The walkers the last tick staged, in slot order.
    pub(crate) fn walkers(&self) -> impl Iterator<Item = Walker> + '_ {
        self.batch.iter().map(|(_, walker)| *walker)
    }
}

fn batch(candidate: &Candidate) -> &dyn Any {
    &candidate.batch
}

/// The trek's rules and resources.
pub(crate) struct Trek {
    read: ReadPermit<Walker>,
    write: WritePermit<Walker>,
    open: FixedLevel,
    closed: FixedLevel,
    frames: Frames,
    state: TrekState,
    /// Rises on every restore from history, so candidate tile bytes are re-readied.
    restores: u64,
}

impl Trek {
    /// The resources, for the world digest.
    pub(crate) fn resources(&self) -> &TrekState {
        &self.state
    }

    fn simulate(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        _: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let Candidate {
            meshes,
            store,
            restores,
            staged,
            batch: walkers,
            observations,
        } = candidate;
        for (mesh, nav) in meshes.iter_mut().zip(&self.state.nav) {
            if *restores != self.restores || mesh.state() != nav {
                mesh.restore(nav);
            }
        }
        *restores = self.restores;
        for frame in &self.frames {
            for order in &frame.actions {
                match *order {
                    Order::Goal(index) => {
                        if let Some(goal) = usize::try_from(frame.actor.0)
                            .ok()
                            .and_then(|walker| staged.goals.get_mut(walker))
                        {
                            *goal = Some(index);
                        }
                    }
                    Order::Gate(close) => staged.gate = close,
                }
            }
        }
        let gate = (staged.gate != self.state.gate).then(|| {
            let (min, max) = strip_gate();
            (min, max, staged.gate)
        });
        let level = if staged.gate {
            &self.closed
        } else {
            &self.open
        };
        let column = world.column(&self.read)?;
        let mut jobs = Vec::with_capacity(WALKERS);
        for (slot, mesh) in (0u32..).zip(meshes.iter_mut()) {
            let live = world
                .live_at_slot(slot)
                .ok_or(RegisteredWorldError::InvalidHandle)?;
            let walker = *column
                .at_slot(slot)
                .ok_or(RegisteredWorldError::InvalidHandle)?;
            let index = usize::try_from(slot).unwrap_or(0);
            jobs.push(WalkerJob {
                mesh,
                store: store.as_deref().map_or(&NoStore, |store| store),
                level,
                handle: live.handle(),
                walker,
                goal: staged.goals[index].map(goal),
                held: staged.paths[index].take(),
                gate,
                usable: Vec::new(),
                closed: Vec::new(),
                changed: Vec::new(),
                built: Vec::new(),
                stored: 0,
                refused: 0,
                stale_replaced: 0,
                extended: 0,
            });
        }
        executor.for_each_mut(&mut jobs, |job| job.run(executor));
        if executor.mode() == ExecutionMode::RayonForced && !cfg!(target_arch = "wasm32") {
            observations.parallel_jobs = jobs.len();
        }
        for (index, job) in jobs.into_iter().enumerate() {
            staged.nav[index].clone_from(job.mesh.state());
            staged.paths[index] = job.held;
            walkers.push((job.handle, job.walker));
            observations.usable[index] = job.usable;
            observations.closed[index] = job.closed;
            observations.changed[index] = job.changed;
            observations.built += job.built.len();
            observations.built_tiles[index] = job.built;
            observations.stored += job.stored;
            observations.refused += job.refused;
            observations.stale_replaced += job.stale_replaced;
            observations.extended += job.extended;
        }
        edits.push(Edit::replace_batch(&self.write, batch));
        Ok(())
    }
}

impl TickGame for Trek {
    type Error = RegisteredWorldError;
    type Candidate = Candidate;
    type ParallelOutput = ();
    fn reset_candidate(&self, candidate: &mut Candidate) {
        candidate.batch.clear();
        candidate.staged.clone_from(&self.state);
        candidate.observations = Observations::default();
    }
    fn reset_parallel_output(&self, (): &mut ()) {}
    fn profile_resources<'a>(&self, candidate: &'a Candidate) -> Option<&'a dyn StateDecode> {
        Some(&candidate.staged)
    }
    fn merge_parallel(
        &self,
        _: SystemId,
        (): &mut (),
        _: &mut Candidate,
        _: u64,
        _: &mut EditWriter<'_, Candidate>,
    ) {
    }
    fn apply(&mut self, _: &WorldRead<'_>, _: u64, candidate: &Candidate) {
        self.state.clone_from(&candidate.staged);
    }
}

impl HistoryGame for Trek {
    type HistoryState = TrekState;
    type HistoryRecord = Frames;
    type TickRequest = Frames;
    fn history_revision(&self) -> u64 {
        0
    }
    fn history_state(&self) -> &TrekState {
        &self.state
    }
    fn restore_history_state(&mut self, state: &TrekState) {
        self.state.clone_from(state);
        self.restores = self.restores.wrapping_add(1);
    }
    fn new_history_record(&self) -> Frames {
        self.frames.clone()
    }
    fn record_history_tick(&self, request: &Frames, record: &mut Frames) {
        record.clone_from(request);
    }
    fn prepare_history_tick(
        &mut self,
        _: &GameRuntime<Self>,
        tick: u64,
        record: &Frames,
    ) -> Result<(), Self::Error> {
        for (index, frame) in (0u64..).zip(record) {
            let warden = index == u64::try_from(WALKERS).unwrap_or(0);
            let valid = frame.tick == tick
                && frame.actor.0 == index
                && frame.validate_axes().is_ok()
                && frame.actions.iter().all(|order| match order {
                    Order::Goal(goal) => !warden && usize::from(*goal) < GOALS,
                    Order::Gate(_) => warden,
                });
            if !valid {
                return Err(RegisteredWorldError::InvalidHandle);
            }
        }
        self.frames.clone_from(record);
        Ok(())
    }
}

/// The registered runtime, the rules and their candidate, with both walkers
/// seeded at their starts.
///
/// # Panics
/// If the runtime refuses the trek's registration, which a valid build never does.
pub(crate) fn setup(
    frames: Frames,
    store: Option<Arc<dyn TileStore + Send + Sync>>,
) -> (GameRuntime<Trek>, Trek, Candidate) {
    let mut registry = ComponentRegistry::default();
    let component = registry
        .register_profile::<Walker>(ComponentSchemaId(1))
        .expect("walker schema");
    let id = SystemId(1);
    let mut runtime = GameRuntime::new_published(
        WorldEpoch(1),
        WALKERS,
        registry,
        vec![RegisteredSystem::new(
            SystemSpec {
                id,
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
            Trek::simulate,
        )],
    )
    .expect("trek runtime");
    let mut game = Trek {
        read: runtime.read_permit(id).expect("walker read"),
        write: runtime.write_permit(id).expect("walker write"),
        open: strip(),
        closed: strip_closed(),
        frames,
        state: TrekState::default(),
        restores: 0,
    };
    for (index, agent) in (0u32..).zip(0..WALKERS) {
        let foot = start(agent);
        runtime
            .seed(StableId(u128::from(index) + 1), |writer| {
                writer.add(Walker { foot, agent: index })?;
                Ok(())
            })
            .expect("seed walker");
    }
    let mut candidate = Candidate {
        meshes: agents().map(NavMesh::new),
        store,
        restores: 0,
        staged: TrekState::default(),
        batch: Vec::with_capacity(WALKERS),
        observations: Observations::default(),
    };
    runtime.publish_initial(&mut game, &mut candidate);
    (runtime, game, candidate)
}
