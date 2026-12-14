use std::sync::{Arc, Mutex};

use glam::{Quat, Vec2, Vec3};
use thrum_asset_gpu::{AnimationSample, Drawn, SkinningPath, SkinningRequest, await_drawn};
use thrum_test_support::Scratch;

use super::skin_fixture as fixture;

const INVALID_MOTION: f32 = 65_504.0;
const PATH_MOTION_TOLERANCE_PX: f32 = 1e-3;

fn run_path(
    gpu: &thrum_test_support::Opened,
    store_root: std::path::PathBuf,
    request: SkinningRequest,
    expected_path: SkinningPath,
) -> (Vec<[f32; 2]>, Vec<[f32; 2]>) {
    let driver = Arc::new(Mutex::new(AnimationSample::default()));
    let (mut host, stats) =
        fixture::host_with_skinning(gpu, store_root, &[([0.; 3], Arc::clone(&driver))], request);
    await_drawn(&mut host, &stats, Drawn::Any).expect("strip resident");
    fixture::motion_frame(&mut host, &gpu.device, &gpu.queue);

    driver.lock().expect("pose").clip_seconds = 0.5;
    let motion = fixture::motion_frame(&mut host, &gpu.device, &gpu.queue);
    {
        let animation = stats.lock().expect("stats").animation;
        assert_eq!(
            animation.skinning_path,
            Some(expected_path),
            "expected {expected_path:?} to run"
        );
        match expected_path {
            SkinningPath::Vertex => assert_eq!(
                animation.skin_compute_dispatches, 0,
                "vertex path must not dispatch compute skinning"
            ),
            SkinningPath::ComputeOnce => assert_eq!(
                animation.skin_compute_dispatches, 1,
                "skinning once must dispatch compute skinning for the active limb"
            ),
        }
    }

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
        "{expected_path:?} limb {actual:?}, expected {expected:?}"
    );
    let body = fixture::pixel(Vec3::new(-0.25, -0.24, 0.0));
    assert!(
        fixture::at(&motion, body).length() < 0.001,
        "{expected_path:?} valid zero at body"
    );

    driver.lock().expect("pose").active = false;
    fixture::motion_frame(&mut host, &gpu.device, &gpu.queue);
    driver.lock().expect("pose").active = true;
    let returned = fixture::motion_frame(&mut host, &gpu.device, &gpu.queue);
    assert_eq!(
        fixture::at(&returned, b),
        Vec2::splat(INVALID_MOTION),
        "{expected_path:?} reentry must invalidate motion"
    );
    (motion, returned)
}

#[test]
fn skinned_motion_skinning_paths_match_position_motion_and_reentry() {
    let Some(gpu) = fixture::open("skinned motion skinning paths") else {
        return;
    };
    let scratch = Scratch::new("skinned-motion");
    let (store, _) = fixture::cook(&scratch, &fixture::source());

    let (vertex_motion, vertex_returned) = run_path(
        &gpu,
        store.root().to_path_buf(),
        SkinningRequest::Vertex,
        SkinningPath::Vertex,
    );
    let (compute_motion, compute_returned) = run_path(
        &gpu,
        store.root().to_path_buf(),
        SkinningRequest::ForceComputeOnce,
        SkinningPath::ComputeOnce,
    );

    assert_eq!(vertex_motion.len(), compute_motion.len());
    let mut valid_pixels = 0usize;
    for (index, (v, c)) in vertex_motion.iter().zip(&compute_motion).enumerate() {
        let v_valid = (v[0] - INVALID_MOTION).abs() > 1.0 && (v[1] - INVALID_MOTION).abs() > 1.0;
        let c_valid = (c[0] - INVALID_MOTION).abs() > 1.0 && (c[1] - INVALID_MOTION).abs() > 1.0;
        assert_eq!(
            v_valid, c_valid,
            "pixel {index} position/validity mismatch: vertex={v:?}, compute={c:?}"
        );
        if v_valid {
            valid_pixels += 1;
            let delta = (Vec2::from_array(*v) - Vec2::from_array(*c)).length();
            assert!(
                delta <= PATH_MOTION_TOLERANCE_PX,
                "pixel {index} motion mismatch {delta}: vertex={v:?}, compute={c:?}"
            );
        }
    }
    assert!(
        valid_pixels > 0,
        "bent limb must cover valid pixels to compare position and motion"
    );

    for (index, (v, c)) in vertex_returned.iter().zip(&compute_returned).enumerate() {
        assert_eq!(
            v, c,
            "reentry pixel {index} mismatch: vertex={v:?}, compute={c:?}"
        );
    }
}
