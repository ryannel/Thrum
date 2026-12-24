//! Capability opt-outs through portable Metal's prepared and submitted frame.
#[cfg(target_os = "macos")]
use crate::support;

thrum_test_support::macos_gpu_test! {
fn see_through_water_gathers_a_submerged_panel_without_reflections() {
    use support::optics::{Panel, Rig, camera, sun, water_configured};
    use thrum_water::{Optics, OpticsPaths, Profile};

    let Some(gpu) = thrum_test_support::gpu("see-through optics", Some(wgpu::Backend::Metal)) else { return };
    let view = camera([0.0, 3.0, -3.0], [0.0, -0.3, 1.0], 0.7, 1.0 / 1024.0);
    let panel = Panel { centre: [0.0, -0.32, 1.0], half_size: [0.6, 0.05, 0.6], radiant: true };
    let render = |enabled| {
        let mut rig = Rig::new(&gpu, &view, sun(2.0, 0.0), &[panel], None);
        let options = Optics { paths: OpticsPaths { see_through: enabled, ..OpticsPaths::default() }, ..Optics::default() };
        let water = water_configured(Some((-0.75, [-8.0, -8.0], 32.0)), Profile {
            optics: Some(options), ..Profile::default()
        });
        rig.host.set_scene_contribution(Box::new(water)).expect("optics profile");
        rig.host.set_timing_requested(true);
        let (sample, _, colour) = rig.scene_colour_with_sample();
        let timings = sample.gpu_pass_ns.expect("Metal pass receipt");
        assert_eq!(timings.passes().iter().any(|pass| pass.name.contains("water gather")), enabled);
        colour
    };
    let opaque = render(false);
    let transparent = render(true);
    assert!(transparent.iter().zip(&opaque).any(|(a, b)| a[0] > b[0] + 0.05));
}
}

// A rising wave puts the horizon in the middle of the water. A bright panel
// behind it lets us follow the end of the gathered path without tone mapping.
thrum_test_support::macos_gpu_test! {
fn a_submerged_panel_fades_smoothly_to_the_horizon() {
    use support::optics::{Panel, Rig, attach, camera, sun, water_with_spectrum};
    use thrum_sea_model::{Cascade, Component, Spectrum};
    use thrum_water::{Optics, OpticsPaths, Profile};

    let Some(gpu) = thrum_test_support::gpu("grazing transmission", Some(wgpu::Backend::Metal)) else { return };
    let view = camera([0., 0.1, 0.], [0., 0.1, 5.], 0.7, 1. / 16384.);
    let panel = Panel {
        centre: [0., 0., 4.],
        half_size: [2., 1., 0.05],
        radiant: true,
    };
    let spectrum = Spectrum {
        long: vec![Component {
            wave_vector: [0., 0.3],
            amplitude: 1.0,
            phase: -std::f64::consts::FRAC_PI_2,
        }],
        cascades: [160., 37., 9.].map(|l| Cascade::new(l, &[]).expect("empty band")),
        tail_slope_variance: 0.,
    };
    let optics = Optics {
        paths: OpticsPaths {
            see_through: true,
            ..OpticsPaths::default()
        },
        ..Optics::default()
    };
    let water = water_with_spectrum(
        Some((-4., [-32.; 2], 64.)),
        Profile {
            optics: Some(optics),
            ..Profile::default()
        },
        spectrum,
    );
    let mut rig = Rig::with_extent(&gpu, &view, sun(7., 0.000_01), &[panel], None, [257, 145]);
    attach(&mut rig, water);
    let (_, pixels) = rig.scene_colour();
    let column = (66..=94)
        .map(|row| pixels[row * 257 + 128][0])
        .collect::<Vec<_>>();
    let step = column
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0., f32::max);
    let gain = column[28] - column[0];
    assert!(gain > 0.1, "lost the submerged panel, gain {gain}");
    assert!(
        step < gain * 0.20,
        "horizon step {step} of panel gain {gain}"
    );
}
}

thrum_test_support::macos_gpu_test! {
fn an_omitted_wave_field_leaves_the_map_and_body_query_running() {
    use std::time::Duration;
    use support::optics::{Rig, camera, sun, water_with_spectrum};
    use thrum_app::sky::StillWorld;
    use thrum_render::{extract::SourceTick, runtime::FrameWorld};
    use thrum_water::{Optics, OpticsPaths, Profile, interaction, query::{BodyQuery, QueryLimits, QueryPoint}};

    let Some(gpu) = thrum_test_support::gpu("wave-free water", Some(wgpu::Backend::Metal)) else { return };
    let spectrum = thrum_sea_model::Spectrum::build(&water_scene::forcing()).expect("active input spectrum");
    let view = camera([0.0, 4.0, -4.0], [0.0, 0.0, 4.0], 0.7, 1.0/1024.0);
    let mut rig = Rig::new(&gpu, &view, sun(1.0, 0.0), &[], None);
    let step = Duration::from_secs_f64(1.0 / 60.0);
    *rig.host.world_mut() = StillWorld::with_tick_duration(step).expect("fixture clock");
    let validation = rig.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let profile = Profile {
        omit_waves: true,
        optics: Some(Optics { paths: OpticsPaths::default(), ..Optics::default() }),
        query: Some(QueryLimits { points: 1, max_age: 3 }),
        interaction: Some(interaction::Limits::default()),
        ..Profile::default()
    };
    let mut water = water_with_spectrum(Some((-2.0, [-4.0, -4.0], 8.0)), profile, spectrum);
    water.enable_foam([0.0, 0.0]).expect("independent whitewater");
    let report = water.report();
    let mailbox = water.query_mailbox().expect("query capability");
    rig.host.set_scene_contribution(Box::new(water)).expect("still water preparation");
    let graph = rig.host.scene_graph().expect("still water graph");
    assert!(graph.pass_names().all(|pass| !pass.starts_with("sea ") && !pass.contains("water gather")));

    for _ in 0..3 {
        rig.frame();
    }
    {
        let report = report.lock().expect("submitted water");
        assert!(report.submitted_wind_bands.is_none() && report.submitted_long_cache.is_none());
        assert!(report.resources.iter().all(|(name, _)| !name.starts_with("sea ") && !name.contains("gather")));
        assert!(report.foam.is_some() && report.interaction.is_some());
    }
    let endpoint = rig.host.world().source();
    let use_endpoint = SourceTick { tick: endpoint.tick + 1, ..endpoint };
    mailbox.post(endpoint, vec![BodyQuery {
        id: 1,
        generation: 1,
        points: vec![QueryPoint { position: [0.0, 0.0], radius: 0.0, use_tick: use_endpoint.tick }],
    }]);
    rig.host.ask_tick_stage().expect("still column query");
    rig.device.poll(wgpu::PollType::wait_indefinitely()).expect("query readback");
    let body = mailbox.drain(use_endpoint, step).pop().expect("still column answer");
    let answer = body.points[0];
    assert!(answer.surface.wet);
    assert_eq!(answer.surface.sample.height.to_bits(), 0.0_f64.to_bits());
    assert_eq!(answer.surface.depth.to_bits(), 2.0_f64.to_bits());
    assert!(!answer.supported[..4].iter().any(|&supported| supported));
    if let Some(error) = pollster::block_on(validation.pop()) {
        panic!("wave-free work must validate without wave bindings: {error}");
    }
}
}

thrum_test_support::macos_gpu_test! {
fn wave_only_and_full_open_sea_have_the_same_submitted_colour() {
    use std::time::Duration;
    use support::optics::{EXTENT, Rig, camera, sun, water_with_spectrum};
    use thrum_render::{runtime::CaptureLimits, synthetic::CaptureSource};
    use thrum_water::{Optics, interaction, query::QueryLimits};

    let Some(gpu) = thrum_test_support::gpu("paired open sea capabilities", Some(wgpu::Backend::Metal)) else { return };
    let spectrum = thrum_sea_model::Spectrum::build(&water_scene::forcing()).expect("example spectrum");
    let view = camera([-7.0, 3.0, -6.0], [4.0, 0.0, -3.0], 0.8, 1.0/1024.0);
    let render = |full| {
        let mut profile = water_scene::profile(&spectrum);
        if full {
            profile.query = Some(QueryLimits { points: 2, max_age: 3 });
            profile.interaction = Some(interaction::Limits::default());
            profile.optics = Some(Optics::default());
            profile.caustics = true;
            profile.shafts = true;
            profile.underwater = true;
        }
        let water = water_with_spectrum(None, profile, spectrum.clone());
        let report = water.report();
        let mut rig = Rig::with_scene(
            support::device(&gpu.fresh_adapter()), &view, sun(1.0, 0.0), &[], None, EXTENT,
            |scene| scene.sun_path = water.sun_path_provider(),
        );
        rig.host.set_scene_contribution(Box::new(water)).expect("prepared open sea");
        let graph = rig.host.scene_graph().expect("prepared graph");
        assert_eq!(graph.pass_names().any(|name| name.contains("gather")), full);
        {
            let report = report.lock().expect("resources");
            let allocated = |name| report.resources.iter().any(|(key, _)| key == name);
            assert_eq!(allocated("water gather regions"), full);
            assert_eq!(allocated("water caustic field"), full);
            assert_eq!(allocated("underwater Sun shafts"), full);
        }
        rig.host.enable_submitted_capture_from(1, CaptureLimits::default(), CaptureSource::Sdr)
            .expect("submitted 8-bit tap");
        let frame = rig.frame();
        let image = thrum_test_support::wait::until("paired open sea output", Duration::from_secs(30), || {
            rig.device.poll(wgpu::PollType::Poll).expect("device");
            rig.host.try_submitted_image().expect("readback")
        });
        assert_eq!(frame.submission_order, image.sample.submission_order);
        assert_eq!(image.rgba.len(), EXTENT[0] as usize * EXTENT[1] as usize * 4);
        image.rgba
    };
    let waves = render(false);
    let full = render(true);
    let delta = waves.iter().zip(&full).map(|(&a, &b)| a.abs_diff(b)).max().unwrap();
    assert!(delta <= 1, "maximum submitted 8-bit channel difference was {delta}");
}
}

thrum_test_support::macos_gpu_test! {
fn a_breaking_sea_draws_the_same_shore_with_a_depth_draw_first() {
    use support::Fixture;
    use water_scene::clouds::passage::Passage;

    let Some(gpu) = thrum_test_support::gpu("breaking sea recipes", Some(wgpu::Backend::Metal)) else { return };
    // Hold reconstruction fixed. Only the Apple tile recipe should
    // submit the extra depth draw for each range on this shore.
    let take = "squall.at500.walk"
        .parse::<Passage>()
        .expect("coastal walk");
    let (device, queue, caps) = support::device(&gpu.fresh_adapter());
    let [single, replay] = ["portable", "apple-tile"].map(|recipe| {
        let scene = take.build(true).expect("coast");
        let mut rig = Fixture::prepare(
            (
                device.clone(),
                queue.clone(),
                caps.clone().with_recipe_override(recipe).expect("recipe"),
            ),
            [256, 144],
            scene.game.with_temporal_sampling(false),
            scene.report,
        );
        [0., 1. / 60., 3. / 60., 5. / 60.].map(|time| {
            rig.frame_without_timings(time);
            let report = rig.report.lock().expect("submitted sea");
            let colour = report.drawn_surface_indices.expect("shaded indices");
            assert!(colour > 0);
            let depth = if recipe == "apple-tile" { colour } else { 0 };
            assert_eq!(report.drawn_depth_indices, Some(depth));
            drop(report);
            rig.image()
        })
    });
    for (a, b) in single.iter().zip(&replay) {
        assert_eq!(a.len(), 256 * 144 * 4);
        assert_eq!(a.len(), b.len());
        // Invariant vertex math may round a crest to the other side
        // of a pixel. Bound aggregate error and count strong changes
        // separately so a thin broken contact cannot hide in the mean.
        let mut sum = 0;
        let mut large = 0;
        for (&x, &y) in a.iter().zip(b) {
            let error = x.abs_diff(y);
            sum += usize::from(error);
            large += usize::from(error >= 16);
        }
        assert!(
            sum * 100 < a.len() && large * 8192 < a.len(),
            "shore changed by {sum} levels across channels, {large} by at least 16"
        );
    }
}
}
