use std::{error::Error, fmt, io};

use thrum_asset::ContentHash;

use crate::{
    identity::{ProjectId, TakeId},
    sequence::CaptureMode,
};

/// Errors produced when storing, opening or verifying takes.
#[derive(Debug)]
pub enum ReviewError {
    /// Filesystem I/O failed while reading or writing the take store.
    Io {
        /// What the store was doing when I/O failed.
        context: &'static str,
        /// Underlying OS error.
        source: io::Error,
    },
    /// JSON encoding or decoding of a store record or take part failed.
    Json {
        /// Which part or store file failed to encode or decode.
        part: String,
        /// Underlying JSON error.
        source: serde_json::Error,
    },
    /// The take's manifest bytes did not hash to the requested take identity.
    TakeIdentityMismatch {
        /// Requested take identity.
        expected: TakeId,
        /// Actual hash of the manifest bytes on disk.
        actual: ContentHash,
    },
    /// A content-addressed part's bytes did not match the hash recorded in the manifest.
    CorruptPart {
        /// Name of the corrupted part (for example `"timed_actions"` or `"picture[0]"`).
        part: String,
        /// Hash recorded in the manifest.
        expected: ContentHash,
        /// Actual hash of the bytes on disk.
        actual: ContentHash,
    },
    /// A required part referenced by the manifest is missing from the store.
    MissingPart {
        /// Name of the missing part.
        part: String,
        /// Content hash that was expected.
        hash: ContentHash,
    },
    /// The requested take was not found in this store.
    TakeNotFound(TakeId),
    /// The take belongs to a different project than the local store.
    ForeignProject {
        /// Project identity of the local store.
        expected: ProjectId,
        /// Project identity recorded in the take's manifest.
        actual: ProjectId,
    },
    /// Adding this take would exceed the store's storage budget even after expiring unpinned takes.
    BudgetExceeded {
        /// Total bytes required if this take were added.
        required_bytes: u64,
        /// Configured storage budget in bytes.
        budget_bytes: u64,
        /// Bytes currently occupied by pinned takes that cannot expire.
        pinned_bytes: u64,
    },
    /// The take's `timed_actions` part failed validation through [`thrum::Recording::read`].
    InvalidRecording {
        /// Reason reported by `thrum::Recording::read`.
        message: String,
    },
    /// A store metadata file or take input failed structural validation.
    InvalidData {
        /// Which field or file was invalid.
        context: &'static str,
        /// Human-readable explanation.
        message: String,
    },
    /// The frames are not ones the take's capture mode could have captured.
    SequenceRefused {
        /// Mode the take claims.
        mode: CaptureMode,
        /// First frame that breaks the mode's rule, if one frame does.
        frame_index: Option<u32>,
        /// What is wrong with it.
        reason: String,
    },
    /// The text is not a marker, or one of its fields is not written as a marker writes it.
    MalformedMarker {
        /// Which field was wrong and what it should be.
        reason: String,
    },
    /// The text is a marker of a version this tool doesn't read.
    UnsupportedMarkerVersion {
        /// Version the marker names.
        version: String,
    },
    /// A frame's marker would be longer than [`crate::MAX_MARKER_LEN`].
    MarkerTooLong {
        /// Length the marker would have.
        length: usize,
    },
    /// The marker's take holds no frame with the marker's index.
    MarkerFrameMissing {
        /// Take the marker names.
        take: TakeId,
        /// Frame index the marker names.
        frame_index: u32,
        /// How many frames the take holds.
        frame_count: usize,
    },
    /// The marker's tick and fraction are not those its frame was recorded at.
    MarkerTimeMismatch {
        /// Frame index the marker names.
        frame_index: u32,
        /// Tick and fraction the marker names.
        marked: (u64, f64),
        /// Tick and fraction the take recorded.
        recorded: (u64, f64),
    },
    /// Platform entropy failed while minting a new opaque project identifier.
    Entropy(String),
}

impl ReviewError {
    pub(crate) fn io(context: &'static str, source: io::Error) -> Self {
        Self::Io { context, source }
    }

    pub(crate) fn json(part: impl Into<String>, source: serde_json::Error) -> Self {
        Self::Json {
            part: part.into(),
            source,
        }
    }

    pub(crate) fn invalid(context: &'static str, message: impl Into<String>) -> Self {
        Self::InvalidData {
            context,
            message: message.into(),
        }
    }
}

impl fmt::Display for ReviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { context, source } => write!(f, "{context}: {source}"),
            Self::Json { part, source } => write!(f, "invalid JSON in {part}: {source}"),
            Self::TakeIdentityMismatch { expected, actual } => write!(
                f,
                "take identity check failed: manifest hashes to {actual}, expected {expected}"
            ),
            Self::CorruptPart {
                part,
                expected,
                actual,
            } => write!(
                f,
                "corrupt take part `{part}`: bytes hash to {actual}, expected {expected}"
            ),
            Self::MissingPart { part, hash } => {
                write!(f, "missing take part `{part}` ({hash})")
            }
            Self::TakeNotFound(id) => write!(f, "take {id} is not available in this store"),
            Self::ForeignProject { expected, actual } => write!(
                f,
                "take belongs to foreign project `{actual}`, local project is `{expected}`"
            ),
            Self::BudgetExceeded {
                required_bytes,
                budget_bytes,
                pinned_bytes,
            } => write!(
                f,
                "storage budget exceeded: need {required_bytes} bytes with budget {budget_bytes} bytes ({pinned_bytes} bytes pinned)"
            ),
            Self::InvalidRecording { message } => {
                write!(f, "invalid SDK recording in take: {message}")
            }
            Self::InvalidData { context, message } => write!(f, "{context}: {message}"),
            Self::SequenceRefused {
                mode,
                frame_index: Some(index),
                reason,
            } => write!(f, "frame {index} is not {mode} capture: {reason}"),
            Self::SequenceRefused {
                mode,
                frame_index: None,
                reason,
            } => write!(f, "the frames are not a {mode} capture: {reason}"),
            Self::MalformedMarker { reason } => write!(f, "malformed marker: {reason}"),
            Self::UnsupportedMarkerVersion { version } => write!(
                f,
                "marker version {version} is not supported; this tool reads version {}",
                crate::marker::VERSION
            ),
            Self::MarkerTooLong { length } => write!(
                f,
                "the marker would be {length} characters, over the limit of {}",
                crate::MAX_MARKER_LEN
            ),
            Self::MarkerFrameMissing {
                take,
                frame_index,
                frame_count,
            } => write!(
                f,
                "take {take} has no frame {frame_index}; it holds {frame_count} frames"
            ),
            Self::MarkerTimeMismatch {
                frame_index,
                marked,
                recorded,
            } => write!(
                f,
                "the marker names tick {} fraction {}, but frame {frame_index} was recorded at tick {} fraction {}",
                marked.0, marked.1, recorded.0, recorded.1
            ),
            Self::Entropy(message) => {
                write!(f, "failed to generate project identity: {message}")
            }
        }
    }
}

impl Error for ReviewError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Json { source, .. } => Some(source),
            _ => None,
        }
    }
}
