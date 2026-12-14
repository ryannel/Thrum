//! View-local size decisions and reduced-rate sampling in clip time.
use crate::{ClipPhase, Locomotion, Pose, sample::sample};
use thrum_asset::animation::LoopRole;

/// The richest request wins across all views.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Tier {
    /// Vertex-stage texture lookup.
    #[default]
    Far,
    /// Interpolated loop without ground or planted feet.
    Mid,
    /// Full body pose.
    Near,
}

impl Tier {
    /// Update one view from projected diameter in pixels. Keep the old
    /// request within a ten percent band around 96 and 160 pixels.
    #[must_use]
    pub fn select(self, pixels: f32) -> Self {
        let boundary = |tier, edge: f32| edge * if self >= tier { 0.9 } else { 1.1 };
        if pixels >= boundary(Self::Near, 160.0) {
            Self::Near
        } else if pixels >= boundary(Self::Mid, 96.0) {
            Self::Mid
        } else {
            Self::Far
        }
    }
}

/// A pair of adjacent local poses, retained per instance of a single rig.
#[derive(Default)]
pub struct MidPose {
    keys: [Option<ClipPhase>; 2],
    poses: [Pose; 2],
}

impl MidPose {
    /// Interpolate between samples at 24 per clip second. Anchoring the
    /// samples in the clip makes skipped frames independent of draw cadence.
    pub fn interpolate(&mut self, rig: &Locomotion, at: ClipPhase, out: &mut Pose) {
        let clip = &rig.set().loops()[at.clip];
        let count = (clip.duration * 24.0).ceil().max(1.0);
        let cursor = at.phase * count;
        let row = cursor.floor();
        let key = |i: f32| ClipPhase {
            clip: at.clip,
            phase: if i >= count && clip.role() != LoopRole::Once {
                0.0
            } else {
                (i / count).min(1.0)
            },
        };
        let keys = [key(row), key(row + 1.0)];
        if self.keys[1] == Some(keys[0]) {
            self.keys.swap(0, 1);
            self.poses.swap(0, 1);
        }
        for (i, key) in keys.into_iter().enumerate() {
            if self.keys[i] != Some(key) {
                sample(rig, key.clip, key.phase, &mut self.poses[i]);
                self.keys[i] = Some(key);
            }
        }
        let [a, b] = &self.poses;
        let t = cursor - row;
        out.resize(rig.joint_count());
        for i in 0..rig.joint_count() {
            out.rotations[i] = a.rotations[i].lerp(b.rotations[i], t).normalize();
            out.translations[i] = a.translations[i].lerp(b.translations[i], t);
            out.scales[i] = a.scales[i].lerp(b.scales[i], t);
        }
        out.globals(rig.parents());
    }
}
