//! Sample the receiver in the ordinary forward pass, through the
//! producer's scene bindings and the same shader used for scenery.
use crate::support::optics::{EXTENT, Rig, camera};
use thrum_render::{
    contribution::{ContributionFrame, ContributionPasses, SceneContribution, SceneSurface},
    runtime::FrameError,
    synthetic::FrameLighting,
};

pub(super) fn check_tide(
    rig: &mut Rig,
    spectrum: thrum_sea_model::Spectrum,
    light: impl Fn(f32) -> FrameLighting,
) {
    // The light can switch off without draining the water. Read the
    // producer through the actual forward shader above and below a tide.
    *rig.host.world_mut() =
        thrum_app::sky::StillWorld::with_tick_duration(std::time::Duration::from_millis(16))
            .expect("advance across tide changes");
    let (_, map) = water_scene::water().expect("moving sea");
    let tide = thrum_water::Water::mapped(
        std::sync::Arc::clone(&map),
        spectrum,
        thrum_water::Profile {
            caustics: true,
            ..thrum_water::Profile::default()
        },
    )
    .expect("tidal surface");
    rig.host
        .set_scene_contribution(Box::new(
            thrum_render::contribution::SceneContributions::new(vec![
                Box::new(tide),
                Box::<Receiver>::default(),
            ]),
        ))
        .expect("receiver in front of water");
    rig.host.continuous_source_mut().view = camera([0., 3., 0.], [0., 3., 1.], 0.7, 1.);
    let mut observe = |y| {
        rig.host.continuous_source_mut().light = light(y);
        let (sample, _, image) = rig.scene_colour_with_sample();
        let passes = sample.gpu_pass_ns.as_ref().expect("Metal timings").passes();
        let names = passes
            .iter()
            .filter(|p| p.name.contains("caustic"))
            .map(|p| p.name.to_string())
            .collect::<Vec<_>>();
        let at = (EXTENT[0] * (EXTENT[1] / 2) + EXTENT[0] / 2) as usize;
        (image[at], names, sample.presentation_alpha)
    };
    let (at_sunset, _, _) = observe(0.);
    assert_eq!(
        at_sunset,
        [1., 1., 1.],
        "submerged bed, one metre of water, dry bank"
    );
    let (steady, passes, _) = observe(-0.17);
    assert_eq!(steady, at_sunset);
    assert!(passes.is_empty(), "{passes:?}");
    map.lock()
        .expect("map")
        .set_stage(0, 1.)
        .expect("rising tide");

    // Interpolate across the two tick endpoints. No ray or rung should run.
    let (rising, first, fraction) = observe(-0.17);
    assert!((0.0..1.0).contains(&fraction) && fraction > 0.);
    assert!(
        (rising[1] - (1. + fraction)).abs() < 0.001,
        "{rising:?} at {fraction}"
    );
    let (arrived, second, _) = observe(-0.17);
    for passes in [first, second] {
        assert_eq!(passes.len(), 1, "{passes:?}");
        assert!(passes[0].contains("water caustic columns"), "{passes:?}");
    }
    assert_eq!(
        arrived,
        [1., 2., 0.],
        "two metres over the bed, bank now submerged"
    );
    let (high, passes, _) = observe(-0.17);
    assert_eq!(high, arrived);
    assert!(passes.is_empty(), "{passes:?}");
}

#[derive(Default)]
struct Receiver(Option<wgpu::RenderPipeline>);

impl SceneContribution for Receiver {
    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: false,
            compute: false,
        }
    }

    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        let device = surface.device;
        let label = Some("bed below a sleeping caustic field");
        let probe = r"
@vertex fn column_vertex(@builtin(vertex_index) i:u32) -> @builtin(position) vec4f {
    let xy=vec2f(vec2u(i&1u,i>>1u))*4.-1.;
    return vec4f(xy,1.,1.);
}

@fragment fn column_fragment() -> OpaqueFragmentOutput {
    let lower=sun_path(vec3f(0.,-1.,0.),light.direction_to_light.xyz);
    let upper=sun_path(vec3f(0.,0.5,0.),light.direction_to_light.xyz);
    let result=vec3f(select(0.,lower.factor,lower.submerged),
        lower.exit.y+1.,select(upper.factor,0.,upper.submerged));
    return OpaqueFragmentOutput(vec4f(result,1.),vec2f(0.),0.,0xffffffffu);
}";
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label,
            source: wgpu::ShaderSource::Wgsl(format!("{}\n{probe}", surface.shader_source).into()),
        });
        let targets = surface.color_formats.map(|format| Some(format.into()));
        self.0 = Some(device.render(&wgpu::RenderPipelineDescriptor {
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
        pass.set_pipeline(self.0.as_ref().expect("prepared bed receiver"));
        pass.draw(0..3, 0..1);
    }
}
