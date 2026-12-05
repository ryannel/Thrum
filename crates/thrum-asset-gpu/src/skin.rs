//! Portable indexed skinned draws sharing cooked publication, lighting and history.
use std::fmt;
use std::sync::Arc;

use thrum_render::contribution::EffectTime;

use crate::MeshPlacement;

pub(crate) mod draw;
pub(crate) mod resident;

/// Presentation pose requested from committed game data.
#[derive(Clone, Copy, Debug)]
pub struct AnimationSample {
    /// Local time in the selected clip, in seconds.
    pub clip_seconds: f32,
    /// Blend from rest (0) into the sampled clip (1).
    pub blend: f32,
    /// World-space translation added to the placement, separate from the clip root.
    pub translation: [f32; 3],
    /// Hide the instance from all views and invalidate its correspondence on return.
    pub active: bool,
    /// Allow the placement to cast shadows for this sample. Its authored flag must also be on.
    pub casts_shadows: bool,
}

impl Default for AnimationSample {
    fn default() -> Self {
        Self {
            clip_seconds: 0.0,
            blend: 1.0,
            translation: [0.0; 3],
            active: true,
            casts_shadows: true,
        }
    }
}

type Driver = Arc<dyn Fn(EffectTime) -> AnimationSample + Send + Sync>;

/// A skin, its material/transform and a per-instance pose source.
#[derive(Clone)]
pub struct SkinnedPlacement {
    pub(crate) geometry: MeshPlacement,
    pub(crate) skeleton: String,
    pub(crate) clip: String,
    driver: Option<Driver>,
    /// Beyond this distance, hold the sampled clip pose between 12 Hz updates.
    /// The world transform still follows the presentation sample every frame.
    pub far_distance: f32,
}

impl fmt::Debug for SkinnedPlacement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SkinnedPlacement")
            .field("geometry", &self.geometry)
            .field("skeleton", &self.skeleton)
            .field("clip", &self.clip)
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
            driver: None,
            far_distance: 32.0,
        }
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
}
