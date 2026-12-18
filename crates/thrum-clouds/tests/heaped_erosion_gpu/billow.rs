//! A coarse thermal stores a filtered amount. Averaging the resolved
//! moisture back across many actual eddies must recover that amount.
use thrum_render::runtime::DeviceSite;
use thrum_test_support::readback::Readback;

const PROBE: &str = r"
@group(0) @binding(0) var billows: texture_3d<f32>;
@group(0) @binding(1) var periodic_filter: sampler;
@group(0) @binding(2) var<storage, read_write> moments: array<vec4<f32>>;

@compute @workgroup_size(64)
fn sample_shell(@builtin(global_invocation_id) id:vec3<u32>){
    let target_fraction = f32(id.y)/8.0;
    let edge = thermal_edge(target_fraction,0.0);
    let far = thermal_edge(target_fraction,2.0);
    var total=vec4(0.0);
    for(var k=0u; k<64u; k++){
        let index = 64u*id.x+k;
        let flow = 44000.0*fract(f32(index)*vec3(0.8191725,0.6710436,0.5497005));
        let sample = liquid_billow(flow,vec2(0.0));
        let water = thermal_density(sample.variation,edge);
        let remote = thermal_density(sample.variation,far);
        let mixed = select(0.0,1.0,water>0.0 && water<1.0);
        total += vec4(water,mixed,abs(target_fraction-remote),abs(water-saturate(water)));
    }
    moments[256u*id.y+id.x]=total/64.0;
}
";

pub(super) fn check(
    device: &DeviceSite,
    queue: &wgpu::Queue,
    shape: &wgpu::TextureView,
    noise: &wgpu::Sampler,
) {
    let source = [PROBE, include_str!("../../src/layer/front/billow.wgsl")].join("\n");
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("thermal billow distribution"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("thermal billow distribution"),
        layout: None,
        module: &module,
        entry_point: Some("sample_shell"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let result = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("nine coarse thermal amounts"),
        size: 9 * 256 * 16,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("same shape and filter as the erosion probe"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(shape),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(noise),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: result.as_entire_binding(),
            },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(4, 9, 1);
    }
    let ring = Readback::buffer(device, &mut encoder, &result, ..);
    let bytes = ring.wait(device, queue.submit([encoder.finish()]));
    let (rows, extra) = bytes.as_chunks::<{ 256 * 16 }>();
    assert_eq!(rows.len(), 9);
    assert_eq!(extra, b"");
    for (level, row) in (0..=8).zip(rows) {
        let mut sums = [0.; 4];
        for (i, v) in row.as_chunks::<4>().0.iter().enumerate() {
            sums[i % 4] += f64::from(f32::from_le_bytes(*v)) / 256.;
        }
        let [mean, mixed, unresolved, overflow] = sums;
        let target = f64::from(level) / 8.;
        assert!(
            (mean - target).abs() < 0.02,
            "target {target}, resolved {mean}"
        );
        assert!(unresolved < 1e-6 && overflow < 1e-6);
        if level == 4 {
            assert!(
                (0.25..0.35).contains(&mixed),
                "partial mixing fraction {mixed}"
            );
        }
    }
}
