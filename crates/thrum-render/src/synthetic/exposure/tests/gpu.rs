mod attachment;

use super::super::*;
use crate::{atmosphere::AtmosphereFrame, light::EnvironmentLight, synthetic::*};

#[derive(Debug)]
struct Sample {
    values: [f32; 4],
    flags: u32,
    serial: u64,
    tone_map: u32,
}

fn read_sample(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    mut encoder: wgpu::CommandEncoder,
    sample: &wgpu::Buffer,
) -> Sample {
    let readback = thrum_test_support::readback::Readback::buffer(
        device,
        &mut encoder,
        sample,
        ..SAMPLE_BYTES,
    );
    let submission = queue.submit([encoder.finish()]);
    decode_sample(&readback.wait(device, submission))
}

fn decode_sample(mapped: &[u8]) -> Sample {
    let words: [u32; 8] = std::array::from_fn(|word| {
        u32::from_le_bytes(mapped[word * 4..word * 4 + 4].try_into().unwrap())
    });
    Sample {
        values: std::array::from_fn(|word| f32::from_bits(words[word])),
        flags: words[4],
        serial: u64::from(words[5]) | (u64::from(words[6]) << 32),
        tone_map: words[7],
    }
}

/// The portable device without optional features, asserting the Metal backend on macOS.
fn device(test: &str, backend: Option<wgpu::Backend>) -> Option<(wgpu::Device, wgpu::Queue)> {
    let opened = crate::test_device::open(
        test,
        backend,
        crate::capabilities::DeviceProfile::Portable,
        &crate::synthetic::tests::support::NO_FEATURES,
    )?;
    #[cfg(target_os = "macos")]
    assert_eq!(opened.gpu.adapter.get_info().backend, wgpu::Backend::Metal);
    Some((opened.device, opened.queue))
}

fn resolve(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    exposure: &ExposureResolve,
    [directional, environment_light]: [&wgpu::Buffer; 2],
    policy: [u8; size_of::<crate::records::Policy>()],
    values: [f32; 16],
) -> Sample {
    let directional_light = DirectionalLight {
        direction_to_light: values[..4].try_into().unwrap(),
        irradiance: values[4..8].try_into().unwrap(),
        ..Default::default()
    };
    let environment = EnvironmentLight {
        horizontal_irradiance: values[12..16].try_into().unwrap(),
        sky_diffuse: [[0.0; 4]; 9],
    };
    queue.write_buffer(directional, 0, bytemuck::bytes_of(&directional_light));
    queue.write_buffer(environment_light, 0, bytemuck::bytes_of(&environment));
    exposure.update(queue, policy);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&exposure.pipeline);
        pass.set_bind_group(0, &exposure.groups[0], &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    read_sample(device, queue, encoder, &exposure.samples[0])
}

fn light(sun_y: f32, direct: [f32; 3], sky: [f32; 3]) -> [f32; 16] {
    let mut values = [0.0; 16];
    values[1] = sun_y;
    values[4..7].copy_from_slice(&direct);
    values[12..15].copy_from_slice(&sky);
    values
}

fn assert_night_policy(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    exposure: &ExposureResolve,
    light_buffers: [&wgpu::Buffer; 2],
) {
    let night_policy = ExposurePolicy::IncidentHorizontal {
        min_ev100: -12.0,
        compensation_ev: 0.0,
        max_ev100: 18.0,
        low_light_key: true,
        overcast: false,
        faces_sun: false,
        medium_factor: [1.0; 3],
    };
    for (lux, expected, flags) in [(0.0, -12.0, 3), (0.000_671, -6.757, 0)] {
        let sample = resolve(
            device,
            queue,
            exposure,
            light_buffers,
            night_policy.pack(
                16_000.0,
                true,
                SdrToneMap::Reinhard,
                DisplayOverlay::Off,
                None,
            ),
            light(-1.0, [0.0; 3], [lux; 3]),
        );
        assert!((sample.values[2] - expected).abs() < 0.005, "{sample:?}");
        assert_eq!(sample.flags, flags);
        assert!((1.7e-6 * sample.values[0]) >= 2.0_f32.powi(-14));
    }
}

fn assert_extended_meter_storage(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    exposure: &ExposureResolve,
    light_buffers: [&wgpu::Buffer; 2],
) {
    let metered = SyntheticView::default()
        .with_incident_exposure(0.0, -12.0, 18.0)
        .unwrap();
    let fixed = metered.with_exposure(0.125).unwrap();
    let fallback = 1.0_f32 / 16_000.0;
    for (name, view, lux, want_scale, want_inverse, want_flags) in [
        ("bright", metered, 6250.0, 0.25 / 3000.0, 3000.0, 0),
        (
            "bright floor",
            metered,
            100_000.0,
            1.0 / 32768.0,
            48_000.0,
            0,
        ),
        ("dim", metered, 2.5, 0.25 / 1.2, 1.2, 0),
        ("dim ceiling", metered, 0.0, 64.0, 1.2 / 4096.0, 3),
        ("fixed", fixed, 100_000.0, PRE_EXPOSURE, 8.0, 4),
        (
            "invalid",
            metered,
            f32::NAN,
            PRE_EXPOSURE,
            1.0 / fallback,
            12,
        ),
    ] {
        let values = light(1.0, [lux; 3], [0.0; 3]);
        let result = resolve(
            device,
            queue,
            exposure,
            light_buffers,
            view.exposure_policy(fallback, true),
            values,
        );
        // Change just the storage floor in the test packet to reproduce the
        // old resolve. The ordinary view is the result under test.
        let mut old: crate::records::Policy = bytemuck::cast(view.exposure_policy(fallback, true));
        old.meter_storage_floor = PRE_EXPOSURE;
        let control = resolve(
            device,
            queue,
            exposure,
            light_buffers,
            bytemuck::cast(old),
            values,
        );
        assert_eq!(result.flags, want_flags, "{name}: {result:?}");
        assert_eq!(result.serial, 17, "{name}: {result:?}");
        if matches!(name, "bright floor" | "dim ceiling" | "fixed" | "invalid") {
            assert_eq!(
                result.values[0].to_bits(),
                want_scale.to_bits(),
                "{name}: {result:?}"
            );
        } else {
            assert!(
                (result.values[0] / want_scale - 1.0).abs() < 1e-4,
                "{name}: {result:?}"
            );
        }
        assert!(
            (result.values[1] / want_inverse - 1.0).abs() < 1e-4,
            "{name}: {result:?}"
        );
        assert_eq!(
            result.values[1..],
            control.values[1..],
            "{name}: {result:?}"
        );
        if matches!(name, "bright" | "bright floor") {
            assert_eq!(control.values[0].to_bits(), PRE_EXPOSURE.to_bits());
            assert!(result.values[0] < control.values[0]);
        }
        if name == "fixed" || name == "invalid" {
            assert_eq!(
                result.values[1].to_bits(),
                want_inverse.to_bits(),
                "{name}: {result:?}"
            );
        }
        eprintln!(
            "{name}: scale={}, inverse={}, lux={}, flags={}",
            result.values[0], result.values[1], result.values[3], result.flags
        );
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the calibration cases share one prepared meter and device"
)]
fn gpu_meter_calibration_fixed_bits_bounds_zero_and_invalid_inputs() {
    let Some((device, queue)) = device(
        "gpu_meter_calibration_fixed_bits_bounds_zero_and_invalid_inputs",
        None,
    ) else {
        return;
    };
    pollster::block_on(async {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let light_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: DIRECTIONAL_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let environment_light = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: ENVIRONMENT_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let light_buffers = [&light_buffer, &environment_light];
        let serials = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut serial_bytes = [0; 32];
        serial_bytes[8..12].copy_from_slice(&17_u32.to_le_bytes());
        queue.write_buffer(&serials, 0, &serial_bytes);
        let exposure = ExposureResolve::new(
            &crate::runtime::DeviceSite::untracked(wgpu::Device::clone(&device)),
            &light_buffer,
            &environment_light,
            &serials,
            ExposureResolve::allocate_samples(&device),
            None,
        );
        for gain in [1.0 / 16_000.0, 0.25, 1.234_567, 10.0] {
            let inverse: f32 = 1.0 / gain;
            let sample = resolve(
                &device,
                &queue,
                &exposure,
                light_buffers,
                ExposurePolicy::Fixed { inverse }.pack(
                    16_000.0,
                    false,
                    SdrToneMap::Reinhard,
                    DisplayOverlay::Off,
                    None,
                ),
                [0.0; 16],
            );
            assert_eq!(sample.values[1].to_bits(), inverse.to_bits());
            assert_eq!(sample.values[0].to_bits(), PRE_EXPOSURE.to_bits());
            assert_eq!(sample.flags, 4);
            assert_eq!(sample.serial, 17);
        }
        // A meter that faces the Sun reads at least half of a low one, and is the ground meter
        // above 30 degrees.
        let facing = SyntheticView::default()
            .with_incident_exposure(0.0, 0.0, 18.0)
            .unwrap()
            .with_sun_facing_meter(true);
        for (sun_y, lux) in [(0.1, 6_000.0_f32), (0.5, 6_000.0), (0.8, 9_000.0)] {
            let sample = resolve(
                &device,
                &queue,
                &exposure,
                light_buffers,
                facing.exposure_policy(1.0 / 16_000.0, true),
                light(sun_y, [10_000.0; 3], [1_000.0; 3]),
            );
            assert!((sample.values[3] / lux - 1.0).abs() < 1e-4, "{sample:?}");
        }
        let policy = ExposurePolicy::incident(0.0, 0.0, 18.0).unwrap();
        for (values, expected_lux, expected_ev, flags) in [
            (
                light(1.0, [100_000.0; 3], [0.0; 3]),
                100_000.0_f32,
                40_000.0_f32.log2(),
                0,
            ),
            (light(0.5, [5.0; 3], [0.0; 3]), 2.5, 0.0, 0),
            (light(-0.5, [100_000.0; 3], [2.5; 3]), 2.5, 0.0, 0),
            (light(0.0, [0.0; 3], [0.0; 3]), 0.0, 0.0, 3),
            (light(0.0, [0.0; 3], [0.25; 3]), 0.25, 0.0, 3),
            (
                light(1.0, [10_000_000.0; 3], [0.0; 3]),
                10_000_000.0,
                18.0,
                2,
            ),
        ] {
            let sample = resolve(
                &device,
                &queue,
                &exposure,
                light_buffers,
                policy.pack(
                    16_000.0,
                    true,
                    SdrToneMap::Reinhard,
                    DisplayOverlay::Off,
                    None,
                ),
                values,
            );
            assert!(
                (sample.values[3] - expected_lux).abs() <= expected_lux.max(1.0) * 1e-5,
                "{sample:?}"
            );
            assert!((sample.values[2] - expected_ev).abs() < 1e-4, "{sample:?}");
            assert!((sample.values[1] / (1.2 * expected_ev.exp2()) - 1.0).abs() < 1e-4);
            assert_eq!(sample.flags, flags);
        }
        let sky = light(1.0, [0.0; 3], [10.0, 20.0, 30.0]);
        let base = resolve(
            &device,
            &queue,
            &exposure,
            light_buffers,
            policy.pack(
                16_000.0,
                true,
                SdrToneMap::Reinhard,
                DisplayOverlay::Off,
                None,
            ),
            sky,
        );
        let mut probe_warning = sky;
        probe_warning[15] = 4.0; // Atmosphere marker plus three negative normal probes.
        let warned = resolve(
            &device,
            &queue,
            &exposure,
            light_buffers,
            policy.pack(
                16_000.0,
                true,
                SdrToneMap::Reinhard,
                DisplayOverlay::Off,
                None,
            ),
            probe_warning,
        );
        assert_eq!(
            warned.values.map(f32::to_bits),
            base.values.map(f32::to_bits)
        );
        assert_eq!(warned.flags, base.flags | 16, "probe risk is informational");
        let brighter = resolve(
            &device,
            &queue,
            &exposure,
            light_buffers,
            ExposurePolicy::incident(1.0, 0.0, 18.0).unwrap().pack(
                16_000.0,
                true,
                SdrToneMap::Reinhard,
                DisplayOverlay::Off,
                None,
            ),
            sky,
        );
        assert!(
            (base.values[3] - 18.596).abs() < 1e-4,
            "Rec.709 physical lux"
        );
        assert!((base.values[1] / brighter.values[1] - 2.0).abs() < 1e-4);
        for values in [
            light(f32::NAN, [1.0; 3], [1.0; 3]),
            light(1.0, [-1.0; 3], [1.0; 3]),
            light(1.0, [1.0; 3], [f32::INFINITY; 3]),
        ] {
            let sample = resolve(
                &device,
                &queue,
                &exposure,
                light_buffers,
                policy.pack(
                    16_000.0,
                    true,
                    SdrToneMap::Reinhard,
                    DisplayOverlay::Off,
                    None,
                ),
                values,
            );
            assert_eq!(sample.flags, 12);
            assert_eq!(sample.values[1].to_bits(), 16_000.0_f32.to_bits());
            assert!(sample.values.iter().all(|value| value.is_finite()));
        }
        let unphysical = resolve(
            &device,
            &queue,
            &exposure,
            light_buffers,
            policy.pack(
                16_000.0,
                false,
                SdrToneMap::Reinhard,
                DisplayOverlay::Off,
                None,
            ),
            sky,
        );
        assert_eq!(
            unphysical.flags, 12,
            "diagnostic/photometric data must not be metered as atmosphere"
        );
        // Low-light key: daylight unchanged, 10 lux about two stops darker.
        let ExposurePolicy::IncidentHorizontal {
            compensation_ev,
            min_ev100,
            max_ev100,
            ..
        } = policy
        else {
            unreachable!()
        };
        let adapted = ExposurePolicy::IncidentHorizontal {
            compensation_ev,
            min_ev100,
            max_ev100,
            low_light_key: true,
            overcast: false,
            faces_sun: false,
            medium_factor: [1.0; 3],
        };
        for (direct, stops) in [
            (100_000.0, 0.0),
            (1_000.0, 0.0),
            (100.0, 0.628),
            (10.0, 2.061),
        ] {
            let values = light(1.0, [direct; 3], [0.0; 3]);
            let [plain, dim] = [policy, adapted].map(|selected| {
                resolve(
                    &device,
                    &queue,
                    &exposure,
                    light_buffers,
                    selected.pack(
                        16_000.0,
                        true,
                        SdrToneMap::Reinhard,
                        DisplayOverlay::Off,
                        None,
                    ),
                    values,
                )
            });
            assert!(
                (dim.values[2] - plain.values[2] - stops).abs() < 5e-3,
                "{direct} lux: {plain:?} {dim:?}"
            );
            assert_eq!(dim.flags, plain.flags);
        }
        assert_night_policy(&device, &queue, &exposure, light_buffers);
        assert_extended_meter_storage(&device, &queue, &exposure, light_buffers);
        assert!(scope.pop().await.is_none());
    });
}

fn encode_sample(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &PreparedSynthetic,
    target: &OffscreenTarget,
) -> Sample {
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    prepared.encode(&mut encoder, 41, target, None).unwrap();
    read_sample(
        device,
        queue,
        encoder,
        &prepared.exposure.samples[prepared.history.write_side()],
    )
}

#[test]
fn gpu_meter_follows_cached_light_policy_submission_cancellation_and_capture() {
    let Some((device, queue)) = device(
        "gpu_meter_follows_cached_light_policy_submission_cancellation_and_capture",
        None,
    ) else {
        return;
    };
    pollster::block_on(async {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut scene = SyntheticScene::grid(1).unwrap();
        scene.view = scene.view.with_incident_exposure(0.0, 0.0, 18.0).unwrap();
        let frame = AtmosphereFrame::new([0.0, 1.0, 0.0], 127.0, [1.0; 3], 2.0, 1).unwrap();
        let mut prepared = PreparedSynthetic::prepare_with_capabilities(
            &DeviceCapabilities::capture_device(&device, 41),
            &queue,
            &scene,
            FrameLighting::Atmosphere(frame),
            1.0 / 16_000.0,
        )
        .await
        .unwrap();
        let mut target = OffscreenTarget::new(&device, &prepared, 16, 16).unwrap();
        prepared
            .update_frame(
                &queue,
                &mut target,
                &scene,
                FrameLighting::Atmosphere(frame),
                1.0,
            )
            .unwrap();
        let initial = encode_sample(&device, &queue, &prepared, &target);
        prepared.commit_frame();
        let retained_side = 1 - prepared.history.write_side();
        let retained_serial = initial.serial;
        assert_eq!(initial.tone_map, SdrToneMap::Reinhard as u32);
        // Prepared revision 2 is cancelled; revision 3 repeats revision 1's view
        // parity but must write opposite the actual retained history sample.
        scene.view = scene
            .view
            .with_incident_exposure(1.0, 0.0, 18.0)
            .unwrap()
            .with_sdr_tone_map(SdrToneMap::NeutralHighlights);
        prepared
            .update_frame(
                &queue,
                &mut target,
                &scene,
                FrameLighting::Atmosphere(frame),
                1.0,
            )
            .unwrap();
        let mut cancelled =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        prepared.encode(&mut cancelled, 41, &target, None).unwrap();
        drop(cancelled);
        prepared
            .update_frame(
                &queue,
                &mut target,
                &scene,
                FrameLighting::Atmosphere(frame),
                1.0,
            )
            .unwrap();
        assert_eq!(target.frame_revision & 1, 1);
        assert_ne!(prepared.history.write_side(), retained_side);
        let second = encode_sample(&device, &queue, &prepared, &target);
        let retained = read_sample(
            &device,
            &queue,
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default()),
            &prepared.exposure.samples[retained_side],
        );
        assert_eq!(retained.serial, retained_serial);
        assert_eq!(
            retained.values.map(f32::to_bits),
            initial.values.map(f32::to_bits)
        );
        assert_eq!(second.serial, initial.serial + 1);
        assert_eq!(second.tone_map, SdrToneMap::NeutralHighlights as u32);
        assert_eq!(retained.tone_map, initial.tone_map);
        assert!(
            second.values[0] > initial.values[0],
            "fixture must change storage p"
        );
        #[cfg(target_os = "macos")]
        temporal::tests::assert_history_rescale(
            &device,
            &queue,
            &prepared,
            &target,
            second.values[1],
            retained_side,
            initial.values[0],
            second.values[0],
        );
        assert!((second.values[3] / initial.values[3] - 1.0).abs() < 1e-5);
        assert!((initial.values[1] / second.values[1] - 2.0).abs() < 1e-4);
        // Capture submits an image but intentionally doesn't commit view history.
        assert_eq!(prepared.history.write_side(), 1 - retained_side);
        let mut pixels = target.readback(&device);
        let mut capture_encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        prepared
            .encode_with_readback(&mut capture_encoder, 41, &target, None, &mut pixels)
            .unwrap();
        let captured = read_sample(
            &device,
            &queue,
            capture_encoder,
            &prepared.exposure.samples[prepared.history.write_side()],
        );
        assert_eq!(pixels.try_collect(41).unwrap().unwrap().len(), 16 * 16 * 4);
        assert_eq!(captured.serial, second.serial);
        assert_eq!(captured.tone_map, second.tone_map);
        prepared.commit_frame();
        assert_eq!(prepared.history.write_side(), retained_side);
        let stronger = AtmosphereFrame::new([0.0, 1.0, 0.0], 254.0, [1.0; 3], 2.0, 1).unwrap();
        prepared
            .update_frame(
                &queue,
                &mut target,
                &scene,
                FrameLighting::Atmosphere(stronger),
                1.0,
            )
            .unwrap();
        let intensity = encode_sample(&device, &queue, &prepared, &target);
        assert!(
            (intensity.values[3] / second.values[3] - 2.0).abs() < 1e-4,
            "cached sky must incorporate new source intensity"
        );
        prepared.commit_frame();
        prepared.synchronize_history(&queue, 1, 1);
        scene.view = scene.view.with_history_reset(true);
        target = OffscreenTarget::new(&device, &prepared, 32, 16).unwrap();
        prepared
            .update_frame(
                &queue,
                &mut target,
                &scene,
                FrameLighting::Atmosphere(stronger),
                1.0,
            )
            .unwrap();
        let reset = encode_sample(&device, &queue, &prepared, &target);
        assert_eq!(
            reset.serial,
            intensity.serial + 1,
            "reset never manufactures a second exposure cursor"
        );
        assert_eq!(reset.flags, 0);
        assert_eq!(reset.tone_map, SdrToneMap::NeutralHighlights as u32);
        assert!(scope.pop().await.is_none());
    });
}
