//! Benchmark records, stage-partition arithmetic and grouped distribution reporting for Thrum.
//!
//! No figure in this crate is a target, budget or pass mark. Records capture baselines and
//! spreads under recorded machine load, keeping cold apart from warm, edit types apart from
//! one another, surrounding-loop actions apart from edits, and failed attempts apart from
//! completed observations. [`paired`] is the paired timing: which of two versions draws faster.

pub mod error;
pub mod paired;
pub mod record;
pub mod report;

pub use error::BenchError;
pub use record::{
    BenchmarkRecord, CompletedRow, DiagnosisProof, EditAttempt, EditKind, EditStages,
    FailedAttempt, FrameVerification, LoadLimit, LoopAction, LoopAttempt, MachineLoad,
    PresentationProof, RawRunBundle, ReloadStamps, RowKind, RunWarmth, SCHEMA_VERSION, StageName,
    StagePartition, StageSpan, TimeColumns, partition_stages,
};
pub use report::{BenchmarkReport, GroupDistribution, GroupKey};
