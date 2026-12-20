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
            + thrum_water::MIRROR_PROJECTION_WGSL + thrum_water::MIRROR_SHARP_WGSL + PROBE).into()),
    });
    let pipeline = |entry| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("water mirror projection proof"),
        layout: None,
        module: &module,
        entry_point: Some(entry),
        cache: None,
        compilation_options: wgpu::PipelineCompilationOptions::default(),
    });
    let [seed, place_bank, project] = ["seed", "place_bank", "project"].map(pipeline);
    let [width, texture_height] = [320_u32, 180_u32];
    let size = [320.0_f32, 180.0_f32];
    let image = |label| device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width, height: texture_height, depth_or_array_layers: 2 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    }).create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default()
    });
    let colour = image("address-coded mirror colour");
    let depth = image("shallow bank test depth");
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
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
        let location = |projection: Mat4, world: Vec3| {
            let p = projection * world.extend(1.0);
            let xy = p.truncate() / p.w;
            [(f64::from(xy.x) * 0.5 + 0.5) * f64::from(size[0]),
             (0.5 - f64::from(xy.y) * 0.5) * f64::from(size[1])]
        };
        #[expect(clippy::cast_possible_truncation, reason = "finite pixels in the fixture viewport")]
        let cpu = |projection: Mat4, world: Vec3| location(projection, world).map(|p| p.floor() as i32);
        let oracle = scenery.iter().map(|&point| cpu(jittered, point)).collect::<Vec<_>>();
        assert!(oracle.iter().zip(&scenery).any(|(expected, &point)| *expected != cpu(raw, point)), "jitter must move samples across texels");
        assert!(oracle.iter().any(|texel| texel[1] != 179 - texel[1]), "a flipped image must fail");

        let input = |label, contents, usage| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage });
        let uniform = input("mirror record", bytemuck::bytes_of(&record), wgpu::BufferUsages::UNIFORM);
        let positions = input("water hits", bytemuck::cast_slice(&points), wgpu::BufferUsages::STORAGE);
        let output = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mirror colour and texels"), size: (32 * points.len()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
        });
        let bank_case = input("bank witness", &[0; 4], wgpu::BufferUsages::STORAGE);
        let entries = [uniform.as_entire_binding(), positions.as_entire_binding(), output.as_entire_binding(),
            wgpu::BindingResource::TextureView(&colour), wgpu::BindingResource::TextureView(&depth),
            wgpu::BindingResource::Sampler(&sampler), bank_case.as_entire_binding(),
            wgpu::BindingResource::TextureView(&colour), wgpu::BindingResource::TextureView(&depth)];
        let group = |pipeline: &wgpu::ComputePipeline, bindings: &[usize]| device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mirror proof inputs"), layout: &pipeline.get_bind_group_layout(0),
            entries: &bindings.iter().map(|&binding| wgpu::BindGroupEntry {
                binding: u32::try_from(binding).expect("fixture binding"), resource: entries[binding].clone(),
            }).collect::<Vec<_>>(),
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        for (pipeline, bindings, [x, y, z]) in [
            (&seed, &[7_usize, 8][..], [width.div_ceil(8), texture_height.div_ceil(8), 2]),
            (&place_bank, &[0, 1, 6, 7, 8][..], [1, 1, 1]),
            (&project, &[0, 1, 2, 3, 4, 5, 6][..], [u32::try_from(points.len()).expect("small fixture").div_ceil(32), 1, 1]),
        ] {
            let group = group(pipeline, bindings);
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(x, y, z);
        }
        queue.submit([encoder.finish()]);
        let bytes = thrum_test_support::readback::buffer(&device, &queue, &output, ..);
        let mut witnessed_bank = false;
        for ((bytes, expected), point) in bytes.as_chunks::<32>().0.iter().zip(oracle).zip(scenery) {
            let &[x, y, red, green, bank, displacement, sky_x, sky_y] = <&[[u8; 4]; 8]>::try_from(bytes.as_chunks::<4>().0).expect("texel, colour and bank witness");
            assert_eq!([i32::from_ne_bytes(x), i32::from_ne_bytes(y)], expected, "world-space projection at {height} m");
            for ((channel, pixel), extent) in [red, green].into_iter().zip(location(jittered, point)).zip(size) {
                let center = pixel.clamp(0.5, f64::from(extent) - 0.5) - 0.5;
                let low = center.floor().rem_euclid(8.0);
                let high = (low + 1.0).rem_euclid(8.0);
                let expected = low + center.fract() * (high - low);
                let actual = f64::from(f32::from_ne_bytes(channel));
                assert!((actual - expected).abs() < 0.04, "sampled colour at {height} m: {actual} instead of {expected}");
            }
            // Parallel rays at infinity project independently of eye height.
            // Using the unperturbed plane texel moves every sample by many pixels.
            let ray = (point - eye).normalize() + Vec3::new(0.06, 0.016, 0.0);
            let projected = jittered * ray.extend(0.0);
            let sky = [
                (0.5 + 0.5 * projected.x / projected.w) * size[0],
                (0.5 - 0.5 * projected.y / projected.w) * size[1],
            ];
            let actual = [sky_x, sky_y].map(f32::from_ne_bytes);
            assert!((f64::from(sky[0]) - f64::from(expected[0])).abs() > 5.0);
            assert!(actual.into_iter().zip(sky).all(|(a, b)| (a - b).abs() < 0.001),
                "reflected direction at {height} m: {actual:?} instead of {sky:?}");
            if f32::from_ne_bytes(bank) >= 0.0 {
                witnessed_bank = true;
                assert!(f32::from_ne_bytes(bank) < 0.00001 && f32::from_ne_bytes(displacement) < 0.00001,
                    "shallow bank substituted the off-ray texel at {height} m");
            }
        }
        assert!(witnessed_bank, "no eligible shallow bank test case at {height} m");
    }
}
}
