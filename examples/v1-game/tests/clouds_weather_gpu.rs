//! The authored fair-weather fixture at the same numerical bounds as Chrome.
/// Shared native diagnostic device policy.
#[cfg(target_os = "macos")]
use crate::support;

#[cfg(target_os = "macos")]
#[test]
fn portable_metal_publishes_the_authored_weather_within_the_shared_tolerance() {
    use std::{io::Write as _, time::Duration};
    use thrum_clouds::WeatherMap;
    use thrum_render::{contribution::EffectTime, runtime::DeviceSite};
    use v1_game::clouds::{
        initial_state,
        qualification::{WeatherSnapshot, inspect_weather},
        shade_config,
    };
    let Some(test_gpu) = thrum_test_support::gpu(
        "portable_metal_publishes_the_authored_weather_within_the_shared_tolerance",
        Some(wgpu::Backend::Metal),
    ) else {
        return;
    };

    pollster::block_on(async {
        let (_, device, queue, caps) = support::device(&test_gpu, "portable", false);
        println!("adapter: {}", caps.adapter().name);
        let config = shade_config();
        let mut map = WeatherMap::new(
            &DeviceSite::untracked(device.clone()),
            config.seed,
            config.model,
            config.types.clone(),
            config.weather.clone(),
        )
        .expect("V1 weather");
        map.rebuild(1, 1);
        let mut state = initial_state();
        for tick in [0, 1, 2] {
            let tick_duration = Duration::from_secs_f64(1.0 / 60.0);
            if tick != 0 {
                state
                    .step(tick, tick_duration.as_secs_f64())
                    .expect("next tick");
            }
            let time = EffectTime {
                epoch: 1,
                timeline: 1,
                tick,
                tick_duration,
                alpha: 0.5,
                display_phase: 0.5,
                capture: false,
            };
            let start = std::time::Instant::now();
            map.upload(&queue, time, &state, [0.0, 16.0])
                .expect("upload");
            let elapsed = start.elapsed();
            let (texels, bytes) = map.fill_work();
            let total = u64::from(config.weather.size).pow(2) * config.weather.texels.len() as u64;
            assert!(
                bytes > 0 && bytes < texels * 64,
                "use source uploads, not columns"
            );
            if tick == 0 {
                assert_eq!(texels, total, "initial map fill");
            } else if tick == 2 {
                assert!((1..total).contains(&texels), "partial map fill");
            }
            writeln!(std::io::stderr().lock(),
                "tick {tick}: {texels} refreshed texels, {bytes} source bytes, {:.3} ms host upload preparation (including small test volume)",
                elapsed.as_secs_f64() * 1000.0)
                .expect("weather source measurement");
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            map.encode(&mut encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default()));
            queue.submit([encoder.finish()]);
            map.submitted();
            let result = inspect_weather(
                &device,
                &queue,
                &config,
                WeatherSnapshot {
                    form: thrum_cloud_model::HeapedForm::Puffs,
                    textures: map.textures(),
                    origins: map.origins(),
                    rows: map.row_stamps(),
                },
            )
            .await
            .expect("weather at the same bounds as Chrome");
            assert!(result.counts.into_iter().all(|count| count > 0));
            println!("portable Metal tick {tick}: {result:?}");
        }
    });
}

#[cfg(target_os = "macos")]
#[test]
fn weather_volume_travels_at_the_shipped_resolution_and_key_cadence() {
    use std::{io::Write as _, time::Duration};
    use thrum_cloud_model::{Parameters, State};
    use thrum_clouds::WeatherVolume;
    use thrum_render::{contribution::EffectTime, runtime::DeviceSite};

    let Some(gpu) = thrum_test_support::open(
        "weather volume sustained travel",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let config = v1_game::clouds::shade_config();
    let mut volume = WeatherVolume::new(
        &DeviceSite::untracked(gpu.device.clone()),
        config.seed,
        config.model,
        config.types,
        config.volume,
    )
    .expect("shipped weather volume");
    for coverage in [0.5, 1.0] {
        volume.invalidate();
        let tick_duration = Duration::from_secs_f64(1.0 / 60.0);
        let mut state = State::new(
            Parameters {
                kind: 1.0,
                coverage,
                wind: [40.0, 0.0],
                time_scale: 60.0,
                tower: None,
            },
            5.0,
            0,
        )
        .expect("fair-weather wind");
        let mut peak = 0;
        for tick in 0..=90 {
            if tick > 0 {
                state
                    .step(tick, tick_duration.as_secs_f64())
                    .expect("travel tick");
            }
            let time = EffectTime {
                epoch: 1,
                timeline: 1,
                tick,
                tick_duration,
                alpha: 0.0,
                display_phase: 0.0,
                capture: false,
            };
            volume
                .upload(&gpu.queue, time, &state, [0.0; 2])
                .unwrap_or_else(|error| panic!("coverage {coverage}, tick {tick}: {error}"));
            assert!(volume.runs(), "missed turn at tick {tick}");
            peak = peak.max(volume.fill_work().1);
            let mut encoder = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            volume.encode(&mut encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default()));
            gpu.queue.submit([encoder.finish()]);
            volume.submitted();
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("submitted fill");
            let (_, parts) = volume.keys().expect("committed keys");
            for (index, part) in parts.iter().enumerate() {
                let turn = (u64::try_from(index).expect("part index") + 1) % 30;
                let since = (tick % 30 + 30 - turn) % 30;
                assert_eq!(
                    part.stamps[1].tick,
                    tick.saturating_sub(since),
                    "tick {tick}, part {index}"
                );
            }
        }
        writeln!(
            std::io::stderr().lock(),
            "coverage {coverage}: 91 submitted fills, {} m, peak source upload {peak} bytes",
            state.travel()[0]
        )
        .expect("sustained travel evidence");
    }
}
