use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Name of the statistical method used to compute paired uncertainty intervals.
pub const PAIRED_T_METHOD: &str = "paired 95% Student-t";

/// Minimum number of matched seed pairs required for a paired Student-t interval.
pub const PAIRED_T_MIN_PAIRS: usize = 2;

/// Whether lower or higher values of a metric are preferable when an interval excludes zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MetricDirection {
    /// Lower metric values are better.
    LowerIsBetter,
    /// Higher metric values are better.
    HigherIsBetter,
}

/// Callback extracting a single numeric metric from game-defined trial metrics.
pub type MetricExtractor<M> = Box<dyn Fn(&M) -> Option<f64> + Send + Sync>;

/// Game-supplied metric extractor for sweep distributions and paired comparisons.
pub struct MetricSpec<M> {
    /// Name of the metric shown in the report.
    pub name: String,
    /// Optional preference direction used only when the paired interval excludes zero.
    pub direction: Option<MetricDirection>,
    /// Extract the metric's numeric value from a completed outcome's metrics, or `None` if absent.
    pub extract: MetricExtractor<M>,
}

impl<M> MetricSpec<M> {
    /// Construct a metric specification with no ranking direction.
    pub fn new(
        name: impl Into<String>,
        extract: impl Fn(&M) -> Option<f64> + Send + Sync + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            direction: None,
            extract: Box::new(extract),
        }
    }

    /// Set the preference direction used when a paired interval excludes zero.
    #[must_use]
    pub const fn with_direction(mut self, direction: MetricDirection) -> Self {
        self.direction = Some(direction);
        self
    }

    /// Extract the metric value from `metrics`, filtering out non-finite values.
    pub fn value(&self, metrics: &M) -> Option<f64> {
        (self.extract)(metrics).filter(|value| value.is_finite())
    }
}

/// Summary distribution over all observed values of one metric for one setting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MetricDistribution {
    /// Metric name.
    pub name: String,
    /// Number of completed outcomes that supplied a finite value for this metric.
    pub count: usize,
    /// Minimum observed value (`None` when `count == 0`).
    pub min: Option<f64>,
    /// Median (50th percentile) observed value (`None` when `count == 0`).
    pub median: Option<f64>,
    /// 90th percentile observed value (`None` when `count == 0`).
    pub p90: Option<f64>,
    /// Maximum observed value (`None` when `count == 0`).
    pub max: Option<f64>,
}

impl MetricDistribution {
    /// Compute summary statistics from observed values.
    pub fn from_values(name: impl Into<String>, values: &[f64]) -> Self {
        let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
        sorted.sort_by(f64::total_cmp);
        let name = name.into();
        if sorted.is_empty() {
            return Self {
                name,
                count: 0,
                min: None,
                median: None,
                p90: None,
                max: None,
            };
        }
        Self {
            name,
            count: sorted.len(),
            min: sorted.first().copied(),
            median: Some(percentile_sorted(&sorted, 0.50)),
            p90: Some(percentile_sorted(&sorted, 0.90)),
            max: sorted.last().copied(),
        }
    }
}

/// Uncertainty interval for a paired mean difference, naming the method used.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Uncertainty {
    /// Two-sided confidence interval computed from the paired differences.
    Interval {
        /// Name of the statistical method used.
        method: String,
        /// Lower bound of the interval.
        lower: f64,
        /// Upper bound of the interval.
        upper: f64,
    },
    /// Fewer than the required number of matched pairs were available.
    Insufficient {
        /// Name of the statistical method that could not be applied.
        method: String,
        /// Minimum number of matched pairs required by the method.
        required_pairs: usize,
        /// Actual number of matched pairs available.
        available_pairs: usize,
    },
}

/// Which arm of a paired comparison was preferred on a metric.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PreferredSetting {
    /// The candidate setting beat the baseline on this metric.
    Candidate,
    /// The baseline setting beat the candidate on this metric.
    Baseline,
}

/// Reason a paired comparison does not rank baseline against candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnrankedReason {
    /// Fewer than the required number of matched pairs were available for an interval.
    InsufficientPairs,
    /// The uncertainty interval includes zero (including identical settings with zero difference).
    IntervalIncludesZero,
    /// No preference direction was declared for this metric.
    NoDirectionSpecified,
}

/// Whether a paired comparison supports ranking candidate against baseline on one metric.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComparisonRanking {
    /// The interval excludes zero and a preference direction was declared.
    Ranked {
        /// Which setting performed better on this metric.
        preferred: PreferredSetting,
    },
    /// Neither setting is ranked, with the reason recorded explicitly.
    Unranked {
        /// Why neither setting is ranked.
        reason: UnrankedReason,
    },
}

/// Paired comparison (`candidate - baseline`) for one metric matched by seed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MetricComparison {
    /// Metric name.
    pub name: String,
    /// Number of observed values for this metric in the baseline setting.
    pub baseline_count: usize,
    /// Number of observed values for this metric in the candidate setting.
    pub candidate_count: usize,
    /// Number of seeds where both baseline and candidate supplied this metric.
    pub pair_count: usize,
    /// Mean of `candidate - baseline` over the matched seeds (`None` when `pair_count == 0`).
    pub mean_difference: Option<f64>,
    /// Uncertainty interval and named method, or explicit insufficiency.
    pub uncertainty: Uncertainty,
    /// Ranking decision, or explicit reason why neither setting is ranked.
    pub ranking: ComparisonRanking,
}

/// Compute a paired comparison (`candidate - baseline`) over observations keyed by seed.
pub fn compare_paired_metric(
    name: impl Into<String>,
    direction: Option<MetricDirection>,
    baseline_by_seed: &BTreeMap<u64, f64>,
    candidate_by_seed: &BTreeMap<u64, f64>,
) -> MetricComparison {
    let mut diffs = Vec::new();
    for (seed, &base_value) in baseline_by_seed {
        if let Some(&cand_value) = candidate_by_seed.get(seed) {
            let diff = cand_value - base_value;
            if diff.is_finite() {
                diffs.push(diff);
            }
        }
    }

    let pair_count = diffs.len();
    let mean_difference = if pair_count == 0 {
        None
    } else {
        #[expect(
            clippy::cast_precision_loss,
            reason = "pair counts in playtest sweeps fit well within exact f64 integer range"
        )]
        let mean = diffs.iter().sum::<f64>() / pair_count as f64;
        Some(mean)
    };

    let uncertainty = match mean_difference {
        Some(mean) if pair_count >= PAIRED_T_MIN_PAIRS => {
            #[expect(
                clippy::cast_precision_loss,
                reason = "pair counts in playtest sweeps fit well within exact f64 integer range"
            )]
            let n = pair_count as f64;
            let sum_sq: f64 = diffs.iter().map(|d| (d - mean).powi(2)).sum();
            let variance = (sum_sq / (n - 1.0)).max(0.0);
            let half_width = if variance == 0.0 {
                0.0
            } else {
                let se = (variance / n).sqrt();
                student_t_975(pair_count - 1) * se
            };
            Uncertainty::Interval {
                method: PAIRED_T_METHOD.to_owned(),
                lower: mean - half_width,
                upper: mean + half_width,
            }
        }
        _ => Uncertainty::Insufficient {
            method: PAIRED_T_METHOD.to_owned(),
            required_pairs: PAIRED_T_MIN_PAIRS,
            available_pairs: pair_count,
        },
    };

    let ranking = match (&uncertainty, direction) {
        (Uncertainty::Insufficient { .. }, _) => ComparisonRanking::Unranked {
            reason: UnrankedReason::InsufficientPairs,
        },
        (Uncertainty::Interval { lower, upper, .. }, _) if *lower <= 0.0 && *upper >= 0.0 => {
            ComparisonRanking::Unranked {
                reason: UnrankedReason::IntervalIncludesZero,
            }
        }
        (Uncertainty::Interval { .. }, None) => ComparisonRanking::Unranked {
            reason: UnrankedReason::NoDirectionSpecified,
        },
        (Uncertainty::Interval { lower, .. }, Some(MetricDirection::LowerIsBetter)) => {
            let preferred = if *lower > 0.0 {
                PreferredSetting::Baseline
            } else {
                PreferredSetting::Candidate
            };
            ComparisonRanking::Ranked { preferred }
        }
        (Uncertainty::Interval { lower, .. }, Some(MetricDirection::HigherIsBetter)) => {
            let preferred = if *lower > 0.0 {
                PreferredSetting::Candidate
            } else {
                PreferredSetting::Baseline
            };
            ComparisonRanking::Ranked { preferred }
        }
    };

    MetricComparison {
        name: name.into(),
        baseline_count: baseline_by_seed.len(),
        candidate_count: candidate_by_seed.len(),
        pair_count,
        mean_difference,
        uncertainty,
        ranking,
    }
}

/// Linearly interpolated percentile on a non-empty sorted slice (`p` in `[0.0, 1.0]`).
pub(crate) fn percentile_sorted(sorted: &[f64], p: f64) -> f64 {
    debug_assert_ne!(sorted.len(), 0);
    if sorted.len() == 1 {
        return sorted[0];
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "sample counts in playtest sweeps fit well within exact f64 integer range"
    )]
    let position = p.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "position is clamped to [0, sorted.len() - 1]"
    )]
    let lower_index = position.floor() as usize;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "position is clamped to [0, sorted.len() - 1]"
    )]
    let upper_index = position.ceil() as usize;
    if lower_index == upper_index {
        sorted[lower_index]
    } else {
        #[expect(
            clippy::cast_precision_loss,
            reason = "sample indices fit well within exact f64 integer range"
        )]
        let fraction = position - lower_index as f64;
        sorted[lower_index] + fraction * (sorted[upper_index] - sorted[lower_index])
    }
}

/// Critical value `t_{0.975, df}` for a two-sided 95% Student-t confidence interval.
fn student_t_975(df: usize) -> f64 {
    const Z: f64 = 1.959_963_984_540_054;
    const TABLE: [f64; 30] = [
        12.706_205, 4.302_653, 3.182_446, 2.776_445, 2.570_582, 2.446_912, 2.364_624, 2.306_004,
        2.262_157, 2.228_139, 2.200_985, 2.178_813, 2.160_369, 2.144_787, 2.131_450, 2.119_905,
        2.109_816, 2.100_922, 2.093_024, 2.085_963, 2.079_614, 2.073_873, 2.068_658, 2.063_899,
        2.059_539, 2.055_529, 2.051_831, 2.048_407, 2.045_230, 2.042_272,
    ];
    if let Some(&value) = df.checked_sub(1).and_then(|idx| TABLE.get(idx)) {
        return value;
    }
    // Cornish-Fisher expansion for df > 30 (accurate to < 1e-5).
    #[expect(
        clippy::cast_precision_loss,
        reason = "degrees of freedom in sweeps fit well within exact f64 integer range"
    )]
    let v = df as f64;
    let z2 = Z * Z;
    let g1 = (z2 + 1.0) * Z / 4.0;
    let g2 = ((5.0 * z2 + 16.0) * z2 + 3.0) * Z / 96.0;
    let g3 = (((3.0 * z2 + 19.0) * z2 + 17.0) * z2 - 15.0) * Z / 384.0;
    Z + g1 / v + g2 / (v * v) + g3 / (v * v * v)
}
