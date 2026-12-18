mod optics;

use super::*;
use crate::atmosphere::AtmosphereFrame;
use crate::capabilities::DeviceCapabilities;
use crate::synthetic::{
    CaptureSource, CullMode, FrameLighting, OffscreenTarget, PreparedSynthetic, SyntheticScene,
    frame_stats,
};
use crate::timing::GpuTimings;

#[test]
fn opaque_depth_store_and_star_pass_follow_the_current_target_view() {
    let Some((device, queue, capabilities)) = metal(
        "opaque_depth_store_and_star_pass_follow_the_current_target_view",
        Some(wgpu::Backend::Metal),
    ) else {
        return;
    };
    pollster::block_on(async {
        let lighting = FrameLighting::Atmosphere(
            AtmosphereFrame::new([0.0, -1.0, 0.0], 127_500.0, [1.0; 3], 2.0, 1)
                .expect("Earth atmosphere"),
        );
        let mut scene = SyntheticScene::grid(1).expect("scene");
        scene.star_catalogue = Some(&[[0.0, 0.0, -1.0, 9.6e-6]]);
        let day = SyntheticView::perspective(
            [0.0, 0.0, 3.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            1.0,
            1.0,
            0.1,
            20.0,
        )
        .expect("perspective view");
        let night = day
            .with_celestial_basis(glam::Mat3::IDENTITY.to_cols_array_2d())
            .expect("celestial basis");
        for recipe in ["portable", "apple-tile"] {
            let capabilities = capabilities
                .clone()
                .with_recipe_override(recipe)
                .expect("supported recipe");
            for source in [CaptureSource::Sdr, CaptureSource::SceneLinear] {
                for mode in [CullMode::Frustum, CullMode::Occlusion] {
                    scene.camera_culling = mode;
                    scene.view = day;
                    let mut prepared = PreparedSynthetic::prepare_with_capabilities(
                        &capabilities,
                        &queue,
                        &scene,
                        lighting,
                        1.0,
                    )
                    .await
                    .expect("star scene preparation");
                    let mut target =
                        OffscreenTarget::with_capture_source(&device, &prepared, 65, 33, source)
                            .expect("target");
                    assert_variant(&target, false);
                    let report = target.storage_report();
                    println!("recipe={recipe} mode={mode:?} source={source:?}\n{report}");
                    assert_eq!(target.day_depth.is_some(), recipe == "apple-tile");
                    if recipe == "apple-tile" {
                        assert!(report.contains("Memoryless"));
                        assert!(report.contains("Private"));
                    }
                    for (view, stars) in [(night, true), (day, false)] {
                        scene.view = view;
                        let before = device.get_internal_counters().hal;
                        prepared
                            .update_frame(&queue, &mut target, &scene, lighting, 1.0)
                            .expect("update existing target");
                        assert_variant(&target, stars);
                        let after = device.get_internal_counters().hal;
                        assert_eq!(before.textures.read(), after.textures.read());
                        assert_eq!(
                            before.render_pipelines.read(),
                            after.render_pipelines.read()
                        );
                        assert_eq!(
                            before.compute_pipelines.read(),
                            after.compute_pipelines.read()
                        );
                        target.arm_culling_stats(true);
                        let mut timings =
                            GpuTimings::new(&capabilities, &queue, prepared.scene_pass_count())
                                .expect("prepare timestamp capacity");
                        assert!(timings.is_enabled(), "Metal timestamps are required");
                        let mut readback = target.readback(&device);
                        let mut encoder = device
                            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                        prepared
                            .encode_with_readback(
                                &mut encoder,
                                41,
                                &target,
                                Some(&mut timings),
                                &mut readback,
                            )
                            .expect("execute the selected graph and capture");
                        timings
                            .finish_render(41, &encoder)
                            .expect("close timestamp batch");
                        let submission = queue.submit([encoder.finish()]);
                        target.map_culling_stats(
                            prepared.camera_culling(),
                            prepared.active_instance_count(),
                        );
                        wait(&device, submission);
                        assert_eq!(
                            readback.try_collect(41).unwrap().unwrap().len(),
                            65 * 33 * source.bytes_per_pixel() as usize
                        );
                        let counts = target
                            .take_culling_counts()
                            .expect("submitted culling count");
                        assert_eq!(counts.mode, mode);
                        assert_eq!((counts.active, counts.drawn), (1, 1));
                        assert_eq!(
                            counts.prepass,
                            u32::from(mode == CullMode::Occlusion && !stars)
                        );
                        let mut resolve = device
                            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                        assert!(timings.resolve_if_ready(41, &mut resolve).expect("resolve"));
                        wait(&device, queue.submit([resolve.finish()]));
                        let passes = timings.try_collect(41).unwrap().unwrap();
                        assert!(
                            frame_stats::tests::pass_durations(
                                passes,
                                false,
                                frame_stats::SceneTimingLayout::from(&prepared)
                                    .for_target(&target, true)
                            )
                            .is_some(),
                            "all selected culling and star timestamps resolve"
                        );
                        prepared.commit_frame();
                    }
                }
            }
        }
    });
}

#[test]
fn bright_incident_view_drops_the_star_pass_until_exposure_or_light_changes() {
    let Some((device, queue, capabilities)) = metal(
        "bright_incident_view_drops_the_star_pass_until_exposure_or_light_changes",
        Some(wgpu::Backend::Metal),
    ) else {
        return;
    };
    pollster::block_on(async {
        let atmosphere = |direction, lux| {
            FrameLighting::Atmosphere(
                AtmosphereFrame::new(direction, lux, [1.0; 3], 245.0, 1).expect("Earth atmosphere"),
            )
        };
        let bright = atmosphere([0.0, 1.0, 0.0], 127_000.0);
        let dark = atmosphere([0.0, -1.0, 0.0], 127_000.0);
        let mut scene = SyntheticScene::grid(1).expect("scene");
        scene.star_catalogue = Some(&[[0.0, 0.1, -0.994_987_4, 1.1e-5]]);
        let view = SyntheticView::perspective(
            [0.0, 0.0, 3.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            46.0_f32.to_radians(),
            16.0 / 9.0,
            0.1,
            20.0,
        )
        .expect("perspective view")
        .with_celestial_basis(glam::Mat3::IDENTITY.to_cols_array_2d())
        .expect("celestial basis")
        .with_sdr_tone_map(crate::synthetic::SdrToneMap::NeutralHighlights);
        let metered = view
            .with_incident_exposure(0.0, -12.0, 18.0)
            .expect("incident meter");
        scene.view = metered;
        let mut prepared = PreparedSynthetic::prepare_with_capabilities(
            &capabilities,
            &queue,
            &scene,
            bright,
            1.0 / 16_000.0,
        )
        .await
        .expect("star scene preparation");
        let mut target = OffscreenTarget::new(&device, &prepared, 640, 360).expect("target");
        assert_variant(&target, false);
        let too_bright = view
            .with_incident_exposure(1.0, -12.0, 18.0)
            .expect("compensated meter");
        let clamped = view
            .with_incident_exposure(0.0, -12.0, 14.0)
            .expect("meter with a low EV ceiling");
        for (view, light, stars) in [
            (metered, dark, true),
            (metered, bright, false),
            (too_bright, bright, true),
            (clamped, bright, true),
            (metered, bright, false),
        ] {
            scene.view = view;
            prepared
                .update_frame(&queue, &mut target, &scene, light, 1.0)
                .expect("update target");
            assert_variant(&target, stars);
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            prepared
                .encode(&mut encoder, 41, &target, None)
                .expect("execute selected graph");
            let submission = queue.submit([encoder.finish()]);
            device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(submission),
                    timeout: Some(std::time::Duration::from_secs(10)),
                })
                .expect("submitted variant completes");
            prepared.commit_frame();
        }
        let tiny = OffscreenTarget::new(&device, &prepared, 128, 72).expect("small target");
        assert_variant(&tiny, true);
    });
}

fn wait(device: &wgpu::Device, submission: wgpu::SubmissionIndex) {
    device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(std::time::Duration::from_secs(10)),
        })
        .expect("submitted graph completes");
}

/// The portable device with every feature, holding a timestamp permit, with its capabilities captured as
/// generation 41.
fn metal(
    test: &str,
    backend: Option<wgpu::Backend>,
) -> Option<(wgpu::Device, wgpu::Queue, DeviceCapabilities)> {
    crate::timestamp_permit::hold();
    let opened = crate::test_device::open(
        test,
        backend,
        crate::capabilities::DeviceProfile::Portable,
        &crate::capabilities::DeviceRestriction::default(),
    )?;
    let capabilities = DeviceCapabilities::capture(&opened.gpu.adapter, &opened.device, 41);
    Some((opened.device, opened.queue, capabilities))
}

fn assert_variant(target: &OffscreenTarget, stars: bool) {
    for capture in [false, true] {
        let plan = target.graph(capture).plan();
        let passes = plan
            .pass_bindings()
            .map(|(_, pass)| pass)
            .collect::<Vec<_>>();
        let forward = passes
            .iter()
            .position(|pass| pass.name.as_ref() == "synthetic forward opaque")
            .expect("forward pass");
        let tone = passes
            .iter()
            .position(|pass| pass.name.as_ref() == "synthetic tone encode")
            .expect("display pass");
        let star = passes
            .iter()
            .position(|pass| pass.name.as_ref() == PASS_NAME);
        assert_eq!(star.is_some(), stars);
        if let Some(star) = star {
            assert!(forward < star && star < tone);
        }
        let depth = passes[forward]
            .attachment_ops(&target.ids.depth, 0..1, 0.0)
            .expect("forward depth");
        assert_eq!(
            depth.store,
            if stars {
                wgpu::StoreOp::Store
            } else {
                wgpu::StoreOp::Discard
            }
        );
        assert_eq!(
            passes.last().expect("last pass").name.as_ref(),
            if capture {
                "output readback"
            } else {
                "synthetic tone encode"
            }
        );
    }
}

#[test]
fn above_horizon_control_separates_daylight_from_night() {
    let Some((device, queue, capabilities)) = metal(
        "above_horizon_control_separates_daylight_from_night",
        Some(wgpu::Backend::Metal),
    ) else {
        return;
    };
    pollster::block_on(async {
        let mut scene = SyntheticScene::grid(1).expect("scene");
        // Brightness exceeds Sirius by a factor of two. The ray is well above
        // the horizon and its projection is centred on an unobstructed sky.
        scene.star_catalogue = Some(&[[0.0, 0.8, -0.6, 2.0e-5]]);
        let day = atmosphere([0.866_025_4, 0.5, 0.0]);
        for extent in [[1280, 720], [1920, 1080], [3840, 2160]] {
            let [width, height] = extent;
            let view = SyntheticView::perspective(
                [0.0, 0.0, 3.0],
                [0.0, 0.8, 2.4],
                [0.0, 1.0, 0.0],
                0.8,
                width as f32 / height as f32,
                0.1,
                20.0,
            )
            .expect("unoccluded sky camera")
            .with_incident_exposure(0.0, -12.0, 18.0)
            .expect("showcase meter")
            .with_low_light_adaptation()
            .expect("low-light meter");
            let stars = view
                .with_celestial_basis(glam::Mat3::IDENTITY.to_cols_array_2d())
                .expect("control direction is already in world space");
            scene.view = view;
            let mut prepared = PreparedSynthetic::prepare_with_capabilities(
                &capabilities,
                &queue,
                &scene,
                day,
                1.0,
            )
            .await
            .expect("prepare star-bearing atmosphere");
            let mut target =
                OffscreenTarget::new(&device, &prepared, width, height).expect("target");
            for (lighting, daylight) in [(day, true), (atmosphere([0.0, -1.0, 0.0]), false)] {
                let [without, with] = [view, stars].map(|view| {
                    scene.view = view;
                    prepared
                        .update_frame(&queue, &mut target, &scene, lighting, 1.0)
                        .expect("update star referee");
                    assert_variant(&target, view.celestial_basis().is_some());
                    capture(&device, &queue, &mut prepared, &target)
                });
                if daylight {
                    let delta = without
                        .iter()
                        .zip(&with)
                        .map(|(&a, &b)| a.abs_diff(b))
                        .max()
                        .expect("nonempty capture");
                    assert!(
                        delta <= 1,
                        "{extent:?} daylight control changes {delta} codes"
                    );
                } else {
                    let (width, height) = (width as usize, height as usize);
                    let increase = (height / 2 - 4..=height / 2 + 4)
                        .flat_map(|y| {
                            (width / 2 - 4..=width / 2 + 4).map(move |x| (y * width + x) * 4)
                        })
                        .flat_map(|offset| offset..offset + 3)
                        .map(|channel| with[channel].saturating_sub(without[channel]))
                        .max()
                        .expect("nonempty central footprint");
                    assert!(
                        increase >= 3,
                        "{extent:?} central night control is too dim: {increase}"
                    );
                }
            }
        }
    });
}

fn atmosphere(direction: [f32; 3]) -> FrameLighting {
    FrameLighting::Atmosphere(
        AtmosphereFrame::new(direction, 127_500.0, [1.0; 3], 2.0, 1)
            .expect("Earth atmosphere")
            .with_nightglow(),
    )
}

fn capture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &mut PreparedSynthetic,
    target: &OffscreenTarget,
) -> Vec<u8> {
    let mut readback = target.readback(device);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    prepared
        .encode_with_readback(&mut encoder, 41, target, None, &mut readback)
        .expect("encode optical referee");
    let submission = queue.submit([encoder.finish()]);
    prepared.commit_frame();
    device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(std::time::Duration::from_secs(15)),
        })
        .expect("optical referee completes");
    readback
        .try_collect(41)
        .expect("readback")
        .expect("mapped pixels")
}
