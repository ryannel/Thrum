use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    FailureKind, ParameterValue, PlaytestError, Scenario, StopCondition, StopReason, TrialResult,
    TrialStatus,
    sweep::{
        report::{SettingValue, SweepArmSlice},
        stats::percentile_sorted,
    },
};

/// Compact per-trial outcome or infrastructure failure status.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CompactTrialStatus<C> {
    /// Completed trial outcome with compact game metrics.
    #[serde(rename = "ok")]
    Outcome {
        /// Authoritative world digest after the final stepped tick.
        #[serde(rename = "d")]
        digest: u64,
        /// Number of ticks stepped before the trial stopped.
        #[serde(rename = "t")]
        ticks_run: u64,
        /// Which boundary ended the trial.
        #[serde(rename = "s")]
        stop_reason: StopReason,
        /// Compact game-defined metrics.
        #[serde(rename = "m")]
        metrics: C,
    },
    /// Infrastructure failure category (no digest or game metrics).
    #[serde(rename = "err")]
    Failed {
        /// Category of the infrastructure failure.
        #[serde(rename = "k")]
        kind: FailureKind,
    },
}

/// Compact stored result for one trial in a sweep, identifying its seed and setting value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompactTrialResult<C> {
    /// Deterministic seed of the scenario.
    #[serde(rename = "s")]
    pub seed: u64,
    /// Shared setting name and value for this trial.
    #[serde(rename = "p")]
    pub setting: SettingValue,
    /// Compact outcome or infrastructure failure.
    #[serde(rename = "r")]
    pub status: CompactTrialStatus<C>,
}

impl<C> CompactTrialResult<C> {
    /// Convert a full [`TrialResult`] and its setting into a compact stored result.
    pub fn from_trial_result<S, P, M>(
        setting: SettingValue,
        result: &TrialResult<S, P, M>,
        compact_metrics: impl Fn(&M) -> C,
    ) -> Self {
        let status = match &result.status {
            TrialStatus::Outcome(outcome) => CompactTrialStatus::Outcome {
                digest: outcome.digest,
                ticks_run: outcome.ticks_run,
                stop_reason: outcome.stop_reason,
                metrics: compact_metrics(&outcome.metrics),
            },
            TrialStatus::InfrastructureFailure(failure) => {
                CompactTrialStatus::Failed { kind: failure.kind }
            }
        };
        Self {
            seed: result.scenario.seed,
            setting,
            status,
        }
    }

    /// Encoded JSON byte length of this compact result.
    ///
    /// # Errors
    /// Returns [`PlaytestError::Codec`] if serialization fails.
    pub fn serialized_bytes(&self) -> Result<usize, PlaytestError>
    where
        C: Serialize,
    {
        Ok(serde_json::to_vec(self)?.len())
    }
}

/// Why a trial was selected to retain a full per-tick trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TraceRole {
    /// Representative median run for this setting.
    Median,
    /// Worst missed-goal run for this setting.
    WorstMissedGoal,
    /// Farthest outlier from the setting's median.
    FarthestOutlier,
}

/// A trial chosen for full-trace retention within a setting arm.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SelectedTrace {
    /// Index of the setting arm in the sweep.
    pub setting_index: usize,
    /// Index of the trial within that setting arm.
    pub trial_index: usize,
    /// Setting parameter name and value.
    pub setting: SettingValue,
    /// Seed of the selected trial.
    pub seed: u64,
    /// Roles this trial fills for its setting (one to three roles).
    pub roles: Vec<TraceRole>,
}

/// Full per-tick trace retained for one selected trial (median, worst missed goal, or farthest outlier).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrialTrace<S, P, F> {
    /// Setting parameter name and value.
    pub setting: SettingValue,
    /// Roles this trace serves for its setting.
    pub roles: Vec<TraceRole>,
    /// Complete scenario that reproduces this trace.
    pub scenario: Scenario<S, P>,
    /// Authoritative world digest after the final stepped tick.
    pub digest: u64,
    /// Number of ticks stepped before the trial stopped.
    pub ticks_run: u64,
    /// Which boundary ended the trial.
    pub stop_reason: StopReason,
    /// Per-tick trace frames recorded during execution.
    pub frames: Vec<F>,
}

/// Retained output of a sweep: one compact result per trial, plus full traces only for
/// each setting's median run, worst missed goal, and farthest outlier.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SweepStorage<S, P, C, F> {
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
    /// One compact result per requested trial.
    pub compact_results: Vec<CompactTrialResult<C>>,
    /// Full traces retained only for selected runs (at most three per setting).
    pub traces: Vec<TrialTrace<S, P, F>>,
}

impl<S: Clone, P: Clone, C, F> SweepStorage<S, P, C, F> {
    /// Reconstruct the full [`Scenario`] for any compact trial result in this sweep.
    pub fn reconstruct_scenario(&self, compact: &CompactTrialResult<C>) -> Scenario<S, P> {
        let mut parameters = self.base_parameters.clone();
        parameters.insert(compact.setting.name.clone(), compact.setting.value.clone());
        Scenario {
            rule_set: self.rule_set.clone(),
            seed: compact.seed,
            start: self.start.clone(),
            input: self.input.clone(),
            parameters,
            stop: self.stop,
        }
    }

    /// Return all retained full traces belonging to `setting`.
    pub fn traces_for_setting<'a>(
        &'a self,
        setting: &'a SettingValue,
    ) -> impl Iterator<Item = &'a TrialTrace<S, P, F>> {
        self.traces
            .iter()
            .filter(move |trace| &trace.setting == setting)
    }
}

/// Select the median run, worst missed goal, and farthest outlier for each setting arm.
///
/// Ties are broken deterministically by smaller `scenario.seed`. When the same trial fills
/// multiple roles in a setting, it is returned once with all applicable roles attached.
pub fn select_traces_for_arms<S, P, M>(
    arms: &[SweepArmSlice<'_, S, P, M>],
    primary_metric: impl Fn(&M) -> Option<f64>,
    goal_missed: impl Fn(&M) -> bool,
    miss_severity: impl Fn(&M) -> f64,
) -> Vec<SelectedTrace> {
    let mut selected = Vec::new();

    for (setting_index, (setting, results)) in arms.iter().enumerate() {
        let mut metric_samples: Vec<(usize, u64, f64)> = Vec::new();
        let mut worst_miss: Option<(usize, u64, f64)> = None;

        for (trial_index, result) in results.iter().enumerate() {
            let Some(outcome) = result.status.outcome() else {
                continue;
            };
            let seed = result.scenario.seed;
            if let Some(value) = primary_metric(&outcome.metrics).filter(|v| v.is_finite()) {
                metric_samples.push((trial_index, seed, value));
            }
            if goal_missed(&outcome.metrics) {
                let severity = miss_severity(&outcome.metrics);
                if severity.is_finite() {
                    let replace = match worst_miss {
                        None => true,
                        Some((_, best_seed, best_sev)) => severity
                            .total_cmp(&best_sev)
                            .then_with(|| best_seed.cmp(&seed))
                            .is_gt(),
                    };
                    if replace {
                        worst_miss = Some((trial_index, seed, severity));
                    }
                }
            }
        }

        let mut roles_by_trial: BTreeMap<usize, (u64, Vec<TraceRole>)> = BTreeMap::new();

        if !metric_samples.is_empty() {
            let mut sorted_values: Vec<f64> = metric_samples.iter().map(|&(_, _, v)| v).collect();
            sorted_values.sort_by(f64::total_cmp);
            let median_value = percentile_sorted(&sorted_values, 0.50);

            if let Some(&(trial_index, seed, _)) = metric_samples.iter().min_by(|a, b| {
                let da = (a.2 - median_value).abs();
                let db = (b.2 - median_value).abs();
                da.total_cmp(&db).then_with(|| a.1.cmp(&b.1))
            }) {
                roles_by_trial
                    .entry(trial_index)
                    .or_insert_with(|| (seed, Vec::new()))
                    .1
                    .push(TraceRole::Median);
            }

            if let Some(&(trial_index, seed, _)) = metric_samples.iter().max_by(|a, b| {
                let da = (a.2 - median_value).abs();
                let db = (b.2 - median_value).abs();
                da.total_cmp(&db).then_with(|| b.1.cmp(&a.1))
            }) {
                roles_by_trial
                    .entry(trial_index)
                    .or_insert_with(|| (seed, Vec::new()))
                    .1
                    .push(TraceRole::FarthestOutlier);
            }
        }

        if let Some((trial_index, seed, _)) = worst_miss {
            roles_by_trial
                .entry(trial_index)
                .or_insert_with(|| (seed, Vec::new()))
                .1
                .push(TraceRole::WorstMissedGoal);
        }

        for (trial_index, (seed, mut roles)) in roles_by_trial {
            roles.sort();
            roles.dedup();
            selected.push(SelectedTrace {
                setting_index,
                trial_index,
                setting: setting.clone(),
                seed,
                roles,
            });
        }
    }

    selected
}
