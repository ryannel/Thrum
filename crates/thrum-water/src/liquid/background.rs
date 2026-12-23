//! Capture colour and depth from the immediately preceding scene layer.
//! Keep the opaque-only route free of an extra pass and image.
use super::{AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, EffectCadence, SceneSurface};

pub(super) fn capture() -> AfterOpaquePass {
    AfterOpaquePass {
        name: "local water background".into(),
        kind: AfterOpaqueKind::Compute,
        cadence: EffectCadence::EveryFrame,
        accesses: Vec::new(),
        depth: true,
        write_depth: false,
        refraction: false,
        images: AfterOpaqueImages::Capture(&[wgpu::TextureFormat::Rgba16Float]),
    }
}

pub(super) fn pipeline(surface: &SceneSurface<'_>) -> thrum_render::runtime::ComputePipeline {
    let device = surface.device;
    let input = capture().input_layout(device);
    let name = Some("local water background");
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: name,
        bind_group_layouts: &[Some(surface.view_layout), Some(&input)],
        immediate_size: 0,
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: name,
        source: wgpu::ShaderSource::Wgsl(
            format!(
                "{}\n{}",
                crate::VIEW_RECORDS,
                include_str!("background.wgsl")
            )
            .into(),
        ),
    });
    device.compute(&wgpu::ComputePipelineDescriptor {
        label: name,
        layout: Some(&layout),
        module: &module,
        entry_point: Some("local_copy"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

pub(super) fn source(live: bool) -> String {
    let input = if live {
        "@group(1) @binding(3) var local_background:texture_2d<f32>;\nconst LIVE_BACKGROUND=true;"
    } else {
        "@group(1) @binding(1) var local_background:texture_2d<f32>;\nconst LIVE_BACKGROUND=false;"
    };
    format!(
        "{}\n{}",
        input,
        concat!(
            include_str!("../fresnel.wgsl"),
            include_str!("../surface/glitter.wgsl"),
            include_str!("corrugation.wgsl"),
            include_str!("paths.wgsl"),
            include_str!("../liquid.wgsl")
        )
    )
}
