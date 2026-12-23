//! Screen-space optics capture and receiver admission.
pub(crate) mod mirror;
mod quality;
mod regions;
pub(super) use quality::settings as quality_settings;

use bytemuck::{Pod, Zeroable};
use std::sync::{Arc, Mutex};

pub(super) const FILM_REFLECTION_REACH: f32 = 24.0;
use thrum_render::{
    atmosphere::EnvironmentProducts,
    binding,
    contribution::{
        AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, ContributionFrame, EffectCadence,
        QualitySettings, SceneSurface,
    },
};
use thrum_sea_model::Spectrum;
use thrum_water_model::Map;

const PASS: &str = "water gather";
const IMAGE_FORMATS: &[wgpu::TextureFormat] = &[
    wgpu::TextureFormat::Rgba16Float,
    wgpu::TextureFormat::R32Float,
];
const GRID_WIDTH: usize = 32;
const GRID_HEIGHT: usize = 18;
const SOURCE: u32 = 1 << 31;
const SHALLOW: u32 = 1 << 30;
const UNDER: u32 = 1 << 29;

/// Maximum number of opaque body boxes read by one water contribution.
const BODY_CAPACITY: usize = 16;

/// Diagnostic readback of the submitted fall gather's inputs.
#[derive(Clone, Default)]
pub struct GatherTap(Arc<Mutex<Option<wgpu::Buffer>>>);

impl GatherTap {
    /// Each rendered pixel has two vectors: scene RGBA, then reverse-Z depth
    /// in the first lane. The gather writes only pixels in its source regions.
    ///
    /// # Panics
    /// If the diagnostic tap's lock was poisoned.
    #[must_use]
    pub fn buffer(&self) -> Option<wgpu::Buffer> {
        self.0.lock().expect("fall gather tap").clone()
    }

    fn allocate(surface: &SceneSurface<'_>) -> Option<wgpu::Buffer> {
        let [width, height] = surface.render_capacity?;
        let size = u64::from(width) * u64::from(height) * size_of::<[f32; 8]>() as u64;
        (size > 0
            && size <= surface.limits.max_storage_buffer_binding_size
            && size <= surface.limits.max_buffer_size)
            .then(|| {
                surface.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("fall gather inputs"),
                    size,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                })
            })
    }

    pub(super) fn publish(&self, buffer: Option<wgpu::Buffer>) {
        *self.0.lock().expect("fall gather tap") = buffer;
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct MirrorRoughness {
    tail_rms_floor: f64,
    shortest_height: f64,
}

impl MirrorRoughness {
    pub(super) fn new(spectrum: &Spectrum, chop: f64, shortest_height: f32) -> Self {
        let deformation = std::iter::once(spectrum.long.as_slice())
            .chain(
                spectrum
                    .cascades
                    .iter()
                    .map(thrum_sea_model::Cascade::components),
            )
            .map(|band| thrum_sea_model::contraction_bound(band, chop).unwrap_or(f64::INFINITY))
            .sum::<f64>();
        Self::from_deformation(deformation, spectrum.tail_slope_variance, shortest_height)
    }

    pub(super) fn from_deformation(deformation: f64, tail: f64, shortest_height: f32) -> Self {
        // Filtered differentials are convex combinations, with each gain at
        // most one. Leave room for FFT and half-float reconstruction.
        let deformation = if deformation > 0.0 {
            deformation.mul_add(1.05, 0.002)
        } else {
            deformation
        };
        // In world space, the isotropic tail variance cannot shrink by more
        // than the largest stretch of the horizontal Jacobian. When the
        // shader clamps its determinant, use the adjugate's smaller axis.
        let minimum_transform =
            (1.0 / (1.0 + deformation)).min((1.0 - deformation).max(0.0) / 0.05);
        // The other variance terms can only add to the tail in exact arithmetic.
        Self {
            tail_rms_floor: tail.sqrt() * minimum_transform,
            shortest_height: f64::from(shortest_height),
        }
    }

    pub(super) fn with_foam(mut self, enabled: bool) -> Self {
        // Whitewater can leave as little as 35% of the slope variance.
        if enabled {
            self.tail_rms_floor *= 0.35_f64.sqrt();
        }
        self
    }

    fn can_mirror(self, gain: f64, depth: f64, limit: f32) -> bool {
        // The depth limiter adds nonnegative swash depth. Omitting that
        // allowance gives a lower bound on the shader's shortest-band gain.
        let gain = if self.shortest_height > 0.0 {
            gain.min(0.6 * depth.max(0.0) / self.shortest_height)
        } else {
            gain
        };
        self.tail_rms_floor * gain <= 1.001 * f64::from(limit)
    }
}

/// The optical coefficients and screen-space trace budget for a water type.
#[derive(Clone, Copy, Debug)]
pub struct Optics {
    /// Paths prepared by this water type.
    pub paths: OpticsPaths,
    /// RGB extinction in inverse metres along a viewed path.
    pub extinction: [f32; 3],
    /// RGB attenuation in inverse metres for incident light above a receiver.
    pub downwelling: [f32; 3],
    /// Maximum reflected path in metres.
    pub reflection_reach: f32,
    /// Largest resolved normal tilt admitted by body tracing, in degrees.
    pub slope_allowance: f32,
    /// Scene reflection fades out by this unresolved RMS slope.
    pub mirror_limit: f32,
}

// Removing the gather on open water must preserve the default column.
// Supply its constant coefficients without a bind group or scene copy.
pub(super) static DEEP_COLUMN: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    let water = Optics::default();
    let [r, g, b] = water.extinction;
    let [x, y, z] = water.downwelling;
    format!(
        "const DEEP_EXTINCTION = vec3f({r:?}, {g:?}, {b:?});\n\
         const DEEP_DOWNWELLING = vec3f({x:?}, {y:?}, {z:?});\n{}\n{}",
        include_str!("optics/column.wgsl"),
        include_str!("optics/disabled.wgsl"),
    )
});

impl Default for Optics {
    fn default() -> Self {
        Self {
            paths: OpticsPaths::ALL,
            extinction: [0.62, 0.27, 0.20],
            downwelling: [0.34, 0.16, 0.11],
            reflection_reach: 64.0,
            slope_allowance: 20.0,
            mirror_limit: 0.045,
        }
    }
}

/// Admission of the three paths that share an opaque gather.
#[derive(Clone, Copy, Debug, Default)]
pub struct OpticsPaths {
    /// Transmit unregistered opaque scenery in shallow water.
    pub see_through: bool,
    /// Trace reflections of unregistered opaque scenery.
    pub scene_reflection: bool,
    /// Trace reflection and transmission for registered bodies.
    pub body_optics: bool,
}

impl OpticsPaths {
    /// Prepare every gather path.
    pub const ALL: Self = Self {
        see_through: true,
        scene_reflection: true,
        body_optics: true,
    };

    pub(crate) fn any(self) -> bool {
        self.see_through || self.scene_reflection || self.body_optics
    }

    pub(crate) fn shader(self) -> String {
        let Self {
            see_through,
            scene_reflection,
            body_optics,
        } = self;
        format!(
            "const SEE_THROUGH_WATER: bool = {see_through};\n\
             const SCENE_REFLECTION: bool = {scene_reflection};\n\
             const BODY_OPTICS: bool = {body_optics};\n"
        )
    }
}

impl Optics {
    fn sight_depth(self) -> f32 {
        -0.01_f32.ln() / self.extinction.into_iter().fold(f32::INFINITY, f32::min)
    }

    pub(super) fn valid(self) -> bool {
        self.extinction
            .into_iter()
            .all(|c| (0.001..=100.0).contains(&c))
            && self
                .downwelling
                .into_iter()
                .all(|c| (0.0..=100.0).contains(&c))
            && (1.0..=256.0).contains(&self.reflection_reach)
            && (1.0..=30.0).contains(&self.slope_allowance)
            && (0.001..=0.2).contains(&self.mirror_limit)
    }
}

/// A world box of opaque geometry that water may reflect or see through.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct BodyBounds {
    min: [f32; 4],
    max: [f32; 4],
}

impl BodyBounds {
    /// Admit finite, ordered world-space corners.
    #[must_use]
    pub fn new(min: [f32; 3], max: [f32; 3]) -> Option<Self> {
        (0..3)
            .all(|axis| min[axis].is_finite() && max[axis].is_finite() && min[axis] <= max[axis])
            .then(|| Self {
                min: [min[0], min[1], min[2], 0.0],
                max: [max[0], max[1], max[2], 0.0],
            })
    }

    pub(super) fn fall(min: [f32; 3], max: [f32; 3]) -> Option<Self> {
        let mut bounds = Self::new(min, max)?;
        bounds.min[3] = 1.0;
        Some(bounds)
    }
}

/// A dry interior that displaces the mapped surface. Its producer draws
/// any liquid inside the walls. The bounds travel with the hull.
#[derive(Clone, Copy, Debug)]
pub struct Cavity {
    centre: [f32; 3],
    half: [f32; 3],
    local: glam::Quat,
}

impl Cavity {
    /// Centre in world metres, positive half dimensions in local metres,
    /// and unit rotation from local axes to world axes.
    #[must_use]
    pub fn new(centre: [f32; 3], half: [f32; 3], rotation: glam::Quat) -> Option<Self> {
        (centre.into_iter().all(f32::is_finite)
            && half.into_iter().all(|h| h.is_finite() && h > 0.0)
            && rotation.is_finite()
            && rotation.is_normalized())
        .then(|| Self {
            centre,
            half,
            local: rotation.normalize().conjugate(),
        })
    }

    fn pack(self, inputs: &mut Inputs, index: usize) {
        let bounds = &mut inputs.bodies[index];
        bounds.min[..3].copy_from_slice(&self.centre);
        bounds.max[..3].copy_from_slice(&self.half);
        inputs.sources[index] = self.local.to_array().map(f32::to_bits);
        inputs.trace_budget[3] |= 1u32 << index;
    }
}

/// A frame's opaque bounds, written by the producer of the corresponding geometry.
#[derive(Clone, Default)]
pub struct OpticsBodies(Arc<Mutex<PublishedBodies>>);

#[derive(Default)]
struct PublishedBodies {
    boxes: Vec<BodyBounds>,
    cavities: Vec<Cavity>,
    motion: Vec<crate::underwater::history::HullHistory>,
}

impl OpticsBodies {
    /// Replace the complete visible body set in publication order.
    /// Returns false and keeps the previous set when capacity is exceeded.
    /// # Panics
    /// Panics if the writer previously poisoned the body lock.
    pub fn publish(&self, boxes: &[BodyBounds]) -> bool {
        if boxes.len() > BODY_CAPACITY {
            return false;
        }
        let mut published = self.0.lock().expect("water optics bodies");
        published.boxes.clear();
        published.boxes.extend_from_slice(boxes);
        published.cavities.clear();
        published.motion.clear();
        true
    }

    /// Publish bounds and the current-world to previous-world transforms of
    /// the same rigid draws. A missing transform describes a stationary box.
    /// Returns false and retains the former set when capacity is exceeded.
    /// # Panics
    /// If the body lock was poisoned.
    pub fn publish_rigid(&self, boxes: &[(BodyBounds, Option<glam::Mat4>)]) -> bool {
        self.publish_hulls(boxes, &[])
    }

    /// Publish the opaque rigid draws and their dry interiors atomically.
    /// They share the fixed body budget. An overfull set is rejected intact.
    /// # Panics
    /// If the writer previously poisoned the body lock.
    pub fn publish_hulls(
        &self,
        boxes: &[(BodyBounds, Option<glam::Mat4>)],
        cavities: &[Cavity],
    ) -> bool {
        if boxes.len().saturating_add(cavities.len()) > BODY_CAPACITY {
            return false;
        }
        let mut published = self.0.lock().expect("water optics bodies");
        published.boxes.clear();
        published.cavities.clear();
        published.cavities.extend_from_slice(cavities);
        published.motion.clear();
        for &(bounds, before_from_world) in boxes {
            published.boxes.push(bounds);
            if let Some(transform) = before_from_world.filter(glam::Mat4::is_finite) {
                published
                    .motion
                    .push(crate::underwater::history::HullHistory {
                        low: bounds.min,
                        high: bounds.max,
                        before_from_world: transform.to_cols_array_2d(),
                    });
            }
        }
        true
    }

    pub(crate) fn copy_hull_history(
        &self,
        out: &mut [crate::underwater::history::HullHistory],
    ) -> u32 {
        let published = self.0.lock().expect("water optics bodies");
        let count = published.motion.len();
        out[..count].copy_from_slice(&published.motion);
        u32::try_from(count).expect("bounded water bodies")
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Inputs {
    extinction_sight: [f32; 4],
    downwelling_mirror: [f32; 4],
    reach_slope_scene: [f32; 4],
    dispatch: [u32; 4],
    film_sources: [u32; 4],
    // The first pair is the shaft image extent. The third word marks fall
    // sources in the shared opaque-box admission mask.
    shaft_extent: [u32; 4],
    trace_budget: [u32; 4],
    inverse_raster_view_proj: [[f32; 4]; 4],
    mask: [[[u32; 4]; GRID_WIDTH / 4]; GRID_HEIGHT],
    bodies: [BodyBounds; BODY_CAPACITY],
    sources: [[u32; 4]; BODY_CAPACITY],
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent per-frame admissions of the gather, set from different sources"
)]
pub(super) struct Gather {
    profile: Optics,
    pub(super) buffer: wgpu::Buffer,
    pub(super) witness: Option<wgpu::Buffer>,
    group: wgpu::BindGroup,
    pipeline: thrum_render::runtime::ComputePipeline,
    fields: regions::Shallows,
    dispatch: [u32; 2],
    pub(super) surface: bool,
    pub(super) underwater: bool,
    pub(super) under: bool,
    /// The profile asks for a scene mirror and the quality selection draws none, so the
    /// screen trace stands in for it on rippled water.
    pub(super) mirror_stand_in: bool,
}

pub(super) fn declaration() -> AfterOpaquePass {
    AfterOpaquePass {
        name: PASS.into(),
        kind: AfterOpaqueKind::Compute,
        cadence: EffectCadence::EveryFrame,
        accesses: Vec::new(),
        depth: true,
        write_depth: false,
        refraction: false,
        images: AfterOpaqueImages::Capture(IMAGE_FORMATS),
    }
}

pub(super) fn sampled(producer: usize) -> AfterOpaqueImages {
    AfterOpaqueImages::Sample { producer, count: 2 }
}

pub(super) fn uniform(stages: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    binding::uniform(14, stages, size_of::<Inputs>() as u64)
}

pub(super) fn entry(buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding: 14,
        resource: buffer.as_entire_binding(),
    }
}

impl Gather {
    pub(super) fn paths(&self) -> OpticsPaths {
        self.profile.paths
    }

    pub(super) fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }

    pub(super) fn new(
        surface: &SceneSurface<'_>,
        environment: &EnvironmentProducts,
        profile: Optics,
        library: &str,
        underwater: bool,
        (surface_optics, falls): (bool, bool),
        tap: Option<&GatherTap>,
    ) -> Self {
        let device = surface.device;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water gather regions"),
            size: size_of::<Inputs>() as u64,
            usage: wgpu::BufferUsages::UNIFORM
                | wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let witness = tap
            .filter(|_| falls)
            .and_then(|_| GatherTap::allocate(surface));
        let mut entries = vec![uniform(wgpu::ShaderStages::COMPUTE)];
        let mut bindings = vec![entry(&buffer)];
        if let Some(witness) = &witness {
            entries.push(binding::storage(15, wgpu::ShaderStages::COMPUTE, false, 0));
            bindings.push(wgpu::BindGroupEntry {
                binding: 15,
                resource: witness.as_entire_binding(),
            });
        }
        let regions = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water gather regions"),
            entries: &entries,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water gather regions"),
            layout: &regions,
            entries: &bindings,
        });
        let inputs = declaration().input_layout(device);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(PASS),
            bind_group_layouts: &[
                Some(surface.view_layout),
                Some(&inputs),
                Some(&environment.layout),
                Some(&regions),
            ],
            immediate_size: 0,
        });
        let mut source = library.to_owned()
            + super::VIEW_RECORDS
            + include_str!("optics/regions.wgsl")
            + include_str!("optics/gather.wgsl");
        let entry_point = if falls {
            source.push_str(include_str!("falls/gather.wgsl"));
            "gather_falls"
        } else {
            "gather"
        };
        source.push_str(if falls && witness.is_some() {
            include_str!("falls/gather_witness.wgsl")
        } else {
            "fn record_fall_gather(_pixel: vec2<u32>, _colour: vec4<f32>, _depth: f32) {}"
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(PASS),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some(PASS),
            layout: Some(&layout),
            module: &shader,
            entry_point: Some(entry_point),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self {
            profile,
            buffer,
            witness,
            group,
            pipeline,
            fields: regions::Shallows::default(),
            dispatch: [0; 2],
            underwater,
            surface: surface_optics,
            under: false,
            mirror_stand_in: false,
        }
    }

    pub(super) fn record(
        &mut self,
        queue: &wgpu::Queue,
        frame: &ContributionFrame,
        map: Option<&Map>,
        (opaque, falls): (&OpticsBodies, &[BodyBounds]),
        water_level: f64,
        displacement: [f32; 2],
        roughness: MirrorRoughness,
        underwater_admitted: bool,
        film: Option<BodyBounds>,
        shaft_extent: [u32; 2],
        quality: Option<&QualitySettings>,
    ) {
        let published = opaque.0.lock().expect("water optics bodies");
        let boxes = &published.boxes;
        let mut reflectors = [BodyBounds::zeroed(); BODY_CAPACITY];
        let bounds = if !self.surface || !self.profile.paths.body_optics {
            &[][..]
        } else if falls.is_empty() {
            boxes.as_slice()
        } else {
            let count = boxes.len().min(BODY_CAPACITY);
            reflectors[..count].copy_from_slice(&boxes[..count]);
            let added = falls
                .len()
                .min(BODY_CAPACITY - count - published.cavities.len());
            reflectors[count..count + added].copy_from_slice(&falls[..added]);
            &reflectors[..count + added]
        };
        let budget = quality::Budget::read(self.profile, quality);
        let mut inputs = self.fields.inputs(
            budget,
            frame,
            map.filter(|_| self.surface),
            bounds,
            water_level,
            displacement,
            roughness,
            film,
        );
        // The high slots carry interior transforms. They are never opaque
        // sources and survive turning off body reflections.
        for (i, cavity) in published.cavities.iter().enumerate() {
            cavity.pack(&mut inputs, BODY_CAPACITY - 1 - i);
        }
        inputs.shaft_extent[..2].copy_from_slice(&shaft_extent);
        inputs.trace_budget[2] = u32::from(self.mirror_stand_in);
        self.under = underwater_admitted;
        if self.under {
            inputs.dispatch = [0, 0, frame.render_extent[0], frame.render_extent[1]];
            for row in &mut inputs.mask {
                for cell in row.iter_mut().flatten() {
                    *cell |= SOURCE | UNDER;
                }
            }
        }
        // Dispatch on the radiance lattice. Each active invocation also
        // writes the distances of its full-resolution source pixels.
        let divisor = budget.gather_divisor;
        let [x, y, width, height] = inputs.dispatch;
        let low = [x / divisor, y / divisor];
        let high = [
            (x + width).div_ceil(divisor),
            (y + height).div_ceil(divisor),
        ];
        inputs.dispatch = [low[0], low[1], high[0] - low[0], high[1] - low[1]];
        self.dispatch = [
            inputs.dispatch[2].div_ceil(8),
            inputs.dispatch[3].div_ceil(8),
        ];
        queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&inputs));
    }

    pub(super) fn runs(&self) -> bool {
        self.dispatch[0] != 0 && self.dispatch[1] != 0
    }

    pub(super) fn encode(&self, pass: &mut wgpu::ComputePass<'_>, environment: &wgpu::BindGroup) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(2, environment, &[]);
        pass.set_bind_group(3, &self.group, &[]);
        pass.dispatch_workgroups(self.dispatch[0], self.dispatch[1], 1);
    }

    pub(super) fn bytes(&self) -> u64 {
        self.buffer.size()
    }
}

#[cfg(test)]
mod tests {
    use super::{BodyBounds, Inputs};
    use thrum_test_support::{record, records};

    impl records::Kind for BodyBounds {
        const KIND: Option<records::RecordScalar> = None;
    }

    #[test]
    fn optics_regions_keep_the_host_record_layout() {
        let shader = include_str!("optics/regions.wgsl")
            .split_once("@group(3)")
            .expect("records")
            .0;
        records::named(
            "water optics regions",
            shader,
            &[
                record!(BodyBounds as "OpticsBody", min as "low", max as "high"),
                record!(
                    Inputs as "OpticsInputs",
                    extinction_sight,
                    downwelling_mirror,
                    reach_slope_scene,
                    dispatch,
                    film_sources,
                    shaft_extent,
                    trace_budget,
                    inverse_raster_view_proj,
                    mask,
                    bodies,
                    sources
                ),
            ],
        );
    }
}
