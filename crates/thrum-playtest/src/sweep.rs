//! Paired-seed parameter sweeps, statistical comparisons, and compact sweep storage.

mod report;
mod stats;
mod storage;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Serialize, de::DeserializeOwned};

pub use report::{
    SettingComparison, SettingReport, SettingValue, SweepAccounting, SweepArmSlice, SweepReport,
    build_sweep_report,
};
pub use stats::{
    ComparisonRanking, MetricComparison, MetricDirection, MetricDistribution, MetricExtractor,
    MetricSpec, PAIRED_T_METHOD, PAIRED_T_MIN_PAIRS, PreferredSetting, Uncertainty, UnrankedReason,
    compare_paired_metric,
};
pub use storage::{
    CompactTrialResult, CompactTrialStatus, SelectedTrace, SweepStorage, TraceRole, TrialTrace,
    select_traces_for_arms,
};

use crate::{ParameterValue, PlaytestError, Runner, Scenario, StopCondition, TrialResult};

/// Specification of a paired-seed sweep varying one shared setting across a baseline and candidates.
///
/// Rules, start state, input plan, fixed base parameters, and stop condition stay identical across
/// every arm so settings are compared on the exact same seeds.
#[derive(Clone, Debug, PartialEq)]
pub struct SweepSpec<S, P> {
    /// Stable rule-set identity for the game build.
    pub rule_set: String,
    /// Distinct seeds evaluated for every setting arm.
    pub seeds: Vec<u64>,
    /// Initial state loaded before tick 1 for every scenario.
    pub start: S,
    /// Fixed input plan delivered identically across settings.
    pub input: P,
    /// Fixed parameters shared across all setting arms.
    pub base_parameters: BTreeMap<String, ParameterValue>,
    /// Stop condition shared across all setting arms.
    pub stop: StopCondition,
    /// Baseline setting arm.
    pub baseline: SettingValue,
    /// Candidate setting arms compared against `baseline`.
    pub candidates: Vec<SettingValue>,
}

impl<S, P> SweepSpec<S, P> {
    /// Construct a sweep specification with a baseline setting and candidate settings.
    pub fn new(
        rule_set: impl Into<String>,
        seeds: Vec<u64>,
        start: S,
        input: P,
        stop: StopCondition,
        baseline: SettingValue,
        candidates: Vec<SettingValue>,
    ) -> Self {
        Self {
            rule_set: rule_set.into(),
            seeds,
            start,
            input,
            base_parameters: BTreeMap::new(),
            stop,
            baseline,
            candidates,
        }
    }

    /// Add a fixed parameter shared by every setting arm in the sweep.
    #[must_use]
    pub fn with_base_parameter(
        mut self,
        name: impl Into<String>,
        value: impl Into<ParameterValue>,
    ) -> Self {
        self.base_parameters.insert(name.into(), value.into());
        self
    }

    /// All settings in sweep order: baseline first, followed by candidates.
    pub fn all_settings(&self) -> Vec<SettingValue> {
        let mut settings = Vec::with_capacity(1 + self.candidates.len());
        settings.push(self.baseline.clone());
        settings.extend(self.candidates.iter().cloned());
        settings
    }

    /// Expand this sweep into flat scenarios ordered by setting arm, then seed.
    pub fn scenarios(&self) -> Vec<Scenario<S, P>>
    where
        S: Clone,
        P: Clone,
    {
        let settings = self.all_settings();
        let mut scenarios = Vec::with_capacity(settings.len() * self.seeds.len());
        for setting in &settings {
            for &seed in &self.seeds {
                let mut parameters = self.base_parameters.clone();
                parameters.insert(setting.name.clone(), setting.value.clone());
                scenarios.push(Scenario {
                    rule_set: self.rule_set.clone(),
                    seed,
                    start: self.start.clone(),
                    input: self.input.clone(),
                    parameters,
                    stop: self.stop,
                });
            }
        }
        scenarios
    }

    /// Run all scenarios of this sweep on `runner` and group results by setting arm.
    ///
    /// # Errors
    /// Returns [`PlaytestError::InvalidConfig`] if `seeds` is empty or contains duplicate seeds,
    /// or propagates worker/protocol errors from [`Runner::run_batch`].
    pub fn run<M>(&self, runner: &Runner) -> Result<SweepBatch<S, P, M>, PlaytestError>
    where
        S: Clone + Serialize + Send + Sync,
        P: Clone + Serialize + Send + Sync,
        M: DeserializeOwned + Send,
    {
        if self.seeds.is_empty() {
            return Err(PlaytestError::InvalidConfig(
                "sweep requires at least one seed",
            ));
        }
        let mut unique_seeds = BTreeSet::new();
        for &seed in &self.seeds {
            if !unique_seeds.insert(seed) {
                return Err(PlaytestError::InvalidConfig("sweep seeds must be distinct"));
            }
        }

        let settings = self.all_settings();
        let scenarios = self.scenarios();
        let batch = runner.run_batch::<S, P, M>(&scenarios)?;
        let flat = batch.into_results();

        let seed_count = self.seeds.len();
        let mut arms = Vec::with_capacity(settings.len());
        let mut iter = flat.into_iter();
        for setting in settings {
            let arm_results: Vec<TrialResult<S, P, M>> = iter.by_ref().take(seed_count).collect();
            arms.push(SweepArmResults {
                setting,
                results: arm_results,
            });
        }

        Ok(SweepBatch {
            rule_set: self.rule_set.clone(),
            start: self.start.clone(),
            input: self.input.clone(),
            base_parameters: self.base_parameters.clone(),
            stop: self.stop,
            arms,
        })
    }
}

/// Completed and failed results for one setting arm in a [`SweepBatch`].
#[derive(Clone, Debug, PartialEq)]
pub struct SweepArmResults<S, P, M> {
    /// Setting parameter name and value.
    pub setting: SettingValue,
    /// Results in the sweep's seed order.
    pub results: Vec<TrialResult<S, P, M>>,
}

/// Raw results of a completed sweep, grouped by setting arm.
#[derive(Clone, Debug, PartialEq)]
pub struct SweepBatch<S, P, M> {
    /// Shared rule-set identity for the sweep.
    pub rule_set: String,
    /// Shared initial state for the sweep.
    pub start: S,
    /// Shared input plan for the sweep.
    pub input: P,
    /// Shared fixed parameters across all arms of the sweep.
    pub base_parameters: BTreeMap<String, ParameterValue>,
    /// Shared stop condition for the sweep.
    pub stop: StopCondition,
    /// Per-setting arms (index `0` is the baseline).
    pub arms: Vec<SweepArmResults<S, P, M>>,
}

impl<S, P, M> SweepBatch<S, P, M> {
    /// Borrow per-setting arms as `(SettingValue, &[TrialResult])` pairs.
    fn arm_slices(&self) -> Vec<SweepArmSlice<'_, S, P, M>> {
        self.arms
            .iter()
            .map(|arm| (arm.setting.clone(), arm.results.as_slice()))
            .collect()
    }

    /// Aggregate per-setting distributions, paired comparisons, and trial accounting into a [`SweepReport`].
    ///
    /// # Errors
    /// Returns [`PlaytestError::InvalidConfig`] if the batch has no setting arms.
    pub fn report(
        &self,
        metrics: &[MetricSpec<M>],
        goal_missed: impl Fn(&M) -> bool,
    ) -> Result<SweepReport, PlaytestError> {
        let slices = self.arm_slices();
        build_sweep_report(&self.rule_set, &slices, metrics, goal_missed)
    }

    /// Select each setting's median run, worst missed goal, and farthest outlier for full tracing.
    pub fn select_traces(
        &self,
        primary_metric: impl Fn(&M) -> Option<f64>,
        goal_missed: impl Fn(&M) -> bool,
        miss_severity: impl Fn(&M) -> f64,
    ) -> Vec<SelectedTrace> {
        let slices = self.arm_slices();
        select_traces_for_arms(&slices, primary_metric, goal_missed, miss_severity)
    }

    /// Convert this batch into [`SweepStorage`] with one compact result per trial and full traces
    /// captured only for the `selected` trials.
    ///
    /// # Errors
    /// Propagates any error returned by `trace_fn`.
    pub fn to_storage<C, F, E>(
        &self,
        selected: &[SelectedTrace],
        compact_metrics: impl Fn(&M) -> C,
        mut trace_fn: impl FnMut(&Scenario<S, P>) -> Result<Vec<F>, E>,
    ) -> Result<SweepStorage<S, P, C, F>, E>
    where
        S: Clone,
        P: Clone,
    {
        let total_trials: usize = self.arms.iter().map(|arm| arm.results.len()).sum();
        let mut compact_results = Vec::with_capacity(total_trials);
        for arm in &self.arms {
            for result in &arm.results {
                compact_results.push(CompactTrialResult::from_trial_result(
                    arm.setting.clone(),
                    result,
                    &compact_metrics,
                ));
            }
        }

        let mut traces = Vec::with_capacity(selected.len());
        for pick in selected {
            let Some(arm) = self.arms.get(pick.setting_index) else {
                continue;
            };
            let Some(result) = arm.results.get(pick.trial_index) else {
                continue;
            };
            let Some(outcome) = result.status.outcome() else {
                continue;
            };
            let frames = trace_fn(&result.scenario)?;
            traces.push(TrialTrace {
                setting: pick.setting.clone(),
                roles: pick.roles.clone(),
                scenario: result.scenario.clone(),
                digest: outcome.digest,
                ticks_run: outcome.ticks_run,
                stop_reason: outcome.stop_reason,
                frames,
            });
        }

        Ok(SweepStorage {
            rule_set: self.rule_set.clone(),
            start: self.start.clone(),
            input: self.input.clone(),
            base_parameters: self.base_parameters.clone(),
            stop: self.stop,
            compact_results,
            traces,
        })
    }
}
