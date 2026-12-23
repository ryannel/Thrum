//! Small, moving bodies of water rendered in the same HDR view as mapped water.
//! The caller supplies the visible skin of each compartment, jet or drop. There
//! is no inventory here. The scene's fixed-step solver remains authoritative.
mod background;
use bytemuck::{Pod, Zeroable};
use thrum_render::{
    atmosphere::EnvironmentProducts,
    contribution::{
        AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, ContributionFrame, ContributionPasses,
        EffectCadence, EffectGraph, EffectTime, SceneContribution, SceneSurface,
    },
    runtime::FrameError,
};

const PASS: &str = "local water";
/// A point on a liquid boundary in world space.
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
#[repr(C)]
pub struct Vertex {
    /// World metres.
    pub position: [f32; 3],
    /// Outward unit normal.
    pub normal: [f32; 3],
    /// Optical column length in metres at normal incidence.
    pub thickness: f32,
    /// Portion of the column occupied by entrained air, from zero to one.
    pub aeration: f32,
    /// Zero for a free surface, one for a narrow free jet or droplet.
    pub curved: f32,
    /// World displacement since the preceding submitted view, metres.
    pub displacement: [f32; 3],
    /// Local material coordinates in metres. On a turbulent jet supply
    /// azimuth in radians and signed axial distance in inlet radii.
    pub material: [f32; 2],
    /// Inlet Weber number at the integral scale and parcel age in eddy
    /// turnovers. Supply zero for smooth sheets and isolated drops.
    pub turbulence: [f32; 2],
}

/// A bounded stream of liquid triangles. Register after the mapped surface for
/// depth rejection against the outside water and blending over its colour.
pub struct Liquid<F> {
    fill: F,
    capacity: usize,
    dropped: std::sync::Arc<std::sync::atomic::AtomicU64>,
    vertices: Vec<Vertex>,
    live: bool,
    prepared: Option<Prepared>,
    committed: Option<EffectTime>,
    pending: Option<EffectTime>,
}

impl<F> Liquid<F>
where
    F: FnMut(&ContributionFrame, f32, &mut Vec<Vertex>) + Send + 'static,
{
    /// Reserve a maximum number of triangles. On upload append complete triangles
    /// to the cleared scratch vector. The second argument is the interval in
    /// seconds since the last presentation, zero after discontinuities. The
    /// callback only reads simulation endpoints and writes presentation geometry.
    /// An incomplete or excess triangle is dropped and counted. A debug
    /// build also asserts the producer contract when recording.
    pub fn new(max_triangles: u32, fill: F) -> Self {
        Self {
            fill,
            capacity: (max_triangles as usize).saturating_mul(3),
            dropped: std::sync::Arc::default(),
            vertices: Vec::new(),
            live: false,
            prepared: None,
            committed: None,
            pending: None,
        }
    }

    /// Choose at scene construction whether to trace light through the
    /// already drawn environment, including other water. The portable
    /// low-cost setting samples the shared opaque copy and sky.
    #[must_use]
    pub fn with_scene_paths(mut self, enabled: bool) -> Self {
        self.live = enabled;
        self
    }

    /// Cumulative vertices omitted by this stream. No readback is required.
    #[must_use]
    pub fn dropped_vertices(&self) -> std::sync::Arc<std::sync::atomic::AtomicU64> {
        std::sync::Arc::clone(&self.dropped)
    }
}
fn interval(previous: Option<EffectTime>, time: EffectTime) -> f32 {
    let Some(old) = previous.filter(|p| {
        p.epoch == time.epoch
            && p.timeline == time.timeline
            && p.tick_duration == time.tick_duration
            && time.tick >= p.tick
    }) else {
        return 0.0;
    };
    let ticks = time.tick - old.tick;
    if ticks > 64 {
        return 0.0;
    }
    let dt = (ticks as f32 + time.alpha - old.alpha) * time.tick_duration.as_secs_f32();
    if (0.0..=0.25).contains(&dt) { dt } else { 0.0 }
}

struct Prepared {
    environment: EnvironmentProducts,
    queue: wgpu::Queue,
    buffer: wgpu::Buffer,
    pipeline: thrum_render::runtime::RenderPipeline,
    capture: Option<thrum_render::runtime::ComputePipeline>,
    solar_radius: Option<f32>,
    streams: u32,
}

impl Prepared {
    fn layer(&self, index: usize, total: usize) -> std::ops::Range<u32> {
        let end = u32::try_from(total).expect("validated liquid capacity");
        match (self.capture.is_some(), index) {
            (false, _) => 0..end,
            (true, 0 | 1) => self.streams..end,
            (true, _) => 0..self.streams,
        }
    }
}

fn pass(live: bool) -> AfterOpaquePass {
    AfterOpaquePass {
        name: PASS.into(),
        kind: AfterOpaqueKind::Render,
        cadence: EffectCadence::EveryFrame,
        accesses: Vec::new(),
        depth: false,
        write_depth: true,
        refraction: !live,
        images: if live {
            AfterOpaqueImages::Sample {
                producer: 0,
                count: 1,
            }
        } else {
            AfterOpaqueImages::None
        },
    }
}

impl<F> SceneContribution for Liquid<F>
where
    F: FnMut(&ContributionFrame, f32, &mut Vec<Vertex>) + Send + 'static,
{
    fn pass_owners(
        &self,
        pass: thrum_render::timing::ContributedPass,
    ) -> thrum_render::timing::PassOwners {
        use thrum_render::timing::{ContributedPass, PassOwners};
        match pass {
            ContributedPass::Upload
            | ContributedPass::Compute
            | ContributedPass::Effect(_)
            | ContributedPass::AfterOpaque(_) => PassOwners::system("water"),
            // It draws in passes of its own, never in the scene's.
            _ => PassOwners::none(),
        }
    }

    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: true,
            compute: false,
        }
    }
    fn effect_graph(&self) -> EffectGraph {
        EffectGraph {
            after_opaque: if self.live {
                // First shade the receiving pool. Its surface, including
                // the fresh depth, must be visible to a stream above it.
                // Disjoint image lifetimes permit transient aliasing.
                let mut second = background::capture();
                second.name = "stream background".into();
                let mut jets = pass(true);
                jets.name = "local water streams".into();
                jets.images = AfterOpaqueImages::Sample {
                    producer: 2,
                    count: 1,
                };
                vec![background::capture(), pass(true), second, jets]
            } else {
                vec![pass(false)]
            },
            ..EffectGraph::default()
        }
    }
    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        let device = surface.device;
        let size = self.capacity.saturating_mul(size_of::<Vertex>()) as u64;
        if size == 0
            || size.saturating_add(4) > surface.limits.max_buffer_size
            || self.capacity > u32::MAX as usize
        {
            return Err(FrameError::InvalidState("invalid local water capacity"));
        }
        let environment = surface
            .environment_products_for_receiver(&[&[&pass(self.live).input_entries()]])
            .ok_or(FrameError::InvalidState(
                "local water requires environmental light",
            ))?;
        let source = format!(
            "{}\n{}\n{}",
            crate::prepare::receiver_environment(&environment),
            crate::VIEW_RECORDS,
            background::source(self.live)
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(PASS),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(PASS),
            bind_group_layouts: &[
                Some(surface.view_layout),
                Some(&pass(self.live).input_layout(device)),
                Some(&environment.layout),
            ],
            immediate_size: 0,
        });
        let mut targets = surface.color_formats.map(|format| {
            Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        });
        let colour = targets[0].as_mut().expect("scene colour");
        colour.blend = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        colour.write_mask = wgpu::ColorWrites::COLOR;
        let attributes = wgpu::vertex_attr_array![0 => Float32x3,1 => Float32x3,2 => Float32x3,3 => Float32x3,4 => Float32x2,6 => Float32x2];
        let radius = wgpu::vertex_attr_array![5 => Float32];
        let pipeline = device.render(&wgpu::RenderPipelineDescriptor {
            label: Some(PASS),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("liquid_vertex"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Vertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &attributes,
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: 4,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &radius,
                    }),
                ],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: surface.depth_format,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("liquid_fragment"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &targets,
            }),
            multiview_mask: None,
            cache: None,
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(PASS),
            size: size + 4,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.vertices = Vec::with_capacity(self.capacity);
        self.committed = None;
        self.pending = None;
        self.prepared = Some(Prepared {
            environment,
            queue: surface.queue.clone(),
            buffer,
            pipeline,
            solar_radius: None,
            streams: 0,
            capture: self.live.then(|| background::pipeline(surface)),
        });
        Ok(())
    }
    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, frame: &ContributionFrame) {
        let Some(p) = &mut self.prepared else {
            return;
        };
        self.vertices.clear();
        let elapsed = interval(self.committed.filter(|_| !frame.history_reset), frame.time);
        (self.fill)(frame, elapsed, &mut self.vertices);
        self.pending = (!frame.time.capture).then_some(frame.time);
        let sent = self.vertices.len();
        let kept = sent.min(self.capacity) / 3 * 3;
        if kept < sent {
            self.vertices.truncate(kept);
            self.dropped
                .fetch_add((sent - kept) as u64, std::sync::atomic::Ordering::Relaxed);
            debug_assert_eq!(
                kept, sent,
                "liquid boundary exceeds its triangle budget or ends mid-face"
            );
        }
        if self.live {
            // Partition once, without a second allocation or upload. For
            // producers already emitting streams first no vertices move.
            let (triangles, _) = self.vertices.as_chunks_mut::<3>();
            let mut first_pool = 0;
            for k in 0..triangles.len() {
                if triangles[k].iter().any(|v| v.curved > 0.) {
                    if k != first_pool {
                        triangles.swap(k, first_pool);
                    }
                    first_pool += 1;
                }
            }
            p.streams = u32::try_from(3 * first_pool).expect("validated liquid capacity");
        }
        if !self.vertices.is_empty() {
            let radius = frame
                .environment
                .map_or(0., |e| e.true_sun.angular_radius_radians);
            if p.solar_radius != Some(radius) {
                p.solar_radius = Some(radius);
                p.queue
                    .write_buffer(&p.buffer, p.buffer.size() - 4, bytemuck::bytes_of(&radius));
            }
            p.queue
                .write_buffer(&p.buffer, 0, bytemuck::cast_slice(&self.vertices));
        }
    }
    fn submitted(&mut self, advanced: bool) {
        if let Some(time) = self.pending.take()
            && advanced
        {
            self.committed = Some(time);
        }
    }

    fn encode_after_opaque(
        &mut self,
        index: usize,
        pass: &mut wgpu::ComputePass<'_>,
        frame: &ContributionFrame,
    ) {
        if let Some(p) = &self.prepared
            && let Some(pipeline) = &p.capture
            && !p.layer(index, self.vertices.len()).is_empty()
        {
            pass.set_pipeline(pipeline);
            let [x, y] = frame.render_extent;
            pass.dispatch_workgroups(x.div_ceil(8), y.div_ceil(8), 1);
        }
    }

    fn draw_after_opaque(
        &self,
        index: usize,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &ContributionFrame,
    ) {
        if let Some(p) = &self.prepared {
            let layer = p.layer(index, self.vertices.len());
            if layer.is_empty() {
                return;
            }
            pass.set_pipeline(&p.pipeline);
            pass.set_bind_group(
                2,
                p.environment
                    .group(frame.exposure_side)
                    .expect("exposure side"),
                &[],
            );
            let end = p.buffer.size() - 4;
            pass.set_vertex_buffer(0, p.buffer.slice(..end));
            pass.set_vertex_buffer(1, p.buffer.slice(end..));
            pass.draw(layer, 0..1);
        }
    }
}
