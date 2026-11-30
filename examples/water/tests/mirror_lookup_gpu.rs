//! Project reflected points through the production lookup on Metal.
#[cfg(target_os = "macos")]
use glam::{Mat4, Vec3};
#[cfg(target_os = "macos")]
use thrum_render::{
    contribution::{SecondaryView, SecondaryViewRecord},
    synthetic::SyntheticView,
};
#[cfg(target_os = "macos")]
use wgpu::util::DeviceExt;

#[cfg(target_os = "macos")]
const PROBE: &str = include_str!("fixtures/mirror_projection.wgsl");

thrum_test_support::macos_gpu_test! {
fn flat_scenery_projects_through_the_jittered_mirror() {
    let Some(gpu) = thrum_test_support::gpu("flat mirror texel", Some(wgpu::Backend::Metal)) else { return };
    let (device, queue) = gpu.device(thrum_test_support::Profile::Portable, &thrum_test_support::Restriction::default());
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("water mirror projection proof"),
        source: wgpu::ShaderSource::Wgsl((SecondaryView::record_wgsl().to_owned()
            + thrum_water::MIRROR_PROJECTION_WGSL + PROBE).into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("water mirror projection proof"),
        layout: None,
        module: &module,
        entry_point: Some("project"),
        cache: None,
        compilation_options: wgpu::PipelineCompilationOptions::default(),
    });
    let size = [320.0, 180.0];
    for height in [2.0, 10.0] {
        let eye = Vec3::new(0.0, -height, 0.0);
        let view = SyntheticView::perspective(eye.to_array(), [0.0, 4.0, 60.0], [0.0, 1.0, 0.0], 0.9,
            size[0] / size[1], 0.05, 32_000.0).expect("mirror geometry");
        let raw = Mat4::from_cols_array_2d(&view.view_proj_columns());
        let delta = Mat4::from_translation(Vec3::new(0.75 / size[0], -0.75 / size[1], 0.0));
        let jittered = delta * raw;
        let record = SecondaryViewRecord {
            view_proj: jittered.to_cols_array_2d(),
            inverse_view_proj: jittered.inverse().to_cols_array_2d(),
            unjittered_view_proj: raw.to_cols_array_2d(),
            inverse_unjittered_view_proj: raw.inverse().to_cols_array_2d(),
            camera: eye.extend(0.0).to_array(),
            extent: [size[0], size[1], size[0], size[1]],
            ..SecondaryViewRecord::default()
        };
        let targets = [[-7.5, 1.8, 24.0], [6.8, 5.2, 45.0], [-9.7, 24.0, 102.0]];
        let scenery = targets.into_iter().flat_map(|target| {
            (0..32).map(move |offset| Vec3::from_array(target) + Vec3::new(offset as f32 * 0.042, 0.0, 0.0))
        }).collect::<Vec<_>>();
        let points = scenery.iter().map(|&point| {
            let time = -eye.y / (point.y - eye.y);
            (eye + time * (point - eye)).extend(1.0).to_array()
        }).collect::<Vec<_>>();
        #[expect(clippy::cast_possible_truncation, reason = "finite projected pixels of the test viewport")]
        let cpu = |projection: Mat4, world: Vec3| {
            let p = projection * world.extend(1.0);
            let xy = p.truncate() / p.w;
            [(f64::from(xy.x) * 0.5 + 0.5) * f64::from(size[0]),
             (0.5 - f64::from(xy.y) * 0.5) * f64::from(size[1])]
               .map(|pixel| pixel.floor() as i32)
        };
        let oracle = scenery.iter().map(|&point| cpu(jittered, point)).collect::<Vec<_>>();
        assert!(oracle.iter().zip(&scenery).any(|(expected, &point)| *expected != cpu(raw, point)), "jitter must move samples across texels");
        assert!(oracle.iter().any(|texel| texel[1] != 179 - texel[1]), "a flipped image must fail");

        let input = |label, contents, usage| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage });
        let uniform = input("mirror record", bytemuck::bytes_of(&record), wgpu::BufferUsages::UNIFORM);
        let positions = input("water hits", bytemuck::cast_slice(&points), wgpu::BufferUsages::STORAGE);
        let output = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mirror texels"), size: (8 * points.len()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
        });
        let entries = [&uniform, &positions, &output].iter().zip(0_u32..).map(|(buffer, binding)| wgpu::BindGroupEntry {
            binding, resource: buffer.as_entire_binding(),
        }).collect::<Vec<_>>();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mirror proof inputs"), layout: &pipeline.get_bind_group_layout(0), entries: &entries,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(u32::try_from(points.len()).expect("small fixture").div_ceil(32), 1, 1);
        }
        queue.submit([encoder.finish()]);
        let bytes = thrum_test_support::readback::buffer(&device, &queue, &output, ..);
        let actual = bytes.as_chunks::<8>().0.iter().map(|pair| {
            let [x, y] = pair.as_chunks::<4>().0.try_into().expect("two texel coordinates");
            [i32::from_ne_bytes(x), i32::from_ne_bytes(y)]
        }).collect::<Vec<_>>();
        assert_eq!(actual, oracle, "world-space scenery projection at mirror height {height}");
    }
}
}
