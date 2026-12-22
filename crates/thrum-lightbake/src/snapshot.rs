//! Immutable content-addressed scene snapshots and lighting revision hashing.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thrum_asset::ContentHash;

use crate::BakeError;
use crate::atomic::{write_atomic, write_json_atomic};

/// Everything a bake job reads for one scene, before snapshotting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneInput {
    /// Logical scene identifier (e.g. `"gallery"`).
    pub scene_id: String,
    /// Source files to copy by content hash into the immutable snapshot:
    /// maps logical relative path (e.g. `"meshes/room.gltf"`) to its path on disk.
    pub source_files: BTreeMap<String, PathBuf>,
    /// Deterministic serialized description of transforms, lightmap coordinates, materials,
    /// lights, environment, and bake settings.
    pub metadata_bytes: Vec<u8>,
    /// Solver version string folded into the lighting revision.
    pub solver_version: String,
}

impl SceneInput {
    /// Create a scene input with the given logical scene identifier and solver version.
    pub fn new(scene_id: impl Into<String>, solver_version: impl Into<String>) -> Self {
        Self {
            scene_id: scene_id.into(),
            source_files: BTreeMap::new(),
            metadata_bytes: Vec::new(),
            solver_version: solver_version.into(),
        }
    }

    /// Add a source file to be snapshotted by content hash.
    #[must_use]
    pub fn with_source_file(
        mut self,
        logical_path: impl Into<String>,
        disk_path: impl Into<PathBuf>,
    ) -> Self {
        self.source_files
            .insert(logical_path.into(), disk_path.into());
        self
    }

    /// Set the serialized scene metadata (transforms, lights, environment, settings).
    #[must_use]
    pub fn with_metadata(mut self, bytes: impl Into<Vec<u8>>) -> Self {
        self.metadata_bytes = bytes.into();
        self
    }
}

/// On-disk manifest of an immutable scene snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotManifest {
    /// Logical scene identifier.
    pub scene_id: String,
    /// Hex-encoded BLAKE3 lighting revision covering all snapshot inputs.
    pub lighting_revision: String,
    /// Solver version folded into the revision.
    pub solver_version: String,
    /// Hex-encoded BLAKE3 digest of `metadata_bytes`.
    pub metadata_hash: String,
    /// Sorted map from logical relative path to hex-encoded BLAKE3 content hash in `snapshots/blobs/`.
    pub files: BTreeMap<String, String>,
}

/// Captured immutable snapshot stored inside the bake store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapturedSnapshot {
    /// Lighting revision computed over every input the bake reads.
    pub lighting_revision: ContentHash,
    /// Path to `snapshots/<revision>/manifest.json`.
    pub manifest_path: PathBuf,
}

/// Copy all source files by content hash into `store_root/snapshots/blobs/` and write the
/// immutable snapshot manifest atomically.
///
/// Subsequent edits to the caller's original source files never affect the snapshot.
pub(crate) fn capture_snapshot(
    store_root: &Path,
    input: &SceneInput,
) -> Result<CapturedSnapshot, BakeError> {
    validate_identifier(&input.scene_id)?;
    let blobs_dir = store_root.join("snapshots").join("blobs");
    fs::create_dir_all(&blobs_dir).map_err(|source| BakeError::io(&blobs_dir, source))?;

    let mut files = BTreeMap::new();
    let mut revision_hasher = blake3::Hasher::new();
    revision_hasher.update(b"thrum-lightbake-snapshot-v1\0");
    revision_hasher.update(input.scene_id.as_bytes());
    revision_hasher.update(b"\0");
    revision_hasher.update(input.solver_version.as_bytes());
    revision_hasher.update(b"\0");

    let metadata_hash = ContentHash::of(&input.metadata_bytes);
    let metadata_blob = blobs_dir.join(metadata_hash.to_hex());
    if !metadata_blob.is_file() {
        write_atomic(&metadata_blob, &input.metadata_bytes, true)?;
    }
    revision_hasher.update(metadata_hash.as_bytes());

    for (logical_path, disk_path) in &input.source_files {
        let bytes = fs::read(disk_path).map_err(|source| BakeError::io(disk_path, source))?;
        let hash = ContentHash::of(&bytes);
        let hex = hash.to_hex();
        let blob_path = blobs_dir.join(&hex);
        if !blob_path.is_file() {
            write_atomic(&blob_path, &bytes, true)?;
        }
        revision_hasher.update(logical_path.as_bytes());
        revision_hasher.update(b"\0");
        revision_hasher.update(hash.as_bytes());
        files.insert(logical_path.clone(), hex);
    }

    let lighting_revision = ContentHash::from_bytes(*revision_hasher.finalize().as_bytes());
    let manifest_path = store_root
        .join("snapshots")
        .join(lighting_revision.to_hex())
        .join("manifest.json");
    if !manifest_path.is_file() {
        let manifest = SnapshotManifest {
            scene_id: input.scene_id.clone(),
            lighting_revision: lighting_revision.to_hex(),
            solver_version: input.solver_version.clone(),
            metadata_hash: metadata_hash.to_hex(),
            files,
        };
        write_json_atomic(&manifest_path, &manifest)?;
    }

    Ok(CapturedSnapshot {
        lighting_revision,
        manifest_path,
    })
}

/// Verified immutable snapshot contents loaded by the worker.
pub(crate) struct VerifiedSnapshot {
    pub(crate) read_digest: ContentHash,
    pub(crate) metadata_bytes: Vec<u8>,
    pub(crate) files: BTreeMap<String, Vec<u8>>,
}

/// Read every blob named by `manifest` from `store_root/snapshots/blobs/`, verify its content
/// hash, and return a deterministic digest of the bytes read along with the verified payloads.
pub(crate) fn read_and_verify_snapshot(
    store_root: &Path,
    manifest: &SnapshotManifest,
) -> Result<VerifiedSnapshot, BakeError> {
    let blobs_dir = store_root.join("snapshots").join("blobs");
    let mut read_hasher = blake3::Hasher::new();
    read_hasher.update(b"thrum-lightbake-read-v1\0");

    let meta_hash = ContentHash::from_hex(&manifest.metadata_hash).ok_or(
        BakeError::InvalidInput("malformed metadata hash in snapshot"),
    )?;
    let meta_path = blobs_dir.join(&manifest.metadata_hash);
    let meta_bytes = fs::read(&meta_path).map_err(|source| BakeError::io(&meta_path, source))?;
    if ContentHash::of(&meta_bytes) != meta_hash {
        return Err(BakeError::InvalidInput("snapshot metadata hash mismatch"));
    }
    read_hasher.update(&meta_bytes);

    let mut contents = BTreeMap::new();
    for (logical_path, expected_hex) in &manifest.files {
        let expected = ContentHash::from_hex(expected_hex)
            .ok_or(BakeError::InvalidInput("malformed file hash in snapshot"))?;
        let blob_path = blobs_dir.join(expected_hex);
        let bytes = fs::read(&blob_path).map_err(|source| BakeError::io(&blob_path, source))?;
        if ContentHash::of(&bytes) != expected {
            return Err(BakeError::InvalidInput("snapshot blob hash mismatch"));
        }
        read_hasher.update(logical_path.as_bytes());
        read_hasher.update(b"\0");
        read_hasher.update(&bytes);
        contents.insert(logical_path.clone(), bytes);
    }

    Ok(VerifiedSnapshot {
        read_digest: ContentHash::from_bytes(*read_hasher.finalize().as_bytes()),
        metadata_bytes: meta_bytes,
        files: contents,
    })
}

/// Validate that a scene or job identifier is safe as a single directory name.
pub(crate) fn validate_identifier(id: &str) -> Result<(), BakeError> {
    if id.is_empty()
        || id.len() > 128
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        || id == "."
        || id == ".."
    {
        return Err(BakeError::InvalidInput(
            "identifier must be 1..=128 ASCII alphanumeric, '-', '_' or '.' characters",
        ));
    }
    Ok(())
}
