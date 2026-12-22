//! Error types for benchmark record validation, partitioning and reporting.

use std::fmt;

/// Failure to validate, partition or serialize a benchmark record or report.
#[derive(Debug)]
pub enum BenchError {
    /// Filesystem I/O failure while reading or writing a benchmark record or report.
    Io(std::io::Error),
    /// JSON serialization or deserialization failure.
    Json(serde_json::Error),
    /// An observation failed validation and was rejected from completed rows.
    InvalidObservation {
        /// Machine-readable rejection state (for example `waiting_for_tab` or `missing_total_ms`).
        state: &'static str,
        /// Human-readable reason explaining what was missing or invalid.
        reason: String,
    },
    /// A stage span or stage partition invariant was violated.
    InvalidStageSpan(String),
    /// A CLI argument or input path was invalid.
    InvalidArgument(String),
    /// A paired timing ended without an answer.
    PairedTiming(crate::paired::run::RunError),
}

impl BenchError {
    /// Construct a validation error for an observation rejected from completed rows.
    pub fn invalid_observation(state: &'static str, reason: impl Into<String>) -> Self {
        Self::InvalidObservation {
            state,
            reason: reason.into(),
        }
    }
}

impl fmt::Display for BenchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "benchmark I/O failed: {error}"),
            Self::Json(error) => write!(f, "benchmark JSON error: {error}"),
            Self::InvalidObservation { state, reason } => {
                write!(f, "observation rejected ({state}): {reason}")
            }
            Self::InvalidStageSpan(reason) => write!(f, "invalid stage span: {reason}"),
            Self::InvalidArgument(reason) => write!(f, "invalid benchmark argument: {reason}"),
            Self::PairedTiming(error) => {
                write!(f, "paired timing ended without an answer: {error}")
            }
        }
    }
}

impl std::error::Error for BenchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            Self::PairedTiming(error) => Some(error),
            Self::InvalidObservation { .. }
            | Self::InvalidStageSpan(_)
            | Self::InvalidArgument(_) => None,
        }
    }
}

impl From<std::io::Error> for BenchError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for BenchError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}
