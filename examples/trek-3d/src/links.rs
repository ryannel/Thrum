//! The link trek (WP4.5–WP4.7): a second recorded trace beside the reference
//! trek, stepped through `thrum_core::sim`'s registered runtime. Walkers of
//! two nav agents cross a small level by a jump, a drop and a ladder, each
//! carried along the link by the trek's own rule, a rule closes and opens a
//! link, and the trace rewinds by up to 8 ticks and replays with corrected
//! orders.

use std::{any::Any, num::NonZeroUsize};

use thrum_core::{
    ActorId, Handle, Origin, PeerId, StableId, WorldEpoch,
    profile::{Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader},
    sim::{
        Access, AccessKey, AccessMode, ComponentRegistry, ComponentSchemaId, Edit, EditWriter,
        ExecutionMode, Executor, GameRuntime, HistoryGame, InputFrame, ReadPermit,
        RegisteredSystem, RegisteredWorldError, RuntimeHistory, Stage, SystemId, SystemSpec,
        TickGame, WorldRead, WritePermit,
    },
};
use thrum_nav::{
    NavAgent, NavLevel, NavLink, NavMesh, NavPath, NavState, NextCorner, NoStore, PathOutcome,
    TileBuilder,
};
use thrum_nav_fixtures::{
    levels::{ratio, small, solid, vi, walker},
    mover::step_toward,
};
use thrum_sim3d::{FixedLevel, PieceBuilder, Vector3 as V};

use crate::state::{WALKERS, Walker};

/// Ticks in the link trek.
pub const LINK_TICKS: u64 = 100;
/// History window and rewind depth.
pub const LINK_WINDOW: NonZeroUsize = NonZeroUsize::new(8).expect("nonzero history");
/// Link kinds.
pub const KIND_JUMP: u32 = 1;
/// Link kind for the one-way drop.
pub const KIND_DROP: u32 = 2;
/// Link kind for the two-way ladder.
pub const KIND_LADDER: u32 = 3;

const WARDEN: u64 = 2;
const CROSS_STEPS: u8 = 4;

/// One order in the link trek's trace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkOrder {
    /// Set a walker's goal to an index in [`LINK_GOALS`].
    Goal(u8),
    /// Open or close a nav link by id.
    LinkOpen(u32, bool),
}

/// Three actors: the two walkers and the warden that closes and opens links.
pub type LinkFrames = [InputFrame<LinkOrder>; 3];

/// Goals in the link trek.
pub const LINK_GOALS: usize = 2;

/// One goal in the link trek.
pub fn link_goal(index: u8) -> V {
    match index {
        0 => vi(17, 2, 7), // top of the platform (requires jump + ladder)
        _ => vi(17, 0, 1), // north floor (requires drop from platform)
    }
}

/// Starting foot position of each walker.
pub fn link_start(agent: usize) -> V {
    match agent {
        0 => vi(2, 0, 12),
        _ => vi(2, 0, 13),
    }
}

/// The two nav agents of the link trek.
pub fn link_agents() -> [NavAgent; WALKERS] {
    [walker(), small()]
}

/// The link trek's level and its three nav links (jump, ladder, drop).
pub fn link_level() -> (FixedLevel, Vec<NavLink>) {
    let mut b = PieceBuilder::default();
    let pieces = vec![
        // West floor: x in 0..8, z in 0..16
        solid(&mut b, vi(0, -1, 0), vi(8, 0, 16)),
        // East floor: x in 12..22, z in 0..16 (4 m chasm x in 8..12)
        solid(&mut b, vi(12, -1, 0), vi(22, 0, 16)),
        // Platform on the east floor: y = 2, x in 14..20, z in 4..10
        solid(&mut b, vi(14, 0, 4), vi(20, 2, 10)),
    ];
    let fixed = FixedLevel::assemble(&pieces);
    let links = vec![
        NavLink::two_way(1, vi(7, 0, 12), vi(13, 0, 12), KIND_JUMP),
        NavLink::two_way(2, vi(17, 0, 11), vi(17, 2, 9), KIND_LADDER),
        NavLink::one_way(3, vi(17, 2, 5), vi(17, 0, 2), KIND_DROP),
    ];
    (fixed, links)
}

/// Common orders in both predicted and corrected runs.
const COMMON: [(u64, u64, LinkOrder); 5] = [
    (1, 0, LinkOrder::Goal(0)),
    (1, 1, LinkOrder::Goal(0)),
    (14, WARDEN, LinkOrder::LinkOpen(1, true)),
    (55, 0, LinkOrder::Goal(1)),
    (60, 1, LinkOrder::Goal(1)),
];
/// Orders only the corrected run gives: link 1 closes at tick 8 (while both
/// walkers hold paths across it) and reopens at tick 14.
const CORRECTED: [(u64, u64, LinkOrder); 1] = [(8, WARDEN, LinkOrder::LinkOpen(1, false))];
/// Orders only the predicted run gives: link 1 closes early at tick 5 (so
/// ticks 5..7 have link 1 closed in the abandoned run while open in corrected),
/// and link 2 closes erroneously at tick 28.
const PREDICTED: [(u64, u64, LinkOrder); 2] = [
    (5, WARDEN, LinkOrder::LinkOpen(1, false)),
    (28, WARDEN, LinkOrder::LinkOpen(2, false)),
];
/// Rewind ticks (each rewinds up to 8 ticks).
pub const LINK_REWINDS: [u64; 2] = [11, 33];

/// The frames of one tick, corrected or predicted.
pub fn link_frames(tick: u64, corrected: bool) -> LinkFrames {
    let extra: &[(u64, u64, LinkOrder)] = if corrected { &CORRECTED } else { &PREDICTED };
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

/// Ticks whose predicted orders differ from corrected ones.
pub fn link_predicted_ticks() -> Vec<u64> {
    let mut ticks: Vec<u64> = CORRECTED
        .iter()
        .chain(&PREDICTED)
        .map(|(tick, _, _)| *tick)
        .filter(|&tick| link_frames(tick, true) != link_frames(tick, false))
        .collect();
    ticks.sort_unstable();
    ticks.dedup();
    ticks
}

/// Active link crossing carried by the trek's own rule.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinkCrossing {
    /// Link identity.
    pub link: u32,
    /// Link kind.
    pub kind: u32,
    /// Near end.
    pub near: V,
    /// Far end.
    pub far: V,
    /// Steps taken so far (1..=CROSS_STEPS).
    pub step: u8,
}

fn encode_v(v: V, digest: &mut Digest<'_>) {
    [v.x, v.y, v.z].encode(digest);
}

fn decode_v(reader: &mut StateReader<'_>) -> Result<V, StateDecodeError> {
    let [x, y, z] = <[N; 3]>::decode(reader)?;
    Ok(V::new(x, y, z))
}

fn finite_v(v: V) -> bool {
    [v.x, v.y, v.z].is_finite()
}

/// A held path with its link steps, kept in world state for rewind.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkHeldPath {
    /// The goal it was found for.
    pub goal: V,
    /// Path corners.
    pub corners: Vec<V>,
    /// Outcome.
    pub outcome: PathOutcome,
    /// Tile generations.
    pub generations: Vec<([i32; 2], u32)>,
    /// Link steps (link id, generation, kind, near, far, cost, corner, entry).
    pub links: Vec<thrum_nav::LinkStep>,
}

impl LinkHeldPath {
    fn new(goal: V, path: NavPath) -> Self {
        Self {
            goal,
            corners: path.corners,
            outcome: path.outcome,
            generations: path.generations,
            links: path.links,
        }
    }

    fn path(&self) -> NavPath {
        NavPath {
            corridor: Vec::new(),
            corners: self.corners.clone(),
            outcome: self.outcome,
            visited: 0,
            coarse: 0,
            generations: self.generations.clone(),
            cost: N::ZERO,
            crossings: Vec::new(),
            links: self.links.clone(),
            filter: thrum_nav::NavFilter::new(),
        }
    }
}

impl StateEncode for LinkCrossing {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.link.encode(digest);
        self.kind.encode(digest);
        encode_v(self.near, digest);
        encode_v(self.far, digest);
        self.step.encode(digest);
    }

    fn is_finite(&self) -> bool {
        finite_v(self.near) && finite_v(self.far)
    }
}

impl StateDecode for LinkCrossing {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            link: u32::decode(reader)?,
            kind: u32::decode(reader)?,
            near: decode_v(reader)?,
            far: decode_v(reader)?,
            step: u8::decode(reader)?,
        })
    }
}

impl StateEncode for LinkHeldPath {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_v(self.goal, digest);
        (self.corners.len() as u64).encode(digest);
        for c in &self.corners {
            encode_v(*c, digest);
        }
        let code = match self.outcome {
            PathOutcome::Complete => 0u8,
            PathOutcome::Incomplete => 1u8,
            PathOutcome::NoWay => 2u8,
        };
        code.encode(digest);
        (self.generations.len() as u64).encode(digest);
        for (tile, generation) in &self.generations {
            tile.encode(digest);
            generation.encode(digest);
        }
        (self.links.len() as u64).encode(digest);
        for l in &self.links {
            l.link.encode(digest);
            l.generation.encode(digest);
            l.kind.encode(digest);
            encode_v(l.near, digest);
            encode_v(l.far, digest);
            l.cost.encode(digest);
            (l.corner as u64).encode(digest);
            (l.entry as u64).encode(digest);
        }
    }

    fn is_finite(&self) -> bool {
        finite_v(self.goal)
            && self.corners.iter().all(|c| finite_v(*c))
            && self
                .links
                .iter()
                .all(|l| finite_v(l.near) && finite_v(l.far) && l.cost.is_finite())
    }
}

impl StateDecode for LinkHeldPath {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let goal = decode_v(reader)?;
        let count = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
        reader.charge_allocation(count.saturating_mul(size_of::<V>()))?;
        let mut corners = Vec::with_capacity(count);
        for _ in 0..count {
            corners.push(decode_v(reader)?);
        }
        let outcome = match u8::decode(reader)? {
            0 => PathOutcome::Complete,
            1 => PathOutcome::Incomplete,
            2 => PathOutcome::NoWay,
            _ => return Err(StateDecodeError::Invalid),
        };
        let count = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
        reader.charge_allocation(count.saturating_mul(12))?;
        let mut generations = Vec::with_capacity(count);
        for _ in 0..count {
            generations.push((<[i32; 2]>::decode(reader)?, u32::decode(reader)?));
        }
        let count = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
        reader.charge_allocation(count.saturating_mul(64))?;
        let mut links = Vec::with_capacity(count);
        for _ in 0..count {
            links.push(thrum_nav::LinkStep {
                link: u32::decode(reader)?,
                generation: u32::decode(reader)?,
                kind: u32::decode(reader)?,
                near: decode_v(reader)?,
                far: decode_v(reader)?,
                cost: N::decode(reader)?,
                corner: usize::try_from(u64::decode(reader)?)
                    .map_err(|_| StateDecodeError::Limit)?,
                entry: usize::try_from(u64::decode(reader)?)
                    .map_err(|_| StateDecodeError::Limit)?,
            });
        }
        Ok(Self {
            goal,
            corners,
            outcome,
            generations,
            links,
        })
    }
}

/// Authority state of the link trek, restored by rewind.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LinkTrekState {
    /// Each walker's goal index.
    pub goals: [Option<u8>; WALKERS],
    /// Each walker's held path.
    pub paths: [Option<LinkHeldPath>; WALKERS],
    /// Each walker's active link crossing.
    pub crossings: [Option<LinkCrossing>; WALKERS],
    /// Nav state of each nav agent.
    pub nav: [NavState; WALKERS],
}

impl StateEncode for LinkTrekState {
    fn encode(&self, digest: &mut Digest<'_>) {
        for goal in self.goals {
            goal.is_some().encode(digest);
            goal.unwrap_or(0).encode(digest);
        }
        for path in &self.paths {
            path.is_some().encode(digest);
            if let Some(p) = path {
                p.encode(digest);
            }
        }
        for crossing in &self.crossings {
            crossing.is_some().encode(digest);
            if let Some(c) = crossing {
                c.encode(digest);
            }
        }
        for nav in &self.nav {
            nav.encode(digest);
        }
    }

    fn is_finite(&self) -> bool {
        self.paths.iter().flatten().all(StateEncode::is_finite)
            && self.crossings.iter().flatten().all(StateEncode::is_finite)
            && self.nav.iter().all(StateEncode::is_finite)
    }
}

impl StateDecode for LinkTrekState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let mut goals = [None; WALKERS];
        for goal in &mut goals {
            let known = bool::decode(reader)?;
            let idx = u8::decode(reader)?;
            if !known && idx != 0 {
                return Err(StateDecodeError::Invalid);
            }
            *goal = known.then_some(idx);
        }
        let mut paths = [const { None }; WALKERS];
        for path in &mut paths {
            if bool::decode(reader)? {
                *path = Some(LinkHeldPath::decode(reader)?);
            }
        }
        let mut crossings = [None; WALKERS];
        for crossing in &mut crossings {
            if bool::decode(reader)? {
                *crossing = Some(LinkCrossing::decode(reader)?);
            }
        }
        let nav = [NavState::decode(reader)?, NavState::decode(reader)?];
        Ok(Self {
            goals,
            paths,
            crossings,
            nav,
        })
    }
}

/// Witnesses counted on the link trek.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LinkWitnesses {
    /// Jump links taken to their far end.
    pub jump_taken: usize,
    /// Drop links taken to their far end.
    pub drop_taken: usize,
    /// Ladder links taken to their far end.
    pub ladder_taken: usize,
    /// Held paths gone stale because their link closed.
    pub stale_link: usize,
    /// Rewinds whose replay changed a digest.
    pub changed_rewinds: usize,
    /// Rewinds across ticks where the abandoned run closed a link that the
    /// corrected run did not.
    pub abandoned_closed: usize,
}

#[derive(Debug, Clone, Copy, Default)]
struct TickObs {
    jump_taken: usize,
    drop_taken: usize,
    ladder_taken: usize,
    stale_link: usize,
}

/// One tick record of the link trek.
#[derive(Debug, Clone)]
pub struct LinkTickRecord {
    /// World digest.
    pub digest: u64,
    /// Resources after the tick.
    pub state: LinkTrekState,
    obs: TickObs,
}

/// Result of running the link trek.
#[derive(Debug, Clone)]
pub struct LinkTraceResult {
    /// Final timeline records.
    pub ticks: Vec<LinkTickRecord>,
    /// Witnesses on the final timeline + rewind witnesses.
    pub witnesses: LinkWitnesses,
    /// Parallel jobs executed.
    pub parallel_jobs: usize,
}

impl LinkTraceResult {
    /// Every tick's world digest in order.
    pub fn timeline(&self) -> Vec<u64> {
        self.ticks.iter().map(|t| t.digest).collect()
    }
}

struct LinkCandidate {
    meshes: [NavMesh; WALKERS],
    restores: u64,
    staged: LinkTrekState,
    batch: Vec<(Handle, Walker)>,
    obs: TickObs,
    parallel_jobs: usize,
}

fn link_batch(candidate: &LinkCandidate) -> &dyn Any {
    &candidate.batch
}

struct LinkGame {
    read: ReadPermit<Walker>,
    write: WritePermit<Walker>,
    level: FixedLevel,
    links: Vec<NavLink>,
    frames: LinkFrames,
    state: LinkTrekState,
    restores: u64,
}

impl LinkGame {
    fn sync_candidate(&self, candidate: &mut LinkCandidate) {
        let nav_level = NavLevel::new(&self.level).with_links(&self.links);
        if candidate.restores != self.restores {
            for i in 0..WALKERS {
                candidate.meshes[i].restore(&self.state.nav[i]);
                candidate.meshes[i].ready(nav_level, &NoStore, |jobs, build| {
                    jobs.iter_mut().for_each(build);
                });
            }
            candidate.restores = self.restores;
        }
    }

    fn simulate(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        _tick: u64,
        candidate: &mut LinkCandidate,
        edits: &mut EditWriter<'_, LinkCandidate>,
    ) -> Result<(), RegisteredWorldError> {
        self.sync_candidate(candidate);
        candidate.staged.clone_from(&self.state);
        candidate.obs = TickObs::default();

        // Collect handles and current positions of the two walkers.
        let column = world.column(&self.read)?;
        let mut entries: Vec<(Handle, Walker)> = Vec::with_capacity(WALKERS);
        for slot in 0..u32::try_from(WALKERS).unwrap_or(0) {
            let live = world
                .live_at_slot(slot)
                .ok_or(RegisteredWorldError::InvalidHandle)?;
            let walker = *column
                .at_slot(slot)
                .ok_or(RegisteredWorldError::InvalidHandle)?;
            entries.push((live.handle(), walker));
        }

        // Apply orders to staged state and meshes.
        for (actor, frame) in self.frames.iter().enumerate() {
            for &action in &frame.actions {
                match action {
                    LinkOrder::Goal(g) if actor < WALKERS => {
                        candidate.staged.goals[actor] = Some(g);
                        candidate.staged.paths[actor] = None;
                    }
                    LinkOrder::LinkOpen(id, open) => {
                        for (i, mesh) in candidate.meshes.iter_mut().enumerate() {
                            mesh.set_link_open(id, open);
                            if open
                                && candidate.staged.paths[i]
                                    .as_ref()
                                    .is_some_and(|p| p.outcome != PathOutcome::Complete)
                            {
                                candidate.staged.paths[i] = None;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        // Check staleness and run any needed path searches in parallel.
        struct SearchJob {
            walker: usize,
            start: V,
            goal: V,
            path: Option<NavPath>,
            stale_link: bool,
        }
        let mut jobs: Vec<SearchJob> = Vec::new();
        for (i, &(_, w)) in entries.iter().enumerate() {
            if candidate.staged.crossings[i].is_some() {
                continue;
            }
            let Some(g_idx) = candidate.staged.goals[i] else {
                continue;
            };
            let goal = link_goal(g_idx);
            let mut need_search = candidate.staged.paths[i].is_none();
            let mut stale_link = false;
            if let Some(held) = &candidate.staged.paths[i] {
                let p = held.path();
                if candidate.meshes[i]
                    .next_corner(&p, w.foot, ratio(3, 10))
                    .is_err()
                {
                    need_search = true;
                    stale_link = !held.links.is_empty();
                }
            }
            if need_search {
                jobs.push(SearchJob {
                    walker: i,
                    start: w.foot,
                    goal,
                    path: None,
                    stale_link,
                });
            }
        }
        if !jobs.is_empty() {
            let parallel = executor.mode() == ExecutionMode::RayonForced;
            if parallel {
                candidate.parallel_jobs += jobs.len();
            }
            let meshes = &candidate.meshes;
            executor.for_each_mut(&mut jobs, |job| {
                job.path = meshes[job.walker].path(job.start, job.goal, 10_000);
            });
        }
        for job in jobs {
            if job.stale_link {
                candidate.obs.stale_link += 1;
            }
            candidate.staged.paths[job.walker] = job.path.map(|p| LinkHeldPath::new(job.goal, p));
        }

        // Advance each walker along its crossing or held path.
        let stride = ratio(1, 2);
        let reach = ratio(3, 10);
        candidate.batch.clear();
        for (i, &(handle, w)) in entries.iter().enumerate() {
            let mut foot = w.foot;
            if let Some(mut c) = candidate.staged.crossings[i] {
                c.step += 1;
                let t = ratio(i32::from(c.step), i32::from(CROSS_STEPS));
                foot = c.near + (c.far - c.near) * t;
                if c.step >= CROSS_STEPS {
                    foot = c.far;
                    candidate.staged.crossings[i] = None;
                    match c.kind {
                        KIND_JUMP => candidate.obs.jump_taken += 1,
                        KIND_DROP => candidate.obs.drop_taken += 1,
                        KIND_LADDER => candidate.obs.ladder_taken += 1,
                        _ => {}
                    }
                } else {
                    candidate.staged.crossings[i] = Some(c);
                }
            } else if let Some(held) = &candidate.staged.paths[i] {
                let p = held.path();
                match candidate.meshes[i].next_corner(&p, foot, reach) {
                    Ok(NextCorner::Corner { at, .. }) => {
                        let agent = candidate.meshes[i].agent();
                        foot = step_toward(&self.level, agent, agent.layers, foot, at, stride);
                    }
                    Ok(NextCorner::Link {
                        link,
                        kind,
                        near,
                        far,
                        ..
                    }) => {
                        let step = 1u8;
                        let t = ratio(i32::from(step), i32::from(CROSS_STEPS));
                        foot = near + (far - near) * t;
                        candidate.staged.crossings[i] = Some(LinkCrossing {
                            link,
                            kind,
                            near,
                            far,
                            step,
                        });
                    }
                    Ok(NextCorner::Arrived) | Err(_) => {}
                }
            }
            candidate.staged.nav[i] = candidate.meshes[i].state().clone();
            candidate.batch.push((
                handle,
                Walker {
                    foot,
                    agent: w.agent,
                },
            ));
        }
        edits.push(Edit::replace_batch(&self.write, link_batch));
        Ok(())
    }
}

impl TickGame for LinkGame {
    type Error = RegisteredWorldError;
    type Candidate = LinkCandidate;
    type ParallelOutput = ();

    fn reset_candidate(&self, _: &mut LinkCandidate) {}
    fn reset_parallel_output(&self, (): &mut ()) {}
    fn merge_parallel(
        &self,
        _: SystemId,
        (): &mut (),
        _: &mut LinkCandidate,
        _: u64,
        _: &mut EditWriter<'_, LinkCandidate>,
    ) {
    }

    fn apply(&mut self, _: &WorldRead<'_>, _: u64, candidate: &LinkCandidate) {
        self.state.clone_from(&candidate.staged);
    }
}

impl HistoryGame for LinkGame {
    type HistoryState = LinkTrekState;
    type HistoryRecord = LinkFrames;
    type TickRequest = LinkFrames;

    fn history_revision(&self) -> u64 {
        0
    }
    fn history_state(&self) -> &LinkTrekState {
        &self.state
    }
    fn restore_history_state(&mut self, state: &LinkTrekState) {
        self.state.clone_from(state);
        self.restores = self.restores.wrapping_add(1);
    }
    fn new_history_record(&self) -> LinkFrames {
        self.frames.clone()
    }
    fn record_history_tick(&self, request: &LinkFrames, record: &mut LinkFrames) {
        record.clone_from(request);
    }
    fn prepare_history_tick(
        &mut self,
        _: &GameRuntime<Self>,
        tick: u64,
        record: &LinkFrames,
    ) -> Result<(), Self::Error> {
        for (index, frame) in (0u64..).zip(record) {
            let warden = index == WARDEN;
            let valid = frame.tick == tick
                && frame.actor.0 == index
                && frame.validate_axes().is_ok()
                && frame.actions.iter().all(|order| match order {
                    LinkOrder::Goal(g) => !warden && usize::from(*g) < LINK_GOALS,
                    LinkOrder::LinkOpen(_, _) => warden,
                });
            if !valid {
                return Err(RegisteredWorldError::InvalidHandle);
            }
        }
        self.frames.clone_from(record);
        Ok(())
    }
}

fn record_tick(
    runtime: &GameRuntime<LinkGame>,
    game: &LinkGame,
    candidate: &LinkCandidate,
) -> LinkTickRecord {
    LinkTickRecord {
        digest: runtime
            .world_digest(&game.state, |_, _| {})
            .expect("link trek schema"),
        state: game.state.clone(),
        obs: candidate.obs,
    }
}

/// Run the link trek: straight with corrected orders, or with rewinds;
/// serially or with the rules scheduled in parallel.
///
/// # Panics
/// If the registered runtime refuses the trace or its history.
pub fn run_links(straight: bool, parallel: bool) -> LinkTraceResult {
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
            LinkGame::simulate,
        )],
    )
    .expect("link runtime");
    if parallel {
        runtime.set_execution_mode(ExecutionMode::RayonForced);
    }

    for (index, agent) in (0u32..).zip(0..WALKERS) {
        let foot = link_start(agent);
        runtime
            .seed(StableId(u128::from(index) + 1), |writer| {
                writer.add(Walker { foot, agent: index })?;
                Ok(())
            })
            .expect("seed walker");
    }

    let (level, links) = link_level();
    let nav_level = NavLevel::new(&level).with_links(&links);
    let agents = link_agents();
    let meshes: [NavMesh; WALKERS] = std::array::from_fn(|i| {
        NavMesh::build_whole(nav_level, agents[i], &mut TileBuilder::default())
    });
    let initial_state = LinkTrekState {
        goals: [None; WALKERS],
        paths: [const { None }; WALKERS],
        crossings: [None; WALKERS],
        nav: std::array::from_fn(|i| meshes[i].state().clone()),
    };

    let mut game = LinkGame {
        read: runtime.read_permit(id).expect("walker read"),
        write: runtime.write_permit(id).expect("walker write"),
        level,
        links,
        frames: link_frames(0, true),
        state: initial_state.clone(),
        restores: 0,
    };
    let mut candidate = LinkCandidate {
        meshes,
        restores: 0,
        staged: initial_state,
        batch: Vec::with_capacity(WALKERS),
        obs: TickObs::default(),
        parallel_jobs: 0,
    };
    runtime.publish_initial(&mut game, &mut candidate);

    let mut history = RuntimeHistory::new(&runtime, &game, LINK_WINDOW);
    let mut ticks: Vec<LinkTickRecord> = Vec::with_capacity(usize::try_from(LINK_TICKS).unwrap());
    let mut witnesses = LinkWitnesses::default();

    for tick in 1..=LINK_TICKS {
        history
            .step(
                &mut runtime,
                &mut game,
                &mut candidate,
                &link_frames(tick, straight),
            )
            .expect("link trek tick");
        ticks.push(record_tick(&runtime, &game, &candidate));
        if straight || !LINK_REWINDS.contains(&tick) {
            continue;
        }
        history
            .rewind(&mut runtime, &mut game, LINK_WINDOW.get())
            .expect("eight-tick rewind");
        let first = tick + 1 - u64::try_from(LINK_WINDOW.get()).unwrap_or(0);
        for amended in first..=tick {
            history
                .amend_future(
                    &runtime,
                    &game,
                    amended,
                    |_| Ok(link_frames(amended, true)),
                    |record, corrected| *record = corrected,
                )
                .expect("correct recorded orders");
        }
        let (mut changed, mut closed_in_abandoned) = (false, false);
        while history
            .replay_next(&mut runtime, &mut game, &mut candidate)
            .expect("replay link trek")
        {
            let index = usize::try_from(runtime.tick() - 1).expect("timeline index");
            let corrected = record_tick(&runtime, &game, &candidate);
            let abandoned = &ticks[index];
            changed |= abandoned.digest != corrected.digest;
            closed_in_abandoned |= (0..WALKERS).any(|i| {
                abandoned.state.nav[i].links().any(|(id, la)| {
                    !la.open && corrected.state.nav[i].link(id).is_some_and(|lb| lb.open)
                })
            });
            ticks[index] = corrected;
        }
        witnesses.changed_rewinds += usize::from(changed);
        witnesses.abandoned_closed += usize::from(closed_in_abandoned);
    }

    for rec in &ticks {
        witnesses.jump_taken += rec.obs.jump_taken;
        witnesses.drop_taken += rec.obs.drop_taken;
        witnesses.ladder_taken += rec.obs.ladder_taken;
        witnesses.stale_link += rec.obs.stale_link;
    }

    LinkTraceResult {
        ticks,
        witnesses,
        parallel_jobs: candidate.parallel_jobs,
    }
}
