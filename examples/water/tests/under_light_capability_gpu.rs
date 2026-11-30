//! Change admitted light budgets while the ordinary Metal scene is running.
#[cfg(target_os = "macos")]
mod support;

thrum_test_support::macos_gpu_test! {
fn live_light_knobs_use_the_prepared_pipelines() {
    use support::optics::{EXTENT, Rig, attach, camera, sun, water_configured};
    use thrum_render::contribution::QualityInvalidation;
    use thrum_water::{Optics, Profile};

    let Some(gpu) = thrum_test_support::gpu("underwater Sun controls", Some(wgpu::Backend::Metal)) else {
        return;
    };
    let view = camera([0.0, -1.2, -1.0], [0.0, -2.6, 0.0], 0.66, 1.0);
    let mut absent = Rig::new(&gpu, &view, sun(1.0, 0.0), &[], None);
    let source = absent.host.scene_shader_source().expect("forward shader").to_owned();
    let (_, dry) = absent.scene_colour();
    let mut disabled = water_configured(None, Profile::default());
    let ladder = disabled.tap_caustics();
    let march = disabled.tap_shafts();
    assert!(disabled.sun_path_provider().is_none());
    attach(&mut absent, disabled);
    assert_eq!(absent.host.scene_shader_source(), Some(source.as_str()));
    assert_eq!(absent.scene_colour().1, dry);
    assert!(ladder.texture().is_none() && march.texture().is_none());

    let water = water_configured(None, Profile {
        caustics: true, shafts: true, optics: Some(Optics::default()), underwater: true,
        ..Profile::default()
    });
    let mut rig = Rig::with_scene(
        support::device(&gpu.fresh_adapter()),
        &view,
        sun(1.0, 0.0),
        &[],
        None,
        EXTENT,
        |scene| scene.sun_path = water.sun_path_provider(),
    );
    assert!(rig.host.scene_shader_source().expect("forward shader").contains("sun_path("));
    attach(&mut rig, water);
    rig.frame();
    let pipelines = rig.host.pipeline_creation_count().expect("creation ledger");
    let knobs: Vec<_> = rig.host.quality_knobs().into_iter()
        .filter(|knob| knob.name.starts_with("water."))
        .collect();
    assert_eq!(knobs.len(), 16);
    for knob in knobs {
        let expected = if knob.name == "water.surface_mesh_density" {
            QualityInvalidation::ViewHistory
        } else if knob.name.starts_with("water.caustic_") || knob.name.starts_with("water.field_cache_")
            || knob.name == "water.visual_cascade_cadence"
        {
            QualityInvalidation::EffectHistory
        } else {
            QualityInvalidation::None
        };
        assert_eq!(knob.invalidation, expected);
        for value in [*knob.range.start(), *knob.range.end()] {
            rig.host.set_quality_knob(&knob.name, value).unwrap();
            rig.frame();
            assert_eq!(rig.host.quality_knobs().iter().find(|value| value.name == knob.name).unwrap().value, value);
            assert_eq!(rig.host.pipeline_creation_count(), Some(pipelines));
        }
    }
}
}

thrum_test_support::macos_gpu_test! {
fn rippled_caustics_without_shafts_leave_open_water_unchanged() {
    use support::optics::{EXTENT, Panel, Rig, attach, camera, sun, water_with_spectrum};
    use thrum_sea_model::{Cascade, Spectrum};
    use thrum_water::{Optics, Profile};

    let Some(gpu) = thrum_test_support::gpu("caustics without shafts", Some(wgpu::Backend::Metal)) else {
        return;
    };
    let view = camera([0.0, -0.5, 0.0], [0.0, -1.25, 1.0], 0.7, 1.0);
    let panel = Panel { centre: [0.0, -1.25, 1.0], half_size: [0.18, 0.01, 0.18], radiant: false };
    let render = |caustics| {
        let spectrum = Spectrum {
            long: Vec::new(),
            cascades: [
                Cascade::new(160.0, &[]).unwrap(),
                Cascade::new(37.0, &[]).unwrap(),
                Cascade::new(9.0, &[(5, 0, 0.006, 0.0), (0, 4, 0.004, 0.7)]).unwrap(),
            ],
            tail_slope_variance: 0.0,
        };
        let mut water = water_with_spectrum(None, Profile {
            caustics, shafts: false, underwater: true, optics: Some(Optics::default()),
            deep_scatter: [0.02, 0.07, 0.13],
            ..Profile::default()
        }, spectrum);
        let ladder = water.tap_caustics();
        let march = water.tap_shafts();
        let report = water.report();
        let mut rig = Rig::with_scene(
            support::device(&gpu.fresh_adapter()), &view, sun(1.0, 0.0), &[panel], None, EXTENT,
            |scene| scene.sun_path = water.sun_path_provider(),
        );
        let bounds = attach(&mut rig, water);
        assert!(bounds.publish(&[panel.bounds()]));
        let (frame, scale, light) = rig.scene_colour_with_sample();
        assert_eq!(ladder.texture().is_some(), caustics);
        assert!(march.texture().is_none());
        assert!(report.lock().unwrap().resources.iter().all(|(name, _)| !name.contains("shafts")));
        assert!(frame.gpu_pass_ns.expect("Metal pass timings").passes().iter()
                .all(|pass| !pass.name.contains("shafts")));
        assert!(light.iter().any(|pixel| pixel[1] > 0.0), "the water stored no scattered light");
        (scale, light)
    };
    let (even_scale, even) = render(false);
    let (net_scale, net) = render(true);
    let width = EXTENT[0] as usize;
    let (mut brighter, mut darker) = (0, 0);
    for (row, (even, net)) in even.chunks_exact(width).zip(net.chunks_exact(width)).enumerate() {
        for (column, (even, net)) in even.iter().zip(net).enumerate() {
            let a = even[1] / even_scale;
            let b = net[1] / net_scale;
            if (12..width - 12).contains(&column) {
                brighter += usize::from(b > 1.01 * a);
                darker += usize::from(b < 0.99 * a);
            } else {
                assert_eq!(
                    even.map(|value| (value / even_scale).to_bits()),
                    net.map(|value| (value / net_scale).to_bits()),
                    "open water changed at {column},{row}"
                );
            }
        }
    }
    assert!(brighter > 20 && darker > 20, "supplied panel has no net: {brighter}/{darker}");
}
}
