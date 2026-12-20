//! VEGETATION WP21 proving ground: dappled shade on the WP2 bank-to-ridge trail under the seeded
//! conifer stand (wood and cutout geometry near, shadow-casting octahedral impostors far), with
//! the Sun about 22.7 degrees up in the west-north-west at solar time 15.8 h, which the capture
//! sets.
//!
//! The eye stands on the trail facing south, level with a close spruce 7.8 m to its right. The
//! spruce is outside the view and its low-Sun shadow falls across the trail ahead. At the base
//! pose the spruce's crown pivot lies 8 cm in front of the eye along the view axis (its planar
//! `clip.w`), so a 6 cm step forward carries it through the 5 cm plane where the pre-WP21
//! selection dropped it.
//!
//! Fixed arms `canopy-<pose>` hold one pose each; the `canopy` arm takes a moving route.

/// Vertical field of view of the canopy camera.
pub(crate) const FOV_DEGREES: f32 = 54.0;
/// The close spruce of the seeded WP2 stand beside the trail: root, scale and crown pivot height.
const SPRUCE_ROOT: [f32; 3] = [-8.827_816, 1.686_543_6, 9.649_376];
const SPRUCE_SCALE: f32 = 1.171_082_7;
const SPRUCE_PIVOT_Y_M: f32 = 4.775_123;
/// Planar depth of the spruce's crown pivot in front of the eye at the base pose.
pub(crate) const BASE_DEPTH_M: f32 = 0.08;
const EYE_X: f32 = -1.0;
const EYE_HEIGHT_M: f32 = 1.7;
/// Facing south (+Z), the spruce on the right (-X).
const YAW: f32 = std::f32::consts::PI;
const PITCH: f32 = -0.12;
/// Fixed poses: (name, forward metres, rightward metres).
pub(crate) const POSES: [(&str, f32, f32); 8] = [
    ("base", 0.0, 0.0),
    ("fwd06", 0.06, 0.0),
    ("fwd12", 0.12, 0.0),
    ("return", 0.0, 0.0),
    ("back06", -0.06, 0.0),
    ("back12", -0.12, 0.0),
    ("side06", 0.0, 0.06),
    ("side12", 0.0, 0.12),
];

/// View direction for a camera pitch and yaw (yaw 0 faces -Z).
pub(crate) fn forward(pitch: f32, yaw: f32) -> [f32; 3] {
    [
        pitch.cos() * yaw.sin(),
        pitch.sin(),
        -pitch.cos() * yaw.cos(),
    ]
}

/// The spruce's crown pivot in world metres.
fn spruce_pivot() -> [f32; 3] {
    [
        SPRUCE_ROOT[0],
        SPRUCE_PIVOT_Y_M.mul_add(SPRUCE_SCALE, SPRUCE_ROOT[1]),
        SPRUCE_ROOT[2],
    ]
}

/// Planar depth of `point` in front of `eye` along the view axis.
#[cfg(test)]
fn planar_depth(point: [f32; 3], eye: [f32; 3], pitch: f32, yaw: f32) -> f32 {
    let f = forward(pitch, yaw);
    (0..3).map(|axis| (point[axis] - eye[axis]) * f[axis]).sum()
}

fn ground(x: f32, z: f32) -> f32 {
    super::ridge::earth_height(x, z).unwrap_or(1.7)
}

/// The eye `forward_m` ahead of and `right_m` to the right of the base pose, standing on the
/// ground at eye height. The base pose puts the spruce's pivot at [`BASE_DEPTH_M`].
fn eye(forward_m: f32, right_m: f32) -> [f32; 3] {
    let pivot = spruce_pivot();
    let (sin, cos) = PITCH.sin_cos();
    // Solve the base z with the ground height under the eye, which barely changes per step.
    let mut z = SPRUCE_ROOT[2];
    for _ in 0..4 {
        let y = ground(EYE_X, z) + EYE_HEIGHT_M;
        z = pivot[2] - (BASE_DEPTH_M - (pivot[1] - y) * sin) / cos;
    }
    // Facing +Z, forward is +Z and right is -X.
    let (x, z) = (EYE_X - right_m, z + forward_m);
    [x, ground(x, z) + EYE_HEIGHT_M, z]
}

/// The pose of a fixed arm `canopy-<pose>`, or of the moving `canopy` arm's opening.
pub(crate) fn pose_of_mode(mode: &str) -> Option<([f32; 3], f32, f32)> {
    if mode == "canopy" {
        return Some((eye(0.0, 0.0), PITCH, YAW));
    }
    let name = mode.strip_prefix("canopy-")?;
    POSES
        .iter()
        .find(|(pose, _, _)| *pose == name)
        .map(|&(_, forward, right)| (eye(forward, right), PITCH, YAW))
}

#[cfg(any(
    test,
    all(feature = "proving", any(target_os = "macos", target_arch = "wasm32"))
))]
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(any(
    test,
    all(feature = "proving", any(target_os = "macos", target_arch = "wasm32"))
))]
/// Wrap a yaw into the camera's accepted range.
fn wrap(yaw: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    (yaw + std::f32::consts::PI).rem_euclid(tau) - std::f32::consts::PI
}

#[cfg(any(
    test,
    all(feature = "proving", any(target_os = "macos", target_arch = "wasm32"))
))]
/// Seconds a moving route runs.
pub(crate) fn route_seconds(name: &str) -> Option<f64> {
    match name {
        "nudge" => Some(13.0),
        "walk" | "look" => Some(14.0),
        _ => None,
    }
}

#[cfg(any(
    test,
    all(feature = "proving", any(target_os = "macos", target_arch = "wasm32"))
))]
/// A moving route's eye, pitch and yaw at `seconds`, or `None` for an unknown name.
///
/// - `nudge`: from the base pose, 6 cm back and forth along the view twice, then sideways twice
///   (1–9 s), then 6 cm steps forward to +12 cm, back to -12 cm and home, 0.4 s each (9–12.6 s).
/// - `walk`: a slow exploratory walk of 6 m down the trail past the spruce, looking about.
/// - `look`: a stationary eye at the base pose turning 110 degrees each way and up into the
///   canopy.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "elapsed phase only within a few seconds, and a step index after 9 s"
)]
pub(crate) fn route(name: &str, seconds: f64) -> Option<([f32; 3], f32, f32)> {
    let s = seconds as f32;
    let tau = std::f32::consts::TAU;
    match name {
        "nudge" => {
            let (forward, right) = if s < 1.0 {
                (0.0, 0.0)
            } else if s < 5.0 {
                (0.06 * (tau * (s - 1.0) / 2.0).sin(), 0.0)
            } else if s < 9.0 {
                (0.0, 0.06 * (tau * (s - 5.0) / 2.0).sin())
            } else {
                const STEPS: [f32; 9] = [0.0, 0.06, 0.12, 0.06, 0.0, -0.06, -0.12, -0.06, 0.0];
                let index = ((s - 9.0) / 0.4) as usize;
                (STEPS[index.min(STEPS.len() - 1)], 0.0)
            };
            Some((eye(forward, right), PITCH, YAW))
        }
        "walk" => {
            let progress = smooth((s - 1.0) / 12.0);
            let forward = 6.0_f32.mul_add(progress, -3.0);
            let right = 0.5 * (std::f32::consts::PI * progress).sin();
            let yaw = 0.45_f32.mul_add((tau * (s - 1.0) / 8.0).sin(), YAW);
            let pitch = 0.08_f32.mul_add((tau * (s - 1.0) / 6.0).sin(), PITCH);
            Some((eye(forward, right), pitch, wrap(yaw)))
        }
        "look" => {
            let t = ((s - 1.0) / 12.0).clamp(0.0, 1.0);
            let yaw = 110_f32.to_radians().mul_add((tau * t).sin(), YAW);
            let pitch = 0.5_f32.mul_add((std::f32::consts::PI * t).sin(), PITCH);
            Some((eye(0.0, 0.0), pitch, wrap(yaw)))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_close_spruce_stands_beside_the_base_pose_and_a_6_cm_step_crosses_its_plane() {
        let spruce = super::super::ridge::load_crown_table("close-spruce").expect("table");
        assert!((spruce.pivot_m[1] - SPRUCE_PIVOT_Y_M).abs() < 1e-5);
        let stand = super::super::ridge::seeded_trees();
        assert!(
            stand
                .iter()
                .any(|(species, plant)| species == "close-spruce"
                    && plant.root == SPRUCE_ROOT
                    && plant.scale == SPRUCE_SCALE),
            "the seeded stand moved its trail-side spruce"
        );
        let depth = |name: &str| {
            let (eye, pitch, yaw) = pose_of_mode(&format!("canopy-{name}")).expect("pose");
            planar_depth(spruce_pivot(), eye, pitch, yaw)
        };
        assert!(
            (depth("base") - BASE_DEPTH_M).abs() < 2e-3,
            "{}",
            depth("base")
        );
        assert!(depth("fwd06") < 0.05 && depth("fwd06") > 0.0);
        assert!(depth("fwd12") < 0.0);
        assert!(depth("back06") > 0.12);
        for (name, ..) in POSES {
            let (eye, ..) = pose_of_mode(&format!("canopy-{name}")).expect("pose");
            let lateral = (spruce_pivot()[0] - eye[0]).abs();
            assert!((7.0..9.0).contains(&lateral), "{name}: {lateral}");
        }
        for route_name in ["nudge", "walk", "look"] {
            let seconds = route_seconds(route_name).expect("route");
            for k in 0..=140_u32 {
                let at = f64::from(k) / 10.0;
                if at > seconds {
                    break;
                }
                let (eye, pitch, yaw) = route(route_name, at).expect("pose");
                assert!(eye.iter().all(|v| v.is_finite()));
                assert!(pitch.abs() <= 0.6 && yaw.abs() <= std::f32::consts::PI);
            }
        }
    }
}
