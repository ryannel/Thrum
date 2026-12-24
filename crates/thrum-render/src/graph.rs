//! Typed GPU pass declarations and preparation-time lifetime analysis.
//!
//! A prepared graph orders live passes by dependencies, then derives attachment
//! operations and transient lifetimes from that order. wgpu applies concrete
//! API transitions while encoding.
//! Exact-compatible, nonoverlapping transient texture lifetimes share a
//! physical allocation retained by the target until its GPU work completes.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

use crate::pass_key::PassKey;
use crate::timing::{GpuTimings, PassOwners, TimingCategory, TimingError};

/// A graph-local resource identity. Constructed only by its owning graph.
#[derive(Clone, Debug)]
pub struct ResourceId {
    index: usize,
    owner: Arc<()>,
}
impl PartialEq for ResourceId {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index && Arc::ptr_eq(&self.owner, &other.owner)
    }
}
impl Eq for ResourceId {}

mod native;
mod texture;
pub use texture::TextureKind;
pub(crate) use texture::validate_storage_textures;

/// Immutable physical properties required to reuse a transient allocation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ResourceDescriptor {
    /// A device-owned acceleration structure, with a single unit of validity.
    AccelerationStructure,
    /// A buffer, with ranges expressed in bytes.
    Buffer {
        /// Total byte capacity.
        bytes: u64,
        /// All permitted uses, including copy operations.
        usage: wgpu::BufferUsages,
    },
    /// A texture. Ranges flatten `(mip * layers + layer)`; one unit is
    /// a complete mip/layer. Depth/stencil aspects are conservatively unified.
    Texture {
        /// Physical kind; a volume's depth is not an array layer count.
        dimension: TextureKind,
        /// Base level extent.
        width: u32,
        /// Base level extent.
        height: u32,
        /// Array layers.
        layers: u32,
        /// Mip count.
        mips: u32,
        /// Sample count.
        samples: u32,
        /// Exact format; differently encoded formats cannot alias.
        format: wgpu::TextureFormat,
        /// All permitted uses.
        usage: wgpu::TextureUsages,
    },
}

impl ResourceDescriptor {
    /// Declare the graph resource that mirrors `texture`: always a 2D texture, with the texture's own extent,
    /// layers, mips, samples, format and usage. A cube or a volume is declared by hand.
    pub fn of_texture(texture: &wgpu::Texture) -> Self {
        Self::Texture {
            dimension: TextureKind::D2,
            width: texture.width(),
            height: texture.height(),
            layers: texture.depth_or_array_layers(),
            mips: texture.mip_level_count(),
            samples: texture.sample_count(),
            format: texture.format(),
            usage: texture.usage(),
        }
    }

    fn units(&self) -> u64 {
        match self {
            Self::AccelerationStructure => 1,
            Self::Buffer { bytes, .. } => *bytes,
            Self::Texture {
                layers,
                mips,
                width,
                height,
                samples,
                dimension,
                ..
            } => {
                if *width == 0
                    || *height == 0
                    || *mips == 0
                    || !matches!(samples, 1 | 2 | 4 | 8 | 16)
                    || *mips > 32 - (*width).max(*height).max(dimension.depth()).leading_zeros()
                    || (*samples != 1 && (*mips != 1 || *layers != 1))
                {
                    0
                } else {
                    u64::from(*layers) * u64::from(*mips)
                }
            }
        }
    }

    pub(crate) fn validate_access(
        &self,
        range: &Range<u64>,
        kind: AccessKind,
        view: Option<wgpu::TextureViewDimension>,
        pass: usize,
    ) -> Result<(), GraphError> {
        if range.start >= range.end || range.end > self.units() {
            return Err(GraphError::InvalidRange { pass });
        }
        texture::validate_access(self, range, kind, view, pass)?;
        if !self.supports(kind) {
            return Err(GraphError::UsageMismatch { pass });
        }
        Ok(())
    }

    fn supports(&self, kind: AccessKind) -> bool {
        match self {
            Self::AccelerationStructure => {
                matches!(kind, AccessKind::AccelerationBuild | AccessKind::RayQuery)
            }
            Self::Buffer { usage, .. } => match kind {
                AccessKind::CopyRead => usage.contains(wgpu::BufferUsages::COPY_SRC),
                AccessKind::CopyWrite => usage.contains(wgpu::BufferUsages::COPY_DST),
                AccessKind::StorageRead
                | AccessKind::StorageWrite
                | AccessKind::StorageReadWrite => usage.contains(wgpu::BufferUsages::STORAGE),
                AccessKind::UniformRead => usage.contains(wgpu::BufferUsages::UNIFORM),
                AccessKind::VertexRead => usage.contains(wgpu::BufferUsages::VERTEX),
                AccessKind::IndexRead => usage.contains(wgpu::BufferUsages::INDEX),
                AccessKind::IndirectRead => usage.contains(wgpu::BufferUsages::INDIRECT),
                AccessKind::AccelerationInput => usage.contains(wgpu::BufferUsages::BLAS_INPUT),
                _ => false,
            },
            Self::Texture { usage, format, .. } => match kind {
                AccessKind::CopyRead => usage.contains(wgpu::TextureUsages::COPY_SRC),
                AccessKind::CopyWrite => usage.contains(wgpu::TextureUsages::COPY_DST),
                AccessKind::SampledRead => usage.contains(wgpu::TextureUsages::TEXTURE_BINDING),
                AccessKind::StorageRead
                | AccessKind::StorageWrite
                | AccessKind::StorageReadWrite => {
                    usage.contains(wgpu::TextureUsages::STORAGE_BINDING)
                }
                AccessKind::AttachmentClear | AccessKind::AttachmentLoad => {
                    usage.contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
                }
                AccessKind::DepthAttachmentRead => {
                    format.has_depth_aspect()
                        && usage.contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
                }
                _ => false,
            },
        }
    }
}

/// Lifetime authority. Persistent resources never enter the transient alias pool.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResourceScope {
    /// Uninitialized allocation local to this graph execution.
    Transient,
    /// An external owner retains lifetime beyond this graph.
    Imported {
        /// Whether all declared units are initialized on entry.
        initialized: bool,
    },
    /// A named persistent owner and invalidation epoch.
    Persistent {
        /// Stable owner identity.
        owner: u64,
        /// Content/history epoch; pass removal cannot release the owner.
        epoch: u64,
        /// Whether all units contain valid data for this epoch.
        initialized: bool,
    },
    /// One side of a retained history pair. The executor binds the last
    /// submitted side for reads and the alternate side for publication.
    History {
        /// Stable owner identity for the pair.
        owner: u64,
        /// Invalidation epoch shared by both sides.
        epoch: u64,
        /// Whether the physical side has defined contents on entry.
        initialized: bool,
    },
}

/// Declared GPU usage. Attachment load both reads and writes its subresource.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AccessKind {
    /// Vertex or index input to an acceleration structure build.
    AccelerationInput,
    /// Acceleration structure produced by a build.
    AccelerationBuild,
    /// Read of a completed acceleration structure by a shader.
    RayQuery,
    /// Copy source.
    CopyRead,
    /// Copy destination, defining the full selected range.
    CopyWrite,
    /// Sampled texture.
    SampledRead,
    /// Read-only storage.
    StorageRead,
    /// Storage write, defining the full selected range.
    StorageWrite,
    /// Storage operation consuming and replacing the range.
    StorageReadWrite,
    /// Uniform buffer.
    UniformRead,
    /// Vertex stream.
    VertexRead,
    /// Index stream.
    IndexRead,
    /// Indirect draw/dispatch arguments.
    IndirectRead,
    /// Attachment clear followed by writes.
    AttachmentClear,
    /// Attachment load followed by writes.
    AttachmentLoad,
    /// Depth testing against an attachment without writing it.
    DepthAttachmentRead,
}
impl AccessKind {
    fn writes(self) -> bool {
        matches!(
            self,
            Self::CopyWrite
                | Self::AccelerationBuild
                | Self::StorageWrite
                | Self::StorageReadWrite
                | Self::AttachmentClear
                | Self::AttachmentLoad
        )
    }
    fn reads(self) -> bool {
        !matches!(
            self,
            Self::CopyWrite | Self::StorageWrite | Self::AttachmentClear | Self::AccelerationBuild
        )
    }
    fn compatible_buffer_usage(self, other: Self) -> bool {
        // wgpu tracks pass usage for the whole buffer. Read-only usages may
        // combine, but an exclusive write usage cannot combine with another
        // usage even when the declared byte ranges are disjoint. Both storage
        // write declarations map to wgpu's STORAGE_READ_WRITE usage.
        (!self.writes() && !other.writes())
            || self == other
            || matches!(
                (self, other),
                (Self::StorageWrite, Self::StorageReadWrite)
                    | (Self::StorageReadWrite, Self::StorageWrite)
            )
    }
}

/// One initialized range contract. A write must define every selected unit;
/// partial buffer updates must declare only their actually written byte range.
#[derive(Clone, Debug)]
pub struct Access {
    /// Explicit texture binding view. `None` uses the descriptor's natural view
    /// dimension (cube for cubes); a storage range may then cover successive
    /// single-mip views reused in one binding slot, as in a depth-pyramid pass.
    /// `Some` describes one view. Cube storage must select `D2Array` explicitly.
    /// Ignored for copies; buffers must leave this unset.
    pub view: Option<wgpu::TextureViewDimension>,
    /// Resource from the same graph.
    pub resource: ResourceId,
    /// Half-open bytes or flattened mip/layers.
    pub range: Range<u64>,
    /// Usage.
    pub kind: AccessKind,
    /// Retain a published attachment on an external pass; otherwise attachment
    /// store is derived from later readers and persistent/history scope.
    pub store: bool,
}

impl Access {
    /// Declare a full write or retained read using the resource's natural view.
    /// Set `view` explicitly for cube face writes and `store` for publication rules.
    #[must_use]
    pub fn new(resource: ResourceId, range: Range<u64>, kind: AccessKind) -> Self {
        Self {
            resource,
            range,
            kind,
            store: true,
            view: None,
        }
    }
}

/// Device-local prepared pipeline identity. The producer's revision is explicit.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct PipelineKey {
    /// Device generation, invalidated by device loss.
    pub device_generation: u64,
    /// Producer/content revision (synthetic fixture revision for M1).
    pub revision: u64,
    /// Finite role identity within that producer's closure.
    pub role: u32,
}

/// Pass ownership is distinct from a quality/profile identifier.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PassScope {
    /// Scene-wide work shared by views.
    Shared,
    /// Work for one stable view identity.
    View(u64),
}

/// Encoder family selected from a closed pass's declared accesses.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PassKind {
    Render,
    Compute,
    Copy,
    Native,
    AccelerationBuild,
}

fn pass_kind(pass: &Pass) -> Option<PassKind> {
    if pass
        .accesses
        .iter()
        .any(|access| access.kind == AccessKind::AccelerationBuild)
    {
        return (pass.pipeline.is_none()
            && pass.accesses.iter().all(|access| {
                matches!(
                    access.kind,
                    AccessKind::AccelerationBuild | AccessKind::AccelerationInput
                )
            }))
        .then_some(PassKind::AccelerationBuild);
    }
    let attachment = pass.accesses.iter().any(|access| {
        matches!(
            access.kind,
            AccessKind::AttachmentClear
                | AccessKind::AttachmentLoad
                | AccessKind::DepthAttachmentRead
        )
    });
    let copy = pass
        .accesses
        .iter()
        .any(|access| matches!(access.kind, AccessKind::CopyRead | AccessKind::CopyWrite));
    if attachment && !copy {
        return Some(PassKind::Render);
    }
    if pass.pipeline.is_some() && !attachment && !copy {
        return Some(PassKind::Compute);
    }
    (pass.pipeline.is_none()
        && !pass.accesses.is_empty()
        && pass
            .accesses
            .iter()
            .all(|access| matches!(access.kind, AccessKind::CopyRead | AccessKind::CopyWrite)))
    .then_some(PassKind::Copy)
}

/// A pass declaration. Insertion order breaks ties between independent work;
/// `external_side_effect` retains presentation and readback outputs.
#[derive(Clone, Debug)]
pub struct Pass {
    /// Diagnostic name.
    pub name: String,
    /// The timing bucket this pass's GPU time lands in.
    pub timing: TimingCategory,
    /// View or shared ownership.
    pub scope: PassScope,
    /// Required prepared pipeline; copies need none.
    pub pipeline: Option<PipelineKey>,
    /// Exact resource accesses.
    pub accesses: Vec<Access>,
    /// Presentation, readback or another externally observed effect.
    pub external_side_effect: bool,
}

/// A renderer pass declaration whose name and timing bucket come from its
/// [`PassKey`]; see [`FrameGraph::declare`].
#[derive(Clone, Debug)]
pub(crate) struct PassBody {
    /// View or shared ownership.
    pub(crate) scope: PassScope,
    /// Required prepared pipeline; copies need none.
    pub(crate) pipeline: Option<PipelineKey>,
    /// Exact resource accesses.
    pub(crate) accesses: Vec<Access>,
    /// Presentation, readback or another externally observed effect.
    pub(crate) external_side_effect: bool,
}

impl PassBody {
    fn into_pass(self, name: String, timing: TimingCategory) -> Pass {
        Pass {
            name,
            timing,
            scope: self.scope,
            pipeline: self.pipeline,
            accesses: self.accesses,
            external_side_effect: self.external_side_effect,
        }
    }
}

#[derive(Clone, Debug)]
struct Resource {
    descriptor: ResourceDescriptor,
    scope: ResourceScope,
}

struct PassSchedule {
    order: Vec<usize>,
    edges: BTreeSet<(usize, usize)>,
}

/// The accesses of a list of passes by the resource they name, each with its pass's place in the list. A graph of a
/// hundred passes declares a thousand accesses and two or three to a resource, so nothing here compares them all.
struct ResourceUses<'a>(Vec<Vec<(usize, &'a Access)>>);

impl<'a> ResourceUses<'a> {
    /// `passes` in the order their places count. An access that names no resource of the graph is left out.
    fn new(resources: usize, passes: impl Iterator<Item = &'a Pass>) -> Self {
        let mut uses = vec![Vec::new(); resources];
        for (place, pass) in passes.enumerate() {
            for access in &pass.accesses {
                if let Some(uses) = uses.get_mut(access.resource.index) {
                    uses.push((place, access));
                }
            }
        }
        Self(uses)
    }

    fn of(&self, resource: usize) -> &[(usize, &'a Access)] {
        self.0.get(resource).map_or(&[], Vec::as_slice)
    }

    fn after(&self, resource: usize, place: usize) -> &[(usize, &'a Access)] {
        let uses = self.of(resource);
        &uses[uses.partition_point(|&(at, _)| at <= place)..]
    }
}

/// The part of `range` of a resource that `reader` takes from `writer`.
struct SelectedRead {
    reader: usize,
    writer: usize,
    range: Range<u64>,
}

/// Preparation-time graph; compile once per structure/generation change and
/// retain the plan across frames with the same resource and pipeline closure.
#[derive(Default)]
pub struct FrameGraph {
    async_eligible: BTreeSet<usize>,
    resources: Vec<Resource>,
    passes: Vec<Pass>,
    // The renderer's key for each declared pass; `None` for a pass declared
    // without one through `pass`.
    keys: Vec<Option<PassKey>>,
    native_passes: BTreeSet<usize>,
    explicit_dependencies: Vec<(usize, usize)>,
    resource_producers: BTreeMap<(usize, usize), usize>,
    owner: Arc<()>,
}

/// Why a declaration cannot execute safely.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GraphError {
    /// Native writes require preinitialized, externally retained resources and
    /// cannot declare render-attachment operations.
    NativeResource {
        /// Offending native pass.
        pass: usize,
    },
    /// A native segment must never access the platform surface.
    NativeSurface {
        /// Offending native pass.
        pass: usize,
    },
    /// A volume has array layers or multisampling.
    InvalidVolume,
    /// A cube must have six square, single-sampled faces.
    InvalidCube,
    /// Binding view is incompatible with the resource or selected range.
    InvalidTextureView {
        /// Offending pass.
        pass: usize,
    },
    /// Storage bindings cannot select a cube view.
    CubeStorageView {
        /// Offending pass.
        pass: usize,
    },
    /// Volume textures cannot be render attachments.
    VolumeAttachment {
        /// Offending pass.
        pass: usize,
    },
    /// Texture extent exceeds the generation's enabled limits.
    TextureExtentLimit,
    /// Format does not permit the requested storage access on this generation.
    StorageFormat {
        /// Offending pass.
        pass: usize,
    },
    /// A pass exceeds the generation's storage-texture binding limit.
    StorageTextureLimit {
        /// Offending pass.
        pass: usize,
    },
    /// A declared acquisition phase disagrees with surface dependencies.
    SurfacePhase,
    /// A zero extent/capacity or invalid texture descriptor.
    EmptyResource,
    /// A retained identity names more than one independent resource.
    DuplicatePersistentOwner {
        /// Conflicting stable owner identity.
        owner: u64,
    },
    /// Missing/empty/out-of-bounds resource range.
    InvalidRange {
        /// Offending pass.
        pass: usize,
    },
    /// Descriptor flags do not authorize this access.
    UsageMismatch {
        /// Offending pass.
        pass: usize,
    },
    /// A same-pass pair has overlapping writes, or incompatible whole-buffer
    /// usages even when its byte ranges are disjoint. Use separate passes for
    /// incompatible usages; merge an overlapping storage read/write declaration.
    ConflictingPassAccess {
        /// Offending pass.
        pass: usize,
    },
    /// Read/load consumes undefined or discarded contents.
    UninitializedRead {
        /// Offending pass.
        pass: usize,
        /// Resource being read.
        resource: ResourceId,
    },
    /// Required tuple is absent or belongs to an old device generation.
    PipelineNotReady {
        /// Offending pass.
        pass: usize,
    },
    /// An explicit dependency names a missing pass or points to itself.
    InvalidDependency,
    /// Overlapping writes leave a read's producer unspecified.
    AmbiguousProducer {
        /// Reading pass.
        pass: usize,
        /// Resource with multiple possible producers.
        resource: ResourceId,
    },
    /// Live pass dependencies form a cycle.
    DependencyCycle,
    /// A recorder names a pass that was removed or does not exist.
    UnknownRecorder {
        /// Offending declaration index.
        pass: usize,
    },
    /// More than one recorder was bound to the same live pass.
    DuplicateRecorder {
        /// Offending declaration index.
        pass: usize,
    },
    /// A live pass has no record closure.
    MissingRecorder {
        /// Offending declaration index.
        pass: usize,
    },
    /// A recorder's encoder family disagrees with the declared accesses.
    RecorderKindMismatch {
        /// Offending declaration index.
        pass: usize,
    },
}

impl std::fmt::Display for GraphError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NativeResource { pass } => write!(
                f,
                "Native pass {pass} requires retained resources and cannot use render attachments"
            ),
            Self::NativeSurface { pass } => {
                write!(f, "Native pass {pass} cannot access a platform surface")
            }
            Self::InvalidVolume => {
                f.write_str("Volume texture cannot have array layers or multisampling")
            }
            Self::InvalidCube => {
                f.write_str("Cube texture requires six square single-sampled faces")
            }
            Self::InvalidTextureView { pass } => {
                write!(f, "Pass {pass} uses an incompatible texture view")
            }
            Self::CubeStorageView { pass } => write!(f, "Pass {pass} uses a cube view for storage"),
            Self::VolumeAttachment { pass } => {
                write!(f, "Pass {pass} uses a volume texture as an attachment")
            }
            Self::TextureExtentLimit => f.write_str("Texture extent exceeds device limits"),
            Self::StorageFormat { pass } => write!(
                f,
                "Pass {pass} uses a format that does not support the requested storage access"
            ),
            Self::StorageTextureLimit { pass } => {
                write!(f, "Pass {pass} exceeds the storage-texture binding limit")
            }
            Self::SurfacePhase => {
                f.write_str("Acquisition phase conflicts with surface dependencies")
            }
            Self::EmptyResource => f.write_str("Resource descriptor has an empty or invalid range"),
            Self::DuplicatePersistentOwner { owner } => {
                write!(f, "Persistent owner {owner} names multiple resources")
            }
            Self::InvalidRange { pass } => write!(
                f,
                "Pass {pass} uses a missing, empty or out-of-bounds resource range"
            ),
            Self::UsageMismatch { pass } => write!(
                f,
                "Resource usage does not permit the access in pass {pass}"
            ),
            Self::ConflictingPassAccess { pass } => {
                write!(f, "Pass {pass} declares conflicting resource accesses")
            }
            Self::UninitializedRead { pass, resource } => write!(
                f,
                "Pass {pass} reads undefined or discarded resource {resource:?}"
            ),
            Self::PipelineNotReady { pass } => {
                write!(f, "Pass {pass} requires a missing or retired pipeline")
            }
            Self::InvalidDependency => {
                f.write_str("Explicit dependency points to a missing pass or to itself")
            }
            Self::AmbiguousProducer { pass, resource } => write!(
                f,
                "Pass {pass} does not select a producer for resource {resource:?}"
            ),
            Self::DependencyCycle => f.write_str("Live pass dependencies form a cycle"),
            Self::UnknownRecorder { pass } => {
                write!(f, "Recorder refers to missing or removed pass {pass}")
            }
            Self::DuplicateRecorder { pass } => write!(f, "Pass {pass} has more than one recorder"),
            Self::MissingRecorder { pass } => write!(f, "Pass {pass} has no recorder"),
            Self::RecorderKindMismatch { pass } => write!(
                f,
                "Recorder for pass {pass} cannot encode its declared accesses"
            ),
        }
    }
}

impl std::error::Error for GraphError {}

/// A dependency with an overlapping write. These are API-independent reasons
/// for ordering, not additional explicit wgpu barriers.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Hazard {
    /// Earlier pass index.
    pub before: usize,
    /// Later pass index.
    pub after: usize,
    /// Shared physical resource identity.
    pub resource: ResourceId,
    /// Precisely intersecting range.
    pub range: Range<u64>,
}

/// Resource's first and last pass, and a compatible logical allocation slot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Lifetime {
    /// Graph resource.
    pub resource: ResourceId,
    /// First pass using it.
    pub first: usize,
    /// Last pass using it. Retirement also waits for GPU completion.
    pub last: usize,
    /// A reusable slot for transient resources only.
    pub transient_slot: Option<usize>,
}

/// Validated execution order, hazards and logical allocation plan.
#[derive(Clone, Debug)]
pub struct CompiledGraph {
    /// Compute-only passes admitted for a future second queue. Execution is unchanged.
    pub async_eligible: Vec<String>,
    pub(crate) pre_acquire_passes: Option<usize>,
    surface_resource: Option<ResourceId>,
    /// Device generation used to validate the closure. Recompile after loss.
    pub device_generation: u64,
    /// Unique live pass dependencies, using declaration indices.
    pub dependencies: Vec<(usize, usize)>,
    /// Detailed overlapping-use reasons.
    pub hazards: Vec<Hazard>,
    /// Used resources only; unused declarations require no allocation.
    pub lifetimes: Vec<Lifetime>,
    /// Number of transient slots after exact-descriptor reuse.
    pub transient_slots: usize,
    /// Per-live-texture storage decision derived from this variant's live uses.
    pub attachment_storage: Vec<AttachmentStorage>,
    /// Declaration indices in actual execution order.
    pub pass_order: Vec<usize>,
    /// Passes removed because no output consumes them.
    pub culled_passes: usize,
    pipeline_pass_count: usize,
    pre_acquire_pipeline_pass_count: Option<usize>,
    passes: Vec<CompiledPass>,
    resources: Vec<Resource>,
    owner: Arc<()>,
}

/// Preparation-time eligibility for one texture in a compiled variant.
#[derive(Clone, Debug)]
pub struct AttachmentStorage {
    /// Graph-local texture identity.
    pub resource: ResourceId,
    /// `eligible` means clear/discard in one render pass with no future input.
    pub reason: &'static str,
}

/// One closed pass handed to an encoder callback in compiled order.
#[derive(Clone, Debug)]
pub(crate) struct CompiledPass {
    /// Declared reads retained for prepared input correspondence checks.
    pub(crate) reads: Vec<Access>,
    /// Stable diagnostic label chosen at graph closure.
    pub(crate) name: Arc<str>,
    /// The declared timing bucket.
    pub(crate) timing: TimingCategory,
    /// The renderer's key, which selects the recorder; absent for a pass
    /// declared without one.
    pub(crate) key: Option<PassKey>,
    /// Pipeline identity checked during closure; copy passes have none.
    pub(crate) pipeline: Option<PipelineKey>,
    pub(crate) kind: Option<PassKind>,
    attachments: Vec<CompiledAttachment>,
}

#[derive(Clone, Debug)]
struct CompiledAttachment {
    resource: ResourceId,
    range: Range<u64>,
    load: bool,
    store: bool,
    depth_read_only: bool,
}

pub(crate) struct GraphColorAttachment<'a> {
    pub(crate) resource: &'a ResourceId,
    pub(crate) range: Range<u64>,
    pub(crate) view: &'a wgpu::TextureView,
    pub(crate) clear: wgpu::Color,
}

pub(crate) struct GraphDepthAttachment<'a> {
    pub(crate) resource: &'a ResourceId,
    pub(crate) range: Range<u64>,
    pub(crate) view: &'a wgpu::TextureView,
    pub(crate) clear: f32,
    /// This recording draws all of a range that the graph loads, so it clears it instead.
    pub(crate) renewed: bool,
}

impl CompiledPass {
    /// Open a declared compute pass with the graph's automatic timestamps.
    pub(crate) fn begin_compute<'a>(
        &self,
        encoder: &'a mut wgpu::CommandEncoder,
        generation: u64,
        timings: Option<&mut GpuTimings>,
    ) -> Result<Option<wgpu::ComputePass<'a>>, TimingError> {
        if !self.attachments.is_empty() || self.pipeline.is_none() {
            return Ok(None);
        }
        let timestamp_writes = timings
            .map(|timings| {
                timings
                    .reserve_compiled_pass(generation, &self.name, self.timing, self.key, None)
                    .map(|writes| {
                        writes.map(|(query_set, index)| wgpu::ComputePassTimestampWrites {
                            query_set,
                            beginning_of_pass_write_index: Some(index * 2),
                            end_of_pass_write_index: Some(index * 2 + 1),
                        })
                    })
            })
            .transpose()?
            .flatten();
        Ok(Some(encoder.begin_compute_pass(
            &wgpu::ComputePassDescriptor {
                label: Some(&self.name),
                timestamp_writes,
            },
        )))
    }

    /// The executor, not a recorder, owns attachment load and store decisions.
    pub(crate) fn attachment_ops<T>(
        &self,
        resource: &ResourceId,
        range: Range<u64>,
        clear: T,
    ) -> Option<wgpu::Operations<T>> {
        self.attachments
            .iter()
            .find(|attachment| {
                !attachment.depth_read_only
                    && attachment.resource == *resource
                    && attachment.range == range
            })
            .map(|attachment| wgpu::Operations {
                load: if attachment.load {
                    wgpu::LoadOp::Load
                } else {
                    wgpu::LoadOp::Clear(clear)
                },
                store: if attachment.store {
                    wgpu::StoreOp::Store
                } else {
                    wgpu::StoreOp::Discard
                },
            })
    }

    /// Open the declared render attachments without allocating on the frame path.
    /// Recorders receive a pass and cannot substitute load/store operations.
    pub(crate) fn begin_render<'a, const N: usize>(
        &self,
        encoder: &'a mut wgpu::CommandEncoder,
        color: [Option<GraphColorAttachment<'_>>; N],
        depth: Option<GraphDepthAttachment<'_>>,
        generation: u64,
        timings: Option<&mut GpuTimings>,
    ) -> Result<Option<wgpu::RenderPass<'a>>, TimingError> {
        self.begin_render_with_owners(encoder, color, depth, generation, timings, None)
    }

    /// As [`Self::begin_render`], naming the systems that record this frame's work in the pass.
    /// `None` leaves them to the pass's key and the scene the batch times.
    pub(crate) fn begin_render_with_owners<'a, const N: usize>(
        &self,
        encoder: &'a mut wgpu::CommandEncoder,
        color: [Option<GraphColorAttachment<'_>>; N],
        depth: Option<GraphDepthAttachment<'_>>,
        generation: u64,
        timings: Option<&mut GpuTimings>,
        owners: Option<&PassOwners>,
    ) -> Result<Option<wgpu::RenderPass<'a>>, TimingError> {
        let color_count = color
            .iter()
            .filter(|attachment| attachment.is_some())
            .count();
        if color_count == 0 && depth.is_none()
            || self.attachments.len() != color_count + usize::from(depth.is_some())
        {
            return Ok(None);
        }
        let colors = color.map(|attachment| {
            attachment.and_then(|attachment| {
                let ops =
                    self.attachment_ops(attachment.resource, attachment.range, attachment.clear)?;
                Some(wgpu::RenderPassColorAttachment {
                    view: attachment.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops,
                })
            })
        });
        if colors
            .iter()
            .filter(|attachment| attachment.is_some())
            .count()
            != color_count
        {
            return Ok(None);
        }
        let depth = match depth {
            Some(attachment) => {
                let read_only = self.attachments.iter().any(|entry| {
                    entry.depth_read_only
                        && entry.resource == *attachment.resource
                        && entry.range == attachment.range
                });
                let depth_ops = if read_only {
                    None
                } else {
                    let Some(mut ops) = self.attachment_ops(
                        attachment.resource,
                        attachment.range,
                        attachment.clear,
                    ) else {
                        return Ok(None);
                    };
                    if attachment.renewed {
                        ops.load = wgpu::LoadOp::Clear(attachment.clear);
                    }
                    Some(ops)
                };
                Some(wgpu::RenderPassDepthStencilAttachment {
                    view: attachment.view,
                    depth_ops,
                    stencil_ops: None,
                })
            }
            None => None,
        };
        let color_attachments = &colors[..];
        let timestamp_writes = timings
            .map(|timings| {
                timings
                    .reserve_compiled_pass(generation, &self.name, self.timing, self.key, owners)
                    .map(|writes| {
                        writes.map(|(query_set, index)| wgpu::RenderPassTimestampWrites {
                            query_set,
                            beginning_of_pass_write_index: Some(index * 2),
                            end_of_pass_write_index: Some(index * 2 + 1),
                        })
                    })
            })
            .transpose()?
            .flatten();
        Ok(Some(encoder.begin_render_pass(
            &wgpu::RenderPassDescriptor {
                label: Some(&self.name),
                color_attachments,
                depth_stencil_attachment: depth,
                timestamp_writes,
                ..Default::default()
            },
        )))
    }
}

/// Textures allocated once for the compiled graph's exact transient slots.
/// The target retains this lease across its frames and GPU submissions.
pub struct GraphTextures {
    owner: Arc<()>,
    slots: Vec<Option<wgpu::Texture>>,
    resource_slots: Vec<Option<usize>>,
}

impl GraphTextures {
    /// Transfer allocation lookup when every live transient keeps its descriptor
    /// and backing slot. A culled pass can leave a prepared texture idle for a
    /// later surface variant.
    pub(crate) fn rebind(
        &mut self,
        old: &CompiledGraph,
        new: &CompiledGraph,
    ) -> Result<(), GraphError> {
        for life in &new.lifetimes {
            if let Some(slot) = life.transient_slot {
                let index = life.resource.index;
                if old
                    .resources
                    .get(index)
                    .is_none_or(|r| r.descriptor != new.resources[index].descriptor)
                    || old.memoryless_eligible(&ResourceId {
                        index,
                        owner: Arc::clone(&old.owner),
                    }) != new.memoryless_eligible(&life.resource)
                    || self.resource_slots.get(index) != Some(&Some(slot))
                {
                    return Err(GraphError::SurfacePhase);
                }
            }
        }
        self.owner = Arc::clone(&new.owner);
        self.resource_slots.resize(new.resources.len(), None);
        Ok(())
    }
    /// Allocate the compiled transient texture slots once during preparation.
    #[must_use]
    pub fn new(
        device: &wgpu::Device,
        graph: &CompiledGraph,
        recipe: crate::capabilities::Recipe,
    ) -> Self {
        Self::with_srgb_view(device, graph, recipe, None)
    }

    pub(crate) fn with_srgb_view(
        device: &wgpu::Device,
        graph: &CompiledGraph,
        recipe: crate::capabilities::Recipe,
        srgb: Option<&ResourceId>,
    ) -> Self {
        Self::with_options(device, graph, recipe, srgb, None, None)
    }

    pub(crate) fn with_options(
        device: &wgpu::Device,
        graph: &CompiledGraph,
        recipe: crate::capabilities::Recipe,
        srgb: Option<&ResourceId>,
        copyable_stored_depth: Option<&ResourceId>,
        stored_reactive: Option<&ResourceId>,
    ) -> Self {
        let slot_of = |resource: Option<&ResourceId>| {
            resource.and_then(|resource| {
                graph
                    .lifetimes
                    .iter()
                    .find(|life| life.resource == *resource)?
                    .transient_slot
            })
        };
        let srgb_slot = slot_of(srgb);
        let depth_copy_slot = slot_of(copyable_stored_depth);
        let reactive_stored_slot = slot_of(stored_reactive);
        let mut slots: Vec<Option<wgpu::Texture>> =
            (0..graph.transient_slots).map(|_| None).collect();
        let mut resource_slots = vec![None; graph.resources.len()];
        for lifetime in &graph.lifetimes {
            let Some(slot) = lifetime.transient_slot else {
                continue;
            };
            resource_slots[lifetime.resource.index] = Some(slot);
            let ResourceDescriptor::Texture {
                dimension,
                width,
                height,
                layers,
                mips,
                samples,
                format,
                usage,
            } = graph.resources[lifetime.resource.index].descriptor
            else {
                continue;
            };
            if slots[slot].is_none() {
                let forced_stored_copy = depth_copy_slot == Some(slot);
                let forced_stored = forced_stored_copy || reactive_stored_slot == Some(slot);
                // Every resource sharing this allocation must admit transient storage.
                let memoryless = !forced_stored
                    && recipe == crate::capabilities::Recipe::AppleTile
                    && graph
                        .lifetimes
                        .iter()
                        .filter(|life| life.transient_slot == Some(slot))
                        .all(|life| graph.memoryless_eligible(&life.resource));
                let usage = if memoryless {
                    wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TRANSIENT_ATTACHMENT
                } else if forced_stored_copy {
                    usage | wgpu::TextureUsages::COPY_SRC
                } else {
                    usage
                };
                slots[slot] = Some(device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("thrum graph transient"),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: if dimension == TextureKind::D2
                            || dimension == TextureKind::Cube
                        {
                            layers
                        } else {
                            dimension.depth()
                        },
                    },
                    mip_level_count: mips,
                    sample_count: samples,
                    dimension: dimension.physical(),
                    format,
                    usage,
                    view_formats: if srgb_slot == Some(slot) {
                        &[wgpu::TextureFormat::Rgba8UnormSrgb]
                    } else {
                        &[]
                    },
                }));
            }
        }
        Self {
            owner: Arc::clone(&graph.owner),
            slots,
            resource_slots,
        }
    }

    /// Every texture allocated here, once each.
    pub(crate) fn allocated(&self) -> impl Iterator<Item = &wgpu::Texture> {
        self.slots.iter().flatten()
    }

    /// Count unique allocated textures and their unpadded texel storage.
    pub(crate) fn allocation(&self) -> (u32, u64) {
        let mut count = 0;
        let mut bytes = 0;
        for texture in self.slots.iter().flatten() {
            count += 1;
            let (bw, bh) = texture.format().block_dimensions();
            let block_bytes = u64::from(texture.format().block_copy_size(None).unwrap_or(0));
            for mip in 0..texture.mip_level_count() {
                bytes += u64::from((texture.width() >> mip).max(1).div_ceil(bw))
                    * u64::from((texture.height() >> mip).max(1).div_ceil(bh))
                    * u64::from(if texture.dimension() == wgpu::TextureDimension::D3 {
                        (texture.depth_or_array_layers() >> mip).max(1)
                    } else {
                        texture.depth_or_array_layers()
                    })
                    * u64::from(texture.sample_count())
                    * block_bytes;
            }
        }
        (count, bytes)
    }

    /// Resolve a transient texture; foreign identities and non-transients return `None`.
    #[must_use]
    pub fn texture(&self, resource: &ResourceId) -> Option<&wgpu::Texture> {
        if !Arc::ptr_eq(&self.owner, &resource.owner) {
            return None;
        }
        self.resource_slots
            .get(resource.index)
            .and_then(|slot| slot.and_then(|index| self.slots[index].as_ref()))
    }
}

impl CompiledGraph {
    /// Logical load and store bytes for each pass's declared attachments.
    ///
    /// This counts complete declared subresources once per operation. It does not
    /// estimate raster coverage, shader access, compression or device-memory traffic.
    /// An unknown format's contribution is reported as `None`.
    pub fn declared_attachment_bytes(
        &self,
    ) -> impl Iterator<Item = (&str, Option<u64>, Option<u64>)> {
        self.passes
            .iter()
            .filter(|pass| !pass.attachments.is_empty())
            .map(|pass| {
                let bytes = |attachment: &CompiledAttachment| {
                    let ResourceDescriptor::Texture {
                        width,
                        height,
                        layers,
                        samples,
                        format,
                        ..
                    } = self.resources[attachment.resource.index].descriptor
                    else {
                        return None;
                    };
                    let (block_width, block_height) = format.block_dimensions();
                    let block_bytes = u64::from(format.block_copy_size(None)?);
                    Some(
                        attachment
                            .range
                            .clone()
                            .map(|unit| {
                                let mip =
                                    u32::try_from(unit / u64::from(layers)).unwrap_or(u32::MAX);
                                u64::from((width >> mip).max(1).div_ceil(block_width))
                                    * u64::from((height >> mip).max(1).div_ceil(block_height))
                                    * u64::from(samples)
                                    * block_bytes
                            })
                            .sum::<u64>(),
                    )
                };
                let loads = pass
                    .attachments
                    .iter()
                    .filter(|attachment| attachment.load)
                    .map(bytes)
                    .sum();
                let stores = pass
                    .attachments
                    .iter()
                    .filter(|attachment| attachment.store)
                    .map(bytes)
                    .sum();
                (pass.name.as_ref(), loads, stores)
            })
    }

    pub(crate) fn surface_resource(&self) -> Option<ResourceId> {
        self.surface_resource.clone()
    }
    /// Whether this exact variant can discard a render-only texture.
    #[must_use]
    pub fn memoryless_eligible(&self, resource: &ResourceId) -> bool {
        self.attachment_storage
            .iter()
            .any(|item| item.resource == *resource && item.reason == "eligible")
    }

    /// Visit live passes and their stable declaration identities in execution order.
    pub(crate) fn pass_bindings(&self) -> impl Iterator<Item = (usize, &CompiledPass)> {
        self.pass_order.iter().copied().zip(&self.passes)
    }

    /// The descriptor `resource` was declared with in this graph.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn resource_descriptor(&self, resource: &ResourceId) -> Option<&ResourceDescriptor> {
        self.resources
            .get(resource.index)
            .filter(|_| Arc::ptr_eq(&resource.owner, &self.owner))
            .map(|declared| &declared.descriptor)
    }

    /// The scope `resource` was declared with in this graph.
    pub(crate) fn resource_scope(&self, resource: &ResourceId) -> Option<ResourceScope> {
        self.resources
            .get(resource.index)
            .filter(|_| Arc::ptr_eq(&resource.owner, &self.owner))
            .map(|declared| declared.scope)
    }

    /// Transient textures first used by matching live passes, with their allocation
    /// slot and descriptor. Separate lifetimes can refer to a shared slot.
    pub fn transient_textures_first_used_by(
        &self,
        matches: impl Fn(&str) -> bool,
    ) -> impl Iterator<Item = (usize, &ResourceDescriptor)> {
        self.lifetimes.iter().filter_map(move |life| {
            let slot = life.transient_slot?;
            let pass = &self.passes[life.first];
            let descriptor = &self.resources[life.resource.index].descriptor;
            (matches(&pass.name) && matches!(descriptor, ResourceDescriptor::Texture { .. }))
                .then_some((slot, descriptor))
        })
    }

    /// Live diagnostic pass names in execution order.
    pub fn pass_names(&self) -> impl Iterator<Item = &str> {
        self.passes.iter().map(|pass| pass.name.as_ref())
    }

    /// Live passes' names and declared timing buckets in execution order.
    pub fn pass_timings(&self) -> impl Iterator<Item = (&str, TimingCategory)> {
        self.passes
            .iter()
            .map(|pass| (pass.name.as_ref(), pass.timing))
    }

    /// Number of render or compute pipelines requiring timestamp slots.
    pub(crate) fn pipeline_pass_count(&self) -> usize {
        self.pipeline_pass_count
    }

    pub(crate) fn pipeline_pass_count_before_acquire(&self) -> usize {
        self.pre_acquire_pipeline_pass_count
            .unwrap_or_else(|| self.pipeline_pass_count())
    }
}

impl FrameGraph {
    pub(crate) fn mark_async_eligible(&mut self, pass: usize) {
        self.async_eligible.insert(pass);
    }
    pub(crate) fn compile_surface_variant(
        &mut self,
        readback: Option<(PassKey, PassBody)>,
        generation: u64,
        prepared: &BTreeSet<PipelineKey>,
        producer: Option<usize>,
        surface: Option<(ResourceId, PassBody)>,
    ) -> Result<CompiledGraph, GraphError> {
        let pass_count = self.passes.len();
        let dependency_count = self.explicit_dependencies.len();
        let result = (|| {
            if let Some((key, readback)) = readback {
                let terminal = self.declare(key, readback);
                if let Some(producer) = producer {
                    self.dependency(producer, terminal)?;
                    let shared_reads: Vec<_> = self.passes[terminal]
                        .accesses
                        .iter()
                        .filter(|access| {
                            access.kind.reads()
                                && self.passes[producer].accesses.iter().any(|prod| {
                                    prod.resource == access.resource && prod.kind.writes()
                                })
                        })
                        .map(|access| access.resource.clone())
                        .collect();
                    for resource in shared_reads {
                        let key = (terminal, resource.index);
                        self.resource_producers.entry(key).or_insert(producer);
                    }
                }
            }
            if let Some((surface, pass)) = surface {
                let scene = self.compile(generation, prepared)?;
                let present = self.declare(PassKey::Surface, pass);
                // Joining the scene sinks orders every pre-acquire pass without
                // nominating every prior writer as a producer of surface inputs.
                let mut predecessors: BTreeSet<_> = scene.pass_order.into_iter().collect();
                for (producer, _) in scene.dependencies {
                    predecessors.remove(&producer);
                }
                let mut sources = Vec::new();
                let uses = self.declared_uses();
                for access in &self.passes[present].accesses {
                    if access.kind.reads() {
                        let selected = self.selected_producers(&uses, present, access, false)?;
                        // The surface can read colour and motion from different
                        // passes even when an earlier pass wrote both.
                        if let [(producer, range)] = selected.as_slice()
                            && *range == access.range
                            && self.passes[present]
                                .accesses
                                .iter()
                                .filter(|other| {
                                    other.kind.reads() && other.resource == access.resource
                                })
                                .count()
                                == 1
                        {
                            sources.push((*producer, access.resource.clone()));
                        }
                        predecessors.extend(selected.into_iter().map(|(producer, _)| producer));
                    }
                }
                for (producer, resource) in sources {
                    self.select_producer(producer, present, &resource)?;
                    predecessors.remove(&producer);
                }
                for producer in predecessors {
                    self.dependency(producer, present)?;
                }
                self.compile_late_surface(
                    generation,
                    prepared,
                    &surface,
                    &BTreeSet::from([present]),
                )
            } else {
                self.compile(generation, prepared)
            }
        })();
        self.passes.truncate(pass_count);
        self.keys.truncate(pass_count);
        self.explicit_dependencies.truncate(dependency_count);
        self.resource_producers
            .retain(|&(consumer, _), _| consumer < pass_count);
        result
    }

    /// Compile one graph and partition only the surface consumer and its
    /// descendants after acquisition. Explicit phase declarations must agree
    /// with resource/dependency reachability; unrelated scene work cannot hide
    /// behind acquisition.
    pub(crate) fn compile_late_surface(
        &self,
        generation: u64,
        prepared: &BTreeSet<PipelineKey>,
        surface: &ResourceId,
        post: &BTreeSet<usize>,
    ) -> Result<CompiledGraph, GraphError> {
        self.validate_native_surface(surface)?;
        let mut plan = self.compile(generation, prepared)?;
        let mut dependent = BTreeSet::new();
        // Dependencies are sorted, and the order puts every producer before its consumers.
        let mut reached = BTreeSet::new();
        for &id in &plan.pass_order {
            if reached.contains(&id)
                || self.passes[id]
                    .accesses
                    .iter()
                    .any(|a| a.resource == *surface)
            {
                dependent.insert(id);
                let first = plan.dependencies.partition_point(|&(from, _)| from < id);
                reached.extend(
                    plan.dependencies[first..]
                        .iter()
                        .take_while(|&&(from, _)| from == id)
                        .map(|&(_, to)| to),
                );
            }
        }
        if dependent.is_empty() || dependent != *post {
            return Err(GraphError::SurfacePhase);
        }
        // Keep the original schedule and allocation lifetimes: only a contiguous
        // suffix can wait for acquisition.
        let boundary = plan.pass_order.len() - dependent.len();
        if plan.pass_order[..boundary]
            .iter()
            .any(|id| dependent.contains(id))
            || plan.pass_order[boundary..]
                .iter()
                .any(|id| !dependent.contains(id))
        {
            return Err(GraphError::SurfacePhase);
        }
        plan.pre_acquire_passes = Some(boundary);
        plan.pre_acquire_pipeline_pass_count = Some(
            plan.pass_order[..boundary]
                .iter()
                .filter(|&&index| self.passes[index].pipeline.is_some())
                .count(),
        );
        plan.surface_resource = Some(surface.clone());
        Ok(plan)
    }
    /// Whether the attachment write `access` at `position` of the scheduled `uses` has to reach memory.
    fn attachment_store(
        &self,
        pass: &Pass,
        uses: &ResourceUses<'_>,
        position: usize,
        access: &Access,
    ) -> bool {
        if (pass.external_side_effect && access.store)
            || matches!(
                self.resources[access.resource.index].scope,
                ResourceScope::Persistent { .. } | ResourceScope::History { .. }
            )
        {
            return true;
        }
        let mut live = vec![access.range.clone()];
        for (_, next) in uses.after(access.resource.index, position) {
            if next.kind.reads() && live.iter().any(|range| overlap(range, &next.range)) {
                return true;
            }
            if next.kind.writes() {
                remove_range(&mut live, &next.range);
                if live.is_empty() {
                    return false;
                }
            }
        }
        false
    }

    /// Add a resource; its identity is local to this graph.
    ///
    /// # Errors
    ///
    /// Returns an error if the resource has no valid units.
    pub fn resource(
        &mut self,
        descriptor: ResourceDescriptor,
        scope: ResourceScope,
    ) -> Result<ResourceId, GraphError> {
        texture::validate_descriptor(&descriptor)?;
        if descriptor.units() == 0 {
            return Err(GraphError::EmptyResource);
        }
        let conflict = match scope {
            ResourceScope::Persistent { owner, .. } => self.resources.iter().any(|resource| {
                matches!(resource.scope, ResourceScope::Persistent { owner: existing, .. } | ResourceScope::History { owner: existing, .. } if existing == owner)
            }),
            ResourceScope::History { owner, .. } => self.resources.iter().any(|resource| {
                matches!(resource.scope, ResourceScope::Persistent { owner: existing, .. } if existing == owner)
            }),
            ResourceScope::Transient | ResourceScope::Imported { .. } => false,
        };
        if conflict {
            let owner = match scope {
                ResourceScope::Persistent { owner, .. } | ResourceScope::History { owner, .. } => {
                    owner
                }
                ResourceScope::Transient | ResourceScope::Imported { .. } => unreachable!(),
            };
            return Err(GraphError::DuplicatePersistentOwner { owner });
        }
        let id = ResourceId {
            index: self.resources.len(),
            owner: Arc::clone(&self.owner),
        };
        self.resources.push(Resource { descriptor, scope });
        Ok(id)
    }
    /// The resource declared for persistent `owner`; owners are unique within
    /// one graph.
    pub(crate) fn persistent(&self, owner: u64) -> Option<ResourceId> {
        self.resources
            .iter()
            .position(|resource| {
                matches!(
                    resource.scope,
                    ResourceScope::Persistent { owner: declared, .. } if declared == owner
                )
            })
            .map(|index| ResourceId {
                index,
                owner: Arc::clone(&self.owner),
            })
    }

    /// Append a pass and return its declaration index for explicit dependencies.
    pub fn pass(&mut self, pass: Pass) -> usize {
        let index = self.passes.len();
        self.passes.push(pass);
        self.keys.push(None);
        index
    }

    /// Declare a renderer pass by its key, which names it, sets its timing
    /// bucket and later selects its recorder.
    ///
    /// # Panics
    ///
    /// Panics for a contributed key, whose name comes from its contribution:
    /// use [`Self::declare_named`].
    pub(crate) fn declare(&mut self, key: PassKey, body: PassBody) -> usize {
        let name = key
            .name()
            .expect("a contributed pass is declared with its contribution's name");
        self.push_keyed(key, body.into_pass(name.into_owned(), key.timing()))
    }

    /// Declare a contributed pass by its key and the name its contribution gave.
    pub(crate) fn declare_named(&mut self, key: PassKey, name: String, body: PassBody) -> usize {
        debug_assert!(key.name().is_none(), "a fixed pass keeps its key's name");
        self.push_keyed(key, body.into_pass(name, key.timing()))
    }

    fn push_keyed(&mut self, key: PassKey, pass: Pass) -> usize {
        debug_assert_eq!(
            pass.pipeline.map(|pipeline| pipeline.role),
            key.pipeline_role()
                .map(crate::pass_key::PipelineRole::value),
            "{key:?} records with the pipeline its key names"
        );
        let index = self.passes.len();
        self.passes.push(pass);
        self.keys.push(Some(key));
        index
    }

    /// Require `before` to execute before `after`. A direct writer-to-reader
    /// edge also selects a producer when several writers overlap that read.
    ///
    /// # Errors
    ///
    /// Returns an error for an absent pass or self-dependency. Cycles are
    /// checked when compiling the graph.
    pub fn dependency(&mut self, before: usize, after: usize) -> Result<(), GraphError> {
        if before == after || before >= self.passes.len() || after >= self.passes.len() {
            return Err(GraphError::InvalidDependency);
        }
        self.explicit_dependencies.push((before, after));
        Ok(())
    }

    /// Select one producer for a resource when an ordering edge serves another input.
    pub(crate) fn select_producer(
        &mut self,
        before: usize,
        after: usize,
        resource: &ResourceId,
    ) -> Result<(), GraphError> {
        let key = (after, resource.index);
        if self.descriptor(resource).is_none() || self.resource_producers.contains_key(&key) {
            return Err(GraphError::InvalidDependency);
        }
        self.dependency(before, after)?;
        self.resource_producers.insert(key, before);
        Ok(())
    }
    /// Resolve the latest writer of each resource in `resources` for every pass
    /// from `after_start` onward that reads it and has no explicit producer yet.
    /// Intermediate writers (such as `early_stars` or post-opaque render passes)
    /// advance the active producer so downstream consumers bind to the last writer.
    pub(crate) fn resolve_latest_producers(
        &mut self,
        first_writer: usize,
        after_start: usize,
        resources: &[&ResourceId],
    ) -> Result<(), GraphError> {
        for &resource in resources {
            let mut latest_writer = first_writer;
            for consumer in after_start..self.passes.len() {
                if consumer == first_writer {
                    continue;
                }
                let reads = self.passes[consumer]
                    .accesses
                    .iter()
                    .any(|access| access.resource == *resource && access.kind.reads());
                if reads
                    && !self
                        .resource_producers
                        .contains_key(&(consumer, resource.index))
                {
                    self.select_producer(latest_writer, consumer, resource)?;
                }
                let writes = self.passes[consumer]
                    .accesses
                    .iter()
                    .any(|access| access.resource == *resource && access.kind.writes());
                if writes {
                    latest_writer = consumer;
                }
            }
        }
        Ok(())
    }

    /// Replace an existing producer selection for `(after, resource)` with `before`
    /// whenever `after` reads `resource`.
    pub(crate) fn replace_producers_if_read(
        &mut self,
        before: usize,
        after: usize,
        resources: &[&ResourceId],
    ) -> Result<(), GraphError> {
        for &resource in resources {
            if self.descriptor(resource).is_none() {
                return Err(GraphError::InvalidDependency);
            }
            let reads = self.passes[after]
                .accesses
                .iter()
                .any(|access| access.resource == *resource && access.kind.reads());
            if reads {
                self.dependency(before, after)?;
                self.resource_producers
                    .insert((after, resource.index), before);
            }
        }
        Ok(())
    }

    fn attachment_storage(&self, scheduled: &ResourceUses<'_>) -> Vec<AttachmentStorage> {
        self.resources
            .iter()
            .enumerate()
            .filter_map(|(index, resource)| {
                if !matches!(resource.descriptor, ResourceDescriptor::Texture { .. }) {
                    return None;
                }
                let uses = scheduled.of(index);
                if uses.is_empty() {
                    return None;
                }
                let descriptor_supported = matches!(
                    resource.descriptor,
                    ResourceDescriptor::Texture {
                        layers: 1,
                        mips: 1,
                        ..
                    }
                );
                let reason = if !descriptor_supported {
                    "transient descriptor requires one layer and mip"
                } else if resource.scope != ResourceScope::Transient {
                    "retained/imported/history"
                } else if uses.iter().any(|(_, access)| {
                    !matches!(
                        access.kind,
                        AccessKind::AttachmentClear | AccessKind::AttachmentLoad
                    )
                }) {
                    "sampled/copied/native/storage input"
                } else if uses.iter().any(|(_, access)| access.store) {
                    "explicit store"
                } else if uses.len() != 1 {
                    "later attachment use"
                } else if uses[0].1.kind != AccessKind::AttachmentClear {
                    "attachment load"
                } else {
                    "eligible"
                };
                Some(AttachmentStorage {
                    resource: ResourceId {
                        index,
                        owner: Arc::clone(&self.owner),
                    },
                    reason,
                })
            })
            .collect()
    }

    /// Inspect the exact allocation properties for an identity from this graph.
    /// A foreign identity returns None even when its numeric slot matches.
    pub fn descriptor(&self, resource: &ResourceId) -> Option<&ResourceDescriptor> {
        if !Arc::ptr_eq(&resource.owner, &self.owner) {
            return None;
        }
        self.resources
            .get(resource.index)
            .map(|resource| &resource.descriptor)
    }
    /// Inspect the lifetime authority retained independently of pass presence.
    pub fn scope(&self, resource: &ResourceId) -> Option<ResourceScope> {
        if !Arc::ptr_eq(&resource.owner, &self.owner) {
            return None;
        }
        self.resources
            .get(resource.index)
            .map(|resource| resource.scope)
    }
    /// Inspect immutable pass declarations for the executor.
    pub fn passes(&self) -> &[Pass] {
        &self.passes
    }
    fn initial_contents(&self, resource: usize) -> bool {
        matches!(
            self.resources[resource].scope,
            ResourceScope::Imported { initialized: true }
                | ResourceScope::Persistent {
                    initialized: true,
                    ..
                }
                | ResourceScope::History {
                    initialized: true,
                    ..
                }
        )
    }

    fn declared_uses(&self) -> ResourceUses<'_> {
        ResourceUses::new(self.resources.len(), self.passes.iter())
    }

    fn selected_producers(
        &self,
        uses: &ResourceUses<'_>,
        consumer: usize,
        access: &Access,
        require_explicit_overlap: bool,
    ) -> Result<Vec<(usize, Range<u64>)>, GraphError> {
        let mut cuts = vec![access.range.start, access.range.end];
        let writes = uses
            .of(access.resource.index)
            .iter()
            .filter(|(_, write)| {
                write.resource == access.resource
                    && write.kind.writes()
                    && overlap(&write.range, &access.range)
            })
            .collect::<Vec<_>>();
        for (_, write) in &writes {
            cuts.push(write.range.start.max(access.range.start));
            cuts.push(write.range.end.min(access.range.end));
        }
        cuts.sort_unstable();
        cuts.dedup();
        let mut selected = Vec::new();
        for pair in cuts.windows(2) {
            let range = pair[0]..pair[1];
            let mut writers = writes
                .iter()
                .filter(|(index, write)| {
                    *index != consumer
                        && write.range.start <= range.start
                        && write.range.end >= range.end
                })
                .map(|&&(index, _)| index)
                .collect::<Vec<_>>();
            writers.dedup();
            let selected_writer = self
                .resource_producers
                .get(&(consumer, access.resource.index));
            if selected_writer.is_some_and(|writer| !writers.contains(writer)) {
                return Err(GraphError::InvalidDependency);
            }
            let explicit = writers
                .iter()
                .copied()
                .filter(|&writer| {
                    selected_writer.map_or_else(
                        || self.explicit_dependencies.contains(&(writer, consumer)),
                        |&chosen| writer == chosen,
                    )
                })
                .collect::<Vec<_>>();
            let prior = writers
                .iter()
                .copied()
                .filter(|&writer| writer < consumer)
                .max();
            let producer = if explicit.len() > 1 {
                return Err(GraphError::AmbiguousProducer {
                    pass: consumer,
                    resource: access.resource.clone(),
                });
            } else if let Some(&chosen) = explicit.first() {
                if chosen < consumer
                    && writers.iter().any(|&writer| {
                        writer > chosen
                            && writer < consumer
                            && !self.explicit_dependencies.contains(&(consumer, writer))
                    })
                {
                    return Err(GraphError::AmbiguousProducer {
                        pass: consumer,
                        resource: access.resource.clone(),
                    });
                }
                Some(chosen)
            } else if prior.is_none() && self.initial_contents(access.resource.index) {
                None
            } else if require_explicit_overlap && writers.len() > 1 {
                return Err(GraphError::AmbiguousProducer {
                    pass: consumer,
                    resource: access.resource.clone(),
                });
            } else if let Some(prior) = prior {
                Some(prior)
            } else if writers.len() == 1 {
                Some(writers[0])
            } else if writers.is_empty() {
                return Err(GraphError::UninitializedRead {
                    pass: consumer,
                    resource: access.resource.clone(),
                });
            } else {
                return Err(GraphError::AmbiguousProducer {
                    pass: consumer,
                    resource: access.resource.clone(),
                });
            };
            if let Some(writer) = producer {
                selected.push((writer, range));
            }
        }
        Ok(selected)
    }

    fn validate_declarations(&self) -> Result<(), GraphError> {
        self.validate_native_resources()?;
        for (index, pass) in self.passes.iter().enumerate() {
            for (a_index, access) in pass.accesses.iter().enumerate() {
                if !Arc::ptr_eq(&access.resource.owner, &self.owner) {
                    return Err(GraphError::InvalidRange { pass: index });
                }
                let Some(resource) = self.resources.get(access.resource.index) else {
                    return Err(GraphError::InvalidRange { pass: index });
                };
                resource.descriptor.validate_access(
                    &access.range,
                    access.kind,
                    access.view,
                    index,
                )?;
                if pass.accesses[..a_index].iter().any(|other| {
                    other.resource == access.resource
                        && ((overlap(&other.range, &access.range)
                            && (other.kind.writes() || access.kind.writes()))
                            || (matches!(resource.descriptor, ResourceDescriptor::Buffer { .. })
                                && !other.kind.compatible_buffer_usage(access.kind)))
                }) {
                    return Err(GraphError::ConflictingPassAccess { pass: index });
                }
            }
        }
        Ok(())
    }

    fn schedule(&self) -> Result<PassSchedule, GraphError> {
        // Graphs with no published output remain all-pass diagnostic plans for
        // existing callers. The game graph declares present/readback roots.
        let mut live = self
            .passes
            .iter()
            .map(|pass| {
                pass.external_side_effect
                    || pass.accesses.iter().any(|access| {
                        access.kind.writes()
                            && matches!(
                                self.resources[access.resource.index].scope,
                                ResourceScope::Persistent { .. } | ResourceScope::History { .. }
                            )
                    })
            })
            .collect::<Vec<_>>();
        let diagnostic = !live.iter().any(|&root| root);
        if diagnostic {
            live.fill(true);
        }
        let uses = self.declared_uses();
        let mut explicit_producers = vec![Vec::new(); self.passes.len()];
        for &(producer, consumer) in &self.explicit_dependencies {
            explicit_producers[consumer].push(producer);
        }
        let mut edges = BTreeSet::new();
        let mut selected = Vec::new();
        selected.resize_with(self.resources.len(), Vec::new);
        let mut queue = live
            .iter()
            .enumerate()
            .filter_map(|(index, &is_live)| is_live.then_some(index))
            .collect::<Vec<_>>();
        while let Some(consumer) = queue.pop() {
            for &producer in &explicit_producers[consumer] {
                if !live[producer] {
                    live[producer] = true;
                    queue.push(producer);
                }
            }
            for access in &self.passes[consumer].accesses {
                if !access.kind.reads() {
                    continue;
                }
                for (producer, range) in
                    self.selected_producers(&uses, consumer, access, !diagnostic)?
                {
                    edges.insert((producer, consumer));
                    selected[access.resource.index].push(SelectedRead {
                        reader: consumer,
                        writer: producer,
                        range,
                    });
                    if !live[producer] {
                        live[producer] = true;
                        queue.push(producer);
                    }
                }
            }
        }
        edges.extend(
            self.explicit_dependencies
                .iter()
                .copied()
                .filter(|&(before, after)| live[before] && live[after]),
        );
        Self::order_conflicts(&uses, &selected, &live, &mut edges);
        Ok(PassSchedule {
            order: order_passes(&live, &edges)?,
            edges,
        })
    }

    /// Keep live passes that touch the same units in declaration order, unless the later one produces what the
    /// earlier one reads.
    fn order_conflicts(
        uses: &ResourceUses<'_>,
        selected: &[Vec<SelectedRead>],
        live: &[bool],
        edges: &mut BTreeSet<(usize, usize)>,
    ) {
        let mut conflicts = BTreeSet::new();
        let mut waits = BTreeSet::new();
        for (resource, selected) in selected.iter().enumerate() {
            let uses = uses.of(resource);
            for (at, &(before, prior)) in uses.iter().enumerate() {
                if !live[before] {
                    continue;
                }
                for &(after, next) in &uses[at + 1..] {
                    if after == before
                        || !live[after]
                        || !(prior.kind.writes() || next.kind.writes())
                        || !overlap(&prior.range, &next.range)
                    {
                        continue;
                    }
                    conflicts.insert((before, after));
                    if prior.kind.reads()
                        && next.kind.writes()
                        && selected.iter().any(|read| {
                            read.reader == before
                                && read.writer >= after
                                && overlap(&read.range, &next.range)
                        })
                    {
                        waits.insert((before, after));
                    }
                }
            }
        }
        for (before, after) in conflicts {
            if !waits.contains(&(before, after)) && !edges.contains(&(after, before)) {
                edges.insert((before, after));
            }
        }
    }

    /// Validate closure and initialization, derive hazards and reuse. This is
    /// preparation work, never per-instance work.
    ///
    /// # Errors
    ///
    /// Returns a graph error for invalid resource identity, access, pipeline
    /// closure or uninitialized reads.
    pub fn compile(
        &self,
        generation: u64,
        prepared: &BTreeSet<PipelineKey>,
    ) -> Result<CompiledGraph, GraphError> {
        self.validate_declarations()?;
        let PassSchedule { order, mut edges } = self.schedule()?;
        let scheduled = ResourceUses::new(
            self.resources.len(),
            order.iter().map(|&index| &self.passes[index]),
        );
        let mut initialized: Vec<Vec<Range<u64>>> = self
            .resources
            .iter()
            .map(|r| match r.scope {
                ResourceScope::Transient
                | ResourceScope::Imported { initialized: false }
                | ResourceScope::Persistent {
                    initialized: false, ..
                }
                | ResourceScope::History {
                    initialized: false, ..
                } => Vec::new(),
                _ => std::iter::once(0..r.descriptor.units()).collect(),
            })
            .collect();
        let mut hazards = Vec::new();
        let mut bounds: Vec<Option<(usize, usize)>> = vec![None; self.resources.len()];
        for (position, &index) in order.iter().enumerate() {
            let pass = &self.passes[index];
            if pass
                .pipeline
                .is_some_and(|key| key.device_generation != generation || !prepared.contains(&key))
            {
                return Err(GraphError::PipelineNotReady { pass: index });
            }
            for access in &pass.accesses {
                if access.kind.reads()
                    && !covered(&initialized[access.resource.index], &access.range)
                {
                    return Err(GraphError::UninitializedRead {
                        pass: index,
                        resource: access.resource.clone(),
                    });
                }
                for &(earlier, previous) in scheduled
                    .of(access.resource.index)
                    .iter()
                    .take_while(|&&(earlier, _)| earlier < position)
                {
                    if overlap(&previous.range, &access.range)
                        && (previous.kind.writes() || access.kind.writes())
                    {
                        let before = order[earlier];
                        edges.insert((before, index));
                        hazards.push(Hazard {
                            before,
                            after: index,
                            resource: access.resource.clone(),
                            range: previous.range.start.max(access.range.start)
                                ..previous.range.end.min(access.range.end),
                        });
                    }
                }
                if access.kind.writes() {
                    remove_range(&mut initialized[access.resource.index], &access.range);
                    let store = if matches!(
                        access.kind,
                        AccessKind::AttachmentClear | AccessKind::AttachmentLoad
                    ) {
                        self.attachment_store(pass, &scheduled, position, access)
                    } else {
                        access.store
                    };
                    if store {
                        initialized[access.resource.index].push(access.range.clone());
                    }
                }
                bounds[access.resource.index] = Some(
                    bounds[access.resource.index]
                        .map_or((position, position), |(first, _)| (first, position)),
                );
            }
        }
        let mut lifetimes: Vec<Lifetime> = bounds
            .into_iter()
            .enumerate()
            .filter_map(|(id, bounds)| {
                bounds.map(|(first, last)| Lifetime {
                    resource: ResourceId {
                        index: id,
                        owner: Arc::clone(&self.owner),
                    },
                    first,
                    last,
                    transient_slot: None,
                })
            })
            .collect();
        lifetimes.sort_by_key(|l| (l.first, l.resource.index));
        let mut slots: Vec<(ResourceDescriptor, usize)> = Vec::new();
        for life in &mut lifetimes {
            let resource = &self.resources[life.resource.index];
            if resource.scope != ResourceScope::Transient {
                continue;
            }
            if let Some((slot, (_, last))) = slots
                .iter_mut()
                .enumerate()
                .find(|(_, (desc, last))| *desc == resource.descriptor && *last < life.first)
            {
                *last = life.last;
                life.transient_slot = Some(slot);
            } else {
                life.transient_slot = Some(slots.len());
                slots.push((resource.descriptor.clone(), life.last));
            }
        }
        #[cfg(feature = "test-support")]
        crate::registry_audit::compiled(
            order.len(),
            order
                .iter()
                .any(|&index| self.keys[index] == Some(PassKey::Surface)),
        );
        Ok(CompiledGraph {
            async_eligible: order
                .iter()
                .filter(|index| self.async_eligible.contains(index))
                .map(|&index| self.passes[index].name.clone())
                .collect(),
            pre_acquire_passes: None,
            surface_resource: None,
            device_generation: generation,
            dependencies: edges.into_iter().collect(),
            hazards,
            lifetimes,
            transient_slots: slots.len(),
            attachment_storage: self.attachment_storage(&scheduled),
            pass_order: order.clone(),
            culled_passes: self.passes.len() - order.len(),
            pre_acquire_pipeline_pass_count: None,
            pipeline_pass_count: order
                .iter()
                .filter(|&&index| self.passes[index].pipeline.is_some())
                .count(),
            passes: order
                .iter()
                .enumerate()
                .map(|(position, &index)| CompiledPass {
                    reads: self.passes[index]
                        .accesses
                        .iter()
                        .filter(|a| a.kind.reads())
                        .cloned()
                        .collect(),
                    name: Arc::from(self.passes[index].name.as_str()),
                    timing: self.passes[index].timing,
                    key: self.keys[index],
                    pipeline: self.passes[index].pipeline,
                    kind: if self.native_passes.contains(&index) {
                        Some(PassKind::Native)
                    } else {
                        pass_kind(&self.passes[index])
                    },
                    attachments: self.passes[index]
                        .accesses
                        .iter()
                        .filter(|access| {
                            matches!(
                                access.kind,
                                AccessKind::AttachmentClear
                                    | AccessKind::AttachmentLoad
                                    | AccessKind::DepthAttachmentRead
                            )
                        })
                        .map(|access| CompiledAttachment {
                            resource: access.resource.clone(),
                            range: access.range.clone(),
                            load: access.kind == AccessKind::AttachmentLoad,
                            store: self.attachment_store(
                                &self.passes[index],
                                &scheduled,
                                position,
                                access,
                            ),
                            depth_read_only: access.kind == AccessKind::DepthAttachmentRead,
                        })
                        .collect(),
                })
                .collect(),
            resources: self.resources.clone(),
            owner: Arc::clone(&self.owner),
        })
    }
}
/// The `live` passes in an order that keeps every edge, the earliest declared first among those ready.
fn order_passes(live: &[bool], edges: &BTreeSet<(usize, usize)>) -> Result<Vec<usize>, GraphError> {
    let mut waiting = vec![0_usize; live.len()];
    let mut consumers = vec![Vec::new(); live.len()];
    for &(before, after) in edges {
        if live[before] {
            waiting[after] += 1;
            consumers[before].push(after);
        }
    }
    let passes = live.iter().filter(|&&live| live).count();
    let mut ready = (0..live.len())
        .filter(|&pass| live[pass] && waiting[pass] == 0)
        .collect::<BTreeSet<_>>();
    let mut order = Vec::with_capacity(passes);
    while let Some(next) = ready.pop_first() {
        order.push(next);
        for &after in &consumers[next] {
            waiting[after] -= 1;
            if live[after] && waiting[after] == 0 {
                ready.insert(after);
            }
        }
    }
    if order.len() == passes {
        Ok(order)
    } else {
        Err(GraphError::DependencyCycle)
    }
}
fn overlap(a: &Range<u64>, b: &Range<u64>) -> bool {
    a.start < b.end && b.start < a.end
}
fn covered(ranges: &[Range<u64>], target: &Range<u64>) -> bool {
    let mut cursor = target.start;
    loop {
        let next = ranges
            .iter()
            .filter(|r| r.start <= cursor && r.end > cursor)
            .map(|r| r.end)
            .max();
        match next {
            Some(end) if end >= target.end => return true,
            Some(end) => cursor = end,
            None => return false,
        }
    }
}
fn remove_range(ranges: &mut Vec<Range<u64>>, cut: &Range<u64>) {
    let mut remaining = Vec::with_capacity(ranges.len() + 1);
    for range in ranges.drain(..) {
        if !overlap(&range, cut) {
            remaining.push(range);
            continue;
        }
        if range.start < cut.start {
            remaining.push(range.start..cut.start);
        }
        if range.end > cut.end {
            remaining.push(cut.end..range.end);
        }
    }
    *ranges = remaining;
}

#[cfg(test)]
mod tests {
    use super::{
        Access, AccessKind, FrameGraph, Pass, PassScope, ResourceDescriptor, ResourceScope,
    };
    use crate::timing::TimingCategory;
    use std::collections::BTreeSet;

    #[test]
    fn attachment_store_follows_the_first_live_consumer_and_overwrite() {
        let mut graph = FrameGraph::default();
        let texture = graph
            .resource(
                ResourceDescriptor::Texture {
                    dimension: crate::graph::TextureKind::D2,
                    width: 4,
                    height: 4,
                    layers: 1,
                    mips: 1,
                    samples: 1,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                },
                ResourceScope::Transient,
            )
            .expect("valid target");
        for (name, kind) in [
            ("discarded clear", AccessKind::AttachmentClear),
            ("sampled clear", AccessKind::AttachmentClear),
            ("sample", AccessKind::SampledRead),
        ] {
            graph.pass(Pass {
                name: name.into(),
                scope: PassScope::View(1),
                pipeline: None,
                accesses: vec![Access {
                    view: None,
                    resource: texture.clone(),
                    range: 0..1,
                    kind,
                    store: false,
                }],
                external_side_effect: name == "sample",
                timing: TimingCategory::Effects,
            });
        }
        assert!(matches!(
            graph.compile(1, &BTreeSet::new()),
            Err(super::GraphError::AmbiguousProducer { pass: 2, .. })
        ));
        graph.dependency(1, 2).expect("select sampled clear");
        let compiled = graph.compile(1, &BTreeSet::new()).expect("valid graph");
        assert_eq!(compiled.pass_order, [1, 2]);
        let mut stores = Vec::new();
        for (_, pass) in compiled.pass_bindings() {
            if let Some(ops) = pass.attachment_ops(&texture, 0..1, wgpu::Color::BLACK) {
                stores.push(ops.store);
                assert!(matches!(ops.load, wgpu::LoadOp::Clear(_)));
            }
        }
        assert_eq!(compiled.culled_passes, 1);
        assert_eq!(stores, [wgpu::StoreOp::Store]);
    }

    #[test]
    fn compiled_order_keeps_the_producer_before_its_consumer() {
        let mut graph = FrameGraph::default();
        let buffer = graph
            .resource(
                ResourceDescriptor::Buffer {
                    bytes: 16,
                    usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                },
                ResourceScope::Transient,
            )
            .expect("buffer");
        for (name, kind) in [
            ("producer", AccessKind::CopyWrite),
            ("consumer", AccessKind::CopyRead),
            ("present", AccessKind::CopyRead),
        ] {
            graph.pass(Pass {
                name: name.into(),
                scope: PassScope::View(1),
                pipeline: None,
                accesses: vec![Access::new(buffer.clone(), 0..16, kind)],
                external_side_effect: name != "producer",
                timing: TimingCategory::Effects,
            });
        }
        let compiled = graph.compile(1, &BTreeSet::new()).expect("valid closure");
        assert_eq!(compiled.dependencies, vec![(0, 1), (0, 2)]);
        assert_eq!(
            compiled
                .pass_bindings()
                .map(|(_, pass)| pass.name.as_ref())
                .collect::<Vec<_>>(),
            ["producer", "consumer", "present"]
        );
    }

    #[test]
    fn later_declared_producer_executes_before_its_live_consumer() {
        let mut graph = FrameGraph::default();
        let buffer = graph
            .resource(
                ResourceDescriptor::Buffer {
                    bytes: 16,
                    usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                },
                ResourceScope::Transient,
            )
            .expect("buffer");
        for (name, kind, external_side_effect) in [
            ("consumer", AccessKind::CopyRead, true),
            ("producer", AccessKind::CopyWrite, false),
        ] {
            graph.pass(Pass {
                name: name.into(),
                scope: PassScope::View(1),
                pipeline: None,
                accesses: vec![Access::new(buffer.clone(), 0..16, kind)],
                external_side_effect,
                timing: TimingCategory::Effects,
            });
        }
        let compiled = graph.compile(1, &BTreeSet::new()).expect("topology");
        assert_eq!(compiled.pass_order, [1, 0]);
        assert_eq!(compiled.dependencies, [(1, 0)]);
        assert_eq!(
            (compiled.lifetimes[0].first, compiled.lifetimes[0].last),
            (0, 1)
        );
        let visited = compiled
            .pass_bindings()
            .map(|(_, pass)| pass.name.as_ref())
            .collect::<Vec<_>>();
        assert_eq!(visited, ["producer", "consumer"]);
    }

    #[test]
    fn live_outputs_cull_dead_work_and_reuse_disjoint_transients() {
        let mut graph = FrameGraph::default();
        let mut resources = Vec::new();
        for _ in 0..3 {
            resources.push(
                graph
                    .resource(
                        ResourceDescriptor::Buffer {
                            bytes: 16,
                            usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                        },
                        ResourceScope::Transient,
                    )
                    .expect("buffer"),
            );
        }
        let write = |name: &str, resource: &super::ResourceId| Pass {
            name: name.into(),
            scope: PassScope::View(1),
            pipeline: None,
            accesses: vec![Access::new(resource.clone(), 0..16, AccessKind::CopyWrite)],
            external_side_effect: false,
            timing: TimingCategory::Effects,
        };
        let read = |name: &str, resource: &super::ResourceId| Pass {
            name: name.into(),
            scope: PassScope::View(1),
            pipeline: None,
            accesses: vec![Access::new(resource.clone(), 0..16, AccessKind::CopyRead)],
            external_side_effect: true,
            timing: TimingCategory::Effects,
        };
        graph.pass(write("dead", &resources[0]));
        graph.pass(write("first", &resources[1]));
        graph.pass(read("first output", &resources[1]));
        graph.pass(write("second", &resources[2]));
        graph.pass(read("second output", &resources[2]));
        let compiled = graph.compile(1, &BTreeSet::new()).expect("live outputs");
        assert_eq!(compiled.culled_passes, 1);
        assert_eq!(compiled.pass_order, [1, 2, 3, 4]);
        assert_eq!(compiled.lifetimes.len(), 2);
        assert_eq!(compiled.transient_slots, 1);
    }

    #[test]
    fn cycle_and_invalid_dependency_refuse_before_execution() {
        let mut graph = FrameGraph::default();
        let a = graph
            .resource(
                ResourceDescriptor::Buffer {
                    bytes: 16,
                    usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                },
                ResourceScope::Transient,
            )
            .expect("first buffer");
        let b = graph
            .resource(
                ResourceDescriptor::Buffer {
                    bytes: 16,
                    usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                },
                ResourceScope::Transient,
            )
            .expect("second buffer");
        assert_eq!(
            graph.dependency(0, 0),
            Err(super::GraphError::InvalidDependency)
        );
        for (read, write) in [(&b, &a), (&a, &b)] {
            graph.pass(Pass {
                name: "cycle".into(),
                scope: PassScope::View(1),
                pipeline: None,
                accesses: vec![
                    Access::new(read.clone(), 0..16, AccessKind::CopyRead),
                    Access::new(write.clone(), 0..16, AccessKind::CopyWrite),
                ],
                external_side_effect: read == &b,
                timing: TimingCategory::Effects,
            });
        }
        assert_eq!(
            graph.compile(1, &BTreeSet::new()).unwrap_err(),
            super::GraphError::DependencyCycle
        );
    }

    #[test]
    fn persistent_identity_cannot_name_a_second_resource_or_history_pair() {
        let mut graph = FrameGraph::default();
        let descriptor = ResourceDescriptor::Buffer {
            bytes: 16,
            usage: wgpu::BufferUsages::STORAGE,
        };
        let persistent = ResourceScope::Persistent {
            owner: 7,
            epoch: 1,
            initialized: false,
        };
        let history = ResourceScope::History {
            owner: 7,
            epoch: 1,
            initialized: false,
        };
        graph
            .resource(descriptor.clone(), persistent)
            .expect("first retained owner");
        for scope in [persistent, history] {
            assert!(matches!(
                graph.resource(descriptor.clone(), scope),
                Err(super::GraphError::DuplicatePersistentOwner { owner: 7 })
            ));
        }
        let mut other = FrameGraph::default();
        other
            .resource(descriptor.clone(), history)
            .expect("first history side");
        other
            .resource(descriptor, history)
            .expect("the same history owner has two physical sides");
    }

    #[test]
    fn persistent_history_write_is_live_and_stored_for_the_next_frame() {
        let mut graph = FrameGraph::default();
        let history = graph
            .resource(
                ResourceDescriptor::Texture {
                    dimension: crate::graph::TextureKind::D2,
                    width: 4,
                    height: 4,
                    layers: 1,
                    mips: 1,
                    samples: 1,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                },
                ResourceScope::Persistent {
                    owner: 7,
                    epoch: 2,
                    initialized: false,
                },
            )
            .expect("history texture");
        graph.pass(Pass {
            name: "history publish".into(),
            scope: PassScope::View(1),
            pipeline: None,
            accesses: vec![Access {
                view: None,
                resource: history.clone(),
                range: 0..1,
                kind: AccessKind::AttachmentClear,
                store: false,
            }],
            external_side_effect: false,
            timing: TimingCategory::Effects,
        });
        let compiled = graph.compile(1, &BTreeSet::new()).expect("history root");
        assert_eq!(compiled.pass_order, [0]);
        assert_eq!(compiled.culled_passes, 0);
        let ops = compiled
            .pass_bindings()
            .next()
            .expect("history pass")
            .1
            .attachment_ops(&history, 0..1, wgpu::Color::BLACK)
            .expect("history attachment");
        assert_eq!(ops.store, wgpu::StoreOp::Store);
    }

    #[test]
    fn history_pair_reads_prior_side_and_publishes_alternate_without_aliasing() {
        let mut graph = FrameGraph::default();
        let descriptor = ResourceDescriptor::Buffer {
            bytes: 80,
            usage: wgpu::BufferUsages::STORAGE,
        };
        let scope = ResourceScope::History {
            owner: 7,
            epoch: 2,
            initialized: true,
        };
        let prior = graph
            .resource(descriptor.clone(), scope)
            .expect("prior side");
        let next = graph.resource(descriptor, scope).expect("next side");
        let read = graph.pass(Pass {
            name: "consume prior transform".into(),
            scope: PassScope::View(1),
            pipeline: None,
            accesses: vec![Access::new(prior.clone(), 0..80, AccessKind::StorageRead)],
            external_side_effect: false,
            timing: TimingCategory::Effects,
        });
        let publish = graph.pass(Pass {
            name: "publish next transform".into(),
            scope: PassScope::View(1),
            pipeline: None,
            accesses: vec![Access::new(next.clone(), 0..80, AccessKind::StorageWrite)],
            external_side_effect: false,
            timing: TimingCategory::Effects,
        });
        graph.dependency(read, publish).expect("history order");
        let compiled = graph.compile(1, &BTreeSet::new()).expect("history closure");
        assert_eq!(compiled.pass_order, [read, publish]);
        assert_eq!(compiled.dependencies, [(read, publish)]);
        assert!(
            compiled
                .lifetimes
                .iter()
                .all(|item| item.transient_slot.is_none())
        );
        assert_eq!(graph.scope(&prior), Some(scope));
        assert_eq!(graph.scope(&next), Some(scope));
    }

    #[test]
    fn published_motion_does_not_force_unused_depth_to_store() {
        let mut graph = FrameGraph::default();
        let texture = |graph: &mut FrameGraph, format| {
            graph
                .resource(
                    ResourceDescriptor::Texture {
                        dimension: crate::graph::TextureKind::D2,
                        width: 4,
                        height: 4,
                        layers: 1,
                        mips: 1,
                        samples: 1,
                        format,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    },
                    ResourceScope::Transient,
                )
                .expect("attachment")
        };
        let motion = texture(&mut graph, wgpu::TextureFormat::Rg16Float);
        let depth = texture(&mut graph, wgpu::TextureFormat::Depth32Float);
        graph.pass(Pass {
            name: "published motion with local depth".into(),
            scope: PassScope::View(1),
            pipeline: None,
            accesses: [(&motion, true), (&depth, false)]
                .map(|(resource, store)| Access {
                    view: None,
                    resource: resource.clone(),
                    range: 0..1,
                    kind: AccessKind::AttachmentClear,
                    store,
                })
                .into(),
            external_side_effect: true,
            timing: TimingCategory::Effects,
        });
        let compiled = graph.compile(1, &BTreeSet::new()).expect("frame output");
        let pass = compiled.pass_bindings().next().expect("render pass").1;
        assert_eq!(
            pass.attachment_ops(&motion, 0..1, wgpu::Color::BLACK)
                .expect("motion ops")
                .store,
            wgpu::StoreOp::Store
        );
        assert_eq!(
            pass.attachment_ops(&depth, 0..1, 0.0)
                .expect("depth ops")
                .store,
            wgpu::StoreOp::Discard
        );
    }

    #[test]
    fn explicit_prerequisite_survives_culling_with_its_output() {
        let mut graph = FrameGraph::default();
        let pass = |name: &str, external_side_effect| Pass {
            name: name.into(),
            scope: PassScope::View(1),
            pipeline: None,
            accesses: Vec::new(),
            external_side_effect,
            timing: TimingCategory::Effects,
        };
        let prerequisite = graph.pass(pass("prerequisite", false));
        graph.pass(pass("unrelated", false));
        let output = graph.pass(pass("output", true));
        graph
            .dependency(prerequisite, output)
            .expect("valid prerequisite");
        let compiled = graph
            .compile(1, &BTreeSet::new())
            .expect("live prerequisite");
        assert_eq!(compiled.pass_order, [prerequisite, output]);
        assert_eq!(compiled.culled_passes, 1);
        assert_eq!(compiled.dependencies, [(prerequisite, output)]);
        let recorded = compiled
            .pass_bindings()
            .map(|(_, pass)| pass.name.as_ref())
            .collect::<Vec<_>>();
        assert_eq!(recorded, ["prerequisite", "output"]);
    }

    #[test]
    fn selecting_an_older_writer_requires_moving_later_writes_after_the_read() {
        let mut graph = FrameGraph::default();
        let buffer = graph
            .resource(
                ResourceDescriptor::Buffer {
                    bytes: 16,
                    usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                },
                ResourceScope::Transient,
            )
            .expect("buffer");
        for (name, kind, external_side_effect) in [
            ("first write", AccessKind::CopyWrite, false),
            ("second write", AccessKind::CopyWrite, true),
            ("read first", AccessKind::CopyRead, true),
        ] {
            graph.pass(Pass {
                name: name.into(),
                scope: PassScope::View(1),
                pipeline: None,
                accesses: vec![Access::new(buffer.clone(), 0..16, kind)],
                external_side_effect,
                timing: TimingCategory::Effects,
            });
        }
        graph.dependency(0, 2).expect("select first writer");
        assert_eq!(
            graph.compile(1, &BTreeSet::new()).unwrap_err(),
            super::GraphError::AmbiguousProducer {
                pass: 2,
                resource: buffer.clone(),
            }
        );
        graph.dependency(2, 1).expect("read before second writer");
        let compiled = graph
            .compile(1, &BTreeSet::new())
            .expect("ordered versions");
        assert_eq!(compiled.pass_order, [0, 2, 1]);
    }
}

#[cfg(test)]
mod storage_tests;
