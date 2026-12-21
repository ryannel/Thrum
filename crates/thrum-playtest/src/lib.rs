//! Headless seeded trial orchestration and worker protocol for Thrum games.
//!
//! This crate defines game-agnostic scenarios, trial outcomes, infrastructure failures,
//! a worker-process stdio loop, and a multi-worker process runner. Games supply their
//! own start states, input plans, shared settings, stop conditions, and metrics.

mod error;
mod runner;
mod scenario;
pub mod sweep;
mod trial;
mod worker;

pub use error::PlaytestError;
pub use runner::{DispatchObserver, Runner, RunnerConfig, WorkerHandle};
pub use scenario::{ParameterValue, Scenario, StopCondition};
pub use sweep::{
    CompactTrialResult, CompactTrialStatus, ComparisonRanking, MetricComparison, MetricDirection,
    MetricDistribution, MetricExtractor, MetricSpec, PAIRED_T_METHOD, PAIRED_T_MIN_PAIRS,
    PreferredSetting, SelectedTrace, SettingComparison, SettingReport, SettingValue,
    SweepAccounting, SweepArmResults, SweepArmSlice, SweepBatch, SweepReport, SweepSpec,
    SweepStorage, TraceRole, TrialTrace, Uncertainty, UnrankedReason, build_sweep_report,
    compare_paired_metric, select_traces_for_arms,
};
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

    #[test]
    fn sweep_spec_rejects_empty_or_duplicate_seeds() {
        let runner = Runner::new(RunnerConfig::new("worker", 1)).expect("runner");
        let empty = SweepSpec::new(
            "rules-v1",
            Vec::new(),
            0_i32,
            "plan",
            StopCondition::ticks(10),
            SettingValue::new("gain", 1.0_f64),
            vec![SettingValue::new("gain", 1.2_f64)],
        );
        assert!(matches!(
            empty.run::<u32>(&runner),
            Err(PlaytestError::InvalidConfig(_))
        ));

        let duplicate = SweepSpec::new(
            "rules-v1",
            vec![1, 2, 1],
            0_i32,
            "plan",
            StopCondition::ticks(10),
            SettingValue::new("gain", 1.0_f64),
            vec![SettingValue::new("gain", 1.2_f64)],
        );
        assert!(matches!(
            duplicate.run::<u32>(&runner),
            Err(PlaytestError::InvalidConfig(_))
        ));
    }

    #[test]
    fn paired_metric_comparison_ranks_only_when_interval_excludes_zero() {
        use std::collections::BTreeMap;

        let base = BTreeMap::from([(1, 1.0), (2, 2.0), (3, 3.0), (4, 4.0)]);
        let better_lower = BTreeMap::from([(1, 0.5), (2, 1.4), (3, 2.5), (4, 3.6)]);
        let cmp = compare_paired_metric(
            "error",
            Some(MetricDirection::LowerIsBetter),
            &base,
            &better_lower,
        );
        assert_eq!(cmp.pair_count, 4);
        assert_eq!(
            cmp.ranking,
            ComparisonRanking::Ranked {
                preferred: PreferredSetting::Candidate,
            }
        );

        let single_base = BTreeMap::from([(1, 10.0)]);
        let single_cand = BTreeMap::from([(1, 11.0)]);
        let single_cmp = compare_paired_metric(
            "latency",
            Some(MetricDirection::LowerIsBetter),
            &single_base,
            &single_cand,
        );
        assert_eq!(single_cmp.pair_count, 1);
        assert_eq!(single_cmp.mean_difference, Some(1.0));
        assert!(matches!(
            single_cmp.uncertainty,
            Uncertainty::Insufficient {
                required_pairs: 2,
                available_pairs: 1,
                ..
            }
        ));
        assert_eq!(
            single_cmp.ranking,
            ComparisonRanking::Unranked {
                reason: UnrankedReason::InsufficientPairs,
            }
        );
    }
}
