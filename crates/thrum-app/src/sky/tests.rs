use std::sync::{Arc, Mutex};

use thrum_controls::Controls;
use thrum_render::{
    capabilities::{DeviceProfile, DeviceRecipe, OpenedDevice},
    runtime::FrameConfig,
};

#[cfg(not(target_arch = "wasm32"))]
use super::cooked_store;
use super::{
    Camera, DEFAULT_GROUND, Sky, SkyEdits, SkyGame,
    capture::{crc32, encode_png},
    ground_scene, kept_errors,
};
use thrum_asset_gpu::CookedStats;

const CAMERA: Camera = Camera::look_at([0.0, 1.7, 6.0], [0.0, 1.0, 0.0], 40.0);

#[test]
#[expect(
    clippy::cast_possible_truncation,
    reason = "compare the exact pre-change f64 to f32 alpha expression"
)]
fn a_ticking_sky_world_states_its_clock() {
    use std::time::Duration;
    use thrum_render::runtime::FrameWorld;
    let mut world = super::StillWorld {
        tick_duration: Some(Duration::from_millis(20)),
        ..super::StillWorld::default()
    };
    // 50 Hz, at tick 2 + half an interval. Literal phases include the bound.
    for (observation_ns, tick, phases) in [
        (50_000_000, 2, [0.5_f32, 1.0, 2.0, 3.0]),
        (60_000_000, 3, [0.0, 0.5, 1.5, 2.5]),
        // One nanosecond below a tick, the 50 ms lead rounds to the f32 bound.
        (79_999_999, 3, [0.999_999_94, 1.5, 2.5, 3.5]),
    ] {
        let observation = Duration::from_nanos(observation_ns);
        world.advance(observation).expect("scripted observation");
        assert!(world.is_interpolating());
        assert_eq!(world.source().tick, tick);
        assert_eq!(
            world.tick_due_time(),
            Some(Duration::from_millis(tick * 20))
        );
        for (lead_ms, expected) in [0, 10, 30, 50].into_iter().zip(phases) {
            let lead = Duration::from_millis(lead_ms);
            let phase = world.display_phase_at(lead);
            assert!((phase - expected).abs() < 1e-6);
            // Preserve the exact expression used before this change.
            let old_alpha =
                ((observation + lead).as_secs_f64() / 0.020 - tick as f64).clamp(0.0, 1.0) as f32;
            assert_eq!(
                world.presentation_alpha_at(lead).to_bits(),
                old_alpha.to_bits()
            );
            assert_eq!(phase.min(1.0).to_bits(), old_alpha.to_bits());
        }
    }
    let still = super::StillWorld::default();
    assert!(!still.is_interpolating());
    assert_eq!(still.tick_due_time(), None);
    assert_eq!(still.display_phase_at(Duration::from_millis(50)), 1.0);
    assert_eq!(still.presentation_alpha_at(Duration::ZERO), 1.0);
}

#[test]
fn a_game_owns_its_clock_and_the_default_kit_stays_still() {
    use std::time::Duration;
    use thrum_render::runtime::FrameWorld;
    let mut still = super::StillWorld::default();
    still.advance(Duration::from_secs(10)).expect("still");
    assert_eq!(still.source().tick, 0);
    assert_eq!(still.presentation_alpha_at(Duration::ZERO), 1.0);
    let mut world = super::StillWorld {
        tick_duration: Some(Duration::from_millis(20)),
        ..super::StillWorld::default()
    };
    assert_eq!(
        world
            .advance(Duration::from_millis(50))
            .expect("tick")
            .completed_ticks,
        2
    );
    assert_eq!(world.publication().expect("page").page.tick, 2);
    assert!((world.presentation_alpha_at(Duration::ZERO) - 0.5).abs() < 1e-6);
    assert!((world.presentation_alpha_at(Duration::from_millis(5)) - 0.75).abs() < 1e-6);
    assert_eq!(
        world
            .advance(Duration::from_millis(50))
            .expect("repeat")
            .completed_ticks,
        0
    );
    let mut other = super::StillWorld {
        tick_duration: Some(Duration::from_millis(20)),
        ..super::StillWorld::default()
    };
    other
        .advance(Duration::from_millis(20))
        .expect("independent world");
    assert_eq!(other.source().tick, 1);
    assert_eq!(world.source().tick, 2);
}

#[test]
fn a_hidden_ticking_kit_world_discards_the_partial_tick_and_holds_until_commit() {
    use std::time::Duration;
    use thrum_render::runtime::FrameWorld;
    let mut world = super::StillWorld {
        tick_duration: Some(Duration::from_millis(20)),
        ..super::StillWorld::default()
    };
    world.advance(Duration::from_millis(50)).expect("visible");
    world.pause();
    world.advance(Duration::from_secs(5)).expect("hidden");
    assert_eq!(world.source().tick, 2);
    assert_eq!(world.tick_due_time(), None);
    for lead in [Duration::ZERO, Duration::from_millis(50)] {
        assert_eq!(world.presentation_alpha_at(lead), 1.0);
        assert_eq!(world.display_phase_at(lead), 1.0);
    }
    assert!(!world.is_interpolating());
    world.resume(Duration::from_secs(6));
    for millis in [6000, 6005, 6010, 6019] {
        world.advance(Duration::from_millis(millis)).expect("shown");
        assert_eq!(world.source().tick, 2);
        assert!(!world.is_interpolating());
        assert_eq!(world.presentation_alpha_at(Duration::ZERO), 1.0);
        assert_eq!(world.display_phase_at(Duration::from_millis(50)), 1.0);
        assert_eq!(world.tick_due_time(), Some(Duration::from_secs(6)));
    }
    world
        .advance(Duration::from_millis(6020))
        .expect("new commit");
    assert_eq!(world.source().tick, 3);
    assert!(world.is_interpolating());
    assert_eq!(world.presentation_alpha_at(Duration::ZERO), 0.0);
    assert_eq!(world.tick_due_time(), Some(Duration::from_millis(6020)));
}

fn sky(elevation: f32, azimuth: f32) -> Sky {
    Sky {
        camera_epoch: 0,
        exposure_compensation_ev: 0.0,
        temporal_inputs: false,
        sun_elevation_degrees: elevation,
        sun_azimuth_degrees: azimuth,
        camera: CAMERA,
        exposure_zones: false,
    }
}

fn close(actual: [f32; 3], expected: [f32; 3]) -> bool {
    actual
        .into_iter()
        .zip(expected)
        .all(|(a, b)| (a - b).abs() < 1e-6)
}

#[test]
fn sun_bearing_is_clockwise_from_north_with_y_up() {
    assert!(close(sky(90.0, 0.0).toward_sun(), [0.0, 1.0, 0.0]));
    assert!(close(sky(0.0, 0.0).toward_sun(), [0.0, 0.0, -1.0]));
    assert!(close(sky(0.0, 90.0).toward_sun(), [1.0, 0.0, 0.0]));
    assert!(close(sky(0.0, 180.0).toward_sun(), [0.0, 0.0, 1.0]));
    let low = sky(-2.0, 270.0).toward_sun();
    assert!(low[1] < 0.0 && low[0] < -0.99);
}

#[test]
fn undrawable_skies_are_refused_by_field() {
    assert!(sky(25.0, 150.0).check().is_ok());
    assert!(
        sky(f32::NAN, 0.0)
            .check()
            .unwrap_err()
            .contains("sun_elevation")
    );
    assert!(sky(91.0, 0.0).check().is_err());
    assert!(
        sky(10.0, f32::INFINITY)
            .check()
            .unwrap_err()
            .contains("azimuth")
    );
    let mut high = sky(10.0, 0.0);
    high.camera.position[1] = 100_001.0;
    assert!(high.check().unwrap_err().contains("100 km"));
    let mut vertical = sky(10.0, 0.0);
    vertical.camera.target = [0.0, 0.0, 6.0];
    assert!(vertical.check().unwrap_err().contains("vertically"));
    let mut fisheye = sky(10.0, 0.0);
    fisheye.camera.vertical_fov_degrees = 179.0;
    assert!(fisheye.check().is_err());
}

#[test]
fn the_sun_and_camera_sample_one_endpoint_without_editing_the_next() {
    use super::{DisplayOverlay, FrameLighting, Reconstruction, STILL, SceneSource, SkyScene};
    let samples = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&samples);
    let game = SkyGame::new(Controls::new(), CAMERA, |_, _| {})
        .with_endpoint_aerosol(move |source, phase| {
            assert_eq!(source.tick, 8);
            recorded.lock().unwrap().push(phase);
            thrum_render::atmosphere::Aerosol::new(0.0001, phase).unwrap()
        })
        .with_endpoint_sky(|source, phase, sky| {
            assert_eq!(source.tick, 8);
            sky.camera.position[1] += phase;
            sky.sun_azimuth_degrees += 90.0;
        })
        .with_stars(&[[1., 0., 0., 1e-6]], |source, phase, sun| {
            assert_eq!(source.tick, 8);
            if phase >= 1. {
                assert!(close(sun, [0., 1., 0.]));
            } else {
                assert!(close(sun, [1., 0., 0.]));
            }
            [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]
        });
    let mut scene = SkyScene {
        stars: game.stars,
        sky: sky(0.0, 0.0),
        presentation_aerosol: game.presentation_aerosol,
        presentation_sky: game.presentation_sky,
        render_control: None,
        scene_controls: None,
        meter_medium: None,
        ground: false,
        nightglow: false,
        sky_overlay: None,
        overcast: false,
        reconstruction: Reconstruction::Off,
        overlay: DisplayOverlay::Off,
        look: super::Look::reference(),
    };
    let endpoint = super::SourceTick { tick: 8, ..STILL };
    for phase in [0.25, 0.75] {
        let view = scene.frame(endpoint, phase, [16, 9], None).unwrap();
        assert_eq!(view.view.camera_position()[1], CAMERA.position[1] + phase);
        let FrameLighting::Atmosphere(local) = view.lighting else {
            panic!("expected daylight")
        };
        assert!(close(local.toward_sun(), [1., 0., 0.]));
    }
    let published = sky(90., 0.).lighting(false).unwrap();
    let view = scene
        .frame(endpoint, 1.0, [16, 9], Some(published))
        .unwrap();
    let FrameLighting::Atmosphere(world) = view.lighting else {
        panic!("expected daylight")
    };
    assert_eq!(*samples.lock().unwrap(), [0.25, 0.75, 1.0]);
    assert!(close(world.toward_sun(), [0., 1., 0.]));
    // The look dresses the metered view: before the meter is set it could not say how it reads.
    let ground_meter = view.view;
    assert_eq!(ground_meter, ground_meter.with_sun_facing_meter(false));
    scene.look.meters_sun_facing = true;
    let faces_sun = scene
        .frame(endpoint, 1.0, [16, 9], Some(published))
        .unwrap()
        .view;
    assert_eq!(faces_sun, ground_meter.with_sun_facing_meter(true));
    assert_ne!(faces_sun, ground_meter);
}

#[test]
fn below_sea_level_view_preserves_eye_position_and_samples_valid_air() {
    let mut trough = sky(10.0, 0.0);
    trough.camera.position[1] = -0.25;
    assert_eq!(
        trough.camera.view([16, 9]).unwrap().camera_position()[1],
        -0.25
    );
    trough.check().unwrap();
    assert!(trough.lighting(false).is_ok());
}

#[test]
fn driven_camera_effects_are_refused_with_the_stage_and_kept() {
    use super::{CameraChainRequest, CameraEffects};
    let intensity = Arc::new(Mutex::new(0.08_f32));
    let game = |request| {
        let shared = Arc::clone(&intensity);
        SkyGame::new(Controls::new(), CAMERA, |_, _| {})
            .with_camera_chain(request)
            .with_camera_effects_driver(move |_| CameraEffects {
                bloom_intensity: *shared.lock().unwrap(),
            })
    };
    let mut unnamed = game(CameraChainRequest::NONE);
    assert_eq!(unnamed.update().3, None);
    let refusal = unnamed.refused_effects.as_deref().unwrap();
    assert!(refusal.contains("bloom"), "{refusal}");

    let mut named = game(CameraChainRequest::NONE.with_bloom());
    assert_eq!(named.update().3.map(|e| e.bloom_intensity), Some(0.08));
    assert_eq!(named.refused_effects, None);
    *intensity.lock().unwrap() = 1.5;
    assert_eq!(named.update().3, None);
    let refusal = named.refused_effects.as_deref().unwrap();
    assert!(refusal.contains("bloom"), "{refusal}");
    assert_eq!(named.look().camera_effects.bloom_intensity, 0.08);
    *intensity.lock().unwrap() = 0.1;
    assert_eq!(named.update().3.map(|e| e.bloom_intensity), Some(0.1));
    assert_eq!(named.refused_effects, None);
}

#[test]
fn update_sends_only_changed_drawable_skies() {
    let elevation = Arc::new(Mutex::new(25.0_f32));
    let shared = Arc::clone(&elevation);
    let mut game = SkyGame::new(Controls::new(), CAMERA, move |_, sky| {
        sky.sun_elevation_degrees = *shared.lock().unwrap();
    });
    let first = game.update();
    assert_eq!(first.0.map(|sky| sky.sun_elevation_degrees), Some(25.0));
    assert!(game.update().no_changes(), "an unchanged sky is not resent");
    *elevation.lock().unwrap() = f32::NAN;
    assert!(game.update().no_changes(), "a refused sky is not sent");
    assert_eq!(
        game.sky.sun_elevation_degrees, 25.0,
        "the previous sky is kept"
    );
    assert!(game.refused.is_some());
    *elevation.lock().unwrap() = 5.0;
    assert_eq!(
        game.update().0.map(|sky| sky.sun_elevation_degrees),
        Some(5.0)
    );
    assert!(game.refused.is_none());
    let merged = SkyEdits(Some(sky(1.0, 0.0)), Some(1.0), None, None).merge_edits(SkyEdits(
        None,
        Some(2.0),
        None,
        None,
    ));
    assert_eq!(merged.0, Some(sky(1.0, 0.0)));
    let merged = merged.merge_edits(SkyEdits(Some(sky(2.0, 0.0)), None, None, None));
    assert_eq!(merged.0, Some(sky(2.0, 0.0)));
    assert_eq!(merged.1.map(f32::to_bits), Some(2.0_f32.to_bits()));
}

#[test]
fn scene_controls_send_complete_accepted_values_and_ignore_replayed_revisions() {
    use thrum_controls::Value;

    let mut controls = Controls::new();
    let speed = controls
        .slider("wind.speed", "Wind", 0.0..=20.0)
        .add()
        .unwrap();
    let preset = controls.text("wind.preset", "Preset", "calm").unwrap();
    let rejected = Arc::new(Mutex::new(false));
    let sky_refusal = Arc::clone(&rejected);
    let received = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&received);
    let mut game = SkyGame::new(controls, CAMERA, move |_, sky| {
        sky.sun_elevation_degrees = if *sky_refusal.lock().unwrap() {
            f32::NAN
        } else {
            30.0
        };
    })
    .with_scene_controls(&["wind.preset", "wind.speed"], move |snapshot, _| {
        sink.lock().unwrap().push((
            snapshot.revision(),
            snapshot.value(preset.id()).cloned(),
            snapshot.value(speed.id()).cloned(),
        ));
    })
    .unwrap();

    let initial = game.update();
    game.controls.set(speed, 4.0).unwrap();
    *rejected.lock().unwrap() = true;
    assert!(game.update().no_changes());
    *rejected.lock().unwrap() = false;
    let first_edit = game.update();
    assert!(first_edit.0.is_none(), "water-only edit");
    game.controls.set_text(preset, "trade").unwrap();
    let second_edit = game.update();
    let merged = first_edit.clone().merge_edits(second_edit.clone());
    let newest = merged.2.unwrap();
    assert_eq!(
        second_edit.merge_edits(first_edit).2.unwrap().revision(),
        newest.revision(),
    );
    let initial = initial.2.unwrap();
    let mut sink = game.scene_controls.as_mut().unwrap().sink.take().unwrap();
    sink.apply(&initial, &game.sky);
    sink.apply(&newest, &game.sky);
    sink.apply(&newest, &game.sky);
    sink.apply(&initial, &game.sky);
    let received = received.lock().unwrap();
    assert_eq!(received.len(), 2);
    assert_eq!(
        received[1],
        (
            newest.revision(),
            Some(Value::Text("trade".to_owned())),
            Some(Value::Number(4.0)),
        )
    );
}

#[test]
fn png_is_a_valid_stored_rgb_image() {
    // The CRC of an empty IEND chunk is fixed by the PNG specification.
    assert_eq!(crc32(b"IEND"), 0xAE42_6082);
    let rgba: Vec<u8> = (0_u8..3 * 2 * 4).map(|value| value * 10).collect();
    let png = encode_png([3, 2], &rgba).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[12..16], b"IHDR");
    assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 3);
    assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 2);
    assert_eq!(&png[24..29], &[8, 2, 0, 0, 0]);
    assert_eq!(&png[png.len() - 12..], b"\0\0\0\0IEND\xAE\x42\x60\x82");
    // Inflate the single stored block and compare each filtered scanline with the input.
    let idat = 8 + 25;
    assert_eq!(&png[idat + 4..idat + 8], b"IDAT");
    let zlib = &png[idat + 8..];
    assert_eq!((zlib[0], zlib[1], zlib[2]), (0x78, 0x01, 1));
    let length = usize::from(u16::from_le_bytes([zlib[3], zlib[4]]));
    assert_eq!(length, 2 * (1 + 3 * 3));
    let raw = &zlib[7..7 + length];
    for (row, line) in raw.chunks(10).enumerate() {
        assert_eq!(line[0], 0);
        for column in 0..3 {
            let source = &rgba[(row * 3 + column) * 4..][..3];
            assert_eq!(&line[1 + column * 3..][..3], source);
        }
    }
    assert!(encode_png([3, 3], &rgba).is_err());
    assert!(encode_png([0, 2], &[]).is_err());
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn missing_or_uncooked_stores_name_the_next_step() {
    let unset = cooked_store(None).unwrap_err();
    assert!(unset.contains("THRUM_ASSET_STORE is not set"), "{unset}");
    assert!(unset.contains("./dev scene"), "{unset}");
    let scratch = thrum_test_support::Scratch::new("sky-store");
    let root = scratch.path().to_path_buf();
    let empty = cooked_store(Some(root.clone().into_os_string())).unwrap_err();
    assert!(empty.contains("has no HEAD"), "{empty}");
    std::fs::write(root.join("HEAD"), b"1").unwrap();
    assert_eq!(
        cooked_store(Some(root.clone().into_os_string())),
        Ok(root.clone())
    );
}

#[test]
fn the_ground_is_one_wide_slab_with_its_top_at_zero() {
    let scene = ground_scene(Some(DEFAULT_GROUND), &[]).unwrap();
    let slab = &scene.instances[0];
    assert!(slab.is_active(), "the ground row is active");
    let top = slab.current[3][1] + slab.current[1][1];
    assert!(top.abs() < 1e-6, "top face at {top}");
    assert!(
        slab.current[0][0] >= 1_000.0,
        "the ground reaches toward the horizon"
    );
    assert!(
        (slab.current[2][2] - slab.current[0][0]).abs() < 1e-3,
        "and is square"
    );
    assert_eq!(scene.materials[0].base_rgba[..3], DEFAULT_GROUND);
    assert!(!ground_scene(None, &[]).unwrap().instances[0].is_active());
    let message = ground_scene(Some([0.2, 1.5, 0.1]), &[])
        .unwrap_err()
        .to_string();
    assert!(message.contains("within 0–1"), "{message}");
}

/// Render `game` offscreen at 160×90 for three frames; fail on any wgpu validation error.
fn render(gpu: &thrum_test_support::Gpu, mut game: SkyGame) -> Vec<u8> {
    pollster::block_on(async {
        let OpenedDevice {
            queue,
            capabilities,
            watch,
            ..
        } = DeviceRecipe {
            profile: DeviceProfile::Portable,
            ..Default::default()
        }
        .open_admitted(&gpu.instance, &gpu.adapter)
        .await
        .expect("device");
        let extent = [160, 90];
        let mut host = game
            .build_host(
                &capabilities,
                &queue,
                FrameConfig {
                    render_extent: extent,
                    surface: None,
                },
            )
            .await
            .unwrap();
        let mut pixels = Vec::new();
        for _ in 0..3 {
            pixels = host.capture_pixels().unwrap();
        }
        game.drain_completed(&mut host).unwrap();
        assert_eq!(pixels.len(), 160 * 90 * 4);
        assert_eq!(watch.uncaptured_error(), None);
        pixels
    })
}

/// Mean of one channel over rows `rows` of a 160-pixel-wide RGBA image.
fn mean(pixels: &[u8], rows: std::ops::Range<usize>, channel: usize) -> f64 {
    let band = &pixels[rows.start * 160 * 4..rows.end * 160 * 4];
    let pixels = band.as_chunks::<4>().0;
    pixels
        .iter()
        .map(|pixel| f64::from(pixel[channel]))
        .sum::<f64>()
        / pixels.len() as f64
}

/// The sky above and the ground below the horizon: with no ground the scene has one inactive
/// instance row, so every pass (Sun shadow cascades, light clusters, forward, history and
/// display) also runs with zero active rows.
#[test]
fn the_sky_and_ground_render_through_every_pass() {
    let Some(gpu) = thrum_test_support::gpu(
        "the_sky_and_ground_render_through_every_pass",
        Some(wgpu::Backend::Metal),
    ) else {
        return;
    };
    let sun = |_: &Controls, sky: &mut Sky| {
        sky.sun_elevation_degrees = 25.0;
        sky.sun_azimuth_degrees = 150.0;
    };
    let bare = render(
        &gpu,
        SkyGame::new(Controls::new(), CAMERA, sun)
            .with_look(super::Look::reference())
            .with_ground(None),
    );
    // The upper rows are daylit sky: bright and bluer than red.
    assert!(mean(&bare, 0..10, 2) > 60.0, "sky is lit");
    assert!(
        mean(&bare, 0..10, 2) > mean(&bare, 0..10, 0),
        "daylit sky is bluer than red"
    );
    // The grounded scene also asks for screen-space ambient occlusion, which the prepared
    // scene resolves and the completed frames report.
    let occluded = SkyGame::new(Controls::new(), CAMERA, sun)
        .with_look(super::Look::reference())
        .with_ambient_occlusion(super::AmbientOcclusionRequest::Radius {
            metres: 0.5,
            preferred: super::AmbientOcclusionMethod::ScreenSpace,
        })
        .unwrap();
    let observer = occluded.observe_ambient_occlusion();
    let look = occluded.observe_look();
    assert_eq!(look.resolved(), None);
    let grounded = render(&gpu.fresh_adapter(), occluded);
    let report = observer.report();
    let resolved = look.resolved().expect("a prepared scene").to_string();
    assert!(
        resolved.contains("occlusion screen-space, bounced light off"),
        "{resolved}"
    );
    assert!(report.prepared);
    assert_eq!(
        report.selection.method,
        Some(super::AmbientOcclusionMethod::ScreenSpace)
    );
    assert_eq!(report.selection.radius, Some(0.5));
    assert!(
        mean(&grounded, 0..10, 2) > 60.0,
        "the sky stays lit above the ground"
    );
    // The lowest rows look down at the ground, lit and warmer than the blue sky.
    let (red, blue) = (mean(&grounded, 80..90, 0), mean(&grounded, 80..90, 2));
    assert!(red > 30.0, "the ground is lit: red mean {red}");
    assert!(
        red > blue,
        "the default ground is earth-coloured: {red} vs {blue}"
    );
    assert!(
        (red - mean(&bare, 80..90, 0)).abs() > 5.0,
        "the ground replaces the sky's planet surface"
    );
}

#[test]
fn loader_failures_after_the_first_draw_are_reported_once_with_the_kept_generation() {
    let mut stats = CookedStats::default();
    let mut shown = 0;
    let fail = |stats: &mut CookedStats, error: &str| {
        stats.errors.push(error.to_owned());
        stats.failures += 1;
    };
    fail(&mut stats, "generation 1: unreadable");
    assert!(
        kept_errors(&stats, &mut shown).is_empty(),
        "the status reports it"
    );
    stats.drawn = Some(2);
    assert_eq!(kept_errors(&stats, &mut shown), []);
    fail(&mut stats, "generation 3: asset unavailable");
    fail(&mut stats, "generation 4: asset unavailable");
    assert_eq!(
        kept_errors(&stats, &mut shown),
        [
            (2, "generation 3: asset unavailable".to_owned()),
            (2, "generation 4: asset unavailable".to_owned())
        ]
    );
    assert!(
        kept_errors(&stats, &mut shown).is_empty(),
        "each is reported once"
    );
    // A failure in the same poll as the first draw, but before it, is not reported as kept.
    let mut late = CookedStats::default();
    let mut late_shown = 0;
    fail(&mut late, "generation 1: unreadable");
    late.failures_before_first_draw = late.failures;
    late.drawn = Some(2);
    assert_eq!(kept_errors(&late, &mut late_shown), []);
    // The bounded list dropped its oldest entry: only the new one is reported.
    stats.errors.remove(0);
    fail(&mut stats, "generation 5: asset unavailable");
    assert_eq!(
        kept_errors(&stats, &mut shown),
        [(2, "generation 5: asset unavailable".to_owned())]
    );
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn fixed_update_timing_encloses_only_the_batch_that_ran() {
    use std::time::{Duration, Instant};
    use thrum_render::runtime::FrameWorld;

    let stamps = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&stamps);
    let step = Duration::from_millis(20);
    let mut game = SkyGame::new(Controls::new(), CAMERA, |_, _| {})
        .with_tick_duration(step)
        .unwrap()
        .with_fixed_update(move |tick, _| {
            if tick > 0 {
                sink.lock().unwrap().push(Instant::now());
            }
        });
    let mut world = game.take_world();
    let before = Instant::now();
    let batch = world.advance(step * 12).unwrap();
    let outer = before.elapsed();
    let stamps = stamps.lock().unwrap();
    assert_eq!(stamps.len(), 12);
    assert!(batch.tick_cpu >= stamps[11].duration_since(stamps[0]));
    assert!(batch.tick_cpu <= outer);
    drop(stamps);
    let held = world.advance(step * 12 + step / 2).unwrap();
    assert_eq!(held.tick_cpu, Duration::ZERO);
    assert_eq!(held.completed_ticks, 0);
}

#[test]
fn fixed_update_endpoint_tracks_every_committed_tick_and_preserves_the_old_hook() {
    use std::time::Duration;
    use thrum_render::runtime::FrameWorld;

    let step = Duration::from_millis(20);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&calls);
    let mut game = SkyGame::new(Controls::new(), CAMERA, |_, _| {})
        .with_tick_duration(step)
        .unwrap()
        .with_fixed_update_endpoint(move |endpoint, step| {
            sink.lock().unwrap().push((endpoint, step));
        });
    let mut world = game.take_world();
    assert_eq!(calls.lock().unwrap().as_slice(), &[(world.source(), step)]);
    assert_eq!(world.advance(step * 3).unwrap().completed_ticks, 3);
    let publication = world.publication().unwrap();
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 4);
    for (tick, (endpoint, duration)) in (0..=3).zip(calls.iter().copied()) {
        assert_eq!(endpoint.tick, tick);
        assert_eq!(endpoint.epoch, publication.id.epoch.0);
        assert_eq!(endpoint.timeline, publication.timeline);
        assert_eq!(duration, step);
    }

    let old_calls = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&old_calls);
    let mut game = SkyGame::new(Controls::new(), CAMERA, |_, _| {})
        .with_tick_duration(step)
        .unwrap()
        .with_fixed_update(move |tick, step| sink.lock().unwrap().push((tick, step)));
    game.take_world().advance(step * 3).unwrap();
    assert_eq!(
        *old_calls.lock().unwrap(),
        [(0, step), (1, step), (2, step), (3, step)]
    );
}

#[test]
fn a_new_scene_has_the_standard_look_and_each_call_changes_one_field() {
    use super::{Aerosol, CameraChainRequest, Look, ReflectionsRequest, Sampling};
    let game = || SkyGame::new(Controls::new(), CAMERA, |_, _| {});
    assert_eq!(game().look(), Look::standard());
    assert!(game().sky.temporal_inputs, "edits keep the look's history");
    let edited = game()
        .with_reflections(ReflectionsRequest::Off)
        .with_air(Aerosol::HAZY)
        .with_land_colour([0.6, 0.5, 0.3])
        .with_camera_chain(CameraChainRequest::NONE)
        .with_temporal_sampling(false);
    let mut expected = Look {
        reflections: ReflectionsRequest::Off,
        air: Some(Aerosol::HAZY),
        ground: Some([0.6, 0.5, 0.3]),
        camera_chain: CameraChainRequest::NONE,
        sampling: Sampling::Spatial,
        ..Look::standard()
    };
    expected.camera_effects.bloom_intensity = 0.0;
    assert_eq!(edited.look(), expected, "leaving bloom out turns it off");
    let bare = edited.with_look(Look::reference());
    assert_eq!(bare.look(), Look::reference());
    assert!(!bare.sky.temporal_inputs);
}

#[test]
fn a_camera_jump_is_a_cut_and_ordinary_motion_is_not() {
    let camera = |position, target| Camera::look_at(position, target, 50.0);
    let from = camera([0.0, 2.0, 0.0], [0.0, 2.0, -10.0]);
    assert!(!from.cuts_to(&from));
    assert!(!from.cuts_to(&camera([5.0, 2.0, 0.0], [5.0, 2.0, -10.0])));
    assert!(from.cuts_to(&camera([25.0, 2.0, 0.0], [25.0, 2.0, -10.0])));
    assert!(
        !from.cuts_to(&camera([0.0, 2.0, 0.0], [7.0, 2.0, -10.0])),
        "35 degrees"
    );
    assert!(from.cuts_to(&camera([0.0, 2.0, 0.0], [10.0, 2.0, -1.0])));
}

#[test]
fn ambient_occlusion_takes_any_request_and_refuses_unusable_radii() {
    use super::{AmbientOcclusionMethod, AmbientOcclusionRequest};
    use crate::GameError;
    let game = SkyGame::new(Controls::new(), CAMERA, |_, _| {});
    for metres in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let request = AmbientOcclusionRequest::Radius {
            metres,
            preferred: AmbientOcclusionMethod::ScreenSpace,
        };
        let refused = SkyGame::new(Controls::new(), CAMERA, |_, _| {})
            .with_ambient_occlusion(request)
            .err();
        assert!(
            matches!(refused, Some(GameError::InvalidScene(_))),
            "{metres} m"
        );
    }
    let request = AmbientOcclusionRequest::Radius {
        metres: 0.6,
        preferred: AmbientOcclusionMethod::Traced,
    };
    let game = game.with_ambient_occlusion(request).unwrap();
    assert_eq!(game.ambient_occlusion(), request);
    let off = SkyGame::new(Controls::new(), CAMERA, |_, _| {})
        .with_ambient_occlusion(AmbientOcclusionRequest::Off)
        .unwrap();
    assert_eq!(off.ambient_occlusion(), AmbientOcclusionRequest::Off);
}

#[cfg(target_os = "macos")]
#[test]
fn ambient_occlusion_asks_for_ray_queries_and_apple_tile_only_when_traced() {
    use super::{AmbientOcclusionMethod, AmbientOcclusionRequest};
    use crate::Game;
    use thrum_render::capabilities::{HardwareFeature, HardwareRequest};
    let with = |request| {
        SkyGame::new(Controls::new(), CAMERA, |_, _| {})
            .with_look(super::Look::reference())
            .with_ambient_occlusion(request)
            .unwrap()
    };
    for request in [
        AmbientOcclusionRequest::Off,
        AmbientOcclusionRequest::Radius {
            metres: 0.5,
            preferred: AmbientOcclusionMethod::ScreenSpace,
        },
    ] {
        let game = with(request);
        assert_eq!(game.hardware_requests(), []);
        assert_eq!(game.prefer_apple_tile_with(), []);
    }
    let traced = with(AmbientOcclusionRequest::Radius {
        metres: 0.5,
        preferred: AmbientOcclusionMethod::Traced,
    });
    assert_eq!(
        traced.hardware_requests(),
        &[HardwareRequest {
            feature: HardwareFeature::RayQuery,
            required: false,
        }]
    );
    assert_eq!(
        traced.prefer_apple_tile_with(),
        &[HardwareFeature::RayQuery]
    );
}

#[test]
fn ambient_occlusion_gpu_duration_sums_only_the_active_methods_passes() {
    use super::ambient::{SCREEN_SPACE_PASSES, TRACED_PASSES, sum_passes};
    use super::{AmbientOcclusionMethod, ambient_occlusion_gpu_ns};
    let mut passes: Vec<(&str, f64)> = vec![("opaque forward", 900.0), ("tone", 50.0)];
    passes.extend(SCREEN_SPACE_PASSES.iter().map(|name| (*name, 10.0)));
    passes.extend(TRACED_PASSES.iter().map(|name| (*name, 100.0)));
    assert_eq!(sum_passes(None, passes.iter().copied()), 0.0);
    assert_eq!(
        sum_passes(
            Some(AmbientOcclusionMethod::ScreenSpace),
            passes.iter().copied()
        ),
        50.0
    );
    // A small extent runs no second coarse mip.
    assert_eq!(
        sum_passes(
            Some(AmbientOcclusionMethod::ScreenSpace),
            passes
                .iter()
                .copied()
                .filter(|(name, _)| *name != "screen-space occlusion depth mip 2")
        ),
        40.0
    );
    assert_eq!(
        sum_passes(Some(AmbientOcclusionMethod::Traced), passes.iter().copied()),
        300.0
    );
    // Untimed and faulted frames report no duration.
    let mut sample = crate::profile::test_frames::sample(4);
    assert_eq!(ambient_occlusion_gpu_ns(&sample), None);
    sample.timing_fault = true;
    assert_eq!(ambient_occlusion_gpu_ns(&sample), None);
}

#[test]
fn ambient_occlusion_observer_reports_prepared_then_completed_frames() {
    use super::{
        AmbientOcclusionMethod, AmbientOcclusionRequest, AmbientOcclusionSelection,
        RayStructureSelection,
    };
    let game = SkyGame::new(Controls::new(), CAMERA, |_, _| {});
    let observer = game.observe_ambient_occlusion();
    assert!(!observer.report().prepared);
    let selection = AmbientOcclusionSelection {
        requested: AmbientOcclusionRequest::Radius {
            metres: 0.5,
            preferred: AmbientOcclusionMethod::Traced,
        },
        radius: Some(0.5),
        method: Some(AmbientOcclusionMethod::ScreenSpace),
        fallback: Some(RayStructureSelection::MissingRayQuery),
    };
    game.ambient_observer.prepared(selection);
    let report = observer.report();
    assert!(report.prepared);
    assert_eq!(report.selection, selection);
    assert_eq!(
        (report.completed, report.ao_gpu_ns, report.frames),
        (None, None, 0)
    );
    let mut sample = crate::profile::test_frames::sample(7);
    sample.ambient_occlusion = selection;
    game.ambient_observer.completed(&sample);
    let report = observer.report();
    assert_eq!(
        (report.completed, report.ao_gpu_ns, report.frames),
        (Some(7), None, 1)
    );
}
