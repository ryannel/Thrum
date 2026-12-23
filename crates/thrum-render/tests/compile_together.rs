//! Pipelines made in a `CompileTogether` scope work like any other, and the scope reports the ones
//! the driver could not build.

thrum_test_support::macos_gpu_test! {
    fn pipelines_made_together_run_and_need_no_wait_inside_the_scope() {
        metal::run_together();
    }
}

thrum_test_support::macos_gpu_test! {
    fn a_pipeline_metal_cannot_build_fails_its_scope_by_name() {
        metal::fail_by_name();
    }
}

#[cfg(target_os = "macos")]
mod metal {
    use std::borrow::Cow;

    use thrum_render::{
        capabilities::{HardwareFeature, HardwareRequest},
        error::RenderError,
        runtime::{CompileTogether, compile_together},
    };
    use thrum_test_support::{Profile, Restriction, readback::Readback};

    const COUNT: u32 = 6;

    fn pipeline(device: &wgpu::Device, value: u32) -> wgpu::ComputePipeline {
        let source = format!(
            "@group(0) @binding(0) var<storage, read_write> made: array<u32>;
            @compute @workgroup_size(1) fn main() {{ made[{value}] = {value}u + 1u; }}"
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("one of several"),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
    }

    pub(super) fn run_together() {
        let Some(gpu) =
            thrum_test_support::gpu("pipelines made together", Some(wgpu::Backend::Metal))
        else {
            return;
        };
        let (device, queue) = gpu.portable(None);
        let made = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(COUNT) * 4,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let run = |pipelines: &[wgpu::ComputePipeline]| {
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            for pipeline in pipelines {
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &pipeline.get_bind_group_layout(0),
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: made.as_entire_binding(),
                    }],
                });
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups(1, 1, 1);
            }
            let readback = Readback::buffer(&device, &mut encoder, &made, ..);
            let bytes = readback.wait(&device, queue.submit([encoder.finish()]));
            bytemuck::pod_collect_to_vec::<u8, u32>(&bytes)
        };

        // A preparation may run a pipeline it has just made, before its scope ends.
        let pipelines = compile_together(|| {
            let first = pipeline(&device, 0);
            assert_eq!(run(std::slice::from_ref(&first))[0], 1);
            let mut all = vec![first];
            all.extend((1..COUNT).map(|value| pipeline(&device, value)));
            Ok::<_, RenderError>(all)
        })
        .expect("every pipeline builds");
        assert_eq!(run(&pipelines), (1..=COUNT).collect::<Vec<_>>());

        // An inner scope ends on its own, and the outer one goes on taking pipelines.
        let outer = CompileTogether::begin();
        let before = pipeline(&device, 0);
        let inner = CompileTogether::begin();
        let within = pipeline(&device, 1);
        inner.finish().expect("inner scope");
        let after = pipeline(&device, 2);
        outer.finish().expect("outer scope");
        assert_eq!(run(&[before, within, after])[..3], [1, 2, 3]);
    }

    /// A vertex stage that leaves out what the fragment stage reads. The driver finds this when it
    /// links the stages, and nothing before it can, because wgpu does not read a passthrough shader.
    const MISMATCH: &str = "
#include <metal_stdlib>
using namespace metal;
struct Corner { float4 position [[position]]; };
struct Shade { float4 position [[position]]; float4 colour [[user(missing)]]; };
vertex Corner corner(uint index [[vertex_id]]) { return { float4(index, 0, 0, 1) }; }
fragment float4 shade(Shade in [[stage_in]]) { return in.colour; }
";

    pub(super) fn fail_by_name() {
        let Some(gpu) =
            thrum_test_support::gpu("a pipeline Metal cannot build", Some(wgpu::Backend::Metal))
        else {
            return;
        };
        let (device, _queue, _) = gpu
            .device_with_hardware(
                Profile::Native,
                &Restriction::default(),
                1,
                &[HardwareRequest {
                    feature: HardwareFeature::MetalShaderPassthrough,
                    required: true,
                }],
            )
            .expect("Metal passthrough device");
        let entry = |name| wgpu::PassthroughShaderEntryPoint {
            name: Cow::Borrowed(name),
            workgroup_size: (0, 0, 0),
        };
        #[expect(
            unsafe_code,
            reason = "a fixed Metal shader that reads and writes no memory"
        )]
        // SAFETY: Neither function touches memory, and no pipeline that uses them is ever drawn.
        let module = unsafe {
            device.create_shader_module_passthrough(wgpu::ShaderModuleDescriptorPassthrough {
                label: Some("mismatched stages"),
                entry_points: Cow::Owned(vec![entry("corner"), entry("shade")]),
                msl: Some(Cow::Borrowed(MISMATCH)),
                ..Default::default()
            })
        };
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor::default());
        let make = || {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("mismatched pipeline"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("corner"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("shade"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::TextureFormat::Rgba8Unorm.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let internal = |make: &dyn Fn()| {
            let scope = device.push_error_scope(wgpu::ErrorFilter::Internal);
            make();
            pollster::block_on(scope.pop())
        };

        // On its own the pipeline fails where it is made, as wgpu reports it.
        assert!(internal(&|| drop(make())).is_some());

        let failed = internal(&|| {
            let error = compile_together(|| {
                drop(make());
                Ok::<_, RenderError>(())
            })
            .expect_err("the driver refuses the pair");
            let message = error.to_string();
            assert!(message.contains("mismatched pipeline: "), "{message}");
        });
        assert!(
            failed.is_none(),
            "the scope reports the failure, not the device: {failed:?}"
        );

        // The preparation's own error comes first.
        let own = compile_together(|| {
            drop(make());
            Err::<(), _>(RenderError::RayPreparation)
        });
        assert!(matches!(own, Err(RenderError::RayPreparation)));
    }
}
