//! The water panel's typed model through the ordinary portable Metal host.

thrum_test_support::macos_gpu_test! {
fn open_sea_parameter_batch_changes_the_submitted_forcing_revision() {
    use std::time::{Duration, Instant};
    use thrum_app::offscreen::Offscreen;
    use thrum_render::capabilities::DeviceProfile;
    use water_scene::{build_optics_sea, island::Wind};
    use thrum_sea_model::Spectrum;

    let Some(gpu) = thrum_test_support::open(
        "open sea live forcing",
        Some(wgpu::Backend::Metal),
        DeviceProfile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else { return };
    let (game, report) = build_optics_sea(Wind::Calm, false, true).expect("calm open sea");
    let mut host = Offscreen::new(game, &gpu.device, &gpu.capabilities, &gpu.queue, [64, 36])
        .expect("portable Metal water");
    host.step_at(Duration::ZERO).expect("first submitted view");
    assert_eq!(report.lock().unwrap().submitted_forcing.map(|value| value.0), Some(0));

    host.parameters(r#"{"wind.preset":"strong","sea.stage":0.5,"sky.solar_time":12}"#)
        .expect("valid multi-key file");
    let speed = host.controls().lookup("wind.speed").unwrap();
    assert!(matches!(host.controls().value(speed), thrum_app::sky::Value::Number(value)
        if value.to_bits() == 13.0_f32.to_bits()));
    let limit = Instant::now() + Duration::from_secs(5);
    let mut observation = Duration::ZERO;
    let actual = loop {
        observation += Duration::from_nanos(16_666_667);
        host.step_at(observation).expect("submit the fixed tick");
        if let Some((revision, target)) = report.lock().unwrap().submitted_forcing && revision > 0 {
            break target;
        }
        assert!(Instant::now() < limit, "the worker's prepared target must make it into a submitted view");
        std::thread::yield_now();
    };
    let expected = Spectrum::build(&Wind::Strong.forcing()).unwrap().band_variances();
    assert_eq!(actual.map(f64::to_bits), expected.map(f64::to_bits));
}
}
