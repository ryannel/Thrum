use super::{AtmosphereFrame, model};
use crate::error::RenderError;

mod cache;

#[test]
fn sample_admission_and_direct_transport_have_physical_limits() {
    for direction in [[0.0; 3], [f32::NAN, 1.0, 0.0]] {
        assert!(AtmosphereFrame::new(direction, 127_000.0, [1.0; 3], 2.0, 1).is_err());
    }
    for altitude in [-1.0, f32::INFINITY, 100_001.0] {
        assert!(AtmosphereFrame::new([0.0, 1.0, 0.0], 127_000.0, [1.0; 3], altitude, 1).is_err());
    }
    let frame = AtmosphereFrame::new([0.0, 4.0, 0.0], 127_000.0, [1.0; 3], 2.0, 1)
        .expect("valid Earth sample");
    assert_eq!(frame.toward_sun(), [0.0, 1.0, 0.0]);
    let noon = model::sun_transmittance(2.0, 1.0);
    let sunset = model::sun_transmittance(2.0, 0.02);
    assert!(noon.iter().all(|x| (0.0..1.0).contains(x)));
    assert!(noon[0] > noon[2]);
    assert!(sunset[0] / sunset[2] > noon[0] / noon[2]);
    assert_eq!(model::sun_transmittance(2.0, -1.0), [0.0; 3]);
    assert!(
        model::sun_transmittance(100_000.0, 1.0)
            .iter()
            .all(|x| (*x - 1.0).abs() < 2e-7)
    );
    for ground in [[1.1, 0.0, 0.0], [0.0, -0.1, 0.0], [f32::NAN; 3]] {
        assert!(frame.with_ground_colour(ground).is_err());
    }
    for brightness in [0.9, 4.1, f32::NAN] {
        assert!(frame.with_sky_brightness(brightness).is_err());
    }
}

/// A sky drawn twice as bright is so by day, and as it is after the Sun has set and by moonlight.
#[test]
fn a_brighter_sky_is_brighter_only_by_day() {
    let under = |degrees: f32, lux: f32| {
        let (up, level) = degrees.to_radians().sin_cos();
        AtmosphereFrame::new([0.0, up, -level], lux, [1.0; 3], 2.0, 1)
            .and_then(|frame| frame.with_sky_brightness(2.0))
            .expect("a sky")
            .seen_sky_brightness()
    };
    let seen = |degrees: f32| under(degrees, 127_000.0);
    assert!((under(60.0, 0.3) - 1.0).abs() < 1e-4, "a full Moon");
    assert_eq!([seen(-10.0), seen(0.0)], [1.0; 2]);
    assert!((1.4..1.6).contains(&seen(10.0)), "{}", seen(10.0));
    assert_eq!([seen(21.0), seen(90.0)], [2.0; 2]);
}

/// The named airs give the visual range they promise against the profile's own molecules, and
/// the profile's default stays the near-clean air exact scenes were captured in.
#[test]
fn named_airs_hold_their_visual_range() {
    assert!((super::spectrum::WAVELENGTHS_NM[4] - 550.0).abs() < 1.0);
    let range = |air: super::Aerosol| {
        3.912 / (air.extinction_at(550.0) + super::CLEAN_AIR_550_PER_M) / 1_000.0
    };
    for (air, kilometres) in [
        (super::Aerosol::CLEAR, 100.0),
        (super::Aerosol::ORDINARY, 60.0),
        (super::Aerosol::HAZY, 30.0),
        (super::Aerosol::default(), 218.1),
    ] {
        assert!(
            (range(air) - kilometres).abs() < 0.5,
            "{air:?}: {} km",
            range(air)
        );
    }
    let packed = |air: super::Aerosol| (air.scattered, air.asymmetry);
    assert_eq!(packed(super::Aerosol::ORDINARY), (0.97, 0.65));
    let named = super::Aerosol::new(5e-5, 1.3).expect("air");
    assert_eq!(packed(named), packed(super::Aerosol::default()));
    let blue_over_red = |air: super::Aerosol| air.extinction_at(450.0) / air.extinction_at(650.0);
    assert!(blue_over_red(super::Aerosol::ORDINARY) > 1.5);
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn portable_lut_graph_renders_live_sun_and_rejects_mode_changes() {
    use crate::capabilities::DeviceCapabilities;
    use crate::synthetic::{
        FrameLighting, OffscreenTarget, PreparedSynthetic, SyntheticLight, SyntheticScene,
        SyntheticView,
    };

    pollster::block_on(async {
        let Some(crate::test_device::Opened {
            gpu: test_gpu,
            device,
            queue,
            ..
        }) = crate::test_device::open(
            "portable_lut_graph_renders_live_sun_and_rejects_mode_changes",
            None,
            crate::capabilities::DeviceProfile::Portable,
            &crate::capabilities::DeviceRestriction {
                features: Some(wgpu::Features::empty()),
                ..Default::default()
            },
        )
        else {
            return;
        };
        let adapter = test_gpu.adapter.clone();
        let capabilities = DeviceCapabilities::capture(&adapter, &device, 51);
        let mut scene = SyntheticScene::grid(1).expect("one geometry consumer");
        // The visible +Z face points away from the Sun and has no emission or
        // local lights: any nonblack result on it must come from diffuse sky.
        scene.instances[0].current = [
            [0.3, 0.0, 0.0, 0.0],
            [0.0, 0.3, 0.0, 0.0],
            [0.0, 0.0, 0.3, 0.0],
            [0.0, 0.0, 0.5, 1.0],
        ];
        scene.instances[0].previous = scene.instances[0].current;
        scene.instances[0].normal = [
            [1.0 / 0.3, 0.0, 0.0, 0.0],
            [0.0, 1.0 / 0.3, 0.0, 0.0],
            [0.0, 0.0, 1.0 / 0.3, 0.0],
        ];
        scene.materials[0].base_rgba = [0.8, 0.8, 0.8, 1.0];
        scene.view = SyntheticView::perspective(
            [0.0, 0.0, 2.0],
            [0.0, 0.1, 0.0],
            [0.0, 1.0, 0.0],
            1.4,
            2.0,
            0.1,
            20.0,
        )
        .expect("sky view");
        let noon =
            AtmosphereFrame::new([0.0, 0.5, -0.866], 127_000.0, [1.0; 3], 2.0, 1).expect("noon");
        let mut prepared = PreparedSynthetic::prepare_with_capabilities(
            &capabilities,
            &queue,
            &scene,
            FrameLighting::Atmosphere(noon),
            1.0 / 16_000.0,
        )
        .await
        .expect("all atmosphere shaders validate");
        assert_eq!(prepared.presentation_light_clamps(), 0);
        let mut target = OffscreenTarget::new(&device, &prepared, 128, 64).expect("sky target");
        let graph = prepared.graph(&target, false).expect("atmosphere closure");
        assert_eq!(graph.pipeline_pass_count(), 19);
        assert_eq!(prepared.scene_pass_count(), 19);
        assert!(matches!(
            prepared.update_frame(
                &queue,
                &mut target,
                &scene,
                FrameLighting::Diagnostic(SyntheticLight::default()),
                1.0,
            ),
            Err(RenderError::InvalidLighting)
        ));
        let mut captures = Vec::new();
        for sample in [
            noon,
            noon,
            AtmosphereFrame::new([0.0, 0.5, -0.866], 63_500.0, [1.0; 3], 2.0, 1)
                .expect("changed intensity with cached sky"),
            AtmosphereFrame::new([0.0, 0.02, -1.0], 127_000.0, [1.0; 3], 2.0, 2).expect("sunset"),
            noon.with_sky_brightness(2.0).expect("a brighter sky"),
        ] {
            prepared
                .update_frame(
                    &queue,
                    &mut target,
                    &scene,
                    FrameLighting::Atmosphere(sample),
                    1.0,
                )
                .expect("live atmosphere update");
            let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let mut readback = target.readback(&device);
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            prepared
                .encode_with_readback(&mut encoder, 51, &target, None, &mut readback)
                .expect("declared atmosphere passes encode");
            let submission = queue.submit([encoder.finish()]);
            prepared.commit_frame();
            device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(submission),
                    timeout: Some(std::time::Duration::from_secs(20)),
                })
                .expect("atmosphere GPU completion");
            assert!(scope.pop().await.is_none(), "no GPU resource hazard");
            let pixels = readback
                .try_collect(51)
                .expect("sky readback")
                .expect("completed pixels");
            let sky = &pixels[..128 * 16 * 4];
            assert!(sky.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
            assert!(
                sky.as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| u16::from(p[2]) > u16::from(p[0]) + 8)
            );
            captures.push(pixels);
        }
        assert_eq!(
            captures[0], captures[1],
            "cached GPU ambient survives CPU frame updates"
        );
        let centre = (35 * 128 + 64) * 4;
        assert!(
            captures[0][centre..centre + 3]
                .iter()
                .all(|channel| *channel > 8),
            "the Sun-facing-away neutral material receives diffuse sky light"
        );
        assert!(
            captures[2][centre] < captures[0][centre],
            "intensity changes refresh irradiance even with cached unit sky LUT"
        );
        let blue = |picture: &[u8]| u32::from(picture[(4 * 128 + 8) * 4 + 2]);
        assert!(
            blue(&captures[4]) > blue(&captures[0]) + 20,
            "a brighter sky is seen brighter"
        );
        let lift = captures[4][centre].abs_diff(captures[0][centre]);
        assert!(lift < 6, "and lights a wall as before: {lift}");
        let changed = captures[0]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(captures[3].as_chunks::<4>().0.iter())
            .filter(|(a, b)| a[..3] != b[..3])
            .count();
        assert!(changed > 4_000, "live Sun must change the sky broadly");
    });
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn aerial_transport_changes_a_distant_surface_in_the_live_forward_pass() {
    use crate::capabilities::DeviceCapabilities;
    use crate::synthetic::{
        FrameLighting, OffscreenTarget, PreparedSynthetic, SyntheticScene, SyntheticView,
    };

    pollster::block_on(async {
        let Some(crate::test_device::Opened {
            gpu: test_gpu,
            device,
            queue,
            ..
        }) = crate::test_device::open(
            "aerial_transport_changes_a_distant_surface_in_the_live_forward_pass",
            None,
            crate::capabilities::DeviceProfile::Portable,
            &crate::capabilities::DeviceRestriction {
                features: Some(wgpu::Features::empty()),
                ..Default::default()
            },
        )
        else {
            return;
        };
        let adapter = test_gpu.adapter.clone();
        #[cfg(target_os = "macos")]
        assert_eq!(adapter.get_info().backend, wgpu::Backend::Metal);
        let capabilities = DeviceCapabilities::capture(&adapter, &device, 52);
        // A 2 km observer can see the 10 km target over the curved ground;
        // a ground-level observer cannot, so its aerial integral stops early.
        let atmosphere = AtmosphereFrame::new([0.0, 0.6, -0.8], 127_000.0, [1.0; 3], 2_000.0, 1)
            .expect("fixed noon atmosphere");
        let mut centres = Vec::new();
        for distance in [100.0_f32, 10_000.0] {
            let mut scene = SyntheticScene::grid(1).expect("one neutral target");
            let scale = distance * 0.15;
            scene.instances[0].current = [
                [scale, 0.0, 0.0, 0.0],
                [0.0, scale, 0.0, 0.0],
                [0.0, 0.0, scale, 0.0],
                [0.0, 0.0, -distance, 1.0],
            ];
            scene.instances[0].previous = scene.instances[0].current;
            scene.instances[0].normal = [
                [1.0 / scale, 0.0, 0.0, 0.0],
                [0.0, 1.0 / scale, 0.0, 0.0],
                [0.0, 0.0, 1.0 / scale, 0.0],
            ];
            scene.materials[0].base_rgba = [0.8, 0.7, 0.6, 1.0];
            scene.view = SyntheticView::perspective(
                [0.0, 0.0, 2.0],
                [0.0, 0.0, -1.0],
                [0.0, 1.0, 0.0],
                1.4,
                2.0,
                0.1,
                50_000.0,
            )
            .expect("distant view");
            let mut prepared = PreparedSynthetic::prepare_with_capabilities(
                &capabilities,
                &queue,
                &scene,
                FrameLighting::Atmosphere(atmosphere),
                1.0 / 16_000.0,
            )
            .await
            .expect("aerial scene");
            let target = OffscreenTarget::new(&device, &prepared, 128, 64).expect("aerial target");
            let mut readback = target.readback(&device);
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            prepared
                .encode_with_readback(&mut encoder, 52, &target, None, &mut readback)
                .expect("aerial graph execution");
            let submission = queue.submit([encoder.finish()]);
            prepared.commit_frame();
            device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(submission),
                    timeout: Some(std::time::Duration::from_secs(20)),
                })
                .expect("aerial GPU completion");
            let pixels = readback
                .try_collect(52)
                .expect("aerial readback")
                .expect("mapped pixels");
            let horizon = &pixels[(32 * 128 + 24) * 4..][..3];
            assert!(
                u16::from(horizon[0]) < 2 * u16::from(horizon[1]),
                "the high Sun must not create a red band on the horizon: {horizon:?}"
            );
            let sun = &pixels[(3 * 128 + 64) * 4..][..3];
            assert!(
                sun.iter().all(|channel| *channel > 200),
                "the filtered solar disk must remain visible: {sun:?}"
            );
            if let Some(directory) = std::env::var_os("THRUM_G3S_AERIAL_CAPTURE_DIR") {
                let directory = std::path::PathBuf::from(directory);
                std::fs::create_dir_all(&directory).expect("aerial capture directory");
                thrum_test_support::ppm::write(
                    directory.join(format!("aerial-{distance:.0}.ppm")),
                    [128, 64],
                    &pixels,
                    thrum_test_support::ppm::Pixels::Rgba8,
                )
                .expect("aerial visual capture");
            }
            centres.push(pixels[(32 * 128 + 64) * 4..(32 * 128 + 64) * 4 + 3].to_vec());
        }
        let near = &centres[0];
        let far = &centres[1];
        assert!(
            far[2] > near[2] + 4,
            "aerial distance must add blue sky radiance to the neutral forward surface: near={near:?}, far={far:?}"
        );
        assert!(
            i16::from(far[2]) - i16::from(far[0]) > i16::from(near[2]) - i16::from(near[0]) + 4,
            "aerial distance must increase the blue tint: near={near:?}, far={far:?}"
        );
    });
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn orthographic_sky_keeps_a_finite_solar_disk() {
    use crate::capabilities::DeviceCapabilities;
    use crate::synthetic::{FrameLighting, OffscreenTarget, PreparedSynthetic, SyntheticScene};

    pollster::block_on(async {
        let Some(crate::test_device::Opened {
            gpu: test_gpu,
            device,
            queue,
            ..
        }) = crate::test_device::open(
            "orthographic_sky_keeps_a_finite_solar_disk",
            None,
            crate::capabilities::DeviceProfile::Portable,
            &crate::capabilities::DeviceRestriction {
                features: Some(wgpu::Features::empty()),
                ..Default::default()
            },
        )
        else {
            return;
        };
        let adapter = test_gpu.adapter.clone();
        #[cfg(target_os = "macos")]
        assert_eq!(adapter.get_info().backend, wgpu::Backend::Metal);
        let capabilities = DeviceCapabilities::capture(&adapter, &device, 53);
        let mut scene = SyntheticScene::grid(1).expect("orthographic fixture");
        scene.instances[0].current[3][0] = 10.0;
        scene.instances[0].previous = scene.instances[0].current;
        let frame =
            AtmosphereFrame::new([0.007_812_5, 0.007_812_5, 1.0], 127_000.0, [1.0; 3], 2.0, 1)
                .expect("Sun aligned with the view");
        let mut prepared = PreparedSynthetic::prepare_with_capabilities(
            &capabilities,
            &queue,
            &scene,
            FrameLighting::Atmosphere(frame),
            1.0 / 16_000.0,
        )
        .await
        .expect("orthographic sky pipeline");
        let target = OffscreenTarget::new(&device, &prepared, 32, 32).expect("orthographic target");
        let mut readback = target.readback(&device);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        prepared
            .encode_with_readback(&mut encoder, 53, &target, None, &mut readback)
            .expect("orthographic graph execution");
        let submission = queue.submit([encoder.finish()]);
        prepared.commit_frame();
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(std::time::Duration::from_secs(20)),
            })
            .expect("orthographic GPU completion");
        let pixels = readback
            .try_collect(53)
            .expect("orthographic readback")
            .expect("mapped pixels");
        let centre = &pixels[(15 * 32 + 16) * 4..][..3];
        assert!(
            centre[0] > 200 && centre[1] > 150,
            "aligned orthographic Sun must light sky without undefined coverage: {centre:?}"
        );
    });
}
