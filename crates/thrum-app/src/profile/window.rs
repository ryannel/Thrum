//! Recent completed-frame readouts. No timers: shells supply callback and completion times.
use std::{
    collections::{BTreeSet, VecDeque},
    time::Duration,
};

use super::{SystemCostBreakdown, SystemCostScratch, SystemCostUnavailable, TABLE};
use thrum_controls::Controls;
use thrum_render::capabilities::{
    AmbientOcclusionMethod, AmbientOcclusionRequest, AmbientOcclusionSelection,
    RayStructureSelection,
};
use thrum_render::runtime::FrameSample;

const CAPACITY: usize = 120;
const REFRESH: Duration = Duration::from_millis(250);
const STALE: Duration = Duration::from_secs(2);
type CpuStage = (&'static str, fn(&FrameSample) -> Duration);

/// One bounded, live window shared by the native and browser shells.
pub(crate) struct ProfileWindow {
    samples: VecDeque<FrameSample>,
    breakdowns: VecDeque<Result<SystemCostBreakdown, SystemCostUnavailable>>,
    cost_scratch: SystemCostScratch,
    intervals: VecDeque<f64>,
    newest: Option<Duration>,
    callback: Option<Duration>,
    refreshed: Option<Duration>,
    enabled: bool,
    generation: u64,
    minimum: u64,
    names: Vec<String>,
    not_run: Vec<String>,
    cleared: Vec<String>,
    untimed: Vec<String>,
    available: bool,
    /// The newest completed frame's ambient occlusion selection, kept while the profiler is
    /// off or stale so the row still names the prepared method.
    ambient: Option<AmbientOcclusionSelection>,
    /// The selection the published rows name; a change republishes them once while off.
    published_ambient: Option<AmbientOcclusionSelection>,
}

impl ProfileWindow {
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    pub(crate) fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub(crate) fn new() -> Self {
        Self {
            samples: VecDeque::with_capacity(CAPACITY),
            breakdowns: VecDeque::with_capacity(CAPACITY),
            cost_scratch: SystemCostScratch::new(),
            intervals: VecDeque::with_capacity(CAPACITY),
            newest: None,
            callback: None,
            refreshed: None,
            enabled: false,
            generation: 0,
            minimum: 0,
            names: Vec::new(),
            not_run: Vec::new(),
            cleared: Vec::new(),
            untimed: Vec::new(),
            available: true,
            ambient: None,
            published_ambient: None,
        }
    }

    pub(crate) fn configure(&mut self, enabled: bool, generation: u64, minimum: u64) {
        if generation != self.generation {
            self.names.clear();
            self.not_run.clear();
            self.cleared.clear();
            self.untimed.clear();
            self.ambient = None;
        }
        if enabled != self.enabled || generation != self.generation {
            self.samples.clear();
            self.breakdowns.clear();
            self.intervals.clear();
            self.newest = None;
            self.callback = None;
            self.refreshed = None;
            self.enabled = enabled;
            self.generation = generation;
        }
        self.minimum = minimum;
    }

    pub(crate) fn callback(&mut self, timestamp: Duration) {
        if !self.enabled {
            return;
        }
        if let Some(previous) = self.callback
            && let Some(interval) = timestamp.checked_sub(previous)
        {
            if self.intervals.len() == CAPACITY {
                self.intervals.pop_front();
            }
            self.intervals.push_back(interval.as_secs_f64() * 1e3);
        }
        self.callback = Some(timestamp);
    }

    pub(crate) fn set_available(&mut self, available: bool) {
        if available != self.available {
            self.available = available;
            self.samples.clear();
            self.breakdowns.clear();
            self.intervals.clear();
            self.newest = None;
            self.callback = None;
            self.refreshed = None;
        }
    }

    /// Take a completed sample into the window; false when it was not taken.
    pub(crate) fn push(&mut self, sample: &FrameSample, now: Duration) -> bool {
        if !super::CARRIED {
            return false;
        }
        self.ambient = Some(sample.ambient_occlusion);
        if !self.enabled || !self.available || sample.submission_order < self.minimum {
            return false;
        }
        if self
            .newest
            .is_some_and(|last| now.saturating_sub(last) > STALE)
        {
            self.samples.clear();
            self.breakdowns.clear();
            self.intervals.clear();
            self.callback = None;
            self.refreshed = None;
        }
        if let Some(timings) = &sample.gpu_pass_ns {
            if !self
                .names
                .iter()
                .map(String::as_str)
                .eq(timings.passes().iter().map(|p| p.name.as_ref()))
            {
                self.names = timings
                    .passes()
                    .iter()
                    .map(|pass| pass.name.to_string())
                    .collect();
            }
            if !self
                .not_run
                .iter()
                .map(String::as_str)
                .eq(timings.not_run_passes().iter().map(AsRef::as_ref))
            {
                self.not_run = timings
                    .not_run_passes()
                    .iter()
                    .map(ToString::to_string)
                    .collect();
            }
            if !self
                .cleared
                .iter()
                .map(String::as_str)
                .eq(timings.cleared_passes().iter().map(AsRef::as_ref))
            {
                self.cleared = timings
                    .cleared_passes()
                    .iter()
                    .map(ToString::to_string)
                    .collect();
            }
            let untimed_values = timings.values();
            let untimed_iter = untimed_values
                .iter()
                .filter(|(_, value)| value.is_none())
                .map(|(&name, _)| name);
            if !self
                .untimed
                .iter()
                .map(String::as_str)
                .eq(untimed_iter.clone())
            {
                self.untimed = untimed_iter.map(str::to_owned).collect();
            }
        }
        let breakdown = self.cost_scratch.attribute_sample(sample);
        if self.samples.len() == CAPACITY {
            self.samples.pop_front();
            self.breakdowns.pop_front();
        }
        self.samples.push_back(sample.clone());
        self.breakdowns.push_back(breakdown);
        self.newest = Some(now);
        true
    }

    pub(crate) fn publish(
        &mut self,
        controls: &mut Controls,
        now: Duration,
        callbacks: u64,
        presented: u64,
        web: bool,
    ) {
        if !super::CARRIED {
            return;
        }
        if !self.enabled && self.refreshed.is_some() && self.published_ambient == self.ambient {
            return;
        }
        let Some(id) = controls.find(TABLE) else {
            return;
        };
        if self
            .refreshed
            .is_some_and(|last| now.saturating_sub(last) < REFRESH)
        {
            return;
        }
        self.refreshed = Some(now);
        self.published_ambient = self.ambient;
        let rows = self.rows(now, callbacks, presented, web);
        // The declaration's typed handle is recovered only within this module's reserved group.
        controls.replace_rows(id, rows);
    }

    fn rows(
        &self,
        now: Duration,
        callbacks: u64,
        presented: u64,
        web: bool,
    ) -> Vec<(String, String)> {
        let reason = if !self.enabled {
            Some("profiler off")
        } else if !self.available {
            Some("no recent completed frame (hidden or lost device)")
        } else if self.newest.is_none() {
            Some("waiting for completed frames")
        } else if self.newest.is_some_and(|t| now.saturating_sub(t) > STALE) {
            Some("no recent completed frame")
        } else {
            None
        };
        let mut rows = vec![(
            "Window".into(),
            if self.enabled {
                format!(
                    "median of latest {} / {CAPACITY} frames; newest #{}; 250 ms refresh",
                    self.samples.len(),
                    self.samples.back().map_or(0, |s| s.submission_order)
                )
            } else {
                "profiler off; window cleared".into()
            },
        )];
        rows.push((
            "Callback interval".into(),
            reason.map_or_else(
                || {
                    format!(
                        "{} (latest {} callbacks)",
                        format_ms(median(self.intervals.iter().copied()), None),
                        self.intervals.len()
                    )
                },
                str::to_owned,
            ),
        ));
        rows.push((
            "Present calls / missed callbacks (total)".into(),
            if self.enabled {
                format!("{presented} / {}", callbacks.saturating_sub(presented))
            } else {
                "profiler off".into()
            },
        ));
        let stages: [CpuStage; 4] = [
            ("World tick", |s: &FrameSample| s.tick_cpu),
            ("Extract", |s: &FrameSample| s.extract_cpu),
            ("Upload", |s: &FrameSample| s.upload_cpu),
            ("Encode + submit", |s: &FrameSample| s.encode_cpu),
        ];
        for (label, field) in stages {
            let text = reason.map_or_else(
                || {
                    if label == "World tick"
                        && self
                            .samples
                            .iter()
                            .all(|s| s.completed_ticks == 0 && s.tick_cpu.is_zero())
                    {
                        "no world tick in window".into()
                    } else {
                        format_ms(
                            median(self.samples.iter().map(|s| field(s).as_secs_f64() * 1e3)),
                            None,
                        )
                    }
                },
                str::to_owned,
            );
            rows.push((label.into(), text));
        }
        rows.push((
            "Ambient occlusion".into(),
            ambient_row(self.ambient, reason),
        ));
        let latest = self.samples.back();
        let gpu_reason = reason.or_else(|| {
            latest.and_then(|s| {
                if !s.timing_requested {
                    Some("GPU time not requested")
                } else if s.timing_fault {
                    Some("timing batch faulted")
                } else if s.gpu_pass_ns.is_none() {
                    Some("device has no timestamp queries")
                } else {
                    None
                }
            })
        });
        // System-cost attribution rows: aggregated only after per-submission attribution.
        append_system_cost_rows(&mut rows, &self.breakdowns, gpu_reason, web);

        // Keep graph names through off/fault/stale states, replacing every value with its reason.
        if self.names.is_empty() {
            rows.push((
                "GPU passes".into(),
                gpu_reason.unwrap_or("waiting for timestamps").into(),
            ));
        } else {
            for name in &self.names {
                let text = gpu_reason.map_or_else(
                    || {
                        let values: Vec<f64> = self
                            .samples
                            .iter()
                            .filter_map(|s| s.gpu_pass_ns.as_ref()?.get(name))
                            .map(|v| v / 1e6)
                            .collect();
                        let step = web.then(|| browser_step(&values));
                        format_ms(median(values.iter().copied()), step)
                    },
                    str::to_owned,
                );
                rows.push((format!("GPU {name}"), text));
            }
        }
        for name in &self.not_run {
            rows.push((
                format!("GPU {name}"),
                gpu_reason.unwrap_or("not run").into(),
            ));
        }
        for name in &self.cleared {
            rows.push((
                format!("GPU {name}"),
                gpu_reason.unwrap_or("cleared (no draws)").into(),
            ));
        }
        for name in &self.untimed {
            rows.push((
                format!("GPU {name}"),
                gpu_reason.unwrap_or("unmeasured (not timestamped)").into(),
            ));
        }
        rows
    }
}

fn append_system_cost_rows(
    rows: &mut Vec<(String, String)>,
    breakdowns: &VecDeque<Result<SystemCostBreakdown, SystemCostUnavailable>>,
    gpu_reason: Option<&str>,
    web: bool,
) {
    if let Some(reason) = gpu_reason {
        rows.push(("GPU system costs".into(), reason.into()));
        return;
    }
    match breakdowns.back() {
        None => {
            rows.push(("GPU system costs".into(), "waiting for timestamps".into()));
            return;
        }
        Some(Err(unavailable)) => {
            rows.push(("GPU system costs".into(), unavailable.reason().into()));
            return;
        }
        Some(Ok(_)) => {}
    }
    let valid: Vec<&SystemCostBreakdown> = breakdowns
        .iter()
        .filter_map(|entry| entry.as_ref().ok())
        .collect();
    if valid.is_empty() {
        rows.push(("GPU system costs".into(), "waiting for timestamps".into()));
        return;
    }

    let mut lattice_samples: Vec<f64> = Vec::new();
    for b in &valid {
        lattice_samples.push(b.span_ns / 1e6);
        for entry in &b.exclusive {
            lattice_samples.push(entry.nanoseconds / 1e6);
        }
        for entry in &b.shared {
            lattice_samples.push(entry.nanoseconds / 1e6);
        }
        if b.unassigned_ns > 0.0 {
            lattice_samples.push(b.unassigned_ns / 1e6);
        }
        if b.uncovered_ns > 0.0 {
            lattice_samples.push(b.uncovered_ns / 1e6);
        }
    }
    let step = web.then(|| browser_step(&lattice_samples));

    let spans: Vec<f64> = valid.iter().map(|b| b.span_ns / 1e6).collect();
    rows.push((
        "GPU span".into(),
        format_ms(median(spans.into_iter()), step),
    ));

    let mut exclusive_systems: BTreeSet<&str> = BTreeSet::new();
    let mut shared_sets: BTreeSet<Vec<&str>> = BTreeSet::new();
    let mut has_unassigned = false;
    let mut has_uncovered = false;
    for b in &valid {
        for entry in &b.exclusive {
            exclusive_systems.insert(entry.system.as_ref());
        }
        for entry in &b.shared {
            shared_sets.insert(entry.systems.iter().map(AsRef::as_ref).collect());
        }
        if b.unassigned_ns > 0.0 {
            has_unassigned = true;
        }
        if b.uncovered_ns > 0.0 {
            has_uncovered = true;
        }
    }

    for system in exclusive_systems {
        let values: Vec<f64> = valid.iter().map(|b| b.exclusive_ns(system) / 1e6).collect();
        if let Some(value) = median(values.into_iter()).filter(|&v| v > 0.0) {
            rows.push((format!("GPU system {system}"), format_ms(Some(value), step)));
        }
    }
    for set in shared_sets {
        let values: Vec<f64> = valid.iter().map(|b| b.shared_ns(&set) / 1e6).collect();
        if let Some(value) = median(values.into_iter()).filter(|&v| v > 0.0) {
            rows.push((
                format!("GPU shared {}", set.join(" + ")),
                format_ms(Some(value), step),
            ));
        }
    }
    if has_unassigned {
        let values: Vec<f64> = valid.iter().map(|b| b.unassigned_ns / 1e6).collect();
        if let Some(value) = median(values.into_iter()).filter(|&v| v > 0.0) {
            rows.push(("GPU unassigned".into(), format_ms(Some(value), step)));
        }
    }
    if has_uncovered {
        let values: Vec<f64> = valid.iter().map(|b| b.uncovered_ns / 1e6).collect();
        if let Some(value) = median(values.into_iter()).filter(|&v| v > 0.0) {
            rows.push(("GPU uncovered".into(), format_ms(Some(value), step)));
        }
    }
}

/// The resolved ambient occlusion method, radius and fallback, with the window's reason
/// appended when its timing rows are not live.
fn ambient_row(selection: Option<AmbientOcclusionSelection>, reason: Option<&str>) -> String {
    let Some(selection) = selection else {
        return reason.unwrap_or("waiting for completed frames").into();
    };
    let method = |method| match method {
        AmbientOcclusionMethod::ScreenSpace => "screen-space",
        AmbientOcclusionMethod::Traced => "ray-traced",
    };
    let text = match (selection.requested, selection.method, selection.radius) {
        (AmbientOcclusionRequest::Off, _, _) | (_, None, _) | (_, _, None) => "off".to_owned(),
        (AmbientOcclusionRequest::Radius { preferred, .. }, Some(resolved), Some(radius)) => {
            let radius = format!("{radius:.2} m");
            match selection.fallback {
                Some(fallback) if preferred != resolved => format!(
                    "{} -> {}, {radius} ({})",
                    method(preferred),
                    method(resolved),
                    fallback_reason(fallback)
                ),
                _ => format!("{}, {radius}", method(resolved)),
            }
        }
    };
    reason.map_or(text.clone(), |reason| format!("{text} ({reason})"))
}

fn fallback_reason(reason: RayStructureSelection) -> &'static str {
    match reason {
        RayStructureSelection::NotRequested => "ray structure not requested",
        RayStructureSelection::Enabled => "ray structure enabled",
        RayStructureSelection::MissingRayQuery => "no ray queries on this device",
        RayStructureSelection::UnsupportedRecipe => "recipe has no ray effects",
        RayStructureSelection::UnsupportedContribution => {
            "a contribution could not be prepared beside rays"
        }
        RayStructureSelection::PreparationFailed => "ray structure preparation failed",
    }
}

fn median(values: impl Iterator<Item = f64>) -> Option<f64> {
    let mut values: Vec<_> = values.filter(|v| v.is_finite()).collect();
    values.sort_by(f64::total_cmp);
    if values.is_empty() {
        return None;
    }
    let middle = values.len() / 2;
    Some(if values.len().is_multiple_of(2) {
        values[middle - 1].midpoint(values[middle])
    } else {
        values[middle]
    })
}

fn browser_step(values: &[f64]) -> f64 {
    // Chrome exposes no quantization policy. Infer the observed integer-nanosecond
    // lattice; all-zero windows use Chrome's default 0.1 ms upper bound.
    let mut lattice = 0;
    for value in values {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "validated nonnegative GPU durations are rounded to integer nanoseconds for their observed lattice"
        )]
        let mut right = (value * 1e6).round() as u64;
        while right != 0 {
            let remainder = lattice % right;
            lattice = right;
            right = remainder;
        }
    }
    if lattice == 0 {
        0.1
    } else {
        lattice as f64 / 1e6
    }
}

fn format_ms(value: Option<f64>, step: Option<f64>) -> String {
    match value {
        None => "waiting for samples".into(),
        Some(value) if step.is_some_and(|step| value < step) => {
            format!("< {} ms (observed step)", step.unwrap_or_default())
        }
        Some(0.0) => "below timer resolution".into(),
        Some(value) if value < 0.001 => step.map_or_else(
            || "< 0.001 ms (readout precision)".into(),
            |step| format!("< 0.001 ms (step {step} ms)"),
        ),
        Some(value) => step.map_or_else(
            || format!("{value:.3} ms"),
            |step| format!("{value:.3} ms (step {step} ms)"),
        ),
    }
}

#[cfg(test)]
pub(crate) mod tests;
