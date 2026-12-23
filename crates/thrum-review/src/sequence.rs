//! How a take's frames were captured, and where each one sits on a timeline.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{ReviewError, take::FrameRecord};

/// The three kinds of capture, which are never shown as one another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureMode {
    /// Selected paused checkpoints. Never continuous motion.
    #[default]
    Sampled,
    /// One paused frame for every committed tick of a span, in simulated time.
    Fixed,
    /// Submitted frames of a world running on its clock, in elapsed host or browser time.
    Realtime,
}

impl CaptureMode {
    /// Stable name used in manifests, tool replies and error messages.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sampled => "sampled",
            Self::Fixed => "fixed",
            Self::Realtime => "realtime",
        }
    }
}

impl fmt::Display for CaptureMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A take's capture mode with the figures that mode records.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Sequence {
    /// Sampled stills.
    #[default]
    Sampled,
    /// Fixed playback.
    Fixed {
        /// The game's simulated ticks per second, which playback advances at.
        tick_hz: u32,
    },
    /// Realtime capture.
    Realtime {
        /// Elapsed time from the first submission to the last.
        span_ms: f64,
        /// Submissions the sequence holds.
        submitted_frames: u32,
        /// Chances to submit within the span that left no picture.
        omitted: u32,
    },
}

impl Sequence {
    /// The capture mode alone.
    #[must_use]
    pub const fn mode(self) -> CaptureMode {
        match self {
            Self::Sampled => CaptureMode::Sampled,
            Self::Fixed { .. } => CaptureMode::Fixed,
            Self::Realtime { .. } => CaptureMode::Realtime,
        }
    }

    /// Refuse frames this mode could not have captured, so no kind can be labelled as another.
    pub(crate) fn check(self, start_tick: u64, frames: &[FrameRecord]) -> Result<(), ReviewError> {
        let refuse = |index: Option<u32>, reason: String| {
            Err(ReviewError::SequenceRefused {
                mode: self.mode(),
                frame_index: index,
                reason,
            })
        };
        if self.mode() != CaptureMode::Sampled && frames.is_empty() {
            return refuse(None, "it holds no frames".to_owned());
        }
        if let Self::Fixed { tick_hz } = self {
            if start_tick == 0 {
                return refuse(
                    None,
                    "it starts at committed tick 0, which no paused session draws".to_owned(),
                );
            }
            if tick_hz == 0 {
                return refuse(None, "its tick rate is zero".to_owned());
            }
        }
        let mut last: Option<&FrameRecord> = None;
        for (frame, nth) in frames.iter().zip(0_u64..) {
            let index = Some(frame.frame_index);
            let (older, newer, fraction) = (frame.older_tick, frame.newer_tick, frame.fraction);
            if self.mode() == CaptureMode::Realtime {
                let Some(elapsed) = frame.elapsed_ms else {
                    return refuse(index, "it has no elapsed timestamp".to_owned());
                };
                if !(elapsed.is_finite() && elapsed >= 0.0) {
                    return refuse(
                        index,
                        format!("its elapsed timestamp is {elapsed} ms, not a time from the start"),
                    );
                }
                if !(0.0..=1.0).contains(&fraction) {
                    return refuse(index, format!("its fraction {fraction} is not from 0 to 1"));
                }
                if older > newer || newer < start_tick || frame.offset != newer - start_tick {
                    return refuse(
                        index,
                        format!(
                            "ticks {older} to {newer} at offset {} do not follow start tick {start_tick}",
                            frame.offset
                        ),
                    );
                }
                if let Some(last) = last
                    && (last.elapsed_ms > frame.elapsed_ms || last.newer_tick > newer)
                {
                    return refuse(index, "its time goes back from the frame before".to_owned());
                }
            } else {
                if older != newer || fraction.to_bits() != 1.0_f64.to_bits() {
                    return refuse(
                        index,
                        format!(
                            "it was drawn between ticks {older} and {newer} at fraction {fraction}, not paused on one tick"
                        ),
                    );
                }
                if frame.elapsed_ms.is_some() {
                    return refuse(
                        index,
                        "it has an elapsed timestamp, which only a realtime capture has".to_owned(),
                    );
                }
                if self.mode() == CaptureMode::Fixed
                    && (newer != start_tick + nth || frame.offset != nth)
                {
                    return refuse(
                        index,
                        format!(
                            "it draws tick {newer} where tick {} comes next, and fixed playback omits none",
                            start_tick + nth
                        ),
                    );
                }
            }
            last = Some(frame);
        }
        if let Self::Realtime {
            span_ms,
            submitted_frames,
            ..
        } = self
        {
            if usize::try_from(submitted_frames).ok() != Some(frames.len()) {
                return refuse(
                    None,
                    format!(
                        "it reports {submitted_frames} submitted frames and holds {}",
                        frames.len()
                    ),
                );
            }
            let end = last.and_then(|frame| frame.elapsed_ms).unwrap_or_default();
            if !(span_ms.is_finite() && span_ms >= end) {
                return refuse(
                    None,
                    format!("its span of {span_ms} ms ends before its last frame at {end} ms"),
                );
            }
        }
        Ok(())
    }

    /// Where each of `frames` sits: in simulated time for fixed playback, in elapsed time for a
    /// realtime capture, and by turn offset alone for sampled stills, which have no motion.
    #[must_use]
    pub fn timeline(self, start_tick: u64, frames: &[FrameRecord]) -> Timeline {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a turn's tick offsets are far below 2^53"
        )]
        let offset = |frame: &FrameRecord| frame.newer_tick.saturating_sub(start_tick) as f64;
        let at = frames
            .iter()
            .map(|frame| match self {
                Self::Sampled => offset(frame),
                Self::Fixed { tick_hz } => offset(frame) * 1000.0 / f64::from(tick_hz),
                Self::Realtime { .. } => frame.elapsed_ms.unwrap_or_default(),
            })
            .collect();
        Timeline {
            plays: self.mode() != CaptureMode::Sampled,
            at,
        }
    }
}

/// Where each frame of a take sits, in frame order.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Timeline {
    /// Whether the frames may be played as motion. Sampled stills may only be stepped through.
    pub plays: bool,
    /// Each frame's place: milliseconds when it plays, and the turn offset in ticks when not.
    pub at: Vec<f64>,
}

impl Timeline {
    /// The frame on screen at `place`: the last one reached. A gap holds the frame before it.
    #[must_use]
    pub fn frame_at(&self, place: f64) -> Option<usize> {
        let reached = self.at.partition_point(|&at| at <= place);
        (!self.at.is_empty()).then(|| reached.saturating_sub(1))
    }
}

/// What a live replay can show of a retained frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct RestorePlan {
    /// Committed tick the replay pauses on, the newer of the frame's two.
    pub tick: u64,
    /// Whether that is exactly what the frame drew. A paused replay always draws fraction 1.
    pub exact_fraction: bool,
    /// Older tick the frame recorded.
    pub older_tick: u64,
    /// Newer tick the frame recorded.
    pub newer_tick: u64,
    /// Fraction the frame recorded.
    pub fraction: f64,
}

impl FrameRecord {
    /// Plan the paused replay that comes closest to this frame.
    #[must_use]
    pub fn restore_plan(&self) -> RestorePlan {
        RestorePlan {
            tick: self.newer_tick,
            exact_fraction: self.fraction.to_bits() == 1.0_f64.to_bits(),
            older_tick: self.older_tick,
            newer_tick: self.newer_tick,
            fraction: self.fraction,
        }
    }
}
