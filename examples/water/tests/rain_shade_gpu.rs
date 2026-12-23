//! Compare the lent direct-Sun samples at rain-water and film surface heights.
#[cfg(target_os = "macos")]
use crate::support;

#[cfg(target_os = "macos")]
mod witness {
    use thrum_render::{
        contribution::{
            AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, ContributionFrame,
            ContributionPasses, EffectCadence, EffectGraph, SceneContribution, SceneSurface,
        },
        runtime::FrameError,
    };

    #[derive(Default)]
    pub(crate) struct Probe(Option<thrum_render::runtime::RenderPipeline>);

    fn pass() -> AfterOpaquePass {
        AfterOpaquePass {
            name: "rain direct Sun witness".into(),
            kind: AfterOpaqueKind::Render,
            cadence: EffectCadence::EveryFrame,
            accesses: Vec::new(),
            depth: false,
            write_depth: false,
            refraction: false,
            images: AfterOpaqueImages::None,
        }
    }

    impl SceneContribution for Probe {
        fn passes(&self) -> ContributionPasses {
            ContributionPasses {
                upload: false,
                compute: false,
            }
        }

        fn effect_graph(&self) -> EffectGraph {
            EffectGraph {
                late_sun_visibility: true,
                after_opaque: vec![pass()],
                ..EffectGraph::default()
            }
        }

        fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
            let device = surface.device;
            let source = format!(
                "{}\n{}",
                surface.point_sun_visibility_shader(true),
                include_str!("fixtures/rain_shade.wgsl")
            );
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("rain direct Sun witness"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let input = pass().input_layout(device);
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("rain direct Sun witness"),
                bind_group_layouts: &[Some(surface.view_layout), Some(&input)],
                immediate_size: 0,
            });
            let targets = surface.color_formats.map(|format| {
                Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })
            });
            self.0 = Some(device.render(&wgpu::RenderPipelineDescriptor {
                label: Some("rain direct Sun witness"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vertex"),
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fragment"),
                    targets: &targets,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            }));
            Ok(())
        }

        fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, _: &ContributionFrame) {}

        fn draw_after_opaque(
            &self,
            _: usize,
            pass: &mut wgpu::RenderPass<'_>,
            _: &ContributionFrame,
        ) {
            pass.set_pipeline(self.0.as_ref().expect("prepared Sun witness"));
            pass.draw(0..3, 0..1);
        }
    }
}

thrum_test_support::macos_gpu_test! {
fn a_wall_shadows_the_direct_sun_at_both_water_heights() {
    use support::optics::{Panel, Rig, camera, sun};
    let Some(gpu) = thrum_test_support::gpu("rain direct Sun", Some(wgpu::Backend::Metal)) else {
        return;
    };
    let extent = [160, 90];
    let view = camera([0.0, 3.0, -5.0], [0.0, 0.0, 0.0], 0.8, 1.0);
    let ground = Panel { centre: [0.0, -0.3, 0.0], half_size: [4.0, 0.02, 4.0], radiant: false };
    let wall = Panel { centre: [-1.0, 0.5, 0.4], half_size: [0.45, 0.5, 0.45], radiant: false };
    let render = |shadowed| {
        let mut rig = Rig::with_scene(
            support::device(&gpu.fresh_adapter()), &view, sun(1.0, 0.0), &[ground, wall],
            None, extent, |scene| scene.sun_shadows = shadowed,
        );
        rig.host.set_scene_contribution(Box::<witness::Probe>::default()).expect("prepare lent Sun witness");
        let (_, image) = rig.scene_colour();
        let split = image.len() / 2;
        [&image[..split], &image[split..]].map(|scan| {
            scan.iter().map(|pixel| [pixel[0], pixel[1]]).collect::<Vec<_>>()
        })
    };
    let clear = render(false);
    let shaded = render(true);
    for (clear, shaded) in clear.into_iter().zip(shaded) {
        let penumbra = |filter: usize| {
            shaded.iter().zip(&clear).filter(|(shadow, lit)| {
                let fraction = shadow[filter] / lit[filter];
                (0.01..0.99).contains(&fraction)
            }).count()
        };
        assert!(
            penumbra(1) > penumbra(0),
            "samples in penumbra: point {}, footprint {}",
            penumbra(0), penumbra(1)
        );
        for filter in 0..2 {
            assert!(clear[1200][filter] > 0.0 && clear[6000][filter] > 0.0);
            assert!(shaded[1200][filter] < clear[1200][filter] * 0.01, "full shadow changed");
            assert_eq!(shaded[6000][filter].to_bits(), clear[6000][filter].to_bits(), "lit half changed");
        }
    }
}
}
