//! Read-only capability reporting and local content inspection.
//!
//! Reports every authoring source the installed cooker accepts (straight from [`crate::cooker`])
//! and inspects local models (`.gltf`, `.glb`), rigs with clips (`.thanim`), and instance lists
//! (`*.instances.json`) without modifying any file on disk, reaching the network, or running any
//! external tool.

use std::{
    collections::BTreeMap,
    fmt, fs,
    path::{Component, Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::cooker::{CookerCapabilities, ProductSpec, classify_source, supported_sources};

/// Filename suffix for local instance list files.
pub const INSTANCE_LIST_SUFFIX: &str = ".instances.json";

/// One missing external input referenced by a local source file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MissingInput {
    /// Kind of referenced input (`texture`, `buffer`, `asset`).
    pub kind: String,
    /// Input path as named by the source file.
    pub path: String,
}

/// Errors raised while inspecting a local content file.
#[derive(Debug)]
pub enum InspectError {
    /// Filesystem failure opening or reading the target path.
    Io {
        /// Target path.
        path: PathBuf,
        /// Underlying OS error.
        source: std::io::Error,
    },
    /// The file's format is neither accepted by the cooker nor inspectable.
    UnsupportedFormat {
        /// Target path.
        path: PathBuf,
        /// Observed extension or filename.
        format: String,
        /// Patterns accepted by the installed cooker.
        supported_cooker_formats: Vec<String>,
        /// Patterns accepted by the inspector.
        supported_inspect_formats: Vec<String>,
    },
    /// The file references one or more external inputs that do not exist locally.
    MissingInputs {
        /// Target path.
        path: PathBuf,
        /// Missing referenced inputs.
        missing: Vec<MissingInput>,
    },
    /// The file could not be parsed or failed content validation.
    InvalidSource {
        /// Target path.
        path: PathBuf,
        /// Human-readable reason.
        reason: String,
    },
}

impl fmt::Display for InspectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => {
                write!(f, "could not read {}: {source}", path.display())
            }
            Self::UnsupportedFormat {
                path,
                format,
                supported_cooker_formats,
                supported_inspect_formats,
            } => write!(
                f,
                "unsupported format `{format}` for {}. Supported cooker formats: {}. Supported inspect formats: {}",
                path.display(),
                supported_cooker_formats.join(", "),
                supported_inspect_formats.join(", ")
            ),
            Self::MissingInputs { path, missing } => {
                let names: Vec<String> = missing
                    .iter()
                    .map(|item| format!("{} `{}`", item.kind, item.path))
                    .collect();
                write!(
                    f,
                    "{}: missing input(s): {}",
                    path.display(),
                    names.join(", ")
                )
            }
            Self::InvalidSource { path, reason } => {
                write!(f, "{}: invalid source: {reason}", path.display())
            }
        }
    }
}

impl std::error::Error for InspectError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Axis-aligned 3D bounding box.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Bounds3 {
    /// Minimum corner `[x, y, z]`.
    pub min: [f32; 3],
    /// Maximum corner `[x, y, z]`.
    pub max: [f32; 3],
}

impl Bounds3 {
    pub(crate) fn from_points(points: impl IntoIterator<Item = [f32; 3]>) -> Option<Self> {
        let mut iter = points.into_iter();
        let first = iter.next()?;
        let mut min = first;
        let mut max = first;
        for p in iter {
            for axis in 0..3 {
                min[axis] = min[axis].min(p[axis]);
                max[axis] = max[axis].max(p[axis]);
            }
        }
        Some(Self { min, max })
    }
}

/// Axis-aligned 3D extent with size along each axis.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Extent3 {
    /// Minimum corner `[x, y, z]`.
    pub min: [f32; 3],
    /// Maximum corner `[x, y, z]`.
    pub max: [f32; 3],
    /// Span `max - min` along `[x, y, z]`.
    pub size: [f32; 3],
}

/// Material summary from a static glTF/GLB model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MaterialSummary {
    /// Material index in the glTF document.
    pub index: usize,
    /// Material name, or `material_<index>` when unnamed.
    pub name: String,
    /// Image URIs (or `"embedded"`) referenced by this material.
    pub textures: Vec<String>,
}

/// Read-only inspection summary for a static `.gltf` or `.glb` model.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MeshInspection {
    /// Scene nodes visited in the default scene.
    pub node_count: usize,
    /// Meshes referenced by visited nodes.
    pub mesh_count: usize,
    /// Triangle primitives (submeshes) gathered.
    pub primitive_count: usize,
    /// Total vertices across gathered triangle primitives.
    pub vertex_count: usize,
    /// Total triangles across gathered triangle primitives.
    pub triangle_count: usize,
    /// World-space bounding box after node transforms.
    pub bounds: Bounds3,
    /// Number of materials declared in the document.
    pub material_count: usize,
    /// Declared materials and their referenced textures.
    pub materials: Vec<MaterialSummary>,
    /// What the file asks for that the cooker leaves out or Thrum draws another way.
    pub notes: Vec<String>,
    /// What the model is and what is wrong with it.
    pub model: crate::Appraisal,
}

/// Summary of one animation clip in a rig source.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ClipSummary {
    /// Clip name.
    pub name: String,
    /// Clip duration in seconds.
    pub duration_seconds: f32,
    /// Number of pose frames.
    pub frame_count: usize,
}

/// Read-only inspection summary for a `.thanim` animation rig with clip.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RigInspection {
    /// Root motion convention (e.g. `in_place`).
    pub convention: String,
    /// Number of joints in the bind hierarchy.
    pub joint_count: usize,
    /// Ordered joint names.
    pub joints: Vec<String>,
    /// Bind-pose vertex count.
    pub vertex_count: usize,
    /// Skinned triangle count.
    pub triangle_count: usize,
    /// Bind-pose bounding box.
    pub bounds: Bounds3,
    /// Number of animation clips in the source.
    pub clip_count: usize,
    /// Animation clips carried by the source.
    pub clips: Vec<ClipSummary>,
}

/// Instance count grouped by referenced asset name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct InstanceAssetCount {
    /// Referenced asset path.
    pub asset: String,
    /// Number of instances referencing this asset.
    pub count: usize,
}

/// Read-only inspection summary for a `*.instances.json` patch of instances.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct InstanceListInspection {
    /// Instance list schema version.
    pub version: u32,
    /// Total number of placed instances.
    pub instance_count: usize,
    /// Spatial extent covered by instance positions, or `None` if empty.
    pub extent: Option<Extent3>,
    /// Distinct assets referenced by instances, with counts.
    pub assets: Vec<InstanceAssetCount>,
}

/// Basic inspection summary for a cookable source format without a dedicated structural inspector.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SourceSummary {
    /// File size in bytes.
    pub byte_len: u64,
}

/// Kind-specific inspection payload.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InspectDetails {
    /// Static glTF/GLB model summary.
    Mesh(Box<MeshInspection>),
    /// `.thanim` rig and clip summary.
    AnimationRig(RigInspection),
    /// `*.instances.json` instance patch summary.
    InstanceList(InstanceListInspection),
    /// Generic cookable source summary.
    Source(SourceSummary),
}

/// Complete read-only inspection report for one local file.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct InspectReport {
    /// Inspected file path.
    pub path: String,
    /// Source kind identifier.
    pub kind: &'static str,
    /// Whether the installed cooker accepts this file directly.
    pub cookable: bool,
    /// Cooked products and recipe versions produced from this file (empty when inspect-only).
    pub produces: Vec<ProductSpec>,
    /// Structured inspection details.
    pub details: InspectDetails,
}

/// One format that [`inspect_path`] can inspect.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct InspectableSpec {
    /// Source kind identifier.
    pub kind: &'static str,
    /// Filename patterns matched by the inspector.
    pub patterns: &'static [&'static str],
    /// Whether the installed cooker also cooks this format.
    pub cookable: bool,
}

/// Combined capability report for what the installed tool can cook and inspect.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ContentCapabilities {
    /// Installed cooker capabilities and canonical source list.
    pub cooker: CookerCapabilities,
    /// Formats accepted by local inspection.
    pub inspectable: Vec<InspectableSpec>,
}

/// Return what the installed cooker can cook and what local files can be inspected.
#[must_use]
pub fn capabilities() -> ContentCapabilities {
    let cooker = crate::cooker::capabilities();
    let mut inspectable: Vec<InspectableSpec> = cooker
        .sources
        .iter()
        .map(|spec| InspectableSpec {
            kind: spec.kind,
            patterns: spec.patterns,
            cookable: true,
        })
        .collect();
    inspectable.push(InspectableSpec {
        kind: "instance_list",
        patterns: &["*.instances.json"],
        cookable: false,
    });
    ContentCapabilities {
        cooker,
        inspectable,
    }
}

/// Check whether `path` is a local instance list (`*.instances.json`).
#[must_use]
pub fn is_instance_list(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.to_ascii_lowercase().ends_with(INSTANCE_LIST_SUFFIX))
}

/// What the disk says of the file at `path`.
fn file(path: &Path) -> Result<fs::Metadata, InspectError> {
    let metadata = fs::metadata(path).map_err(|source| InspectError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    if metadata.is_file() {
        return Ok(metadata);
    }
    Err(InspectError::InvalidSource {
        path: path.to_path_buf(),
        reason: "path is not a file".into(),
    })
}

/// Refuse what is no file, or no model by its name.
pub(crate) fn is_a_model(path: &Path) -> Result<(), InspectError> {
    file(path)?;
    match classify_source(path) {
        Some(spec) if spec.kind == "mesh" => Ok(()),
        _ => Err(unsupported(path)),
    }
}

fn unsupported(path: &Path) -> InspectError {
    let format = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| format!(".{ext}"))
        .or_else(|| {
            path.file_name()
                .and_then(|name| name.to_str())
                .map(ToOwned::to_owned)
        })
        .unwrap_or_else(|| "<unknown>".into());
    let supported_cooker_formats: Vec<String> = supported_sources()
        .into_iter()
        .flat_map(|source| source.patterns.iter().map(|&p| p.to_owned()))
        .collect();
    let mut supported_inspect_formats = supported_cooker_formats.clone();
    supported_inspect_formats.push(format!("*{INSTANCE_LIST_SUFFIX}"));
    InspectError::UnsupportedFormat {
        path: path.to_path_buf(),
        format,
        supported_cooker_formats,
        supported_inspect_formats,
    }
}

/// Inspect a local content file without modifying any file on disk.
///
/// # Errors
/// Returns [`InspectError`] when the file cannot be read, has an unsupported format, references
/// missing local inputs, or fails content validation.
pub fn inspect_path(path: &Path) -> Result<InspectReport, InspectError> {
    let metadata = file(path)?;

    if is_instance_list(path) {
        let details = inspect_instance_list(path)?;
        return Ok(InspectReport {
            path: path.display().to_string(),
            kind: "instance_list",
            cookable: false,
            produces: Vec::new(),
            details: InspectDetails::InstanceList(details),
        });
    }

    let spec = classify_source(path).ok_or_else(|| unsupported(path))?;

    let details = match spec.kind {
        "mesh" => InspectDetails::Mesh(Box::new(crate::mesh::inspect(path)?)),
        "animation_rig" => InspectDetails::AnimationRig(crate::animation::inspect(path)?),
        _ => InspectDetails::Source(SourceSummary {
            byte_len: metadata.len(),
        }),
    };

    Ok(InspectReport {
        path: path.display().to_string(),
        kind: spec.kind,
        cookable: true,
        produces: spec.produces,
        details,
    })
}

const fn default_instance_list_version() -> u32 {
    1
}

const fn default_rotation() -> [f32; 4] {
    [0.0, 0.0, 0.0, 1.0]
}

const fn default_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InstanceListSource {
    #[serde(default = "default_instance_list_version")]
    version: u32,
    instances: Vec<InstanceEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InstanceEntry {
    id: String,
    #[serde(default)]
    asset: Option<String>,
    position: [f32; 3],
    #[serde(default = "default_rotation")]
    rotation: [f32; 4],
    #[serde(default = "default_scale")]
    scale: [f32; 3],
}

fn inspect_instance_list(path: &Path) -> Result<InstanceListInspection, InspectError> {
    let bytes = fs::read(path).map_err(|source| InspectError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let source: InstanceListSource =
        serde_json::from_slice(&bytes).map_err(|error| InspectError::InvalidSource {
            path: path.to_path_buf(),
            reason: format!("instance list JSON: {error}"),
        })?;

    let base_dir = path.parent().unwrap_or_else(|| Path::new(""));
    let mut missing = Vec::new();
    let mut asset_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut positions = Vec::with_capacity(source.instances.len());

    for (index, instance) in source.instances.iter().enumerate() {
        if instance.id.is_empty() {
            return Err(InspectError::InvalidSource {
                path: path.to_path_buf(),
                reason: format!("instance {index} has an empty id"),
            });
        }
        if !instance.position.iter().all(|v| v.is_finite())
            || !instance.rotation.iter().all(|v| v.is_finite())
            || !instance.scale.iter().all(|v| v.is_finite())
        {
            return Err(InspectError::InvalidSource {
                path: path.to_path_buf(),
                reason: format!("instance {index} has non-finite transform values"),
            });
        }
        positions.push(instance.position);
        if let Some(asset) = &instance.asset {
            *asset_counts.entry(asset.clone()).or_default() += 1;
            let rel = Path::new(asset);
            let outside = rel
                .components()
                .any(|component| !matches!(component, Component::Normal(_)));
            if outside || !base_dir.join(rel).is_file() {
                let entry = MissingInput {
                    kind: "asset".into(),
                    path: asset.clone(),
                };
                if !missing.contains(&entry) {
                    missing.push(entry);
                }
            }
        }
    }

    if !missing.is_empty() {
        return Err(InspectError::MissingInputs {
            path: path.to_path_buf(),
            missing,
        });
    }

    let extent = Bounds3::from_points(positions).map(|bounds| Extent3 {
        min: bounds.min,
        max: bounds.max,
        size: [
            bounds.max[0] - bounds.min[0],
            bounds.max[1] - bounds.min[1],
            bounds.max[2] - bounds.min[2],
        ],
    });

    let assets = asset_counts
        .into_iter()
        .map(|(asset, count)| InstanceAssetCount { asset, count })
        .collect();

    Ok(InstanceListInspection {
        version: source.version,
        instance_count: source.instances.len(),
        extent,
        assets,
    })
}

/// `path` from the root of the disk, without a step up in it: what a model names beside itself is
/// found by its words.
pub(crate) fn from_the_top(path: &Path) -> std::io::Result<PathBuf> {
    let whole = std::path::absolute(path)?;
    let steps_up = whole.components().any(|part| part == Component::ParentDir);
    if steps_up {
        crate::fs::canonicalize(whole)
    } else {
        Ok(whole)
    }
}

/// The `assets` folder of the game that `path` lies in.
pub(crate) fn game_assets(path: &Path) -> Option<&Path> {
    let mut above = path.ancestors().skip(1);
    above.find(|folder| {
        let game = folder.parent().filter(|_| folder.ends_with("assets"));
        game.is_some_and(|game| game.join("Cargo.toml").is_file())
    })
}

/// The folder that `path` and `files` are read from outside a game: the nearest `assets` over them,
/// or else the lowest folder that holds them all.
pub(crate) fn shared_folder(path: &Path, files: &[&PathBuf]) -> PathBuf {
    let mut folders = path
        .ancestors()
        .skip(1)
        .filter(|folder| files.iter().all(|file| file.starts_with(folder)));
    let lowest = folders.next().unwrap_or(Path::new(""));
    let assets = lowest.ancestors().find(|folder| folder.ends_with("assets"));
    assets.unwrap_or(lowest).to_owned()
}
