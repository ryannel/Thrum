//! Reconstructible, every-frame wind waves. No clock, submission or ambient history is owned here.
//! A water contribution can embed [`Ambient`], append [`Ambient::graph`], stage an upload,
//! then forward each named simulate callback to [`Ambient::encode_pass`].
mod error;
pub use error::{AmbientError, ProfileField};
mod filtered;
mod flow;
mod forcing;
pub use forcing::{ForcingError, ForcingField, ForcingPublication, PreparedForcing};
mod prepare;
/// Rain wave layers reconstructed from committed rates and a prepared ring table.
pub mod rain;
/// Host record reflection metadata for shader tooling.
pub mod records;
mod spec;
mod upload;
use spec::declaration;

/// Versioned WGSL evaluator shared by field-cache and body-query pipelines.
/// Declares `sample_long(point: vec2<f32>, max_k: f32) -> Field`. The consumer
/// supplies `components: array<Long>` in read-only storage, `p.time.y` (count)
/// and `p.physical.x` (choppiness), plus the `Long` and `Field` layouts from the
/// crate README. Phases must be reduced in f64 at the query's own time/anchor.
pub const LONG_WAVE_EVALUATOR: &str = include_str!("long_waves.wgsl");
/// Filtered-field packing and mip reduction source for reflection tooling.
pub const FILTERED_SHADER: &str = filtered::SHADER;
/// Uniform contraction bound admitted by the bounded GPU long-wave inversion.
/// The CPU oracle admits sums below one; 0.9 leaves a convergence margin for
/// the GPU's 256 iterations and metre-scale binary32 residual.
pub const LONG_WAVE_CONTRACTION_LIMIT: f64 = 0.9;
/// Complete ambient shader source, for layout and binding reflection tools.
pub const SHADER: &str = concat!(
    include_str!("field.wgsl"),
    "\n",
    include_str!("dispatch.wgsl"),
    "\n",
    include_str!("ambient.wgsl"),
    "\n",
    include_str!("long_waves.wgsl")
);

#[cfg(test)]
mod tests {
    #[test]
    fn initial_display_clock_has_no_extra_tick() {
        let mut time = thrum_render::contribution::EffectTime {
            epoch: 1,
            timeline: 1,
            tick: 0,
            tick_duration: std::time::Duration::from_millis(20),
            alpha: 1.0,
            display_phase: 1.0,
            capture: false,
        };
        assert_eq!(super::display_seconds(time), 0.0);
        time.alpha = 0.5;
        assert_eq!(super::display_seconds(time), -0.01);
        time.tick = 1;
        time.alpha = 0.0;
        assert_eq!(super::display_seconds(time), 0.0);
        time.alpha = 0.5;
        assert_eq!(super::display_seconds(time), 0.01);
    }
    #[test]
    fn graph_compiles_with_no_ambient_history_or_uninitialized_reads() {
        use thrum_render::graph::{Access, FrameGraph, Pass, PassScope};
        let declaration = super::declaration(false);
        declaration.validate().expect("every-frame declaration");
        let mut graph = FrameGraph::default();
        let resources: Vec<_> = declaration
            .resources
            .iter()
            .map(|(d, s)| graph.resource(d.clone(), *s).expect("real descriptors"))
            .collect();
        for pass in &declaration.passes {
            graph.pass(Pass {
                name: pass.name.clone(),
                scope: PassScope::View(1),
                pipeline: None,
                accesses: pass
                    .accesses
                    .iter()
                    .map(|a| Access {
                        resource: resources[a.resource].clone(),
                        range: a.range.clone(),
                        kind: a.kind,
                        view: a.view,
                        store: true,
                    })
                    .collect(),
                external_side_effect: true,
                timing: thrum_render::timing::TimingCategory::Effects,
            });
        }
        let compiled = graph
            .compile(1, &std::collections::BTreeSet::new())
            .expect("complete producers");
        assert_eq!(
            compiled.pass_names().collect::<Vec<_>>(),
            [
                "sea long waves",
                "sea cascade evolve",
                "sea cascade rows",
                "sea cascade columns",
                "sea cascade unpack",
            ]
        );
    }
    #[test]
    fn portable_shader_validates_without_a_device() {
        for source in [super::SHADER, super::FILTERED_SHADER] {
            let module = wgpu::naga::front::wgsl::parse_str(source)
                .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
            wgpu::naga::valid::Validator::new(
                wgpu::naga::valid::ValidationFlags::all(),
                wgpu::naga::valid::Capabilities::empty(),
            )
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
        }
    }
}

use std::{collections::BTreeMap, sync::Arc};
use thrum_render::contribution::EffectGraph;
use thrum_sea_model::Spectrum;

/// Width of the supported physical transform.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the model's fixed 256-square grid fits u32"
)]
pub const TRANSFORM_SIZE: u32 = thrum_sea_model::GRID_SIZE as u32;

/// Texel count of one physical cascade.
pub const PIXELS: u32 = TRANSFORM_SIZE * TRANSFORM_SIZE;
/// Number of long-wave cache levels.
pub const LEVELS: u32 = 8;
/// Minimum visual cache distance, in levels from the finest one.
pub const MIN_ACTIVE_CACHE_LEVELS: u32 = 6;
/// Width and height of a cache level.
pub const CACHE_SIZE: u32 = 128;
/// Maximum query batch size. Queries and cache use the same shader evaluator.
pub const MAX_QUERIES: u32 = 4096;
// Eleven real fields share six complex transforms. The last lane is unused.
const PACKED_CHANNELS: u32 = 6;

fn pack_dispatch_bands(mask: u32) -> (u32, u32) {
    let mut indices = 0;
    let mut count = 0;
    for band in 0..spec::CASCADES {
        if mask & (1 << band) != 0 {
            indices |= band << (2 * count);
            count += 1;
        }
    }
    (indices, count)
}

/// Display seconds under C02: committed tick minus one plus interpolation alpha.
/// Captures supply their own clock. At tick zero the analytic field can be
/// sampled before zero; alpha one samples exactly zero, without a tick of advance.
pub fn display_seconds(time: thrum_render::contribution::EffectTime) -> f64 {
    (time.tick as f64 - 1.0 + f64::from(time.alpha)) * time.tick_duration.as_secs_f64()
}

/// Physical profile, independent of quality or selected recipe.
#[derive(Clone, Copy, Debug)]
pub struct Profile {
    /// Must be 256; other transforms are not implemented by this profile.
    pub transform_size: u32,
    /// Must be three, matching the CPU spectrum partition.
    pub cascades: u32,
    /// Must be eight; cache texels double outward from one metre.
    pub cache_levels: u32,
    /// Gerstner horizontal choppiness in 0..=4; contraction is checked on upload.
    pub choppiness: f64,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            transform_size: 256,
            cascades: 3,
            cache_levels: LEVELS,
            choppiness: 0.1,
        }
    }
}

/// One snapped, world-addressed cache level. Unresolved components are excluded.
#[derive(Clone, Copy, Debug)]
pub struct CacheLevel {
    /// World x/z of the lower left texel edge, in metres.
    pub origin: [f64; 2],
    /// Metres per texel.
    pub texel: f64,
    /// Maximum represented wavenumber in radians/metre.
    pub max_wavenumber: f64,
}

/// Prepared generation resources. All products are overwritten, including on capture frames.
pub struct Ambient {
    filtered: filtered::Filtered,
    flow: Option<flow::Flow>,
    profile: Profile,
    buffers: BTreeMap<spec::BufferKey, wgpu::Buffer>,
    passes: BTreeMap<spec::PassKey, prepare::PreparedPass>,
    specs: Vec<spec::PassSpec>,
    upload: Vec<u8>,
    modes: Vec<records::Bin>,
    cached_cascades: [Vec<thrum_sea_model::Component>; spec::CASCADES as usize],
    cached_lengths: [f64; spec::CASCADES as usize],
    modes_initialized: bool,
    forcing: Option<upload::ForcingUpload>,
    last_upload: UploadBytes,
    active_cache_levels: u32,
    dispatch_bands: (u32, u32),
    rebuild_cache: bool,
    submitted_levels: Option<[CacheLevel; LEVELS as usize]>,
    /// Exact world cache addresses for this frame's oracle and consumers.
    pub levels: [CacheLevel; LEVELS as usize],
}

/// Bytes handed to the queue by the last successful upload, before encoder submission.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UploadBytes {
    /// Sum of payload lengths passed to `Queue::write_buffer`.
    pub total: u64,
    /// Complete parameter record.
    pub parameters: u64,
    /// Static Fourier modes; zero unless the cascade spectrum changed.
    pub modes: u64,
    /// Revised Fourier powers; zero when sampling the uploaded publication again.
    pub powers: u64,
    /// Time/anchor dependent long-wave records.
    pub long: u64,
    /// Active relative query points.
    pub queries: u64,
}

/// One actual prepared binding, for graph/shader diagnostic tooling.
#[derive(Debug)]
pub struct BindingAccess {
    /// Graph pass name.
    pub pass: String,
    /// Shader entry point used by this pass.
    pub entry: &'static str,
    /// Shader bind group.
    pub group: u32,
    /// Shader binding slot.
    pub binding: u32,
    /// Resource ordinal at the public effect-graph boundary.
    pub resource: usize,
    /// Access performed by this entry point.
    pub access: thrum_render::graph::AccessKind,
}

impl Ambient {
    /// Byte accounting from the actual queue-write path; rejected uploads leave it unchanged.
    pub fn upload_bytes(&self) -> UploadBytes {
        self.last_upload
    }

    /// Bindings used to create this generation's bind groups and graph declarations.
    pub fn binding_accesses(&self) -> Vec<BindingAccess> {
        let resources: BTreeMap<_, _> = spec::resources(self.forcing.is_some())
            .iter()
            .enumerate()
            .map(|(i, r)| (r.key, i))
            .collect();
        let mut bindings: Vec<_> = self
            .specs
            .iter()
            .flat_map(|p| {
                p.bindings.iter().map(|b| BindingAccess {
                    pass: p.name.clone(),
                    entry: p.entry,
                    group: b.group.slot(),
                    binding: b.slot,
                    resource: resources[&b.buffer],
                    access: b.access,
                })
            })
            .collect();
        for pass in self.graph().passes.iter().skip(self.specs.len()) {
            let (entry, slots) = if pass.name == filtered::PACK_PASS {
                ("pack", &[0, 1, 2, 3, 6][..])
            } else if pass.name.starts_with("sea filtered 0 ") {
                ("reduce_wind", &[4, 5, 6][..])
            } else {
                ("reduce_texture", &[4, 5][..])
            };
            for (access, &slot) in pass.accesses.iter().zip(slots) {
                bindings.push(BindingAccess {
                    pass: pass.name.clone(),
                    entry,
                    group: 0,
                    binding: slot,
                    resource: access.resource,
                    access: access.kind,
                });
            }
        }
        bindings
    }
    /// Prepare against the actual device limits. No queue or submission authority is retained.
    /// # Errors
    /// Names the first unsupported profile or resource limit.
    pub fn new(
        device: &thrum_render::runtime::DeviceSite,
        profile: Profile,
    ) -> Result<Self, AmbientError> {
        prepare::new(device, profile, false, false, None)
    }

    /// Prepare the ambient wave field with a separate upload for live forcing powers.
    /// # Errors
    /// Names the first unsupported profile or resource limit.
    pub fn with_live_forcing(
        device: &thrum_render::runtime::DeviceSite,
        profile: Profile,
    ) -> Result<Self, AmbientError> {
        prepare::new(device, profile, false, true, None)
    }

    /// Prepare the ambient fields with four reserved rain planes in the cascade array.
    /// # Errors
    /// Names the first unsupported profile or resource limit.
    pub fn with_rain(
        device: &thrum_render::runtime::DeviceSite,
        profile: Profile,
    ) -> Result<Self, AmbientError> {
        prepare::new(device, profile, true, false, None)
    }

    /// Prepare river flow bands in the shared wave array. Rain can reserve its own planes.
    /// # Errors
    /// Names the first unsupported profile or resource limit.
    pub fn with_flow_bands(
        device: &thrum_render::runtime::DeviceSite,
        queue: &wgpu::Queue,
        profile: Profile,
        rain: bool,
        flow: &thrum_water_model::FlowBands,
    ) -> Result<Self, AmbientError> {
        prepare::new(device, profile, rain, false, Some((queue, flow)))
    }

    /// Base array layer of the two flow bands, when prepared.
    pub fn flow_first_layer(&self) -> Option<u32> {
        self.flow.as_ref().map(|flow| flow.first)
    }

    /// The periodic wind and flow planes with mip zero at a 256-square lattice.
    pub fn query_view(&self) -> &wgpu::TextureView {
        self.flow
            .as_ref()
            .map_or(&self.filtered.views[0], |flow| &flow.view)
    }

    /// First ordinal of the skippable flow producer.
    pub fn flow_pass_start(&self) -> Option<usize> {
        self.flow
            .as_ref()
            .map(|_| self.specs.len() + self.filtered.pass_count())
    }

    /// Active visual cache levels, starting at the finest metre-spaced level.
    /// The allocated cache, Fourier fields and explicit query work are independent.
    #[must_use]
    pub fn active_cache_levels(&self) -> u32 {
        self.active_cache_levels
    }

    /// Change the visual cache reach without preparing new GPU resources.
    /// Values are bounded to six through eight levels so the near field and
    /// its overlaps remain available to local water consumers.
    pub fn set_active_cache_levels(&mut self, levels: u32) {
        self.active_cache_levels = levels.clamp(MIN_ACTIVE_CACHE_LEVELS, LEVELS);
    }

    /// Choose the wind bands and visual long-wave cache work for the next upload.
    /// Unselected layers retain their preceding samples. Explicit long-wave points
    /// always evaluate at the uploaded time.
    pub fn set_display_work(&mut self, wind_bands: [bool; 3], rebuild_cache: bool) {
        let [coarse, middle, fine] = wind_bands.map(u32::from);
        self.dispatch_bands = pack_dispatch_bands(coarse | (middle << 1) | (fine << 2));
        self.rebuild_cache = rebuild_cache;
    }

    /// Publish the addresses of the cache written by the submitted encoder.
    pub fn display_submitted(&mut self) {
        if self.rebuild_cache {
            self.submitted_levels = Some(self.levels);
        }
    }

    /// Whether the recorded view needs this wind or long-cache pass.
    #[must_use]
    pub fn pass_has_work(&self, index: usize) -> bool {
        match self.specs.get(index).map(|spec| spec.key) {
            Some(spec::PassKey::Long) => true,
            Some(_) => self.dispatch_bands.1 != 0,
            None => self.filtered.has_work(
                index - self.specs.len(),
                self.dispatch_bands.1,
                self.rebuild_cache,
            ),
        }
    }

    /// Upload the time of the next flow-band evaluation.
    pub fn upload_flow(&mut self, queue: &wgpu::Queue, time: f64) {
        if let Some(flow) = &mut self.flow {
            flow.upload(queue, time);
        }
    }

    /// Every GPU resource and its bytes, including staging and mip uniforms.
    pub fn resource_bytes(&self) -> Vec<(String, u64)> {
        let mut resources: Vec<_> = spec::resources(self.forcing.is_some())
            .into_iter()
            .map(|r| (r.name, self.buffers[&r.key].size()))
            .collect();
        resources.extend(self.filtered.resource_bytes());
        resources.extend(self.flow.iter().flat_map(flow::Flow::bytes));
        resources
    }

    /// Declare actual hazards, including the filtered textures retained across views.
    pub fn graph(&self) -> EffectGraph {
        let mut graph = declaration(self.forcing.is_some());
        self.filtered.append_graph(&mut graph);
        // The transform and the filtering of its result are one job, with nothing to wait for.
        graph.chain_from(0);
        if let Some(flow) = &self.flow {
            let first = graph.passes.len();
            flow.append_graph(&mut graph, &self.specs, self.cascade_resource());
            graph.chain_from(first);
        }
        graph
    }

    /// Record one named graph pass, under the host's encoder and timing scope.
    pub fn encode_pass(&self, index: usize, pass: &mut wgpu::ComputePass<'_>) {
        if let (Some(flow), Some(start)) = (&self.flow, self.flow_pass_start())
            && index >= start
        {
            flow.encode(index - start, pass);
            return;
        }
        if index >= self.specs.len() {
            self.filtered.encode(
                index - self.specs.len(),
                self.active_cache_levels,
                self.dispatch_bands.1,
                self.rebuild_cache,
                pass,
            );
            return;
        }
        // The contribution API supplies a graph ordinal; translate once, then use typed keys.
        let Some(spec) = self.specs.get(index) else {
            return;
        };
        let prepared = &self.passes[&spec.key];
        pass.set_pipeline(&prepared.pipeline);
        for (group, binding) in &prepared.groups {
            pass.set_bind_group(group.slot(), binding, &[]);
        }
        let [mut x, mut y, z] = spec.dispatch;
        let bands = self.dispatch_bands.1;
        match spec.key {
            spec::PassKey::Long => {
                let levels = if self.rebuild_cache {
                    self.active_cache_levels
                } else {
                    0
                };
                x = (MAX_QUERIES + levels * CACHE_SIZE * CACHE_SIZE).div_ceil(64);
            }
            spec::PassKey::Rows | spec::PassKey::Columns => y = bands * PACKED_CHANNELS,
            spec::PassKey::Evolve | spec::PassKey::Unpack => x = (bands * PIXELS).div_ceil(64),
        }
        if x > 0 && y > 0 {
            pass.dispatch_workgroups(x, y, z);
        }
    }

    /// Read-only lending of cascade displacement/Jacobian, slopes/differentials and velocity.
    /// Each texel is three vec4<f32>, in that order; see the crate README for channels.
    pub fn cascade_buffer(&self) -> &wgpu::Buffer {
        &self.buffers[&spec::BufferKey::Cascades]
    }
    /// Full LEAN mip chains, five array planes per cascade or long-cache level.
    /// Planes contain displacement/J, rest derivatives, velocity, slope second
    /// moments/dZdz, and J squared/displacement residual. Moments and decoded
    /// displacements filter linearly, including through every mip.
    pub fn filtered_views(&self) -> &[wgpu::TextureView; 2] {
        &self.filtered.views
    }

    /// The surface's views, including the rain planes when reserved.
    pub fn surface_views(&self) -> &[wgpu::TextureView; 2] {
        self.filtered
            .surface_views
            .as_ref()
            .unwrap_or(&self.filtered.views)
    }

    /// The graph resource for the cascade array.
    fn cascade_resource(&self) -> usize {
        spec::resources(self.forcing.is_some()).len()
    }
    /// Read-only texture lending for forward-field readback and tooling.
    /// Index zero is the three cascades; index one is the eight cache levels.
    pub fn filtered_texture(&self, index: usize) -> Option<&wgpu::Texture> {
        self.filtered.textures.get(index)
    }
    /// Sampled texture hazards for the complete forward field and its mips.
    pub fn filtered_accesses(&self) -> Vec<thrum_render::contribution::EffectAccess> {
        let mut reads = self.filtered.surface_accesses(self.cascade_resource());
        reads.extend(
            self.flow
                .iter()
                .flat_map(|flow| flow.reads(self.cascade_resource())),
        );
        reads
    }
    /// Query samples followed by eight row-major 128-square cache levels, three vec4s per sample.
    pub fn long_buffer(&self) -> &wgpu::Buffer {
        &self.buffers[&spec::BufferKey::LongField]
    }

    /// Stage one frame's CPU-owned spectrum at the supplied display time. Copies are encoded in
    /// this frame's encoder, so discarding that encoder cannot publish a partial upload.
    /// # Errors
    /// Rejects nonfinite time/coordinates, incompatible counts or noncontractive long waves.
    pub fn upload(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        spectrum: &Spectrum,
        time: f64,
        anchor: [f64; 2],
        queries: &[[f64; 2]],
    ) -> Result<(), AmbientError> {
        if self.forcing.is_some() {
            return Err(AmbientError::InvalidUpload);
        }
        upload::frame(
            self,
            queue,
            encoder,
            upload::Waves::Fixed(spectrum),
            time,
            anchor,
            queries,
        )
    }

    /// Update the bounded horizontal deformation before the next live forcing upload.
    /// # Errors
    /// Refuses a non-live field or nonfinite choppiness outside the prepared limits.
    pub fn set_live_choppiness(&mut self, choppiness: f64) -> Result<(), AmbientError> {
        if self.forcing.is_none() || !(0.0..=4.0).contains(&choppiness) {
            return Err(AmbientError::UnsupportedProfile(ProfileField::Choppiness));
        }
        self.profile.choppiness = choppiness;
        Ok(())
    }

    /// Stage a live publication at display time on an ambient field prepared for live forcing.
    /// Uploads Fourier identities once and endpoint powers only when the sampled publication
    /// changes. The shader blends Fourier powers during cascade evolution.
    /// # Errors
    /// Refuses an incompatible field, invalid display input or noncontractive long waves.
    pub fn upload_forcing(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        publication: &Arc<ForcingPublication>,
        time: f64,
        anchor: [f64; 2],
        queries: &[[f64; 2]],
    ) -> Result<(), AmbientError> {
        if self.forcing.is_none() {
            return Err(AmbientError::InvalidUpload);
        }
        upload::frame(
            self,
            queue,
            encoder,
            upload::Waves::Live(publication),
            time,
            anchor,
            queries,
        )
    }
}
