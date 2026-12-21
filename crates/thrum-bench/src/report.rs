//! Grouped distribution reporting for benchmark records.
//!
//! Distributions are grouped strictly by `(cold or warm, edit type, device, scene)` and
//! `(loop action, device, scene)` without pooling across any key.

use std::{collections::BTreeMap, fmt::Write as _};

use serde::{Deserialize, Serialize};

use crate::record::{
    BenchmarkRecord, CompletedRow, EditKind, FailedAttempt, LoadLimit, LoopAction, RowKind,
    RunWarmth, StageName, StageSpan,
};

/// Grouping key that keeps cold/warm, edit type, loop action, device and scene strictly apart.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GroupKey {
    /// Edit-loop group: `(warmth, edit_kind, device, scene)`.
    Edit {
        /// Cold or warm run.
        warmth: RunWarmth,
        /// Edited surface (`none` for cold starts).
        edit_kind: EditKind,
        /// Target device name.
        device: String,
        /// Scene identifier.
        scene: String,
    },
    /// Surrounding-loop group: `(action, device, scene)`.
    Loop {
        /// Surrounding-loop action.
        action: LoopAction,
        /// Target device name.
        device: String,
        /// Scene identifier.
        scene: String,
    },
}

impl GroupKey {
    /// Short human-readable label for tables and logs.
    pub fn label(&self) -> String {
        match self {
            Self::Edit {
                warmth,
                edit_kind,
                device,
                scene,
            } => format!("{warmth:?}/{edit_kind:?} ({device}, {scene})").to_lowercase(),
            Self::Loop {
                action,
                device,
                scene,
            } => format!("loop/{action:?} ({device}, {scene})").to_lowercase(),
        }
    }
}

/// Distribution summary for one distinct [`GroupKey`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GroupDistribution {
    /// Distinct group key.
    pub key: GroupKey,
    /// Number of completed observations in this group.
    pub completed_count: usize,
    /// Number of rejected or failed attempts in this group (kept separate from `completed_count`).
    pub failed_count: usize,
    /// Minimum outer `total_ms` across completed observations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_ms: Option<f64>,
    /// Median outer `total_ms` across completed observations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub median_ms: Option<f64>,
    /// High-tail (95th-percentile nearest-rank) outer `total_ms` across completed observations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tail_ms: Option<f64>,
    /// Maximum outer `total_ms` across completed observations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_ms: Option<f64>,
    /// Observation IDs in this group whose recorded load exceeded `load_limit`.
    pub unjudged_observations: Vec<String>,
    /// Count of completed observations marked `unjudged` due to load.
    pub unjudged_count: usize,
    /// True when every completed observation in this group exceeded `load_limit`.
    pub group_unjudged: bool,
    /// Median measured duration per edit stage (empty for loop groups; `None` where unstamped).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stage_medians_ms: BTreeMap<StageName, Option<f64>>,
    /// Reasons reported for unstamped intermediate stages in this group.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub unmeasured_stages: BTreeMap<StageName, String>,
    /// Median named `remainder_ms` for edit groups.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remainder_median_ms: Option<f64>,
}

/// Grouped distribution report computed from a [`BenchmarkRecord`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BenchmarkReport {
    /// Git commit SHA this report summarizes.
    pub commit: String,
    /// Stated machine-load limit used to mark `unjudged` observations.
    pub load_limit: LoadLimit,
    /// Total completed observations across all groups.
    pub total_completed: usize,
    /// Total failed attempts across all groups.
    pub total_failed: usize,
    /// Per-group distributions, ordered deterministically by [`GroupKey`].
    pub groups: Vec<GroupDistribution>,
    /// All failed attempts retained separately.
    pub failed_attempts: Vec<FailedAttempt>,
}

impl BenchmarkReport {
    /// Compute a grouped distribution report from `record` without pooling across any key.
    pub fn from_record(record: &BenchmarkRecord) -> Self {
        let mut completed_by_group: BTreeMap<GroupKey, Vec<&CompletedRow>> = BTreeMap::new();
        let mut failed_by_group: BTreeMap<GroupKey, usize> = BTreeMap::new();

        for row in &record.completed {
            completed_by_group
                .entry(row.group_key())
                .or_default()
                .push(row);
        }
        for attempt in &record.failed_attempts {
            *failed_by_group
                .entry(attempt.group_key.clone())
                .or_insert(0) += 1;
            completed_by_group
                .entry(attempt.group_key.clone())
                .or_default();
        }

        let groups = completed_by_group
            .into_iter()
            .map(|(key, rows)| {
                let failed_count = failed_by_group.get(&key).copied().unwrap_or(0);
                summarize_group(key, &rows, failed_count, record.load_limit)
            })
            .collect();

        Self {
            commit: record.commit.clone(),
            load_limit: record.load_limit,
            total_completed: record.completed.len(),
            total_failed: record.failed_attempts.len(),
            groups,
            failed_attempts: record.failed_attempts.clone(),
        }
    }

    /// Look up one group's distribution by exact [`GroupKey`].
    pub fn group(&self, key: &GroupKey) -> Option<&GroupDistribution> {
        self.groups.iter().find(|group| &group.key == key)
    }

    /// Render a self-contained Markdown baseline report (baselines only; no targets or pass marks).
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "# Iteration Benchmark Report");
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "- Commit: `{}`\n- Load limit: `<= {:.2}` runnable threads per processor\n- Completed observations: {}\n- Failed attempts: {}",
            self.commit,
            self.load_limit.max_runnable_per_processor,
            self.total_completed,
            self.total_failed
        );
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "| Group | Completed | Failed | Unjudged | Median (ms) | Tail p95 (ms) | Compile (ms) | Cook (ms) | Publish (ms) | Remainder (ms) |"
        );
        let _ = writeln!(out, "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
        let fmt_opt =
            |value: Option<f64>| value.map_or_else(|| "-".to_owned(), |v| format!("{v:.1}"));
        let fmt_stage = |group: &GroupDistribution, stage: StageName| {
            if let Some(Some(ms)) = group.stage_medians_ms.get(&stage) {
                format!("{ms:.1}")
            } else if group.unmeasured_stages.contains_key(&stage) {
                "not_measured".to_owned()
            } else {
                "-".to_owned()
            }
        };
        for group in &self.groups {
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                group.key.label(),
                group.completed_count,
                group.failed_count,
                group.unjudged_count,
                fmt_opt(group.median_ms),
                fmt_opt(group.tail_ms),
                fmt_stage(group, StageName::Compile),
                fmt_stage(group, StageName::Cook),
                fmt_stage(group, StageName::Publish),
                fmt_opt(group.remainder_median_ms),
            );
        }

        let unjudged_groups: Vec<&GroupDistribution> = self
            .groups
            .iter()
            .filter(|group| !group.unjudged_observations.is_empty())
            .collect();
        if !unjudged_groups.is_empty() {
            let _ = writeln!(out);
            let _ = writeln!(out, "## Unjudged Observations Under Load");
            let _ = writeln!(out);
            for group in unjudged_groups {
                let _ = writeln!(
                    out,
                    "- **{}** ({}/{} unjudged, group_unjudged={}): {}",
                    group.key.label(),
                    group.unjudged_count,
                    group.completed_count,
                    group.group_unjudged,
                    group.unjudged_observations.join(", ")
                );
            }
        }

        let groups_with_unmeasured: Vec<&GroupDistribution> = self
            .groups
            .iter()
            .filter(|group| !group.unmeasured_stages.is_empty())
            .collect();
        if !groups_with_unmeasured.is_empty() {
            let _ = writeln!(out);
            let _ = writeln!(out, "## Unmeasured Intermediate Stages");
            let _ = writeln!(out);
            for group in groups_with_unmeasured {
                let _ = writeln!(out, "- **{}**:", group.key.label());
                for (stage, reason) in &group.unmeasured_stages {
                    let _ = writeln!(out, "  - `{stage:?}`: {reason}");
                }
            }
        }

        if !self.failed_attempts.is_empty() {
            let _ = writeln!(out);
            let _ = writeln!(out, "## Failed Attempts");
            let _ = writeln!(out);
            for failed in &self.failed_attempts {
                let _ = writeln!(
                    out,
                    "- `{}` ({}, `{}`): {}",
                    failed.observation_id,
                    failed.group_key.label(),
                    failed.state,
                    failed.reason
                );
            }
        }
        out
    }
}

fn summarize_group(
    key: GroupKey,
    rows: &[&CompletedRow],
    failed_count: usize,
    load_limit: LoadLimit,
) -> GroupDistribution {
    let mut totals: Vec<f64> = rows.iter().map(|row| row.total_ms).collect();
    totals.sort_by(f64::total_cmp);

    let completed_count = rows.len();
    let min_ms = totals.first().copied();
    let max_ms = totals.last().copied();
    let median_ms = median_sorted(&totals);
    let tail_ms = percentile_sorted(&totals, 0.95);

    let unjudged_observations: Vec<String> = rows
        .iter()
        .filter(|row| row.load.exceeds_limit(load_limit))
        .map(|row| row.observation_id.clone())
        .collect();
    let unjudged_count = unjudged_observations.len();
    let group_unjudged = completed_count > 0 && unjudged_count == completed_count;

    let mut stage_medians_ms = BTreeMap::new();
    let mut unmeasured_stages = BTreeMap::new();
    let mut remainders = Vec::new();

    if matches!(key, GroupKey::Edit { .. }) && completed_count > 0 {
        for stage in StageName::ALL {
            let mut measured_values = Vec::new();
            let mut reason: Option<String> = None;
            for row in rows {
                if let RowKind::Edit { stages, .. } = &row.kind {
                    match stages.get(stage) {
                        StageSpan::Measured { duration_ms, .. } => {
                            measured_values.push(*duration_ms);
                        }
                        StageSpan::NotMeasured { reason: r } => {
                            if reason.is_none() {
                                reason = Some(r.clone());
                            }
                        }
                    }
                }
            }
            measured_values.sort_by(f64::total_cmp);
            stage_medians_ms.insert(stage, median_sorted(&measured_values));
            if let Some(reason) = reason {
                unmeasured_stages.insert(stage, reason);
            }
        }
        for row in rows {
            if let RowKind::Edit { partition, .. } = &row.kind {
                remainders.push(partition.remainder_ms);
            }
        }
        remainders.sort_by(f64::total_cmp);
    }

    GroupDistribution {
        key,
        completed_count,
        failed_count,
        min_ms,
        median_ms,
        tail_ms,
        max_ms,
        unjudged_observations,
        unjudged_count,
        group_unjudged,
        stage_medians_ms,
        unmeasured_stages,
        remainder_median_ms: median_sorted(&remainders),
    }
}

fn median_sorted(sorted: &[f64]) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        Some(sorted[mid])
    } else {
        Some(f64::midpoint(sorted[mid - 1], sorted[mid]))
    }
}

fn percentile_sorted(sorted: &[f64], quantile: f64) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    let count = sorted.len();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped quantile index is in [0, count - 1]"
    )]
    let rank = ((quantile * count as f64).ceil() as usize)
        .saturating_sub(1)
        .min(count - 1);
    Some(sorted[rank])
}
