//! Playback ranges authored by the clearing fixture generator. The rig stays in place.
use thrum_asset_gpu::AnimationSample;

pub(super) const MIRROR_X: f32 = 12.0;
const CYCLE: f32 = 1.2;
const IDLE_START: f32 = 1.25;
const IDLE_CYCLE: f32 = 1.1;
const DEPARTURE: f32 = 0.72;
const WALK_TIME: f32 = 10.4;
const TRANSITION: f32 = 1.6;
const RAMP: f32 = 0.6;
const SPEED: f32 = 0.35 / (0.66 * CYCLE);

/// Integrate a smoothstep in speed, then continue at the settled walking pace.
fn ramp_distance(seconds: f32) -> f32 {
    let u = (seconds / RAMP).clamp(0.0, 1.0);
    SPEED * (RAMP * u.powi(3) * (1.0 - 0.5 * u) + (seconds - RAMP).max(0.0))
}

fn route(seconds: f32) -> f32 {
    let braking = (seconds - (WALK_TIME - RAMP)).max(0.0);
    ramp_distance(seconds) - SPEED * braking + ramp_distance(RAMP) - ramp_distance(RAMP - braking)
}

pub(super) fn gait(seconds: f32, animal: u32, mirror: bool) -> AnimationSample {
    if mirror {
        return AnimationSample {
            clip_seconds: seconds.rem_euclid(CYCLE),
            blend: 1.0,
            translation: [MIRROR_X - 0.08, 3.0, -4.18],
            active: animal == 1,
            casts_shadows: false,
            reach: [None; thrum_asset_gpu::MAX_LIMB_REACHES],
            ..AnimationSample::default()
        };
    }
    let elapsed = seconds.max(0.0);
    let walk = (elapsed - DEPARTURE).clamp(0.0, WALK_TIME);
    let remaining = DEPARTURE + WALK_TIME - elapsed;
    // Each phase needs its own contact-preserving entry and exit. During
    // locomotion we sample the full authored pose, never blend its legs to rest.
    let (initial_x, z, offset, launch, settle) = if animal == 0 {
        (-3.70, 0.23, 0.0, 2.50, 4.25)
    } else {
        (-1.70, 0.80, 0.43, 6.00, 7.75)
    };
    let (clip_seconds, blend) = if walk == 0.0 || remaining <= 0.0 {
        let idle = (DEPARTURE - elapsed).max(-remaining);
        // Only the listening-idle neck and head move in this blend.
        (
            IDLE_START + (elapsed + offset).rem_euclid(IDLE_CYCLE),
            (idle * 5.0).clamp(0.0, 1.0),
        )
    } else if walk < TRANSITION {
        (launch + walk, 1.0)
    } else if remaining <= TRANSITION {
        (settle + (TRANSITION - remaining), 1.0)
    } else {
        ((offset + walk).rem_euclid(CYCLE), 1.0)
    };
    AnimationSample {
        clip_seconds,
        blend,
        translation: [initial_x + route(walk), 0.0, z],
        ..AnimationSample::default()
    }
}
