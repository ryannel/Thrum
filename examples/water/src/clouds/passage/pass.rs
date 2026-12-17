//! The pass terrain and the trail use the same height function.
//! X crosses the ridge and Z runs along its spine.
use super::{ContentStatus, Error, Passage};
use std::time::Duration;
use thrum_app::sky::{Camera, Controls, SkyGame};

pub(crate) const SUMMIT: [f32; 2] = [880.0, -1680.0];
pub(crate) const HALF_WIDTH: f32 = 860.0;
pub(crate) const RELIEF: f32 = 1060.0;
pub(crate) const FOOT: f32 = 870.;
// A shoulder east of the spine with a view along the standing wave.
pub(crate) const TRAIL: [f32; 2] = [1840., 1340.];

fn ridges(mut x: f32, mut z: f32) -> f32 {
    let mut height = 0.0;
    let mut amplitude = 0.82;
    for _ in 0..7 {
        let crest = 0.68 * x.sin() + 0.32 * z.cos();
        let other = 0.63 * z.sin() - 0.37 * (x + z).cos();
        height += amplitude * (1.0 - crest.abs() - 0.7 * other.abs());
        (x, z) = (
            1.54 * x - 1.22 * z + 0.38 * other + 2.5,
            1.22 * x + 1.54 * z + 0.31 * crest,
        );
        amplitude *= 0.455;
    }
    height
}

/// Metres above sea level, shared between the mesh and the walker.
pub(crate) fn elevation(x: f32, z: f32) -> f32 {
    let [sx, sz] = SUMMIT;
    let spine = 1.0 / (1.0 + ((x - sx) / HALF_WIDTH).powi(2));
    let pinnacle = (1.0 - ((x - sx) * 0.82).hypot(z - sz) / 1020.0).max(0.0);
    let far = ((x.hypot(z) - 1850.) / 3420.0).clamp(0., 1.);
    let side = ridges(0.00112 * x + 3.03, 0.00126 * z - 1.18);
    let cut = ridges(0.0045 * x + 0.7, 0.004 * z - 0.9);
    let mountains = FOOT
        + RELIEF * spine
        + 610.0 * pinnacle
        + 790.0 * far
        + (350.0 + 590.0 * far) * side
        + (114.0 + 44.0 * far) * cut;
    let spur = 1930.0 + 0.042 * x
        - 0.078 * z
        - 0.25 * (z + 0.48 * x + 13.0).abs()
        - 0.00078 * (x * x + z * z)
        + 32.0 * cut;
    let raw = mountains.max(spur);
    let (x, z) = (x - TRAIL[0], z - TRAIL[1]);
    let distance = (x.hypot(z) - 19.0).max(0.0);
    let blend = (distance / 98.0).min(1.0);
    let ledge = 1834.0 + 0.047 * x - 0.027 * z - 0.11 * (z + 0.31 * x + 12.0).abs()
        + 0.26 * ridges(0.32 * x, 0.47 * z)
        + 0.042 * ridges(3.41 * x, 3.8 * z);
    ledge + (raw - ledge) * blend * blend * (3.0 - 2.0 * blend)
}

fn eye(seconds: f32) -> [f32; 3] {
    let along = (seconds.clamp(0.0, 20.0) - 10.0) * 1.12;
    let (x, z) = (TRAIL[0] + along, TRAIL[1] - 0.75 * along);
    [x, elevation(x, z) + 1.62, z]
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "twenty seconds of a local camera path"
)]
pub(super) fn game(take: Passage) -> Result<SkyGame, Box<dyn Error>> {
    let start = Camera::look_at(eye(0.0), [SUMMIT[0], 2680., SUMMIT[1]], 78.0);
    let game = SkyGame::new(Controls::new(), start, |_, sky| {
        sky.exposure_compensation_ev = 1.25;
        sky.temporal_inputs = true;
    })
    .with_endpoint_sky(move |endpoint, phase, sky| {
        let at = (endpoint.tick as f64 + f64::from(phase) - 1.0).max(0.0) / 60.0;
        let elapsed = if take.walking() { at.min(20.0) } else { 0.0 };
        take.view(eye(elapsed as f32), elapsed, endpoint.tick, sky);
    })
    .with_ground(None)
    .with_temporal_sampling(true)
    .with_tick_duration(Duration::from_nanos(16_666_667))?
    .with_contribution(Box::new(crate::floating::Landscape::pass()), || {
        ContentStatus::Drawn(1)
    });
    Ok(game)
}
