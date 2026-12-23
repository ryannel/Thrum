//! Entry points, depth and attachment writes for draws in the surface pass.

use super::{
    declaration, film_declaration, overlay_declaration, rain_streaks_declaration, spray_declaration,
};
use crate::underwater::{DRAW, history::History};
use thrum_render::{atmosphere::EnvironmentProducts, contribution::SceneSurface};

#[derive(Clone, Copy)]
pub(super) enum SurfaceDraw<'a> {
    SeaDepth,
    Sheet {
        mapped: bool,
        gather: bool,
    },
    River {
        gather: bool,
    },
    Film {
        standing_water: bool,
    },
    Overlay {
        inputs: Option<&'a wgpu::BindGroupLayout>,
    },
    Spray,
    RainStreaks,
    Lens,
    LensMedium,
}

pub(super) fn create_pipeline(
    surface: &SceneSurface<'_>,
    layout: &wgpu::BindGroupLayout,
    environment: &EnvironmentProducts,
    shader: &wgpu::ShaderModule,
    draw: SurfaceDraw<'_>,
) -> thrum_render::runtime::RenderPipeline {
    let device = surface.device;
    let (pass, vertex, fragment) = match draw {
        SurfaceDraw::Sheet { gather, .. } => {
            (declaration(gather), "water_vertex", "water_fragment")
        }
        SurfaceDraw::SeaDepth => (declaration(true), "water_vertex", "sea_depth"),
        SurfaceDraw::River { gather } => (declaration(gather), "water_vertex", "river_fragment"),
        SurfaceDraw::Film { standing_water } => (
            film_declaration(standing_water),
            "film_vertex",
            "film_fragment",
        ),
        SurfaceDraw::Overlay { .. } => (
            overlay_declaration(),
            "water_overlay_vertex",
            "water_field_overlay",
        ),
        SurfaceDraw::Spray => (spray_declaration(), "spray_vertex", "spray_fragment"),
        SurfaceDraw::RainStreaks => (
            rain_streaks_declaration(),
            "rain_streak_vertex",
            "rain_streak_fragment",
        ),
        SurfaceDraw::Lens => (
            declaration(true),
            "lens_image_vertex",
            "underwater_fragment",
        ),
        SurfaceDraw::LensMedium => (
            History::compare_pass(),
            "underwater_vertex",
            "lens_medium_fragment",
        ),
    };
    let depth_only = matches!(draw, SurfaceDraw::SeaDepth);
    let film = matches!(draw, SurfaceDraw::Film { .. });
    let overlay = matches!(draw, SurfaceDraw::Overlay { .. });
    let spray = matches!(draw, SurfaceDraw::Spray | SurfaceDraw::RainStreaks);
    let underwater = matches!(draw, SurfaceDraw::Lens);
    let lens_medium = matches!(draw, SurfaceDraw::LensMedium);
    let mapped = matches!(
        draw,
        SurfaceDraw::Sheet { mapped: true, .. }
            | SurfaceDraw::River { .. }
            | SurfaceDraw::Film { .. }
    );
    let name = if underwater { DRAW } else { &pass.name };
    let inputs = pass.input_layout(device);
    let inputs = match draw {
        SurfaceDraw::Overlay {
            inputs: Some(overlay_inputs),
        } => overlay_inputs,
        _ => &inputs,
    };
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(name),
        bind_group_layouts: &[
            Some(surface.view_layout),
            Some(inputs),
            Some(&environment.layout),
            Some(layout),
        ],
        immediate_size: 0,
    });
    let targets: Vec<_> = surface
        .color_formats
        .iter()
        .enumerate()
        .take(if overlay {
            1
        } else {
            surface.color_formats.len()
        })
        .map(|(i, f)| {
            Some(wgpu::ColorTargetState {
                format: *f,
                blend: match i {
                    0 if mapped || underwater || overlay || spray => {
                        Some(wgpu::BlendState::ALPHA_BLENDING)
                    }
                    2 if film || underwater || spray || lens_medium => {
                        let max = wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Max,
                        };
                        Some(wgpu::BlendState {
                            color: max,
                            alpha: max,
                        })
                    }
                    _ => None,
                },
                write_mask: if depth_only
                    || (film || underwater || spray) && i == 1
                    || lens_medium && i < 2
                {
                    wgpu::ColorWrites::empty()
                } else {
                    wgpu::ColorWrites::ALL
                },
            })
        })
        .collect();
    device.render(&wgpu::RenderPipelineDescriptor {
        label: Some(name),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vertex),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: if underwater {
                // One instance, the two counters already published by the
                // lens displacement pass. No vertex-stage storage slot.
                &[Some(wgpu::VertexBufferLayout {
                    array_stride: 8,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &[wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Uint32x2,
                        offset: 0,
                        shader_location: 0,
                    }],
                })]
            } else if film || spray || lens_medium {
                &[]
            } else {
                &[Some(wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x4,
                        offset: 0,
                        shader_location: 0,
                    }],
                })]
            },
        },
        primitive: wgpu::PrimitiveState {
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: (!film && !overlay && !spray && !lens_medium).then_some(
            wgpu::DepthStencilState {
                format: surface.depth_format,
                depth_write_enabled: Some(!underwater),
                depth_compare: Some(if underwater {
                    wgpu::CompareFunction::Always
                } else {
                    wgpu::CompareFunction::GreaterEqual
                }),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            },
        ),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}
