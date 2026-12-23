//! The submerged surface uses the same temporal attachments as the upper surface.
#[cfg(target_os = "macos")]
use crate::support;

thrum_test_support::macos_gpu_test! {
fn underside_writes_depth_motion_and_reactivity_without_a_cut() {
    use glam::{Mat4, Vec4};
    use support::optics::{EXTENT, Rig, attach, camera, sun, water_with_profile};
    use thrum_render::synthetic::DisplayOverlay;

    let Some(gpu) = thrum_test_support::gpu("underwater frame attachments", Some(wgpu::Backend::Metal)) else {
        return;
    };
    let view = |y: f32| camera([0.0, y, 0.0], [0.0, y + 0.5, 1.0], 0.8, 1.0 / 32768.0)
        .with_temporal_inputs(true)
        .with_display_overlay(DisplayOverlay::TemporalInputs);
    let above = view(0.2);
    let mut rig = Rig::new(&gpu, &above, sun(0.0, 0.0), &[], None);

    let disabled = water_with_profile(None, true, false);
    let disabled_report = disabled.report();
    attach(&mut rig, disabled);
    assert!(!disabled_report.lock().expect("prepared water")
        .resources.iter().any(|(name, _)| name.contains("lens")));
    rig.host.set_timing_requested(true);
    let dry = rig.frame();
    if let Some(timings) = dry.gpu_pass_ns {
        assert!(!timings.passes().iter().any(|pass| pass.name.contains("water gather")));
    }
    let dry_creations = rig.host.pipeline_creation_count();

    let enabled = water_with_profile(None, true, true);
    attach(&mut rig, enabled);
    rig.frame();
    let creations = rig.host.pipeline_creation_count();
    if let Some((dry, wet)) = dry_creations.zip(creations) {
        assert!(wet > dry, "preparing the enabled profile builds the lens pipeline");
    }

    let mut previous = above;
    for y in [-0.06, -0.2, -0.3] {
        let next = view(y);
        rig.host.continuous_source_mut().view = next;
        rig.frame();
        let witness = rig.witness.as_ref().expect("submitted attachments");
        let bytes = thrum_test_support::readback::texture(
            &rig.device, &rig.queue, witness, thrum_test_support::readback::Mip::level(0), ..
        );
        let [width, height] = EXTENT;
        let pixel = [width / 2, height / 2];
        let offset = ((pixel[1] * width + pixel[0]) * 8) as usize;
        let actual: [f32; 4] = std::array::from_fn(|i| {
            support::half_value(u16::from_le_bytes([bytes[offset + 2 * i], bytes[offset + 2 * i + 1]]))
        });
        let current_matrix = Mat4::from_cols_array_2d(&next.view_proj_columns());
        let previous_matrix = Mat4::from_cols_array_2d(&previous.view_proj_columns());
        let clip = Vec4::new(
            (pixel[0] as f32 + 0.5).mul_add(2.0 / width as f32, -1.0),
            (pixel[1] as f32 + 0.5).mul_add(-2.0 / height as f32, 1.0),
            1.0, 1.0,
        );
        let h = current_matrix.inverse() * clip;
        let eye = Vec4::new(0.0, y, 0.0, 1.0);
        let ray = h / h.w - eye;
        let intersection = eye - y * ray / ray.y;
        let now = current_matrix * intersection;
        let old = previous_matrix * intersection;
        let depth = now.z / now.w;
        let motion = (old / old.w - now / now.w) * Vec4::new(width as f32 * 0.5, -(height as f32) * 0.5, 0.0, 0.0);
        assert!((0.0..=1.0).contains(&depth));
        eprintln!("Metal at {y:.2} m: inputs {actual:?}, depth {depth:.5}, motion {motion:?}");
        assert!(actual[0] > 0.99);
        assert!((actual[1] - depth).abs() < 0.001);
        assert!((actual[2] - motion.x).abs() < 0.2 && (actual[3] - motion.y).abs() < (motion.y.abs() * 0.001).max(0.2));
        previous = next;
    }
    assert_eq!(rig.host.pipeline_creation_count(), creations);
}
}

thrum_test_support::macos_gpu_test! {
#[expect(clippy::cast_precision_loss, reason = "the optical fixture is 192 by 108")]
fn split_lens_rejects_only_changed_opaque_paths() {
    use glam::{Mat4, Vec3};
    use support::optics::{EXTENT, Panel, Rig, attach, camera, sun, water_with_profile};
    use thrum_render::synthetic::DisplayOverlay;
    use thrum_test_support::readback::{Mip, texture};

    let Some(gpu) = thrum_test_support::gpu("lens history at the opaque hull", Some(wgpu::Backend::Metal)) else {
        return;
    };
    let fov: f32 = 0.8;
    let dry_y = 0.06;
    let split_y: f32 = -0.025;
    let near = 0.1;
    let lens_half_height = near * (fov * 0.5).tan();
    assert!(dry_y - lens_half_height > 0.0);
    assert!(split_y.abs() < lens_half_height);
    let view = |y| camera([0.0, y, 0.0], [0.0, y, 1.0], fov, 1.0 / 32768.0)
        .with_temporal_inputs(true)
        .with_display_overlay(DisplayOverlay::TemporalInputs);
    let above = view(dry_y);
    let split = view(split_y);
    let hull = Panel { centre: [0.0, 0.04, 0.20], half_size: [0.15, 0.12, 0.01], radiant: true };
    let front = hull.centre[2] - hull.half_size[2];
    let device = support::device(&gpu.fresh_adapter());
    let mut rig = Rig::with_device(device.clone(), &above, sun(0.0, 0.0), &[hull], None, EXTENT);
    let mut opaque = Rig::with_device(device, &above, sun(0.0, 0.0), &[hull], None, EXTENT);
    let water = water_with_profile(None, true, true);
    let report = water.report();
    assert!(attach(&mut rig, water).publish(&[hull.bounds()]));
    rig.host.set_timing_requested(true);

    let read_witness = |rig: &Rig| texture(&rig.device, &rig.queue,
        rig.witness.as_ref().expect("temporal attachments"), Mip::level(0), ..);
    let witness = |bytes: &[u8], pixel: [u32; 2]| -> [f32; 4] {
        let offset = ((pixel[1] * EXTENT[0] + pixel[0]) * 8) as usize;
        std::array::from_fn(|lane| {
            let i = offset + lane * 2;
            support::half_value(u16::from_le_bytes([bytes[i], bytes[i + 1]]))
        })
    };
    let point = |pixel: [u32; 2], y: f32| {
        Vec3::new(0.0, y + (1.0 - 2.0 * (pixel[1] as f32 + 0.5) / EXTENT[1] as f32)
            * (fov * 0.5).tan() * front, front)
    };
    let near_y = |world: Vec3, eye_y: f32| eye_y + (world.y - eye_y) * near / front;
    let came_through_sheet = |world: Vec3, eye_y: f32| near_y(world, eye_y).signum() != world.y.signum();
    let index = |pixel: [u32; 2]| (pixel[1] * EXTENT[0] + pixel[0]) as usize;
    let check_pixels = |rig: &Rig, opaque: &Rig, images: (&[[f32; 3]], &[[f32; 3]]), switch, dry| {
        let actual_bytes = read_witness(rig);
        let opaque_bytes = read_witness(opaque);
        for (pixel, changes) in [(switch, true), (dry, false)] {
            let actual = witness(&actual_bytes, pixel);
            let plain = witness(&opaque_bytes, pixel);
            assert!(plain[1] > 0.0 && plain[2].abs() < 100.0 && plain[3].abs() < 100.0);
            assert!(plain[0] < 0.99, "the opaque witness admits history");
            assert_eq!(actual[0].to_bits(), if changes { 1.0_f32 } else { plain[0] }.to_bits(),
                "reactive at {pixel:?}: {actual:?}, opaque {plain:?}");
            assert_eq!(actual[1..].iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                plain[1..].iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                "the water sheet does not own the hull pixel");
            if !changes || !report.lock().expect("water report").underwater_admitted.expect("lens") {
                assert_eq!(images.0[index(pixel)].map(f32::to_bits), images.1[index(pixel)].map(f32::to_bits));
            }
        }
    };

    for _ in 0..2 {
        rig.scene_colour();
        opaque.scene_colour();
    }
    let descent_switch = [96, 42];
    let descent_dry = [96, 15];
    let descent_point = point(descent_switch, split_y);
    assert!(descent_point.y < 0.0 && near_y(descent_point, split_y) < 0.0);
    assert!(near_y(descent_point, dry_y) > 0.0);
    assert!(near_y(point(descent_dry, split_y), split_y) > 0.0);

    let mut prior = rig.host.last_submission().expect("dry submission");
    rig.host.continuous_source_mut().view = split;
    opaque.host.continuous_source_mut().view = split;
    let (descent, _, wet) = rig.scene_colour_with_sample();
    let (_, _, plain) = opaque.scene_colour_with_sample();
    assert!(descent.history_identity[1] != 0 && descent.submission_order > prior);
    assert!(report.lock().expect("water report").underwater_admitted.expect("lens CPU admission"));
    check_pixels(&rig, &opaque, (&wet, &plain), descent_switch, descent_dry);
    assert_ne!(wet[index(descent_switch)].map(f32::to_bits), plain[index(descent_switch)].map(f32::to_bits));

    let ascent_switch = [96, 86];
    let ascent_dry = [96, 61];
    for pixel in [ascent_switch, ascent_dry] {
        let world = point(pixel, dry_y);
        assert!(world.y > 0.0 && !came_through_sheet(world, dry_y));
    }
    assert!(near_y(point(ascent_switch, dry_y), split_y) < 0.0);
    assert!(near_y(point(ascent_dry, dry_y), split_y) > 0.0);
    let uv = Mat4::from_cols_array_2d(&split.view_proj_columns()).project_point3(point(ascent_switch, dry_y));
    assert!(uv.y.abs() < 1.0, "the exposed point was in the split image");

    prior = descent.submission_order;
    rig.host.continuous_source_mut().view = above;
    opaque.host.continuous_source_mut().view = above;
    let (ascent, _, exposed) = rig.scene_colour_with_sample();
    let (_, _, plain) = opaque.scene_colour_with_sample();
    assert!(ascent.history_identity[1] != 0 && ascent.submission_order > prior);
    assert!(!report.lock().expect("water report").underwater_admitted.expect("lens CPU admission"));
    let times = ascent.gpu_pass_ns.expect("timed Metal ascent");
    assert!(times.passes().iter().any(|pass| pass.name.contains("water lens medium rejection")));
    assert!(!times.passes().iter().any(|pass| pass.name.contains("water lens coverage")));
    check_pixels(&rig, &opaque, (&exposed, &plain), ascent_switch, ascent_dry);
}
}
