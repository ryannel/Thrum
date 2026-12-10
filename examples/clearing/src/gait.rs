//! FAUNA WP1's reflection witness: one cooked clip played in place over the pool, which the
//! mirror shot keeps as it was. The fixture animals in the clearing are posed by
//! `thrum-animation` from their committed routes, not here.
use thrum_asset_gpu::AnimationSample;

pub(super) const MIRROR_X: f32 = 12.0;
const CYCLE: f32 = 1.2;

pub(super) fn mirror(seconds: f32, shown: bool) -> AnimationSample {
    AnimationSample {
        clip_seconds: seconds.rem_euclid(CYCLE),
        blend: 1.0,
        translation: [MIRROR_X - 0.08, 3.0, -4.18],
        active: shown,
        casts_shadows: false,
        reach: [None; thrum_asset_gpu::MAX_LIMB_REACHES],
        ..AnimationSample::default()
    }
}
