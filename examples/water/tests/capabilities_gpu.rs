//! Capability opt-outs through portable Metal's prepared and submitted frame.
#[cfg(target_os = "macos")]
mod support;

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
        image.rgba.to_vec()
    };
    let waves = render(false);
    let full = render(true);
    let delta = waves.iter().zip(&full).map(|(&a, &b)| a.abs_diff(b)).max().unwrap();
    assert!(delta <= 1, "maximum submitted 8-bit channel difference was {delta}");
}
}
