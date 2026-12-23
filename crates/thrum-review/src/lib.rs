//! Content-addressed takes, integrity verification and storage budgets for `PLAY-REVIEW`.
//!
//! A [`Take`] is the durable record of one turn an agent or designer tried. Its identity
//! ([`TakeId`]) is the BLAKE3-256 hash of its canonical manifest, and every part it references is
//! stored by its own content hash so shared parts are stored and charged once.
//!
//! A [`Marker`] is one line of text that names one frame of a take, and [`TakeStore::resolve`] finds
//! that frame again from the project's takes alone.
//!
//! A [`Sequence`] says how a take's frames were captured, and [`compare`] lines two takes up at one
//! moment of their turns.
//!
//! This crate has no GPU dependency and introduces no second save, recording or trace format:
//! - Start states hold raw SDK save bytes or world-image / reload-handoff bytes.
//! - Timed actions hold the SDK's own [`thrum::Recording`] bytes, opened through
//!   [`thrum::Recording::read`].
//! - Rule-set identities use [`thrum_core::sim::RuleSetIdentity`].
//! - Content identities use [`thrum_asset::ContentHash`] and [`thrum_asset::Head`].
//! - Capture references keep `T2-CAPTURE`'s session, submission and time fields separately from
//!   picture bytes so a missing picture leaves the take readable with that reference unavailable.

mod archive;
mod compare;
mod error;
mod identity;
mod marker;
mod sequence;
mod store;
mod take;

pub use archive::SEQUENCE_MANIFEST;
pub use compare::{
    CameraDescriptor, ComparedFrame, Comparison, Side, Unpaired, compare, compare_frame,
};
pub use error::ReviewError;
pub use identity::{
    BuildIdentity, ContentIdentity, ProjectId, TakeId, rule_set_from_hex, rule_set_to_hex,
};
pub use marker::{MAX_MARKER_LEN, Marker, MarkerPoint, ResolvedMarker, ResolvedPoint};
pub use sequence::{CaptureMode, RestorePlan, Sequence, Timeline};
pub use store::{DEFAULT_BUDGET_BYTES, TakeStore};
pub use take::{
    CaptureRef, FrameInput, FrameRecord, PartKind, PictureRef, PictureStatus, StartState,
    StartStateKind, Take, TakeEvent, TakeInput, TakeManifest, TakeReading, TakeSummary,
};
