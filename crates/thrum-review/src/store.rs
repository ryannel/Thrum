use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use thrum::Recording;
use thrum_asset::ContentHash;
use thrum_core::sim::RuleSetIdentity;

use crate::{
    ReviewError,
    identity::{
        BuildIdentity, ContentIdentity, ProjectId, TakeId, rule_set_from_hex, rule_set_to_hex,
    },
    sequence::CaptureMode,
    take::{
        FrameRecord, PartKind, PictureRef, PictureStatus, StartState, StartStateKind, Take,
        TakeEvent, TakeInput, TakeManifest, TakeReading, TakeSummary,
    },
};

const STORE_FORMAT: u32 = 1;
/// Format 4 can hold the game's files. Format 3, still read, says how the frames were captured, and
/// format 2, still read too, held only sampled stills.
const MANIFEST_FORMAT: u32 = 4;
const OLDEST_MANIFEST_FORMAT: u32 = 2;

/// Default storage budget for a project's take store (256 MiB).
///
/// A 2D starter's turn takes tens of KiB. A picture of a 3D world does not shrink: two seconds of
/// one at 960 × 540 are 90 MB, so this holds a before and an after.
pub const DEFAULT_BUDGET_BYTES: u64 = 256 * 1024 * 1024;

/// File beside the store that holds the project's identifier. Git may keep it, so that every clone
/// of a project is the same project.
const PROJECT_ID_FILE: &str = "project-id";
const IGNORE_ALL: &str = "*\n";
const IGNORE_ALL_BUT_ID: &str = "*\n!.gitignore\n!project-id\n";

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ProjectConfig {
    format: u32,
    project_id: ProjectId,
    budget_bytes: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct StoreIndex {
    format: u32,
    next_seq: u64,
    takes: Vec<IndexEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct IndexEntry {
    id: TakeId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    pinned: bool,
    created_seq: u64,
    start_tick: u64,
    frame_count: u32,
    #[serde(default)]
    mode: CaptureMode,
}

struct PreparedTake {
    id: TakeId,
    manifest: TakeManifest,
    manifest_bytes: Vec<u8>,
    objects: BTreeMap<ContentHash, Vec<u8>>,
    pictures: BTreeMap<ContentHash, Vec<u8>>,
}

/// Content-addressed on-disk store of takes for one project.
#[derive(Debug)]
pub struct TakeStore {
    root: PathBuf,
    config: ProjectConfig,
}

impl TakeStore {
    /// Open or initialize the take store inside a game project at `<project_dir>/.thrum/takes`.
    ///
    /// Also ensures `<project_dir>/.thrum/.gitignore` ignores all generated review artifacts, and
    /// keeps the project's identifier in `<project_dir>/.thrum/project-id`, which Git doesn't
    /// ignore. A clone that has that file is the same project, and so is one whose takes were
    /// deleted.
    ///
    /// # Errors
    /// Returns [`ReviewError`] if the directory cannot be created or existing store metadata is
    /// malformed.
    pub fn open_project(project_dir: impl AsRef<Path>) -> Result<Self, ReviewError> {
        let thrum_dir = project_dir.as_ref().join(".thrum");
        fs::create_dir_all(&thrum_dir).map_err(|e| ReviewError::io("create .thrum dir", e))?;
        let gitignore = thrum_dir.join(".gitignore");
        let ignores_id = fs::read(&gitignore).is_ok_and(|held| held == IGNORE_ALL.as_bytes());
        if ignores_id || !gitignore.exists() {
            write_atomic(&gitignore, IGNORE_ALL_BUT_ID.as_bytes())?;
        }
        Self::open_at(
            &thrum_dir.join("takes"),
            DEFAULT_BUDGET_BYTES,
            Some(&thrum_dir.join(PROJECT_ID_FILE)),
        )
    }

    /// Open or initialize a take store at `root` using [`DEFAULT_BUDGET_BYTES`].
    ///
    /// # Errors
    /// Returns [`ReviewError`] if I/O or metadata decoding fails.
    pub fn open(root: impl AsRef<Path>) -> Result<Self, ReviewError> {
        Self::open_with_budget(root, DEFAULT_BUDGET_BYTES)
    }

    /// Open or initialize a take store at `root` with a specific initial budget (used only when
    /// initializing a new store; existing stores keep their saved budget unless [`Self::set_budget`]
    /// is called).
    ///
    /// # Errors
    /// Returns [`ReviewError`] if I/O or metadata decoding fails.
    pub fn open_with_budget(
        root: impl AsRef<Path>,
        budget_bytes: u64,
    ) -> Result<Self, ReviewError> {
        Self::open_at(root.as_ref(), budget_bytes, None)
    }

    /// `shared_id` is the file that settles the project's identifier, for a store in a project.
    fn open_at(
        root: &Path,
        budget_bytes: u64,
        shared_id: Option<&Path>,
    ) -> Result<Self, ReviewError> {
        let root = root.to_path_buf();
        fs::create_dir_all(root.join("objects"))
            .map_err(|e| ReviewError::io("create objects dir", e))?;
        fs::create_dir_all(root.join("pictures"))
            .map_err(|e| ReviewError::io("create pictures dir", e))?;
        fs::create_dir_all(root.join("manifests"))
            .map_err(|e| ReviewError::io("create manifests dir", e))?;
        let _lock = lock(&root)?;
        let shared = shared_id.map(read_project_id).transpose()?.flatten();

        let config_path = root.join("project.json");
        let mut config = if config_path.is_file() {
            let bytes =
                fs::read(&config_path).map_err(|e| ReviewError::io("read project.json", e))?;
            let parsed: ProjectConfig =
                serde_json::from_slice(&bytes).map_err(|e| ReviewError::json("project.json", e))?;
            if parsed.format != STORE_FORMAT {
                return Err(ReviewError::invalid(
                    "project.json",
                    format!("unsupported store format {}", parsed.format),
                ));
            }
            ProjectId::parse(parsed.project_id.as_str())?;
            parsed
        } else {
            let config = ProjectConfig {
                format: STORE_FORMAT,
                project_id: shared.clone().map_or_else(ProjectId::generate, Ok)?,
                budget_bytes,
            };
            let bytes = serde_json::to_vec_pretty(&config)
                .map_err(|e| ReviewError::json("project.json", e))?;
            write_atomic(&config_path, &bytes)?;
            config
        };
        match (shared, shared_id) {
            (Some(id), _) if id != config.project_id => {
                config.project_id = id;
                let bytes = serde_json::to_vec_pretty(&config)
                    .map_err(|e| ReviewError::json("project.json", e))?;
                write_atomic(&config_path, &bytes)?;
            }
            (None, Some(path)) => {
                write_atomic(path, format!("{}\n", config.project_id).as_bytes())?;
            }
            _ => {}
        }

        let index_path = root.join("index.json");
        if !index_path.is_file() {
            let index = StoreIndex {
                format: STORE_FORMAT,
                next_seq: 1,
                takes: Vec::new(),
            };
            let bytes = serde_json::to_vec_pretty(&index)
                .map_err(|e| ReviewError::json("index.json", e))?;
            write_atomic(&index_path, &bytes)?;
        }

        Ok(Self { root, config })
    }

    /// Root directory of this take store.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Opaque project identifier owned by this store.
    #[must_use]
    pub const fn project_id(&self) -> &ProjectId {
        &self.config.project_id
    }

    /// Configured storage budget in bytes.
    #[must_use]
    pub const fn budget_bytes(&self) -> u64 {
        self.config.budget_bytes
    }

    /// Update and persist the store's storage budget in bytes.
    ///
    /// # Errors
    /// Returns [`ReviewError`] if writing `project.json` fails.
    pub fn set_budget(&mut self, budget_bytes: u64) -> Result<(), ReviewError> {
        let _lock = lock(&self.root)?;
        self.config.budget_bytes = budget_bytes;
        let bytes = serde_json::to_vec_pretty(&self.config)
            .map_err(|e| ReviewError::json("project.json", e))?;
        write_atomic(&self.root.join("project.json"), &bytes)
    }

    /// Return the path to a take's manifest file.
    #[must_use]
    pub fn manifest_path(&self, id: TakeId) -> PathBuf {
        self.root.join("manifests").join(format!("{id}.json"))
    }

    /// Return the path to a content-addressed object blob.
    #[must_use]
    pub fn object_path(&self, hash: ContentHash) -> PathBuf {
        self.root.join("objects").join(hash.to_hex())
    }

    /// Return the path to a content-addressed picture blob.
    #[must_use]
    pub fn picture_path(&self, hash: ContentHash) -> PathBuf {
        self.root.join("pictures").join(format!("{hash}.png"))
    }

    /// Return the path to the SDK `thrum::Recording` object for an opened take.
    ///
    /// # Errors
    /// Returns [`ReviewError::MissingPart`] if the manifest does not name `timed_actions`.
    pub fn recording_path(&self, take: &Take) -> Result<PathBuf, ReviewError> {
        let hash = part_hash(&take.manifest, PartKind::TimedActions)?;
        Ok(self.object_path(hash))
    }

    /// Open a take's `timed_actions` part through the SDK's public [`Recording::read`] interface.
    ///
    /// # Errors
    /// Returns [`ReviewError`] if the part is missing, corrupt, or rejected by `Recording::read`.
    pub fn open_recording(&self, take: &Take) -> Result<Recording, ReviewError> {
        let path = self.recording_path(take)?;
        Recording::read(&path).map_err(|err| ReviewError::InvalidRecording {
            message: err.to_string(),
        })
    }

    /// The rule set an SDK recording was made under, read through the SDK.
    ///
    /// # Errors
    /// Returns [`ReviewError`] if the SDK can't read the bytes.
    pub fn recorded_rules(&self, recording: &[u8]) -> Result<RuleSetIdentity, ReviewError> {
        rule_set_from_hex(validate_recording_bytes(&self.root, recording)?.__rules())
    }

    /// Every tick an SDK recording holds and its digest, the world it starts from first.
    ///
    /// # Errors
    /// Returns [`ReviewError`] if the bytes are no recording of the SDK's.
    pub fn recorded_digests(&self, recording: &[u8]) -> Result<Vec<(u64, u64)>, ReviewError> {
        Ok(validate_recording_bytes(&self.root, recording)?
            .digests()
            .collect())
    }

    /// The take's recorded inputs rooted at its retained start state, as one SDK recording.
    ///
    /// Replaying it installs the start state and then admits only the turn's own commits.
    ///
    /// # Errors
    /// Returns [`ReviewError::InvalidRecording`] if the SDK refuses the start state for this
    /// recording, or [`ReviewError::InvalidData`] if the start state is not a world image.
    pub fn replay_recording(&self, take: &Take) -> Result<Recording, ReviewError> {
        if take.start_state.kind != StartStateKind::WorldImage {
            return Err(ReviewError::invalid(
                "start_state",
                "replay starts from a world image, and this take holds a save",
            ));
        }
        rooted(self.open_recording(take)?, &take.start_state)
    }

    /// Root recording bytes at a start state that isn't in a take yet, as
    /// [`Self::replay_recording`] roots a take's, so that a turn can be played before it is kept.
    ///
    /// # Errors
    /// Returns [`ReviewError::InvalidRecording`] if the SDK refuses the bytes or the start state.
    pub fn root_recording(
        &self,
        recording: &[u8],
        start: &StartState,
    ) -> Result<Recording, ReviewError> {
        rooted(validate_recording_bytes(&self.root, recording)?, start)
    }

    /// Read a recording from a file outside the store, such as one that somebody sent.
    ///
    /// # Errors
    /// Returns [`ReviewError::InvalidData`] if the file is missing or is no recording.
    pub fn read_recording(path: &Path) -> Result<Recording, ReviewError> {
        Recording::read(path).map_err(|err| ReviewError::InvalidData {
            context: "this file is no play that can be read",
            message: err.to_string(),
        })
    }

    /// Write [`Self::replay_recording`] to `path`, for a replay that reads a file, and return it.
    ///
    /// # Errors
    /// Returns [`ReviewError`] if the take can't be replayed or the file can't be written.
    pub fn write_replay(&self, take: &Take, path: &Path) -> Result<Recording, ReviewError> {
        let recording = self.replay_recording(take)?;
        recording
            .write(path)
            .map_err(|err| ReviewError::InvalidRecording {
                message: err.to_string(),
            })?;
        Ok(recording)
    }

    /// The game's own files as the take keeps them, by their paths in its folder. Empty for a take
    /// that keeps none.
    ///
    /// # Errors
    /// Returns [`ReviewError`] if a file is missing or is not the one the take names.
    pub fn read_source(&self, take: &Take) -> Result<BTreeMap<String, Vec<u8>>, ReviewError> {
        take.manifest
            .source
            .iter()
            .map(|(name, hex)| {
                let hash = ContentHash::from_hex(hex)
                    .ok_or_else(|| ReviewError::invalid("source", "invalid hash hex"))?;
                Ok((name.clone(), self.read_object(name, hash)?))
            })
            .collect()
    }

    /// Read the verified PNG bytes for a picture hash, if present.
    ///
    /// # Errors
    /// Returns [`ReviewError::CorruptPart`] if the bytes on disk do not match `hash`, or
    /// [`ReviewError::Io`] on read failure.
    pub fn read_picture(&self, hash: ContentHash) -> Result<Option<Vec<u8>>, ReviewError> {
        let path = self.picture_path(hash);
        if !path.is_file() {
            return Ok(None);
        }
        let bytes = fs::read(&path).map_err(|e| ReviewError::io("read picture", e))?;
        let actual = ContentHash::of(&bytes);
        if actual != hash {
            return Err(ReviewError::CorruptPart {
                part: format!("picture({hash})"),
                expected: hash,
                actual,
            });
        }
        Ok(Some(bytes))
    }

    /// Measure the current stored bytes charged to live takes in the store, counting each shared
    /// object and picture blob once.
    ///
    /// # Errors
    /// Returns [`ReviewError`] if the index or referenced manifests cannot be read.
    pub fn stored_bytes(&self) -> Result<u64, ReviewError> {
        let index = self.read_index()?;
        let live_ids: Vec<TakeId> = index.takes.iter().map(|e| e.id).collect();
        self.measure_set(&live_ids, None)
    }

    /// Measure the exact stored bytes that would be charged if `input` were added on top of the
    /// current live takes (without expiring anything or mutating the store).
    ///
    /// # Errors
    /// Returns [`ReviewError`] if `input` fails validation or existing manifests cannot be read.
    pub fn measure_with(&self, input: &TakeInput) -> Result<u64, ReviewError> {
        let prepared = self.prepare(input)?;
        let index = self.read_index()?;
        let live_ids: Vec<TakeId> = index.takes.iter().map(|e| e.id).collect();
        self.measure_set(&live_ids, Some(&prepared))
    }

    /// List all live takes in creation order.
    ///
    /// # Errors
    /// Returns [`ReviewError`] if `index.json` cannot be read.
    pub fn list_takes(&self) -> Result<Vec<TakeSummary>, ReviewError> {
        let index = self.read_index()?;
        Ok(index
            .takes
            .into_iter()
            .map(|e| TakeSummary {
                id: e.id,
                label: e.label,
                pinned: e.pinned,
                created_seq: e.created_seq,
                start_tick: e.start_tick,
                frame_count: e.frame_count,
                mode: e.mode,
            })
            .collect())
    }

    /// List all live takes matching `label`, in creation order.
    ///
    /// # Errors
    /// Returns [`ReviewError`] if `index.json` cannot be read.
    pub fn find_by_label(&self, label: &str) -> Result<Vec<TakeSummary>, ReviewError> {
        Ok(self
            .list_takes()?
            .into_iter()
            .filter(|take| take.label.as_deref() == Some(label))
            .collect())
    }

    /// Store a new take, expiring unpinned takes in creation order if needed to stay within the
    /// storage budget.
    ///
    /// Pinned takes never expire. If the existing pinned takes plus this take exceed the budget,
    /// the addition is refused with [`ReviewError::BudgetExceeded`] and the store is left
    /// unchanged.
    ///
    /// # Errors
    /// Returns [`ReviewError`] on invalid recording bytes, budget refusal, or I/O failure.
    pub fn add_take(&self, input: &TakeInput) -> Result<TakeId, ReviewError> {
        let prepared = self.prepare(input)?;
        // Another session may be adding to this store. Hold it from the read of the index to the
        // write that replaces it, or one of the two takes is lost.
        let _lock = lock(&self.root)?;
        let mut index = self.read_index()?;

        // Adding a take the store already lists keeps its place and its pin, and writes back any
        // part or picture that was damaged or removed.
        let existing = index
            .takes
            .iter()
            .position(|e| e.id == prepared.id)
            .map(|at| index.takes.remove(at));

        // Determine which unpinned takes (if any) must expire in creation order.
        let mut kept: Vec<IndexEntry> = index.takes.clone();
        kept.sort_by_key(|e| e.created_seq);
        let mut expired: Vec<TakeId> = Vec::new();

        loop {
            let live_ids: Vec<TakeId> = kept.iter().map(|e| e.id).collect();
            let required = self.measure_set(&live_ids, Some(&prepared))?;
            if required <= self.config.budget_bytes {
                break;
            }
            // Find the oldest unpinned take in creation order.
            if let Some(pos) = kept.iter().position(|e| !e.pinned) {
                let removed = kept.remove(pos);
                expired.push(removed.id);
            } else {
                let pinned_ids: Vec<TakeId> = kept.iter().map(|e| e.id).collect();
                let pinned_bytes = self.measure_set(&pinned_ids, None)?;
                return Err(ReviewError::BudgetExceeded {
                    required_bytes: required,
                    budget_bytes: self.config.budget_bytes,
                    pinned_bytes,
                });
            }
        }

        // Write new objects, pictures, and manifest atomically before updating index.json.
        for (&hash, bytes) in &prepared.objects {
            write_blob(&self.object_path(hash), bytes)?;
        }
        for (&hash, bytes) in &prepared.pictures {
            write_blob(&self.picture_path(hash), bytes)?;
        }
        write_blob(&self.manifest_path(prepared.id), &prepared.manifest_bytes)?;

        let seq = existing.as_ref().map_or(index.next_seq, |e| e.created_seq);
        index.next_seq = index.next_seq.max(seq.saturating_add(1));
        kept.push(IndexEntry {
            id: prepared.id,
            label: prepared.manifest.label.clone(),
            pinned: input.pinned || existing.is_some_and(|e| e.pinned),
            created_seq: seq,
            start_tick: prepared.manifest.start_tick,
            frame_count: prepared.manifest.frame_count,
            mode: prepared.manifest.sequence.mode(),
        });
        kept.sort_by_key(|e| e.created_seq);
        index.takes = kept;
        self.write_index(&index)?;

        if !expired.is_empty() {
            self.garbage_collect(&index)?;
        }

        Ok(prepared.id)
    }

    /// Open and fully verify a take by its [`TakeId`].
    ///
    /// Verifies:
    /// 1. The manifest file hashes to `id` (take identity check).
    /// 2. The manifest's `project_id` matches this store's `project_id` (foreign project refusal).
    /// 3. Every required part exists and matches its manifest hash (naming any corrupted part).
    /// 4. The `timed_actions` part opens cleanly through [`Recording::read`].
    /// 5. Each frame's picture is verified if present, or marked [`PictureStatus::Unavailable`] if
    ///    its picture file was removed.
    ///
    /// # Errors
    /// Returns [`ReviewError`] on missing take, identity mismatch, foreign project, corrupt part,
    /// or invalid SDK recording.
    pub fn open_take(&self, id: TakeId) -> Result<Take, ReviewError> {
        let manifest_path = self.manifest_path(id);
        if !manifest_path.is_file() {
            return Err(ReviewError::TakeNotFound(id));
        }
        let manifest_bytes =
            fs::read(&manifest_path).map_err(|e| ReviewError::io("read manifest", e))?;
        let actual_id = ContentHash::of(&manifest_bytes);
        if actual_id != id.as_hash() {
            return Err(ReviewError::TakeIdentityMismatch {
                expected: id,
                actual: actual_id,
            });
        }
        let manifest: TakeManifest = serde_json::from_slice(&manifest_bytes)
            .map_err(|e| ReviewError::json("manifest", e))?;
        if !(OLDEST_MANIFEST_FORMAT..=MANIFEST_FORMAT).contains(&manifest.format) {
            return Err(ReviewError::invalid(
                "manifest",
                format!("unsupported manifest format {}", manifest.format),
            ));
        }
        if manifest.project_id != self.config.project_id {
            return Err(ReviewError::ForeignProject {
                expected: self.config.project_id.clone(),
                actual: manifest.project_id,
            });
        }

        let build_bytes = self.read_verified_part(&manifest, PartKind::Build)?;
        let build: BuildIdentity =
            serde_json::from_slice(&build_bytes).map_err(|e| ReviewError::json("build", e))?;

        let rule_set_bytes = self.read_verified_part(&manifest, PartKind::RuleSet)?;
        let rule_set_hex: String = serde_json::from_slice(&rule_set_bytes)
            .map_err(|e| ReviewError::json("rule_set", e))?;
        let rule_set = rule_set_from_hex(&rule_set_hex)?;

        let content_bytes = self.read_verified_part(&manifest, PartKind::Content)?;
        let content: Option<ContentIdentity> =
            serde_json::from_slice(&content_bytes).map_err(|e| ReviewError::json("content", e))?;

        let settings_bytes = self.read_verified_part(&manifest, PartKind::Settings)?;
        let settings: Value = serde_json::from_slice(&settings_bytes)
            .map_err(|e| ReviewError::json("settings", e))?;

        let start_bytes = self.read_verified_part(&manifest, PartKind::StartState)?;
        let start_digest = u64::from_str_radix(&manifest.start_digest, 16)
            .map_err(|_| ReviewError::invalid("start_digest", "invalid hex digest"))?;
        let start_state = StartState {
            kind: manifest.start_kind,
            tick: manifest.start_tick,
            digest: start_digest,
            bytes: start_bytes,
        };

        let seed_bytes = self.read_verified_part(&manifest, PartKind::Seed)?;
        let seed: u64 =
            serde_json::from_slice(&seed_bytes).map_err(|e| ReviewError::json("seed", e))?;

        let recording_hash = part_hash(&manifest, PartKind::TimedActions)?;
        let recording_bytes = self.read_verified_part(&manifest, PartKind::TimedActions)?;
        // Validate timed_actions through the SDK's public Recording::read interface.
        Recording::read(self.object_path(recording_hash)).map_err(|err| {
            ReviewError::InvalidRecording {
                message: err.to_string(),
            }
        })?;

        let events_bytes = self.read_verified_part(&manifest, PartKind::Events)?;
        let events: Vec<TakeEvent> =
            serde_json::from_slice(&events_bytes).map_err(|e| ReviewError::json("events", e))?;

        let readings_bytes = self.read_verified_part(&manifest, PartKind::Readings)?;
        let readings: Vec<TakeReading> = serde_json::from_slice(&readings_bytes)
            .map_err(|e| ReviewError::json("readings", e))?;

        let captures_bytes = self.read_verified_part(&manifest, PartKind::Captures)?;
        let captures: Vec<FrameRecord> = serde_json::from_slice(&captures_bytes)
            .map_err(|e| ReviewError::json("captures", e))?;
        manifest.sequence.check(manifest.start_tick, &captures)?;

        let mut picture_statuses = Vec::with_capacity(captures.len());
        for frame in &captures {
            match &frame.picture {
                None => picture_statuses.push(PictureStatus::None),
                Some(pic_ref) => {
                    let pic_path = self.picture_path(pic_ref.hash);
                    if pic_path.is_file() {
                        let bytes =
                            fs::read(&pic_path).map_err(|e| ReviewError::io("read picture", e))?;
                        let actual = ContentHash::of(&bytes);
                        if actual != pic_ref.hash {
                            return Err(ReviewError::CorruptPart {
                                part: format!("picture[{}]", frame.frame_index),
                                expected: pic_ref.hash,
                                actual,
                            });
                        }
                        picture_statuses.push(PictureStatus::Available {
                            reference: pic_ref.clone(),
                        });
                    } else {
                        picture_statuses.push(PictureStatus::Unavailable {
                            reference: pic_ref.clone(),
                        });
                    }
                }
            }
        }

        let index = self.read_index()?;
        let pinned = index
            .takes
            .iter()
            .find(|entry| entry.id == id)
            .is_some_and(|entry| entry.pinned);

        Ok(Take {
            id,
            project_id: manifest.project_id.clone(),
            label: manifest.label.clone(),
            pinned,
            manifest,
            build,
            rule_set,
            content,
            settings,
            start_state,
            seed,
            recording_bytes,
            events,
            readings,
            captures,
            picture_statuses,
        })
    }

    fn prepare(&self, input: &TakeInput) -> Result<PreparedTake, ReviewError> {
        // Validate recording bytes through thrum::Recording::read via a temp file so we never
        // invent a second parser for the SDK recording format.
        let recording = validate_recording_bytes(&self.root, &input.recording_bytes)?;

        let mut objects: BTreeMap<ContentHash, Vec<u8>> = BTreeMap::new();
        let mut pictures: BTreeMap<ContentHash, Vec<u8>> = BTreeMap::new();
        let mut parts: BTreeMap<String, String> = BTreeMap::new();
        let mut picture_hashes: BTreeMap<u32, String> = BTreeMap::new();

        let mut insert_part = |kind: PartKind, bytes: Vec<u8>| {
            let hash = ContentHash::of(&bytes);
            parts.insert(kind.as_str().to_owned(), hash.to_hex());
            objects.entry(hash).or_insert(bytes);
        };

        insert_part(
            PartKind::Build,
            serde_json::to_vec(&input.build).map_err(|e| ReviewError::json("build", e))?,
        );
        insert_part(
            PartKind::RuleSet,
            serde_json::to_vec(&rule_set_to_hex(input.rule_set))
                .map_err(|e| ReviewError::json("rule_set", e))?,
        );
        insert_part(
            PartKind::Content,
            serde_json::to_vec(&input.content).map_err(|e| ReviewError::json("content", e))?,
        );
        insert_part(
            PartKind::Settings,
            serde_json::to_vec(&input.settings).map_err(|e| ReviewError::json("settings", e))?,
        );
        insert_part(PartKind::StartState, input.start_state.bytes.clone());
        insert_part(
            PartKind::Seed,
            serde_json::to_vec(&input.seed).map_err(|e| ReviewError::json("seed", e))?,
        );
        insert_part(PartKind::TimedActions, input.recording_bytes.clone());
        insert_part(
            PartKind::Events,
            serde_json::to_vec(&input.events).map_err(|e| ReviewError::json("events", e))?,
        );
        insert_part(
            PartKind::Readings,
            serde_json::to_vec(&input.readings).map_err(|e| ReviewError::json("readings", e))?,
        );

        let mut frame_records = Vec::with_capacity(input.frames.len());
        for (idx, frame) in input.frames.iter().enumerate() {
            let frame_index = u32::try_from(idx)
                .map_err(|_| ReviewError::invalid("frames", "too many frame records"))?;
            let picture = if let Some(png) = &frame.picture_png {
                let hash = ContentHash::of(png);
                let sha256 = format!("{:x}", Sha256::digest(png));
                picture_hashes.insert(frame_index, hash.to_hex());
                pictures.entry(hash).or_insert_with(|| png.clone());
                Some(PictureRef {
                    hash,
                    sha256,
                    mime: "image/png".to_owned(),
                })
            } else {
                None
            };
            frame_records.push(FrameRecord {
                frame_index,
                offset: frame.offset,
                capture: frame.capture.clone(),
                older_tick: frame.older_tick,
                newer_tick: frame.newer_tick,
                fraction: frame.fraction,
                drawn_publication: frame.drawn_publication,
                view: frame.view.clone(),
                extent: frame.extent,
                camera: frame.camera,
                elapsed_ms: frame.elapsed_ms,
                picture,
            });
        }
        input
            .sequence
            .check(input.start_state.tick, &frame_records)?;
        check_start(recording, input)?;
        insert_part(
            PartKind::Captures,
            serde_json::to_vec(&frame_records).map_err(|e| ReviewError::json("captures", e))?,
        );

        let mut source = BTreeMap::new();
        for (name, bytes) in &input.source {
            let hash = ContentHash::of(bytes);
            source.insert(name.clone(), hash.to_hex());
            objects.entry(hash).or_insert_with(|| bytes.clone());
        }

        let frame_count = u32::try_from(frame_records.len())
            .map_err(|_| ReviewError::invalid("frames", "too many frame records"))?;
        let manifest = TakeManifest {
            format: MANIFEST_FORMAT,
            project_id: self.config.project_id.clone(),
            label: input.label.clone(),
            start_kind: input.start_state.kind,
            start_tick: input.start_state.tick,
            start_digest: format!("{:016x}", input.start_state.digest),
            frame_count,
            sequence: input.sequence,
            parts,
            pictures: picture_hashes,
            source,
        };
        let manifest_bytes =
            serde_json::to_vec(&manifest).map_err(|e| ReviewError::json("manifest", e))?;
        let id = TakeId::of_manifest(&manifest_bytes);

        Ok(PreparedTake {
            id,
            manifest,
            manifest_bytes,
            objects,
            pictures,
        })
    }

    fn read_verified_part(
        &self,
        manifest: &TakeManifest,
        kind: PartKind,
    ) -> Result<Vec<u8>, ReviewError> {
        self.read_object(kind.as_str(), part_hash(manifest, kind)?)
    }

    fn read_object(&self, part: &str, hash: ContentHash) -> Result<Vec<u8>, ReviewError> {
        let path = self.object_path(hash);
        if !path.is_file() {
            return Err(ReviewError::MissingPart {
                part: part.to_owned(),
                hash,
            });
        }
        let bytes = fs::read(&path).map_err(|e| ReviewError::io("read take part", e))?;
        let actual = ContentHash::of(&bytes);
        if actual != hash {
            return Err(ReviewError::CorruptPart {
                part: part.to_owned(),
                expected: hash,
                actual,
            });
        }
        Ok(bytes)
    }

    fn measure_set(
        &self,
        live_ids: &[TakeId],
        extra: Option<&PreparedTake>,
    ) -> Result<u64, ReviewError> {
        let mut total: u64 = 0;
        let mut seen_manifests: BTreeSet<TakeId> = BTreeSet::new();
        let mut seen_objects: BTreeSet<ContentHash> = BTreeSet::new();
        let mut seen_pictures: BTreeSet<ContentHash> = BTreeSet::new();

        for &id in live_ids {
            if !seen_manifests.insert(id) {
                continue;
            }
            let manifest_path = self.manifest_path(id);
            // A lost file takes no space. Its take is refused when opened, and the others stay
            // usable.
            let manifest_bytes = match fs::read(&manifest_path) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Err(e) => return Err(ReviewError::io("read manifest", e)),
            };
            total = total.saturating_add(manifest_bytes.len() as u64);
            let manifest: TakeManifest = serde_json::from_slice(&manifest_bytes)
                .map_err(|e| ReviewError::json("manifest", e))?;
            for hex in manifest.parts.values().chain(manifest.source.values()) {
                if let Some(hash) = ContentHash::from_hex(hex)
                    && seen_objects.insert(hash)
                {
                    match fs::metadata(self.object_path(hash)) {
                        Ok(meta) => total = total.saturating_add(meta.len()),
                        Err(e) if e.kind() == ErrorKind::NotFound => {}
                        Err(e) => return Err(ReviewError::io("stat object", e)),
                    }
                }
            }
            for hex in manifest.pictures.values() {
                if let Some(hash) = ContentHash::from_hex(hex)
                    && seen_pictures.insert(hash)
                {
                    let path = self.picture_path(hash);
                    if let Ok(meta) = fs::metadata(&path) {
                        total = total.saturating_add(meta.len());
                    }
                }
            }
        }

        if let Some(prepared) = extra {
            if seen_manifests.insert(prepared.id) {
                total = total.saturating_add(prepared.manifest_bytes.len() as u64);
            }
            for (&hash, bytes) in &prepared.objects {
                if seen_objects.insert(hash) {
                    total = total.saturating_add(bytes.len() as u64);
                }
            }
            for (&hash, bytes) in &prepared.pictures {
                if seen_pictures.insert(hash) {
                    total = total.saturating_add(bytes.len() as u64);
                }
            }
        }

        Ok(total)
    }

    fn garbage_collect(&self, index: &StoreIndex) -> Result<(), ReviewError> {
        let mut live_manifests: BTreeSet<String> = BTreeSet::new();
        let mut live_objects: BTreeSet<String> = BTreeSet::new();
        let mut live_pictures: BTreeSet<String> = BTreeSet::new();

        for entry in &index.takes {
            live_manifests.insert(format!("{}.json", entry.id));
            let path = self.manifest_path(entry.id);
            if let Ok(bytes) = fs::read(&path)
                && let Ok(manifest) = serde_json::from_slice::<TakeManifest>(&bytes)
            {
                for hex in manifest.parts.values().chain(manifest.source.values()) {
                    live_objects.insert(hex.clone());
                }
                for hex in manifest.pictures.values() {
                    live_pictures.insert(format!("{hex}.png"));
                }
            }
        }

        prune_dir(&self.root.join("manifests"), &live_manifests)?;
        prune_dir(&self.root.join("objects"), &live_objects)?;
        prune_dir(&self.root.join("pictures"), &live_pictures)?;
        Ok(())
    }

    fn read_index(&self) -> Result<StoreIndex, ReviewError> {
        let bytes = fs::read(self.root.join("index.json"))
            .map_err(|e| ReviewError::io("read index.json", e))?;
        let index: StoreIndex =
            serde_json::from_slice(&bytes).map_err(|e| ReviewError::json("index.json", e))?;
        if index.format != STORE_FORMAT {
            return Err(ReviewError::invalid(
                "index.json",
                format!("unsupported index format {}", index.format),
            ));
        }
        Ok(index)
    }

    fn write_index(&self, index: &StoreIndex) -> Result<(), ReviewError> {
        let bytes =
            serde_json::to_vec_pretty(index).map_err(|e| ReviewError::json("index.json", e))?;
        write_atomic(&self.root.join("index.json"), &bytes)
    }
}

fn read_project_id(path: &Path) -> Result<Option<ProjectId>, ReviewError> {
    match fs::read_to_string(path) {
        Ok(text) => ProjectId::parse(text.trim()).map(Some),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ReviewError::io("read project-id", e)),
    }
}

fn part_hash(manifest: &TakeManifest, kind: PartKind) -> Result<ContentHash, ReviewError> {
    let hex = manifest.parts.get(kind.as_str()).ok_or_else(|| {
        ReviewError::invalid("manifest", format!("missing part `{}`", kind.as_str()))
    })?;
    ContentHash::from_hex(hex).ok_or_else(|| {
        ReviewError::invalid(
            "manifest",
            format!("invalid hash for part `{}`", kind.as_str()),
        )
    })
}

fn validate_recording_bytes(store_root: &Path, bytes: &[u8]) -> Result<Recording, ReviewError> {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = store_root.join(format!(".rec-check-{}-{seq}.tmp", std::process::id()));
    fs::write(&tmp, bytes).map_err(|e| ReviewError::io("write temp recording", e))?;
    let outcome = Recording::read(&tmp);
    let _removed = fs::remove_file(&tmp);
    outcome.map_err(|err| ReviewError::InvalidRecording {
        message: err.to_string(),
    })
}

/// Refuse a take whose start, rules and inputs don't belong to one turn, so nothing is kept that
/// could not be replayed.
fn check_start(recording: Recording, input: &TakeInput) -> Result<(), ReviewError> {
    let start = &input.start_state;
    if start.bytes.is_empty() {
        return Err(ReviewError::invalid(
            "start_state",
            "the start state is empty",
        ));
    }
    if recording.__rules() != rule_set_to_hex(input.rule_set) {
        return Err(ReviewError::invalid(
            "rule_set",
            format!(
                "the recording was made under {}, not {}",
                recording.__rules(),
                rule_set_to_hex(input.rule_set)
            ),
        ));
    }
    if !recording
        .digests()
        .any(|held| held == (start.tick, start.digest))
    {
        return Err(ReviewError::invalid(
            "start_state",
            format!(
                "the recording does not hold tick {} with digest {:016x}",
                start.tick, start.digest
            ),
        ));
    }
    if start.kind == StartStateKind::WorldImage {
        rooted(recording, start)?;
    }
    Ok(())
}

fn rooted(recording: Recording, start: &StartState) -> Result<Recording, ReviewError> {
    let refused = |message: String| ReviewError::InvalidRecording { message };
    let image = std::str::from_utf8(&start.bytes).map_err(|e| refused(e.to_string()))?;
    let run = recording
        .__starting_from(image)
        .map_err(|e| refused(e.to_string()))?;
    if run.digests().next() == Some((start.tick, start.digest)) {
        Ok(run)
    } else {
        Err(refused(format!(
            "the start state's image is not of tick {}",
            start.tick
        )))
    }
}

/// Hold the store against other sessions until the returned file is dropped.
fn lock(root: &Path) -> Result<fs::File, ReviewError> {
    let file = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join(".lock"))
        .map_err(|e| ReviewError::io("open store lock", e))?;
    file.lock().map_err(|e| ReviewError::io("lock store", e))?;
    Ok(file)
}

/// Write content-addressed bytes unless the file already holds exactly them.
fn write_blob(path: &Path, bytes: &[u8]) -> Result<(), ReviewError> {
    if fs::read(path).is_ok_and(|held| held == bytes) {
        return Ok(());
    }
    write_atomic(path, bytes)
}

fn prune_dir(dir: &Path, keep: &BTreeSet<String>) -> Result<(), ReviewError> {
    for entry in fs::read_dir(dir).map_err(|e| ReviewError::io("read store dir", e))? {
        let entry = entry.map_err(|e| ReviewError::io("read store entry", e))?;
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str.starts_with('.') {
            continue;
        }
        if !keep.contains(name_str) {
            let _removed = fs::remove_file(entry.path());
        }
    }
    Ok(())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), ReviewError> {
    let parent = path
        .parent()
        .ok_or_else(|| ReviewError::invalid("path", "missing parent directory"))?;
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".tmp-{}-{seq}", std::process::id()));
    fs::write(&tmp, bytes).map_err(|e| ReviewError::io("write temp file", e))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _removed = fs::remove_file(&tmp);
        ReviewError::io("rename temp file", e)
    })
}
