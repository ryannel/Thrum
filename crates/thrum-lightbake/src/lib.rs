//! Optional out-of-process lighting baker.
//!
//! A bake runs as a separate worker process on an immutable content-addressed scene snapshot,
//! writes products atomically into its own store beside the cook store, and shares no lock or
//! pipe with foreground callers. No workspace crate depends on `thrum-lightbake`.

mod atomic;
mod coverage;
mod eligibility;
mod error;
mod job;
mod process;
mod room;
mod snapshot;
mod worker;

pub use coverage::{
    BakeMode, COVERAGE_SCHEMA_VERSION, CoverageRecord, CoveredContribution, DependencyStability,
    DiffuseTerm, ExcludedContribution, ExclusionReason, LightTerm, PathKind, TransportPath,
};
pub use eligibility::{
    LightSourceDecl, Mobility, PathDependencyDecl, ReceiverDecl, SceneBakePolicy,
    SceneLightingDecl, SourceKind, TermSeparation, TransportPathDecl, evaluate_eligibility,
};
pub use error::BakeError;
pub use job::{
    BakeConfig, BakeProductRecord, BakeRequest, BakeService, FailureReason, JobRef, JobState,
    JobStatus, JobSummary, SceneQueueState, WorkerMode,
};
pub use process::ExitOutcome;
pub use room::{
    LampContribution, REFERENCE_ROOM_SCHEMA_VERSION, REFERENCE_ROOM_SOLVER_VERSION,
    ReferenceCaseResult, ReferenceRoom, ReferenceRoomDataset, RoomBlocker, RoomLamp,
    RoomSamplePoint, RoomWall, SamplePointReference, default_reference_room,
    generate_reference_dataset,
};
pub use snapshot::{CapturedSnapshot, SceneInput, SnapshotManifest};
pub use worker::{directory_bytes, run_job_dir, supervise_job_dir};
