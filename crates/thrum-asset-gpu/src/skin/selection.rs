//! Device-free skinning path selection from capability facts and recorded wins.
use bytemuck::{Pod, Zeroable};
use thrum_render::{capabilities::DeviceCapabilities, contribution::SceneSurface};

/// Workgroup width of the compute skinning shader (`compute.wgsl`).
pub(crate) const COMPUTE_WORKGROUP_SIZE: u32 = 64;

/// Storage buffers bound by the compute skinning pass: source vertices, instance palette and
/// deformed output vertices.
pub(crate) const MIN_COMPUTE_STORAGE_BUFFERS: u32 = 3;

/// Per-vertex output written once by the compute skinning pass and read by every view and shadow
/// draw on the [`SkinningPath::ComputeOnce`] path.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct DeformedVertex {
    /// Deformed current model-space position.
    pub position: [f32; 3],
    /// Deformed previous model-space position for motion vectors.
    pub previous_position: [f32; 3],
    /// Octahedral-encoded deformed current model-space normal.
    pub oct_normal: [f32; 2],
    /// Material texture coordinates copied from the source vertex.
    pub uv: [f32; 2],
}

/// Which skinning path a scene asks the cooked asset contribution to prepare.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkinningRequest {
    /// Use the device's default path from its capability record and recorded win.
    #[default]
    Auto,
    /// Always skin in the vertex stage for each draw (the portable recipe).
    Vertex,
    /// Request skinning once in a compute pass; resolves to vertex skinning when compute support
    /// is absent, capability facts are unknown, or the device has no recorded win.
    ComputeOnce,
    /// Diagnostic: force skinning once on any device whose capability record supports the compute
    /// pass, bypassing the recorded-win gate (used for paired measurements and parity tests).
    ForceComputeOnce,
}

/// Resolved skinning path prepared for near and mid instances.
/// Far instances always skin from the pose texture in the vertex stage on either path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkinningPath {
    /// Skin in the vertex stage on each view and shadow draw.
    Vertex,
    /// Skin once per frame in a compute pass into a per-instance deformed vertex buffer, then
    /// draw that buffer in every view and shadow pass.
    ComputeOnce,
}

impl SkinningPath {
    /// Stable short label for diagnostics and cost records.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Vertex => "vertex",
            Self::ComputeOnce => "compute-once",
        }
    }
}

/// Why a request to skin once resolved to vertex skinning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkinningFallback {
    /// The capability record lacked adapter downlevel facts.
    UnknownCapabilities,
    /// The capability record lacked compute shader support or required storage/workgroup limits.
    UnsupportedCompute,
    /// No measured win is recorded for this device and backend.
    NoRecordedWin,
}

/// Outcome of resolving a [`SkinningRequest`] against capability facts without opening a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkinningSelection {
    /// The caller's request.
    pub requested: SkinningRequest,
    /// The resolved skinning path prepared for near and mid instances.
    pub path: SkinningPath,
    /// Reason when a request to skin once fell back to vertex skinning.
    pub reason: Option<SkinningFallback>,
}

/// Pure capability facts needed to resolve a skinning path without opening a device.
#[derive(Clone, Debug)]
pub struct SkinningCapabilities {
    /// Graphics backend reported by the adapter.
    pub backend: wgpu::Backend,
    /// Adapter device class.
    pub device_type: wgpu::DeviceType,
    /// Adapter downlevel flags; `None` when adapter facts are unknown.
    pub downlevel: Option<wgpu::DownlevelFlags>,
    /// Enabled device limits.
    pub limits: wgpu::Limits,
}

impl SkinningCapabilities {
    /// Extract capability facts from a prepared [`SceneSurface`].
    #[must_use]
    pub fn from_surface(surface: &SceneSurface<'_>) -> Self {
        Self {
            backend: surface.adapter.backend,
            device_type: surface.adapter.device_type,
            downlevel: surface.downlevel,
            limits: surface.limits.clone(),
        }
    }

    /// Extract capability facts from a [`DeviceCapabilities`] record.
    #[must_use]
    pub fn from_device_capabilities(caps: &DeviceCapabilities) -> Self {
        Self {
            backend: caps.adapter().backend,
            device_type: caps.adapter().device_type,
            downlevel: caps.downlevel(),
            limits: caps.limits().clone(),
        }
    }

    /// Whether the capability record proves everything the compute skinning pass requires.
    #[must_use]
    pub fn supports_compute_skinning(&self) -> bool {
        let Some(downlevel) = self.downlevel else {
            return false;
        };
        if !downlevel.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS) {
            return false;
        }
        let min_binding = size_of::<DeformedVertex>() as u64;
        self.limits.max_storage_buffers_per_shader_stage >= MIN_COMPUTE_STORAGE_BUFFERS
            && self.limits.max_compute_workgroup_size_x >= COMPUTE_WORKGROUP_SIZE
            && self.limits.max_compute_invocations_per_workgroup >= COMPUTE_WORKGROUP_SIZE
            && self.limits.max_compute_workgroups_per_dimension >= 1
            && self.limits.max_storage_buffer_binding_size >= min_binding
            && self.limits.max_vertex_buffers >= 1
            && self.limits.max_vertex_attributes >= 4
    }
}

/// Whether the given backend and device class has a recorded measured win for skinning once
/// under ANIMATION mechanism 5 (lower sum of skinning + skinned-draw GPU time on the views take
/// in two separate runs by more than the timer's resolution, with no frame-time collapse on
/// either the views take or the herd take).
///
/// WP4.5 paired two-run measurements on Apple M3 Max (Metal) and hardware Chrome (BrowserWebGpu)
/// did not show compute-once beating vertex skinning in both runs on either device, so both
/// keep vertex skinning as their default.
#[must_use]
pub const fn has_recorded_win(backend: wgpu::Backend, device_type: wgpu::DeviceType) -> bool {
    let _ = (backend, device_type);
    false
}

impl SkinningRequest {
    /// Parse a diagnostic override string (`"auto"`, `"vertex"`, `"compute-once"`,
    /// `"force-compute-once"`).
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "auto" => Some(Self::Auto),
            "vertex" => Some(Self::Vertex),
            "compute-once" => Some(Self::ComputeOnce),
            "force-compute-once" => Some(Self::ForceComputeOnce),
            _ => None,
        }
    }

    /// Resolve this request against `caps`, reading the recorded-win table for `caps`.
    #[must_use]
    pub fn resolve(self, caps: &SkinningCapabilities) -> SkinningSelection {
        self.resolve_with_win(caps, has_recorded_win(caps.backend, caps.device_type))
    }

    /// Resolve this request against `caps` with an explicit recorded-win flag (for pure tests).
    #[must_use]
    pub fn resolve_with_win(
        self,
        caps: &SkinningCapabilities,
        recorded_win: bool,
    ) -> SkinningSelection {
        match self {
            Self::Vertex => SkinningSelection {
                requested: self,
                path: SkinningPath::Vertex,
                reason: None,
            },
            Self::Auto | Self::ComputeOnce => {
                if caps.downlevel.is_none() {
                    SkinningSelection {
                        requested: self,
                        path: SkinningPath::Vertex,
                        reason: Some(SkinningFallback::UnknownCapabilities),
                    }
                } else if !caps.supports_compute_skinning() {
                    SkinningSelection {
                        requested: self,
                        path: SkinningPath::Vertex,
                        reason: Some(SkinningFallback::UnsupportedCompute),
                    }
                } else if !recorded_win {
                    SkinningSelection {
                        requested: self,
                        path: SkinningPath::Vertex,
                        reason: Some(SkinningFallback::NoRecordedWin),
                    }
                } else {
                    SkinningSelection {
                        requested: self,
                        path: SkinningPath::ComputeOnce,
                        reason: None,
                    }
                }
            }
            Self::ForceComputeOnce => {
                if caps.downlevel.is_none() {
                    SkinningSelection {
                        requested: self,
                        path: SkinningPath::Vertex,
                        reason: Some(SkinningFallback::UnknownCapabilities),
                    }
                } else if !caps.supports_compute_skinning() {
                    SkinningSelection {
                        requested: self,
                        path: SkinningPath::Vertex,
                        reason: Some(SkinningFallback::UnsupportedCompute),
                    }
                } else {
                    SkinningSelection {
                        requested: self,
                        path: SkinningPath::ComputeOnce,
                        reason: None,
                    }
                }
            }
        }
    }
}

/// View and shadow draws scheduled for one skinned instance on a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkinningInstancePlan {
    /// Whether this instance is in the far tier (pose-textured vertex skinning).
    pub far: bool,
    /// Drawn in the main camera view.
    pub main_view: bool,
    /// Number of secondary camera views (e.g. mirrors) drawing this instance.
    pub secondary_views: usize,
    /// Number of shadow cascades (main + secondary) drawing this instance.
    pub shadow_cascades: usize,
}

impl SkinningInstancePlan {
    /// Total render-pass draws for this instance across all views and shadow cascades.
    #[must_use]
    pub const fn total_draws(self) -> usize {
        (self.main_view as usize) + self.secondary_views + self.shadow_cascades
    }
}

/// Prepared frame skinning work derived from the resolved [`SkinningPath`] and active instances.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SkinningFramePlan {
    /// Near/mid instances skinned by the compute pass (each skinned once for the whole frame).
    pub compute_skin_dispatches: usize,
    /// Near/mid skinning evaluations across all passes (1 per active near/mid instance on
    /// `ComputeOnce`, 1 per draw on `Vertex`).
    pub near_mid_skin_evaluations: usize,
    /// Total near/mid render-pass draws across all views and shadow cascades.
    pub near_mid_draws: usize,
    /// Total far-tier draws skinned from the pose texture in the vertex stage.
    pub far_pose_texture_draws: usize,
}

impl SkinningFramePlan {
    /// Plan one frame's skinning evaluations for `instances` under `path`.
    #[must_use]
    pub fn build(path: SkinningPath, instances: &[SkinningInstancePlan]) -> Self {
        let mut plan = Self::default();
        for &instance in instances {
            let draws = instance.total_draws();
            if draws == 0 {
                continue;
            }
            if instance.far {
                // Far instances always skin from the pose texture in the vertex stage.
                plan.far_pose_texture_draws += draws;
                continue;
            }
            plan.near_mid_draws += draws;
            match path {
                SkinningPath::ComputeOnce => {
                    plan.compute_skin_dispatches += 1;
                    plan.near_mid_skin_evaluations += 1;
                }
                SkinningPath::Vertex => {
                    plan.near_mid_skin_evaluations += draws;
                }
            }
        }
        plan
    }
}
