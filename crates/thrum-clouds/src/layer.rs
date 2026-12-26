//! Visible transport, recorded after the scene's opaque and celestial passes.
use crate::noise::{DETAIL_PERIOD, Noise, SHAPE_PERIOD};
use crate::{Error, WeatherMap};
use glam::{Mat4, Vec2, Vec3};
use thrum_cloud_model::{State, Type};
use thrum_render::{
    atmosphere::EnvironmentProducts,
    contribution::{
        AfterOpaqueKind, AfterOpaquePass, ContributionFrame, EffectAccess, EffectCadence,
        EffectGraph, EffectStep, HistoryBinding, SceneSurface,
    },
    graph::{AccessKind, ResourceDescriptor, ResourceScope},
};

#[cfg(test)]
pub(crate) mod diagnostic;
pub(crate) mod front;
pub(crate) mod light;
pub(crate) mod light_cache;
mod overlay;
pub(crate) mod prepare;
mod programs;
pub(crate) mod refresh;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod resize;
mod temporal;
mod trace_group;

pub(crate) const TRACE: &str = "cloud trace";
pub(crate) const COMPOSE: &str = "cloud compose";
pub(crate) const FIELD: &str = "cloud internal field";
pub(crate) const MAX_TRACE_SAMPLES: u32 = 768;
pub(crate) use overlay::DEFAULT_OVERLAY_SLICES;
const TRACE_TEXTURE_OWNER: u64 = 100;
const HISTORY_TEXTURE_OWNER: u64 = 103;

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Quality {
    pub stride: u32,
    pub light_samples: u32,
    pub layer_percent: u32,
    pub step: f32,
    pub cap: u32,
    /// Samples after which a ray's step has doubled. Zero keeps it.
    pub lengthen: u32,
    /// Sunlight that lit clouds return, as a percentage of the proving game's.
    pub sunlight: u32,
}

/// Resolution and march controls, independent of the authoritative weather.
#[derive(Clone, Copy, Debug)]
pub struct SkyProfile {
    /// Render extent; the layer never scales to the display extent.
    pub extent: [u32; 2],
    /// Metres between near samples, increasing with ray footprint.
    pub step: f32,
    /// Number of local full-density Sun samples, from zero to three.
    pub light_samples: u32,
    /// Trace one texel per square block; 1, 2 or 4. Resets and frames where
    /// the sparse samples cannot carry the contour trace every texel. It holds
    /// with ground condensate too, where land that comes into sight is traced at once.
    /// One sparse refresh cycle is this stride squared, in submitted frames.
    pub refresh_stride: u32,
}

/// Read-only handles for optional inspection of the last submitted non-capture Sky layer.
/// The caller waits for GPU completion before readback; these never drive rendering.
/// Ground allocates four array layers for the four pixels of a trace texel in row-major order.
/// The single-stop path uses only layer zero. In per-pixel mode, metadata alpha is each stop's
/// surface distance in kilometres, and the fresh sample count applies to the complete texel ray.
#[derive(Clone)]
pub struct SkyProducts {
    /// Resolved RGB in-scatter in scene storage units and transmittance in alpha.
    pub transport: wgpu::Texture,
    /// Current trace RGB in-scatter and transmittance, before history resolve.
    pub fresh_transport: wgpu::Texture,
    /// Resolved front distance in kilometres, opacity and reactive coverage. In Ground,
    /// alpha holds the surface stop distance in kilometres or zero for sky.
    pub front: wgpu::Texture,
    /// Latest front distance, opacity and sample count. Alpha is the Ground stop distance
    /// in kilometres (zero for sky), or the Sky trace flag. A distance below zero marks a block of
    /// land with nothing before it, whose transport is not written.
    pub fresh_front: wgpu::Texture,
    /// Prepared droplet phase tables, unchanged from the CPU model.
    pub phase_tables: wgpu::Buffer,
    /// Two cloud-free hemisphere source radiances, E / (2π).
    pub hemisphere_light: wgpu::Buffer,
    /// Whether this submission accepted the layer's previous history.
    pub history_valid: bool,
    /// Whether this submission used the local density volume form.
    pub local_volumes: bool,
    /// Layer texels per side of a refresh block.
    pub refresh_stride: u32,
    /// Layer texels per side actually used by the last submitted trace.
    pub trace_stride: u32,
    /// Width and height of the last submitted trace rectangle in texels.
    pub active_extent: [u32; 2],
    /// Number of submitted non-capture layer frames since preparation.
    pub submitted_frames: u32,
    /// Queue bytes uploaded by the cloud effect for this submission.
    pub upload_bytes: u64,
    /// Jittered projection used by that submission's trace and resolve.
    pub raster_view_projection: [[f32; 4]; 4],
    /// Atomic count and indices of rejected off-phase land and mixed blocks, when sparse stops run.
    pub rejected_blocks: Option<wgpu::Buffer>,
    /// Whether the resolve pass bounded retained history to the fresh neighbourhood.
    pub bound_history: bool,
    /// Graded refresh response name selected for this submission.
    pub refresh_response: &'static str,
    /// Refresh phase index dispatched for this submission (`0..stride²`).
    pub trace_phase: u32,
    /// Unit direction toward the Sun used by this submission.
    pub sun_direction: [f32; 3],
    /// Largest Sun angular separation (radians) across the active refresh cycle.
    pub sun_cycle_angle: f64,
    /// Largest Sun `y` (`sin(elevation)`) difference across the active refresh cycle.
    pub sun_cycle_y_delta: f64,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Uniform {
    weather: [[f32; 4]; 4],
    physical: [f32; 4],
    erosion: [f32; 4],
    scattering: [f32; 4],
    drift: [f32; 4],
    heights: [f32; 4],
    light_samples: u32,
    sun_angular_radius: f32,
    render_extent: [u32; 2],
    /// What the last frame is good for (nothing, all of it, no more than the fresh neighbours say,
    /// or to follow clouds with and to carry nothing of), the frame's number, the stride, and
    /// whether every texel is traced.
    temporal: [u32; 4],
    noise: [f32; 4],
    bank_noise: [f32; 4],
    density_profile: [f32; 2],
    per_pixel_stops: u32,
    ground_stops: u32,
    active_extent: [u32; 2],
    sample_cap: u32,
    field_overlay: u32,
    inverse_raster: [[f32; 4]; 4],
    previous_raster: [[f32; 4]; 4],
    volume: [f32; 4],
    puff_noise: [f32; 4],
    /// The camera of the history's submission, for matching retained surface stops.
    previous_camera: [f32; 4],
    /// The share of sunlight the clouds return, the samples in which a step doubles, then the
    /// share of a clear day's light that the ground is expected to get, and the share of a far sky's
    /// gaps that banks close.
    look: [f32; 4],
    /// The high ice's optical depth, and how far the wind has carried it in x and z.
    high: [f32; 4],
    /// What a thunderhead takes from the light of the deck it stands over, as [`tower_shade`] has it.
    tower: [f32; 4],
}

/// The period of the high ice's noise in metres, as `layer/ice.wgsl` has it. Every read of it is a
/// whole number of times finer.
const ICE_PERIOD: f64 = 52_000.0;

/// Where a thunderhead stands in the world in x and z, the light that it takes from a deck there as
/// a share of what it leaves, and one over the square of the metres at which that is half.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a world position narrows as the camera's does"
)]
fn tower_shade(state: &State, base: f64, travel: [f64; 2], eye: f64) -> [f32; 4] {
    let Some(tower) = state.parameters().tower else {
        return [0.0; 4];
    };
    let shade = tower.shade(eye - base);
    [
        (tower.centre[0] + travel[0]) as f32,
        (tower.centre[1] + travel[1]) as f32,
        shade.lost as f32,
        shade.reach.powi(-2) as f32,
    ]
}

/// The ice stands thinnest in a dry sky, and a closed deck hides it.
#[expect(
    clippy::cast_possible_truncation,
    reason = "wrapped at the noise's period"
)]
fn high_ice(depth: f64, kind: Type, coverage: f64, travel: [f64; 2]) -> [f32; 4] {
    let smooth = |share: f64| {
        let share = share.clamp(0.0, 1.0);
        share * share * (3.0 - 2.0 * share)
    };
    let shown = smooth(coverage / 0.3) * (1.0 - smooth((kind.deck - 0.55) / 0.4));
    // The wind up there is stronger than the one that moves the heaps.
    let [x, z] = travel.map(|axis| (1.7 * axis).rem_euclid(ICE_PERIOD) as f32);
    [(depth * shown) as f32, x, z, 0.0]
}

#[derive(Clone, Copy)]
struct LayerSample {
    travel: [f64; 2],
    weather: refresh::WeatherSubmission,
    cleared_history: bool,
    sun_direction: [f32; 3],
    sun_cycle_angle: f64,
    sun_cycle_y_delta: f64,
    refresh_response: &'static str,
    bound_history: bool,
    trace_phase: u32,
    environment: thrum_render::atmosphere::EnvironmentEpoch,
    history_valid: bool,
    raster: [[f32; 4]; 4],
    camera: [f32; 3],
    trace_stride: u32,
    active_extent: [u32; 2],
}

/// Where a trace texel's rays end, and whether a refresh can leave texels out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stops {
    /// One stop for the texel, at the depth of its centre.
    Centre,
    /// One stop for each of the texel's four pixels. Off its turn a texel keeps the last ones.
    SparseSky,
    /// [`Self::SparseSky`] with ground condensate in front of the land.
    SparseGround,
}

impl Stops {
    /// Whether each pixel of a texel has its own stop, which it keeps between refreshes.
    fn per_pixel(self) -> bool {
        self != Self::Centre
    }

    /// Whether the rays pass through ground condensate.
    fn ground(self) -> bool {
        self == Self::SparseGround
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BillowDetail {
    Disabled,
    Enabled,
}

impl BillowDetail {
    fn flag_offset(self) -> f32 {
        match self {
            Self::Enabled => 0.0,
            Self::Disabled => 8.0,
        }
    }
}

pub(crate) struct Layer {
    quality: Quality,
    environment: EnvironmentProducts,
    lighting: light::Lighting,
    temporal: temporal::Temporal,
    refresh: refresh::RefreshCycle,
    committed: Option<LayerSample>,
    pending: Option<LayerSample>,
    ordinal: u32,
    trace_stride: u32,
    params: wgpu::Buffer,
    queue: wgpu::Queue,
    textures: [wgpu::Texture; 2],
    detail_noise: Noise,
    programs: programs::Programs,
    light_cache: light_cache::LightCache,
    local_light: light_cache::LocalLight,
    /// Weather seconds before the cache refreshes unchanged light.
    local_light_age: f64,
    light_record: light_cache::LightRecord,
    compose: thrum_render::runtime::RenderPipeline,
    field_pipeline: thrum_render::runtime::RenderPipeline,
    field_overlay: crate::FieldOverlay,
    trace_groups: trace_group::TraceGroups,
    /// The attribution arm, and whether land is traced every frame as before WP44.
    cost_arm: (crate::shade::CostArm, bool),
    /// The march attribution's arm (WP47.1); production otherwise.
    march_arm: crate::shade::MarchArm,
    billow_detail: BillowDetail,
    #[cfg(not(target_arch = "wasm32"))]
    resize_bindings: resize::Bindings,
    compose_group: wgpu::BindGroup,
    field_group: [wgpu::BindGroup; 2],
    has_placed_map: bool,
    stops: Stops,
    profile_extent: [u32; 2],
    follows_extent: bool,
    deck_light: DeckLight,
    /// The most optical depth that the high ice has.
    pub(crate) high_ice: f64,
    local_volumes: bool,
    render_extent: [u32; 2],
    overlay: Option<overlay::Overlay>,
}

impl Layer {
    pub(crate) fn tally(&self, tally: &mut thrum_render::memory::MemoryTally) {
        for texture in self
            .textures
            .iter()
            .chain(self.temporal.targets.textures.iter().flatten())
        {
            tally.texture("traced sky", texture);
        }
        tally.buffer("light cache", &self.light_cache.buffer);
        self.detail_noise.tally(tally);
    }

    pub(crate) fn inherit_history(&mut self, accepted: &mut Self) {
        std::mem::swap(&mut self.temporal.clock, &mut accepted.temporal.clock);
    }

    pub(crate) fn append_graph(
        &self,
        graph: &mut EffectGraph,
        epoch: u64,
        shape_noise: EffectAccess,
    ) {
        let first = graph.resources.len();
        for (i, texture) in self.textures.iter().enumerate() {
            graph.resources.push((
                ResourceDescriptor::of_texture(texture),
                ResourceScope::Persistent {
                    owner: TRACE_TEXTURE_OWNER + i as u64,
                    epoch,
                    initialized: false,
                },
            ));
        }
        let stop_layers = u64::from(self.textures[0].depth_or_array_layers());
        let access = |resource, kind| EffectAccess {
            resource,
            range: 0..1,
            kind,
            history: None,
            view: None,
        };
        let mut reads = vec![
            access(0, AccessKind::SampledRead),
            access(1, AccessKind::SampledRead),
        ];
        reads[0].range = 0..4;
        reads[1].range = 0..4;
        for (resource, entry) in graph.resources.iter().enumerate().take(6).skip(3) {
            let mut read = access(resource, AccessKind::SampledRead);
            if let ResourceDescriptor::Texture { layers, .. } = entry.0 {
                read.range = 0..u64::from(layers);
            }
            reads.push(read);
        }
        reads.push(EffectAccess {
            resource: 7,
            range: 0..96,
            kind: AccessKind::UniformRead,
            history: None,
            view: None,
        });
        let stop_access = |resource, kind| EffectAccess {
            range: 0..stop_layers,
            ..access(resource, kind)
        };
        reads.extend((first..first + 2).map(|i| stop_access(i, AccessKind::StorageWrite)));
        let detail = graph.resources.len();
        graph.resources.push(self.detail_noise.resource());
        reads.extend([shape_noise, self.detail_noise.read(detail)]);
        let phase = graph.resources.len();
        graph.resources.push((
            ResourceDescriptor::Buffer {
                bytes: self.lighting.phase.size(),
                usage: self.lighting.phase.usage(),
            },
            ResourceScope::Imported { initialized: true },
        ));
        let ambient = graph.resources.len();
        graph.resources.push((
            ResourceDescriptor::Buffer {
                bytes: self.lighting.ambient.size(),
                usage: self.lighting.ambient.usage(),
            },
            ResourceScope::Persistent {
                owner: 102,
                epoch,
                initialized: self.overlay.is_some(),
            },
        ));
        let params = graph.resources.len();
        graph.resources.push((
            ResourceDescriptor::Buffer {
                bytes: self.params.size(),
                usage: self.params.usage(),
            },
            ResourceScope::Imported { initialized: true },
        ));
        let buffer_access = |resource, bytes, kind| EffectAccess {
            resource,
            range: 0..bytes,
            kind,
            history: None,
            view: None,
        };
        let mut hemisphere = declaration(
            light::PASS,
            AfterOpaqueKind::Compute,
            vec![buffer_access(
                ambient,
                self.lighting.ambient.size(),
                AccessKind::StorageWrite,
            )],
        );
        hemisphere.depth = false;
        if self.overlay.is_none() {
            graph.after_opaque.push(hemisphere);
        }
        reads.push(buffer_access(
            phase,
            self.lighting.phase.size(),
            AccessKind::StorageRead,
        ));
        reads.push(buffer_access(
            ambient,
            self.lighting.ambient.size(),
            AccessKind::UniformRead,
        ));
        reads.push(buffer_access(
            params,
            self.params.size(),
            AccessKind::UniformRead,
        ));
        if let Some(overlay) = &self.overlay {
            let overlay_reads = reads
                .iter()
                .filter(|read| read.kind != AccessKind::StorageWrite && read.resource != detail)
                .cloned()
                .map(|mut read| {
                    if read.resource == ambient {
                        read.kind = AccessKind::StorageReadWrite;
                    }
                    read
                })
                .collect();
            overlay.append_graph(graph, epoch, overlay_reads);
        }
        let mut trace = declaration(TRACE, AfterOpaqueKind::Compute, reads);
        trace.cadence = EffectCadence::TimeSliced;
        graph.after_opaque.push(trace);
        let history = self.temporal.append_graph(
            graph,
            epoch,
            first,
            buffer_access(params, self.params.size(), AccessKind::UniformRead),
        );
        if self.stops.per_pixel() {
            // Land blocks keep their retained stops between refreshes, so the
            // trace reads the previous history and its storage scale.
            let retained = (history..history + 2)
                .map(|i| stop_access(i, AccessKind::SampledRead))
                .chain(std::iter::once(buffer_access(
                    history + 2,
                    temporal::SCALE_BYTES,
                    AccessKind::StorageRead,
                )))
                .map(|mut read| {
                    read.history = Some(HistoryBinding::Previous);
                    read
                });
            if let Some(trace) = graph
                .after_opaque
                .iter_mut()
                .rev()
                .find(|pass| pass.name == TRACE)
            {
                trace.accesses.extend(retained);
            }
        }
        graph.after_opaque.push(declaration(
            COMPOSE,
            AfterOpaqueKind::Render,
            (first..first + 2)
                .map(|i| stop_access(i, AccessKind::SampledRead))
                .chain(std::iter::once(buffer_access(
                    params,
                    self.params.size(),
                    AccessKind::UniformRead,
                )))
                .chain((history..history + 2).map(|i| {
                    let mut read = stop_access(i, AccessKind::SampledRead);
                    read.history = Some(HistoryBinding::Result);
                    read
                }))
                .collect(),
        ));
        let mut refresh_age = access(history + 1, AccessKind::SampledRead);
        refresh_age.history = Some(HistoryBinding::Result);
        graph.after_opaque.push(declaration(
            FIELD,
            AfterOpaqueKind::PreTone,
            [0, 1]
                .map(|resource| EffectAccess {
                    range: 0..4,
                    ..access(resource, AccessKind::SampledRead)
                })
                .into_iter()
                .chain([
                    access(6, AccessKind::SampledRead),
                    access(first + 1, AccessKind::SampledRead),
                    refresh_age,
                    buffer_access(params, self.params.size(), AccessKind::UniformRead),
                ])
                .collect(),
        ));
    }

    /// Select the diagnostic cost-attribution arm for the next upload and trace.
    /// With `before`, land is traced in every frame, as before WP44.
    pub(crate) fn set_cost_arm(&mut self, arm: crate::shade::CostArm, before: bool) -> &mut Self {
        self.cost_arm = (arm, before);
        self
    }

    /// Select the diagnostic march-attribution arm for the next upload.
    pub(crate) fn set_march_arm(&mut self, arm: crate::shade::MarchArm) -> &mut Self {
        self.march_arm = arm;
        self
    }

    /// Enable or disable the multi-scale relief in the light of billows.
    pub(crate) fn set_billow_detail(&mut self, detail: BillowDetail) -> &mut Self {
        if self.billow_detail != detail {
            self.billow_detail = detail;
            self.invalidate();
        }
        self
    }

    /// The cost attribution's land arm: 0 production, 1 land traced in every frame, 2 no land rays.
    fn land_arm(&self) -> f32 {
        if !self.cost_arm.0.traces_land() {
            2.0
        } else if self.cost_arm.0.keeps_land_history() && !self.cost_arm.1 {
            0.0
        } else {
            1.0
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "physical data narrows relative to the cloud anchor"
    )]
    pub(crate) fn upload(
        &mut self,
        weather: &WeatherMap,
        state: &State,
        frame: &ContributionFrame,
        shapes: Option<&crate::shapes::Shapes>,
        field_overlay: crate::FieldOverlay,
    ) -> Result<(), Error> {
        let environment = frame.environment.ok_or(Error::Unsupported(
            "cloud light requires an environment frame",
        ))?;
        self.lighting
            .upload(&self.queue, environment.true_sun.angular_radius_radians)?;
        let (model, kind) = weather.density_data(state);
        let travel = state.display_travel(
            f64::from(frame.time.display_phase),
            frame.time.tick_duration.as_secs_f64(),
            frame.history_reset,
        );
        let step = self.temporal.clock.begin(frame.time, u64::MAX, [0; 2]);
        let reset = frame.history_reset
            || step == EffectStep::Reset
            || shapes.is_some_and(crate::shapes::Shapes::history_invalid)
            || self
                .committed
                .is_none_or(|old| !environment.epoch.follows(old.environment));
        let previous = self.committed.map_or(travel, |old| old.travel);
        let previous_raster = self.committed.map_or(frame.view_proj, |old| old.raster);
        let previous_camera = self.committed.map_or(frame.camera, |old| old.camera);
        let inverse_raster = Mat4::from_cols_array_2d(&frame.view_proj).inverse();
        // Preserve the air lattice at long travel without subtracting large
        // rounded floats in the shader. Noise keeps the anchor's wrapped phase.
        let anchor = std::array::from_fn::<_, 2, _>(|i| {
            ((f64::from(frame.camera[[0, 2][i]]) - travel[i]) / 200.0).floor() * 200.0
        });
        let per_pixel_stops = self.stops.per_pixel();
        self.render_extent = frame.render_extent;
        let stride = self.quality.stride;
        let active_extent = self.active_extent();
        let parameters = state.parameters();
        let weather_time = state.time();
        let sun_direction = environment.true_sun.toward_sun;
        let weather_submission = refresh::WeatherSubmission {
            weather_time,
            coverage: parameters.coverage,
            kind: parameters.kind,
            sun_direction,
        };
        let weather_decision = self.refresh.evaluate(weather_submission, stride, reset);
        let unreliable_sparse_trace = stride > 1
            && self.committed.is_some_and(|old| {
                weather_decision.full_trace
                    || view_crosses_refresh_block(
                        inverse_raster,
                        Mat4::from_cols_array_2d(&old.raster),
                        Vec3::from_array(frame.camera),
                        active_extent,
                        stride,
                    )
            });
        // Without scene motion as a trace input, the current depth is the
        // only verified surface. Use the design's full-trace fallback.
        // Continuous weather ramps and continuous Sun motion keep the selected
        // stride; discontinuities (such as a weather or time-of-day jump) force
        // a full trace without history.
        let full_trace = reset
            || frame.time.capture
            || active_extent.iter().any(|&side| side < stride)
            || weather_decision.full_trace
            || (unreliable_sparse_trace && !per_pixel_stops);
        self.trace_stride = if full_trace { 1 } else { stride };
        let history_current = if per_pixel_stops {
            weather_decision.history_valid
        } else {
            !weather_decision.full_trace
        };
        let history_valid = !reset && history_current;
        // A ground sky follows its clouds through a time-lapse too, where nothing of the last
        // refresh cycle can be kept.
        let followed = !reset && self.stops.ground() && !weather_decision.full_trace;
        let cleared_history = full_trace && !history_valid;
        let trace_phase = if self.trace_stride > 1 {
            self.ordinal % (self.trace_stride * self.trace_stride)
        } else {
            0
        };
        self.pending = (!frame.time.capture).then_some(LayerSample {
            travel,
            weather: weather_submission,
            cleared_history,
            sun_direction,
            sun_cycle_angle: weather_decision.cycle_sun_angle,
            sun_cycle_y_delta: weather_decision.cycle_sun_y_delta,
            refresh_response: weather_decision.response.as_str(),
            bound_history: history_valid && weather_decision.bound_history,
            trace_phase,
            environment: environment.epoch,
            history_valid: history_valid || followed,
            raster: frame.view_proj,
            camera: frame.camera,
            trace_stride: self.trace_stride,
            active_extent,
        });
        let mut heights = weather.height_range();
        if let Some(shapes) = shapes {
            heights = shapes.heights(state, kind, model.pitch, heights);
        }
        let (phase, scattering) = self
            .lighting
            .type_parameters(parameters.kind, (1.0 - kind.deck) * 0.33);
        let uniform = Uniform {
            weather: std::array::from_fn(|i| {
                [
                    (weather.origins()[i][0] - anchor[0]) as f32,
                    (weather.origins()[i][1] - anchor[1]) as f32,
                    weather.profile().texels[i] as f32,
                    weather.profile().size as f32,
                ]
            }),
            physical: [
                kind.extinction() as f32,
                model.erosion as f32,
                kind.deck as f32,
                kind.droplet_radius as f32,
            ],
            erosion: phase,
            scattering,
            drift: [
                (travel[0] + anchor[0]) as f32,
                (travel[1] + anchor[1]) as f32,
                (travel[0] - previous[0]) as f32,
                (travel[1] - previous[1]) as f32,
            ],
            heights: [
                heights[0] as f32,
                heights[1] as f32,
                self.quality.step,
                200_000.0,
            ],
            light_samples: self.quality.light_samples,
            sun_angular_radius: environment.true_sun.angular_radius_radians,
            render_extent: frame.render_extent,
            temporal: [
                if frame.time.capture || !(history_valid || followed) {
                    0
                } else if !history_valid {
                    3
                } else if weather_decision.bound_history {
                    2
                } else {
                    1
                },
                self.ordinal,
                stride,
                u32::from(full_trace),
            ],
            noise: [
                (anchor[0].rem_euclid(SHAPE_PERIOD) / SHAPE_PERIOD) as f32,
                (anchor[1].rem_euclid(SHAPE_PERIOD) / SHAPE_PERIOD) as f32,
                (anchor[0].rem_euclid(DETAIL_PERIOD) / DETAIL_PERIOD) as f32,
                (anchor[1].rem_euclid(DETAIL_PERIOD) / DETAIL_PERIOD) as f32,
            ],
            // This octave needs its own wrapped phase when the weather
            // anchor moves. The shape-noise phase uses a different period.
            bank_noise: crate::noise::bank_noise(anchor, kind.deck),
            density_profile: [
                model.detail_mean as f32,
                if self.has_placed_map { 1.0 } else { 0.0 },
            ],
            per_pixel_stops: u32::from(per_pixel_stops),
            ground_stops: u32::from(self.stops.ground()),
            active_extent,
            sample_cap: self.quality.cap,
            field_overlay: field_overlay as u32,
            inverse_raster: inverse_raster.to_cols_array_2d(),
            previous_raster,
            volume: [
                (anchor[0] - weather.volume.anchor[0]) as f32,
                (anchor[1] - weather.volume.anchor[1]) as f32,
                model.puff_erosion as f32,
                // Bits 0..3 hold the march attribution arm (0..=5); bit 3 (+8)
                // turns off the multi-scale relief in the light of billows.
                self.march_arm.word() + self.billow_detail.flag_offset(),
            ],
            puff_noise: crate::noise::heaped_noise(anchor, self.local_volumes),
            previous_camera: Vec3::from_array(previous_camera)
                .extend(self.land_arm())
                .to_array(),
            look: self.look(kind, parameters.coverage, phase[2], sun_direction[1]),
            high: high_ice(self.high_ice, kind, parameters.coverage, travel),
            tower: tower_shade(state, kind.base, travel, f64::from(frame.camera[1])),
        };
        self.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&uniform));
        if self.programs.fill_light.is_some() {
            let weather_changing = weather_decision.cycle_coverage_delta > 0.0
                || weather_decision.cycle_kind_delta > 0.0
                || weather_decision.sun_over_tolerance();
            self.upload_light(
                weather,
                state,
                frame,
                inverse_raster,
                travel,
                reset,
                weather_changing,
            );
        }
        if let Some(rejected) = self.temporal.rejected() {
            self.queue.write_buffer(rejected, 0, &[0; 4]);
        }
        self.field_overlay = field_overlay;
        if let Some(overlay) = &mut self.overlay {
            let clouds = [parameters.coverage, parameters.kind];
            overlay.upload(&self.queue, frame, environment, clouds, reset);
        }
        Ok(())
    }

    /// Schedule the local light cache's fill for this frame and write its header.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "extinction is a small shader coefficient"
    )]
    #[expect(
        clippy::too_many_arguments,
        reason = "light cache upload forwards per-frame weather and camera state"
    )]
    fn upload_light(
        &mut self,
        weather: &WeatherMap,
        state: &State,
        frame: &ContributionFrame,
        inverse_raster: Mat4,
        travel: [f64; 2],
        reset: bool,
        weather_changing: bool,
    ) {
        let Some(environment) = frame.environment else {
            return;
        };
        let (_, kind) = weather.density_data(state);
        let (fine, coarse) = weather.volume.light_levels();
        let volume_anchor = weather.volume.anchor;
        let camera = [
            f64::from(frame.camera[0]) - travel[0] - volume_anchor[0],
            f64::from(frame.camera[2]) - travel[1] - volume_anchor[1],
        ];
        self.light_cache.set_selection(self.local_light);
        self.light_cache.upload(
            &self.queue,
            &light_cache::Frame {
                tick: frame.time.tick,
                weather_time: state.time(),
                newest_key: weather
                    .volume
                    .published_keys()
                    .map_or(0, |(_, keys)| keys.stamps[1].tick),
                path: environment.true_sun.toward_sun,
                extinction: kind.extinction() as f32,
                pixel_angle: pixel_angle(inverse_raster, frame.camera, self.active_extent()[1]),
                camera,
                anchor: volume_anchor,
                reset,
                capture: frame.time.capture,
                age: self.local_light_age,
                weather_rate: state.parameters().time_scale,
                weather_changing,
                fine: &fine,
                coarse: coarse.as_ref(),
            },
        );
    }

    pub(crate) fn invalidate_ground(&mut self) {
        if let Some(overlay) = &mut self.overlay {
            overlay.invalidate_ground();
        }
    }

    pub(crate) fn encode_overlay(
        &self,
        pass: &mut wgpu::ComputePass<'_>,
        shapes: Option<&crate::shapes::Shapes>,
    ) {
        if let Some(overlay) = &self.overlay {
            if overlay.ambient_due() {
                self.lighting.encode(pass, &self.environment, 0);
            }
            overlay.encode(pass, &self.environment, &self.trace_groups.weather, shapes);
        }
    }

    pub(crate) fn overlay_submitted(&mut self) {
        if let Some(overlay) = &mut self.overlay {
            overlay.submitted();
        }
    }

    pub(crate) fn overlay_runs(&self) -> bool {
        self.overlay.as_ref().is_some_and(overlay::Overlay::runs)
    }

    pub(crate) fn has_overlay(&self) -> bool {
        self.overlay.is_some()
    }

    pub(crate) fn encode(
        &mut self,
        index: usize,
        pass: &mut wgpu::ComputePass<'_>,
        frame: &ContributionFrame,
        shapes: Option<&crate::shapes::Shapes>,
    ) {
        if index == 0 {
            self.lighting
                .encode(pass, &self.environment, frame.exposure_side);
            return;
        }
        if index == 2 {
            self.temporal
                .encode(pass, self.active_extent(), frame.exposure_side);
            return;
        }
        pass.set_bind_group(0, self.environment.group(frame.exposure_side), &[]);
        pass.set_bind_group(2, &self.trace_groups.weather, &[]);
        if let Some(shapes) = shapes {
            pass.set_bind_group(3, &shapes.group, &[]);
        }
        if let Some(fill) = &self.programs.fill_light {
            self.light_cache.encode(pass, fill);
        }
        let [width, height] = self.active_extent();
        let Some(surface) = &self.programs.surface else {
            pass.set_pipeline(&self.programs.trace);
            let [columns, rows] = [width, height].map(|side| side.div_ceil(8 * self.trace_stride));
            pass.dispatch_workgroups(columns, rows, 1);
            return;
        };
        // The surface pass keeps or lists each off-phase land block; the phase
        // dispatch then traces the lattice and, in the rows after it, the listed
        // blocks. A frame that traces everything needs neither the pass nor the list.
        let mut listed_rows = 0;
        let [columns, rows] = [width, height].map(|side| side.div_ceil(8 * self.trace_stride));
        if self.trace_stride > 1 {
            if self.cost_arm.0.traces_land() {
                let side = self.temporal.clock.side(0, HistoryBinding::Previous);
                let kept = self
                    .trace_groups
                    .surface
                    .as_ref()
                    .map(|groups| &groups[side]);
                pass.set_pipeline(surface);
                pass.set_bind_group(2, kept, &[]);
                pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
            }
            listed_rows = (width * height).div_ceil(64 * columns);
        }
        pass.set_pipeline(&self.programs.trace);
        pass.set_bind_group(2, &self.trace_groups.weather, &[]);
        pass.dispatch_workgroups(columns, rows + listed_rows, 1);
    }

    pub(crate) fn field_runs(&self) -> bool {
        self.field_overlay != crate::FieldOverlay::Off
    }

    pub(crate) fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &ContributionFrame,
        field: bool,
    ) {
        if field {
            pass.set_pipeline(&self.field_pipeline);
            pass.set_bind_group(3, &self.field_group[frame.exposure_side], &[]);
        } else {
            pass.set_pipeline(&self.compose);
        }
        pass.set_bind_group(
            2,
            if frame.time.capture {
                &self.compose_group
            } else {
                self.temporal.result_group()
            },
            &[],
        );
        pass.draw(0..3, 0..1);
    }

    pub(crate) fn products(&self, upload_bytes: u64) -> SkyProducts {
        let side = self.temporal.clock.side(0, HistoryBinding::Previous);
        SkyProducts {
            transport: self.temporal.targets.textures[side][0].clone(),
            fresh_transport: self.textures[0].clone(),
            front: self.temporal.targets.textures[side][1].clone(),
            fresh_front: self.textures[1].clone(),
            phase_tables: self.lighting.phase.clone(),
            hemisphere_light: self.lighting.ambient.clone(),
            history_valid: self.committed.is_some_and(|s| s.history_valid),
            local_volumes: self.local_volumes,
            refresh_stride: self.quality.stride,
            trace_stride: self.committed.map_or(1, |s| s.trace_stride),
            active_extent: self.committed.map_or([0; 2], |s| s.active_extent),
            submitted_frames: self.ordinal,
            upload_bytes,
            raster_view_projection: self.committed.map_or([[0.0; 4]; 4], |s| s.raster),
            rejected_blocks: self.temporal.rejected().cloned(),
            bound_history: self.committed.is_some_and(|s| s.bound_history),
            refresh_response: self.committed.map_or("reset", |s| s.refresh_response),
            trace_phase: self.committed.map_or(0, |s| s.trace_phase),
            sun_direction: self.committed.map_or([0.0, 1.0, 0.0], |s| s.sun_direction),
            sun_cycle_angle: self.committed.map_or(0.0, |s| s.sun_cycle_angle),
            sun_cycle_y_delta: self.committed.map_or(0.0, |s| s.sun_cycle_y_delta),
        }
    }

    pub(crate) fn upload_bytes() -> u64 {
        (size_of::<Uniform>() + 32) as u64
    }

    pub(crate) fn resource_bytes(&self) -> Vec<(String, u64)> {
        let mut resources = target_bytes(&self.textures, &self.temporal.targets.textures);
        resources.extend(self.fixed_resource_bytes());
        resources
    }

    pub(crate) fn fixed_resource_bytes(&self) -> Vec<(String, u64)> {
        let mut resources = vec![
            ("cloud detail noise".into(), self.detail_noise.bytes()),
            ("cloud layer parameters".into(), self.params.size()),
            ("cloud phase tables".into(), self.lighting.phase.size()),
            (
                "cloud hemisphere light".into(),
                self.lighting.ambient.size(),
            ),
        ];
        if self.programs.fill_light.is_some() {
            resources.push(("cloud local light cache".into(), self.light_cache.bytes()));
        }
        if let Some(overlay) = &self.overlay {
            resources.push((
                "cloud sky overlay".into(),
                u64::from(overlay.texture.width()) * u64::from(overlay.texture.height()) * 48,
            ));
            resources.push(("cloud overlay rows".into(), 16));
        }
        resources
    }

    pub(crate) fn has_render_capacity(&self, extent: [u32; 2]) -> bool {
        let texture = &self.textures[0];
        extent[0].div_ceil(2) <= texture.width() && extent[1].div_ceil(2) <= texture.height()
    }

    fn active_extent(&self) -> [u32; 2] {
        if self.stops.per_pixel() {
            return self.render_extent.map(|side| side.div_ceil(2));
        }
        let extent = if self.follows_extent {
            self.render_extent
        } else {
            self.profile_extent
        };
        extent.map(|side| (side.div_ceil(2) * self.quality.layer_percent).div_ceil(100))
    }

    pub(crate) fn set_quality(&mut self, quality: Quality) {
        if self.quality != quality {
            self.quality = quality;
            self.invalidate();
        }
    }

    pub(crate) fn invalidate(&mut self) {
        self.temporal.clock.invalidate();
        self.refresh.invalidate();
        self.committed = None;
    }

    /// Let the trace change its reader, light and cost arm while it runs, as a diagnostic does.
    pub(crate) fn allow_choices(&mut self) {
        self.programs.allow_choices();
    }

    /// Select where lit valley samples take their local light.
    pub(crate) fn set_local_light(&mut self, light: light_cache::LocalLight, age: f64, fill: u32) {
        self.light_cache.set_fill(fill);
        self.local_light = light;
        self.local_light_age = age;
    }

    /// The local light cache's selection, fill, size and fallbacks so far.
    pub(crate) fn light_record(&self) -> Option<light_cache::LightRecord> {
        self.light_cache.applies().then_some(self.light_record)
    }

    fn look(&self, kind: Type, coverage: f64, mean_cosine: f32, sun_y: f32) -> [f32; 4] {
        let (ground, banks) = match self.deck_light {
            DeckLight::Own => (1.0, 0.0),
            DeckLight::Shared => (
                ground_share(kind, coverage, f64::from(mean_cosine), f64::from(sun_y)),
                far_banks(kind, coverage),
            ),
        };
        #[expect(
            clippy::cast_precision_loss,
            reason = "a percentage and a sample count fit a float"
        )]
        let [sunlight, lengthen] = [self.quality.sunlight, self.quality.lengthen].map(|n| n as f32);
        [sunlight / 100.0, lengthen, ground, banks]
    }

    pub(crate) fn set_overlay_cadence(&mut self, slices: u32) {
        if let Some(overlay) = &mut self.overlay {
            overlay.set_cadence(slices);
        }
    }
}

/// Which light a deck is drawn with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DeckLight {
    /// The view's own, tuned by eye.
    #[default]
    Own,
    /// The one that the sky overlay integrates for all that the deck lights.
    Shared,
}

impl DeckLight {
    /// The line that tells a shader which light it has.
    fn constant(self) -> String {
        format!("const SHARED_LIGHT: bool = {};", self == Self::Shared)
    }
}

/// The share of a clear day's light that the weather is expected to leave the ground: what crosses
/// a deck as thick as this kind's cells, over the part of the sky that is covered. The sky overlay
/// measures the real one, and this stands in until its first picture.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a share narrows to a shader float"
)]
fn ground_share(kind: Type, coverage: f64, mean_cosine: f64, sun_y: f64) -> f32 {
    let [least, most] = kind.depth;
    let depth =
        f64::midpoint(least, most) * (1.0 - f64::midpoint(kind.profile[0], kind.profile[1]));
    let turned = (1.0 - mean_cosine) * kind.extinction() * depth;
    let through = (2.0 / 3.0 + sun_y.max(0.0)) / (4.0 / 3.0 + turned);
    (1.0 - coverage.clamp(0.0, 1.0) * kind.deck * (1.0 - through.min(1.0))) as f32
}

/// How far the banks of this sky close the gaps between them where a view passes many: not at all for
/// heaps, or where little of the sky is cloud.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a share narrows to a shader float"
)]
fn far_banks(kind: Type, coverage: f64) -> f32 {
    let ease = |low: f64, high: f64, at: f64| {
        let share = ((at - low) / (high - low)).clamp(0.0, 1.0);
        share * share * (3.0 - 2.0 * share)
    };
    (ease(0.55, 0.75, kind.deck) * ease(0.4, 0.8, coverage)) as f32
}

#[expect(
    clippy::cast_precision_loss,
    reason = "layer dimensions and the refresh stride are representable in f32"
)]
fn view_crosses_refresh_block(
    inverse_raster: Mat4,
    previous_raster: Mat4,
    camera: Vec3,
    extent: [u32; 2],
    stride: u32,
) -> bool {
    let half_extent = Vec2::from_array(extent.map(|side| side as f32)) * 0.5;
    let block = stride as f32;
    // The corners bound the turn's screen-space displacement. Directions
    // isolate rotation and projection from translation, which cloud history
    // already reprojects through its front. Subtexel raster jitter fits inside
    // a sparse block.
    [
        Vec2::new(-1.0, -1.0),
        Vec2::new(1.0, -1.0),
        Vec2::new(-1.0, 1.0),
        Vec2::new(1.0, 1.0),
    ]
    .into_iter()
    .any(|corner| {
        let world = inverse_raster * corner.extend(0.0).extend(1.0);
        let ray = world.truncate() - camera * world.w;
        let old = previous_raster * ray.extend(0.0);
        old.w <= 0.0
            || ((old.truncate().truncate() / old.w - corner) * half_extent).length_squared()
                > block * block
    })
}

fn declaration(name: &str, kind: AfterOpaqueKind, accesses: Vec<EffectAccess>) -> AfterOpaquePass {
    AfterOpaquePass {
        name: name.into(),
        kind,
        cadence: EffectCadence::EveryFrame,
        accesses,
        depth: kind != AfterOpaqueKind::PreTone,
        write_depth: false,
        refraction: false,
        images: thrum_render::contribution::AfterOpaqueImages::None,
    }
}

fn target_bytes(
    fresh: &[wgpu::Texture; 2],
    history: &[[wgpu::Texture; 2]; 2],
) -> Vec<(String, u64)> {
    fresh
        .iter()
        .chain(history.iter().flatten())
        .enumerate()
        .map(|(index, texture)| {
            (
                format!("cloud layer texture {index}"),
                u64::from(texture.width())
                    * u64::from(texture.height())
                    * u64::from(texture.depth_or_array_layers())
                    * 8,
            )
        })
        .chain(std::iter::once((
            "cloud history storage scales".into(),
            2 * temporal::SCALE_BYTES,
        )))
        .collect()
}

pub(crate) fn parameter_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("cloud layer parameters"),
        size: size_of::<Uniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn stop_view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests;

pub(crate) const SCATTERING: &str = include_str!("layer/scattering.wgsl");

pub(crate) fn sun_source(group: u32) -> String {
    format!(
        "@group({group}) @binding(5) var sun_near: texture_2d_array<f32>;
         @group({group}) @binding(6) var sun_middle: texture_2d_array<f32>;
         @group({group}) @binding(7) var sun_far: texture_2d_array<f32>;
         struct CloudMapping {{
             region: vec4<f32>, plane_drift: vec4<f32>, path_border: vec4<f32>,
             far_value: vec4<f32>, near: vec4<f32>, middle: vec4<f32>,
         }}
         @group({group}) @binding(8) var<uniform> mapping: CloudMapping;
         @group({group}) @binding(13) var noise_sampler: sampler;
         {}\n{}",
        include_str!("layer/sun.wgsl"),
        include_str!("layer/sun_windows.wgsl"),
    )
}

/// The angle one raster row spans at the view's centre, for the local light
/// cache's fill footprint.
#[expect(clippy::cast_precision_loss, reason = "raster rows are small")]
fn pixel_angle(inverse_raster: Mat4, camera: [f32; 3], rows: u32) -> f32 {
    let camera = Vec3::from_array(camera);
    let ray = |v: f32| {
        let clip = inverse_raster * glam::Vec4::new(0.0, 1.0 - 2.0 * v, 0.0, 1.0);
        (clip.truncate() / clip.w - camera).normalize_or_zero()
    };
    let rows = rows.max(1) as f32;
    (ray(0.5 + 1.0 / rows) - ray(0.5)).length().max(1.0 / rows)
}
