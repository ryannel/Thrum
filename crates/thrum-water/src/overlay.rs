use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

/// A field inspected over the submitted water surface.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u32)]
pub enum FieldOverlay {
    /// Draw only the ordinary scene.
    #[default]
    Off,
    /// The map's owning body.
    Body,
    /// Depth below the still-water row.
    Depth,
    /// The row's horizontal current.
    Current,
    /// Surface displacement above or below the still-water row.
    Height,
    /// Displacement in the interaction field.
    Interaction,
    /// Filtered slope variance used by the surface.
    SlopeVariance,
    /// Submerged air stored by the foam step.
    FoamAir,
    /// Fresh surface film stored by the foam step.
    FoamFresh,
    /// Aged film stored by the foam step.
    FoamAged,
    /// Film deposited by a hull.
    FoamHull,
    /// Breaking index of the transformed shore crest.
    Breaking,
    /// Lag of the strongest resolved incident component at the shore.
    ShoreLag,
    /// Exposure of the strongest resolved incident component at the shore.
    ShoreExposure,
    /// Actual posts and per-band support reported by the query mailbox.
    Queries,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct QueryMarker {
    pub(super) position: [f32; 3],
    // Bit 5 means reported. Bits 0–4 are long, the cascades and wake.
    pub(super) support: u32,
}

pub(super) struct QueryMarkers {
    buffer: wgpu::Buffer,
    pipeline: thrum_render::runtime::RenderPipeline,
    count: u32,
}

impl QueryMarkers {
    pub(super) fn new(
        surface: &thrum_render::contribution::SceneSurface<'_>,
        environment: &thrum_render::atmosphere::EnvironmentProducts,
        capacity: u32,
    ) -> Self {
        let device = surface.device;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water query overlay markers"),
            size: u64::from(capacity) * size_of::<QueryMarker>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let label = Some("water query overlay");
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label,
            source: wgpu::ShaderSource::Wgsl(
                (super::VIEW_RECORDS.to_owned() + include_str!("overlay_queries.wgsl")).into(),
            ),
        });
        let inputs = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label,
            entries: &[],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label,
            bind_group_layouts: &[
                Some(surface.view_layout),
                Some(&inputs),
                Some(&environment.layout),
            ],
            immediate_size: 0,
        });
        let pipeline = device.render(&wgpu::RenderPipelineDescriptor {
            label,
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("query_marker_vertex"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<QueryMarker>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Uint32],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("query_marker_fragment"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface.color_formats[0],
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            multisample: wgpu::MultisampleState::default(),
            depth_stencil: None,
            multiview_mask: None,
            cache: None,
        });
        Self {
            buffer,
            pipeline,
            count: 0,
        }
    }

    pub(super) fn record(&mut self, queue: &wgpu::Queue, markers: &[QueryMarker]) {
        self.count = u32::try_from(markers.len()).expect("bounded query marker count");
        if !markers.is_empty() {
            queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(markers));
        }
    }

    pub(super) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, environment: &wgpu::BindGroup) {
        if self.count != 0 {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(2, environment, &[]);
            pass.set_vertex_buffer(0, self.buffer.slice(..));
            pass.draw(0..6, 0..self.count);
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the overlay samples f32 shore metres"
)]
pub(super) fn shore_component(long: &[thrum_sea_model::Component]) -> Option<[u32; 2]> {
    let (wave, wavelength) = long
        .iter()
        .filter_map(|wave| {
            let [x, z] = wave.wave_vector;
            let wavelength = std::f64::consts::TAU / x.hypot(z);
            (wave.amplitude > 0.0 && (20.0..=640.0).contains(&wavelength))
                .then_some((wave, wavelength))
        })
        .max_by(|(a, _), (b, _)| a.amplitude.total_cmp(&b.amplitude))?;
    Some([
        thrum_water_model::shore_sector(wave.wave_vector),
        (wavelength as f32).to_bits(),
    ])
}

/// A scene control for an explicitly prepared read-only field overlay.
#[derive(Clone, Default)]
pub struct OverlaySelection(Arc<AtomicU32>);

impl OverlaySelection {
    /// Select the field used at the next view recording.
    pub fn set(&self, field: FieldOverlay) {
        self.0.store(field as u32, Ordering::Relaxed);
    }

    pub(super) fn word(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }
}
pub(super) mod depth;
