//! Per-submission GPU time attribution by participating system.
//!
//! Sweeps each timed pass's recorded half-open endpoints `[begin, end)` clipped to the
//! submission's measured GPU span `[0, span)`. Nested passes by the same system count once;
//! any covered interval with an unknown pass owner is charged to unassigned time; uncovered
//! intervals stay distinct. Host CPU times stay on their own clock and never enter this result.

use std::{fmt, sync::Arc};

use thrum_render::{
    runtime::FrameSample,
    timing::{SceneGpuTimings, TimingFrame},
};

/// One system's exclusive GPU time in a completed submission.
#[derive(Clone, Debug, PartialEq)]
pub struct ExclusiveSystemCost {
    /// Participating system identity taken from pass declarations.
    pub system: Arc<str>,
    /// Exclusive nanoseconds inside the measured GPU span.
    pub nanoseconds: f64,
}

/// GPU time shared by a distinct set of two or more systems in a completed submission.
#[derive(Clone, Debug, PartialEq)]
pub struct SharedSystemCost {
    /// Distinct participating system identities in ascending order.
    pub systems: Vec<Arc<str>>,
    /// Shared nanoseconds inside the measured GPU span.
    pub nanoseconds: f64,
}

/// Why a completed submission's GPU span could not be attributed by system.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SystemCostUnavailable {
    /// The frame was submitted without requesting GPU timestamps.
    NotRequested,
    /// The device offers no timestamp queries.
    Unsupported,
    /// Timestamps were requested and the timing batch faulted or was absent.
    MissingTiming,
    /// The submission has no measured GPU span (for example no timed output pass).
    MissingSpan,
    /// One or more timed passes lacked recorded endpoints or owner metadata.
    MissingEndpointsOrOwners,
    /// One or more recorded pass endpoints were non-finite or inverted.
    InvalidEndpoints,
}

impl SystemCostUnavailable {
    /// Human-readable reason for profiler readouts and diagnostics.
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::NotRequested => "GPU time not requested",
            Self::Unsupported => "device has no timestamp queries",
            Self::MissingTiming => "timing batch faulted or absent",
            Self::MissingSpan => "no measured GPU span",
            Self::MissingEndpointsOrOwners => "missing pass endpoints or owners",
            Self::InvalidEndpoints => "invalid pass endpoints",
        }
    }
}

impl fmt::Display for SystemCostUnavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.reason())
    }
}

impl std::error::Error for SystemCostUnavailable {}

/// Per-submission GPU time separated into exclusive, shared, unassigned and uncovered parts.
///
/// Every duration is on the GPU timestamp clock and reconciles to `span_ns`:
/// `sum(exclusive) + sum(shared) + unassigned_ns + uncovered_ns == span_ns`.
#[derive(Clone, Debug, PartialEq)]
pub struct SystemCostBreakdown {
    /// Submission identity from the timing batch, if present.
    pub frame: Option<TimingFrame>,
    /// Measured GPU span in nanoseconds.
    pub span_ns: f64,
    /// Exclusive GPU time per system, in ascending system-name order.
    pub exclusive: Vec<ExclusiveSystemCost>,
    /// Shared GPU time per distinct participant set (two or more systems), in ascending order.
    pub shared: Vec<SharedSystemCost>,
    /// Covered GPU time with at least one unknown pass owner.
    pub unassigned_ns: f64,
    /// Uncovered GPU time inside the span with no active timed pass.
    pub uncovered_ns: f64,
}

impl SystemCostBreakdown {
    /// Exclusive nanoseconds attributed to `system`, or `0.0` when absent.
    #[must_use]
    pub fn exclusive_ns(&self, system: &str) -> f64 {
        self.exclusive
            .iter()
            .find(|entry| entry.system.as_ref() == system)
            .map_or(0.0, |entry| entry.nanoseconds)
    }

    /// Shared nanoseconds attributed to the exact ascending set `systems`, or `0.0` when absent.
    #[must_use]
    pub fn shared_ns(&self, systems: &[&str]) -> f64 {
        self.shared
            .iter()
            .find(|entry| {
                entry.systems.len() == systems.len()
                    && entry
                        .systems
                        .iter()
                        .zip(systems)
                        .all(|(lhs, rhs)| lhs.as_ref() == *rhs)
            })
            .map_or(0.0, |entry| entry.nanoseconds)
    }

    /// Sum of exclusive, shared, unassigned and uncovered nanoseconds.
    #[must_use]
    pub fn total_ns(&self) -> f64 {
        let exclusive: f64 = self.exclusive.iter().map(|entry| entry.nanoseconds).sum();
        let shared: f64 = self.shared.iter().map(|entry| entry.nanoseconds).sum();
        exclusive + shared + self.unassigned_ns + self.uncovered_ns
    }
}

#[derive(Clone, Copy, Debug)]
struct SweepEvent {
    time: f64,
    pass: u32,
    delta: i8,
}

#[derive(Clone, Copy, Debug)]
struct PassOwnerSpan {
    start: usize,
    len: usize,
    has_unknown: bool,
}

/// Reusable `O(p)` scratch storage for attributing completed submissions off the submission path.
#[derive(Default)]
pub struct SystemCostScratch {
    system_names: Vec<Arc<str>>,
    pass_systems: Vec<u32>,
    pass_spans: Vec<PassOwnerSpan>,
    events: Vec<SweepEvent>,
    active_counts: Vec<u32>,
    exclusive_ns: Vec<f64>,
    active_set: Vec<u32>,
    shared_keys: Vec<u32>,
    shared_entries: Vec<(usize, usize, f64)>,
}

impl SystemCostScratch {
    /// Create empty reusable scratch storage.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Approximate heap bytes retained by this scratch storage across submissions.
    #[must_use]
    pub fn retained_bytes(&self) -> usize {
        self.system_names.capacity() * size_of::<Arc<str>>()
            + self.pass_systems.capacity() * size_of::<u32>()
            + self.pass_spans.capacity() * size_of::<PassOwnerSpan>()
            + self.events.capacity() * size_of::<SweepEvent>()
            + self.active_counts.capacity() * size_of::<u32>()
            + self.exclusive_ns.capacity() * size_of::<f64>()
            + self.active_set.capacity() * size_of::<u32>()
            + self.shared_keys.capacity() * size_of::<u32>()
            + self.shared_entries.capacity() * size_of::<(usize, usize, f64)>()
    }

    /// Attribute one completed [`FrameSample`], preserving missing, faulted, not-requested and
    /// unsupported states explicitly.
    ///
    /// # Errors
    /// Returns the reason attribution is unavailable.
    pub fn attribute_sample(
        &mut self,
        sample: &FrameSample,
    ) -> Result<SystemCostBreakdown, SystemCostUnavailable> {
        if !sample.timing_requested {
            return Err(SystemCostUnavailable::NotRequested);
        }
        if sample.timing_fault {
            return Err(SystemCostUnavailable::MissingTiming);
        }
        let Some(timings) = sample.gpu_pass_ns.as_ref() else {
            return Err(SystemCostUnavailable::Unsupported);
        };
        self.attribute(timings)
    }

    /// Attribute one completed [`SceneGpuTimings`] batch in `O(p log p)` time using reusable
    /// `O(p)` storage, maintaining active counts per system at each endpoint.
    ///
    /// # Errors
    /// Returns the reason attribution is unavailable.
    #[expect(
        clippy::missing_panics_doc,
        reason = "internal system indices come from the deduplicated pass-owner list built in the same call"
    )]
    pub fn attribute(
        &mut self,
        timings: &SceneGpuTimings,
    ) -> Result<SystemCostBreakdown, SystemCostUnavailable> {
        let Some(span_ns) = timings.timed_pass_span_nanoseconds() else {
            return Err(SystemCostUnavailable::MissingSpan);
        };
        if !span_ns.is_finite() || span_ns < 0.0 {
            return Err(SystemCostUnavailable::InvalidEndpoints);
        }
        let passes = timings.passes();
        let endpoints = timings.pass_endpoints();
        let owners = timings.pass_owners();
        if endpoints.len() != passes.len() || owners.len() != passes.len() {
            return Err(SystemCostUnavailable::MissingEndpointsOrOwners);
        }
        for ep in endpoints {
            if !ep.begin.is_finite() || !ep.end.is_finite() || ep.begin > ep.end {
                return Err(SystemCostUnavailable::InvalidEndpoints);
            }
        }

        self.system_names.clear();
        for pass_owners in owners {
            for system in pass_owners.systems() {
                self.system_names.push(Arc::clone(system));
            }
        }
        self.system_names.sort();
        self.system_names.dedup();

        self.pass_systems.clear();
        self.pass_spans.clear();
        self.events.clear();
        for (index, (ep, pass_owners)) in endpoints.iter().zip(owners.iter()).enumerate() {
            let start = self.pass_systems.len();
            for system in pass_owners.systems() {
                let id = self
                    .system_names
                    .binary_search(system)
                    .expect("system collected above");
                self.pass_systems
                    .push(u32::try_from(id).expect("bounded system index"));
            }
            let len = self.pass_systems.len() - start;
            self.pass_spans.push(PassOwnerSpan {
                start,
                len,
                has_unknown: pass_owners.has_unknown(),
            });
            let cut_begin = ep.begin.clamp(0.0, span_ns);
            let cut_end = ep.end.clamp(0.0, span_ns);
            if cut_end > cut_begin {
                let pass = u32::try_from(index).expect("bounded pass index");
                self.events.push(SweepEvent {
                    time: cut_begin,
                    pass,
                    delta: 1,
                });
                self.events.push(SweepEvent {
                    time: cut_end,
                    pass,
                    delta: -1,
                });
            }
        }

        self.events
            .sort_unstable_by(|lhs, rhs| lhs.time.total_cmp(&rhs.time));

        let system_count = self.system_names.len();
        self.active_counts.clear();
        self.active_counts.resize(system_count, 0);
        self.exclusive_ns.clear();
        self.exclusive_ns.resize(system_count, 0.0);
        self.active_set.clear();
        self.shared_keys.clear();
        self.shared_entries.clear();

        let mut active_passes: u32 = 0;
        let mut active_unknown: u32 = 0;
        let mut active_systems_count: u32 = 0;
        let mut active_xor: usize = 0;
        let mut unassigned_ns = 0.0;
        let mut uncovered_ns = 0.0;
        let mut cursor = 0.0;

        let mut index = 0;
        while index < self.events.len() {
            let time = self.events[index].time;
            if time > cursor {
                let dt = time - cursor;
                if active_passes == 0 {
                    uncovered_ns += dt;
                } else if active_unknown > 0 || active_systems_count == 0 {
                    unassigned_ns += dt;
                } else if active_systems_count == 1 {
                    self.exclusive_ns[active_xor] += dt;
                } else if let Some((_, _, total)) =
                    self.shared_entries
                        .iter_mut()
                        .find(|&&mut (start, len, _)| {
                            &self.shared_keys[start..start + len] == self.active_set.as_slice()
                        })
                {
                    *total += dt;
                } else {
                    let start = self.shared_keys.len();
                    self.shared_keys.extend_from_slice(&self.active_set);
                    self.shared_entries.push((start, self.active_set.len(), dt));
                }
                cursor = time;
            }
            while index < self.events.len() && self.events[index].time.total_cmp(&time).is_eq() {
                let event = self.events[index];
                let span = self.pass_spans[event.pass as usize];
                let slice = &self.pass_systems[span.start..span.start + span.len];
                if event.delta > 0 {
                    active_passes += 1;
                    if span.has_unknown {
                        active_unknown += 1;
                    }
                    for &sys_id in slice {
                        let s = sys_id as usize;
                        if self.active_counts[s] == 0 {
                            active_systems_count += 1;
                            active_xor ^= s;
                            let pos = self
                                .active_set
                                .binary_search(&sys_id)
                                .expect_err("inactive system");
                            self.active_set.insert(pos, sys_id);
                        }
                        self.active_counts[s] += 1;
                    }
                } else {
                    active_passes -= 1;
                    if span.has_unknown {
                        active_unknown -= 1;
                    }
                    for &sys_id in slice {
                        let s = sys_id as usize;
                        self.active_counts[s] -= 1;
                        if self.active_counts[s] == 0 {
                            active_systems_count -= 1;
                            active_xor ^= s;
                            let pos = self
                                .active_set
                                .binary_search(&sys_id)
                                .expect("active system");
                            self.active_set.remove(pos);
                        }
                    }
                }
                index += 1;
            }
        }

        if span_ns > cursor {
            uncovered_ns += span_ns - cursor;
        }

        let exclusive = self
            .exclusive_ns
            .iter()
            .enumerate()
            .filter(|&(_, &ns)| ns > 0.0)
            .map(|(s, &nanoseconds)| ExclusiveSystemCost {
                system: Arc::clone(&self.system_names[s]),
                nanoseconds,
            })
            .collect();
        let shared_keys = &self.shared_keys;
        self.shared_entries.sort_unstable_by(|lhs, rhs| {
            shared_keys[lhs.0..lhs.0 + lhs.1].cmp(&shared_keys[rhs.0..rhs.0 + rhs.1])
        });
        let shared = self
            .shared_entries
            .iter()
            .filter(|&&(_, _, ns)| ns > 0.0)
            .map(|&(start, len, nanoseconds)| SharedSystemCost {
                systems: self.shared_keys[start..start + len]
                    .iter()
                    .map(|&id| Arc::clone(&self.system_names[id as usize]))
                    .collect(),
                nanoseconds,
            })
            .collect();

        Ok(SystemCostBreakdown {
            frame: timings.frame(),
            span_ns,
            exclusive,
            shared,
            unassigned_ns,
            uncovered_ns,
        })
    }
}

/// Attribute one completed [`SceneGpuTimings`] batch into exclusive, shared, unassigned and
/// uncovered GPU time.
///
/// # Errors
/// Returns the reason attribution is unavailable.
pub fn attribute_submission(
    timings: &SceneGpuTimings,
) -> Result<SystemCostBreakdown, SystemCostUnavailable> {
    SystemCostScratch::new().attribute(timings)
}

/// Attribute one completed [`FrameSample`] into exclusive, shared, unassigned and uncovered GPU
/// time.
///
/// # Errors
/// Returns the reason attribution is unavailable.
pub fn attribute_frame_sample(
    sample: &FrameSample,
) -> Result<SystemCostBreakdown, SystemCostUnavailable> {
    SystemCostScratch::new().attribute_sample(sample)
}
