use thrum_render::{contribution::SecondarySceneSurface, runtime::DeviceSite};

pub(super) fn prepare(
    device: &DeviceSite,
    view: &SecondarySceneSurface<'_>,
    geometry: super::Geometry,
    material: &str,
) -> wgpu::RenderPipeline {
    let source = view.shader_source.to_owned()
        + include_str!("floating_secondary.wgsl")
        + include_str!("../draw.wgsl")
        + material;
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("floating craft reflection"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("floating craft reflection"),
        bind_group_layouts: &[Some(view.view_layout), Some(view.light_layout)],
        immediate_size: 0,
    });
    device.render(&wgpu::RenderPipelineDescriptor {
        label: Some("floating craft reflection"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some(geometry.entry()),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &geometry.vertex_layouts(),
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: view.depth_format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("floating_mirror_fragment"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: view.colour_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}
