//! A finite convective line selected instead of the fair-weather lattice.
//! A model sample supplies all views, lighting and ground optical depth.
mod graph;
mod grid;
mod lighting;
mod mist;
mod optics;
pub use optics::front_extinction;
mod prepare;
mod shower;

use super::{EnvironmentProducts, Uniform};
use crate::{WeatherInput, noise::Noise};
use bytemuck::Zeroable as _;
use grid::{Bins, Grid, Parameters};
use thrum_cloud_model::{Cirrus, Front, FrontFrame, State};
use thrum_render::{
    contribution::{
        ContributionFrame, ContributionPasses, EffectGraph, QualityError, QualityInvalidation,
        QualityKnob, QualitySettings, SceneContribution, SceneSurface,
    },
    memory::{MemoryHeld, MemoryTally},
    runtime::FrameError,
};

const FILL: &str = "cloud front density";
const LIGHT: &str = "cloud front lighting";
const SHADOW: &str = "cloud front shadow";
const OVERLAY: &str = "cloud sky overlay";

/// Statistics from the latest submitted convective sky. These are counts,
/// independent of timestamp availability or the presentation cadence.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrontReport {
    /// Actual selected quality level, including any governor change.
    pub quality: u32,
    /// Trace rectangle in texels, before reconstruction.
    pub extent: [u32; 2],
    /// Number of contributing parcels at this weather tick.
    pub parcels: usize,
    /// Airborne rain concentration at the eye, dimensionless in [0,1].
    pub rain: f32,
    /// Instances submitted for nearby rain. Zero outside the shaft.
    pub streaks: u32,
    /// Bytes written to GPU buffers during this submission.
    pub upload_bytes: u64,
    /// Sum of active ground-row extinction bounds in 1/m, before
    /// erosion and surface affinity. None without a local layer.
    pub ground_peak: Option<f32>,
    /// Wake samples in the current density upload.
    pub air_wakes: usize,
}

pub(crate) struct Sky {
    source: Front,
    seed: u32,
    input: WeatherInput,
    extent: [u32; 2],
    mist: Option<crate::GroundConfig>,
    surface_rain: bool,
    quality: QualitySettings,
    gpu: Option<Box<Gpu>>,
}

struct Kernel {
    pipeline: thrum_render::runtime::ComputePipeline,
    group: wgpu::BindGroup,
}

#[derive(Clone, Copy)]
struct Origins {
    line: [f32; 2],
    air: Option<[f32; 2]>,
    ice: Option<[f32; 2]>,
}

impl Origins {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "history follows GPU positions"
    )]
    fn at(line: [f32; 2], sample: Option<&FrontFrame>) -> Self {
        Self {
            line,
            ice: sample.map(|a| {
                let [u, _, v] = a.outflow_origin();
                [u as f32, v as f32]
            }),
            air: sample.and_then(FrontFrame::mixed_layer).map(|a| {
                let [u, _, v] = a.origin();
                [u as f32, v as f32]
            }),
        }
    }

    fn upper_drift(self, prior: Option<Self>) -> [f32; 4] {
        self.ice
            .zip(prior.and_then(|p| p.ice))
            .map_or([0.; 4], |(a, b)| [a[0] - b[0], a[1] - b[1], 0., 0.])
    }

    fn drift(self, prior: Option<Self>) -> [f32; 4] {
        let past = prior.unwrap_or(self);
        let [dx, dz] = self
            .air
            .zip(past.air)
            .map_or([0.0; 2], |(a, b)| [a[0] - b[0], a[1] - b[1]]);
        [
            dx,
            dz,
            self.line[0] - past.line[0],
            self.line[1] - past.line[1],
        ]
    }
}

struct Gpu {
    queue: wgpu::Queue,
    generation: u64,
    environment: EnvironmentProducts,
    params: wgpu::Buffer,
    view: wgpu::Buffer,
    parcels: wgpu::Buffer,
    indices: wgpu::Buffer,
    columns: wgpu::Buffer,
    transport: [wgpu::Texture; 2],
    noise: Noise,
    ground: wgpu::Texture,
    mapping: wgpu::Buffer,
    overlay: wgpu::Texture,
    density: wgpu::Texture,
    lighting: wgpu::Texture,
    shallow_density: wgpu::Texture,
    shallow_lighting: wgpu::Texture,
    ice: wgpu::Texture,
    fill: Kernel,
    light: lighting::Lighting,
    shadow: Kernel,
    mist: Option<Box<mist::Mist>>,
    trace: Kernel,
    faces: wgpu::BindGroup,
    reflect: Kernel,
    compose: thrum_render::runtime::RenderPipeline,
    streaks: thrum_render::runtime::RenderPipeline,
    shower_light: wgpu::Buffer,
    blend: wgpu::BindGroup,
    grid: Grid,
    bins: Bins,
    capacity: [u32; 2],
    active: [u32; 2],
    field: Option<FrontFrame>,
    previous: Option<Origins>,
    pending: Option<Origins>,
    report: FrontReport,
}

impl Sky {
    fn install(&mut self, gpu: Gpu) {
        self.input.begin_front(
            gpu.resources(),
            (gpu.ground.clone(), gpu.mapping.clone()),
            gpu.mist.as_ref().map(|m| m.products()),
        );
        self.gpu = Some(Box::new(gpu));
    }
    pub(crate) fn new(
        source: Front,
        seed: u32,
        extent: [u32; 2],
        input: WeatherInput,
        mist: Option<crate::GroundConfig>,
        surface_rain: bool,
    ) -> Result<Self, crate::Error> {
        let quality=QualitySettings::new(vec![QualityKnob{
            name:"cloud front quality".into(),
            effect:"Cloud sample spacing, resolution and storm light scattering, from economy through balanced to fine",
            value:2,
            range:0..=2,
            invalidation:QualityInvalidation::EffectHistory,
            governor_steps:Some([2,1,0]),
        }]).map_err(|_|crate::Error::Unsupported("front quality declaration"))?;
        Ok(Self {
            source,
            seed,
            extent,
            input,
            mist,
            surface_rain,
            quality,
            gpu: None,
        })
    }
}

impl SceneContribution for Sky {
    fn pass_owners(
        &self,
        pass: thrum_render::timing::ContributedPass,
    ) -> thrum_render::timing::PassOwners {
        use thrum_render::timing::{ContributedPass, PassOwners};
        match pass {
            ContributedPass::Upload
            | ContributedPass::Compute
            | ContributedPass::Effect(_)
            | ContributedPass::AfterOpaque(_) => PassOwners::system("clouds"),
            // It draws in passes of its own, never in the scene's.
            _ => PassOwners::none(),
        }
    }

    fn memory(&self) -> Vec<MemoryHeld> {
        let Some(gpu) = &self.gpu else {
            return Vec::new();
        };
        let mut held = MemoryTally::default();
        for texture in [
            &gpu.density,
            &gpu.lighting,
            &gpu.shallow_density,
            &gpu.shallow_lighting,
            &gpu.ice,
        ] {
            held.texture("cloud density and light", texture);
        }
        for texture in gpu.transport.iter().chain([&gpu.overlay]) {
            held.texture("traced sky", texture);
        }
        held.texture("cloud shadow on the ground", &gpu.ground);
        gpu.noise.tally(&mut held);
        for buffer in [&gpu.parcels, &gpu.indices, &gpu.columns] {
            held.buffer("parcels", buffer);
        }
        vec![held.finish(
            "clouds",
            Some("ground mist and small tables are not counted"),
        )]
    }

    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: true,
            compute: false,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn supports_candidate_preparation(&self) -> bool {
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn prepare_candidate(
        &self,
        surface: &SceneSurface<'_>,
    ) -> Result<thrum_render::contribution::ContributionCandidate, FrameError> {
        let (gpu, init) = self.prepare(surface)?;
        let graph = gpu.graph();
        Ok(thrum_render::contribution::ContributionCandidate::new(
            self.passes(),
            graph,
            move |sky: &mut Self| sky.install(gpu),
        )
        .with_initialization(vec![init]))
    }

    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        let (gpu, init) = self.prepare(surface)?;
        surface.queue.submit([init]);
        self.install(gpu);
        Ok(())
    }

    fn needs_render_capacity(&self, extent: [u32; 2]) -> bool {
        self.gpu
            .as_ref()
            .is_some_and(|gpu| (0..2).any(|axis| extent[axis] > gpu.capacity[axis]))
    }

    fn quality_knobs(&self) -> Vec<QualityKnob> {
        self.quality.knobs().to_vec()
    }

    fn set_quality_knob(&mut self, name: &str, value: u32) -> Result<(), QualityError> {
        self.quality.set(name, value)
    }

    fn commit_quality_knobs(&mut self) -> QualityInvalidation {
        let change = self.quality.commit();
        if change != QualityInvalidation::None
            && let Some(gpu) = &mut self.gpu
        {
            gpu.previous = None;
        }
        change
    }

    fn effect_graph(&self) -> EffectGraph {
        self.gpu
            .as_deref()
            .map_or_else(EffectGraph::default, Gpu::graph)
    }

    fn encode_upload(&mut self, _encoder: &mut wgpu::CommandEncoder, frame: &ContributionFrame) {
        let Some(gpu) = &mut self.gpu else { return };
        let (state, surface) = self.input.front_state();
        let state = state.filter(|s| s.tick() == frame.time.tick);
        let quality = self.quality.knobs()[0].value;
        let bytes = gpu.mist.as_mut().map_or(0, |m| {
            m.upload(&gpu.queue, frame, state.as_deref(), surface, quality)
        });
        gpu.upload(
            frame,
            &self.source,
            state.as_deref(),
            quality,
            self.surface_rain,
        );
        gpu.report.upload_bytes += bytes;
    }

    fn encode_effect(
        &mut self,
        index: usize,
        pass: &mut wgpu::ComputePass<'_>,
        frame: &ContributionFrame,
    ) {
        let Some(gpu) = &self.gpu else { return };
        let [w, h, d] = [
            gpu.density.width(),
            gpu.density.height(),
            gpu.density.depth_or_array_layers(),
        ];
        // The small volume uses a linear tail behind the last bank slab.
        // Unused levels are never sampled when the layer has no sources.
        let shallow = gpu.shallow_density.size();
        let extra = if gpu.bins.sources.len() > gpu.bins.line_count {
            (shallow.width * shallow.height * shallow.depth_or_array_layers).div_ceil(w * h * 4)
        } else {
            0
        };
        let groups = [w / 8, h / 4, d / 4 + extra];
        let (kernel, groups) = match index {
            0 => (&gpu.fill, groups),
            2 => {
                let diffuse = gpu.report.quality == 2
                    && gpu.bins.line_count > 0
                    && frame
                        .environment
                        .is_none_or(|e| e.true_sun.toward_sun[1] > -0.10);
                gpu.light.encode(pass, groups, diffuse);
                return;
            }
            1 => (
                &gpu.shadow,
                [
                    gpu.ground.width().div_ceil(8),
                    gpu.ground.height().div_ceil(8),
                    1,
                ],
            ),
            3 => {
                pass.set_pipeline(&gpu.reflect.pipeline);
                pass.set_bind_group(0, gpu.environment.group(frame.exposure_side), &[]);
                pass.set_bind_group(1, &gpu.faces, &[]);
                pass.set_bind_group(2, &gpu.reflect.group, &[]);
                pass.dispatch_workgroups(
                    gpu.overlay.width().div_ceil(8),
                    gpu.overlay.height().div_ceil(8),
                    6,
                );
                return;
            }
            _ => {
                if let Some(mist) = &gpu.mist {
                    mist.encode(index - 4, pass, &gpu.environment, frame.exposure_side);
                }
                return;
            }
        };
        pass.set_pipeline(&kernel.pipeline);
        pass.set_bind_group(0, &kernel.group, &[]);
        pass.dispatch_workgroups(groups[0], groups[1], groups[2]);
    }

    fn after_opaque_runs(&self, _index: usize, _frame: &ContributionFrame) -> bool {
        // The visibility trace and its only consumer form one unit.
        // Ground mist has already entered the view volume. With no
        // upper condensate there is nothing to composite or reproject.
        self.gpu
            .as_ref()
            .is_some_and(|gpu| gpu.pending.is_some() || gpu.report.streaks > 0)
    }

    fn encode_after_opaque(
        &mut self,
        _index: usize,
        pass: &mut wgpu::ComputePass<'_>,
        frame: &ContributionFrame,
    ) {
        if let Some(gpu) = &self.gpu {
            pass.set_pipeline(&gpu.trace.pipeline);
            pass.set_bind_group(0, gpu.environment.group(frame.exposure_side), &[]);
            pass.set_bind_group(2, &gpu.trace.group, &[]);
            pass.dispatch_workgroups(gpu.active[0].div_ceil(8), gpu.active[1].div_ceil(8), 1);
        }
    }

    fn draw_after_opaque(
        &self,
        _index: usize,
        pass: &mut wgpu::RenderPass<'_>,
        _frame: &ContributionFrame,
    ) {
        if let Some(gpu) = &self.gpu {
            pass.set_pipeline(&gpu.compose);
            pass.set_bind_group(2, &gpu.blend, &[]);
            pass.draw(0..3, 0..1);
            if gpu.report.streaks > 0 {
                pass.set_pipeline(&gpu.streaks);
                pass.draw(0..6, 0..gpu.report.streaks);
            }
        }
    }

    fn submitted(&mut self, history_advanced: bool) {
        if let Some(gpu) = &mut self.gpu {
            if history_advanced {
                gpu.previous = gpu.pending.take();
            }
            self.input.submitted_front(gpu.report);
        }
    }
}

impl Gpu {
    fn resources(&self) -> Vec<(String, u64)> {
        let bytes = |t: &wgpu::Texture, stride| {
            u64::from(t.width())
                * u64::from(t.height())
                * u64::from(t.depth_or_array_layers())
                * stride
        };
        let mut resources = vec![
            ("front condensate".into(), bytes(&self.density, 4)),
            ("near rain lighting".into(), self.shower_light.size()),
            ("cirrus releases".into(), bytes(&self.ice, 4)),
            ("front lighting".into(), bytes(&self.lighting, 4)),
            (
                "mixed layer".into(),
                bytes(&self.shallow_density, 4) + bytes(&self.shallow_lighting, 4),
            ),
            ("front noise".into(), self.noise.bytes()),
            ("lifted layer".into(), self.columns.size()),
            (
                "front view transport and depth".into(),
                self.transport.iter().map(|t| bytes(t, 8)).sum(),
            ),
            (
                "front Sun path".into(),
                bytes(&self.ground, 8) + self.mapping.size(),
            ),
            ("front sky light".into(), bytes(&self.overlay, 8)),
            (
                "front bins and parcels".into(),
                self.indices.size() + self.parcels.size(),
            ),
            (
                "front view and field parameters".into(),
                self.params.size() + self.view.size(),
            ),
        ];
        if let Some(cells) = self.light.scratch() {
            resources.push(("storm diffusion".into(), cells.size()));
        }
        if let Some(mist) = &self.mist {
            resources.extend(mist.resources());
        }
        resources
    }
    // The front keeps reporting local rain even when a surface provider
    // owns the visible drops. Only one producer draws open-air streaks.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the front bounds the liquid mixing ratio"
    )]
    fn shower(
        frame: &ContributionFrame,
        sample: Option<&FrontFrame>,
        state: Option<&State>,
        below_top: bool,
        quality: u32,
        surface_rain: bool,
    ) -> (f32, shower::Shower) {
        let rain = sample.filter(|_| below_top).map_or(0.0, |field| {
            field
                .concentrations(frame.camera.map(f64::from))
                .expect("finite view position")[2] as f32
        });
        let drops = state
            .filter(|_| !surface_rain)
            .map_or_else(shower::Shower::default, |state| {
                shower::Shower::at(state, rain, frame.camera, quality, &frame.time)
            });
        (rain, drops)
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded active front and wrapped noise offsets fit the GPU view"
    )]
    fn upload_deck(
        queue: &wgpu::Queue,
        columns: &wgpu::Buffer,
        sheet: Option<&thrum_cloud_model::Deck>,
    ) -> [f32; 4] {
        let mut deck = [0.; 4];
        if let Some(layer) = sheet {
            let [u, v] = layer.travel();
            deck = [
                u as f32,
                v as f32,
                layer.evaporation() as f32,
                layer.depth_scale() as f32,
            ];
            queue.write_buffer(columns, 0, bytemuck::cast_slice(layer.columns()));
        }
        deck
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded active front and wrapped noise offsets fit the GPU view"
    )]
    fn upload_ice(
        queue: &wgpu::Queue,
        texture: &wgpu::Texture,
        ice: Option<&Cirrus>,
        [x, y, z]: [f32; 3],
        [nx, nz]: [f32; 2],
    ) -> [[f32; 4]; 3] {
        let mut plume = [0.0; 4];
        let mut upper = [0.0; 4];
        let mut lag = [0.0; 4];
        if let Some(layer) = ice {
            if let Some(p) = layer.plume() {
                plume = [
                    p.centre[0] as f32,
                    p.centre[1] as f32,
                    1.0 / p.radius as f32,
                    p.mixing as f32,
                ];
            }
            let [ax, top, az] = layer.origin();
            let u = x - ax as f32;
            let v = z - az as f32;
            upper = [
                nz * u - nx * v,
                nx * u + nz * v,
                top as f32 - y,
                layer.depth() as f32,
            ];
            let [lx, lz] = layer.lag();
            lag = [
                lx as f32,
                lz as f32,
                layer.optical_depth() as f32,
                1.0 / layer.period() as f32,
            ];
            queue.write_texture(
                texture.as_image_copy(),
                bytemuck::cast_slice(layer.releases()),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(Cirrus::SIDE * 4),
                    rows_per_image: Some(Cirrus::SIDE),
                },
                texture.size(),
            );
        }
        [upper, lag, plume]
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded sounding and crystal fraction fit the GPU view"
    )]
    fn ice_optics(sample: Option<&FrontFrame>) -> [f32; 4] {
        let Some(field) = sample else { return [0.; 4] };
        let [offset, gradient, cap] = field.freezing_profile();
        let columns = field.cirrus().map_or(0.0, Cirrus::smooth_column_fraction);
        [offset, gradient, cap, columns].map(|v| v as f32)
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded active front and wrapped noise offsets fit the GPU view"
    )]
    fn upload(
        &mut self,
        frame: &ContributionFrame,
        source: &Front,
        state: Option<&State>,
        quality: u32,
        surface_rain: bool,
    ) {
        let sample = state.map(|s| {
            if let Some(field) = &mut self.field {
                source.sample_into(s, field);
            } else {
                self.field = Some(source.frame(s));
            }
            self.field.as_ref().expect("sampled this state")
        });
        self.bins.fill(self.grid, sample);
        let ice = sample.and_then(FrontFrame::cirrus);
        let sheet = sample.and_then(FrontFrame::deck);
        let deck = Self::upload_deck(&self.queue, &self.columns, sheet);
        let active = !self.bins.sources.is_empty() || ice.is_some() || sheet.is_some();
        if !self.bins.sources.is_empty() {
            self.queue
                .write_buffer(&self.parcels, 0, bytemuck::cast_slice(&self.bins.sources));
        }
        self.queue
            .write_buffer(&self.indices, 0, bytemuck::cast_slice(&self.bins.indices));
        let [nx, nz] = sample
            .map_or([0.0, 1.0], FrontFrame::normal)
            .map(|v| v as f32);
        let [x, y, z] = sample
            .filter(|_| active)
            .map_or([0.0; 3], FrontFrame::origin)
            .map(|v| v as f32);
        let time = state.filter(|_| active).map_or(0.0, State::time) as f32;
        let [sx, sy, sz] = frame
            .environment
            .map_or([0.0, 1.0, 0.0], |env| env.true_sun.toward_sun);
        let (scale, step, ground_rays) = match quality {
            0 => (60, 187.0, 1.0),
            1 => (80, 113.0, 2.0),
            _ => (100, 67.0, 4.0),
        };
        self.active = std::array::from_fn(|i| {
            (frame.render_extent[i] * scale)
                .div_ceil(200)
                .min(self.capacity[i].div_ceil(2))
        });
        let [lx, ly, lz] = self.grid.low;
        let [dx, dy, dz] = self.grid.span;
        let extensive = sheet.filter(|layer| layer.width() > 2. * layer.linear_radius());
        let [along, ascent, normal] = source.detail_velocity().map(|v| v as f32);
        let [u, v] = source.outflow_velocity().map(|v| v as f32);
        // Advection translates every scale. The change in wind across
        // the layer stretches the finer strands over their 195 m scale.
        let [ix, iz] = source.outflow_shear().map(|v| v as f32);
        let lag = ix.hypot(iz);
        let fibre = optics::ICE_PERIOD / 20.0;
        let scale = (1.0 / (lag + fibre) / lag.max(1e-6)).sqrt();
        let mut overturn = [thrum_cloud_model::MixedLayer::PERIOD as f32, 0.0, 0.0, 0.0];
        overturn[1] = sheet.map_or(1.0, |layer| layer.mixing() as f32);
        overturn[2] = f32::from(source.deck_layers());
        if let Some(layer) = extensive {
            overturn[3] = layer.linear_radius() as f32;
        }
        // Use the source's physical depth for both the view and lighting
        // samples. The appearance of a first deep parcel must never change
        // the resolution of an independent layer in the same source.
        let mut occupied = self.bins.occupied;
        occupied[0][3] = if deck[3] > 0. {
            (deck[3] / 1000.).min(1.)
        } else {
            1.
        };
        let mut air = [0.0; 4];
        let eye_x = frame.camera[0] - x;
        let eye_z = frame.camera[2] - z;
        let mut lift = [nz * eye_x - nx * eye_z, nx * eye_x + nz * eye_z, 0.0, 0.0];
        occupied[1][3] = frame.camera[1] - y;
        if let Some(layer) = sample.and_then(FrontFrame::mixed_layer) {
            let [base, top] = layer.limits();
            overturn[0] = layer.period() as f32;
            if !source.has_cold_pool()
                && !source.has_deck()
                && layer.period() < thrum_cloud_model::MixedLayer::PERIOD
            {
                occupied[0][3] = ((top - base) as f32 / 1000.).clamp(0.15, 1.);
            }
            // The first and last two rows are clear. A periodic sampler
            // wraps only horizontal coordinates inside the height test.
            let step = (top - base) / f64::from(grid::MIXED_ROWS - 4);
            let [ax, _, az] = layer.origin();
            let shift_x = x - ax as f32;
            let shift_z = z - az as f32;
            air = [
                nz * shift_x - nx * shift_z,
                nx * shift_x + nz * shift_z,
                (base - 2.0 * step) as f32,
                (1.0 / (top - base + 4.0 * step)) as f32,
            ];
            lift[2] = layer.rise() as f32;
        }
        lift[3] = self.bins.rain_top;
        let [upper, lag, plume] =
            Self::upload_ice(&self.queue, &self.ice, ice, [x, y, z], [nx, nz]);
        let profile = self.grid.shadow_profile(source, deck[3], air, upper);
        let (receiver, validity, mapping) = grid::sunlight(
            frame.camera,
            y,
            [sx, sy, sz],
            self.ground.width(),
            extensive.map(|_| ly + dy),
            profile,
            active || self.mist.as_ref().is_some_and(|m| m.active),
        );
        let params = Parameters {
            freezing: Self::ice_optics(sample),
            levels: profile.levels(),
            plume,
            deck,
            overturn,
            upper,
            lag,
            occupied,
            air,
            lift,
            origin: [x, y, z, time * Front::RAIN_FALL_SPEED as f32],
            outflow: [ix * scale, iz * scale, time * u, time * v],
            phases: self.bins.phases,
            direction: [nx, nz, step, 340.0],
            minimum: [
                lx,
                ly,
                lz,
                f32::from(u8::from(self.bins.line_count > 0 || sheet.is_some())),
            ],
            span: [
                dx,
                dy,
                dz,
                if overturn[3] > 0. {
                    thrum_cloud_model::Deck::PATH_LIMIT as f32
                } else {
                    90_000.
                },
            ],
            sun: [nz * sx - nx * sz, sy, nx * sx + nz * sz, validity],
            receiver,
            detail: [
                time * along * 0.4,
                time * ascent * 0.31,
                time * normal * 0.4,
                ground_rays,
            ],
        };
        let (rain, drops) = Self::shower(
            frame,
            sample,
            state,
            frame.camera[1] - y < self.bins.rain_top,
            quality,
            surface_rain,
        );
        let ground = self.mist.as_ref().map(|mist| mist.work(state));
        self.report = FrontReport {
            ground_peak: ground.map(|(peak, _)| peak),
            air_wakes: ground.map_or(0, |(_, count)| count),
            rain,
            streaks: drops.instances,
            quality,
            extent: self.active,
            parcels: self.bins.sources.len(),
            upload_bytes: self.params.size()
                + self.view.size()
                + self.mapping.size()
                + size_of_val(&self.bins.sources[..]) as u64
                + size_of_val(&self.bins.indices[..]) as u64
                + sheet.map_or(0, |a| size_of_val(a.columns()) as u64)
                + ice.map_or(0, |a| size_of_val(a.releases()) as u64),
        };
        let now = Origins::at(
            if sheet.is_some() {
                [deck[0], deck[1]]
            } else {
                [x, z]
            },
            sample,
        );
        self.pending = active.then_some(now);
        let view = Uniform {
            weather: drops.records,
            physical: [sx, sy, sz, 0.0],
            drift: now.drift(self.previous),
            heights: now.upper_drift(self.previous),
            temporal: [
                u32::from(!frame.history_reset && self.previous.is_some()),
                0,
                1,
                0,
            ],
            render_extent: frame.render_extent,
            active_extent: self.active,
            inverse_raster: glam::Mat4::from_cols_array_2d(&frame.view_proj)
                .inverse()
                .to_cols_array_2d(),
            ..Uniform::zeroed()
        };
        self.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        self.queue
            .write_buffer(&self.mapping, 0, bytemuck::bytes_of(&mapping));
        self.queue
            .write_buffer(&self.view, 0, bytemuck::bytes_of(&view));
    }
}

#[cfg(test)]
mod tests {
    use super::Origins;

    #[test]
    fn history_travel_follows_the_air_separately_from_the_front() {
        let a = Origins {
            line: [20.0, -60.0],
            air: Some([10.0, -10.0]),
            ice: Some([-30., 5.]),
        };
        let b = Origins {
            line: [26.0, -42.0],
            air: Some([17.0, -11.0]),
            ice: Some([-10., -4.]),
        };
        assert_eq!(a.drift(None), [0.0; 4]);
        assert_eq!(b.upper_drift(Some(a)), [20., -9., 0., 0.]);
        assert_eq!(b.upper_drift(Some(Origins { ice: None, ..a })), [0.; 4]);
        assert_eq!(b.drift(Some(a)), [7.0, -1.0, 6.0, 18.0]);
        assert_eq!(b.drift(Some(b)), [0.0; 4]);
        assert_eq!(
            b.drift(Some(Origins { air: None, ..a })),
            [0.0, 0.0, 6.0, 18.0]
        );
    }
}
