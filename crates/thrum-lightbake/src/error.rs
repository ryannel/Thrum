//! Typed errors for the lighting baker.

use std::fmt;
use std::path::PathBuf;

use thrum_asset::ContentHash;

/// Failures returned by the lighting bake job service, snapshot capture, and worker.
#[derive(Debug)]
pub enum BakeError {
    /// Filesystem operation failed while reading or writing bake store records.
    Io {
        /// Path associated with the failing operation, if known.
        path: Option<PathBuf>,
        /// Underlying I/O error.
        source: std::io::Error,
    },
    /// JSON encoding or decoding of a bake store record failed.
    Serialization(serde_json::Error),
    /// Configuration supplied to the bake service was invalid.
    InvalidConfig(&'static str),
    /// Caller supplied an invalid scene or job identifier.
    InvalidInput(&'static str),
    /// Requested product does not match the active or expected lighting revision.
    RevisionMismatch {
        /// Lighting revision expected by the scene or latest request.
        expected: ContentHash,
        /// Lighting revision carried by the candidate product.
        found: ContentHash,
    },
    /// No published product exists for the requested scene or lighting revision.
    ProductNotFound(ContentHash),
    /// No job record exists for the requested job identifier.
    JobNotFound(String),
    /// Worker attempted to exceed its scratch byte allowance.
    ScratchAllowanceExceeded {
        /// Configured byte limit for the job's scratch folder.
        allowance_bytes: u64,
        /// Total bytes the scratch folder would hold after the attempted write.
        attempted_bytes: u64,
    },
    /// Operating system rejected a process control call.
    ProcessControl(&'static str),
}

impl BakeError {
    /// Attach a path context to an I/O error.
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: Some(path.into()),
            source,
        }
    }
}

impl fmt::Display for BakeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io {
                path: Some(path),
                source,
            } => write!(f, "bake store I/O failed at {}: {source}", path.display()),
            Self::Io { path: None, source } => write!(f, "bake store I/O failed: {source}"),
            Self::Serialization(source) => write!(f, "bake record serialization failed: {source}"),
            Self::InvalidConfig(reason) => write!(f, "invalid bake configuration: {reason}"),
            Self::InvalidInput(reason) => write!(f, "invalid bake input: {reason}"),
            Self::RevisionMismatch { expected, found } => write!(
                f,
                "bake product lighting revision {found} does not match expected {expected}"
            ),
            Self::ProductNotFound(revision) => {
                write!(
                    f,
                    "no bake product published for lighting revision {revision}"
                )
            }
            Self::JobNotFound(job_id) => write!(f, "bake job {job_id} not found"),
            Self::ScratchAllowanceExceeded {
                allowance_bytes,
                attempted_bytes,
            } => write!(
                f,
                "bake scratch allowance exceeded: attempted {attempted_bytes} bytes with allowance {allowance_bytes}"
            ),
            Self::ProcessControl(what) => write!(f, "bake worker process control failed: {what}"),
        }
    }
}

impl std::error::Error for BakeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Serialization(source) => Some(source),
            _ => None,
        }
    }
}

impl From<std::io::Error> for BakeError {
    fn from(source: std::io::Error) -> Self {
        Self::Io { path: None, source }
    }
}

impl From<serde_json::Error> for BakeError {
    fn from(source: serde_json::Error) -> Self {
        Self::Serialization(source)
    }
}
