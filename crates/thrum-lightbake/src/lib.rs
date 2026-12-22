//! Optional out-of-process lighting baker.
//!
//! A bake runs as a separate worker process on an immutable content-addressed scene snapshot,
//! writes products atomically into its own store beside the cook store, and shares no lock or
//! pipe with foreground callers. No workspace crate depends on `thrum-lightbake`.

mod atomic;
mod error;
mod job;
mod process;
mod snapshot;
mod worker;

pub use error::BakeError;
pub use job::{
    BakeConfig, BakeProductRecord, BakeRequest, BakeService, FailureReason, JobRef, JobState,
    JobStatus, JobSummary, SceneQueueState, WorkerMode,
};
pub use process::ExitOutcome;
pub use snapshot::{CapturedSnapshot, SceneInput, SnapshotManifest};
pub use worker::{directory_bytes, run_job_dir, supervise_job_dir};
