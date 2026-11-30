//! Portable Metal proof for the water runtime quality controls.

#[cfg(target_os = "macos")]
mod support;

thrum_test_support::macos_gpu_test! {
fn display_cadence_preserves_all_body_answers() {
    use std::time::Duration;
    use support::optics::{EXTENT, Rig, camera, sun, water_with_spectrum};
    use thrum_app::sky::StillWorld;
    use thrum_render::runtime::FrameWorld;
    use thrum_water::query::{BodyQuery, QueryLimits, QueryPoint};

    let Some(gpu) = thrum_test_support::gpu("water cadence knobs", Some(wgpu::Backend::Metal)) else { return };
    let spectrum = thrum_sea_model::Spectrum::build(&water_scene::forcing()).expect("example spectrum");
    assert!(spectrum.cascades[2].variance() > 0.0);
    let view = camera([0.0, 8.0, 0.0], [0.0, 0.0, 20.0], 0.7, 1.0 / 1024.0);
    let sample = |cutoff, cadence| {
        let mut profile = water_scene::profile(&spectrum);
        profile.smallest_force_wavelength_m = cutoff;
        profile.query = Some(QueryLimits { points: 2, max_age: 4 });
        profile.optics = Some(thrum_water::Optics::default());
        profile.underwater = true;
        profile.caustics = true;
        profile.shafts = true;
        let mut water = water_with_spectrum(Some((-80.0, [-2.0, -2.0], 4.0)), profile, spectrum.clone());
        water.enable_foam([8.0, 0.0]).expect("mapped foam");
        let mut rig = Rig::with_scene(support::device(&gpu.fresh_adapter()), &view, sun(2.0, 0.0), &[], None, EXTENT,
            |scene| scene.sun_path = water.sun_path_provider());
        let step = Duration::from_secs_f64(1.0 / 60.0);
        *rig.host.world_mut() = StillWorld::with_tick_duration(step).expect("world clock");
        let report = water.report();
        let mailbox = water.query_mailbox().expect("body query enabled");
        rig.host.set_scene_contribution(Box::new(water)).expect("prepared water");
        let pipelines = rig.host.pipeline_creation_count().expect("creation counters");
        use thrum_render::contribution::QualityInvalidation::{Age, EffectHistory, None as NoHistory};
        let settings = [
            ("water.field_cache_levels", EffectHistory),
            ("water.foam_level_size", EffectHistory),
            ("water.foam_cadence", Age),
            ("water.reflection_steps", NoHistory),
            ("water.reflection_reach", NoHistory),
            ("water.reflection_slope_allowance", NoHistory),
            ("water.reflection_mirror_limit", NoHistory),
            ("water.gather_resolution_divisor", NoHistory),
            ("water.sight_depth", NoHistory),
            ("water.caustic_window_metres", EffectHistory),
            ("water.caustic_cell_scale", EffectHistory),
            ("water.caustic_rungs", EffectHistory),
            ("water.caustic_cadence", EffectHistory),
            ("water.shaft_steps", NoHistory),
            ("water.shaft_resolution_divisor", NoHistory),
        ];
        for (name, invalidation) in settings {
            let knob = rig.host.quality_knobs().into_iter().find(|knob| knob.name == name).expect(name);
            assert_eq!(knob.invalidation, invalidation, "{name}");
            let value = if cadence == 1 { *knob.range.end() } else { *knob.range.start() };
            rig.host.set_quality_knob(name, value).expect(name);
        }
        for name in ["water.visual_cascade_cadence", "water.field_cache_cadence"] {
            let knob = rig.host.quality_knobs().into_iter().find(|knob| knob.name == name).expect("listed knob");
            assert_eq!(knob.range, 1..=2);
            assert_eq!(knob.invalidation, EffectHistory);
            rig.host.set_quality_knob(name, cadence).expect("stage cadence");
        }
        let mesh = "water.surface_mesh_density";
        let knob = rig.host.quality_knobs().into_iter().find(|knob| knob.name == mesh).expect("listed mesh density");
        assert_eq!(knob.range, 1..=2);
        assert_eq!(knob.invalidation, thrum_render::contribution::QualityInvalidation::ViewHistory);
        rig.host.set_quality_knob(mesh, 3 - cadence).expect("stage mesh density");
        for _ in 0..4 {
            rig.frame();
        }
        let committed = rig.host.quality_knobs();
        for (name, _) in settings {
            let knob = committed.iter().find(|knob| knob.name == name).expect(name);
            let value = if cadence == 1 { *knob.range.end() } else { *knob.range.start() };
            assert_eq!(knob.value, value, "{name}");
        }
        let report = report.lock().expect("submitted work");
        assert_eq!(report.submitted_wind_bands, Some([true, true, cutoff.is_none() || cadence == 1]));
        assert_eq!(report.submitted_long_cache, Some(cadence == 1));
        let triangles = report.submitted_surface_indices.expect("submitted mesh") / 3;
        assert_eq!(rig.host.pipeline_creation_count(), Some(pipelines));
        drop(report);

        let endpoint = <StillWorld as FrameWorld>::source(rig.host.world());
        let use_endpoint = thrum_render::extract::SourceTick { tick: endpoint.tick + 1, ..endpoint };
        mailbox.post(endpoint, vec![BodyQuery {
            id: 1,
            generation: 1,
            points: [0.0, 0.2].map(|radius| QueryPoint {
                position: [2.75, 3.25], radius, use_tick: use_endpoint.tick,
            }).to_vec(),
        }]);
        rig.host.ask_tick_stage().expect("submit body query");
        rig.device.poll(wgpu::PollType::wait_indefinitely()).expect("query completion");
        let batch = mailbox.drain(use_endpoint, step).pop().expect("query answer");
        assert_eq!(batch.points.len(), 2);
        (batch.points, triangles)
    };
    for cutoff in [Some(0.30), None] {
        let (full, dense) = sample(cutoff, 1);
        let (held, reduced) = sample(cutoff, 2);
        assert!(reduced < dense);
        for (a, b) in full.into_iter().zip(held) {
            assert_eq!(a.index, b.index);
            assert_eq!(a.point.position, b.point.position);
            assert_eq!(a.point.radius, b.point.radius);
            assert_eq!(a.point.use_tick, b.point.use_tick);
            assert_eq!(a.surface, b.surface);
            assert_eq!(a.sources, b.sources);
            assert_eq!(a.supported, b.supported);
            assert_eq!(a.wake_height, b.wake_height);
            assert_eq!(a.wave_heights, b.wave_heights);
            assert_eq!(a.bed, b.bed);
            assert_eq!(a.supported[3], cutoff.is_none());
        }
    }
}
}
