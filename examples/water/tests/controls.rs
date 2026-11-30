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

thrum_test_support::macos_gpu_test! {
fn high_lake_file_publishes_authored_shelter_and_wave_targets() {
    use std::time::Duration;
    use thrum_app::offscreen::Offscreen;
    use thrum_render::capabilities::DeviceProfile;
    use water_scene::island::{Wind, build_dive_controls};

    let Some(gpu) = thrum_test_support::open(
        "high lake live forcing",
        Some(wgpu::Backend::Metal),
        DeviceProfile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else { return };
    let (game, report) = build_dive_controls(Wind::Trade).expect("high-lake dive controls");
    let mut host = Offscreen::new(game, &gpu.device, &gpu.capabilities, &gpu.queue, [64, 36])
        .expect("portable Metal high lake");
    let expected_forcing = Wind::Strong.forcing();
    let expected_strong = thrum_sea_model::Spectrum::build(&expected_forcing).unwrap();
    let expected_shelter = thrum_water_model::shelter(&expected_forcing, 1000.0).unwrap();
    let powers = |spectrum: &thrum_sea_model::Spectrum| {
        let band = &spectrum.cascades[0];
        let step = std::f64::consts::TAU / band.length();
        [[65, -9], [68, 8], [58, 22]].map(|lattice| {
            let vector = lattice.map(|axis| (f64::from(axis) * step).to_bits());
            let component = band.components().iter()
                .find(|wave| wave.wave_vector.map(f64::to_bits) == vector)
                .expect("authored wave identity");
            0.5 * component.amplitude.powi(2)
        })
    };
    let inspect = |witness: &thrum_water::ForcingWitness, trade| {
        let gains = witness.target_gains(1).expect("lake target gains");
        let actual = powers(witness.publication.transition().target());
        if trade {
            for (value, authored) in actual.into_iter().zip([0.0060, 0.0042, 0.0031]) {
                assert!((value - authored).abs() < 1e-14);
            }
            let mut expected = expected_shelter;
            expected[1] = 1.0;
            assert_eq!(gains.map(f64::to_bits), expected.map(f64::to_bits));
        } else {
            assert_eq!(actual.map(f64::to_bits), powers(&expected_strong).map(f64::to_bits));
            assert_eq!(gains.map(f64::to_bits), expected_shelter.map(f64::to_bits));
        }
    };
    let mut observation = Duration::ZERO;
    host.step_at(observation).expect("high lake tick zero");
    let witness = report.lock().unwrap().submitted_forcing_witness.clone().expect("startup publication");
    assert_eq!(witness.publication.revision(), 0);
    inspect(&witness, true);
    let mut revision = 0;
    for (name, trade) in [("strong", false), ("trade", true)] {
        host.parameters(&format!(r#"{{"wind.speed":13,"wind.preset":"{name}","sea.stage":0.25,"lake.stage":2.7}}"#))
            .expect("accepted parameter file");
        let witness = thrum_test_support::wait::until(name, Duration::from_secs(6), || {
            observation += Duration::from_nanos(16_666_667);
            host.step_at(observation).expect("submit the fixed tick");
            report.lock().unwrap().submitted_forcing_witness.clone()
                .filter(|witness| witness.publication.revision() > revision)
        });
        revision = witness.publication.revision();
        inspect(&witness, trade);
    }
}
}
