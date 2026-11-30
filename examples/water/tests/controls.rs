//! The water panel's typed model through the ordinary portable Metal host.

thrum_test_support::macos_gpu_test! {
fn open_sea_parameter_batch_changes_the_submitted_forcing_revision() {
    use std::time::Duration;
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
    let mut observation = Duration::ZERO;
    let mut revision = 0;
    for (name, wind) in [
        ("strong", Wind::Strong),
        ("gale", Wind::Gale),
        ("breeze", Wind::Breeze),
        ("trade", Wind::Trade),
        ("calm", Wind::Calm),
    ] {
        if wind != Wind::Strong {
            host.parameters(&format!(r#"{{"wind.preset":"{name}"}}"#))
                .expect("named preset file");
        }
        let (next, actual) = thrum_test_support::wait::until(
            name,
            Duration::from_secs(5),
            || {
                observation += Duration::from_nanos(16_666_667);
                host.step_at(observation).expect("submit the fixed tick");
                report.lock().unwrap().submitted_forcing
                    .filter(|(candidate, _)| *candidate > revision)
            }
        );
        revision = next;
        let expected = Spectrum::build(&wind.forcing()).unwrap().band_variances();
        assert_eq!(actual.map(f64::to_bits), expected.map(f64::to_bits), "{name}");
    }
}
}
