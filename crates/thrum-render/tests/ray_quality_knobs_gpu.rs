//! Ray-tracing quality knobs are discoverable, declare and honour their
//! history invalidation, and never allocate pipelines or resources when tuned.
#[cfg(all(target_os = "macos", feature = "creation-counters"))]
use crate::ray_support;
#[cfg(all(target_os = "macos", feature = "creation-counters"))]
use crate::support;

#[cfg(feature = "creation-counters")]
thrum_test_support::macos_gpu_test! {
fn ray_quality_knobs_declare_and_respect_invalidation_without_allocating() {
    use ray_support::support as ray_test;
    use std::collections::BTreeMap;
    use std::time::Duration;
    use support::{Source, World};
    use thrum_render::{
        capabilities::{AmbientOcclusionMethod, AmbientOcclusionRequest},
        contribution::QualityInvalidation,
        present::SurfaceProfile,
        runtime::{CreationPhase, FrameConfig, FrameHost, SurfaceOutput},
        synthetic::{FrameLighting, SunShadowMethod, SyntheticLight, SyntheticScene},
    };

    let Some(gpu) = ray_test::gate("ray quality knobs") else {
        return;
    };
    let (device, queue, caps) = ray_test::device(&gpu, "ray-query", 1);
    let mut scene = SyntheticScene::grid(1).expect("grid");
    scene.sun_shadows = true;
    scene.sun_shadow_method = SunShadowMethod::Traced;
    scene.sun_penumbra = true;
    scene.lamp_shadows = true;
    scene.ambient_occlusion = AmbientOcclusionRequest::Radius {
        metres: 1.0,
        preferred: AmbientOcclusionMethod::Traced,
    };
    let extent = [64, 64];
    let surface = SurfaceProfile {
        format: wgpu::TextureFormat::Rgba8Unorm,
        extent,
    };
    let mut host = pollster::block_on(FrameHost::new(
        &caps,
        &queue,
        FrameConfig {
            render_extent: extent,
            surface: Some(surface),
        },
        World,
        Source {
            instances: vec![([0.0, 0.0, 0.5], 0)],
            lights: vec![],
            view: scene.view,
            lighting: FrameLighting::Diagnostic(SyntheticLight::default()),
        },
        scene,
        1.0,
    ))
    .expect("prepared ray scene");
    host.finish_preparation();

    // A caller that knows nothing of ray tracing lists every knob through FrameHost.
    let listed = host.quality_knobs();
    let by_name: BTreeMap<_, _> = listed
        .iter()
        .map(|knob| (knob.name.as_str(), knob.clone()))
        .collect();

    let expected_ray_knobs = [
        ("Sun penumbra", QualityInvalidation::EffectHistory),
        (
            "Sun penumbra settle length",
            QualityInvalidation::EffectHistory,
        ),
        ("Sun penumbra dive limit", QualityInvalidation::EffectHistory),
        ("Sun penumbra rim rays", QualityInvalidation::None),
        ("lamp shadow rays", QualityInvalidation::ViewHistory),
        (
            "Ambient occlusion extent",
            QualityInvalidation::EffectHistory,
        ),
        (
            "Ambient occlusion settle length",
            QualityInvalidation::EffectHistory,
        ),
    ];
    for (name, invalidation) in expected_ray_knobs {
        let knob = by_name
            .get(name)
            .unwrap_or_else(|| panic!("missing ray quality knob {name:?}"));
        assert_eq!(
            knob.invalidation, invalidation,
            "unexpected invalidation for {name:?}"
        );
        assert!(
            knob.range.start() < knob.range.end(),
            "degenerate range for {name:?}: {:?}",
            knob.range
        );
        assert!(
            knob.range.contains(&knob.value),
            "default outside range for {name:?}"
        );
        // Out-of-range values are refused without mutating state.
        assert!(
            host.set_quality_knob(name, *knob.range.end() + 1).is_err(),
            "{name:?} must refuse above-max value"
        );
    }

    let hal_counts = || {
        let hal = device.get_internal_counters().hal;
        [
            hal.textures.read(),
            hal.texture_views.read(),
            hal.buffers.read(),
            hal.bind_groups.read(),
            hal.shader_modules.read(),
            hal.compute_pipelines.read(),
            hal.render_pipelines.read(),
        ]
    };

    let target_view = device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("ray quality knobs surface"),
            size: wgpu::Extent3d {
                width: extent[0],
                height: extent[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: surface.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default());
    let output = SurfaceOutput {
        view: &target_view,
        extent,
    };
    let mut frame = 0u64;
    // `settle` waits for the GPU and polls; without it the frame stays in flight.
    let mut submit = |host: &mut FrameHost<World, Source>, settle: bool| {
        frame += 1;
        let report = host
            .drive(Duration::from_millis(frame * 17), Some(&output))
            .expect("drive surface frame");
        assert!(report.submitted, "frame {frame} must submit");
        if settle {
            ray_test::wait(&device);
            drop(host.poll_completed().expect("poll completed"));
        }
    };

    // Warm every frame slot before the baseline. A slot's target builds its
    // ray light groups the first time it renders, and whether a settled frame
    // reuses slot 0 depends on when its timing readback resolves. So the
    // second warm frame is driven while the first is still in flight, which
    // puts it in the other slot on every run.
    submit(&mut host, false);
    submit(&mut host, false);
    assert!(
        host.frame_slot_observations().iter().all(Option::is_some),
        "warm-up must render in every frame slot"
    );
    // Timing readback can resolve a poll after the GPU finishes, so poll
    // until both slots are free again.
    for _ in 0..100 {
        ray_test::wait(&device);
        while host.poll_completed().expect("poll completed").is_some() {}
        if host.frame_slot_observations().iter().all(Option::is_none) {
            break;
        }
    }
    assert!(
        host.frame_slot_observations().iter().all(Option::is_none),
        "warm-up frames must complete"
    );
    // Two settled frames so view, soft-Sun and ambient histories are all valid.
    submit(&mut host, true);
    submit(&mut host, true);
    assert_eq!(
        host.ray_history_valid_for_probe(),
        (true, true, true),
        "steady frames must retain view, soft-Sun and ambient histories"
    );
    let baseline = hal_counts();

    let defaults: BTreeMap<String, u32> = expected_ray_knobs
        .iter()
        .map(|(name, _)| ((*name).to_owned(), by_name[name].value))
        .collect();

    for (name, expected_invalidation) in expected_ray_knobs {
        let knob = &by_name[name];
        let low = *knob.range.start();
        let high = *knob.range.end();
        let default = defaults[name];

        // Test both ends of the declared range while running.
        for target in [low, high, default] {
            // Re-establish valid steady state before changing this knob.
            submit(&mut host, true);
            submit(&mut host, true);

            let current = host
                .quality_knobs()
                .into_iter()
                .find(|entry| entry.name == name)
                .expect("listed")
                .value;
            host.set_quality_knob(name, target)
                .unwrap_or_else(|error| panic!("set {name:?} = {target}: {error}"));
            submit(&mut host, true);

            let updated = host
                .quality_knobs()
                .into_iter()
                .find(|entry| entry.name == name)
                .expect("listed after commit")
                .value;
            assert_eq!(updated, target, "{name:?} committed value");
            assert_eq!(
                hal_counts(),
                baseline,
                "setting {name:?} to {target} must create no pipeline and no resource"
            );

            if target != current {
                let (view_valid, soft_valid, ambient_valid) = host.ray_history_valid_for_probe();
                match expected_invalidation {
                    QualityInvalidation::None => {
                        assert!(
                            view_valid,
                            "{name:?} ({current} -> {target}) must not invalidate view history"
                        );
                        assert!(
                            soft_valid,
                            "{name:?} ({current} -> {target}) must not invalidate soft-Sun history"
                        );
                        assert!(
                            ambient_valid,
                            "{name:?} ({current} -> {target}) must not invalidate ambient history"
                        );
                    }
                    QualityInvalidation::ViewHistory => {
                        assert!(
                            !view_valid,
                            "{name:?} ({current} -> {target}) must invalidate view history"
                        );
                    }
                    QualityInvalidation::EffectHistory if name.starts_with("Sun penumbra") => {
                        assert!(
                            view_valid,
                            "{name:?} ({current} -> {target}) must not invalidate view history"
                        );
                        assert!(
                            !soft_valid,
                            "{name:?} ({current} -> {target}) must invalidate soft-Sun history"
                        );
                        assert!(
                            ambient_valid,
                            "{name:?} ({current} -> {target}) must not invalidate ambient history"
                        );
                    }
                    QualityInvalidation::EffectHistory if name.starts_with("Ambient occlusion") => {
                        assert!(
                            view_valid,
                            "{name:?} ({current} -> {target}) must not invalidate view history"
                        );
                        assert!(
                            soft_valid,
                            "{name:?} ({current} -> {target}) must not invalidate soft-Sun history"
                        );
                        assert!(
                            !ambient_valid,
                            "{name:?} ({current} -> {target}) must invalidate ambient history"
                        );
                    }
                    other => panic!("unexpected invalidation {other:?} for {name:?}"),
                }
            }
        }
    }

    let report = host.creation_report();
    assert_eq!(report.violations, 0, "no play pipeline creation violations");
    assert!(
        report
            .pipelines
            .iter()
            .all(|row| row.phase == CreationPhase::Build),
        "no pipeline creation during play: {:?}",
        report.pipelines
    );
    println!(
        "Verified all {} ray quality knobs: declared ranges, selective history invalidation, and zero play allocations",
        expected_ray_knobs.len()
    );
}
}
