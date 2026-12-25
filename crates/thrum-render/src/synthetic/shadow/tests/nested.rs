//! Observe production Sun visibility at world points against rendered caster depth.

use std::fmt::Write as _;

use super::{observer, *};
use crate::synthetic::{
    OffscreenTarget, PreparedSynthetic, SyntheticLight, SyntheticMeshChoice, SyntheticMeshes,
    SyntheticScene,
};

fn box_at(slot: u32, centre: Vec3, size: Vec3) -> InstanceRecord {
    let mut instance = InstanceRecord::identity(slot, 0);
    instance.current =
        Mat4::from_scale_rotation_translation(size * 0.5, glam::Quat::IDENTITY, centre)
            .to_cols_array_2d();
    instance.previous = instance.current;
    instance
}

fn scene(count: u32) -> SyntheticScene {
    let mut scene = SyntheticScene::grid(count).unwrap();
    scene.view = SyntheticView::perspective(
        [0.0; 3],
        [0.0, 0.0, -1.0],
        [0.0, 1.0, 0.0],
        1.0,
        1.0,
        0.1,
        4000.0,
    )
    .unwrap();
    scene.sun_shadows = true;
    scene
}

fn mark_box_rows_aloft(scene: &mut SyntheticScene, count: usize) {
    let mut geometry = layout::Geometry::default();
    geometry.box_at(Vec3::ZERO, Vec3::splat(2.0));
    let mut slots = vec![SyntheticMeshChoice::Cube; scene.instances.len()];
    slots[..count].fill(SyntheticMeshChoice::Mesh(0));
    scene.meshes = Some(Arc::new(SyntheticMeshes {
        meshes: vec![geometry.mesh()],
        updates: None,
        slots,
    }));
    scene.aloft_mesh_rows = vec![0];
}

fn observe(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: &SyntheticScene,
    sun: Vec3,
    receivers: &[Vec3],
) -> Vec<f32> {
    observe_using(
        device,
        queue,
        scene,
        sun,
        &observer::pipeline(device, &visibility_observer(receivers)),
        u32::try_from(receivers.len()).unwrap(),
    )
}

fn observe_using(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: &SyntheticScene,
    sun: Vec3,
    pipeline: &wgpu::ComputePipeline,
    count: u32,
) -> Vec<f32> {
    let light = SyntheticLight {
        direction_to_light: sun.to_array(),
        irradiance: [1.0; 3],
    };
    let prepared = pollster::block_on(PreparedSynthetic::prepare_with_light(
        device, queue, 29, scene, light,
    ))
    .unwrap();
    let target = OffscreenTarget::new(device, &prepared, 64, 64).unwrap();
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    prepared.encode(&mut encoder, 29, &target, None).unwrap();
    queue.submit([encoder.finish()]);

    let samples = &prepared.shadow.as_ref().unwrap().fitted.samples;
    observer::read_visibility(
        device,
        queue,
        pipeline,
        bytemuck::cast_ref(samples),
        &target.shadow.as_ref().unwrap().array_view,
        [sun.x, sun.y, sun.z, 0.0],
        count,
        true,
    )
}

fn visibility_observer(receivers: &[Vec3]) -> String {
    receiver_observer(
        receivers,
        "result[id.x] = mapped_sun_visibility(vec3(0.0), receiver);",
    )
}

fn receiver_observer(receivers: &[Vec3], observation: &str) -> String {
    let mut source = format!(
        "@group(2) @binding(6) var<storage,read_write> result: array<f32>;
         const points = array<vec3<f32>, {}>(",
        receivers.len(),
    );
    for point in receivers {
        write!(source, "vec3({:?},{:?},{:?}),", point.x, point.y, point.z).unwrap();
    }
    source.push_str(
        "); @compute @workgroup_size(64)
        fn observe(@builtin(global_invocation_id) id:vec3<u32>) {
            if id.x >= arrayLength(&result) { return; }
            let receiver = ShadowReceiver(points[id.x], vec3(1.0, 0.0, 0.0),
                vec3(0.0, 0.0, 1.0), vec3(0.0, 1.0, 0.0));
            ",
    );
    source.push_str(observation);
    source.push_str("\n}");
    source
}

#[test]
fn sun_cascades_gpu_handover_keeps_wide_casters_and_fades_fine_only_casters() {
    let Some((device, queue)) = observer::device("nested Sun handover", None) else {
        return;
    };
    let count = SUN_CASCADE_COUNT - 1;
    let mut scene = scene(2 * count);
    let fit = fit_inputs(&scene.view, (&[], None), Vec3::Y)
        .fit(None)
        .unwrap();
    let mut receivers = Vec::new();
    for layer in 0..count {
        let [radius, texel, _, _] = fit.samples.cascade_metrics[layer as usize];
        for (is_wide, sign) in [false, true].into_iter().zip([-1.0, 1.0]) {
            let x = sign * (radius * 0.2 / texel).round() * texel;
            let width = if is_wide { 8.0 } else { 1.95 } * texel;
            let index = 2 * layer + u32::from(is_wide);
            scene.instances[index as usize] = box_at(
                index,
                Vec3::new(x, width * 0.5, -0.87 * radius),
                Vec3::new(width, width, 0.61 * radius),
            );
            for fraction in [0.69, 0.81, 0.88, 0.95, 1.05] {
                let d = radius * fraction;
                let z = (d * d - x * x).sqrt();
                receivers.push(Vec3::new(x, 0.0, -z));
            }
        }
    }
    let observed = observe(&device, &queue, &scene, Vec3::Y, &receivers);
    for (index, row) in observed.as_chunks::<10>().0.iter().enumerate() {
        let (fine, wide) = row.split_at(5);
        assert!(
            wide.iter().all(|&value| value < 0.15),
            "cascade {index}: {wide:?}"
        );
        assert!(
            fine[0] < 0.75 && fine[4] > 0.999,
            "cascade {index}: {fine:?}"
        );
        assert!(
            fine.windows(2).all(|adjacent| adjacent[0] < adjacent[1]),
            "cascade {index}: {fine:?}"
        );
    }
}

#[test]
fn sun_cascades_gpu_far_penumbra_and_near_contact_use_different_maps() {
    let Some((device, queue)) = observer::device("Sun blocker scales", None) else {
        return;
    };
    let mut scene = scene(2);
    mark_box_rows_aloft(&mut scene, 1);
    let (y, z) = 10.0_f32.to_radians().sin_cos();
    let sun = Vec3::new(0.0, y, z);
    scene.instances[0] = box_at(
        0,
        Vec3::new(14.5, 260.0, 260.0 * z / y),
        Vec3::new(16.0, 8.0, 60.0),
    );
    scene.instances[1] = box_at(1, Vec3::new(-1.0, 0.6, 0.0), Vec3::new(0.30, 1.2, 0.30));
    let mut points: Vec<_> = (0..16)
        .map(|i| Vec3::new(1.0 + i as f32, 0.0, 0.0))
        .collect();
    points.extend([Vec3::new(-1.0, 0.0, 0.0), Vec3::new(-0.40, 0.0, 0.0)]);
    // The first blend begins at 0.8 × 4 m. The box starts at x = 6.5 m,
    // outside the whole finest square including its guard band.
    assert!(points[2].length() < 0.8 * 4.0);
    assert_eq!(14.5 - 8.0 - points[2].x, 3.5);
    let visibility = observe(&device, &queue, &scene, sun, &points);
    let edge = &visibility[..16];
    assert!(
        (0.5..0.95).contains(&edge[2]),
        "outside geometric edge: {edge:?}"
    );
    assert!(
        edge.windows(2).all(|p| (p[0] - p[1]).abs() <= 0.2),
        "edge profile: {edge:?}"
    );
    assert!(visibility[16] < 0.3, "near post shadow: {visibility:?}");
    scene.instances[1].deactivate();
    let control = observe(&device, &queue, &scene, sun, &points[17..]);
    assert!((visibility[17] - control[0]).abs() <= 0.05);

    solid_wall_across_search_split(&device, &queue);
    contact_beside_distant_penumbra(&device, &queue);
}

fn contact_beside_distant_penumbra(device: &wgpu::Device, queue: &wgpu::Queue) {
    let mut scene = scene(2);
    let (y, z) = 23.0_f32.to_radians().sin_cos();
    let sun = Vec3::new(0.0, y, z);
    let fit = fit_inputs(&scene.view, (&[], None), sun).fit(None).unwrap();
    let texel = fit.samples.cascade_metrics[0][1];
    let split = 8.0 * texel / SUN_ANGULAR_RADIUS.tan();
    // At 1.5 times the split the solar disc spans twelve texels either
    // side of its centre. The left panel intercepts part of that disc.
    scene.instances[0] = box_at(
        0,
        1.5 * split * sun - (0.25 + 4.0 * texel) * Vec3::X,
        Vec3::new(0.5, 0.5, 0.1),
    );
    // A close post on the right is at least three texels off the sight
    // line, where the disc reaches less than one. Its contact shadow is
    // visible under the post, but must not darken the distant penumbra.
    let post = box_at(
        1,
        0.06 * split * sun + (0.25 + 4.0 * texel) * Vec3::X,
        Vec3::new(0.5, 0.04 * split, 0.02 * split),
    );
    // At the last receiver all eight local texels are under the far
    // panel, but some of the twelve-texel disc still sees the Sun.
    let points = [-1.0, 0.0, 1.0, 8.0, -12.5].map(|x| Vec3::X * (texel * x));
    for wide in [false, true] {
        let pipeline = observer::mapped_sun_pipeline(device, &visibility_observer(&points), wide);
        scene.instances[1].deactivate();
        let control = observe_using(device, queue, &scene, sun, &pipeline, 5);
        scene.instances[1] = post;
        let with_post = observe_using(device, queue, &scene, sun, &pipeline, 5);
        assert!(
            control[4] > 0.01 && control[4] < 0.3,
            "distant shadow edge {control:?}"
        );
        assert!((0.3..0.95).contains(&control[1]), "penumbra {control:?}");
        assert!(
            control[3] > 0.9 && with_post[3] < 0.05,
            "contact {control:?} {with_post:?}"
        );
        for i in 0..3 {
            assert!(
                (control[i] - with_post[i]).abs() < 0.005,
                "contact spread into the penumbra, wide={wide}: {control:?} vs {with_post:?}"
            );
        }
    }
}

fn solid_wall_across_search_split(device: &wgpu::Device, queue: &wgpu::Queue) {
    let mut scene = scene(3);
    let (y, z) = 23.0_f32.to_radians().sin_cos();
    let sun = Vec3::new(0.0, y, z);
    let fit = fit_inputs(&scene.view, (&[], None), sun).fit(None).unwrap();
    let split = 8.0 * fit.samples.cascade_metrics[0][1] / SUN_ANGULAR_RADIUS.tan();
    // The wall's sunward face crosses the eight-texel search boundary.
    // Every ray from the central strip to the solar disc still hits it.
    scene.instances[0] = box_at(0, split * sun - Vec3::Z * 0.1, Vec3::new(2.0, 2.0, 0.2));
    // At a doorway the gap can jump from the jamb to the overhanging
    // roof. Two panels overlap by 10 cm as seen from the Sun. Even the
    // larger solar disc footprint fits inside the overlap.
    scene.instances[1] = box_at(
        1,
        0.35 * split * sun + 1.95 * Vec3::X,
        Vec3::new(0.7, 1.0, 0.2),
    );
    scene.instances[2] = box_at(
        2,
        1.25 * split * sun + 2.65 * Vec3::X,
        Vec3::new(0.9, 1.0, 0.2),
    );
    let mut points: Vec<_> = (-100..=100).map(|i| Vec3::Z * (i as f32 * 0.004)).collect();
    points.extend((-100..=100).map(|i| Vec3::X * (2.25 + i as f32 * 0.002)));
    points.push(Vec3::X * 1.5);
    for wide in [false, true] {
        let pipeline = observer::mapped_sun_pipeline(device, &visibility_observer(&points), wide);
        let visibility = observe_using(
            device,
            queue,
            &scene,
            sun,
            &pipeline,
            u32::try_from(points.len()).unwrap(),
        );
        let (outside, covered) = visibility.split_last().unwrap();
        let (wall, overlap) = covered.split_at(201);
        for (name, strip) in [("wall", wall), ("overlap", overlap)] {
            let peak = strip.iter().copied().fold(0.0, f32::max);
            assert!(
                peak < 0.005,
                "Sun visible through {name}: {peak}, wide={wide}"
            );
        }
        assert!(*outside > 0.995, "Sun occluded beside the wall: {outside}");
    }
}

#[test]
fn sun_cascades_gpu_low_sun_reach_is_radial_and_fades_to_height_map() {
    let Some((device, queue)) = observer::device("radial Sun reach", None) else {
        return;
    };
    let mut scene = scene(5);
    mark_box_rows_aloft(&mut scene, 5);
    let (y, z) = 5.0_f32.to_radians().sin_cos();
    let sun = Vec3::new(0.0, y, z);
    let along = [60.0, 85.0, 103.0, 120.0, 500.0];
    for (slot, distance) in along.into_iter().enumerate() {
        let centre = Vec3::Z * distance + 20.0 * sun;
        scene.instances[slot] = box_at(u32::try_from(slot).unwrap(), centre, Vec3::splat(2.0));
    }
    let points = along.map(|distance| Vec3::Z * distance);
    scene.view = scene.view.with_sun_shadow_profile(1, 128.0).unwrap();
    let received = observe(&device, &queue, &scene, sun, &points);
    // The last receiver is outside the radial reach but directly beneath
    // its aloft box in light space, inside the 128 m Sun square.
    assert!(points[4].length() > 128.0 && points[4].z * y < 128.0);
    let depth_control = receiver_observer(
        &points,
        "let clip = shadows.light_view_proj[0] * vec4(points[id.x], 1.0);
         let uv = clip.xy * vec2(0.5, -0.5) + 0.5;
         let texel = vec2<i32>(uv * vec2<f32>(textureDimensions(shadow_maps)));
         let depth = textureLoad(shadow_maps, texel, 0, 0);
         result[id.x] = max(0.0, depth - clip.z);
         if id.x == 0u { result[0] += mapped_sun_visibility(vec3(0.0), receiver); }",
    );
    let pipeline = observer::pipeline(&device, &depth_control);
    let blocker_depth = observe_using(&device, &queue, &scene, sun, &pipeline, 5);
    assert!(
        blocker_depth[4] > 0.0,
        "distant blocker must be in the cascade: {blocker_depth:?}"
    );
    let light = SyntheticLight {
        direction_to_light: sun.to_array(),
        irradiance: [1.0; 3],
    };
    let camera = scene.view;
    let mut prepared = pollster::block_on(PreparedSynthetic::prepare_with_light(
        &device, &queue, 1, &scene, light,
    ))
    .unwrap();
    let (uniform, cascades, height_view) =
        crate::synthetic::secondary::tests::draw_sun_probe(&device, &queue, &mut prepared, &camera);
    let secondary = observer::read_drawn_visibility(
        &device,
        &queue,
        &observer::secondary_pipeline(&device, &visibility_observer(&points)),
        observer::VisibilityMaps {
            uniform,
            cascades,
            shared_height: Some(&height_view),
            filter_cascades: true,
        },
        [sun.x, sun.y, sun.z, 0.0],
        u32::try_from(points.len()).unwrap(),
    );
    for (actual, expected) in secondary.iter().zip(&received) {
        assert!(
            (actual - expected).abs() < 1.0e-5,
            "main {received:?}, secondary {secondary:?}"
        );
    }
    scene.view = scene.view.with_sun_shadow_profile(0, 128.0).unwrap();
    let height = observe(&device, &queue, &scene, sun, &points);
    assert!(received[0] < 0.1, "{received:?}");
    assert!(
        received.windows(2).all(|row| row[0] < row[1]),
        "{received:?}"
    );
    assert_eq!(received[4], height[4]);
    assert!(height[4] > 0.999);
}

#[test]
fn sun_cascades_gpu_behind_camera_caster_shadows_a_visible_receiver() {
    let Some((device, queue)) = observer::device("behind-camera Sun caster", None) else {
        return;
    };
    let mut scene = scene(1);
    mark_box_rows_aloft(&mut scene, 1);
    let point = Vec3::new(0.0, 0.0, -2.0);
    let sun = Vec3::new(0.0, 0.25, 1.0).normalize();
    let centre = point + 3.25 * sun;
    assert!(centre.z - 0.25 > 0.0 && point.z < -0.1);
    scene.instances[0] = box_at(0, centre, Vec3::splat(0.5));
    let shadow = observe(&device, &queue, &scene, sun, &[point]);
    scene.view = scene.view.with_sun_shadow_profile(0, 128.0).unwrap();
    let height = observe(&device, &queue, &scene, sun, &[point]);
    assert!(
        shadow[0] < 0.2 && height[0] > 0.999,
        "cascade {shadow:?}, height {height:?}"
    );
}

#[test]
fn sun_cascades_gpu_threshold_casts_at_quarter_texel_grid_placements() {
    let Some((device, queue)) = observer::device("steady Sun caster threshold", None) else {
        return;
    };
    let mut scene = scene(16);
    let fit = fit_inputs(&scene.view, (&[], None), Vec3::Y)
        .fit(None)
        .unwrap();
    let texel = fit.samples.cascade_metrics[0][1];
    let size = fit.caster_view(0, MAPS).minimum_cast_width[0];
    let mut points = Vec::new();
    for (i, instance) in scene.instances.iter_mut().enumerate() {
        let x = (24.0 * (i as f32 - 8.0) + i as f32 * 0.25) * texel;
        points.push(Vec3::new(x, 0.0, -1.0));
        *instance = box_at(
            u32::try_from(i).unwrap(),
            Vec3::new(x, size * 0.5, -1.0),
            Vec3::splat(size),
        );
    }
    let held = observe(&device, &queue, &scene, Vec3::Y, &points);
    assert!(held.iter().all(|&value| value < 0.99), "{held:?}");
}

#[test]
fn sun_cascades_gpu_thin_post_with_wide_arms_is_excluded() {
    let Some((device, queue)) = observer::device("thin Sun caster", None) else {
        return;
    };
    let mut scene = scene(1);
    let mut post = layout::Geometry::default();
    post.box_at(Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.30, 2.0, 0.30));
    for side in [-1.0, 1.0] {
        post.box_at(Vec3::new(0.8 * side, 1.6, 0.0), Vec3::new(1.4, 0.1, 0.1));
    }
    scene.meshes = Some(Arc::new(SyntheticMeshes {
        meshes: vec![post.mesh()],
        updates: None,
        slots: vec![SyntheticMeshChoice::Mesh(0)],
    }));
    scene.instances[0].current[3] = [0.0, 0.0, -150.0, 1.0];
    scene.instances[0].previous = scene.instances[0].current;
    let point = Vec3::new(0.0, 0.0, -150.0);
    let lit = observe(&device, &queue, &scene, Vec3::Y, &[point]);
    assert!(lit[0] > 0.999, "{lit:?}");
}

#[test]
fn sun_cascades_gpu_review_cactus_uses_width_in_every_drawing() {
    use crate::capabilities::{DeviceCapabilities, DeviceProfile};
    use crate::synthetic::FrameLighting;
    use crate::synthetic::tests::support::{NO_FEATURES, drawn_instances, sun_depth_differences};
    use crate::visibility::CullMode;
    let Some(crate::test_device::Opened {
        device, queue, gpu, ..
    }) = crate::test_device::open(
        "review cactus Sun membership",
        None,
        DeviceProfile::Portable,
        &NO_FEATURES,
    )
    else {
        return;
    };
    #[cfg(target_os = "macos")]
    assert_eq!(gpu.adapter.get_info().backend, wgpu::Backend::Metal);
    let capabilities = DeviceCapabilities::capture(&gpu.adapter, &device, 29);
    let mut scene = scene(1);
    scene.instances[0] = InstanceRecord::identity(0, 0);
    scene.meshes = Some(Arc::new(SyntheticMeshes {
        meshes: vec![layout::review_cactus().mesh()],
        updates: None,
        slots: vec![SyntheticMeshChoice::Mesh(0)],
    }));
    scene.aloft_mesh_rows = vec![0];
    scene.camera_culling = CullMode::Frustum;
    let draw = |scene: &SyntheticScene| {
        let light = SyntheticLight {
            direction_to_light: Vec3::Y.to_array(),
            irradiance: [1.0; 3],
        };
        let prepared = pollster::block_on(PreparedSynthetic::prepare_with_capabilities(
            &capabilities,
            &queue,
            scene,
            FrameLighting::Diagnostic(light),
            1.0,
        ))
        .unwrap();
        let target = OffscreenTarget::new(&device, &prepared, 16, 16).unwrap();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        prepared.encode(&mut encoder, 29, &target, None).unwrap();
        queue.submit([encoder.finish()]);
        let (cull, _) = prepared.caster_culling.as_ref().unwrap();
        let counts = cull
            .lists()
            .take(SUN_CASCADE_COUNT as usize)
            .map(|(_, arguments)| drawn_instances(&device, &queue, arguments))
            .collect::<Vec<_>>();
        (target, counts)
    };
    let (present, counts) = draw(&scene);
    assert_eq!(counts, [1, 1, 1, 1, 1, 1, 0, 0, 0, 0]);
    scene.instances[0].deactivate();
    let (absent, empty) = draw(&scene);
    assert_eq!(empty, [0; SUN_CASCADE_COUNT as usize]);
    for (drawing, changed) in sun_depth_differences(&device, &queue, &present, &absent)
        .into_iter()
        .enumerate()
    {
        let (cascade, _) = layer_sample(drawing, MAPS);
        assert_eq!(
            changed > 0,
            drawing != HEIGHT_LAYER && cascade < 6,
            "drawing {drawing}"
        );
    }
}

/// Bodies come, go, move and stand still while the camera walks, and the maps that are kept from
/// one picture to the next hold what a scene prepared that moment draws.
#[test]
fn sun_cascades_gpu_kept_maps_match_a_cold_frame() {
    use crate::synthetic::tests::support::sun_depth_differences;
    use crate::synthetic::{CaptureSource, FrameLighting};
    let Some((device, queue)) = observer::device("Sun cascades are kept", None) else {
        return;
    };
    let light = |lean: f32| SyntheticLight {
        direction_to_light: Vec3::new(lean, 2.0, 2.0).normalize().to_array(),
        irradiance: [1.0; 3],
    };
    // Each step is far enough for the coarsest map to follow it.
    let steps: [(f32, f32, f32, f32); 7] = [
        (0.0, 0.0, 4.0, -1.0),
        (0.0, 0.0, 4.0, -1.0),
        (0.0, 3.0, 4.0, -1.0),
        (0.5, 6.0, 4.0, -1.0),
        (9.0, 6.0, 0.0, -1.0),
        (9.0, 6.0, 4.0, -1.0),
        (9.0, 6.0, 4.0, 0.7),
    ];
    let placed = |(walk, along, post, _): (f32, f32, f32, f32)| {
        let mut scene = scene(4);
        scene.instances[0] = box_at(0, Vec3::new(0.0, -0.5, -12.0), Vec3::new(80.0, 1.0, 80.0));
        scene.instances[1] = box_at(1, Vec3::new(along - 3.0, 2.0, -12.0), Vec3::splat(2.0));
        scene.instances[2] = box_at(2, Vec3::new(100.0, 32.0, -250.0), Vec3::splat(64.0));
        scene.instances[3] = box_at(3, Vec3::new(-6.0, 2.0, -20.0), Vec3::splat(post));
        if post == 0.0 {
            scene.instances[3].deactivate();
        }
        scene.view = SyntheticView::perspective(
            [walk, 3.0, 4.0 - walk],
            [walk, 0.0, -12.0 - walk],
            [0.0, 1.0, 0.0],
            1.0,
            1.0,
            0.1,
            4000.0,
        )
        .unwrap();
        scene
    };
    let prepare = |scene: &SyntheticScene, lean| {
        let prepared = pollster::block_on(PreparedSynthetic::prepare_with_light(
            &device,
            &queue,
            30,
            scene,
            light(lean),
        ))
        .unwrap();
        let target = OffscreenTarget::with_capture_source(
            &device,
            &prepared,
            64,
            64,
            CaptureSource::SceneLinear,
        )
        .unwrap();
        (prepared, target)
    };
    let draw = |prepared: &mut PreparedSynthetic, target: &OffscreenTarget| {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        prepared.encode(&mut encoder, 30, target, None).unwrap();
        queue.submit([encoder.finish()]);
        prepared.commit_frame();
    };
    let (mut live, mut live_target) = prepare(&placed(steps[0]), steps[0].3);
    for (index, step) in steps.into_iter().enumerate() {
        let scene = placed(step);
        live.upload_instances(&queue, &scene.instances, &[1, 3])
            .unwrap();
        live.update_frame(
            &queue,
            &mut live_target,
            &scene,
            FrameLighting::Diagnostic(light(step.3)),
            1.0,
        )
        .unwrap();
        draw(&mut live, &live_target);
        let (mut cold, cold_target) = prepare(&scene, step.3);
        draw(&mut cold, &cold_target);
        let differences = sun_depth_differences(&device, &queue, &live_target, &cold_target);
        assert!(
            differences.iter().all(|&count| count == 0),
            "step {index}: {differences:?}"
        );
    }
}

/// Bounds too large to fit leave a contribution's casters out of a picture. The maps it drew are
/// drawn again with them when they fit once more.
#[test]
fn sun_cascades_gpu_casters_left_out_of_one_picture_come_back() {
    use crate::contribution::{
        CasterChanges, ContributionFrame, ContributionPasses, SceneContribution, SceneSurface,
        SecondaryShadowCascade, ShadowBounds,
    };
    use crate::synthetic::FrameLighting;
    use std::cell::Cell;

    /// Something that says it never moves, and how many layers asked for it.
    struct Still(Option<ShadowBounds>, Cell<usize>);

    impl SceneContribution for Still {
        fn passes(&self) -> ContributionPasses {
            ContributionPasses {
                upload: true,
                compute: false,
            }
        }
        fn rebuild(&mut self, _: &SceneSurface<'_>) -> Result<(), crate::runtime::FrameError> {
            Ok(())
        }
        fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, _: &ContributionFrame) {}
        fn shadow_bounds(&self) -> Option<ShadowBounds> {
            self.0
        }
        fn caster_changes(&self, _: &mut CasterChanges) {}
        fn draw_main_shadow(&self, _: &SecondaryShadowCascade, _: &mut wgpu::RenderPass<'_>) {
            self.1.set(self.1.get() + 1);
        }
    }

    let Some((device, queue)) = observer::device("Sun casters left out once", None) else {
        return;
    };
    let light = SyntheticLight {
        direction_to_light: Vec3::new(0.5, 2.0, 2.0).normalize().to_array(),
        irradiance: [1.0; 3],
    };
    let mut scene = scene(1);
    let mut prepared = pollster::block_on(PreparedSynthetic::prepare_with_light(
        &device, &queue, 31, &scene, light,
    ))
    .unwrap();
    let mut target = OffscreenTarget::new(&device, &prepared, 32, 32).unwrap();
    let near = ShadowBounds::new([-1.0, 0.0, -9.0], [1.0, 2.0, -7.0]);
    let endless = ShadowBounds::new([-3e38; 3], [3e38; 3]);
    let mut still = Still(near, Cell::new(0));
    // While its bounds do not fit, the camera goes far enough for the near maps to go along.
    let layers = [
        (near, 0.0),
        (near, 0.0),
        (endless, 9.0),
        (near, 9.0),
        (near, 9.0),
    ]
    .map(|(bounds, walked)| {
        still.0 = bounds;
        scene.view = SyntheticView::perspective(
            [walked, 0.0, 0.0],
            [walked, 0.0, -1.0],
            [0.0, 1.0, 0.0],
            1.0,
            1.0,
            0.1,
            4000.0,
        )
        .unwrap();
        let lighting = FrameLighting::Diagnostic(light);
        prepared
            .update_frame(&queue, &mut target, &scene, lighting, 1.0)
            .unwrap();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        prepared
            .encode_contributed(
                &mut encoder,
                31,
                &target,
                None,
                None,
                Some(&mut still),
                None,
                &mut Vec::new(),
                None,
            )
            .unwrap();
        queue.submit([encoder.finish()]);
        prepared.commit_frame();
        still.1.take()
    });
    let all = layers[0];
    assert!(all > 0);
    assert_eq!(layers, [all, 0, 0, all, 0]);
}

#[test]
fn sun_cascades_gpu_live_view_and_sun_match_a_cold_frame() {
    use crate::synthetic::tests::support::sun_depth_differences;
    use crate::synthetic::{CaptureSource, FrameLighting};
    let Some((device, queue)) = observer::device("Sun cascades have no history", None) else {
        return;
    };
    let mut scene = scene(3);
    scene.instances[0] = box_at(0, Vec3::new(0.0, -0.5, -12.0), Vec3::new(40.0, 1.0, 40.0));
    scene.instances[1] = box_at(1, Vec3::new(1.0, 2.0, -12.0), Vec3::new(2.0, 4.0, 2.0));
    scene.instances[2] = box_at(2, Vec3::new(100.0, 32.0, -250.0), Vec3::splat(64.0));
    let light_before = SyntheticLight {
        direction_to_light: Vec3::new(-1.0, 2.0, 2.0).normalize().to_array(),
        irradiance: [1.0; 3],
    };
    let light_after = SyntheticLight {
        direction_to_light: Vec3::new(2.0, 3.0, 1.0).normalize().to_array(),
        irradiance: [1.0; 3],
    };
    let prepare = |scene: &SyntheticScene, light| {
        pollster::block_on(PreparedSynthetic::prepare_with_light(
            &device, &queue, 30, scene, light,
        ))
        .unwrap()
    };
    let target = |prepared: &PreparedSynthetic| {
        OffscreenTarget::with_capture_source(&device, prepared, 64, 64, CaptureSource::SceneLinear)
            .unwrap()
    };
    let draw = |prepared: &PreparedSynthetic, target: &OffscreenTarget| {
        let mut result = target.readback(&device);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        prepared
            .encode_with_readback(&mut encoder, 30, target, None, &mut result)
            .unwrap();
        let submission = queue.submit([encoder.finish()]);
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(std::time::Duration::from_secs(8)),
            })
            .unwrap();
        let mut bytes = Vec::new();
        assert!(result.try_collect_into(30, &mut bytes).unwrap());
        bytes
    };
    let mut live = prepare(&scene, light_before);
    let mut live_target = target(&live);
    let prior = draw(&live, &live_target);
    let earlier_view = scene.view;
    scene.view = SyntheticView::perspective(
        [40.0, 7.0, 0.0],
        [0.0, 0.0, -12.0],
        [0.0, 1.0, 0.0],
        1.0,
        1.0,
        0.1,
        4000.0,
    )
    .unwrap();
    live.update_frame(
        &queue,
        &mut live_target,
        &scene,
        FrameLighting::Diagnostic(light_after),
        1.0,
    )
    .unwrap();
    let current = draw(&live, &live_target);
    let mut cold = prepare(&scene, light_after);
    let mut cold_target = target(&cold);
    assert_ne!(prior, current);
    assert_eq!(current, draw(&cold, &cold_target));
    let differences = sun_depth_differences(&device, &queue, &live_target, &cold_target);
    assert!(
        differences.iter().all(|&count| count == 0),
        "{differences:?}"
    );

    // Verify that the first state leaves distinguishable depth in every
    // layer. An accidentally retained layer must disagree with cold depth.
    scene.view = earlier_view;
    cold.update_frame(
        &queue,
        &mut cold_target,
        &scene,
        FrameLighting::Diagnostic(light_before),
        1.0,
    )
    .unwrap();
    assert_eq!(prior, draw(&cold, &cold_target));
    let mut differences = sun_depth_differences(&device, &queue, &live_target, &cold_target);
    // The height map looks straight down whatever the Sun, and steps further than this walk.
    assert_eq!(differences.remove(HEIGHT_LAYER), 0);
    assert!(
        differences.iter().all(|&count| count > 0),
        "{differences:?}"
    );
}
