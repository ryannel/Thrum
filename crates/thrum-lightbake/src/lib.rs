//! Optional out-of-process lighting baker.
//!
//! A bake runs as a separate worker process on an immutable content-addressed scene snapshot,
//! writes products atomically into its own store beside the cook store, and shares no lock or
//! pipe with foreground callers. No workspace crate depends on `thrum-lightbake`.

mod atomic;
mod coverage;
mod eligibility;
mod error;
mod geometry;
mod job;
mod lightmap;
mod preview;
mod process;
mod room;
mod snapshot;
mod transport;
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
pub use geometry::{
    BAKE_SCENE_SCHEMA_VERSION, BakeInstanceSpec, BakeLampKind, BakeLampSpec, BakeMaterial,
    BakeMeshSource, BakeMeshSpec, BakeSceneSpec, HitFace, LightmapBakeSettings, MeshBlas, Ray,
    SnapshotGeometry, SnapshotHit, SnapshotInstance, TraceScratch,
};
pub use job::{
    BakeConfig, BakeProductRecord, BakeRequest, BakeService, FailureReason, ForegroundSignalKind,
    JobRef, JobState, JobStatus, JobSummary, SceneQueueState, WorkerMode,
};
pub use lightmap::{
    BakedAtlas, BakedAtlasDesc, BakedMipLevel, LIGHTMAP_PRODUCT_MAGIC,
    LIGHTMAP_PRODUCT_SCHEMA_VERSION, LightmapBakeSession, LightmapProduct, LightmapProductMeta,
    TracedTexels, build_chart_isolated_mip_chain, denoise_atlas_chart_isolated,
};
pub use preview::{
    FloorDifference, PreviewBakeRunMetrics, Wp3PreviewReport, run_wp3_preview_suite,
};
pub use process::ExitOutcome;
pub use room::{
    LampContribution, REFERENCE_ROOM_SCHEMA_VERSION, REFERENCE_ROOM_SOLVER_VERSION,
    ReferenceCaseResult, ReferenceRoom, ReferenceRoomDataset, RoomBlocker, RoomLamp,
    RoomSamplePoint, RoomWall, SamplePointReference, default_reference_room,
    generate_reference_dataset,
};
pub use snapshot::{CapturedSnapshot, SceneInput, SnapshotManifest};
pub use transport::{
    PointSampleResult, SH_A0, SH_A1, SH_Y0, SH_Y1, ShL1, SnapshotLightSources, SourceContribution,
    trace_surface_point,
};
pub use worker::{directory_bytes, run_job_dir, supervise_job_dir};
