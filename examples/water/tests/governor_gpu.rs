//! Exercise the real frame-boundary governor on Metal, with a reproducible load input.
#[cfg(target_os = "macos")]
use crate::support;

thrum_test_support::macos_gpu_test! {
fn water_governor_steps_down_and_recovers_without_changing_queries() {
    use std::{sync::Arc, time::Duration};
    use thrum_app::sky::{Camera, ContentStatus, Controls, Look, SkyGame};
    use thrum_render::{
        capabilities::Recipe,
        contribution::QualityInvalidation,
        governor::{ChangeReason, DisplayRecord, GivesWay, Order, ThermalState},
        runtime::FrameWorld,
        synthetic::{Reconstruction, RenderScale},
    };
    use thrum_water::{Water, query::{BodyQuery, QueryLimits, QueryPoint}};
    use thrum_water_model::{OpenSky, RainBands, RainBandsProfile, RateHistory};

    let Some(gpu) = thrum_test_support::gpu("water governor", Some(wgpu::Backend::Metal)) else {
        return;
    };
    let (device, queue, caps) = support::device(&gpu);
    let caps = caps.with_recipe_override("apple-tile").expect("Apple recipe");
    let run = |governed| {
        let spectrum = thrum_sea_model::Spectrum::build(&water_scene::forcing()).expect("waves");
        let mut profile = water_scene::profile(&spectrum);
        profile.smallest_force_wavelength_m = Some(0.30);
        profile.optics = Some(thrum_water::Optics::default());
        profile.scene_mirror = true;
        profile.underwater = true;
        profile.caustics = true;
        profile.shafts = true;
        profile.query = Some(QueryLimits { points: 2, max_age: 4 });
        let step = Duration::from_secs_f64(1.0 / 60.0);
        let (_, map) = water_scene::water().expect("sea map");
        let mut history = RateHistory::dry(step.as_secs_f64(), 180, 240);
        history.rates.fill(50.0 / 3600.0);
        let rain = RainBands::new(
            RainBandsProfile::default(),
            Arc::new(thrum_rain_model::RingProfile::default().table()),
            history,
            Arc::new(OpenSky),
        ).expect("rain schedule");
        map.lock().expect("sea map").set_rain(Some(rain));
        let mut water = Water::mapped(map, spectrum, profile).expect("wet sea contribution");
        water.enable_foam([8.0, 0.0]).expect("foam");
        let mailbox = water.query_mailbox().expect("query");
        let report = water.report();
        let mut game = SkyGame::new(
            Controls::new(),
            Camera::look_at([0.0, 8.0, 0.0], [4.0, 0.0, -20.0], 65.0),
            |_, _| {},
        ).with_look(Look::reference())
        .with_tick_duration(step)
        .expect("clock")
        .with_sun_path(water.sun_path_provider())
        .with_recipe_temporal_sampling()
        .with_contribution(Box::new(water), || ContentStatus::Drawn(1));
        if governed {
            game = game.with_apple_quality_governor();
        }
        let mut rig = support::Fixture::prepare(
            (device.clone(), queue.clone(), caps.clone()), [64, 36], game, report,
        );
        assert_eq!(rig.caps.recipe(), Ok(Recipe::AppleTile));
        assert_eq!(rig.host.reconstruction(), Reconstruction::MetalFx);
        rig.host.set_render_scale(RenderScale::STEPS[4]).expect("lowest scale");
        let interval = Duration::from_secs_f64(1.0 / 120.0);
        let display = DisplayRecord { interval, thermal: ThermalState::Nominal };
        if governed {
            assert!(rig.host.governor_frame().is_some(), "Apple launch enabled the governor");
            // The water and its mirrors alone give way, so that each step is its own.
            let water = Order::new(&[GivesWay::Water, GivesWay::Reflections]);
            assert!(rig.host.govern(display, water));
        }
        rig.frame_without_timings(0.0);
        let controls = rig.host.quality_knobs().into_iter()
            .filter(|knob| knob.name.starts_with("water.") && knob.governor_steps.is_some())
            .collect::<Vec<_>>();
        assert_eq!(controls.len(), 15);
        assert!(rig.report.lock().expect("water report").rain_drops
            .expect("rain admitted").into_iter().all(|count| count > 0));
        for knob in &controls {
            let [normal, _, low] = knob.governor_steps.expect("governed budget");
            assert_eq!(normal, knob.value);
            assert_ne!(low, normal, "{}", knob.name);
        }
        let pipelines = rig.host.pipeline_creation_count().expect("pipeline counters");
        let mut answers = Vec::new();
        let mesh = "water.surface_mesh_density";
        let check_water_history = |rig: &support::Fixture, valid| {
            let report = rig.report.lock().expect("submitted water report");
            assert_eq!(report.submitted_surface_history_valid, Some(valid));
            report.submitted_surface_indices.expect("submitted mesh indices")
        };
        let mut previous = rig.frame_without_timings(0.01);
        let dense = check_water_history(&rig, true);
        let mut opportunity = 0;
        for (frame, (time, tier, reason)) in [
            (0.05, 1, ChangeReason::Thermal),
            (0.10, 2, ChangeReason::Thermal),
            (1.20, 1, ChangeReason::Recovery),
            (2.30, 0, ChangeReason::Recovery),
        ].into_iter().enumerate() {
            if governed {
                // Heat takes the steps and controlled headroom gives them back. Neither is a
                // draw. Submit only at each transition to keep the real-device test small.
                let thermal = [ThermalState::Nominal, ThermalState::Fair, ThermalState::Serious][tier];
                rig.host.governor_display(DisplayRecord { thermal, ..display }, false);
                for _ in 0..if frame < 2 { 0 } else { 14 } {
                    opportunity += 1;
                    rig.host.governor_present_called();
                    rig.host.governor_display_tick(Duration::from_secs_f64(time), opportunity);
                    rig.host.governor_animation_frame(1_000 + opportunity, interval / 4, Duration::ZERO, None);
                }
            }
            let sample = rig.frame_without_timings(time);
            assert_eq!(sample.history_identity[1], previous.history_identity[0]);
            if let Some(state) = rig.host.governor_frame() {
                assert_eq!(usize::from(state.state.tier), tier);
                assert_eq!(state.state.reason, reason);
                for knob in &controls {
                    if let Some(steps) = knob.governor_steps {
                        let live = state.knobs.iter().find(|live| live.name == knob.name)
                            .expect("knob listed in committed governor receipt");
                        assert_eq!(live.value, steps[tier], "{}", knob.name);
                        assert_eq!(live.invalidation, knob.invalidation);
                        if live.name == mesh {
                            assert_eq!(live.invalidation, QualityInvalidation::EffectHistory);
                        }
                    }
                }
            }
            let indices = check_water_history(&rig, !governed);
            if governed && tier > 0 {
                assert!(indices < dense, "reduced mesh must submit fewer indices");
            } else {
                assert_eq!(indices, dense);
            }
            previous = rig.frame_without_timings(time + 0.001);
            assert_eq!(previous.history_identity[1], sample.history_identity[0]);
            check_water_history(&rig, true);
            if [1, 3].contains(&frame) {
                let endpoint = rig.host.world().source();
                let next = rig.endpoint(endpoint.tick + 1);
                mailbox.post(endpoint, vec![BodyQuery {
                    id: 1,
                    generation: 1,
                    points: [0.0, 0.20].map(|radius| QueryPoint {
                        position: [1.0, 1.0], radius, use_tick: next.tick,
                    }).to_vec(),
                }]);
                rig.host.ask_tick_stage().expect("post query");
                rig.device.poll(wgpu::PollType::wait_indefinitely()).expect("read query");
                answers.push(mailbox.drain(next, step).pop().expect("answer").points);
            }
        }
        if !governed {
            // Isolate mesh invalidation from cache reach changes.
            for (time, value) in [(2.32, 1), (2.36, 2)] {
                rig.host.set_quality_knob(mesh, value).expect("stage mesh density alone");
                let transition = rig.frame_without_timings(time);
                assert_eq!(transition.history_identity[1], previous.history_identity[0]);
                assert_eq!(check_water_history(&rig, false) == dense, value == 2);
                previous = rig.frame_without_timings(time + 0.01);
                assert_eq!(previous.history_identity[1], transition.history_identity[0]);
                check_water_history(&rig, true);
            }
        }
        assert_eq!(rig.host.pipeline_creation_count(), Some(pipelines));
        answers
    };
    for (governed, control) in run(true).into_iter().zip(run(false)) {
        assert_eq!(governed.len(), 2);
        for (a, b) in governed.into_iter().zip(control) {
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
        }
    }
}
}
