//! Exercise the actual vertex shader's frame lookup on a curved sheet.
//! The derivative of a quadratic is exact at each centred difference.
use super::{Cache, Geometry, PLUNGE_RING_HALF_WIDTH, SURF_FINE_RING_HALF_WIDTH};
use glam::{Vec2, Vec3};

const PROBE: &str = r"
const PLUNGING_SURF = true;
@group(0) @binding(0) var<storage, read> vertices: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> frames: array<SeaFrame>;

fn surf_current(i:u32) -> vec4<f32> {
    let p = vertices[i].xy;
    return vec4(0.0, 0.25*p.x*p.x + 0.5*p.y*p.y, 0.0, 1.0);
}
fn surf_drift(i:u32) -> f32 { return vertices[i].x*vertices[i].y; }

@compute @workgroup_size(64)
fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&frames) { return; }
    let v = vertices[id.x];
    // This fixture starts with the lower corner of the finest ring.
    let first = vertices[0];
    let centre = first.xy + vec2(first.z*f32(sea_grid_radius(first.z)));
    let local = (v.xy-centre)/v.z;
    let edge = ring_edge(v.z, false);
    frames[id.x] = sea_surf_frame(id.x, local, v.xyz, edge);
}
";

pub(crate) fn check_plunge_edges(device: &wgpu::Device, queue: &wgpu::Queue) {
    let lip = PLUNGE_RING_HALF_WIDTH;
    let mut mesh = Geometry {
        plunge_centre: [-5, 12],
        ..Geometry::default()
    };
    mesh.sea_ring(-2, lip, 0, true, false, None);
    mesh.sea_ring(-1, lip, lip / 2, true, false, None);
    let count = u32::try_from(mesh.vertices.len()).unwrap();
    mesh.sea_ring(0, SURF_FINE_RING_HALF_WIDTH, lip / 2, true, false, None);
    let (vertices, _) = mesh.upload(device, true).unwrap();
    let output = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("two plunge rings"),
        size: u64::from(count) * 64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let source = Cache::ring_source(true, false) + super::SURFACE_FRAME + PROBE;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("plunge frames"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let site = thrum_render::runtime::DeviceSite::untracked(device.clone());
    let pipeline = site.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("plunge frames"),
        layout: None,
        module: &module,
        entry_point: Some("probe"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("plunge frames"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: vertices.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: output.as_entire_binding(),
            },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(count.div_ceil(64), 1, 1);
    }
    let read = thrum_test_support::readback::Readback::buffer(device, &mut encoder, &output, ..);
    let data = read.wait(device, queue.submit([encoder.finish()]));
    let frames: &[[[f32; 4]; 4]] = bytemuck::cast_slice(&data);
    let centre = Vec2::new(-1.25, 3.0);
    let radius = f32::from(i16::try_from(lip).unwrap());
    let mut checked = [0; 2];
    for (&[x, z, step, _], frame) in mesh.vertices.iter().zip(frames) {
        let p = Vec2::new(x, z);
        if (p - centre).abs().max_element() < step * radius {
            continue;
        }
        let coarse = p / (2.0 * step);
        let normal = |q: Vec2| Vec3::new(-0.5 * q.x, 1.0, -q.y).normalize();
        let a = normal(coarse.floor() * (2.0 * step));
        let b = normal(coarse.ceil() * (2.0 * step));
        let expected = [
            Vec3::new(1.0, x * 0.5, 0.0),
            (a + b) * 0.5,
            Vec3::new(0.0, z, 1.0),
            Vec3::new(x * z, z, x),
        ];
        for (row, want) in frame.iter().zip(expected) {
            let got = Vec3::from_slice(row);
            assert!(
                got.distance(want) < 1e-5,
                "{p} step {step}, got {got}, want {want}"
            );
        }
        checked[usize::from(step >= 0.125)] += 1;
    }
    assert_eq!(checked, [8 * lip; 2]);
}
