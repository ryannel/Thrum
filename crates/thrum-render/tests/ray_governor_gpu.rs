//! Ray-tracing quality tiers commit through the production governor without
//! allocating pipelines or resources, keep view and unaffected ray histories,
//! and skip disabled ray passes on Metal.
#[cfg(all(target_os = "macos", feature = "creation-counters"))]
pub mod ray_support;
#[cfg(all(target_os = "macos", feature = "creation-counters"))]
pub mod support;

#[cfg(feature = "creation-counters")]
thrum_test_support::macos_gpu_test! {
fn ray_effects_step_by_governor_tier_without_allocating() {
    use ray_support::support as ray_test;
    use std::collections::BTreeMap;
    use std::time::Duration;
    use support::{Source, World};
    use thrum_render::{
        capabilities::{AmbientOcclusionMethod, AmbientOcclusionRequest},
        governor::{ChangeReason, DisplayRecord, ThermalState},
        present::SurfaceProfile,
        runtime::{CreationPhase, FrameConfig, FrameHost, FrameSample, SurfaceOutput},
        synthetic::{FrameLighting, SunShadowMethod, SyntheticLight, SyntheticScene},
    };

    let Some(gpu) = ray_test::gate("ray governor tiers") else {
        return;
    };
    let (device, queue, caps) = ray_test::device(&gpu, "ray-query", 1);
    let mut scene = SyntheticScene::grid(1).expect("grid");
    scene.view = scene.view.with_reconstruction(true);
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

    let knob_map = |host: &FrameHost<World, Source>| -> BTreeMap<String, u32> {
        host.quality_knobs()
            .into_iter()
            .map(|knob| (knob.name, knob.value))
            .collect()
    };

    let expected_defaults: [(&str, u32); 7] = [
        ("Sun penumbra", 1),
        ("Sun penumbra settle length", 16),
        ("Sun penumbra dive limit", 30),
        ("Sun penumbra rim rays", 4),
        ("lamp shadow rays", 32),
        ("Ambient occlusion extent", 1),
        ("Ambient occlusion settle length", 16),
    ];

    // With the governor off all seven ray quality values are their declared defaults.
    let ungoverned = knob_map(&host);
    for (name, default) in expected_defaults {
        assert_eq!(
            ungoverned.get(name).copied(),
            Some(default),
            "governor off: expected {name:?} == {default}"
        );
    }

    let target_view = device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("ray governor surface"),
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

    let display = |thermal| DisplayRecord {
        interval: Duration::from_secs(1),
        thermal,
    };
    assert!(
        host.enable_governor(display(ThermalState::Nominal)),
        "Apple tile scene with reconstruction must admit governor"
    );

    let mut now = Duration::ZERO;
    let mut submit = |host: &mut FrameHost<World, Source>, step: Duration| -> FrameSample {
        now += step;
        let report = host
            .drive(now, Some(&output))
            .expect("drive governed ray frame");
        assert!(report.submitted && report.surface_presented, "{report:?}");
        ray_test::wait(&device);
        thrum_test_support::wait::until("governed Metal ray frame", Duration::from_secs(4), || {
            host.poll_completed().expect("Metal completion")
        })
    };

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

    let assert_tier_knobs = |host: &FrameHost<World, Source>,
                             sample: &FrameSample,
                             tier: u8,
                             ao_extent: u32,
                             penumbra: u32,
                             rim_rays: u32| {
        let current = knob_map(host);
        let expected_all = [
            ("Sun penumbra", penumbra),
            ("Sun penumbra settle length", 16),
            ("Sun penumbra dive limit", 30),
            ("Sun penumbra rim rays", rim_rays),
            ("lamp shadow rays", 32),
            ("Ambient occlusion extent", ao_extent),
            ("Ambient occlusion settle length", 16),
        ];
        for (name, expected) in expected_all {
            assert_eq!(
                current.get(name).copied(),
                Some(expected),
                "tier {tier}: expected {name:?} == {expected}"
            );
        }
        let gov = sample.governor.as_ref().expect("governor frame record");
        assert_eq!(gov.state.tier, tier, "governor tier mismatch");
        for (name, expected) in [
            ("Ambient occlusion extent", ao_extent),
            ("Sun penumbra", penumbra),
            ("Sun penumbra rim rays", rim_rays),
        ] {
            assert!(
                gov.knobs
                    .iter()
                    .any(|knob| knob.name == name && knob.value == expected),
                "tier {tier}: governor frame record missing {name}={expected}: {:?}",
                gov.knobs
            );
        }
    };

    let pass_names = |sample: &FrameSample| -> Vec<String> {
        sample
            .gpu_pass_ns
            .as_ref()
            .expect("Metal pass timestamps")
            .passes()
            .iter()
            .map(|pass| pass.name.to_string())
            .collect()
    };

    // Warm two frames at tier 0 so view, soft-Sun and ambient histories are valid.
    drop(submit(&mut host, Duration::from_millis(16)));
    let tier0 = submit(&mut host, Duration::from_millis(16));
    assert_eq!(
        host.ray_history_valid_for_probe(),
        (true, true, true),
        "steady tier 0 must retain view, soft-Sun and ambient histories"
    );
    assert_tier_knobs(&host, &tier0, 0, 1, 1, 4);
    let tier0_passes = pass_names(&tier0);
    assert!(
        tier0_passes.iter().any(|name| name == "ambient receiver raster"),
        "tier 0 must draw ambient receiver: {tier0_passes:?}"
    );
    assert!(
        tier0_passes
            .iter()
            .any(|name| name == "traced ambient visibility filter"),
        "tier 0 must filter ambient visibility: {tier0_passes:?}"
    );
    assert!(
        tier0_passes
            .iter()
            .any(|name| name == "traced Sun visibility filter"),
        "tier 0 must filter soft Sun visibility: {tier0_passes:?}"
    );

    let baseline = hal_counts();

    // 1. First tier (0) -> Second tier (1) via Fair thermal state.
    host.governor_display(display(ThermalState::Fair), false);
    let tier1 = submit(&mut host, Duration::from_millis(16));
    assert_eq!(
        tier1.governor.as_ref().expect("gov").state.reason,
        ChangeReason::Thermal
    );
    assert_tier_knobs(&host, &tier1, 1, 0, 1, 2);
    assert_eq!(
        hal_counts(),
        baseline,
        "0 -> 1 must create no pipeline and no resource"
    );
    assert_eq!(
        host.ray_history_valid_for_probe(),
        (true, true, false),
        "0 -> 1 must keep view and soft-Sun histories and reset ambient history"
    );
    let tier1_passes = pass_names(&tier1);
    assert!(
        !tier1_passes.iter().any(|name| name == "ambient receiver raster"),
        "tier 1 must draw no ambient receiver: {tier1_passes:?}"
    );
    assert!(
        !tier1_passes
            .iter()
            .any(|name| name == "traced ambient visibility" || name == "traced ambient visibility filter"),
        "tier 1 must dispatch no ambient trace or filter: {tier1_passes:?}"
    );
    assert!(
        tier1_passes
            .iter()
            .any(|name| name == "traced Sun visibility filter"),
        "tier 1 must keep soft Sun visibility filter: {tier1_passes:?}"
    );

    // Steady one more frame at tier 1 before stepping down to tier 2.
    drop(submit(&mut host, Duration::from_millis(16)));

    // 2. Second tier (1) -> Third tier (2) via Serious thermal state.
    host.governor_display(display(ThermalState::Serious), false);
    let tier2 = submit(&mut host, Duration::from_millis(16));
    assert_eq!(
        tier2.governor.as_ref().expect("gov").state.reason,
        ChangeReason::Thermal
    );
    assert_tier_knobs(&host, &tier2, 2, 0, 0, 2);
    assert_eq!(
        hal_counts(),
        baseline,
        "1 -> 2 must create no pipeline and no resource"
    );
    let (view_valid, soft_valid, _) = host.ray_history_valid_for_probe();
    assert!(view_valid, "1 -> 2 must keep view reconstruction history");
    assert!(!soft_valid, "1 -> 2 must invalidate soft-Sun history");
    let tier2_passes = pass_names(&tier2);
    assert!(
        !tier2_passes.iter().any(|name| {
            name == "ambient receiver raster"
                || name.starts_with("traced ambient visibility")
                || name.starts_with("traced Sun")
        }),
        "tier 2 must encode no ambient receiver, ambient ray/filter, or Sun disc ray/filter pass: {tier2_passes:?}"
    );

    // 3. Third tier (2) -> Second tier (1) via Fair thermal state and recovery headroom.
    host.governor_display(display(ThermalState::Fair), false);
    let mut recovered_tier1 = None;
    for _ in 0..32 {
        let sample = submit(&mut host, Duration::from_millis(100));
        if sample.governor.as_ref().expect("gov").state.tier == 1 {
            recovered_tier1 = Some(sample);
            break;
        }
    }
    let recovered_tier1 = recovered_tier1.expect("governor must recover from tier 2 to tier 1");
    assert_eq!(
        recovered_tier1.governor.as_ref().expect("gov").state.reason,
        ChangeReason::Recovery
    );
    assert_tier_knobs(&host, &recovered_tier1, 1, 0, 1, 2);
    assert_eq!(
        hal_counts(),
        baseline,
        "2 -> 1 must create no pipeline and no resource"
    );
    let (view_valid, _, _) = host.ray_history_valid_for_probe();
    assert!(view_valid, "2 -> 1 must keep view reconstruction history");
    let recovered_tier1_passes = pass_names(&recovered_tier1);
    assert!(
        !recovered_tier1_passes
            .iter()
            .any(|name| name == "ambient receiver raster" || name.starts_with("traced ambient visibility")),
        "recovered tier 1 must still skip ambient passes: {recovered_tier1_passes:?}"
    );
    assert!(
        recovered_tier1_passes
            .iter()
            .any(|name| name == "traced Sun visibility filter"),
        "recovered tier 1 must resume soft Sun visibility: {recovered_tier1_passes:?}"
    );

    // Warm one frame so soft-Sun history is valid before recovering to tier 0.
    drop(submit(&mut host, Duration::from_millis(100)));
    assert_eq!(
        host.ray_history_valid_for_probe().1,
        true,
        "soft-Sun history must be valid before 1 -> 0"
    );

    // 4. Second tier (1) -> First tier (0) via Nominal thermal state and recovery headroom.
    host.governor_display(display(ThermalState::Nominal), false);
    let mut recovered_tier0 = None;
    for _ in 0..32 {
        let sample = submit(&mut host, Duration::from_millis(100));
        if sample.governor.as_ref().expect("gov").state.tier == 0 {
            recovered_tier0 = Some(sample);
            break;
        }
    }
    let recovered_tier0 = recovered_tier0.expect("governor must recover from tier 1 to tier 0");
    assert_eq!(
        recovered_tier0.governor.as_ref().expect("gov").state.reason,
        ChangeReason::Recovery
    );
    assert_tier_knobs(&host, &recovered_tier0, 0, 1, 1, 4);
    assert_eq!(
        hal_counts(),
        baseline,
        "1 -> 0 must create no pipeline and no resource"
    );
    let (view_valid, soft_valid, ambient_valid) = host.ray_history_valid_for_probe();
    assert!(view_valid, "1 -> 0 must keep view reconstruction history");
    assert!(soft_valid, "1 -> 0 must keep soft-Sun history");
    assert!(!ambient_valid, "1 -> 0 must start ambient history fresh");
    let recovered_tier0_passes = pass_names(&recovered_tier0);
    assert!(
        recovered_tier0_passes
            .iter()
            .any(|name| name == "ambient receiver raster"),
        "recovered tier 0 must resume ambient receiver: {recovered_tier0_passes:?}"
    );
    assert!(
        recovered_tier0_passes
            .iter()
            .any(|name| name == "traced ambient visibility filter"),
        "recovered tier 0 must resume ambient filter: {recovered_tier0_passes:?}"
    );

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
}
}

#[cfg(feature = "creation-counters")]
thrum_test_support::macos_gpu_test! {
fn hard_traced_scene_lists_no_governed_ray_knobs_at_any_tier() {
    use ray_support::support as ray_test;
    use std::time::Duration;
    use support::{Source, World};
    use thrum_render::{
        capabilities::AmbientOcclusionRequest,
        governor::{DisplayRecord, ThermalState},
        present::SurfaceProfile,
        runtime::{FrameConfig, FrameHost, SurfaceOutput},
        synthetic::{FrameLighting, SunShadowMethod, SyntheticLight, SyntheticScene},
    };

    let Some(gpu) = ray_test::gate("hard traced governor") else {
        return;
    };
    let (device, queue, caps) = ray_test::device(&gpu, "ray-query", 1);
    let mut scene = SyntheticScene::grid(1).expect("grid");
    scene.view = scene.view.with_reconstruction(true);
    scene.sun_shadows = true;
    scene.sun_shadow_method = SunShadowMethod::Traced;
    scene.sun_penumbra = false;
    scene.lamp_shadows = false;
    scene.ambient_occlusion = AmbientOcclusionRequest::Off;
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
    .expect("prepared hard traced scene");
    host.finish_preparation();

    let target_view = device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("hard traced governor surface"),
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

    let display = |thermal| DisplayRecord {
        interval: Duration::from_secs(1),
        thermal,
    };
    assert!(host.enable_governor(display(ThermalState::Nominal)));

    let ray_knob_names = [
        "Sun penumbra",
        "Sun penumbra settle length",
        "Sun penumbra dive limit",
        "Sun penumbra rim rays",
        "lamp shadow rays",
        "Ambient occlusion extent",
        "Ambient occlusion settle length",
    ];

    let mut now = Duration::ZERO;
    for (expected_tier, thermal) in [
        (0u8, ThermalState::Nominal),
        (1u8, ThermalState::Fair),
        (2u8, ThermalState::Serious),
    ] {
        host.governor_display(display(thermal), false);
        now += Duration::from_millis(16);
        let report = host
            .drive(now, Some(&output))
            .expect("drive hard traced frame");
        assert!(report.submitted && report.surface_presented, "{report:?}");
        ray_test::wait(&device);
        let sample =
            thrum_test_support::wait::until("hard traced Metal frame", Duration::from_secs(4), || {
                host.poll_completed().expect("Metal completion")
            });
        let gov = sample.governor.expect("governor frame record");
        assert_eq!(gov.state.tier, expected_tier);
        for name in ray_knob_names {
            assert!(
                !gov.knobs.iter().any(|knob| knob.name == name),
                "hard-traced scene must list no governed ray knob {name:?} at tier {expected_tier}: {:?}",
                gov.knobs
            );
        }
    }
}
}
