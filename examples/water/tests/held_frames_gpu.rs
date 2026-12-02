//! A held scene must render the same pixels on portable Metal, including after a history
//! reset and across independently prepared copies. Compare every frame, not settled pairs.

#[cfg(target_os = "macos")]
use crate::support::{Fixture, island::with_cooked_island};
#[cfg(target_os = "macos")]
use water_scene::island::{self, Wind};

thrum_test_support::macos_gpu_test! {
#[ignore = "long: 120 frames at eight views from each of two separately prepared Gale yards"]
fn gale_wet_provider_yard() {
    on_metal("gale_wet_provider_yard", |gpu| {
        let mut fixtures = [false, true].map(|provider| {
            let (game, report, _, _) =
                island::build_rain_ground(Wind::Gale, true, provider).expect("yard");
            let mut f = Fixture::portable_from_game(&gpu, [384, 216], game.with_temporal_sampling(false), report);
            f.parameters(r#"{"camera.island":0,"rain.rate":0,"rain.drying":0,"sun.elevation":8}"#);
            f
        });
        warm(&mut fixtures, true);
        for (f, registered) in fixtures.iter().zip([false, true]) {
            assert_eq!(f.host.scene_shader_source().expect("scene shader").contains("fn ground_wetness("), registered);
        }
        let views = [(0, 0, 0), (3, 0, 0), (6, 0, 0), (7, 0, 0), (12, 0, 0), (15, 0, 0), (18, 0, 0), (7, 155, 50)];
        holds(&mut fixtures, &views, 120);
    });
}
}

thrum_test_support::macos_gpu_test! {
#[ignore = "long: 60 frames from each of two Gale cost fixtures through the ordered 0, 6, 7 route"]
fn gale_cost_yard() {
    on_metal("gale_cost_yard", |gpu| {
        let mut fixtures = std::array::from_fn::<_, 2, _>(|_| {
            let (game, report, _, _) = island::build_rain_yard_cost(Wind::Gale, true).expect("cost yard");
            let mut f = Fixture::portable_from_game(&gpu, [384, 216], game.with_temporal_sampling(false), report);
            f.parameters(r#"{"camera.island":0,"sun.elevation":8}"#);
            f
        });
        warm(&mut fixtures, false);
        holds(&mut fixtures, &[(0, 0, 0), (6, 0, 0), (7, 0, 0)], 60);
    });
}
}

thrum_test_support::macos_gpu_test! {
#[ignore = "long: 120 held Gale frames on the plain island detect rare lake pixel changes"]
fn gale_plain_island() {
    on_metal("gale_plain_island", |gpu| {
        let (game, report, _) = island::build(Wind::Gale, true).expect("plain island");
        let fixture = Fixture::portable_from_game(&gpu, [384, 216], game.with_temporal_sampling(false), report);
        let mut fixtures = [fixture];
        warm(&mut fixtures, false);
        // The plain-island camera control's station 7 is LAKE_HIGH.
        holds(&mut fixtures, &[(7, 0, 0)], 120);
    });
}
}

#[cfg(target_os = "macos")]
fn on_metal(name: &str, body: impl FnOnce(thrum_test_support::Gpu)) {
    let name = format!("held_frames_gpu::{name}");
    let Some(gpu) = thrum_test_support::gpu(&name, Some(wgpu::Backend::Metal)) else {
        return;
    };
    with_cooked_island(&name, || body(gpu));
}

#[cfg(target_os = "macos")]
fn warm<const N: usize>(fixtures: &mut [Fixture; N], require_grass: bool) {
    let mut drawn = [false; N];
    thrum_test_support::wait::until(
        "cooked island at the shared warmup endpoint",
        std::time::Duration::from_secs(30),
        || {
            for (fixture, seen) in fixtures.iter_mut().zip(&mut drawn) {
                fixture.frame_without_timings(0.0);
                match fixture.game.poll_status() {
                    Some(thrum_app::sky::ContentStatus::Drawn(_)) => *seen = true,
                    Some(thrum_app::sky::ContentStatus::Failed(error)) => panic!("{error}"),
                    _ => {}
                }
            }
            (drawn.into_iter().all(|seen| seen)
                && (!require_grass
                    || fixtures.iter().all(|fixture| {
                        let pixels = fixture.image();
                        let grass = (60 * 384 + 32) * 4;
                        pixels[grass + 1].saturating_sub(pixels[grass + 2]) > 15
                    })))
            .then_some(())
        },
    );
    for fixture in fixtures {
        fixture.frame_without_timings(1.0);
    }
}

#[cfg(target_os = "macos")]
#[expect(
    clippy::print_stderr,
    reason = "retain each exact Metal hold in the target log"
)]
fn holds(fixtures: &mut [Fixture], views: &[(i32, i32, i32)], frames: usize) {
    let mut mismatches = Vec::new();
    for (view, &(camera, pan, tilt)) in views.iter().enumerate() {
        let seconds = 2.0 + f64::from(u32::try_from(view).expect("camera count")) / 120.0;
        let mut first_image = Vec::new();
        for (arm, fixture) in fixtures.iter_mut().enumerate() {
            fixture.parameters(&format!(
                r#"{{"camera.island":{camera},"sun.elevation":8,"camera.pan":{pan},"camera.tilt":{tilt}}}"#
            ));
            fixture.host.invalidate_history();
            let mut differing = 0;
            let mut first_mismatch = None;
            for frame in 0..frames {
                if frame == 0 {
                    fixture.frame_without_timings(seconds);
                } else {
                    fixture.frame(seconds);
                }
                let image = fixture.image();
                if arm == 0 && frame == 0 {
                    first_image = image;
                } else if image != first_image {
                    differing += 1;
                    if first_mismatch.is_none() {
                        let pixel = image
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .zip(first_image.as_chunks::<4>().0)
                            .position(|(actual, expected)| actual != expected)
                            .expect("different pixel");
                        first_mismatch = Some(format!(
                            "camera {camera}, pan {pan}, fixture {arm}, frame {frame}, pixel ({}, {}): {:?} -> {:?}",
                            pixel % 384,
                            pixel / 384,
                            &first_image[pixel * 4..][..4],
                            &image[pixel * 4..][..4]
                        ));
                    }
                }
            }
            mismatches.extend(first_mismatch);
            eprintln!(
                "Metal camera {camera} pan {pan} tilt {tilt} at {seconds:.9}s fixture {arm}: {differing}/{frames} frames differ"
            );
        }
    }
    assert!(
        mismatches.is_empty(),
        "first-image comparisons differed:\n{}",
        mismatches.join("\n")
    );
}
