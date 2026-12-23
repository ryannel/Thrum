//! Thin panes borrow the view and lighting groups of the opaque hull.
//! Keep the opaque geometry, depth, ray instances and shadow ranges intact.
use super::Geometry;
use thrum_render::contribution::SceneSurface;

pub(super) fn shader(geometry: Geometry, mirror: bool) -> &'static str {
    if !matches!(geometry, Geometry::Launch) {
        return "";
    }
    if mirror {
        concat!(
            "fn pane_clipped(p:vec3<f32>)->bool {
            return secondary_view.options.x>0. && dot(secondary_view.clip_plane, vec4(p,1.))<0.;
        }\n",
            include_str!("pane.wgsl")
        )
    } else {
        concat!(
            "fn pane_clipped(_p:vec3<f32>)->bool {return false;}\n",
            include_str!("pane.wgsl")
        )
    }
}

pub(super) fn pipeline(
    surface: &SceneSurface<'_>,
    module: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    depth_format: wgpu::TextureFormat,
    formats: &[wgpu::TextureFormat],
) -> thrum_render::runtime::RenderPipeline {
    let targets: Vec<_> = formats
        .iter()
        .enumerate()
        .map(|(i, &format)| {
            Some(wgpu::ColorTargetState {
                format,
                blend: (i == 0).then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: if i == 0 {
                    wgpu::ColorWrites::ALL
                } else {
                    wgpu::ColorWrites::empty()
                },
            })
        })
        .collect();
    surface.device.render(&wgpu::RenderPipelineDescriptor {
        label: Some("launch windows"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("floating_vertex"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &Geometry::Floating.vertex_layouts(),
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("pane_fragment"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}
