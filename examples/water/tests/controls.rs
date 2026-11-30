//! The water panel's typed model through the ordinary portable Metal host.

thrum_test_support::macos_gpu_test! {
fn field_overlay_restores_the_same_submitted_water_when_disabled() {
    use std::time::Duration;
    use thrum_app::{offscreen::Offscreen, sky::{SkyGame, Value}};
    use thrum_render::capabilities::DeviceProfile;
    use water_scene::{build_optics_sea, island::Wind};

    let Some(gpu) = thrum_test_support::open(
        "water field overlay",
        Some(wgpu::Backend::Metal),
        DeviceProfile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else { return };
    let (game, _) = build_optics_sea(Wind::Trade, false, true).expect("trade sea");
    let mut host = Offscreen::new(game, &gpu.device, &gpu.capabilities, &gpu.queue, [64, 36])
        .expect("portable Metal overlay scene");
    for _ in 0..4 {
        host.step_at(Duration::ZERO).expect("warm held water frame");
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).expect("prepared water frame");
    }
    host.enable_capture(1).expect("submitted pixel tap");
    let shot = |host: &mut Offscreen<SkyGame>| {
        host.step_at(Duration::ZERO).expect("submit held water frame");
        thrum_test_support::wait::until("submitted overlay pixels", Duration::from_secs(10), || {
            gpu.device.poll(wgpu::PollType::Poll).expect("submitted overlay readback");
            host.image().expect("submitted overlay frame")
        })
    };
    let off = shot(&mut host);
    assert!(host.edit_control("water.overlay", Value::Text("height".into())).expect("height control"));
    let on = shot(&mut host);
    assert!(host.edit_control("water.overlay", Value::Text("off".into())).expect("off control"));
    let restored = shot(&mut host);
    assert_eq!(off.sample.tick, on.sample.tick);
    assert_eq!(off.sample.tick, restored.sample.tick);
    assert_ne!(off.rgba, on.rgba, "the field needs to reach native output");
    assert_eq!(off.rgba, restored.rgba, "disabled overlay must restore exact native output");
}
}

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
fn fixed_endpoints_admit_or_coalesce_the_same_high_lake_drag() {
    use std::time::Duration;
    use thrum_app::{offscreen::Offscreen, sky::SkyGame};
    use thrum_render::{capabilities::DeviceProfile, runtime::FrameWorld};
    use water_scene::island::{Wind, record_dive_preparation, replay_dive_controls};

    let Some(gpu) = thrum_test_support::open(
        "admitted high-lake drag",
        Some(wgpu::Backend::Metal),
        DeviceProfile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else { return };
    let advance = |host: &mut Offscreen<SkyGame>, tick| {
        let observation = Duration::from_nanos(16_666_667 * tick);
        thrum_test_support::wait::until("fixed high-lake endpoint", Duration::from_secs(10), || {
            host.step_at(observation).expect("high-lake fixed tick");
            (host.host().world().source().tick == tick).then_some(())
        });
    };
    let cases = [
        ([1, 1, 1], &[0_u64, 2, 4, 6][..]),
        ([5, 1, 1], &[0_u64, 6, 7][..]),
    ];
    let stations = |receipt: &water_scene::island::ForcingRecording| {
        receipt.station_samples().map(|(tick, sample)| (
            tick,
            sample.revision,
            sample.surface.sample.height.to_bits(),
            sample.gains.map(f64::to_bits),
            sample.level.to_bits(),
        )).collect::<Vec<_>>()
    };
    for (case, (delays, expected)) in cases.into_iter().enumerate() {
        let (game, _, capture) = record_dive_preparation(Wind::Calm, delays)
            .expect("prepared high-lake wind targets");
        let mut host = Offscreen::new(game, &gpu.device, &gpu.capabilities, &gpu.queue, [64, 36])
            .expect("portable Metal scheduled drag");
        for tick in 0..=11 {
            let file = match tick {
                1 => Some(r#"{"wind.preset":"breeze"}"#),
                3 => Some(r#"{"wind.preset":"strong"}"#),
                5 => Some(r#"{"wind.preset":"gale","lake.stage":2.7,"sea.stage":0.25}"#),
                _ => None,
            };
            if let Some(file) = file {
                host.parameters(file).expect("accepted live edit");
            }
            advance(&mut host, tick);
        }
        let receipt = capture.snapshot();
        let ticks: Vec<_> = receipt.revisions().map(|(tick, _)| tick).collect();
        assert_eq!(ticks, expected, "{receipt:?}");
        assert!(receipt.query_dispatches() > 0, "{receipt:?}");
        let live = stations(&receipt);
        assert_eq!(live.len(), 12, "{receipt:?}");
        assert!(receipt.station_samples().any(|(_, point)| {
            point.gains[0] > 0.0 && point.surface.sample.height.to_bits() != point.level.to_bits()
        }), "{receipt:?}");
        drop(host);

        let (game, _, capture) = replay_dive_controls(Wind::Calm, receipt.clone())
            .expect("replay the recorded schedule");
        let mut host = Offscreen::new(game, &gpu.device, &gpu.capabilities, &gpu.queue, [64, 36])
            .expect("portable Metal replay of the drag");
        let opposite = cases[1 - case].1;
        for tick in 0..=11 {
            if opposite.contains(&tick) && tick != 0 {
                // Drive the host with edits at the other preparation schedule's
                // admission ticks. Its edits cannot publish during replay.
                host.parameters(r#"{"wind.preset":"trade","lake.stage":0.5}"#)
                    .expect("accepted host edit during the replay");
            }
            advance(&mut host, tick);
        }
        let replayed = capture.snapshot();
        assert!(receipt.same_causes(&replayed), "{replayed:?}");
        assert_eq!(stations(&replayed), live);
    }
}
}

thrum_test_support::macos_gpu_test! {
fn high_lake_file_publishes_authored_shelter_and_wave_targets() {
    use std::time::Duration;
    use thrum_app::{offscreen::Offscreen, sky::SkyGame};
    use thrum_render::capabilities::DeviceProfile;
    use water_scene::island::{Wind, record_dive_controls, replay_dive_controls};

    let Some(gpu) = thrum_test_support::open(
        "high lake live forcing",
        Some(wgpu::Backend::Metal),
        DeviceProfile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else { return };
    let submit = |host: &mut Offscreen<SkyGame>, observation| {
        // Keep the observation fixed until its draw is admitted. Otherwise an
        // occupied GPU slot can hide a short-lived publication during replay.
        thrum_test_support::wait::until("high-lake submitted view", Duration::from_secs(6), || {
            while host.completed().expect("high-lake GPU completion").is_some() {}
            host.step_at(observation).expect("high-lake fixed observation").submitted.then_some(())
        });
    };
    let (game, report, capture) = record_dive_controls(Wind::Trade).expect("high-lake dive controls");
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
    submit(&mut host, observation);
    let witness = report.lock().unwrap().submitted_forcing_witness.clone().expect("startup publication");
    assert_eq!(witness.publication.revision(), 0);
    inspect(&witness, true);
    let mut revision = 0;
    let mut admitted = Vec::new();
    for (name, trade, file, stage) in [
        ("strong", false, false, [0.0_f32, 2.75]),
        ("trade", true, false, [0.0, 2.75]),
        ("strong", false, true, [0.25, 2.7]),
        ("trade", true, true, [0.25, 2.7]),
    ] {
        if file {
            host.parameters(&format!(r#"{{"wind.speed":13,"wind.preset":"{name}","sea.stage":0.25,"lake.stage":2.7}}"#))
                .expect("accepted parameter file");
        } else {
            assert!(host.edit_control("wind.preset", thrum_app::sky::Value::Text(name.into()))
                .expect("accepted typed panel edit"));
        }
        let witness = thrum_test_support::wait::until(name, Duration::from_secs(6), || {
            observation += Duration::from_nanos(16_666_667);
            submit(&mut host, observation);
            report.lock().unwrap().submitted_forcing_witness.clone()
                .filter(|witness| witness.publication.revision() > revision)
        });
        revision = witness.publication.revision();
        inspect(&witness, trade);
        assert_eq!(witness.level(0).map(f64::to_bits), Some(f64::from(stage[0]).to_bits()));
        assert_eq!(
            witness.level(1).map(f64::to_bits),
            Some((12.0 + f64::from(stage[1])).to_bits())
        );
        admitted.push((revision, witness.publication.source().tick, trade, stage));
    }
    drop(host);

    let recording = capture.snapshot();
    let (game, report, _) = replay_dive_controls(Wind::Trade, recording).expect("valid recorded causes");
    let mut host = Offscreen::new(game, &gpu.device, &gpu.capabilities, &gpu.queue, [64, 36])
        .expect("portable Metal high-lake replay");
    submit(&mut host, Duration::ZERO);
    host.parameters(r#"{"wind.preset":"gale","lake.stage":0.5}"#)
        .expect("the host can edit displayed parameters during replay");
    let mut observation = Duration::ZERO;
    let mut previous = 0;
    for (revision, committed_tick, trade, stage) in admitted {
        let witness = thrum_test_support::wait::until("recorded admission", Duration::from_secs(6), || {
            observation += Duration::from_nanos(16_666_667);
            submit(&mut host, observation);
            report.lock().unwrap().submitted_forcing_witness.clone()
                .filter(|witness| witness.publication.revision() > previous)
        });
        assert_eq!(witness.publication.revision(), revision);
        assert_eq!(witness.publication.source().tick, committed_tick);
        assert_eq!(witness.level(0).map(f64::to_bits), Some(f64::from(stage[0]).to_bits()));
        assert_eq!(
            witness.level(1).map(f64::to_bits),
            Some((12.0 + f64::from(stage[1])).to_bits())
        );
        inspect(&witness, trade);
        previous = revision;
    }
    drop(host);

    let (game, report) = water_scene::island::build_dive_controls(Wind::Strong)
        .expect("ordinary Strong startup");
    let mut host = Offscreen::new(game, &gpu.device, &gpu.capabilities, &gpu.queue, [64, 36])
        .expect("portable Metal Strong lake");
    submit(&mut host, Duration::ZERO);
    let witness = report.lock().unwrap().submitted_forcing_witness.clone()
        .expect("Strong startup publication");
    assert_eq!(witness.publication.revision(), 0);
    inspect(&witness, false);
}
}
