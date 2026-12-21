//! Forward opaque depth and winning-primitive identity observation seam.
//!
//! Supplies the graph variant, admission checks, contribution code-range
//! forwarding, and caller-lent copy destination types for capturing the winning
//! forward depth (`Depth32Float`) and optional primitive code (`R32Uint`) after
//! the last opaque draw and before later effects, reconstruction or native work.

use std::fmt;

use super::{
    CompiledPass, DEPTH_FORMAT, MOTION_FORMAT, OffscreenTarget, PixelReadback, PreparedSynthetic,
    REACTIVE_FORMAT, RenderError, SCENE_FORMAT, SceneContext, SceneFamily, SceneGraphs,
    SyntheticTargetInputs, TargetResources,
};
use crate::capabilities::{DeviceCapabilities, Recipe};
use crate::contribution::SceneContribution;
use crate::graph::{
    Access, AccessKind, CompiledGraph, FrameGraph, PassBody, PassScope, PipelineKey,
    ResourceDescriptor, ResourceId, ResourceScope, TextureKind,
};
use crate::graph_record::ExecutableGraph;
use crate::pass_key::{PassKey, PipelineRole};
use crate::timing::GpuTimings;
use std::collections::BTreeSet;

/// Texture format of the winning opaque primitive code attachment (`R32Uint`).
pub const IDENTITY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Uint;

/// Number of colour targets required by the four-target identity continuation pass.
pub const IDENTITY_COLOR_TARGETS: u32 = 4;

/// Colour attachment formats of the four-target identity continuation pass in order.
pub const IDENTITY_COLOR_FORMATS: [wgpu::TextureFormat; 4] = [
    SCENE_FORMAT,
    MOTION_FORMAT,
    REACTIVE_FORMAT,
    IDENTITY_FORMAT,
];

/// Bytes per sample required by [`IDENTITY_COLOR_FORMATS`] under WebGPU/wgpu
/// alignment rules: 8 (`Rgba16Float`) + 4 (`Rg16Float`) + 1 (`R8Unorm`, aligned
/// to 4 for the next target -> 16) + 4 (`R32Uint`) = 20 bytes.
pub const IDENTITY_COLOR_BYTES_PER_SAMPLE: u32 = color_bytes_per_sample(&IDENTITY_COLOR_FORMATS);

/// Compute the WebGPU/wgpu per-sample colour attachment byte cost for
/// [`IDENTITY_COLOR_FORMATS`], aligning each format's offset to its required alignment.
const fn color_bytes_per_sample(formats: &[wgpu::TextureFormat]) -> u32 {
    let mut total = 0u32;
    let mut i = 0;
    while i < formats.len() {
        let (size, align) = match formats[i] {
            wgpu::TextureFormat::Rgba16Float => (8, 4),
            wgpu::TextureFormat::R8Unorm => (1, 1),
            _ => (4, 4),
        };
        let rem = total % align;
        if rem != 0 {
            total += align - rem;
        }
        total += size;
        i += 1;
    }
    total
}

/// Layers requested from the forward opaque pass before later effects or reconstruction.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ForwardObservationRequest {
    /// Copy the forward view's single-sample reversed `Depth32Float` attachment.
    pub depth: bool,
    /// Copy the winning opaque primitive's `R32Uint` code alongside depth.
    /// Requesting identity always includes depth.
    pub identity: bool,
}

impl ForwardObservationRequest {
    /// No forward observation requested; keeps the ordinary graph and usages.
    pub const NONE: Self = Self {
        depth: false,
        identity: false,
    };

    /// Request forward depth copy only (no identity target or draw changes).
    pub const DEPTH: Self = Self {
        depth: true,
        identity: false,
    };

    /// Request both forward depth and winning-primitive identity code copies.
    pub const DEPTH_AND_IDENTITY: Self = Self {
        depth: true,
        identity: true,
    };

    /// Whether any observation layer is requested.
    #[must_use]
    pub const fn any(self) -> bool {
        self.depth || self.identity
    }

    /// Whether depth is requested (explicitly or because identity includes depth).
    #[must_use]
    pub const fn wants_depth(self) -> bool {
        self.depth || self.identity
    }

    /// Whether identity is requested.
    #[must_use]
    pub const fn wants_identity(self) -> bool {
        self.identity
    }
}

/// Internal graph compilation mode for forward observation variants.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum ForwardObservationMode {
    /// Ordinary frame: no observation copy or identity continuation.
    #[default]
    None,
    /// Depth-only copy after the ordinary forward pass.
    Depth,
    /// Four-target identity continuation pass followed by depth and identity copies.
    DepthAndIdentity,
}

impl ForwardObservationMode {
    #[must_use]
    pub(crate) const fn copies_depth(self) -> bool {
        matches!(self, Self::Depth | Self::DepthAndIdentity)
    }

    #[must_use]
    pub(crate) const fn has_identity(self) -> bool {
        matches!(self, Self::DepthAndIdentity)
    }
}

/// Why a requested forward observation layer was declined before creating or running its variant.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ForwardObservationRefusal {
    /// The device's `max_color_attachments` limit is below the 4 targets identity requires.
    ColorAttachmentLimit {
        /// Enabled device limit.
        limit: u32,
        /// Required target count (4).
        required: u32,
    },
    /// The device's `max_color_attachment_bytes_per_sample` limit is below 20 bytes.
    ColorAttachmentBytesPerSample {
        /// Enabled device limit.
        limit: u32,
        /// Required bytes per sample (20).
        required: u32,
    },
    /// `R32Uint` lacks required `RENDER_ATTACHMENT | COPY_SRC` usages on this device.
    UnsupportedIdentityFormatUsage,
    /// `Depth32Float` lacks required `RENDER_ATTACHMENT | COPY_SRC` usages on this device.
    UnsupportedDepthFormatUsage,
    /// The forward pipeline layout exceeds enabled per-stage binding limits.
    PipelineLayoutLimit,
    /// At least one opaque contribution in the scene does not support the identity draw surface.
    UnsupportedOpaqueContributor,
    /// The target was not prepared with the requested observation variant.
    VariantNotPrepared,
    /// The caller's destination buffer is missing, misaligned, too small, or lacks `COPY_DST`.
    InvalidDestination,
    /// The frame's code-range grants are overlapping, zero-based, or do not match demands.
    InvalidCodeGrant,
}

impl fmt::Display for ForwardObservationRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ColorAttachmentLimit { limit, required } => write!(
                f,
                "forward identity requires {required} colour attachments, device allows {limit}"
            ),
            Self::ColorAttachmentBytesPerSample { limit, required } => write!(
                f,
                "forward identity requires {required} colour bytes per sample, device allows {limit}"
            ),
            Self::UnsupportedIdentityFormatUsage => write!(
                f,
                "R32Uint identity format lacks required RENDER_ATTACHMENT | COPY_SRC usages"
            ),
            Self::UnsupportedDepthFormatUsage => write!(
                f,
                "Depth32Float format lacks required RENDER_ATTACHMENT | COPY_SRC usages"
            ),
            Self::PipelineLayoutLimit => write!(
                f,
                "forward pipeline layout exceeds enabled per-stage binding limits"
            ),
            Self::UnsupportedOpaqueContributor => write!(
                f,
                "at least one opaque contribution does not support the forward identity surface"
            ),
            Self::VariantNotPrepared => write!(
                f,
                "target was not prepared with the requested forward observation variant"
            ),
            Self::InvalidDestination => write!(
                f,
                "forward observation destination buffer is missing, misaligned, too small or lacks COPY_DST"
            ),
            Self::InvalidCodeGrant => write!(
                f,
                "forward identity code grants are invalid, overlapping or do not match contributor demands"
            ),
        }
    }
}

impl std::error::Error for ForwardObservationRefusal {}

/// Admitted forward observation layers and refusal reasons for any declined layer.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ForwardObservationSelection {
    /// Depth copy is admitted.
    pub depth: bool,
    /// Reason depth was refused, if requested and not admitted.
    pub depth_refusal: Option<ForwardObservationRefusal>,
    /// Identity continuation and copy are admitted.
    pub identity: bool,
    /// Reason identity was refused, if requested and not admitted.
    pub identity_refusal: Option<ForwardObservationRefusal>,
}

/// Evaluate forward observation admission against explicit limits, format usages,
/// pipeline layout fit, and contributor support.
///
/// Refusing identity leaves a valid depth request available. Refusing depth
/// also refuses identity because winning identity requires depth.
#[must_use]
pub fn select_forward_observation(
    request: ForwardObservationRequest,
    limits: &wgpu::Limits,
    depth_allowed_usages: wgpu::TextureUsages,
    identity_allowed_usages: wgpu::TextureUsages,
    pipeline_layout_fits: bool,
    contributor_supports_identity: bool,
) -> ForwardObservationSelection {
    if !request.any() {
        return ForwardObservationSelection::default();
    }

    let required_usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
    let depth_refusal = if depth_allowed_usages.contains(required_usage) {
        None
    } else {
        Some(ForwardObservationRefusal::UnsupportedDepthFormatUsage)
    };
    let depth = depth_refusal.is_none();

    if !request.wants_identity() {
        return ForwardObservationSelection {
            depth,
            depth_refusal,
            identity: false,
            identity_refusal: None,
        };
    }

    let identity_refusal = if let Some(reason) = depth_refusal {
        Some(reason)
    } else if limits.max_color_attachments < IDENTITY_COLOR_TARGETS {
        Some(ForwardObservationRefusal::ColorAttachmentLimit {
            limit: limits.max_color_attachments,
            required: IDENTITY_COLOR_TARGETS,
        })
    } else if limits.max_color_attachment_bytes_per_sample < IDENTITY_COLOR_BYTES_PER_SAMPLE {
        Some(ForwardObservationRefusal::ColorAttachmentBytesPerSample {
            limit: limits.max_color_attachment_bytes_per_sample,
            required: IDENTITY_COLOR_BYTES_PER_SAMPLE,
        })
    } else if !identity_allowed_usages.contains(required_usage) {
        Some(ForwardObservationRefusal::UnsupportedIdentityFormatUsage)
    } else if !pipeline_layout_fits {
        Some(ForwardObservationRefusal::PipelineLayoutLimit)
    } else if !contributor_supports_identity {
        Some(ForwardObservationRefusal::UnsupportedOpaqueContributor)
    } else {
        None
    };

    ForwardObservationSelection {
        depth,
        depth_refusal,
        identity: identity_refusal.is_none(),
        identity_refusal,
    }
}

/// Evaluate forward observation admission against a generation's [`DeviceCapabilities`].
#[must_use]
pub fn select_forward_observation_for_capabilities(
    request: ForwardObservationRequest,
    capabilities: &DeviceCapabilities,
    pipeline_layout_fits: bool,
    contributor_supports_identity: bool,
) -> ForwardObservationSelection {
    let features = capabilities.features();
    let depth_usages = DEPTH_FORMAT
        .guaranteed_format_features(features)
        .allowed_usages;
    let identity_usages = IDENTITY_FORMAT
        .guaranteed_format_features(features)
        .allowed_usages;
    select_forward_observation(
        request,
        capabilities.limits(),
        depth_usages,
        identity_usages,
        pipeline_layout_fits,
        contributor_supports_identity,
    )
}

/// Pipeline target description for the four-target forward identity continuation pass.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ForwardIdentitySurface {
    /// Colour attachments in order: scene radiance, motion, reactive, and `R32Uint` code.
    pub color_formats: [wgpu::TextureFormat; 4],
    /// Reverse-Z depth format (`Depth32Float`), loaded from sky and built-in geometry.
    pub depth_format: wgpu::TextureFormat,
}

impl ForwardIdentitySurface {
    /// Standard four-target forward identity surface description.
    pub const STANDARD: Self = Self {
        color_formats: IDENTITY_COLOR_FORMATS,
        depth_format: DEPTH_FORMAT,
    };
}

/// Opaque producer-assigned key identifying one drawable primitive in a forward identity draw.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct ForwardIdentityPrimitiveKey {
    /// Opaque producer identifier.
    pub producer: u64,
    /// Opaque primitive identifier within that producer for this draw.
    pub primitive: u64,
}

/// One participating contributor's code demand for the selected main view's identity draw.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ForwardIdentityDemand {
    /// Number of nonzero codes needed (local indices `0..count`).
    pub count: u32,
    /// Opaque primitive key for each local index `0..count`, in local-index order.
    pub primitives: Vec<ForwardIdentityPrimitiveKey>,
}

impl ForwardIdentityDemand {
    /// Construct a validated demand whose primitive keys match `count`.
    ///
    /// # Panics
    /// Panics if `primitives.len()` exceeds `u32::MAX`.
    #[must_use]
    pub fn new(primitives: Vec<ForwardIdentityPrimitiveKey>) -> Self {
        let count = u32::try_from(primitives.len()).expect("identity demand fits u32");
        Self { count, primitives }
    }
}

/// Disjoint nonzero code range granted to one participating contributor for a frame.
///
/// Code `0` is reserved for sky (at clear depth) or unavailable (at occupied depth).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ForwardIdentityGrant {
    /// First nonzero code assigned to this participant (`>= 1`).
    pub base_code: u32,
    /// Number of codes granted (local indices `0..count` map to `base_code..base_code + count`).
    pub count: u32,
}

impl ForwardIdentityGrant {
    /// Validate that every grant has a nonzero base code, does not overflow `u32`,
    /// and that no two grants overlap.
    ///
    /// # Errors
    /// Returns [`ForwardObservationRefusal::InvalidCodeGrant`] on any violation.
    pub fn validate_disjoint(grants: &[Self]) -> Result<(), ForwardObservationRefusal> {
        let mut ranges = Vec::with_capacity(grants.len());
        for grant in grants {
            if grant.count == 0 {
                continue;
            }
            if grant.base_code == 0 {
                return Err(ForwardObservationRefusal::InvalidCodeGrant);
            }
            let end = grant
                .base_code
                .checked_add(grant.count)
                .ok_or(ForwardObservationRefusal::InvalidCodeGrant)?;
            ranges.push((grant.base_code, end));
        }
        ranges.sort_unstable_by_key(|&(start, _)| start);
        for pair in ranges.windows(2) {
            if pair[0].1 > pair[1].0 {
                return Err(ForwardObservationRefusal::InvalidCodeGrant);
            }
        }
        Ok(())
    }

    /// Pop one grant from the front of `grants` and verify its count and range.
    ///
    /// # Errors
    /// Returns [`ForwardObservationRefusal::InvalidCodeGrant`] if missing, mismatched or invalid.
    pub fn take_for_demand(
        grants: &mut &[Self],
        expected_count: u32,
    ) -> Result<Self, ForwardObservationRefusal> {
        let (first, rest) = grants
            .split_first()
            .ok_or(ForwardObservationRefusal::InvalidCodeGrant)?;
        if first.count != expected_count
            || (first.count > 0
                && (first.base_code == 0 || first.base_code.checked_add(first.count).is_none()))
        {
            return Err(ForwardObservationRefusal::InvalidCodeGrant);
        }
        *grants = rest;
        Ok(*first)
    }
}

/// Padded copy layout for one forward observation plane (`Depth32Float` or `R32Uint`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ForwardObservationPlaneLayout {
    /// Full attachment extent `[width, height]` copied into the destination buffer.
    pub extent: [u32; 2],
    /// Active rendered rectangle `[x, y, width, height]` inside `extent`.
    pub active_rect: [u32; 4],
    /// Padded bytes per row (multiple of `wgpu::COPY_BYTES_PER_ROW_ALIGNMENT`, 256).
    pub bytes_per_row: u32,
    /// Total bytes copied (`u64::from(bytes_per_row) * u64::from(extent[1])`).
    pub byte_size: u64,
    /// Texture format copied (`Depth32Float` or `R32Uint`).
    pub format: wgpu::TextureFormat,
}

impl ForwardObservationPlaneLayout {
    /// Compute the padded copy layout for a 4-byte-per-texel observation plane
    /// (`Depth32Float` or `R32Uint`).
    ///
    /// # Errors
    /// Returns [`ForwardObservationRefusal::InvalidDestination`] if extent is empty or overflows limits.
    pub fn new(
        extent: [u32; 2],
        active_rect: [u32; 4],
        format: wgpu::TextureFormat,
        limits: &wgpu::Limits,
    ) -> Result<Self, ForwardObservationRefusal> {
        let [width, height] = extent;
        if width == 0
            || height == 0
            || width > limits.max_texture_dimension_2d
            || height > limits.max_texture_dimension_2d
        {
            return Err(ForwardObservationRefusal::InvalidDestination);
        }
        let alignment = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let bytes_per_row = width
            .checked_mul(4)
            .and_then(|value| value.checked_add(alignment - 1))
            .map(|value| value / alignment * alignment)
            .ok_or(ForwardObservationRefusal::InvalidDestination)?;
        let byte_size = u64::from(bytes_per_row)
            .checked_mul(u64::from(height))
            .ok_or(ForwardObservationRefusal::InvalidDestination)?;
        if byte_size > limits.max_buffer_size {
            return Err(ForwardObservationRefusal::InvalidDestination);
        }
        Ok(Self {
            extent,
            active_rect,
            bytes_per_row,
            byte_size,
            format,
        })
    }

    /// Validate that `buffer` at `offset` can receive this plane copy.
    ///
    /// # Errors
    /// Returns [`ForwardObservationRefusal::InvalidDestination`] if usage, alignment or size fails.
    pub fn validate_destination(
        self,
        buffer: &wgpu::Buffer,
        offset: u64,
    ) -> Result<(), ForwardObservationRefusal> {
        if !buffer.usage().contains(wgpu::BufferUsages::COPY_DST)
            || !offset.is_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT)
        {
            return Err(ForwardObservationRefusal::InvalidDestination);
        }
        let end = offset
            .checked_add(self.byte_size)
            .ok_or(ForwardObservationRefusal::InvalidDestination)?;
        if end > buffer.size() {
            return Err(ForwardObservationRefusal::InvalidDestination);
        }
        Ok(())
    }
}

/// Caller-lent bounded copy destination for one selected main-view frame.
pub struct ForwardObservationDestination<'a> {
    /// Requested layers for this frame.
    pub request: ForwardObservationRequest,
    /// Destination buffer and byte offset for the full `Depth32Float` subresource copy.
    pub depth: Option<(&'a wgpu::Buffer, u64)>,
    /// Destination buffer and byte offset for the full `R32Uint` subresource copy.
    pub identity: Option<(&'a wgpu::Buffer, u64)>,
}

/// Per-frame observation inputs lent to [`super::PreparedSynthetic::encode_with_forward_observation`].
pub struct ForwardObservationFrame<'a> {
    /// Caller-lent bounded copy destination.
    pub destination: ForwardObservationDestination<'a>,
    /// Disjoint code ranges assigned to participating contributors for this frame.
    pub grants: &'a [ForwardIdentityGrant],
}

/// Outcome returned to the caller after admitting or refusing a frame's forward observation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ForwardObservationResult {
    /// Admitted layers and any refusal reasons.
    pub selection: ForwardObservationSelection,
    /// Full attachment extent `[width, height]`.
    pub attachment_extent: [u32; 2],
    /// Active drawn rectangle `[x, y, width, height]` inside `attachment_extent`.
    pub active_rect: [u32; 4],
    /// Copy layout for the depth plane, when depth was admitted and copied.
    pub depth: Option<ForwardObservationPlaneLayout>,
    /// Copy layout for the identity plane, when identity was admitted and copied.
    pub identity: Option<ForwardObservationPlaneLayout>,
}

/// Active validated copy targets bound into `SceneContext` for one encoded frame.
pub(crate) struct ActiveForwardObservation<'a> {
    pub(crate) depth: Option<(&'a wgpu::Buffer, u64, ForwardObservationPlaneLayout)>,
    pub(crate) identity: Option<(&'a wgpu::Buffer, u64, ForwardObservationPlaneLayout)>,
}

pub(super) struct ObservationVariant {
    pub(super) day_graphs: SceneGraphs<ExecutableGraph<SceneFamily>>,
    pub(super) night_graphs: Option<SceneGraphs<ExecutableGraph<SceneFamily>>>,
    pub(super) ids: TargetResources,
}

impl ObservationVariant {
    pub(super) fn graph(&self, draw_stars: bool, readback: bool) -> &ExecutableGraph<SceneFamily> {
        let graphs = self
            .night_graphs
            .as_ref()
            .filter(|_| draw_stars)
            .unwrap_or(&self.day_graphs);
        if readback {
            &graphs.readback
        } else {
            &graphs.scene
        }
    }

    pub(super) fn max_pipeline_pass_count(&self) -> usize {
        [Some(&self.day_graphs), self.night_graphs.as_ref()]
            .into_iter()
            .flatten()
            .flat_map(|graphs| [&graphs.scene, &graphs.readback])
            .map(|graph| graph.plan().pipeline_pass_count())
            .max()
            .unwrap_or(0)
    }
}

pub(super) struct ForwardObservationTarget {
    pub(super) selection: ForwardObservationSelection,
    pub(super) depth: Option<ObservationVariant>,
    pub(super) identity: Option<ObservationVariant>,
    pub(super) identity_texture: Option<(wgpu::Texture, wgpu::TextureView)>,
}

impl ForwardObservationTarget {
    pub(super) fn prepare(
        device: &wgpu::Device,
        prepared: &SyntheticTargetInputs,
        [width, height]: [u32; 2],
        capture_source: super::CaptureSource,
        selection: ForwardObservationSelection,
    ) -> Result<Option<Self>, RenderError> {
        if !selection.depth
            && selection.depth_refusal.is_none()
            && selection.identity_refusal.is_none()
        {
            return Ok(None);
        }
        let depth = if selection.depth {
            let obs = prepared.compile_graph_with_observation(
                width,
                height,
                capture_source,
                None,
                ForwardObservationMode::Depth,
            )?;
            Some(ObservationVariant {
                day_graphs: obs.day.bind(prepared)?,
                night_graphs: obs.night.map(|g| g.bind(prepared)).transpose()?,
                ids: obs.ids,
            })
        } else {
            None
        };
        let identity = if selection.identity {
            let obs = prepared.compile_graph_with_observation(
                width,
                height,
                capture_source,
                None,
                ForwardObservationMode::DepthAndIdentity,
            )?;
            Some(ObservationVariant {
                day_graphs: obs.day.bind(prepared)?,
                night_graphs: obs.night.map(|g| g.bind(prepared)).transpose()?,
                ids: obs.ids,
            })
        } else {
            None
        };
        let identity_texture = selection.identity.then(|| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("forward observation identity"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: IDENTITY_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            (texture, view)
        });
        Ok(Some(Self {
            selection,
            depth,
            identity,
            identity_texture,
        }))
    }
}

impl OffscreenTarget {
    /// Prepare a target armed for optional forward depth and/or winning-primitive
    /// identity observation. Unselected frames in an armed target still run the
    /// ordinary graph and retain transient day depth on Apple Tile.
    ///
    /// # Errors
    /// Refuses invalid extents or a foreign device, as [`Self::new`].
    pub fn with_forward_observation(
        device: &wgpu::Device,
        prepared: &PreparedSynthetic,
        width: u32,
        height: u32,
        capture_source: super::CaptureSource,
        request: ForwardObservationRequest,
        contributor_supports_identity: bool,
    ) -> Result<(Self, ForwardObservationSelection), RenderError> {
        let inputs = prepared.target_inputs();
        if !inputs.capabilities.matches(device) {
            return Err(RenderError::StaleTarget);
        }
        let selection =
            prepared.forward_observation_selection(request, contributor_supports_identity);
        let compiled = inputs.compile_graph(width, height, capture_source, None)?;
        let target = Self::from_compiled_graph_with_observation(
            device,
            &inputs,
            [width, height],
            capture_source,
            compiled,
            selection,
        )?;
        Ok((target, selection))
    }

    /// Forward observation layers admitted when this target was prepared.
    #[must_use]
    pub fn forward_observation_selection(&self) -> ForwardObservationSelection {
        self.observation
            .as_ref()
            .map_or_else(ForwardObservationSelection::default, |obs| obs.selection)
    }

    pub(crate) fn identity_view(&self) -> Option<&wgpu::TextureView> {
        self.observation
            .as_ref()?
            .identity_texture
            .as_ref()
            .map(|(_, view)| view)
    }

    pub(crate) fn identity_texture(&self) -> Option<&wgpu::Texture> {
        self.observation
            .as_ref()?
            .identity_texture
            .as_ref()
            .map(|(texture, _)| texture)
    }

    pub(super) fn graph_for(
        &self,
        readback: bool,
        mode: ForwardObservationMode,
    ) -> Result<(&ExecutableGraph<SceneFamily>, &TargetResources), RenderError> {
        match mode {
            ForwardObservationMode::None => Ok((self.graph(readback), &self.ids)),
            ForwardObservationMode::Depth => {
                let variant = self
                    .observation
                    .as_ref()
                    .and_then(|obs| obs.depth.as_ref())
                    .ok_or(RenderError::GraphPassMismatch)?;
                Ok((variant.graph(self.draw_stars, readback), &variant.ids))
            }
            ForwardObservationMode::DepthAndIdentity => {
                let variant = self
                    .observation
                    .as_ref()
                    .and_then(|obs| obs.identity.as_ref())
                    .ok_or(RenderError::GraphPassMismatch)?;
                Ok((variant.graph(self.draw_stars, readback), &variant.ids))
            }
        }
    }
}

impl SceneContext<'_> {
    pub(super) fn forward_identity(&mut self, pass: &CompiledPass) -> Result<(), RenderError> {
        self.prepared.encode_forward_identity(
            self.encoder,
            self.target,
            self.graph_ids,
            pass,
            self.timings.as_deref_mut(),
            self.contribution.as_deref(),
            self.exposure_side,
        )
    }

    pub(super) fn forward_observation_copy(&mut self) -> Result<(), RenderError> {
        let obs = self
            .observation
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?;
        let extent = self.target.extent();
        let copy_size = wgpu::Extent3d {
            width: extent[0],
            height: extent[1],
            depth_or_array_layers: 1,
        };
        if let Some((buffer, offset, layout)) = obs.depth {
            let depth_texture = self.target.depth.texture();
            self.encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: depth_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::DepthOnly,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset,
                        bytes_per_row: Some(layout.bytes_per_row),
                        rows_per_image: Some(extent[1]),
                    },
                },
                copy_size,
            );
        }
        if let Some((buffer, offset, layout)) = obs.identity {
            let identity_texture = self
                .target
                .identity_texture()
                .ok_or(RenderError::GraphPassMismatch)?;
            self.encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: identity_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset,
                        bytes_per_row: Some(layout.bytes_per_row),
                        rows_per_image: Some(extent[1]),
                    },
                },
                copy_size,
            );
        }
        Ok(())
    }
}

impl PreparedSynthetic {
    /// Collect code-range demands from participating opaque contributors for the
    /// next main-view forward identity draw, in original draw order.
    #[must_use]
    pub fn collect_forward_identity_demands(
        &self,
        target: &OffscreenTarget,
        contribution: &dyn SceneContribution,
    ) -> Vec<ForwardIdentityDemand> {
        let frame = self.contribution_frame(target.drawn);
        let mut demands = Vec::new();
        contribution.collect_forward_identity_demands(&frame, &mut demands);
        demands
    }

    /// Encode the scene with an optional caller-lent forward depth and/or identity
    /// copy destination.
    ///
    /// A refused identity layer leaves a valid depth request and the normal frame
    /// available. Unselected frames in an armed generation run the ordinary graph.
    ///
    /// # Errors
    /// Refuses a stale target/device generation, invalid readback or timing capacity.
    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors encode_contributed with an optional caller-lent observation destination"
    )]
    pub fn encode_with_forward_observation(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        generation: u64,
        target: &OffscreenTarget,
        timings: Option<&mut GpuTimings>,
        readback: Option<&mut PixelReadback>,
        contribution: Option<&mut (dyn SceneContribution + 'static)>,
        observation: Option<ForwardObservationFrame<'_>>,
    ) -> Result<ForwardObservationResult, RenderError> {
        self.encode_contributed_with_observation(
            encoder,
            generation,
            target,
            timings,
            readback,
            contribution,
            None,
            None,
            None,
            observation,
        )
    }

    /// Coordinator recording seam combining contributions, native providers (such as
    /// MetalFX), interface overlays and an optional caller-lent forward observation
    /// destination in one submission.
    ///
    /// # Errors
    /// Refuses a stale target/device generation, invalid readback or timing capacity.
    #[expect(
        clippy::too_many_arguments,
        reason = "coordinator recording seam uniting contributed, native, interface and observation paths"
    )]
    pub(crate) fn encode_contributed_with_observation(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        generation: u64,
        target: &OffscreenTarget,
        timings: Option<&mut GpuTimings>,
        readback: Option<&mut PixelReadback>,
        mut contribution: Option<&mut (dyn SceneContribution + 'static)>,
        native: Option<&super::NativeFrame>,
        segments: Option<&mut Vec<wgpu::CommandBuffer>>,
        interface: Option<&crate::sprite::interface::PreparedInterface>,
        observation: Option<ForwardObservationFrame<'_>>,
    ) -> Result<ForwardObservationResult, RenderError> {
        if let Some(readback) = readback.as_deref() {
            readback.check_target(target)?;
        }
        let attachment_extent = target.extent();
        let active_rect = target.forward_rect();
        let limits = self.capabilities.limits();
        let mut selection = ForwardObservationSelection::default();
        let mut depth_copy = None;
        let mut identity_copy = None;

        if let Some(frame) = observation {
            let request = frame.destination.request;
            if request.any() {
                let armed = target.forward_observation_selection();
                if request.wants_depth() {
                    if !armed.depth {
                        selection.depth_refusal = Some(
                            armed
                                .depth_refusal
                                .unwrap_or(ForwardObservationRefusal::VariantNotPrepared),
                        );
                    } else if let Some((buffer, offset)) = frame.destination.depth {
                        match ForwardObservationPlaneLayout::new(
                            attachment_extent,
                            active_rect,
                            DEPTH_FORMAT,
                            limits,
                        )
                        .and_then(|layout| {
                            layout.validate_destination(buffer, offset)?;
                            Ok(layout)
                        }) {
                            Ok(layout) => {
                                selection.depth = true;
                                depth_copy = Some((buffer, offset, layout));
                            }
                            Err(reason) => {
                                selection.depth_refusal = Some(reason);
                            }
                        }
                    } else {
                        selection.depth_refusal =
                            Some(ForwardObservationRefusal::InvalidDestination);
                    }
                }

                if request.wants_identity() {
                    if let Some(reason) = selection.depth_refusal {
                        selection.identity_refusal = Some(reason);
                    } else if !armed.identity {
                        selection.identity_refusal = Some(
                            armed
                                .identity_refusal
                                .unwrap_or(ForwardObservationRefusal::VariantNotPrepared),
                        );
                    } else if contribution
                        .as_deref()
                        .is_some_and(|c| !c.supports_forward_identity())
                    {
                        selection.identity_refusal =
                            Some(ForwardObservationRefusal::UnsupportedOpaqueContributor);
                    } else if let Some((buffer, offset)) = frame.destination.identity {
                        let layout_result = ForwardObservationPlaneLayout::new(
                            attachment_extent,
                            active_rect,
                            IDENTITY_FORMAT,
                            limits,
                        )
                        .and_then(|layout| {
                            layout.validate_destination(buffer, offset)?;
                            if let Some((depth_buf, depth_off, depth_layout)) = depth_copy
                                && *depth_buf == *buffer
                            {
                                let depth_end = depth_off + depth_layout.byte_size;
                                let id_end = offset + layout.byte_size;
                                if depth_off < id_end && offset < depth_end {
                                    return Err(ForwardObservationRefusal::InvalidDestination);
                                }
                            }
                            ForwardIdentityGrant::validate_disjoint(frame.grants)?;
                            Ok(layout)
                        });
                        match layout_result {
                            Ok(layout) => {
                                let grant_result = if let Some(contrib) =
                                    contribution.as_deref_mut()
                                {
                                    let mut remaining = frame.grants;
                                    match contrib.apply_forward_identity_grants(&mut remaining) {
                                        Ok(()) if remaining.is_empty() => Ok(()),
                                        Ok(()) => {
                                            contrib.clear_forward_identity_grants();
                                            Err(ForwardObservationRefusal::InvalidCodeGrant)
                                        }
                                        Err(reason) => {
                                            contrib.clear_forward_identity_grants();
                                            Err(reason)
                                        }
                                    }
                                } else if frame.grants.is_empty() {
                                    Ok(())
                                } else {
                                    Err(ForwardObservationRefusal::InvalidCodeGrant)
                                };
                                match grant_result {
                                    Ok(()) => {
                                        selection.identity = true;
                                        identity_copy = Some((buffer, offset, layout));
                                    }
                                    Err(reason) => {
                                        selection.identity_refusal = Some(reason);
                                    }
                                }
                            }
                            Err(reason) => {
                                selection.identity_refusal = Some(reason);
                            }
                        }
                    } else {
                        selection.identity_refusal =
                            Some(ForwardObservationRefusal::InvalidDestination);
                    }
                }
            }
        }

        if !selection.identity
            && let Some(contrib) = contribution.as_deref_mut()
        {
            contrib.clear_forward_identity_grants();
        }

        let active_observation =
            (depth_copy.is_some() || identity_copy.is_some()).then_some(ActiveForwardObservation {
                depth: depth_copy,
                identity: identity_copy,
            });
        self.encode_inner(
            encoder,
            generation,
            target,
            timings,
            readback,
            contribution,
            native,
            segments,
            interface,
            active_observation,
        )?;
        Ok(ForwardObservationResult {
            selection,
            attachment_extent,
            active_rect,
            depth: depth_copy.map(|(_, _, layout)| layout),
            identity: identity_copy.map(|(_, _, layout)| layout),
        })
    }
}

/// Whether a separate memoryless day-depth allocation is created for ordinary
/// day frames while night or armed observation uses the stored depth texture.
#[must_use]
pub(crate) fn allocates_separate_day_depth(
    recipe: Recipe,
    has_night: bool,
    armed_observation_depth: bool,
    day_scene: &CompiledGraph,
    day_readback: &CompiledGraph,
    depth: &ResourceId,
) -> bool {
    recipe == Recipe::AppleTile
        && (has_night || armed_observation_depth)
        && day_scene.memoryless_eligible(depth)
        && day_readback.memoryless_eligible(depth)
}

/// Append the four-target `PassKey::ForwardIdentity` continuation pass after `forward`,
/// loading scene, motion, reactive and depth and clearing only the new `R32Uint` identity target.
pub(crate) fn append_forward_identity_pass(
    graph: &mut FrameGraph,
    prepared_keys: &mut BTreeSet<PipelineKey>,
    base_key: PipelineKey,
    extent: [u32; 2],
    forward: usize,
    attachments: [&ResourceId; 4],
    extra_reads: Vec<Access>,
) -> Result<(ResourceId, usize), RenderError> {
    let [depth, scene, motion, reactive] = attachments;
    let [width, height] = extent;
    let identity = graph.resource(
        ResourceDescriptor::Texture {
            dimension: TextureKind::D2,
            width,
            height,
            layers: 1,
            mips: 1,
            samples: 1,
            format: IDENTITY_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        },
        ResourceScope::Transient,
    )?;
    let mut identity_accesses = extra_reads;
    identity_accesses.extend([
        Access {
            view: None,
            resource: depth.clone(),
            range: 0..1,
            kind: AccessKind::AttachmentLoad,
            store: false,
        },
        Access {
            view: None,
            resource: scene.clone(),
            range: 0..1,
            kind: AccessKind::AttachmentLoad,
            store: true,
        },
        Access {
            view: None,
            resource: motion.clone(),
            range: 0..1,
            kind: AccessKind::AttachmentLoad,
            store: true,
        },
        Access {
            view: None,
            resource: reactive.clone(),
            range: 0..1,
            kind: AccessKind::AttachmentLoad,
            store: false,
        },
        Access {
            view: None,
            resource: identity.clone(),
            range: 0..1,
            kind: AccessKind::AttachmentClear,
            store: false,
        },
    ]);
    let key = PipelineRole::ForwardIdentity.key(base_key);
    prepared_keys.insert(key);
    let pass = graph.declare(
        PassKey::ForwardIdentity,
        PassBody {
            scope: PassScope::View(1),
            pipeline: Some(key),
            accesses: identity_accesses,
            external_side_effect: true,
        },
    );
    graph.dependency(forward, pass)?;
    Ok((identity, pass))
}

/// Append `PassKey::ForwardObservationCopy` reading `depth` (and optional `identity`)
/// after `last_opaque` into imported `COPY_DST` staging buffers.
pub(crate) fn append_forward_observation_copy_pass(
    graph: &mut FrameGraph,
    extent: [u32; 2],
    limits: &wgpu::Limits,
    last_opaque: usize,
    depth: &ResourceId,
    identity: Option<&ResourceId>,
) -> Result<usize, RenderError> {
    let layout = ForwardObservationPlaneLayout::new(
        extent,
        [0, 0, extent[0], extent[1]],
        DEPTH_FORMAT,
        limits,
    )
    .map_err(|_| RenderError::TargetExtent)?;
    let depth_dst = graph.resource(
        ResourceDescriptor::Buffer {
            bytes: layout.byte_size,
            usage: wgpu::BufferUsages::COPY_DST,
        },
        ResourceScope::Imported { initialized: false },
    )?;
    let mut copy_accesses = vec![
        Access::new(depth.clone(), 0..1, AccessKind::CopyRead),
        Access::new(depth_dst, 0..layout.byte_size, AccessKind::CopyWrite),
    ];
    if let Some(identity) = identity {
        let identity_dst = graph.resource(
            ResourceDescriptor::Buffer {
                bytes: layout.byte_size,
                usage: wgpu::BufferUsages::COPY_DST,
            },
            ResourceScope::Imported { initialized: false },
        )?;
        copy_accesses.extend([
            Access::new(identity.clone(), 0..1, AccessKind::CopyRead),
            Access::new(identity_dst, 0..layout.byte_size, AccessKind::CopyWrite),
        ]);
    }
    let copy = graph.declare(
        PassKey::ForwardObservationCopy,
        PassBody {
            scope: PassScope::View(1),
            pipeline: None,
            accesses: copy_accesses,
            external_side_effect: true,
        },
    );
    graph.dependency(last_opaque, copy)?;
    Ok(copy)
}

#[cfg(test)]
mod tests;
