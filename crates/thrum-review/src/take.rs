use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thrum_asset::ContentHash;
use thrum_core::sim::RuleSetIdentity;

use crate::{
    compare::CameraDescriptor,
    identity::{BuildIdentity, ContentIdentity, ProjectId, TakeId},
    sequence::{CaptureMode, Sequence},
};

/// Named parts stored by content hash in a take's manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    /// Engine and tool build identity.
    Build,
    /// Authoritative rule-set identity (`thrum_core::sim::RuleSetIdentity`).
    RuleSet,
    /// Drawn cooked-content publication identity (`CONTENT-LOOP` WP6).
    Content,
    /// Game settings snapshot at the start of the turn.
    Settings,
    /// Start state (SDK save bytes or world image / reload handoff).
    StartState,
    /// Simulation seed for the turn.
    Seed,
    /// Timed actions stored in the SDK's own `thrum::Recording` format.
    TimedActions,
    /// Observed events recorded during the turn (may be empty).
    Events,
    /// Requested readings collected during the turn (may be empty).
    Readings,
    /// Indexed capture frame records (stored separately from picture blobs).
    Captures,
}

impl PartKind {
    /// All ten required parts in deterministic manifest order.
    pub const ALL: [Self; 10] = [
        Self::Build,
        Self::RuleSet,
        Self::Content,
        Self::Settings,
        Self::StartState,
        Self::Seed,
        Self::TimedActions,
        Self::Events,
        Self::Readings,
        Self::Captures,
    ];

    /// Stable wire name used in manifests and error messages.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Build => "build",
            Self::RuleSet => "rule_set",
            Self::Content => "content",
            Self::Settings => "settings",
            Self::StartState => "start_state",
            Self::Seed => "seed",
            Self::TimedActions => "timed_actions",
            Self::Events => "events",
            Self::Readings => "readings",
            Self::Captures => "captures",
        }
    }
}

/// Which existing SDK format the start-state bytes carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartStateKind {
    /// Raw bytes produced by the SDK's save interface (`thrum::TestGame::save_bytes`).
    SdkSave,
    /// Raw bytes produced by `thrum_core::sim::GameRuntime::write_world_image` or the SDK's
    /// `take_reload_handoff` world-image handoff.
    WorldImage,
}

/// Start state for a take: the SDK's own save or world-image bytes with its starting tick and digest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartState {
    /// Which SDK representation `bytes` holds.
    pub kind: StartStateKind,
    /// Committed tick at which the turn starts.
    pub tick: u64,
    /// Committed world digest at `tick`.
    pub digest: u64,
    /// Verbatim SDK save or world-image bytes (never re-encoded into a second format, never empty).
    pub bytes: Vec<u8>,
}

/// `T2-CAPTURE` submission identity for one captured frame.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureRef {
    /// Capture session identifier from `T2-CAPTURE`.
    pub session: u64,
    /// Submission order within `session`.
    pub submission: u64,
    /// Device generation that produced the submission.
    pub device_generation: u64,
    /// World epoch identifier reported by the submission.
    pub world_epoch: String,
    /// Replay branch the submission drew. It goes up at each rewind, so it separates two
    /// submissions of one tick on different branches.
    pub timeline: u64,
}

/// Content-addressed reference to a picture blob stored separately from the take's frame record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PictureRef {
    /// BLAKE3-256 hash of the picture bytes in the store's `pictures/` directory.
    pub hash: ContentHash,
    /// SHA-256 hex digest of the encoded PNG bytes (matching `experiment` replies).
    pub sha256: String,
    /// Media type (for example `"image/png"`).
    pub mime: String,
}

#[derive(Serialize, Deserialize)]
struct PictureRefWire {
    hash: String,
    sha256: String,
    mime: String,
}

impl Serialize for PictureRef {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        PictureRefWire {
            hash: self.hash.to_hex(),
            sha256: self.sha256.clone(),
            mime: self.mime.clone(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for PictureRef {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = PictureRefWire::deserialize(deserializer)?;
        let hash = ContentHash::from_hex(&wire.hash)
            .ok_or_else(|| serde::de::Error::custom("invalid picture content hash"))?;
        Ok(Self {
            hash,
            sha256: wire.sha256,
            mime: wire.mime,
        })
    }
}

/// Availability of a frame's picture blob when a take is opened.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PictureStatus {
    /// The frame record had no picture attached.
    None,
    /// The picture blob is present on disk and verified against its content hash.
    Available {
        /// Reference to the verified picture blob.
        reference: PictureRef,
    },
    /// The picture blob was removed from disk; the frame record remains intact and readable.
    Unavailable {
        /// Reference whose picture blob is no longer on disk.
        reference: PictureRef,
    },
}

/// One indexed frame record within a take, kept separately from its picture bytes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameRecord {
    /// Unique zero-based frame index within the take.
    pub frame_index: u32,
    /// Tick offset from the take's start tick.
    pub offset: u64,
    /// `T2-CAPTURE` session and submission identity.
    pub capture: CaptureRef,
    /// Older committed tick interpolated by this submission.
    pub older_tick: u64,
    /// Newer committed tick interpolated by this submission.
    pub newer_tick: u64,
    /// Interpolation fraction between `older_tick` and `newer_tick`.
    pub fraction: f64,
    /// Drawn cooked-content publication identity (`CONTENT-LOOP` WP6), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn_publication: Option<ContentIdentity>,
    /// Named view that produced this submission (for example `"main"`).
    pub view: String,
    /// Pixel extent `[width, height]` of the submission.
    pub extent: [u32; 2],
    /// Camera the view was drawn with, when the capture reported one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<CameraDescriptor>,
    /// Elapsed time since a realtime capture's first submission, in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<f64>,
    /// Optional content-addressed picture reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<PictureRef>,
}

/// Frame data passed when creating a new take.
#[derive(Clone, Debug)]
pub struct FrameInput {
    /// Tick offset from the take's start tick.
    pub offset: u64,
    /// `T2-CAPTURE` session and submission identity.
    pub capture: CaptureRef,
    /// Older committed tick interpolated by this submission.
    pub older_tick: u64,
    /// Newer committed tick interpolated by this submission.
    pub newer_tick: u64,
    /// Interpolation fraction between `older_tick` and `newer_tick`.
    pub fraction: f64,
    /// Drawn cooked-content publication identity (`CONTENT-LOOP` WP6), if any.
    pub drawn_publication: Option<ContentIdentity>,
    /// Named view that produced this submission.
    pub view: String,
    /// Pixel extent `[width, height]` of the submission.
    pub extent: [u32; 2],
    /// Camera the view was drawn with, when the capture reported one.
    pub camera: Option<CameraDescriptor>,
    /// Elapsed time since a realtime capture's first submission, in milliseconds.
    pub elapsed_ms: Option<f64>,
    /// Optional encoded PNG picture bytes to store under `pictures/`.
    pub picture_png: Option<Vec<u8>>,
}

/// One event captured during a turn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TakeEvent {
    /// Committed tick associated with the event, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tick: Option<u64>,
    /// Event kind name (for example `"entity"`, `"profile"`, `"frame"`).
    pub kind: String,
    /// Event payload.
    pub payload: Value,
}

/// One requested reading captured during a turn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TakeReading {
    /// Tick offset from the take's start tick.
    pub offset: u64,
    /// Committed tick at which the reading was taken.
    pub tick: u64,
    /// Query that requested this reading.
    pub query: Value,
    /// Returned committed value.
    pub value: Value,
}

/// All inputs needed to retain a new take in a [`crate::TakeStore`].
#[derive(Clone, Debug)]
pub struct TakeInput {
    /// Optional human-readable label (for example `"stock"`).
    pub label: Option<String>,
    /// Whether this take is pinned against storage-budget expiry.
    pub pinned: bool,
    /// Engine and tool build identity.
    pub build: BuildIdentity,
    /// Authoritative rule-set identity (`thrum_core::sim::RuleSetIdentity`).
    pub rule_set: RuleSetIdentity,
    /// Drawn cooked-content publication identity (`CONTENT-LOOP` WP6), if any.
    pub content: Option<ContentIdentity>,
    /// Game settings snapshot.
    pub settings: Value,
    /// Start state (SDK save or world image).
    pub start_state: StartState,
    /// Simulation seed.
    pub seed: u64,
    /// Verbatim SDK `thrum::Recording` bytes (validated through `thrum::Recording::read`).
    pub recording_bytes: Vec<u8>,
    /// Observed events (may be empty).
    pub events: Vec<TakeEvent>,
    /// Requested readings (may be empty).
    pub readings: Vec<TakeReading>,
    /// How the frames were captured.
    pub sequence: Sequence,
    /// Indexed capture frames in submission order.
    pub frames: Vec<FrameInput>,
    /// The game's own files as they were when the turn was made, by their paths in its folder, so
    /// that it can be built again. Empty when they are not known.
    pub source: BTreeMap<String, Vec<u8>>,
}

/// Canonical manifest stored at `manifests/<take_id>.json`.
///
/// The BLAKE3-256 hash of this manifest's serialized bytes is the take's [`TakeId`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TakeManifest {
    /// Manifest format version (currently `4`).
    pub format: u32,
    /// Opaque project identifier that owns this take.
    pub project_id: ProjectId,
    /// Optional label assigned when the take was created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Start-state metadata (kind, tick, digest); the bytes live in the `start_state` part.
    pub start_kind: StartStateKind,
    /// Committed tick at which the turn starts.
    pub start_tick: u64,
    /// Committed world digest at `start_tick` (hex-encoded u64).
    pub start_digest: String,
    /// Number of indexed frame records in the `captures` part.
    pub frame_count: u32,
    /// How the frames were captured. A format 2 manifest has none, and holds sampled stills.
    #[serde(default)]
    pub sequence: Sequence,
    /// Content hash (BLAKE3-256 hex) of every named part.
    pub parts: BTreeMap<String, String>,
    /// Content hashes (BLAKE3-256 hex) of optional picture blobs indexed by frame index.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pictures: BTreeMap<u32, String>,
    /// Content hashes (BLAKE3-256 hex) of the game's files, by their paths in its folder. A take of
    /// format 3 or before holds none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub source: BTreeMap<String, String>,
}

/// A verified take reopened from a [`crate::TakeStore`].
#[derive(Clone, Debug, PartialEq)]
pub struct Take {
    /// Content-addressed identity of this take.
    pub id: TakeId,
    /// Opaque project identifier recorded in the manifest.
    pub project_id: ProjectId,
    /// Optional label recorded in the manifest.
    pub label: Option<String>,
    /// Whether the take is currently pinned in the local store.
    pub pinned: bool,
    /// Verified manifest.
    pub manifest: TakeManifest,
    /// Build identity part.
    pub build: BuildIdentity,
    /// Authoritative rule-set identity (`thrum_core::sim::RuleSetIdentity`).
    pub rule_set: RuleSetIdentity,
    /// Drawn cooked-content publication identity (`CONTENT-LOOP` WP6), if any.
    pub content: Option<ContentIdentity>,
    /// Game settings snapshot.
    pub settings: Value,
    /// Start state (SDK save or world image).
    pub start_state: StartState,
    /// Simulation seed.
    pub seed: u64,
    /// Verbatim SDK `thrum::Recording` bytes (verified against manifest and `thrum::Recording::read`).
    pub recording_bytes: Vec<u8>,
    /// Observed events (empty when none were supplied).
    pub events: Vec<TakeEvent>,
    /// Requested readings (empty when none were requested).
    pub readings: Vec<TakeReading>,
    /// Indexed frame records.
    pub captures: Vec<FrameRecord>,
    /// Availability status for each frame's picture (1:1 with `captures`).
    pub picture_statuses: Vec<PictureStatus>,
}

/// Summary row returned when listing takes in a [`crate::TakeStore`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TakeSummary {
    /// Content-addressed take identity.
    pub id: TakeId,
    /// Optional label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Whether this take is pinned against storage-budget expiry.
    pub pinned: bool,
    /// Monotonic creation sequence number used for FIFO expiry of unpinned takes.
    pub created_seq: u64,
    /// Starting committed tick of the turn.
    pub start_tick: u64,
    /// Number of indexed capture frames in the take.
    pub frame_count: u32,
    /// How the frames were captured.
    #[serde(default)]
    pub mode: CaptureMode,
}
