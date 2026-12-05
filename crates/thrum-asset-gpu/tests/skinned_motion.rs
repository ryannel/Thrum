use std::sync::{Arc, Mutex};

use glam::{Quat, Vec2, Vec3};
use thrum_asset_gpu::{AnimationSample, Drawn, await_drawn};
use thrum_test_support::Scratch;

use super::skin_fixture as fixture;

#[test]
fn skinned_motion_reconstructs_corresponding_limb_and_invalidates_reentry() {
    let Some(gpu) = fixture::open("skinned motion reconstruction input") else {
        return;
    };
    let scratch = Scratch::new("skinned-motion");
    let (store, _) = fixture::cook(&scratch, &fixture::source());
    let driver = Arc::new(Mutex::new(AnimationSample::default()));
    let (mut host, stats) = fixture::host(
        &gpu,
        store.root().to_path_buf(),
        &[([0.; 3], Arc::clone(&driver))],
        false,
    );
    await_drawn(&mut host, &stats, Drawn::Any).expect("strip resident");
    fixture::motion_frame(&mut host, &gpu.device, &gpu.queue);

    driver.lock().expect("pose").clip_seconds = 0.5;
    let motion = fixture::motion_frame(&mut host, &gpu.device, &gpu.queue);
    let pivot = Vec3::new(0.2, 0.2, 0.0);
    let rest = Vec3::new(0.5, 0.20, 0.0);
    let posed = pivot + Quat::from_rotation_z(std::f32::consts::FRAC_PI_4) * (rest - pivot);
    let b = fixture::pixel(posed);
    // Compare the identical material point at the observed texel centre. Its planar pose has
    // constant depth and no jitter, so we can analytically undo the bone rotation at that point.
    let actual = fixture::at(&motion, b);
    let b_centre = b.floor() + Vec2::splat(0.5);
    let a_pivot = fixture::pixel(pivot);
    let inverse_in_pixels = glam::Mat2::from_angle(std::f32::consts::FRAC_PI_4);
    let expected = a_pivot + inverse_in_pixels * (b_centre - a_pivot) - b_centre;
    assert!(
        (actual - expected).length() < 0.08,
        "limb {actual:?}, expected {expected:?}"
    );
    let body = fixture::pixel(Vec3::new(-0.25, -0.24, 0.0));
    assert!(
        fixture::at(&motion, body).length() < 0.001,
        "valid zero at body"
    );

    driver.lock().expect("pose").active = false;
    fixture::motion_frame(&mut host, &gpu.device, &gpu.queue);
    driver.lock().expect("pose").active = true;
    let returned = fixture::motion_frame(&mut host, &gpu.device, &gpu.queue);
    assert_eq!(fixture::at(&returned, b), Vec2::splat(65_504.0));
}
