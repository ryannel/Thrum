//! Run a fragment probe in the ordinary forward pass with its scene bindings.
use thrum_render::{
    contribution::{ContributionFrame, ContributionPasses, SceneContribution, SceneSurface},
    runtime::FrameError,
};

pub(crate) fn receiver(
    label: &'static str,
    fragment: impl Into<String>,
) -> Box<dyn SceneContribution> {
    Box::new(Receiver {
        label,
        fragment: fragment.into(),
        pipeline: None,
    })
}

struct Receiver {
    label: &'static str,
    fragment: String,
    pipeline: Option<thrum_render::runtime::RenderPipeline>,
}

const VERTEX: &str = r"
@vertex fn column_vertex(@builtin(vertex_index) i:u32) -> @builtin(position) vec4f {
    let xy=vec2f(vec2u(i&1u,i>>1u))*4.-1.;
    return vec4f(xy,1.,1.);
}";

impl SceneContribution for Receiver {
    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: false,
            compute: false,
        }
    }

    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        let device = surface.device;
        let label = Some(self.label);
        let probe = &self.fragment;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label,
            source: wgpu::ShaderSource::Wgsl(
                format!("{}\n{VERTEX}\n{probe}", surface.shader_source).into(),
            ),
        });
        let targets = surface.color_formats.map(|format| Some(format.into()));
        self.pipeline = Some(device.render(&wgpu::RenderPipelineDescriptor {
            label,
            layout: Some(surface.pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("column_vertex"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("column_fragment"),
                targets: &targets,
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: surface.depth_format,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        }));
        Ok(())
    }

    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, _: &ContributionFrame) {}

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(self.pipeline.as_ref().expect("prepared receiver"));
        pass.draw(0..3, 0..1);
    }
}
