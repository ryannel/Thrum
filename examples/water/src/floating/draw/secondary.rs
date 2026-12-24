use thrum_render::contribution::{SceneSurface, SecondarySceneSurface};

pub(super) struct View {
    pub(super) colour: thrum_render::runtime::RenderPipeline,
    pub(super) panes: Option<thrum_render::runtime::RenderPipeline>,
    pub(super) sun: Option<thrum_render::runtime::RenderPipeline>,
}

pub(super) fn prepare(
    surface: &SceneSurface<'_>,
    view: &SecondarySceneSurface<'_>,
    geometry: super::Geometry,
    material: &str,
) -> View {
    let device = surface.device;
    let sun = view
        .shadow
        .as_ref()
        .map(|shadow| super::prepare_shadow(device, shadow, geometry));
    // Use this view's own cascades and sky. The primary water path is
    // absent in a clipped, reflected opaque pass.
    let source = view.shader_source.to_owned()
        + super::sun_source(false, sun.is_some())
        + super::cloud_source(surface.sun_optical_depth)
        + include_str!("floating_secondary.wgsl")
        + include_str!("../draw.wgsl")
        + thrum_water::wet_ground::MovingWetness::custom_shader(surface.wetness)
        + material
        + "\n"
        + super::pane::shader(geometry, true);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("floating craft reflection"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("floating craft reflection"),
        bind_group_layouts: &[Some(view.view_layout), Some(view.light_layout)],
        immediate_size: 0,
    });
    let colour = device.render(&wgpu::RenderPipelineDescriptor {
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
    });
    let panes = matches!(geometry, super::Geometry::Launch).then(|| {
        super::pane::pipeline(
            surface,
            &shader,
            &layout,
            view.depth_format,
            &[view.colour_format],
        )
    });
    View { colour, panes, sun }
}
