use super::{Prepared, layout, packing};
use crate::History;
use thrum_render::{
    atmosphere::EnvironmentProducts,
    contribution::{EffectGraph, SceneSurface},
    runtime::{DeviceSite, FrameError},
};
use wgpu::{Buffer, BufferUsages as Usage};

const _: () = {
    assert!(size_of::<packing::Clock>() == 16);
    assert!(size_of::<packing::Batch>() == 80);
    assert!(size_of::<packing::KindData>() == 96);
};

impl Prepared {
    pub(crate) fn stage(
        surface: &SceneSurface<'_>,
        history: &History,
    ) -> Result<Option<Self>, FrameError> {
        let slots = packing::capacity(history);
        if slots == 0 {
            return Ok(None);
        }
        let pool = u64::from(slots) * size_of::<packing::Batch>() as u64;
        let table = history.rings.len() as u64 * size_of::<packing::KindData>() as u64;
        let result = u64::from(slots) * layout::LIT_BYTES;
        let limit = surface
            .limits
            .max_buffer_size
            .min(surface.limits.max_storage_buffer_binding_size);
        if pool.max(table).max(result) > limit {
            return Err(FrameError::InvalidState(
                "particle storage exceeds binding limit",
            ));
        }
        let environment =
            surface
                .environment_products_with_cloud()
                .ok_or(FrameError::InvalidState(
                    "airborne particles require scene atmosphere",
                ))?;
        let graph = layout::graph(slots);
        let (_, compute) = surface.compute_sun_view();
        if !layout::fits(
            &surface.limits,
            &graph,
            compute,
            surface.view_entries,
            environment.layout_entries(),
        ) {
            return Err(FrameError::InvalidState(
                "particle bindings exceed the device limits",
            ));
        }
        let device = surface.device;
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let staging = buffer(
            "new particle births",
            pool,
            Usage::COPY_DST | Usage::COPY_SRC,
        );
        let records = buffer(
            "submitted particle rings",
            pool,
            Usage::STORAGE | Usage::COPY_DST,
        );
        let kinds = buffer("particle kinds", table, Usage::STORAGE | Usage::COPY_DST);
        let clock = buffer(
            "particle display time",
            size_of::<packing::Clock>() as u64,
            Usage::UNIFORM | Usage::COPY_DST,
        );
        let lit = buffer("lit particles", result, Usage::STORAGE);
        let (place, flight) = placement(
            surface,
            &graph,
            &environment,
            [&clock, &records, &kinds, &lit],
        );
        let (draw, coverage) = coverage(surface, &graph, &lit);
        Ok(Some(Self {
            place,
            flight,
            draw,
            coverage,
            environment,
            clock,
            kinds,
            staging,
            records,
            queue: surface.queue.clone(),
            upload: packing::Upload::new(history),
            resident: false,
            width: surface.limits.max_compute_workgroups_per_dimension,
        }))
    }
}

fn bind<const N: usize>(
    device: &DeviceSite,
    name: &str,
    layout: &wgpu::BindGroupLayout,
    buffers: [&Buffer; N],
) -> wgpu::BindGroup {
    let entries: [_; N] = std::array::from_fn(|i| wgpu::BindGroupEntry {
        binding: u32::try_from(i).expect("a small binding index"),
        resource: buffers[i].as_entire_binding(),
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(name),
        layout,
        entries: &entries,
    })
}

fn placement(
    surface: &SceneSurface<'_>,
    graph: &EffectGraph,
    environment: &EnvironmentProducts,
    buffers: [&Buffer; 4],
) -> (wgpu::ComputePipeline, wgpu::BindGroup) {
    let device = surface.device;
    let pass = &graph.after_opaque[0];
    let label = Some(pass.name.as_str());
    let (view, _) = surface.compute_sun_view();
    let input = pass.input_layout(device);
    let flight = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label,
        entries: &layout::PLACE,
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label,
        bind_group_layouts: &[
            Some(view),
            Some(&input),
            Some(&environment.layout),
            Some(&flight),
        ],
        immediate_size: 0,
    });
    let source = layout::place_shader(
        &environment.shader_source,
        &surface.compute_sun_visibility_shader(),
        surface.sun_optical_depth,
    );
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label,
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
        label,
        layout: Some(&layout),
        module: &module,
        entry_point: Some("place"),
        cache: None,
        compilation_options: wgpu::PipelineCompilationOptions::default(),
    });
    (pipeline, bind(device, &pass.name, &flight, buffers))
}

fn coverage(
    surface: &SceneSurface<'_>,
    graph: &EffectGraph,
    lit: &Buffer,
) -> (wgpu::RenderPipeline, wgpu::BindGroup) {
    let device = surface.device;
    let pass = &graph.after_opaque[1];
    let label = Some(pass.name.as_str());
    let input = pass.input_layout(device);
    let coverage = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label,
        entries: &layout::DRAW,
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label,
        bind_group_layouts: &[Some(surface.view_layout), Some(&input), Some(&coverage)],
        immediate_size: 0,
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label,
        source: wgpu::ShaderSource::Wgsl(layout::DRAW_SHADER.into()),
    });
    let pipeline = device.render(&wgpu::RenderPipelineDescriptor {
        label,
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("quad"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..wgpu::PrimitiveState::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("scatter_fragment"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &targets(surface.color_formats),
        }),
        multiview_mask: None,
        cache: None,
    });
    (pipeline, bind(device, &pass.name, &coverage, [lit]))
}

fn targets(
    [scene, motion, reactive]: [wgpu::TextureFormat; 3],
) -> [Option<wgpu::ColorTargetState>; 3] {
    let max = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Max,
    };
    let colour = |format, blend, write_mask| {
        Some(wgpu::ColorTargetState {
            format,
            blend,
            write_mask,
        })
    };
    [
        colour(
            scene,
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            wgpu::ColorWrites::COLOR,
        ),
        colour(motion, None, wgpu::ColorWrites::empty()),
        colour(
            reactive,
            Some(wgpu::BlendState {
                color: max,
                alpha: max,
            }),
            wgpu::ColorWrites::RED,
        ),
    ]
}
