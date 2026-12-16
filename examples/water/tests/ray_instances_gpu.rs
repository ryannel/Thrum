//! WP9.2 Metal guard: craft and floats appear in the scene structure at the poses
//! the frame draws, hit at their distance in the traced view, move in the first
//! frame drawn at a new place, and the water's surface is absent from the structure.

thrum_test_support::macos_gpu_test! {
fn craft_and_floats_appear_and_move_in_ray_structure_without_water_surface() {
    use crate::support::optics::{Fixed, camera, sun};
    use glam::{DQuat, DVec3, Mat4, Vec4};
    use std::{
        sync::{Arc, Mutex},
        time::Duration,
    };
    use thrum_app::sky::StillWorld;
    use thrum_render::{
        capabilities::{HardwareRequest, RayStructureSelection},
        contribution::SceneContributions,
        present::SurfaceProfile,
        runtime::{FrameConfig, FrameHost, SurfaceOutput},
        synthetic::{DisplayOverlay, OUTPUT_FORMAT, SyntheticScene},
    };
    use thrum_test_support::{Profile, Restriction, wait};
    use thrum_water::{Optics, Profile as WaterProfile, Water};
    use thrum_water_model::{Bed, Body as WaterBody, BodyKind, Map, Stage};
    use water_scene::floating::{Body, CraftAndFloats, Hull};
    use wgpu::util::DeviceExt;

    let Some(gpu) = thrum_test_support::gpu("water ray instances", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    if !gpu
        .adapter
        .features()
        .contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY)
    {
        thrum_test_support::skip("water ray instances", "Metal adapter has no ray queries");
        return;
    }

    let request = HardwareRequest::parse("ray-query").expect("ray-query request");
    let (device, queue, caps) = gpu
        .device_with_hardware(Profile::Native, &Restriction::default(), 1, &request)
        .expect("Metal ray queries");
    let caps = caps
        .with_recipe_override("apple-tile")
        .expect("Apple tile recipe");

    let extent = [128, 72];
    let cam_pos = [0.0_f32, 9.0, 14.0];
    let cam_target = [3.0_f32, 0.0, 0.0];
    let eye = camera(cam_pos, cam_target, 0.85, 1.0 / 2048.0)
        .with_display_overlay(DisplayOverlay::TracedGeometry);
    let light = sun(35.0, 0.3);

    let mut scene = SyntheticScene::grid(1).expect("empty slot");
    scene.instances[0].deactivate();
    scene.view = eye;
    scene.ray_structure = true;

    let profile = SurfaceProfile {
        extent,
        format: OUTPUT_FORMAT,
    };
    let mut host = pollster::block_on(FrameHost::new(
        &caps,
        &queue,
        FrameConfig {
            render_extent: extent,
            surface: Some(profile),
        },
        StillWorld::default(),
        Fixed::new(&eye, light),
        scene,
        1.0,
    ))
    .expect("water ray instances host");

    let heights = vec![-4.0_f64; 11 * 7];
    let map = Map::prepare(
        Bed::new([-20.0, -12.0], 4.0, [11, 7], heights).expect("bed"),
        vec![WaterBody {
            kind: BodyKind::Sea,
            name: "sea".into(),
            level: 0.0,
            stage: Stage {
                min: 0.0,
                max: 0.0,
                value: 0.0,
            },
            fetch: 100.0,
            gains: [0.0; 4],
        }],
        thrum_water_model::Profile {
            margin_height: 0.5,
            swash_ratio: 0.7,
        },
    )
    .expect("sea map");
    let water = Water::mapped(
        Arc::new(Mutex::new(map)),
        thrum_sea_model::Spectrum::still(),
        WaterProfile {
            omit_waves: true,
            scene_mirror: true,
            optics: Some(Optics::default()),
            ..WaterProfile::default()
        },
    )
    .expect("water");

    let craft0 = Body::new(0, Hull::Craft, [0.0, 0.0], 0.0, 0.0);
    let float1 = Body::new(1, Hull::Float, [-5.0, 2.0], 0.0, 0.0);
    let float2 = Body::new(2, Hull::Float, [5.0, -3.0], 0.0, 0.0);
    let initial_positions = [craft0.position, float1.position, float2.position];
    let (fleet, draw) = CraftAndFloats::new(vec![craft0, float1, float2], water.optics_bodies());

    host.attach_scene_contribution(Box::new(SceneContributions::new(vec![
        draw,
        Box::new(water),
    ])))
    .expect("attach water and fleet");
    assert_eq!(host.ray_structure_selection(), RayStructureSelection::Enabled);

    let output_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("water traced view output"),
        size: wgpu::Extent3d {
            width: extent[0],
            height: extent[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: OUTPUT_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let output_view = output_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let output = SurfaceOutput {
        view: &output_view,
        extent,
    };
    host.enable_submitted_capture(1).expect("submitted capture");

    // Compute probe shader to verify exact ray hit distance and miss on the scene TLAS.
    let probe_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("water ray probe structure"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::AccelerationStructure {
                vertex_return: false,
            },
            count: None,
        }],
    });
    let io_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("water ray probe io"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });
    let probe_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("water ray probe"),
        source: wgpu::ShaderSource::Wgsl(
            "enable wgpu_ray_query;
            struct RayInput { origin: vec4<f32>, direction: vec4<f32> };
            struct RayAnswer { hit: u32, slot: u32, distance: f32, pad: u32 };
            @group(0) @binding(0) var structure: acceleration_structure;
            @group(1) @binding(0) var<storage, read> rays: array<RayInput>;
            @group(1) @binding(1) var<storage, read_write> answers: array<RayAnswer>;
            @compute @workgroup_size(1)
            fn main(@builtin(global_invocation_id) id: vec3<u32>) {
                let ray = rays[id.x];
                var q: ray_query;
                rayQueryInitialize(&q, structure, RayDesc(RAY_FLAG_FORCE_OPAQUE, 0xffu, 0.0, 200.0, ray.origin.xyz, normalize(ray.direction.xyz)));
                while rayQueryProceed(&q) {}
                let hit = rayQueryGetCommittedIntersection(&q);
                if hit.kind != RAY_QUERY_INTERSECTION_NONE {
                    answers[id.x] = RayAnswer(1u, hit.instance_custom_data, hit.t, 0u);
                } else {
                    answers[id.x] = RayAnswer(0u, 0xffffffffu, -1.0, 0u);
                }
            }"
            .into(),
        ),
    });
    let probe_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("water ray probe"),
        bind_group_layouts: &[Some(&probe_layout), Some(&io_layout)],
        immediate_size: 0,
    });
    let probe_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("water ray probe"),
        layout: Some(&probe_pipeline_layout),
        module: &probe_shader,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });

    let vp = Mat4::from_cols_array_2d(&eye.view_proj_columns());
    let inv_vp = vp.inverse();
    let project_pixel = |world: [f32; 3]| -> [u32; 2] {
        let clip = vp * Vec4::new(world[0], world[1], world[2], 1.0);
        let ndc_x = clip.x / clip.w;
        let ndc_y = clip.y / clip.w;
        let px = ((ndc_x * 0.5 + 0.5) * extent[0] as f32).clamp(0.0, (extent[0] - 1) as f32);
        let py = ((0.5 - ndc_y * 0.5) * extent[1] as f32).clamp(0.0, (extent[1] - 1) as f32);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped non-negative pixel coordinates within extent"
        )]
        let coords = [px as u32, py as u32];
        coords
    };
    let pixel_ray = |pixel: [u32; 2]| -> ([f32; 4], [f32; 4]) {
        let ndc_x = ((pixel[0] as f32 + 0.5) / extent[0] as f32) * 2.0 - 1.0;
        let ndc_y = 1.0 - ((pixel[1] as f32 + 0.5) / extent[1] as f32) * 2.0;
        let near_h = inv_vp * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
        let far_h = inv_vp * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
        let origin = near_h.truncate() / near_h.w;
        let far = far_h.truncate() / far_h.w;
        let dir = (far - origin).normalize();
        (
            [origin.x, origin.y, origin.z, 0.0],
            [dir.x, dir.y, dir.z, 0.0],
        )
    };
    let pixel_rgba = |rgba: &[u8], pixel: [u32; 2]| -> [u8; 4] {
        let idx = ((pixel[1] * extent[0] + pixel[0]) * 4) as usize;
        [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]]
    };

    let trace_rays = |host: &FrameHost<StillWorld, Fixed>,
                      rays: &[([f32; 4], [f32; 4])]|
     -> Vec<(u32, u32, f32)> {
        let mut flat = Vec::with_capacity(rays.len() * 8);
        for &(o, d) in rays {
            flat.extend_from_slice(&o);
            flat.extend_from_slice(&d);
        }
        let input_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("water probe rays"),
            contents: bytemuck::cast_slice(&flat),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let output_size = (rays.len() * 16) as u64;
        let output_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water probe answers"),
            size: output_size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let tlas_group = host
            .ray_structure_probe_group(&probe_layout)
            .expect("probe TLAS group");
        let io_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water probe io"),
            layout: &io_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: input_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: output_buf.as_entire_binding(),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&probe_pipeline);
            pass.set_bind_group(0, &tlas_group, &[]);
            pass.set_bind_group(1, &io_group, &[]);
            pass.dispatch_workgroups(u32::try_from(rays.len()).expect("ray count"), 1, 1);
        }
        queue.submit([encoder.finish()]);
        let data = thrum_test_support::readback::buffer(&device, &queue, &output_buf, ..);
        let words: &[u32] = bytemuck::cast_slice(&data);
        words
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| (c[0], c[1], f32::from_bits(c[2])))
            .collect()
    };

    let submit_frame = |host: &mut FrameHost<StillWorld, Fixed>| {
        assert!(
            host.drive(Duration::from_millis(17), Some(&output))
                .expect("drive traced view")
                .submitted
        );
        wait::until("submitted traced view", Duration::from_secs(5), || {
            device.poll(wgpu::PollType::Poll).expect("Metal progress");
            host.try_submitted_image().expect("traced view readback")
        })
    };

    // Frame 1: craft at x = 0, open water at x = 7.
    let frame1 = submit_frame(&mut host);
    let instances1 = host.ray_structure_instances().expect("ray instances");
    assert_eq!(
        instances1.len(),
        3,
        "structure must hold only the craft and two floats (no water surface)"
    );
    for (inst, expected) in instances1.iter().zip(&initial_positions) {
        assert_eq!(inst.mesh_row, u32::MAX);
        assert_eq!(inst.mask, 0b11);
        let actual = [inst.transform[3], inst.transform[7], inst.transform[11]];
        for axis in 0..3 {
            assert!(
                (f64::from(actual[axis]) - expected[axis]).abs() < 1e-4,
                "instance translation mismatch on axis {axis}: {actual:?} vs {expected:?}"
            );
        }
    }

    let old_hull_point = [0.0_f32, 0.25, 0.0];
    let new_hull_point = [7.0_f32, 0.25, 0.0];
    let float1_point = [-5.0_f32, 0.35, 2.0];
    let old_pixel = project_pixel(old_hull_point);
    let new_pixel = project_pixel(new_hull_point);
    let float1_pixel = project_pixel(float1_point);
    let sky_miss_pixel = [0, 0];

    let miss_rgba = pixel_rgba(&frame1.rgba, sky_miss_pixel);
    let hull1_rgba = pixel_rgba(&frame1.rgba, old_pixel);
    let water1_rgba = pixel_rgba(&frame1.rgba, new_pixel);
    assert_ne!(
        hull1_rgba, miss_rgba,
        "traced view at middle of craft hull must show a hit"
    );
    assert_eq!(
        water1_rgba, miss_rgba,
        "traced view on open water beside craft must show a miss"
    );

    let answers1 = trace_rays(
        &host,
        &[
            pixel_ray(old_pixel),
            pixel_ray(new_pixel),
            pixel_ray(float1_pixel),
        ],
    );
    let expected_dist1 = glam::Vec3::from_array(cam_pos)
        .distance(glam::Vec3::from_array(old_hull_point));
    assert_eq!(answers1[0].0, 1, "ray through craft hull must hit");
    assert_eq!(answers1[0].1, instances1[0].slot, "hit must be the craft");
    assert!(
        (answers1[0].2 - expected_dist1).abs() < 1.5,
        "hull hit distance {} should match camera-to-hull distance {expected_dist1}",
        answers1[0].2
    );
    assert_eq!(
        answers1[1].0, 0,
        "ray through open water beside craft must miss (water surface not in structure)"
    );
    let expected_float1_dist =
        glam::Vec3::from_array(cam_pos).distance(glam::Vec3::from_array(float1_point));
    assert_eq!(answers1[2].0, 1, "ray through float1 must hit");
    assert_eq!(
        answers1[2].1, instances1[1].slot,
        "float1 ray hit must match float1 instance"
    );
    assert!(
        (answers1[2].2 - expected_float1_dist).abs() < 1.5,
        "float1 hit distance {} should match camera-to-float1 distance {expected_float1_dist}",
        answers1[2].2
    );

    // Move craft by 7.0 m (> its ~5.2 m length) and verify in the VERY FIRST frame that draws it there.
    let moved_pos = DVec3::new(7.0, craft0.position.y, 0.0);
    fleet.place(0, moved_pos, DQuat::IDENTITY);
    let frame2 = submit_frame(&mut host);

    let instances2 = host.ray_structure_instances().expect("moved ray instances");
    assert_eq!(instances2.len(), 3, "still only craft and two floats");
    let moved_actual = [
        instances2[0].transform[3],
        instances2[0].transform[7],
        instances2[0].transform[11],
    ];
    for axis in 0..3 {
        assert!(
            (f64::from(moved_actual[axis]) - moved_pos[axis]).abs() < 1e-4,
            "moved craft translation mismatch on axis {axis}: {moved_actual:?} vs {moved_pos:?}"
        );
    }

    let miss2_rgba = pixel_rgba(&frame2.rgba, sky_miss_pixel);
    let old_place_rgba = pixel_rgba(&frame2.rgba, old_pixel);
    let new_place_rgba = pixel_rgba(&frame2.rgba, new_pixel);
    assert_ne!(
        new_place_rgba, miss2_rgba,
        "traced view at craft's new place must show a hit in the first frame drawn there"
    );
    assert_eq!(
        old_place_rgba, miss2_rgba,
        "traced view at craft's old place must show a miss in the first frame after move"
    );

    let answers2 = trace_rays(&host, &[pixel_ray(new_pixel), pixel_ray(old_pixel)]);
    let expected_dist2 = glam::Vec3::from_array(cam_pos)
        .distance(glam::Vec3::from_array(new_hull_point));
    assert_eq!(answers2[0].0, 1, "ray at craft's new place must hit");
    assert_eq!(answers2[0].1, instances2[0].slot, "hit must be the craft");
    assert!(
        (answers2[0].2 - expected_dist2).abs() < 1.5,
        "moved hull hit distance {} should match camera-to-hull distance {expected_dist2}",
        answers2[0].2
    );
    assert_eq!(
        answers2[1].0, 0,
        "ray at craft's old place (open water) must miss"
    );
}
}
