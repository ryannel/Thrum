//! Small, moving bodies of water rendered in the same HDR view as mapped water.
//! The caller supplies the visible skin of each compartment, jet or drop. There
//! is no inventory here. The scene's fixed-step solver remains authoritative.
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
    /// Local material coordinates in metres. Carried with each parcel so
    /// resolved surface texture follows the fluid through space.
    pub material: [f32; 2],
}

/// A bounded stream of liquid triangles. Register after the mapped surface for
/// depth rejection against the outside water and blending over its colour.
pub struct Liquid<F> {
    fill: F,
    capacity: usize,
    dropped: std::sync::Arc<std::sync::atomic::AtomicU64>,
    vertices: Vec<Vertex>,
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
            prepared: None,
            committed: None,
            pending: None,
        }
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
    pipeline: wgpu::RenderPipeline,
}

fn pass() -> AfterOpaquePass {
    AfterOpaquePass {
        name: PASS.into(),
        kind: AfterOpaqueKind::Render,
        cadence: EffectCadence::EveryFrame,
        accesses: Vec::new(),
        depth: false,
        write_depth: true,
        refraction: true,
        images: AfterOpaqueImages::None,
    }
}

impl<F> SceneContribution for Liquid<F>
where
    F: FnMut(&ContributionFrame, f32, &mut Vec<Vertex>) + Send + 'static,
{
    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: true,
            compute: false,
        }
    }
    fn effect_graph(&self) -> EffectGraph {
        EffectGraph {
            after_opaque: vec![pass()],
            ..EffectGraph::default()
        }
    }
    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        let device = surface.device;
        let size = self.capacity.saturating_mul(size_of::<Vertex>()) as u64;
        if size == 0 || size > surface.limits.max_buffer_size || self.capacity > u32::MAX as usize {
            return Err(FrameError::InvalidState("invalid local water capacity"));
        }
        let environment = surface
            .environment_products_for_receiver(&[&[&pass().input_entries()]])
            .ok_or(FrameError::InvalidState(
                "local water requires environmental light",
            ))?;
        let source = format!(
            "{}\n{}\n{}",
            crate::prepare::receiver_environment(&environment),
            crate::VIEW_RECORDS,
            include_str!("liquid.wgsl")
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(PASS),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(PASS),
            bind_group_layouts: &[
                Some(surface.view_layout),
                Some(&pass().input_layout(device)),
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
        let attributes = wgpu::vertex_attr_array![0 => Float32x3,1 => Float32x3,2 => Float32x3,3 => Float32x3,4 => Float32x2];
        let pipeline = device.render(&wgpu::RenderPipelineDescriptor {
            label: Some(PASS),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("liquid_vertex"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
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
            size,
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
        });
        Ok(())
    }
    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, frame: &ContributionFrame) {
        let Some(p) = &self.prepared else {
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
        if !self.vertices.is_empty() {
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

    fn draw_after_opaque(
        &self,
        _: usize,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &ContributionFrame,
    ) {
        if let Some(p) = &self.prepared
            && !self.vertices.is_empty()
        {
            pass.set_pipeline(&p.pipeline);
            pass.set_bind_group(
                2,
                p.environment
                    .group(frame.exposure_side)
                    .expect("exposure side"),
                &[],
            );
            pass.set_vertex_buffer(0, p.buffer.slice(..));
            pass.draw(
                0..u32::try_from(self.vertices.len()).expect("validated liquid capacity"),
                0..1,
            );
        }
    }
}
