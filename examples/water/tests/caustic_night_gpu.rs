//! Observe the ordinary Metal passes, receiver field and signed shaft correction
//! over dusk, a quiet night, a quality change, and an off-cadence sunrise.
#[cfg(target_os = "macos")]
mod receiver;

thrum_test_support::macos_gpu_test! {
fn a_dark_window_sleeps_and_the_first_sunlit_submission_refreshes_it() {
    use crate::support::{
        half_value,
        optics::{EXTENT, Rig, attach, camera, water_with_spectrum},
    };
    use thrum_render::{
        atmosphere::AtmosphereFrame, capabilities::DeviceCapabilities, synthetic::FrameLighting,
    };
    use thrum_sea_model::{Cascade, Spectrum};
    use thrum_test_support::readback::{Mip, texture};
    use thrum_water::{Optics, Profile};

    let Some(gpu) = thrum_test_support::gpu("dusk and dawn", Some(wgpu::Backend::Metal)) else {
        return;
    };
    let (device, queue) = gpu.device(
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    );
    let caps = DeviceCapabilities::capture(&gpu.adapter, &device, 1);
    let light = |y| {
        FrameLighting::Atmosphere(
            AtmosphereFrame::new([0.3, y, 0.5], 80_000.0, [1.0; 3], 1.0, 1).expect("Sun"),
        )
    };
    let view = camera([0.0, -0.75, 0.0], [0.0, -1.7, 1.0], 0.7, 1.0);
    let spectrum = Spectrum {
        long: Vec::new(),
        cascades: [
            Cascade::new(160., &[]).unwrap(),
            Cascade::new(37., &[]).unwrap(),
            Cascade::new(9., &[(3, 0, 0.0018, 0.), (0, 3, 0.00045, 0.7)]).unwrap(),
        ],
        tail_slope_variance: 0.0,
    };
    let mut water = water_with_spectrum(
        Some((-4., [-12.; 2], 24.)),
        Profile {
            caustics: true,
            shafts: true,
            optics: Some(Optics::default()),
            underwater: true,
            ..Profile::default()
        },
        spectrum.clone(),
    );
    let ladder = water.tap_caustics();
    let shafts = water.tap_shafts();
    let mut rig = Rig::with_scene(
        (device, queue, caps),
        &view,
        light(0.7),
        &[],
        None,
        EXTENT,
        |scene| scene.sun_path = water.sun_path_provider(),
    );
    attach(&mut rig, water);
    let frame = |rig: &mut Rig, y, rungs: usize| {
        // Normal solar motion preserves history. Test the cut separately.
        rig.host.continuous_source_mut().light = light(y);
        let sample = rig.frame();
        let passes = sample.gpu_pass_ns.as_ref().expect("Metal timings").passes();
        let names = passes
            .iter()
            .filter(|p| p.name.contains("caustic"))
            .map(|p| &p.name)
            .collect::<Vec<_>>();
        assert_eq!(
            names
                .iter()
                .filter(|s| s.contains("water caustic rung "))
                .count(),
            rungs,
            "{names:?}"
        );
        if rungs == 0 {
            assert!(names.is_empty(), "{names:?}");
        } else {
            for stage in [
                "caustic rays",
                "sum caustic",
                "blur water caustics",
                "caustic mip",
            ] {
                assert!(
                    names.iter().any(|name| name.contains(stage)),
                    "{stage} in {names:?}"
                );
            }
        }
    };
    let contrast = |rig: &Rig| {
        let image = ladder.texture().expect("bed light");
        let bytes = texture(
            &rig.device,
            &rig.queue,
            &image,
            Mip::level(0),
            0..512 * 512 * 8,
        );
        bytes
            .as_chunks::<8>()
            .0
            .iter()
            .map(|b| {
                let intensity = half_value(u16::from_le_bytes([b[0], b[1]]));
                assert!(intensity.is_finite());
                (intensity - 1.0).abs()
            })
            .fold(0.0_f32, f32::max)
    };
    let dark = |rig: &Rig| {
        assert!(contrast(rig) < 0.0001);
        let image = shafts.texture().expect("signed shafts");
        let mid =
            8 * (u64::from(EXTENT[1] / 6) * u64::from(image.width()) + u64::from(EXTENT[0] / 6));
        let b = texture(&rig.device, &rig.queue, &image, Mip::level(0), mid..mid + 8);
        for c in b[..6].as_chunks::<2>().0 {
            assert_eq!(u16::from_le_bytes([c[0], c[1]]) & 0x7fff, 0);
        }
    };
    frame(&mut rig, 0.7, 13);
    assert!(contrast(&rig) > 0.01);
    frame(&mut rig, 0.0, 13);
    dark(&rig);
    for _ in 0..10 {
        frame(&mut rig, -0.17, 0);
    }
    dark(&rig);
    rig.host.set_quality_knob("water.caustic_rungs", 9).unwrap();
    rig.host
        .set_quality_knob("water.caustic_cadence", 4)
        .unwrap();
    frame(&mut rig, -0.21, 9);
    rig.host.invalidate_history();
    frame(&mut rig, -0.31, 9);
    for _ in 0..3 {
        frame(&mut rig, -0.31, 0);
    }
    dark(&rig);
    frame(&mut rig, 0.63, 9);
    assert!(contrast(&rig) > 0.01);
    for count in [0, 0, 9, 0, 0, 0, 9] {
        frame(&mut rig, 0.63, count);
    }
    receiver::check_tide(&mut rig, spectrum, light);
}
}
