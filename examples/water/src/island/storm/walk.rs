//! Player eye, heading and pitch on the same world clock as the rain.
use thrum_app::sky::Camera;

// Start of the crouch. Lean back another three centimetres at a time.
const CROUCH_Z: f32 = 6.25;

// Seconds, then metres relative to the paving corner (east, up, south)
// and gaze in degrees east of north and below the horizontal.
const ROUTE: &[(f32, [f32; 5])] = &[
    (0.0, [6.09, 1.56, 5.91, 4.0, 9.0]),
    (2.0, [6.1, 1.54, 5.91, -6.0, 16.0]),
    // Step back and crouch to follow the rain crossing the open edge.
    (4.4, [6.11, 1.26, 6.13, 7.0, 45.0]),
    (6.0, [6.10, 0.62, CROUCH_Z, 16.0, 39.0]),
    (8.4, [6.05, 0.52, CROUCH_Z + 0.03, 12.0, 31.0]),
    (10.4, [6.08, 0.56, CROUCH_Z + 0.06, -15.0, 29.0]),
    (12.2, [6.06, 1.33, 6.18, 8.0, 42.0]),
    // See the windward face, lean past the end for the lee, then
    // look back up at the open edge of the roof.
    (13.3, [6.08, 1.49, 6.53, -31.0, 29.0]),
    (14.5, [6.04, 1.53, 6.61, -118.0, 24.0]),
    (15.0, [6.02, 1.52, 6.62, -119.0, 20.0]),
    (16.2, [6.19, 1.49, 7.43, -96.0, 26.0]),
    (17.1, [6.32, 1.54, 7.46, -78.0, 18.0]),
    (18.3, [7.03, 1.54, 7.3, -44.0, -22.0]),
    (19.1, [7.64, 1.55, 6.51, -50.0, 4.0]),
    (20.6, [7.75, 1.29, 4.87, -41.0, 27.0]),
    (21.5, [7.50, 0.78, 3.43, -56.0, 19.0]),
    // Settle by the rut long enough to see the ripples spread.
    (22.3, [7.16, 0.49, 2.52, -71.0, 21.0]),
    (23.2, [7.14, 0.50, 2.48, -72.0, 20.0]),
    (24.2, [7.26, 1.2, 0.46, 5.0, 32.0]),
    (24.85, [7.55, -0.13, -0.83, 12.0, 26.0]),
    (25.4, [7.82, 0.04, -1.98, 16.0, 9.0]),
    // Settle at the water's edge while the shower is still passing.
    (26.9, [8.75, -0.91, -4.74, -18.0, 24.0]),
    (27.55, [8.93, -1.25, -5.34, -42.0, 18.0]),
    (28.9, [8.97, -1.27, -5.39, -48.0, 20.0]),
    (30.4, [8.99, -0.96, -5.51, -23.0, 29.0]),
    (32.0, [9.03, -0.31, -5.52, -5.0, 14.0]),
];

fn sample(t: f32, i: usize, k: usize) -> f32 {
    let (a, v) = ROUTE[i];
    let (b, w) = ROUTE[i + 1];
    let tangent = |j: usize| {
        if j == 0 || j + 1 == ROUTE.len() {
            return 0.0;
        }
        let (s, p) = ROUTE[j - 1];
        let (m, q) = ROUTE[j];
        let (e, r) = ROUTE[j + 1];
        let u = (q[k] - p[k]) / (m - s);
        let v = (r[k] - q[k]) / (e - m);
        if u * v > 0.0 {
            2.0 * u * v / (u + v)
        } else {
            0.0
        }
    };
    let f = ((t - a) / (b - a)).clamp(0.0, 1.0);
    v[k] + f * f * (3.0 - 2.0 * f) * (w[k] - v[k])
        + (b - a) * f * (1.0 - f) * ((1.0 - f) * tangent(i) - f * tangent(i + 1))
}

fn jump(time: f32) -> f32 {
    // Free flight between a short push-off and a cushioned landing.
    // Match both height and velocity where the legs take the load.
    let flight = 0.94 - 4.905 * (time - 18.22).powi(2);
    let travel = 0.32;
    if flight > travel {
        flight
    } else {
        (flight + travel).max(0.0).powi(2) / (4.0 * travel)
    }
}

pub(super) fn camera(tick: u64, alpha: f32) -> Camera {
    let frame = u16::try_from(tick.saturating_sub(1)).unwrap_or(u16::MAX);
    let time = if tick == 0 {
        0.0
    } else {
        (f32::from(frame) + alpha) / 60.0
    };
    let i = ROUTE
        .partition_point(|(s, _)| *s <= time)
        .saturating_sub(1)
        .min(ROUTE.len() - 2);
    let [x, y, z, yaw, pitch] = std::array::from_fn(|k| sample(time, i, k));
    // Jump beside the end post to look over the eave. Keep the lip of
    // the roof in view through takeoff and landing.
    let lift = jump(time);
    let eye = [162.0 + x, 13.8 + y + lift, 34.0 + z];
    let (s, c) = yaw.to_radians().sin_cos();
    let (down, run) = pitch.to_radians().sin_cos();
    Camera::look_at(
        eye,
        [
            eye[0] + s * run,
            eye[1] - down - lift / 1.55,
            eye[2] - c * run,
        ],
        60.0,
    )
}
