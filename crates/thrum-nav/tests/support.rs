//! The executor the registered runtime hands a rule, so a test runs work
//! on the runtime's own workers.

use thrum_core::{
    WorldEpoch,
    sim::{
        ComponentRegistry, EditWriter, ExecutionMode, Executor, GameRuntime, RegisteredSystem,
        RegisteredWorldError, Stage, SystemId, SystemSpec, TickGame, WorldRead,
    },
};

/// A rule that hands out the executor it was given, after checking it is the one asked for.
struct Probe {
    many: bool,
}

impl Probe {
    fn simulate(
        &self,
        _: &WorldRead<'_>,
        executor: Executor,
        _: u64,
        candidate: &mut Option<Executor>,
        _: &mut EditWriter<'_, Option<Executor>>,
    ) -> Result<(), RegisteredWorldError> {
        if (executor.mode() == ExecutionMode::RayonForced) != self.many {
            return Err(RegisteredWorldError::InvalidHandle);
        }
        *candidate = Some(executor);
        Ok(())
    }
}

impl TickGame for Probe {
    type Error = RegisteredWorldError;
    type Candidate = Option<Executor>;
    type ParallelOutput = ();
    fn reset_candidate(&self, _: &mut Option<Executor>) {}
    fn reset_parallel_output(&self, (): &mut ()) {}
    fn merge_parallel(
        &self,
        _: SystemId,
        (): &mut (),
        _: &mut Option<Executor>,
        _: u64,
        _: &mut EditWriter<'_, Option<Executor>>,
    ) {
    }
    fn apply(&mut self, _: &WorldRead<'_>, _: u64, _: &Option<Executor>) {}
}

/// The executor the registered runtime hands a rule: one worker, or every worker forced.
pub(crate) fn executor(many: bool) -> Executor {
    let mut runtime = GameRuntime::new_published(
        WorldEpoch(1),
        1,
        ComponentRegistry::default(),
        vec![RegisteredSystem::new(
            SystemSpec {
                id: SystemId(1),
                stage: Stage::Simulate,
                after: vec![],
                accesses: vec![],
            },
            Probe::simulate,
        )],
    )
    .expect("probe runtime");
    if many {
        runtime.set_execution_mode(ExecutionMode::RayonForced);
    }
    let mut probe = Probe { many };
    let mut candidate = None;
    runtime.publish_initial(&mut probe, &mut candidate);
    runtime
        .step(&mut probe, &mut candidate)
        .expect("probe tick");
    let executor = candidate.expect("the rule ran");
    assert_eq!(
        executor.mode(),
        if many {
            ExecutionMode::RayonForced
        } else {
            ExecutionMode::Serial
        }
    );
    executor
}
