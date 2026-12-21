use thrum_core::{
    WorldEpoch,
    profile::{Number, StateDecode},
    sim::{
        ComponentRegistry, EditWriter, Executor, GameRuntime, HistoryGame, RegisteredSystem,
        RegisteredWorldError, RuntimeError, Stage, SystemId, SystemSpec, TickGame, WorldRead,
    },
};
use thrum_sim3d::FixedLevel;

use crate::{DeformableError, DeformableWorld, StepConfig, StepMetrics};

/// Per-tick request recorded by [`thrum_core::sim::RuntimeHistory`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixtureTick {
    /// Tick duration in seconds (zero for a paused/zero-duration tick).
    pub dt: Number,
    /// Fixed-collision stage index for this tick (used by moving press boxes).
    pub level_stage: u32,
}

/// Candidate state produced by one authoritative deformable simulation tick.
#[derive(Debug, Clone, Default)]
pub struct DeformableCandidate {
    /// Stepped deformable world state for this candidate tick.
    pub world: DeformableWorld,
    /// Per-tick work counts and constraint error peaks.
    pub metrics: StepMetrics,
}

/// Authoritative [`TickGame`] and [`HistoryGame`] hosting a [`DeformableWorld`] inside [`GameRuntime`].
pub struct DeformableGame {
    /// Committed authoritative deformable world state.
    pub world: DeformableWorld,
    /// Solver settings for each tick.
    pub config: StepConfig,
    /// Active fixed-collision level for the current tick, if any.
    pub level: Option<FixedLevel>,
    /// Current tick's request parameters.
    pub current_tick: FixtureTick,
    /// Optional builder that supplies the fixed-collision level for a given `level_stage`.
    level_for_stage: Option<fn(u32) -> FixedLevel>,
    /// Cached stage currently held in `level`.
    cached_stage: Option<u32>,
}

impl DeformableGame {
    /// Construct a new authoritative deformable game and its registered [`GameRuntime`].
    ///
    /// # Errors
    /// Propagates any runtime registration error.
    pub fn new_runtime(
        epoch: WorldEpoch,
        world: DeformableWorld,
        config: StepConfig,
        level: Option<FixedLevel>,
        level_for_stage: Option<fn(u32) -> FixedLevel>,
    ) -> Result<(GameRuntime<Self>, Self, DeformableCandidate), RuntimeError> {
        let registry = ComponentRegistry::default();
        let id = SystemId(1);
        let runtime = GameRuntime::new_published(
            epoch,
            1,
            registry,
            vec![RegisteredSystem::new(
                SystemSpec {
                    id,
                    stage: Stage::Simulate,
                    after: vec![],
                    accesses: vec![],
                },
                Self::simulate,
            )],
        )?;
        let game = Self {
            world,
            config,
            level,
            current_tick: FixtureTick {
                dt: config.dt,
                level_stage: 0,
            },
            level_for_stage,
            cached_stage: None,
        };
        let candidate = DeformableCandidate {
            world: game.world.clone(),
            metrics: StepMetrics::default(),
        };
        Ok((runtime, game, candidate))
    }

    fn simulate(
        &self,
        _: &WorldRead<'_>,
        _: Executor,
        _: u64,
        candidate: &mut DeformableCandidate,
        _: &mut EditWriter<'_, DeformableCandidate>,
    ) -> Result<(), RegisteredWorldError> {
        let mut step_config = self.config;
        step_config.dt = self.current_tick.dt;
        let metrics = candidate
            .world
            .step(step_config, self.level.as_ref())
            .map_err(|_: DeformableError| RegisteredWorldError::InvalidHandle)?;
        candidate.metrics = metrics;
        Ok(())
    }

    /// Update the active fixed-collision level for `stage` if a stage builder is installed.
    pub fn sync_level(&mut self, stage: u32) {
        if let Some(builder) = self.level_for_stage
            && self.cached_stage != Some(stage)
        {
            self.level = Some(builder(stage));
            self.cached_stage = Some(stage);
        }
    }
}

impl TickGame for DeformableGame {
    type Error = RegisteredWorldError;
    type Candidate = DeformableCandidate;
    type ParallelOutput = ();

    fn reset_candidate(&self, candidate: &mut DeformableCandidate) {
        candidate.world.clone_from(&self.world);
        candidate.metrics = StepMetrics::default();
    }

    fn reset_parallel_output(&self, (): &mut ()) {}

    fn profile_resources<'a>(
        &self,
        candidate: &'a DeformableCandidate,
    ) -> Option<&'a dyn StateDecode> {
        Some(&candidate.world)
    }

    fn merge_parallel(
        &self,
        _: SystemId,
        (): &mut (),
        _: &mut DeformableCandidate,
        _: u64,
        _: &mut EditWriter<'_, DeformableCandidate>,
    ) {
    }

    fn apply(&mut self, _: &WorldRead<'_>, _: u64, candidate: &DeformableCandidate) {
        self.world.clone_from(&candidate.world);
    }
}

impl HistoryGame for DeformableGame {
    type HistoryState = DeformableWorld;
    type HistoryRecord = FixtureTick;
    type TickRequest = FixtureTick;

    fn history_revision(&self) -> u64 {
        0
    }

    fn history_state(&self) -> &DeformableWorld {
        &self.world
    }

    fn restore_history_state(&mut self, state: &DeformableWorld) {
        self.world.clone_from(state);
    }

    fn new_history_record(&self) -> FixtureTick {
        self.current_tick
    }

    fn record_history_tick(&self, request: &FixtureTick, record: &mut FixtureTick) {
        *record = *request;
    }

    fn prepare_history_tick(
        &mut self,
        _: &GameRuntime<Self>,
        _: u64,
        record: &FixtureTick,
    ) -> Result<(), Self::Error> {
        self.current_tick = *record;
        self.sync_level(record.level_stage);
        Ok(())
    }
}
