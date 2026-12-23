//! Portable Metal proof for the water runtime quality controls.

use thrum_render::contribution::QualityInvalidation::{Age, EffectHistory, None as NoHistory};

#[cfg(target_os = "macos")]
use crate::support;

/// Display cadences and the reduced mesh leave every body answer as it was. A helper of the
/// preset change case, which runs it on the same portable device profile. Another profile would
/// compile every shader a second time, close to a minute on a loaded Mac.
#[cfg(target_os = "macos")]
fn display_cadence_preserves_all_body_answers(gpu: &thrum_test_support::Gpu) {
    use std::time::Duration;
    use support::optics::{EXTENT, Rig, camera, sun, water_with_spectrum};
    use thrum_app::sky::StillWorld;
    use thrum_render::runtime::FrameWorld;
    use thrum_water::query::{BodyQuery, QueryLimits, QueryPoint};

    let spectrum =
        thrum_sea_model::Spectrum::build(&water_scene::forcing()).expect("example spectrum");
    assert!(spectrum.cascades[2].variance() > 0.0);
    let view = camera([0.0, 8.0, 0.0], [0.0, 0.0, 20.0], 0.7, 1.0 / 1024.0);
    let sample = |cutoff, cadence| {
        let mut profile = water_scene::profile(&spectrum);
        profile.smallest_force_wavelength_m = cutoff;
        profile.query = Some(QueryLimits {
            points: 2,
            max_age: 4,
        });
        profile.optics = Some(thrum_water::Optics::default());
        profile.underwater = true;
        profile.caustics = true;
        profile.shafts = true;
        let mut water =
            water_with_spectrum(Some((-80.0, [-2.0, -2.0], 4.0)), profile, spectrum.clone())
                .with_crest_wind([8.0, 0.0]);
        water.enable_foam([8.0, 0.0]).expect("mapped foam");
        // The profile the preset runs opened, so their compiled shaders serve these scenes too.
        let (device, queue) = gpu.device(
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction::default(),
        );
        let caps =
            thrum_render::capabilities::DeviceCapabilities::capture(&gpu.adapter, &device, 1);
        let mut rig = Rig::with_scene(
            (device, queue, caps),
            &view,
            sun(2.0, 0.0),
            &[],
            None,
            EXTENT,
            |scene| scene.sun_path = water.sun_path_provider(),
        );
        let step = Duration::from_secs_f64(1.0 / 60.0);
        *rig.host.world_mut() = StillWorld::with_tick_duration(step).expect("world clock");
        let report = water.report();
        let mailbox = water.query_mailbox().expect("body query enabled");
        rig.host
            .set_scene_contribution(Box::new(water))
            .expect("prepared water");
        let pipelines = rig
            .host
            .pipeline_creation_count()
            .expect("creation counters");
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
            let knob = rig
                .host
                .quality_knobs()
                .into_iter()
                .find(|knob| knob.name == name)
                .expect(name);
            assert_eq!(knob.invalidation, invalidation, "{name}");
            let value = if cadence == 1 {
                *knob.range.end()
            } else {
                *knob.range.start()
            };
            rig.host.set_quality_knob(name, value).expect(name);
        }
        for name in ["water.visual_cascade_cadence", "water.field_cache_cadence"] {
            let knob = rig
                .host
                .quality_knobs()
                .into_iter()
                .find(|knob| knob.name == name)
                .expect("listed knob");
            assert_eq!(knob.range, 1..=2);
            assert_eq!(knob.invalidation, EffectHistory);
            rig.host
                .set_quality_knob(name, cadence)
                .expect("stage cadence");
        }
        let mesh = "water.surface_mesh_density";
        let knob = rig
            .host
            .quality_knobs()
            .into_iter()
            .find(|knob| knob.name == mesh)
            .expect("listed mesh density");
        assert_eq!(knob.range, 1..=2);
        assert_eq!(knob.invalidation, EffectHistory);
        rig.host
            .set_quality_knob(mesh, 3 - cadence)
            .expect("stage mesh density");
        for _ in 0..4 {
            rig.frame();
        }
        let committed = rig.host.quality_knobs();
        for (name, _) in settings {
            let knob = committed.iter().find(|knob| knob.name == name).expect(name);
            let value = if cadence == 1 {
                *knob.range.end()
            } else {
                *knob.range.start()
            };
            assert_eq!(knob.value, value, "{name}");
        }
        let report = report.lock().expect("submitted work");
        assert_eq!(
            report.submitted_wind_bands,
            Some([true, true, cutoff.is_none() || cadence == 1])
        );
        assert_eq!(report.submitted_long_cache, Some(cadence == 1));
        let triangles = report.submitted_surface_indices.expect("submitted mesh") / 3;
        assert_eq!(rig.host.pipeline_creation_count(), Some(pipelines));
        drop(report);

        let endpoint = <StillWorld as FrameWorld>::source(rig.host.world());
        let use_endpoint = thrum_render::extract::SourceTick {
            tick: endpoint.tick + 1,
            ..endpoint
        };
        mailbox.post(
            endpoint,
            vec![BodyQuery {
                id: 1,
                generation: 1,
                points: [0.0, 0.2]
                    .map(|radius| QueryPoint {
                        position: [2.75, 3.25],
                        radius,
                        use_tick: use_endpoint.tick,
                    })
                    .to_vec(),
            }],
        );
        rig.host.ask_tick_stage().expect("submit body query");
        rig.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("query completion");
        let batch = mailbox
            .drain(use_endpoint, step)
            .pop()
            .expect("query answer");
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

thrum_test_support::macos_gpu_test! {
fn gale_body_answers_match_checkpoint() {
    use serde_json::json;
    use std::time::Duration;
    use support::optics::{Rig, camera, sun, water_with_spectrum};
    use thrum_app::sky::StillWorld;
    use thrum_render::runtime::FrameWorld;
    use thrum_water::query::{BodyQuery, QueryLimits, QueryPoint};

    let Some(gpu) = thrum_test_support::gpu("Gale body answers", Some(wgpu::Backend::Metal)) else {
        return;
    };
    let (device, queue) = gpu.device(
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    );
    let caps = thrum_render::capabilities::DeviceCapabilities::capture(&gpu.adapter, &device, 1);
    let forcing = water_scene::island::Wind::Gale.forcing();
    let spectrum = thrum_sea_model::Spectrum::build(&forcing).expect("Gale spectrum");
    let mut profile = water_scene::profile(&spectrum);
    profile.smallest_force_wavelength_m = Some(0.30);
    profile.query = Some(QueryLimits { points: 2, max_age: 4 });
    let mut water = water_with_spectrum(Some((-1000.0, [-1.0; 2], 2.0)), profile, spectrum).with_crest_wind([19.0, 0.0]);
    water.enable_foam([19.0, 0.0]).expect("Gale foam");
    let eye = water_scene::camera_position(10.0, 90.0);
    let view = camera(eye, [eye[0] + 100.0, -55.0, eye[2]], 75.0_f32.to_radians(), 1.0 / 1024.0);
    let mut rig = Rig::with_device((device, queue, caps), &view, sun(60.0, 0.0), &[], None, [64, 36]);
    let step = Duration::from_secs_f64(1.0 / 60.0);
    *rig.host.world_mut() = StillWorld::with_tick_duration(step).expect("60 Hz clock");
    let report = water.report();
    let mailbox = water.query_mailbox().expect("query mailbox");
    rig.host.set_scene_contribution(Box::new(water)).expect("prepare Gale water");
    rig.host.set_timing_requested(false);
    // Keep foam work at the minimum supported size and keep all wave
    // bands and the submitted draw sequence from the retained probe.
    let foam_size = rig.host.quality_knobs().into_iter()
        .find(|knob| knob.name == "water.foam_level_size").expect("foam quality control");
    rig.host.set_quality_knob(&foam_size.name, *foam_size.range.start()).expect("small foam window");

    // Four successive submitted ticks at the retained breaking crest's presentation time.
    rig.frame_at(Duration::ZERO);
    let samples = [16.75_f64, 16.766_666_666_666_666, 16.783_333_333_333_335, 16.8]
        .map(|time| rig.frame_at(Duration::from_secs_f64(time)));
    let report = report.lock().expect("water submission");
    assert!(report.submitted_surface_indices.expect("Gale surface") > 0);
    assert!(report.foam.is_some(), "Gale whitewater submitted");
    drop(report);

    let endpoint = rig.host.world().source();
    let use_endpoint = thrum_render::extract::SourceTick { tick: endpoint.tick + 1, ..endpoint };
    mailbox.post(endpoint, vec![BodyQuery {
        id: 1,
        generation: 1,
        points: [0.0, 0.2].map(|radius| QueryPoint {
            position: [147.33, 32.02], radius, use_tick: use_endpoint.tick,
        }).to_vec(),
    }]);
    rig.host.ask_tick_stage().expect("submit query cut");
    rig.device.poll(wgpu::PollType::wait_indefinitely()).expect("query completion");
    let batch = mailbox.drain(use_endpoint, step).pop().expect("Gale mailbox result");
    assert!(!batch.held);
    assert_eq!(batch.points.len(), 2);

    // Keep every returned field, including infinite still depth, in exact float bits.
    let points: Vec<_> = batch.points.into_iter().map(|answer| {
        let surface = answer.surface;
        assert!(surface.wet);
        assert!(answer.supported[0]);
        json!({
            "index": answer.index,
            "position_bits": answer.point.position.map(f32::to_bits),
            "radius_bits": answer.point.radius.to_bits(),
            "use_tick": answer.point.use_tick,
            "body": surface.body,
            "wet": surface.wet,
            "depth_bits": surface.depth.to_bits(),
            "current_bits": surface.current.map(f64::to_bits),
            "height_bits": surface.sample.height.to_bits(),
            "slope_bits": surface.sample.slope.map(f64::to_bits),
            "velocity_bits": surface.sample.velocity.map(f64::to_bits),
            "height_dt_bits": surface.sample.height_dt.to_bits(),
            "sources_bits": answer.sources.map(|source| source.map(f64::to_bits)),
            "supported": answer.supported,
            "wake_height_bits": answer.wake_height.to_bits(),
            "wave_height_bits": answer.wave_heights.map(f32::to_bits),
            "bed_bits": answer.bed.map(f32::to_bits),
        })
    }).collect();
    let record = json!({
        "draw_ticks": samples.map(|sample| sample.tick),
        "replay_position_m": [147.33, 32.02],
        "points": points,
    });
    let expected: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/gale-body-checkpoint.json"))
            .expect("retained checkpoint answers");
    assert_eq!(record, expected["answer"]);
    eprintln!("GALE_BODY_RECEIPT {record}");
}
}

thrum_test_support::macos_gpu_test! {
fn preset_change_keeps_query_answers_and_wake() {
    // WP36.2: in a Gale with the craft under way, the preset goes Ultra, Low, Ultra while the
    // water runs. Query answers equal a run held at High, the wake survives each change, and
    // the submission after each change's reset reports valid history again.
    use std::time::Duration;
    use support::optics::{Rig, camera, sun, water_with_spectrum};
    use thrum_app::sky::StillWorld;
    use thrum_render::runtime::FrameWorld;
    use thrum_water::interaction::{BodyPressure, Limits};
    use thrum_water::quality::{Preset, Selection};
    use thrum_water::query::{BodyQuery, QueryLimits, QueryPoint};
    const STEP: Duration = Duration::from_nanos(16_666_667);
    const SPEED: f64 = 12.0;
    // At 12 m/s the craft has crossed the furthest query point (6 m astern)
    // after 30 ticks. Sample on the first compatible frame after each change,
    // before a new wake could reach that point, then again after 16 ticks.
    const LOW_AT: u64 = 32;
    const ULTRA_AT: u64 = 48;
    const CHECKPOINTS: [u64; 3] = [LOW_AT + 1, ULTRA_AT + 1, ULTRA_AT + 16];

    let Some(gpu) = thrum_test_support::gpu("water preset change", Some(wgpu::Backend::Metal)) else {
        return;
    };
    let forcing = water_scene::island::Wind::Gale.forcing();
    let spectrum = thrum_sea_model::Spectrum::build(&forcing).expect("Gale spectrum");
    let run = |change: bool| {
        let (device, queue) = gpu.device(
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction::default(),
        );
        let caps = thrum_render::capabilities::DeviceCapabilities::capture(&gpu.adapter, &device, 1);
        let mut profile = water_scene::profile(&spectrum);
        profile.smallest_force_wavelength_m = Some(0.30);
        profile.query = Some(QueryLimits { points: 8, max_age: 4 });
        profile.interaction = Some(Limits::default());
        profile.optics = Some(thrum_water::Optics::default());
        profile.underwater = true;
        profile.caustics = true;
        profile.shafts = true;
        let mut water = water_with_spectrum(Some((-60.0, [-400.0; 2], 800.0)), profile, spectrum.clone())
            .with_crest_wind([19.0, 0.0]);
        water.enable_foam([19.0, 0.0]).expect("Gale foam");
        let water = water.with_quality(if change { Preset::Ultra } else { Preset::High });
        let control = water.quality_control();
        let report = water.report();
        let queries = water.query_mailbox().expect("query mailbox");
        let wake = water.interaction_mailbox().expect("interaction mailbox");
        let view = camera([-20.0, 9.0, -14.0], [20.0, 0.0, 0.0], 1.0, 1.0 / 1024.0);
        let mut rig = Rig::with_scene((device, queue, caps), &view, sun(40.0, 0.0), &[], None, [96, 54],
            |scene| scene.sun_path = water.sun_path_provider());
        *rig.host.world_mut() = StillWorld::with_tick_duration(STEP).expect("60 Hz clock");
        rig.host.set_scene_contribution(Box::new(water)).expect("prepare Gale water");
        rig.host.set_timing_requested(false);
        let mut answers = Vec::new();
        let mut history = Vec::new();
        let mut resolved = Vec::new();
        for tick in 0..=CHECKPOINTS[2] {
            #[expect(clippy::cast_precision_loss, reason = "a short controlled run")]
            let x = SPEED * tick as f64 * STEP.as_secs_f64();
            wake.post_bodies(tick, Some(1), vec![BodyPressure {
                id: 1,
                place: [x, 0.0],
                heading: 0.0,
                footprint: [2.5, 0.9],
                force: 4.0e4,
            }]);
            if change && tick == LOW_AT {
                control.request(Preset::Low);
            }
            if change && tick == ULTRA_AT {
                control.request(Preset::Ultra);
            }
            rig.frame_at(STEP * u32::try_from(tick).expect("short run"));
            let submitted = report.lock().expect("water report");
            history.push(submitted.submitted_surface_history_valid);
            resolved.push(submitted.quality.as_ref().map(|quality| quality.runs));
            drop(submitted);
            if CHECKPOINTS.contains(&tick) {
                let endpoint = <StillWorld as FrameWorld>::source(rig.host.world());
                let use_endpoint = thrum_render::extract::SourceTick { tick: endpoint.tick + 1, ..endpoint };
                // Points in the wake behind the craft, beside it and ahead of it.
                #[expect(clippy::cast_possible_truncation, reason = "metre positions near the origin")]
                let points = [-6.0, -3.0, 0.0, 4.0].iter().flat_map(|&behind| {
                    [0.0, 3.0].map(|side| QueryPoint {
                        position: [(x + behind) as f32, side],
                        radius: 0.0,
                        use_tick: use_endpoint.tick,
                    })
                }).collect();
                queries.post(endpoint, vec![BodyQuery { id: 1, generation: 1, points }]);
                rig.host.ask_tick_stage().expect("submit body query");
                rig.device.poll(wgpu::PollType::wait_indefinitely()).expect("query completion");
                let batch = queries.drain(use_endpoint, STEP).pop().expect("query answer");
                assert!(!batch.held, "answer at tick {tick} is fresh");
                answers.push((tick, batch.points));
            }
        }
        assert!(rig.host.contribution_error().is_none(), "{:?}", rig.host.contribution_error());
        let foam = report.lock().expect("water report").foam.expect("foam report");
        (answers, history, resolved, foam.resets)
    };
    // Each run has its own device and mostly waits for Metal to compile shaders, so they wait together.
    let (
        (held, held_history, held_quality, held_resets),
        (changed, changed_history, changed_quality, changed_resets),
    ) = std::thread::scope(|scope| {
        let held = scope.spawn(|| run(false));
        let cadence = scope.spawn(|| display_cadence_preserves_all_body_answers(&gpu));
        let changed = run(true);
        cadence.join().expect("display cadence run");
        (held.join().expect("held run"), changed)
    });
    // A change of preset re-samples the foam stocks into the new level size; it never clears them.
    assert_eq!(changed_resets, held_resets, "foam resets with and without the changes");
    assert!(held_quality.iter().all(|runs| *runs == Some(Selection::from(Preset::High))));
    assert!(held_history[1..].iter().all(|valid| *valid == Some(true)), "{held_history:?}");
    let at = |tick: u64| usize::try_from(tick).expect("tick index");
    assert_eq!(changed_quality[at(LOW_AT) - 1], Some(Preset::Ultra.into()));
    assert_eq!(changed_quality[at(LOW_AT)], Some(Preset::Low.into()));
    assert_eq!(changed_quality[at(ULTRA_AT)], Some(Preset::Ultra.into()));
    for change in [LOW_AT, ULTRA_AT] {
        eprintln!(
            "PRESET_CHANGE tick {change}: history before {:?}, at {:?}, after {:?}",
            changed_history[at(change) - 1], changed_history[at(change)], changed_history[at(change) + 1]
        );
        assert_eq!(changed_history[at(change) - 1], Some(true));
        assert_eq!(changed_history[at(change)], Some(false), "the change resets history");
        assert_eq!(changed_history[at(change) + 1], Some(true), "the next submission is valid");
    }
    assert_eq!(held.len(), changed.len());
    for ((tick, a), (_, b)) in held.iter().zip(&changed) {
        assert_eq!(a.len(), b.len());
        let wake: f32 = b.iter().map(|answer| answer.wake_height.abs()).fold(0.0, f32::max);
        eprintln!("PRESET_CHANGE checkpoint {tick}: largest wake height {wake:.4} m");
        assert!(wake > 1.0e-3, "the wake is still in the interaction levels at tick {tick}");
        for (a, b) in a.iter().zip(b) {
            assert_eq!(a.index, b.index);
            assert_eq!(a.point.position, b.point.position);
            assert_eq!(a.point.use_tick, b.point.use_tick);
            assert_eq!(a.surface, b.surface, "tick {tick}");
            assert_eq!(a.sources, b.sources, "tick {tick}");
            assert_eq!(a.supported, b.supported, "tick {tick}");
            assert_eq!(a.wake_height.to_bits(), b.wake_height.to_bits(), "tick {tick}");
            assert_eq!(a.wave_heights.map(f32::to_bits), b.wave_heights.map(f32::to_bits), "tick {tick}");
            assert_eq!(a.bed, b.bed, "tick {tick}");
        }
    }
}
}
