//! Portable indexed skinned draws sharing cooked publication, lighting and history.
use std::fmt;
use std::sync::Arc;

use thrum_animation::Published;
use thrum_asset::animation::{LimbReach, SkinnedProduct};
use thrum_render::contribution::EffectTime;

use crate::MeshPlacement;

pub(crate) mod draw;
mod limbs;
pub(crate) mod resident;
pub(crate) mod selection;

pub use selection::{
    DeformedVertex, SkinningCapabilities, SkinningFallback, SkinningFramePlan,
    SkinningInstancePlan, SkinningPath, SkinningRequest, SkinningSelection, has_recorded_win,
};

/// Secondary clip cursor used when cross-fading between two clips on the same skeleton.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipSample {
    /// Bound clip index (`0` is the primary clip, `1..` are extra clips in declaration order).
    pub clip_index: usize,
    /// Local time in seconds inside that clip.
    pub seconds: f32,
    /// Wrap time modulo clip duration when true; clamp to `[0, duration]` when false.
    pub looping: bool,
}

/// Presentation pose requested from committed game data.
#[derive(Clone, Copy, Debug)]
pub struct AnimationSample {
    /// Bound clip index (`0` is the primary clip, `1..` are extra clips in declaration order).
    pub clip_index: usize,
    /// Local time in the selected clip, in seconds.
    pub clip_seconds: f32,
    /// Wrap `clip_seconds` modulo clip duration when true; clamp to `[0, duration]` when false.
    pub clip_loop: bool,
    /// Optional clip cursor to blend from (`blend = 0` samples `blend_from`, `blend = 1` samples
    /// the target clip). When `None`, `blend` blends from the skeleton rest pose.
    pub blend_from: Option<ClipSample>,
    /// Blend weight in `[0, 1]`: from rest (or `blend_from`) into the target clip.
    pub blend: f32,
    /// World-space translation added to the placement, separate from the clip root.
    pub translation: [f32; 3],
    /// World-space unit orientation quaternion (XYZW) applied around the placement origin.
    pub rotation: [f32; 4],
    /// Hide the instance from all views and invalidate its correspondence on return.
    pub active: bool,
    /// Allow the placement to cast shadows for this sample. Its authored flag must also be on.
    pub casts_shadows: bool,
    /// World-space limb placements applied after clip sampling, such as hooves held on the
    /// ground through stance. Skipped beyond the placement's far distance.
    pub reach: [Option<LimbReach>; MAX_LIMB_REACHES],
}

/// Limb placements one [`AnimationSample`] can carry.
pub const MAX_LIMB_REACHES: usize = 4;

impl AnimationSample {
    /// Sample this pose for `product` into caller-owned model-space joint and palette storage,
    /// applying its limb reaches through `model`, the placement's world transform.
    /// The skinned draw and proving tools share this path.
    pub fn pose(
        &self,
        product: &SkinnedProduct,
        model: glam::Mat4,
        global: &mut Vec<glam::Mat4>,
        palette: &mut Vec<glam::Mat4>,
    ) {
        if let Some(from) = self.blend_from {
            product.sample_clips(
                from.clip_index,
                from.seconds,
                from.looping,
                self.clip_index,
                self.clip_seconds,
                self.clip_loop,
                self.blend,
                global,
                palette,
            );
        } else {
            product.sample_clip_from_rest(
                self.clip_index,
                self.clip_seconds,
                self.clip_loop,
                self.blend,
                global,
                palette,
            );
        }
        self.apply_reach(product, model, global, palette);
    }

    /// Apply only this sample's limb reaches to an already sampled pose.
    pub fn apply_reach(
        &self,
        product: &SkinnedProduct,
        model: glam::Mat4,
        global: &mut [glam::Mat4],
        palette: &mut [glam::Mat4],
    ) {
        if self.reach.iter().all(Option::is_none) {
            return;
        }
        let inverse = model.inverse();
        if !inverse.is_finite() {
            return;
        }
        let mut local = [None; MAX_LIMB_REACHES];
        for (out, reach) in local.iter_mut().zip(&self.reach) {
            *out = reach.map(|r| r.transformed(inverse));
        }
        let requests: Vec<LimbReach> = local.into_iter().flatten().collect();
        product.reach(&requests, global, palette);
    }

    /// Model transform of this sample on a placement whose base transform is `base_model`.
    #[must_use]
    pub fn model(&self, base_model: glam::Mat4) -> glam::Mat4 {
        let delta = glam::Vec3::from(self.translation);
        let rot = glam::Quat::from_array(self.rotation).normalize();
        let mut model = base_model;
        if rot == glam::Quat::IDENTITY {
            model.w_axis += delta.extend(0.0);
        } else {
            let base_pos = model.w_axis.truncate();
            model.w_axis = glam::Vec4::W;
            model =
                glam::Mat4::from_translation(base_pos + delta) * glam::Mat4::from_quat(rot) * model;
        }
        model
    }
}

impl Default for AnimationSample {
    fn default() -> Self {
        Self {
            clip_index: 0,
            clip_seconds: 0.0,
            clip_loop: true,
            blend_from: None,
            blend: 1.0,
            translation: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            active: true,
            casts_shadows: true,
            reach: [None; MAX_LIMB_REACHES],
        }
    }
}

type Driver = Arc<dyn Fn(EffectTime) -> AnimationSample + Send + Sync>;

/// The committed transform of an entity at a published tick.
pub(crate) type CommittedSource = Arc<dyn Fn(u64) -> Published + Send + Sync>;

/// A placement posed by `thrum-animation` from the motion the world committed for its entity.
#[derive(Clone)]
pub(crate) struct Locomoted {
    /// Cooked locomotion set bound to the placement's skeleton.
    pub(crate) set: String,
    /// Entity identity: keys the body's phase offset.
    pub(crate) entity: u64,
    /// First published tick the source gives.
    pub(crate) start: u64,
    pub(crate) committed: CommittedSource,
    /// The published tick and fraction a frame presents, when not the frame's own.
    pub(crate) clock: Option<PresentedClock>,
    /// The published ground the body stands on, if any.
    pub(crate) ground: Option<Arc<dyn thrum_animation::Ground>>,
}

/// The published tick and presentation fraction a frame shows.
pub(crate) type PresentedClock = Arc<dyn Fn(EffectTime) -> (u64, f32) + Send + Sync>;

/// A skin, its material/transform and a per-instance pose source.
#[derive(Clone)]
pub struct SkinnedPlacement {
    pub(crate) geometry: MeshPlacement,
    pub(crate) skeleton: String,
    pub(crate) clip: String,
    pub(crate) extra_clips: Vec<String>,
    driver: Option<Driver>,
    pub(crate) locomoted: Option<Locomoted>,
    /// A cooked locomotion set admitted with the skeleton, for whoever poses the copies.
    pub(crate) gaits: Option<String>,
    /// The cooked cloths that are part of the skin, in the order whoever poses the copies has them.
    pub(crate) cloths: Vec<String>,
    /// Beyond this distance, hold the sampled clip pose between 12 Hz updates.
    /// The world transform still follows the presentation sample every frame.
    pub far_distance: f32,
    pub(crate) tiers: bool,
}

impl fmt::Debug for SkinnedPlacement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SkinnedPlacement")
            .field("geometry", &self.geometry)
            .field("skeleton", &self.skeleton)
            .field("clip", &self.clip)
            .field("extra_clips", &self.extra_clips)
            .field("far_distance", &self.far_distance)
            .finish_non_exhaustive()
    }
}

impl SkinnedPlacement {
    /// Create a placement using the skin named by `geometry.mesh` and the selected cooked
    /// skeleton and looping clip. By default the clip follows the presentation clock.
    #[must_use]
    pub fn new(
        geometry: MeshPlacement,
        skeleton: impl Into<String>,
        clip: impl Into<String>,
    ) -> Self {
        Self {
            geometry,
            skeleton: skeleton.into(),
            clip: clip.into(),
            extra_clips: Vec::new(),
            driver: None,
            locomoted: None,
            gaits: None,
            cloths: Vec::new(),
            far_distance: 32.0,
            tiers: false,
        }
    }

    /// Choose locomotion detail from all contributing cameras and Sun layers.
    #[must_use]
    pub const fn with_view_tiers(mut self) -> Self {
        self.tiers = true;
        self
    }

    /// Attach additional cooked clips bound to the same skeleton (`clip_index` `1..`).
    #[must_use]
    pub fn with_clips(mut self, clips: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.extra_clips.extend(clips.into_iter().map(Into::into));
        self
    }

    /// Override the distance beyond which pose sampling drops to 12 Hz.
    #[must_use]
    pub const fn with_far_distance(mut self, distance: f32) -> Self {
        self.far_distance = distance;
        self
    }

    /// Supply the presentation pose from scene data. The sampler must be read-only: discarded
    /// recordings, fixed captures and repeated frames may request the same sample.
    #[must_use]
    pub fn driven_by(
        mut self,
        driver: impl Fn(EffectTime) -> AnimationSample + Send + Sync + 'static,
    ) -> Self {
        self.driver = Some(Arc::new(driver));
        self
    }

    /// Pose the placement from the motion the world committed for `entity`: `committed(tick)` is
    /// its transform at each published tick from `start`. The cooked locomotion set `set` plays
    /// one gait at a time by achieved distance and heading, holds planted feet and solves legs
    /// (ANIMATION mechanisms 1 to 3). The pose never moves the entity: it is drawn at the
    /// committed transform interpolated at the presentation fraction. Replaces any driver.
    #[must_use]
    pub fn moved_by(
        mut self,
        set: impl Into<String>,
        entity: u64,
        start: u64,
        committed: impl Fn(u64) -> Published + Send + Sync + 'static,
    ) -> Self {
        self.driver = None;
        self.locomoted = Some(Locomoted {
            set: set.into(),
            entity,
            start,
            committed: Arc::new(committed),
            clock: None,
            ground: None,
        });
        self
    }

    /// Stand a placement posed from committed motion on `ground`, a height and normal query over
    /// the published level: each foot meets the ground under it and turns to its normal, the hips
    /// lower to keep the feet in reach, and a four-footed body pitches and rolls with the ground.
    /// No effect without [`SkinnedPlacement::moved_by`].
    #[must_use]
    pub fn on_ground(mut self, ground: Arc<dyn thrum_animation::Ground>) -> Self {
        if let Some(locomoted) = &mut self.locomoted {
            locomoted.ground = Some(ground);
        }
        self
    }

    /// Present a placement posed from committed motion at the published tick and fraction
    /// `clock` gives for each frame, such as a fixed capture that scrubs to a moment. The pose
    /// is the same function of that tick and fraction as in a straight run. No effect without
    /// [`SkinnedPlacement::moved_by`].
    #[must_use]
    pub fn presented_at(
        mut self,
        clock: impl Fn(EffectTime) -> (u64, f32) + Send + Sync + 'static,
    ) -> Self {
        if let Some(locomoted) = &mut self.locomoted {
            locomoted.clock = Some(Arc::new(clock));
        }
        self
    }

    pub(crate) fn sample(&self, time: EffectTime, duration: f32) -> AnimationSample {
        self.driver.as_ref().map_or_else(
            || AnimationSample {
                clip_seconds: clip_time(time, duration),
                ..Default::default()
            },
            |driver| driver(time),
        )
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "ticks are evaluated in f64 and phase is reduced into one clip"
)]
fn clip_time(time: EffectTime, duration: f32) -> f32 {
    ((time.tick as f64 + f64::from(time.alpha)) * time.tick_duration.as_secs_f64())
        .rem_euclid(f64::from(duration)) as f32
}

/// Last submitted animation cost, measured over CPU preparation and palette writes.
#[derive(Clone, Copy, Debug, Default)]
pub struct AnimationStats {
    /// First entity that changed tier while seen only by Sun layers in
    /// consecutive submissions, with its previous and current detail.
    pub shadow_tier_change: Option<(u64, thrum_animation::Tier, thrum_animation::Tier)>,
    /// Full body samples requested.
    pub near_instances: usize,
    /// Reduced samples requested.
    pub mid_instances: usize,
    /// Texture records requested.
    pub far_instances: usize,
    /// Loop samples measured while staging texture instances.
    pub far_poses: u64,
    /// Joint upload bytes measured while staging texture instances.
    pub far_palette_bytes: u64,
    /// Bytes written to stable instance slots.
    pub record_bytes: u64,
    /// Indexed path selected for the pose texture.
    pub far_path: Option<crate::CookedDrawPath>,
    /// Active instances selected by the visibility union.
    pub instances: usize,
    /// Palette entries selected across those instances.
    pub joints: usize,
    /// Joints actually resampled this frame.
    pub sampled_joints: usize,
    /// Bytes written for current and history palettes, excluding rigid instance headers.
    pub palette_bytes: u64,
    /// Render-thread CPU duration for pose selection, sampling and palette uploads.
    /// Recorded only in the Mac isolated-draw diagnostic.
    pub cpu_time: std::time::Duration,
    /// Selected instances rasterized by the main view.
    pub main_instances: usize,
    /// Instances rasterized in at least one requested secondary view.
    pub secondary_instances: usize,
    /// Instances selected exclusively by a secondary view.
    pub secondary_only_instances: usize,
    /// Locomotion poses evaluated for instances posed from committed motion: one for each
    /// such instance sampled.
    pub locomotion_poses: usize,
    /// Legs solved to a planted or releasing foot, or to the ground under a swinging one.
    pub legs_solved: usize,
    /// Ground queries made while bringing bodies to the frame's tick.
    pub ground_queries: usize,
    /// Resolved skinning path prepared for near and mid instances.
    pub skinning_path: Option<SkinningPath>,
    /// Reason when a request to skin once fell back to vertex skinning.
    pub skinning_fallback: Option<SkinningFallback>,
    /// Near/mid instances skinned by the compute pass in the submitted frame (0 on vertex path).
    pub skin_compute_dispatches: usize,
    /// Skinned draws issued in the main view (near/mid + far).
    pub main_draws: usize,
    /// Skinned draws issued in secondary views (near/mid + far).
    pub secondary_draws: usize,
    /// Skinned draws issued in main Sun shadow cascades (near/mid + far).
    pub main_shadow_draws: usize,
    /// Skinned draws issued in secondary-view Sun shadow cascades (near/mid + far).
    pub secondary_shadow_draws: usize,
}
