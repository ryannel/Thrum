//! Observe the real camera cut over both shipped map selections.
#[cfg(target_os = "macos")]
use crate::support::{Fixture, island::with_cooked_island, river_store};

#[cfg(target_os = "macos")]
#[expect(
    clippy::cast_possible_truncation,
    reason = "a local XZ camera converted to render metres"
)]
fn observe(gpu: &thrum_test_support::Gpu, river: bool) {
    use thrum_app::sky::Camera;
    use thrum_test_support::readback::{Mip, texture};
    use water_scene::{
        island::{Wind, observe_rain},
        river::observe_river,
    };
    let tap = thrum_water::LensTap::default();
    let (game, report, map, xz) = if river {
        let scene =
            observe_river(Wind::Calm, Some(&river_store()), tap.clone()).expect("flow bands");
        (scene.game, scene.report, scene.map, [180., -42.5])
    } else {
        let (game, report, map, _) = observe_rain(Wind::Calm, tap.clone()).expect("rain yard");
        (game, report, map, [183., 5.])
    };
    let level = map.lock().expect("map").sample(xz).expect("wet").row.level as f32;
    let [x, z] = xz.map(|p| p as f32);
    let above = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let eye = std::sync::Arc::clone(&above);
    let game = game.with_presentation_camera(move |_| {
        let y = if eye.load(std::sync::atomic::Ordering::Relaxed) {
            level + 10.
        } else {
            level
        };
        Camera::look_at([x, y, z], [x, y, z + 1.], 74.)
    });
    let adapter = gpu.fresh_adapter();
    let (device, queue) = adapter.device(
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    );
    let caps =
        thrum_render::capabilities::DeviceCapabilities::capture(&adapter.adapter, &device, 1);
    let extent = [240, 144];
    let mut f = Fixture::prepare((device, queue, caps), extent, game, report);
    if !river {
        f.parameters(r#"{"rain.rate":60}"#);
    }
    f.warm_cooked();
    let mut running = false;
    for i in 0..10 {
        let sample = f.frame(2. + f64::from(i) / 60.);
        let r = f.report.lock().expect("water report");
        running |= if river {
            r.flow_bands_ran == Some(true)
        } else {
            r.rain_drops.is_some_and(|n| n[0] + n[1] > 0)
        };
        assert_eq!(
            r.underwater_admitted,
            Some(false),
            "frame {i} on river {river}"
        );
        assert!(tap.latest().is_none());
        let times = sample.gpu_pass_ns.as_ref().expect("Metal timings");
        for p in times.passes() {
            for name in [
                "water lens cut",
                "water lens coverage",
                "water lens medium rejection",
                "water Sun shafts",
            ] {
                assert!(
                    !p.name.contains(name),
                    "unexpected {} over river {river}",
                    p.name
                );
            }
        }
    }
    assert!(running, "no waves added for river {river}");
    above.store(false, std::sync::atomic::Ordering::Relaxed);
    f.host.invalidate_history();
    let split = f.frame(2. + 10. / 60.);
    assert_eq!(
        f.report.lock().expect("report").underwater_admitted,
        Some(true)
    );
    let times = split.gpu_pass_ns.as_ref().expect("Metal timings");
    for name in ["water lens cut", "water lens coverage"] {
        assert!(
            times.passes().iter().any(|p| p.name.contains(name)),
            "missing {name}"
        );
    }
    let (image, layer) = tap.latest().expect("submitted lens coverage");
    let bytes = texture(&f.device, &f.queue, &image, Mip::layer(0, layer), ..);
    let width = usize::try_from(image.width()).expect("width");
    let [w, h] = extent.map(|n| usize::try_from(n).expect("extent"));
    let wet = |x: usize, y: usize| {
        let start = 4 * (width * y + x);
        let value = f32::from_le_bytes(bytes[start..start + 4].try_into().expect("R32"));
        assert!(value.is_finite());
        value > 0.
    };
    let mut depths = Vec::new();
    for x in 0..w {
        let first = (0..h).position(|y| wet(x, y)).unwrap_or(h);
        assert!((first..h).all(|y| wet(x, y)), "coverage hole on column {x}");
        depths.push(first);
    }
    depths.sort_unstable();
    assert!(
        depths[w / 2] > h / 6 && depths[w / 2] < 5 * h / 6,
        "waterline on river {river}: {depths:?}"
    );
    if river {
        crate::window_grow_gpu::grow(&mut f, 2. + 11. / 60., true, true);
        let (image, _) = tap.latest().expect("resized split");
        assert_eq!([image.width(), image.height()], f.extent);
    }
}

thrum_test_support::macos_gpu_test! {
fn rain_on_lake_skips_and_splits(){
    let name="lens_admission_gpu::rain_on_lake_skips_and_splits";
    let Some(gpu)=thrum_test_support::gpu(name,Some(wgpu::Backend::Metal)) else{return;};
    with_cooked_island(name,||observe(&gpu,false));
}
}
thrum_test_support::macos_gpu_test! {
fn river_skips_and_splits(){
    let name="lens_admission_gpu::river_skips_and_splits";
    let Some(gpu)=thrum_test_support::gpu(name,Some(wgpu::Backend::Metal)) else{return;};
    with_cooked_island(name,||observe(&gpu,true));
}
}
