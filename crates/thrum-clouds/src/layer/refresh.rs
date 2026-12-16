//! Cycle-span refresh decision for sparse sky updates (WP50).
//!
//! At refresh stride `s`, off-phase sky texels can be up to `s² − 1` committed
//! submissions old. Global weather changes (weather time, coverage and cloud
//! type) are judged against the actual committed submissions still held in that
//! refresh cycle rather than by comparing only to the immediately preceding
//! frame.

/// Maximum cycle lookback (`s² − 1` for stride 4).
const MAX_CYCLE_SPAN: usize = 15;

/// Weather-time span (seconds) across a refresh cycle before retained history
/// is treated as stale (for example during a 60× time-lapse).
pub(crate) const WEATHER_AGE_TOLERANCE_SECS: f64 = 0.75;

/// Maximum coverage or type change across a refresh cycle that carries history
/// unchanged. Above this and below [`WEATHER_JUMP_TOLERANCE`], the trace keeps
/// the selected stride and the resolve bounds retained history to the fresh
/// neighbourhood.
pub(crate) const WEATHER_BOUND_TOLERANCE: f64 = 0.015;

/// Coverage or type change across a refresh cycle treated as a discontinuity
/// (such as a one-tick jump from clear to overcast), forcing a full trace
/// without history and returning to the selected stride within one cycle.
pub(crate) const WEATHER_JUMP_TOLERANCE: f64 = 0.25;

/// One committed non-capture submission's weather state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct WeatherSubmission {
    pub(crate) weather_time: f64,
    pub(crate) coverage: f64,
    pub(crate) kind: f64,
}

/// Graded refresh response to weather changes across the active refresh cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WeatherResponse {
    /// No committed history is available (initial frame or reset): full trace
    /// without history.
    Reset,
    /// Cycle weather change is within tolerance: keep stride and history.
    Keep,
    /// Continuous cycle weather change exceeds tolerance: keep stride and
    /// bound retained history to the fresh neighbourhood.
    BoundHistory,
    /// Retained weather time is stale across the cycle (e.g. high time-lapse):
    /// keep stride and reconstruct from the fresh lattice without history.
    StaleTime,
    /// Discontinuous weather jump: force a full trace without history and
    /// return to the selected stride on the next submission.
    FullTrace,
}

/// Result of evaluating one frame against the retained refresh cycle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RefreshDecision {
    pub(crate) response: WeatherResponse,
    /// Effective trace stride (`1` on a full trace, otherwise the requested stride).
    pub(crate) trace_stride: u32,
    /// Whether retained history may be used by the resolve pass.
    pub(crate) history_valid: bool,
    /// Whether the resolve pass should bound retained history to the fresh
    /// neighbourhood.
    pub(crate) bound_history: bool,
    /// Whether this frame must trace every texel (full trace).
    pub(crate) full_trace: bool,
    /// Number of prior committed submissions considered in the active cycle.
    pub(crate) retained_submissions: usize,
    /// Weather-time span (seconds) from the oldest submission in the cycle.
    pub(crate) cycle_age_secs: f64,
    /// Largest coverage difference across the active cycle.
    pub(crate) cycle_coverage_delta: f64,
    /// Largest cloud-type difference across the active cycle.
    pub(crate) cycle_kind_delta: f64,
}

/// Ring of committed submissions retained for the current sparse refresh cycle.
#[derive(Clone, Debug)]
pub(crate) struct RefreshCycle {
    history: [WeatherSubmission; MAX_CYCLE_SPAN],
    len: usize,
    head: usize,
}

impl Default for RefreshCycle {
    fn default() -> Self {
        Self {
            history: [WeatherSubmission::default(); MAX_CYCLE_SPAN],
            len: 0,
            head: 0,
        }
    }
}

impl RefreshCycle {
    /// Drop all committed cycle history (on reset, cut, or device/quality change).
    pub(crate) fn invalidate(&mut self) {
        self.len = 0;
        self.head = 0;
    }

    /// Evaluate the current submission against the oldest committed submissions
    /// still held in the refresh cycle (`s² − 1` submissions back).
    pub(crate) fn evaluate(
        &self,
        current: WeatherSubmission,
        stride: u32,
        reset: bool,
    ) -> RefreshDecision {
        let stride = stride.max(1);
        if reset || self.len == 0 {
            return RefreshDecision {
                response: WeatherResponse::Reset,
                trace_stride: 1,
                history_valid: false,
                bound_history: false,
                full_trace: true,
                retained_submissions: 0,
                cycle_age_secs: 0.0,
                cycle_coverage_delta: 0.0,
                cycle_kind_delta: 0.0,
            };
        }

        let span = ((stride * stride).saturating_sub(1) as usize).min(MAX_CYCLE_SPAN);
        let count = if span == 0 { 1 } else { self.len.min(span) };
        let oldest = self.entry_back(count);
        let cycle_age_secs = (current.weather_time - oldest.weather_time).abs();

        let mut cycle_coverage_delta = 0.0_f64;
        let mut cycle_kind_delta = 0.0_f64;
        let mut max_age_secs = cycle_age_secs;
        for back in 1..=count {
            let entry = self.entry_back(back);
            cycle_coverage_delta =
                cycle_coverage_delta.max((current.coverage - entry.coverage).abs());
            cycle_kind_delta = cycle_kind_delta.max((current.kind - entry.kind).abs());
            max_age_secs = max_age_secs.max((current.weather_time - entry.weather_time).abs());
        }

        let param_delta = cycle_coverage_delta.max(cycle_kind_delta);
        let response = if param_delta >= WEATHER_JUMP_TOLERANCE {
            WeatherResponse::FullTrace
        } else if max_age_secs > WEATHER_AGE_TOLERANCE_SECS {
            WeatherResponse::StaleTime
        } else if param_delta > WEATHER_BOUND_TOLERANCE {
            WeatherResponse::BoundHistory
        } else {
            WeatherResponse::Keep
        };

        let full_trace = response == WeatherResponse::FullTrace;
        let history_valid = matches!(
            response,
            WeatherResponse::Keep | WeatherResponse::BoundHistory
        );
        let bound_history = response == WeatherResponse::BoundHistory;
        let trace_stride = if full_trace { 1 } else { stride };

        RefreshDecision {
            response,
            trace_stride,
            history_valid,
            bound_history,
            full_trace,
            retained_submissions: count,
            cycle_age_secs,
            cycle_coverage_delta,
            cycle_kind_delta,
        }
    }

    /// Record a committed non-capture submission.
    ///
    /// When `cleared_history` is true (a full trace that overwrote every texel
    /// without carrying history), older submissions can no longer survive in
    /// the retained buffer, so the cycle restarts from this submission alone.
    pub(crate) fn commit(&mut self, submission: WeatherSubmission, cleared_history: bool) {
        if cleared_history {
            self.history[0] = submission;
            self.len = 1;
            self.head = 1;
            return;
        }
        self.history[self.head] = submission;
        self.head = (self.head + 1) % MAX_CYCLE_SPAN;
        if self.len < MAX_CYCLE_SPAN {
            self.len += 1;
        }
    }

    fn entry_back(&self, back: usize) -> WeatherSubmission {
        debug_assert!(back >= 1 && back <= self.len);
        let index = (self.head + MAX_CYCLE_SPAN - back) % MAX_CYCLE_SPAN;
        self.history[index]
    }
}
