//! Headless seeded trial orchestration and worker protocol for Thrum games.
//!
//! This crate defines game-agnostic scenarios, trial outcomes, infrastructure failures,
//! a worker-process stdio loop, and a multi-worker process runner. Games supply their
//! own start states, input plans, shared settings, stop conditions, and metrics.

mod error;
mod runner;
mod scenario;
mod trial;
mod worker;

pub use error::PlaytestError;
pub use runner::{DispatchObserver, Runner, RunnerConfig, WorkerHandle};
pub use scenario::{ParameterValue, Scenario, StopCondition};
pub use trial::{
    BatchResults, FailureKind, InfrastructureFailure, StopReason, TrialOutcome, TrialResult,
    TrialStatus,
};
pub use worker::{TrialRunner, run_worker_stdio};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runner_rejects_zero_workers_and_empty_program() {
        assert!(matches!(
            Runner::new(RunnerConfig::new("worker", 0)),
            Err(PlaytestError::InvalidConfig(_))
        ));
        assert!(matches!(
            Runner::new(RunnerConfig::new("", 1)),
            Err(PlaytestError::InvalidConfig(_))
        ));
    }

    #[test]
    fn scenario_keys_are_order_independent_for_parameters() {
        let a = Scenario::new("rules-v1", 7, 0_i32, "plan", StopCondition::ticks(10))
            .with_parameter("alpha", 1.0_f64)
            .with_parameter("beta", true);
        let b = Scenario::new("rules-v1", 7, 0_i32, "plan", StopCondition::ticks(10))
            .with_parameter("beta", true)
            .with_parameter("alpha", 1.0_f64);
        assert_eq!(
            a.canonical_key().expect("key a"),
            b.canonical_key().expect("key b")
        );
        assert_eq!(a.number_parameter("alpha"), Some(1.0));
        assert_eq!(a.toggle_parameter("beta"), Some(true));
    }

    #[test]
    fn trial_status_keeps_outcomes_and_infrastructure_failures_apart() {
        let outcome = TrialStatus::Outcome(TrialOutcome {
            digest: 42,
            ticks_run: 10,
            stop_reason: StopReason::TickLimit,
            metrics: 99_u32,
        });
        assert!(outcome.outcome().is_some());
        assert!(outcome.failure().is_none());

        let failure: TrialStatus<u32> = TrialStatus::InfrastructureFailure(InfrastructureFailure {
            kind: FailureKind::TimedOut,
            detail: "exceeded timeout".to_owned(),
        });
        assert!(failure.outcome().is_none());
        assert!(failure.failure().is_some());
    }
}
