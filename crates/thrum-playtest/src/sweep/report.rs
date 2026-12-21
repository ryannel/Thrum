use std::{collections::BTreeMap, fmt};

use serde::{Deserialize, Serialize};

use crate::{
    ParameterValue, PlaytestError, TrialResult,
    sweep::stats::{
        ComparisonRanking, MetricComparison, MetricDistribution, MetricSpec, PreferredSetting,
        Uncertainty, UnrankedReason, compare_paired_metric,
    },
};

/// One named shared setting value evaluated by a sweep.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingValue {
    /// Shared setting name (e.g. `"module.parameter"`).
    #[serde(rename = "k")]
    pub name: String,
    /// Shared setting value for this arm of the sweep.
    #[serde(rename = "v")]
    pub value: ParameterValue,
}

impl SettingValue {
    /// Construct a named setting value.
    pub fn new(name: impl Into<String>, value: impl Into<ParameterValue>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }
}

impl fmt::Display for SettingValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} = {}", self.name, self.value)
    }
}

/// Trial and tick accounting across the entire sweep.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SweepAccounting {
    /// Total scenarios requested across all settings and seeds (each scenario counted once).
    pub requested: usize,
    /// Completed outcomes across all settings (including missed goals).
    pub outcomes: usize,
    /// Completed outcomes that missed the game's goal.
    pub misses: usize,
    /// Infrastructure failures (killed, timed-out, or errored workers).
    pub infrastructure_failures: usize,
    /// Sum of `ticks_run` across all completed outcomes (lost worker ticks are unknown).
    pub completed_ticks: u64,
}

/// Per-setting summary within a sweep report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingReport {
    /// Setting parameter name and value.
    pub setting: SettingValue,
    /// Total trials requested for this setting.
    pub requested: usize,
    /// Completed outcomes for this setting (including misses).
    pub outcomes: usize,
    /// Completed outcomes that missed the game's goal.
    pub misses: usize,
    /// Infrastructure failures for this setting.
    pub infrastructure_failures: usize,
    /// Sum of `ticks_run` across completed outcomes for this setting.
    pub completed_ticks: u64,
    /// Per-metric distributions computed over all observed values for this setting.
    pub metrics: Vec<MetricDistribution>,
}

impl SettingReport {
    /// Look up one metric's distribution by name.
    pub fn metric(&self, name: &str) -> Option<&MetricDistribution> {
        self.metrics.iter().find(|metric| metric.name == name)
    }
}

/// Paired comparison of one candidate setting against the baseline setting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingComparison {
    /// Baseline setting name and value.
    pub baseline: SettingValue,
    /// Candidate setting name and value.
    pub candidate: SettingValue,
    /// Completed outcomes in the baseline arm.
    pub baseline_outcomes: usize,
    /// Missed goals in the baseline arm.
    pub baseline_misses: usize,
    /// Infrastructure failures in the baseline arm.
    pub baseline_infrastructure_failures: usize,
    /// Completed outcomes in the candidate arm.
    pub candidate_outcomes: usize,
    /// Missed goals in the candidate arm.
    pub candidate_misses: usize,
    /// Infrastructure failures in the candidate arm.
    pub candidate_infrastructure_failures: usize,
    /// Per-metric paired comparisons (`candidate - baseline` matched by seed).
    pub metrics: Vec<MetricComparison>,
}

impl SettingComparison {
    /// Look up one metric's paired comparison by name.
    pub fn metric(&self, name: &str) -> Option<&MetricComparison> {
        self.metrics.iter().find(|metric| metric.name == name)
    }
}

/// Complete report for a paired-seed parameter sweep.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SweepReport {
    /// Stable rule-set identity for the game build.
    pub rule_set: String,
    /// Overall trial and tick accounting.
    pub accounting: SweepAccounting,
    /// Per-setting summaries in sweep order (index `0` is the baseline).
    pub settings: Vec<SettingReport>,
    /// Paired comparisons of each candidate setting against the baseline.
    pub comparisons: Vec<SettingComparison>,
}

impl SweepReport {
    /// Render a human-readable summary of accounting, per-setting distributions, and paired comparisons.
    pub fn render_text(&self) -> String {
        self.to_string()
    }
}

impl fmt::Display for SweepReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "Sweep ({}) — requested: {}, outcomes: {} (misses: {}), infrastructure_failures: {}, completed_ticks: {}",
            self.rule_set,
            self.accounting.requested,
            self.accounting.outcomes,
            self.accounting.misses,
            self.accounting.infrastructure_failures,
            self.accounting.completed_ticks,
        )?;

        writeln!(f, "\nSettings:")?;
        for (index, setting) in self.settings.iter().enumerate() {
            let role = if index == 0 { "baseline" } else { "candidate" };
            writeln!(
                f,
                "  [{role}] {} — requested: {}, outcomes: {}, misses: {}, worker_failures: {}, ticks: {}",
                setting.setting,
                setting.requested,
                setting.outcomes,
                setting.misses,
                setting.infrastructure_failures,
                setting.completed_ticks,
            )?;
            for metric in &setting.metrics {
                match (metric.min, metric.median, metric.p90, metric.max) {
                    (Some(min), Some(median), Some(p90), Some(max)) => writeln!(
                        f,
                        "    {}: sample_n={}, min={min:.4}, median={median:.4}, p90={p90:.4}, max={max:.4}",
                        metric.name, metric.count
                    )?,
                    _ => writeln!(f, "    {}: sample_n=0 (no observations)", metric.name)?,
                }
            }
        }

        if !self.comparisons.is_empty() {
            writeln!(f, "\nPaired comparisons (candidate - baseline):")?;
            for comparison in &self.comparisons {
                writeln!(
                    f,
                    "  {} vs {} — baseline(outcomes={}, misses={}, worker_failures={}), candidate(outcomes={}, misses={}, worker_failures={})",
                    comparison.candidate,
                    comparison.baseline,
                    comparison.baseline_outcomes,
                    comparison.baseline_misses,
                    comparison.baseline_infrastructure_failures,
                    comparison.candidate_outcomes,
                    comparison.candidate_misses,
                    comparison.candidate_infrastructure_failures,
                )?;
                for metric in &comparison.metrics {
                    let mean_str = match metric.mean_difference {
                        Some(mean) => format!("{mean:+.4}"),
                        None => "none".to_owned(),
                    };
                    let uncertainty_str = match &metric.uncertainty {
                        Uncertainty::Interval {
                            method,
                            lower,
                            upper,
                        } => format!("[{lower:+.4}, {upper:+.4}] ({method})"),
                        Uncertainty::Insufficient {
                            method,
                            required_pairs,
                            available_pairs,
                        } => format!(
                            "insufficient pairs ({available_pairs} < {required_pairs} required for {method})"
                        ),
                    };
                    let ranking_str = match &metric.ranking {
                        ComparisonRanking::Ranked {
                            preferred: PreferredSetting::Candidate,
                        } => "candidate".to_owned(),
                        ComparisonRanking::Ranked {
                            preferred: PreferredSetting::Baseline,
                        } => "baseline".to_owned(),
                        ComparisonRanking::Unranked {
                            reason: UnrankedReason::InsufficientPairs,
                        } => "unranked (insufficient pairs)".to_owned(),
                        ComparisonRanking::Unranked {
                            reason: UnrankedReason::IntervalIncludesZero,
                        } => "unranked (interval includes zero)".to_owned(),
                        ComparisonRanking::Unranked {
                            reason: UnrankedReason::NoDirectionSpecified,
                        } => "unranked (no preference direction)".to_owned(),
                    };
                    writeln!(
                        f,
                        "    {}: baseline_n={}, candidate_n={}, paired_n={}, mean_diff={mean_str}, interval={uncertainty_str}, ranking={ranking_str}",
                        metric.name,
                        metric.baseline_count,
                        metric.candidate_count,
                        metric.pair_count,
                    )?;
                }
            }
        }

        Ok(())
    }
}

/// Borrowed slice of trial results paired with its setting arm.
pub type SweepArmSlice<'a, S, P, M> = (SettingValue, &'a [TrialResult<S, P, M>]);

/// Build a [`SweepReport`] from per-setting slices of [`TrialResult`]s.
///
/// The first arm (`arms[0]`) is the baseline; every subsequent arm is compared against it
/// by matching observations on `scenario.seed`.
///
/// # Errors
/// Returns [`PlaytestError::InvalidConfig`] if `arms` is empty.
pub fn build_sweep_report<S, P, M>(
    rule_set: impl Into<String>,
    arms: &[SweepArmSlice<'_, S, P, M>],
    metrics: &[MetricSpec<M>],
    goal_missed: impl Fn(&M) -> bool,
) -> Result<SweepReport, PlaytestError> {
    if arms.is_empty() {
        return Err(PlaytestError::InvalidConfig(
            "sweep report requires at least one setting arm",
        ));
    }

    let mut total_requested = 0_usize;
    let mut total_outcomes = 0_usize;
    let mut total_misses = 0_usize;
    let mut total_failures = 0_usize;
    let mut total_ticks = 0_u64;

    let mut setting_reports = Vec::with_capacity(arms.len());
    let mut arm_metric_maps: Vec<Vec<BTreeMap<u64, f64>>> = Vec::with_capacity(arms.len());

    for (setting, results) in arms {
        let requested = results.len();
        let mut outcomes = 0_usize;
        let mut misses = 0_usize;
        let mut failures = 0_usize;
        let mut completed_ticks = 0_u64;

        let mut per_metric_values: Vec<Vec<f64>> = vec![Vec::new(); metrics.len()];
        let mut per_metric_by_seed: Vec<BTreeMap<u64, f64>> =
            (0..metrics.len()).map(|_| BTreeMap::new()).collect();

        for result in *results {
            match &result.status {
                crate::TrialStatus::Outcome(outcome) => {
                    outcomes += 1;
                    completed_ticks += outcome.ticks_run;
                    if goal_missed(&outcome.metrics) {
                        misses += 1;
                    }
                    for (idx, spec) in metrics.iter().enumerate() {
                        if let Some(value) = spec.value(&outcome.metrics) {
                            per_metric_values[idx].push(value);
                            per_metric_by_seed[idx].insert(result.scenario.seed, value);
                        }
                    }
                }
                crate::TrialStatus::InfrastructureFailure(_) => {
                    failures += 1;
                }
            }
        }

        total_requested += requested;
        total_outcomes += outcomes;
        total_misses += misses;
        total_failures += failures;
        total_ticks += completed_ticks;

        let distributions = metrics
            .iter()
            .enumerate()
            .map(|(idx, spec)| MetricDistribution::from_values(&spec.name, &per_metric_values[idx]))
            .collect();

        setting_reports.push(SettingReport {
            setting: setting.clone(),
            requested,
            outcomes,
            misses,
            infrastructure_failures: failures,
            completed_ticks,
            metrics: distributions,
        });
        arm_metric_maps.push(per_metric_by_seed);
    }

    let baseline_report = &setting_reports[0];
    let baseline_maps = &arm_metric_maps[0];

    let mut comparisons = Vec::with_capacity(arms.len().saturating_sub(1));
    for arm_index in 1..arms.len() {
        let candidate_report = &setting_reports[arm_index];
        let candidate_maps = &arm_metric_maps[arm_index];
        let metric_comparisons = metrics
            .iter()
            .enumerate()
            .map(|(idx, spec)| {
                compare_paired_metric(
                    &spec.name,
                    spec.direction,
                    &baseline_maps[idx],
                    &candidate_maps[idx],
                )
            })
            .collect();

        comparisons.push(SettingComparison {
            baseline: baseline_report.setting.clone(),
            candidate: candidate_report.setting.clone(),
            baseline_outcomes: baseline_report.outcomes,
            baseline_misses: baseline_report.misses,
            baseline_infrastructure_failures: baseline_report.infrastructure_failures,
            candidate_outcomes: candidate_report.outcomes,
            candidate_misses: candidate_report.misses,
            candidate_infrastructure_failures: candidate_report.infrastructure_failures,
            metrics: metric_comparisons,
        });
    }

    Ok(SweepReport {
        rule_set: rule_set.into(),
        accounting: SweepAccounting {
            requested: total_requested,
            outcomes: total_outcomes,
            misses: total_misses,
            infrastructure_failures: total_failures,
            completed_ticks: total_ticks,
        },
        settings: setting_reports,
        comparisons,
    })
}
