//! Device setup shared by scene-renderer unit tests.

use crate::capabilities::DeviceRestriction;

/// The portable profile's device with every optional feature removed, for `crate::test_device::open`.
pub(in crate::synthetic) const NO_FEATURES: DeviceRestriction = DeviceRestriction {
    limits: None,
    features: Some(wgpu::Features::empty()),
    remove_features: wgpu::Features::empty(),
};

/// Sum the instance counts from indexed indirect draw records.
pub(in crate::synthetic) fn drawn_instances(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    args: &wgpu::Buffer,
) -> u32 {
    let bytes = thrum_test_support::readback::buffer(device, queue, args, ..);
    bytes
        .as_chunks::<20>()
        .0
        .iter()
        .map(|record| u32::from_le_bytes(record[4..8].try_into().expect("count")))
        .sum()
}

use crate::synthetic::{OffscreenTarget, shadow};

const DEPTH_WGSL: &str = "
@group(0) @binding(0) var direct: texture_depth_2d_array;
@group(0) @binding(1) var culled: texture_depth_2d_array;
@group(0) @binding(2) var<storage, read_write> differences: array<atomic<u32>>;
@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let a = bitcast<u32>(textureLoad(direct, id.xy, id.z, 0));
    let b = bitcast<u32>(textureLoad(culled, id.xy, id.z, 0));
    if a != b {
        atomicAdd(&differences[id.z], 1u);
    }
}
";

/// Compare the actual depth bits of every texel and read each layer's
/// mismatch count. Keeping the comparison on-device avoids transferring
/// both full shadow arrays for every pose.
pub(in crate::synthetic) fn sun_depth_differences(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    direct: &OffscreenTarget,
    culled: &OffscreenTarget,
) -> Vec<u32> {
    let [layers, culled_layers] = [direct, culled].map(|target| {
        target
            .textures
            .texture(target.ids.shadow.as_ref().expect("Sun shadow resource"))
            .expect("Sun shadow texture")
            .depth_or_array_layers()
    });
    assert_eq!(layers, culled_layers);
    let bytes = u64::from(layers) * 4;
    let out = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("caster cull depth mismatch counts"),
        size: bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("caster cull depth comparison"),
        source: wgpu::ShaderSource::Wgsl(DEPTH_WGSL.into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &shader,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let [direct_view, culled_view] =
        [direct, culled].map(|target| &target.shadow.as_ref().expect("shadowed target").array_view);
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(direct_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(culled_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: out.as_entire_binding(),
            },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(shadow::SIZE / 16, shadow::SIZE / 16, layers);
    }
    let readback = thrum_test_support::readback::Readback::buffer(device, &mut encoder, &out, ..);
    let submission = queue.submit([encoder.finish()]);
    let read = readback.wait(device, submission);
    read.as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(u32::from_le_bytes)
        .collect()
}
